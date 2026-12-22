use super::*;
use block::Media;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{File, FileList, FormData, Headers, Range, RequestInit, Response};

impl Media {
    pub fn read(block: &Element) -> Self {
        let input = |name| field::<HtmlInputElement>(block, name);
        Self {
            width: input("block_width").value().parse().ok(),
            ratio: field::<HtmlSelectElement>(block, "block_ratio").value(),
            position: field::<HtmlSelectElement>(block, "block_position").value(),
            poster: input("block_poster").value(),
            repeat: input("block_loop").checked(),
            muted: input("block_muted").checked(),
            autoplay: input("block_autoplay").checked(),
        }
    }

    pub fn set_fields(&self, block: &Element) {
        let input = |name| field::<HtmlInputElement>(block, name);
        input("block_width").set_value(&self.width.map(|n| n.to_string()).unwrap_or_default());
        field::<HtmlSelectElement>(block, "block_ratio").set_value(&self.ratio);
        field::<HtmlSelectElement>(block, "block_position").set_value(&self.position);
        input("block_poster").set_value(&self.poster);
        input("block_loop").set_checked(self.repeat);
        input("block_muted").set_checked(self.muted);
        input("block_autoplay").set_checked(self.autoplay);
    }
}

// Adjust the live elements. Replacing a card on blur would discard the
// caption input just as the writer is moving focus to it.
pub fn refresh(block: &Element) -> Result {
    let settings = Media::read(block);
    let alt = field::<HtmlInputElement>(block, "block_alt").value();
    let nodes = block.query_selector_all(".media-preview :is(img, video, audio)")?;
    for index in 0..nodes.length() {
        let element: Element = nodes.item(index).unwrap().unchecked_into();
        let tag = element.local_name();
        if tag != "audio" {
            if let Some(width) = settings.width {
                element.set_attribute("width", &width.to_string())?;
            } else {
                element.remove_attribute("width")?;
            }
            element.set_attribute("data-ratio", &settings.ratio)?;
            element.set_attribute("data-position", &settings.position)?;
        }
        if tag == "img" {
            element.set_attribute("alt", &alt)?;
            continue;
        }
        if tag == "video" {
            if inline::safe_link(&settings.poster) {
                element.set_attribute("poster", &settings.poster)?;
            } else {
                element.remove_attribute("poster")?;
            }
        }
        // Only the published player can start automatically.
        let muted = settings.muted || (tag == "video" && settings.autoplay);
        element.toggle_attribute_with_force("loop", settings.repeat)?;
        element.toggle_attribute_with_force("muted", muted)?;
        element
            .unchecked_ref::<web_sys::HtmlMediaElement>()
            .set_muted(muted);
    }
    Ok(())
}

enum LinkSelection {
    Visual(Element, Range),
    Source(source::Selection),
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

fn source(block: &Element) -> HtmlInputElement {
    field(block, "block_url")
}

pub fn multiple(block: &Element) -> bool {
    matches!(kind(block).value().as_str(), "gallery" | "playlist")
}

fn media_kind(block: &Element) -> &'static str {
    match kind(block).value().as_str() {
        "image" | "gallery" | "cover" | "media-text" => "image",
        "audio" | "playlist" => "audio",
        "video" => "video",
        _ => "",
    }
}

pub fn library(target: &str, block: &Element) -> Result {
    if busy() {
        return Ok(());
    }
    ACTIVE.set(Some(block.clone()));
    let link = target == "link";
    by_id("picker-status").set_text_content(None);
    let picker = dialog("library");
    let filter = match target {
        "poster" | "featured" | "seo_socialImage" | "seo_xImage" => "image",
        "pick" | "replace" => media_kind(block),
        _ => "",
    };
    picker.set_attribute("data-target", target)?;
    picker.set_attribute("data-filter", filter)?;
    let upload = by_id("choose-upload");
    if filter.is_empty() {
        upload.remove_attribute("accept")?;
    } else {
        upload.set_attribute("accept", &format!("{filter}/*"))?;
    }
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
            SELECTION.set(Some(LinkSelection::Source(source::Selection::capture(
                block,
            )?)));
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
        Some(LinkSelection::Source(selection)) => selection.apply("link", href),
        None => Ok(()),
    }
}

async fn populate(grid: &Element) -> Result {
    let items = request("/admin/files/list", None).await?;
    let filter = dialog("library")
        .get_attribute("data-filter")
        .unwrap_or_default();
    grid.set_text_content(None);
    for item in js_sys::Array::from(&items) {
        let button = document().create_element("button")?;
        let url = property(&item, "url")?;
        let kind = property(&item, "kind")?;
        let name = property(&item, "name")?;
        if !filter.is_empty() && kind != filter {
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
    let current = active();
    if picker.open() {
        let filter = picker.get_attribute("data-filter").unwrap_or_default();
        if !filter.is_empty() && ty != filter {
            return Err(message("data-mismatch").into());
        }
        match picker.get_attribute("data-target").as_deref() {
            Some("poster") => {
                history::checkpoint();
                field::<HtmlInputElement>(&current, "block_poster").set_value(url);
                picker.close();
                return refresh(&current);
            }
            Some("replace") => {
                let index = slot(&picker)?;
                picker.close();
                return change_item(&current, index, "replace", url);
            }
            Some("pick") if !multiple(&current) => {
                picker.close();
                history::checkpoint();
                let previous = source(&current).value();
                if kind(&current).value() == "file" {
                    let label = text(&current);
                    if label.value().is_empty()
                        || previous.rsplit('/').next() == Some(&label.value())
                    {
                        label.set_value(name);
                    }
                }
                source(&current).set_value(url);
                sync(&current)?;
                return focus(&current);
            }
            Some("link") => {
                by_id("href")
                    .unchecked_into::<HtmlInputElement>()
                    .set_value(url);
                return apply_link();
            }
            Some(field_name @ ("featured" | "seo_socialImage" | "seo_xImage")) => {
                field::<HtmlInputElement>(&by_id("editor"), field_name).set_value(url);
                autosave::changed();
                picker.close();
                return Ok(());
            }
            _ => picker.close(),
        }
    }
    let append = multiple(&current) && media_kind(&current) == ty;
    let empty = source(&current).value().is_empty();
    let same_kind =
        media_kind(&current) == ty || (kind(&current).value() == "file" && ty == "file");
    let block = if append || (empty && same_kind) {
        history::checkpoint();
        current
    } else {
        insert(ty)?
    };
    let source = source(&block);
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

fn slot(button: &Element) -> Result<usize> {
    button
        .get_attribute("data-slot")
        .and_then(|i| i.parse().ok())
        .ok_or_else(|| JsValue::from_str("Missing media position"))
}

pub fn manage(button: &Element, action: &str) -> Result {
    let Some(block) = button.closest(".unit")? else {
        return Ok(());
    };
    let index = slot(button)?;
    if action == "replace" {
        dialog("library").set_attribute("data-slot", &index.to_string())?;
        library("replace", &block)
    } else {
        change_item(&block, index, action, "")
    }
}

pub fn caption(block: &Element, input: &HtmlInputElement) -> Result {
    let index = slot(input)?;
    let value = input.value();
    let body = text(block).value();
    let mut labels = body.split('\n').collect::<Vec<_>>();
    if labels.len() <= index {
        labels.resize(index + 1, "");
    }
    labels[index] = &value;
    text(block).set_value(labels.join("\n").trim_end_matches('\n'));
    Ok(())
}

// URLs and captions occupy the same positions in the public block format.
fn change_item(block: &Element, index: usize, action: &str, replacement: &str) -> Result {
    let input = source(block);
    let links = input.value();
    let mut urls = links.split_whitespace().collect::<Vec<_>>();
    if index >= urls.len() {
        return Ok(());
    }
    let body = text(block).value();
    let mut captions = body.split('\n').collect::<Vec<_>>();
    if captions.len() < urls.len() {
        captions.resize(urls.len(), "");
    }
    match action {
        "replace" => urls[index] = replacement,
        "remove" => {
            urls.remove(index);
            captions.remove(index);
        }
        "earlier" | "later" => {
            let other = if action == "earlier" {
                index.saturating_sub(1)
            } else {
                index + 1
            };
            if other >= urls.len() || other == index {
                return Ok(());
            }
            urls.swap(index, other);
            captions.swap(index, other);
        }
        _ => return Ok(()),
    }
    history::checkpoint();
    input.set_value(&urls.join(" "));
    if action != "replace" {
        text(block).set_value(captions.join("\n").trim_end_matches('\n'));
    }
    preview(block)?;
    focus(block)?;
    outline()
}

fn item_controls(container: &Element, index: usize, count: usize) -> Result<Element> {
    let controls = document().create_element("div")?;
    for (action, symbol) in [
        ("earlier", "↑"),
        ("later", "↓"),
        ("replace", ""),
        ("remove", "×"),
    ] {
        let button = document().create_element("button")?;
        let label = container
            .get_attribute(&format!("data-{action}"))
            .unwrap_or_default();
        button.set_attribute("type", "button")?;
        button.set_attribute("data-media", action)?;
        button.set_attribute("data-slot", &index.to_string())?;
        button.set_attribute("aria-label", &format!("{label} {}", index + 1))?;
        button.set_attribute("title", &label)?;
        button.set_text_content(Some(if symbol.is_empty() { &label } else { symbol }));
        if (action == "earlier" && index == 0) || (action == "later" && index + 1 == count) {
            button.set_attribute("disabled", "")?;
        }
        controls.append_child(&button)?;
    }
    Ok(controls)
}

pub fn preview(block: &Element) -> Result {
    let Some(container) = block.query_selector(".media-preview")? else {
        return Ok(());
    };
    container.set_text_content(None);
    let links = source(block).value();
    let collection = multiple(block);
    if let Some(pick) = block.query_selector(".pick-media")? {
        let key = if collection || links.is_empty() {
            "data-add"
        } else {
            "data-replace"
        };
        pick.set_text_content(pick.get_attribute(key).as_deref());
    }
    let tag = match media_kind(block) {
        "image" => "img",
        "audio" => "audio",
        "video" => "video",
        _ => return Ok(()),
    };
    let count = links.split_whitespace().count();
    let body = text(block).value();
    let previewable = |url: &str| url.starts_with("/media/") || url.starts_with("https://");
    // Raw URLs and lines stay editable for large or external imports.
    let cards = collection
        && count > 0
        && count <= 32
        && links.split_whitespace().all(previewable)
        && body.lines().count() <= count
        && !by_id("editor").has_attribute("data-source");
    if collection {
        text(block).set_hidden(cards);
    }
    let labels = body.split('\n').chain(std::iter::repeat(""));
    for (index, (url, label)) in links.split_whitespace().zip(labels).take(32).enumerate() {
        if !previewable(url) {
            continue;
        }
        let media = document().create_element(tag)?;
        media.set_attribute("src", url)?;
        if tag != "img" {
            media.set_attribute("controls", "")?;
            media.set_attribute("preload", "metadata")?;
        }
        if collection {
            let item = document().create_element("div")?;
            item.append_child(&media)?;
            if cards {
                let input: HtmlInputElement = document().create_element("input")?.unchecked_into();
                let key = if tag == "img" {
                    "data-caption"
                } else {
                    "data-title"
                };
                let name = container.get_attribute(key).unwrap_or_default();
                input.set_attribute("aria-label", &format!("{name} {}", index + 1))?;
                input.set_attribute("dir", "auto")?;
                input.set_attribute("data-caption", "")?;
                input.set_attribute("data-slot", &index.to_string())?;
                input.set_placeholder(&name);
                input.set_value(label);
                item.append_child(&input)?;
            }
            let tools = item_controls(&container, index, count)?;
            item.append_child(&tools)?;
            container.append_child(&item)?;
        } else {
            container.append_child(&media)?;
            break;
        }
    }
    refresh(block)
}
