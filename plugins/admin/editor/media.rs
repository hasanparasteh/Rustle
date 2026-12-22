use super::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{File, FileList, FormData, Headers, Range, RequestInit, Response};

enum LinkSelection {
    Visual(Element, Range),
    Source(Element, u32, u32),
}

thread_local! {
    static SELECTION:RefCell<Option<LinkSelection>>=const{RefCell::new(None)};
}

fn status(value: &str) {
    by_id("upload-status").set_text_content(Some(value));
    if dialog("library").open() {
        by_id("picker-status").set_text_content(Some(value));
    }
}

fn message(key: &str) -> String {
    by_id("upload-status")
        .get_attribute(key)
        .unwrap_or_default()
}

pub fn busy() -> bool {
    if !by_id("editor").has_attribute("aria-busy") {
        return false;
    }
    status(&message("data-busy"));
    true
}

async fn request(path: &str, form: Option<&FormData>) -> Result<JsValue> {
    let headers = Headers::new()?;
    headers.set("accept", "application/json")?;
    let init = RequestInit::new();
    init.set_headers_headers(&headers);
    if let Some(body) = form {
        init.set_method("POST");
        init.set_body_opt_form_data(Some(body));
    }
    let promise = web_sys::window()
        .unwrap()
        .fetch_with_str_and_init(path, &init);
    let response: Response = JsFuture::from(promise).await?.dyn_into()?;
    if !response.ok() {
        let message = match response.status() {
            400 | 413 => message("data-limit"),
            503 => message("data-store"),
            _ => message("data-failed"),
        };
        return Err(message.into());
    }
    JsFuture::from(response.json()?).await
}

fn property(value: &JsValue, key: &str) -> Result<String> {
    js_sys::Reflect::get(value, &key.into())?
        .as_string()
        .ok_or_else(|| "Invalid file".into())
}

pub fn upload(input: HtmlInputElement) {
    if let Some(files) = input.files() {
        batch(files);
        input.set_value("");
    }
}

pub fn batch(files: FileList) {
    send_all((0..files.length()).filter_map(|i| files.get(i)).collect())
}

fn send_all(files: Vec<File>) {
    let editor = by_id("editor");
    if files.is_empty() || busy() {
        return;
    }
    // Typing elsewhere while the upload is in flight must not move its destination.
    let mut anchor = active();
    let from_picker = dialog("library").open();
    let _ = editor.set_attribute("aria-busy", "true");
    spawn_local(async move {
        let count = files.len();
        let result = async {
            let limit = message("data-max")
                .parse::<f64>()
                .map_err(|_| message("data-limit"))?;
            for (i, file) in files.into_iter().enumerate() {
                if !(1.0..=limit).contains(&file.size()) {
                    return Err(message("data-limit").into());
                }
                status(&format!("{} / {} · {}", i + 1, count, file.name()));
                let csrf: HtmlInputElement = field(&by_id("editor"), "csrf");
                let form = FormData::new()?;
                form.append_with_str("csrf", &csrf.value())?;
                form.append_with_blob_and_filename("file", &file, &file.name())?;
                let item = request("/admin/files/upload", Some(&form)).await?;
                if !anchor.is_connected() || (from_picker && !dialog("library").open()) {
                    return Err(message("data-stored").into());
                }
                ACTIVE.set(Some(anchor.clone()));
                choose(
                    &property(&item, "kind")?,
                    &property(&item, "url")?,
                    &property(&item, "name")?,
                )?;
                anchor = active();
            }
            Ok::<(), JsValue>(())
        }
        .await;
        let _ = editor.remove_attribute("aria-busy");
        match result {
            Ok(()) => status("✓"),
            Err(error) => status(&error.as_string().unwrap_or_else(|| message("data-failed"))),
        }
    })
}

pub fn library(target: &str, block: &Element) -> Result {
    if busy() {
        return Ok(());
    }
    ACTIVE.set(Some(block.clone()));
    let link = target == "link";
    by_id("picker-status").set_text_content(None);
    dialog("library").set_attribute("data-target", target)?;
    let tools: HtmlElement = by_id("link-tools").unchecked_into();
    tools.set_hidden(!link);
    by_id("find-media")
        .unchecked_into::<HtmlInputElement>()
        .set_value("");
    let input = by_id("href").unchecked_into::<HtmlInputElement>();
    if link {
        input.remove_attribute("aria-invalid")?;
        if rich::enabled(block) {
            let (range, href) = rich::link_selection(block)?;
            SELECTION.set(Some(LinkSelection::Visual(block.clone(), range)));
            input.set_value(&href);
        } else {
            let editor = text(block);
            let start = editor.selection_start()?.unwrap_or_default();
            let end = editor.selection_end()?.unwrap_or(start);
            SELECTION.set(Some(LinkSelection::Source(block.clone(), start, end)));
            input.set_value("");
        }
    }
    let grid = by_id("library-items");
    grid.set_text_content(Some("…"));
    dialog("library").show_modal()?;
    if link {
        input.focus()?;
    }
    spawn_local(async move {
        if let Err(error) = populate(&grid).await {
            grid.set_text_content(error.as_string().as_deref());
        } else {
            search(by_id("find-media").unchecked_into());
        }
    });
    Ok(())
}

pub fn search(input: HtmlInputElement) {
    let query = input.value().to_lowercase();
    let items = by_id("library-items").children();
    for index in 0..items.length() {
        let item: HtmlElement = items.item(index).unwrap().unchecked_into();
        let name = item.get_attribute("data-name").unwrap_or_default();
        item.set_hidden(!name.to_lowercase().contains(&query));
    }
}

pub fn apply_link() -> Result {
    let input = by_id("href").unchecked_into::<HtmlInputElement>();
    let value = input.value();
    let href = value.trim();
    if !inline::safe_text_link(href) {
        input.set_attribute("aria-invalid", "true")?;
        return input.focus();
    }
    input.remove_attribute("aria-invalid")?;
    dialog("library").close();
    match SELECTION.take() {
        Some(LinkSelection::Visual(block, range)) => rich::link(&block, &range, href),
        Some(LinkSelection::Source(block, start, end)) => {
            text(&block).set_selection_range(start, end)?;
            format(&block, "link", href)
        }
        None => Ok(()),
    }
}

async fn populate(grid: &Element) -> Result {
    let items = request("/admin/files/list", None).await?;
    let images_only = matches!(
        dialog("library").get_attribute("data-target").as_deref(),
        Some("featured" | "seo_socialImage" | "seo_xImage")
    );
    grid.set_text_content(None);
    for item in js_sys::Array::from(&items) {
        let button = document().create_element("button")?;
        let url = property(&item, "url")?;
        let kind = property(&item, "kind")?;
        let name = property(&item, "name")?;
        if images_only && kind != "image" {
            continue;
        }
        button.set_attribute("type", "button")?;
        button.set_attribute("data-file", &url)?;
        button.set_attribute("data-type", &kind)?;
        button.set_attribute("data-name", &name)?;
        if kind == "image" {
            let thumb = document().create_element("img")?;
            thumb.set_attribute("src", &url)?;
            thumb.set_attribute("alt", "")?;
            thumb.set_attribute("loading", "lazy")?;
            button.append_child(&thumb)?;
        }
        let label = document().create_element("span")?;
        label.set_text_content(Some(&name));
        button.append_child(&label)?;
        grid.append_child(&button)?;
    }
    Ok(())
}

pub fn select(button: &Element) -> Result {
    let attr = |name: &str| button.get_attribute(name).unwrap_or_default();
    choose(&attr("data-type"), &attr("data-file"), &attr("data-name"))
}

fn choose(ty: &str, url: &str, name: &str) -> Result {
    let picker = dialog("library");
    if picker.open() {
        match picker.get_attribute("data-target").as_deref() {
            Some("link") => {
                by_id("href")
                    .unchecked_into::<HtmlInputElement>()
                    .set_value(url);
                return apply_link();
            }
            Some(field_name @ ("featured" | "seo_socialImage" | "seo_xImage")) => {
                if ty != "image" {
                    return Err(message("data-image").into());
                }
                field::<HtmlInputElement>(&by_id("editor"), field_name).set_value(url);
                autosave::changed();
                picker.close();
                return Ok(());
            }
            _ => picker.close(),
        }
    }
    let current = active();
    let selected = kind(&current).value();
    let empty = field::<HtmlInputElement>(&current, "block_url")
        .value()
        .is_empty();
    let append =
        (selected == "gallery" && ty == "image") || (selected == "playlist" && ty == "audio");
    let block = if append
        || (selected == ty && empty)
        || (matches!(selected.as_str(), "cover" | "media-text") && empty) && ty == "image"
    {
        history::checkpoint();
        current
    } else {
        insert(ty)?
    };
    let source: HtmlInputElement = field(&block, "block_url");
    if append {
        source.set_value(format!("{} {url}", source.value()).trim());
    } else {
        source.set_value(url);
    }
    if ty == "file" {
        text(&block).set_value(name);
    }
    sync(&block)?;
    focus(&block)
}

pub fn preview(block: &Element) -> Result {
    let Some(container) = block.query_selector(".media-preview")? else {
        return Ok(());
    };
    container.set_text_content(None);
    let tag = match kind(block).value().as_str() {
        "image" | "cover" | "gallery" | "media-text" => "img",
        "audio" | "playlist" => "audio",
        "video" => "video",
        _ => return Ok(()),
    };
    let input: HtmlInputElement = field(block, "block_url");
    for url in input.value().split_whitespace().take(32) {
        if !url.starts_with("/media/") && !url.starts_with("https://") {
            continue;
        }
        let media = document().create_element(tag)?;
        media.set_attribute("src", url)?;
        if tag == "img" {
            media.set_attribute(
                "alt",
                &field::<HtmlInputElement>(block, "block_alt").value(),
            )?;
        } else {
            media.set_attribute("controls", "")?;
            media.set_attribute("preload", "metadata")?;
        }
        container.append_child(&media)?;
    }
    Ok(())
}
