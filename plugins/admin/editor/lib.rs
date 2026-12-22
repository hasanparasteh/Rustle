//! Progressive enhancement for the server-rendered editor. The form remains
//! the source of truth, including submission and permission checks.
mod autosave;
#[path = "../../../src/content/block.rs"]
mod block;
use block::Block;
#[path = "../checks.rs"]
mod checks;
mod clipboard;
mod design;
mod history;
mod insights;
mod list;
mod patterns;
use list::outline;
#[path = "../../../src/inline.rs"]
mod inline;
mod media;
mod rich;
mod shortcuts;
mod source;
mod table;

use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use web_sys::{
    Document, DragEvent, Element, Event, HtmlDialogElement, HtmlElement, HtmlFormElement,
    HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement, KeyboardEvent,
};

type Result<T = ()> = std::result::Result<T, JsValue>;

thread_local! {
    static ACTIVE:RefCell<Option<Element>>=const{RefCell::new(None)};
    static DRAGGED:RefCell<Option<Element>>=const{RefCell::new(None)};
}

fn document() -> Document {
    web_sys::window().unwrap().document().unwrap()
}
fn by_id(id: &str) -> Element {
    document().get_element_by_id(id).expect("editor control")
}
fn field<T: JsCast>(parent: &Element, name: &str) -> T {
    parent
        .query_selector(&format!("[name={name}]"))
        .unwrap()
        .unwrap()
        .unchecked_into()
}
fn text(block: &Element) -> HtmlTextAreaElement {
    field(block, "block_text")
}
fn kind(block: &Element) -> HtmlSelectElement {
    field(block, "block")
}
fn dialog(id: &str) -> HtmlDialogElement {
    by_id(id).unchecked_into()
}
fn units() -> Vec<Element> {
    let Some(container) = document().get_element_by_id("blocks") else {
        return Vec::new();
    };
    let nodes = container.children();
    (0..nodes.length()).filter_map(|i| nodes.item(i)).collect()
}
fn available_blocks() -> usize {
    let blocks = by_id("blocks");
    let limit: usize = blocks
        .get_attribute("data-max")
        .and_then(|n| n.parse().ok())
        .expect("block limit");
    limit.saturating_sub(blocks.child_element_count() as usize)
}

fn active() -> Element {
    ACTIVE
        .with_borrow(Clone::clone)
        .filter(|node| node.is_connected())
        .unwrap_or_else(|| by_id("blocks").last_element_child().unwrap())
}
fn narrow() -> bool {
    document()
        .document_element()
        .is_some_and(|root| root.client_width() <= 800)
}

fn focus(block: &Element) -> Result {
    ACTIVE.set(Some(block.clone()));
    if let Some(input) =
        block.query_selector(".table-editor:not([hidden]) input, .media-preview [data-caption]")?
    {
        input.unchecked_into::<HtmlInputElement>().focus()
    } else if rich::enabled(block) {
        rich::surface(block).focus()
    } else {
        text(block).focus()
    }
}

fn locked(block: &Element) -> bool {
    field::<HtmlInputElement>(block, "block_locked").checked()
}

fn appearance(block: &Element) -> Result {
    for name in ["align", "style"] {
        let control: HtmlSelectElement = field(block, &format!("block_{name}"));
        block.set_attribute(&format!("data-{name}"), &control.value())?;
    }
    let design = field::<HtmlInputElement>(block, "block_design").value();
    block
        .query_selector(".block-body")?
        .unwrap()
        .set_attribute("data-design", &design)?;
    block.set_attribute("data-locked", if locked(block) { "true" } else { "false" })
}

fn sync(block: &Element) -> Result {
    let label: HtmlInputElement = field(block, "block_label");
    let hint = match kind(block).value().as_str() {
        "quote" | "pullquote" => "data-cite",
        "image" | "cover" => "data-image",
        _ => "data-label",
    };
    label.set_placeholder(&label.get_attribute(hint).unwrap_or_default());
    let ty = kind(block).value();
    let placeholder = match ty.as_str() {
        "latest-posts" | "page-list" => "data-limit",
        "custom-field" => "data-field",
        "definition" | "accordion" | "tabs" => "data-pair",
        "list" | "ordered" | "checklist" | "navigation" | "footnotes" | "grid" | "stack"
        | "row" | "social" | "playlist" | "gallery" | "buttons" => "data-items",
        "site-title" | "site-logo" | "site-description" | "post-title" | "post-author"
        | "post-excerpt" | "post-image" | "post-date" | "word-count" | "toc" | "rule"
        | "page-break" | "spacer" => "data-dynamic",
        _ => "data-default",
    };
    let source = text(block);
    let hint = block.get_attribute(placeholder).unwrap_or_default();
    if placeholder == "data-dynamic" {
        let options = kind(block);
        let name = options
            .item(options.selected_index() as u32)
            .and_then(|option| option.text_content())
            .unwrap_or_default();
        source.set_placeholder(&format!("{name} · {hint}"));
    } else {
        source.set_placeholder(&hint);
    }
    source.set_read_only(placeholder == "data-dynamic");
    block.set_attribute("data-kind", &ty)?;
    appearance(block)?;
    rich::show(block);
    table::show(block)?;
    media::preview(block)?;
    Ok(())
}

fn blank(block: &Element, ty: &str) -> Result<Element> {
    let new: Element = block.clone_node_with_deep(true)?.unchecked_into();
    new.remove_attribute("data-selected")?;
    list::set_group(&new, None)?;
    block::Media::default().set_fields(&new);
    kind(&new).set_value(ty);
    text(&new).set_value("");
    for name in [
        "block_label",
        "block_url",
        "block_alt",
        "block_anchor",
        "block_design",
    ] {
        field::<HtmlInputElement>(&new, name).set_value("");
    }
    field::<HtmlSelectElement>(&new, "block_align").set_value("");
    field::<HtmlSelectElement>(&new, "block_style").set_value("");
    field::<HtmlInputElement>(&new, "block_locked").set_checked(false);
    if let Some(settings) = new.query_selector(".block-settings")? {
        settings.remove_attribute("open")?;
    }
    if let Some(settings) = new.query_selector(".media-settings")? {
        settings.remove_attribute("open")?;
    }
    sync(&new)?;
    Ok(new)
}

fn insert(ty: &str) -> Result<Element> {
    history::checkpoint();
    let block = active();
    let new = blank(&block, ty)?;
    if !locked(&block)
        && kind(&block).value() == "paragraph"
        && matches!(text(&block).value().trim(), "" | "/")
    {
        block.replace_with_with_node_1(&new)?;
    } else {
        block.after_with_node_1(&new)?;
    }
    focus(&new)?;
    outline()?;
    Ok(new)
}

fn pattern(name: &str) -> Result {
    let types: &[&str] = match name {
        "feature" => &["cover", "h2", "paragraph", "pullquote", "paragraph"],
        "intro" => &["media-text", "paragraph", "social"],
        "faq" => &["h2", "faq", "faq", "faq"],
        "cta" => &["h2", "paragraph", "button"],
        _ => return Ok(()),
    };
    let first = insert(types[0])?;
    let mut last = first.clone();
    for ty in &types[1..] {
        let row = blank(&first, ty)?;
        last.after_with_node_1(&row)?;
        last = row;
    }
    focus(&first)?;
    outline()
}

fn picker_choices() -> Element {
    if by_id("commands").has_attribute("hidden") {
        by_id("choices")
    } else {
        by_id("commands")
    }
}

fn show_picker(commands: bool) -> Result {
    for (id, show) in [("commands", commands), ("choices", !commands)] {
        by_id(id).toggle_attribute_with_force("hidden", !show)?;
    }
    by_id("show-blocks").set_attribute("aria-pressed", &(!commands).to_string())?;
    by_id("show-commands").set_attribute("aria-pressed", &commands.to_string())?;
    let search: HtmlInputElement = by_id("find-block").unchecked_into();
    search.set_value("");
    filter_choices("")?;
    dialog("inserter").set_scroll_top(0);
    let picker = dialog("inserter");
    if !picker.open() {
        picker.show_modal()?;
    }
    search.focus()
}

fn filter_choices(query: &str) -> Result {
    let panel = picker_choices();
    by_id("patterns")
        .unchecked_into::<HtmlElement>()
        .set_hidden(!query.is_empty() || panel.id() == "commands");
    let choices = panel.query_selector_all("button")?;
    for i in 0..choices.length() {
        let choice: HtmlElement = choices.item(i).unwrap().unchecked_into();
        let name = choice.text_content().unwrap_or_default().to_lowercase();
        let id = choice
            .get_attribute("data-insert")
            .or_else(|| choice.get_attribute("data-command"))
            .unwrap_or_default();
        choice.set_hidden(!name.contains(query) && !id.contains(query));
    }
    Ok(())
}

fn format(block: &Element, action: &str) -> Result {
    if rich::enabled(block) {
        rich::apply(block, action, None)
    } else {
        source::Selection::capture(block)?.apply(action, "")
    }
}

fn action(name: &str, block: Element) -> Result {
    match name {
        "add" => return show_picker(false),
        "commands" => return show_picker(true),
        "preview" => {
            if let Some(button) = by_id("editor").query_selector("button[value=preview]")? {
                button.unchecked_into::<HtmlElement>().click();
            }
            return Ok(());
        }
        "suggest" => return insights::suggest(),
        "shortcuts" => return dialog("shortcuts").show_modal(),
        "design" => return design::open(&block),
        "apply-design" => return design::apply(),
        "reset-design" => return design::reset(),
        "copy-style" => {
            design::copy(&block);
            return focus(&block);
        }
        "paste-style" => return design::paste(&block),
        "fullscreen" => {
            if document().fullscreen_element().is_some() {
                document().exit_fullscreen();
            } else {
                by_id("editor").request_fullscreen()?;
            }
            return Ok(());
        }
        "settings" => {
            let pane: HtmlElement = by_id("inspector").unchecked_into();
            if narrow() {
                by_id("blocks-list")
                    .unchecked_into::<HtmlElement>()
                    .set_hidden(true);
                pane.set_hidden(false);
                pane.scroll_into_view();
            } else {
                pane.set_hidden(!pane.hidden());
            }
            return Ok(());
        }
        "source" => {
            let source = by_id("editor").toggle_attribute("data-source")?;
            by_id("source").set_attribute("aria-pressed", if source { "true" } else { "false" })?;
            for block in units() {
                rich::show(&block);
                table::show(&block)?;
                media::preview(&block)?;
            }
            return focus(&block);
        }
        "close" => {
            dialog("inserter").close();
            dialog("library").close();
            dialog("shortcuts").close();
            dialog("design").close();
            return Ok(());
        }
        "library" | "pick" | "poster" | "featured" | "link" | "seo_socialImage" | "seo_xImage" => {
            return media::library(name, &block);
        }
        "apply-link" => return media::apply_link(),
        "undo" | "redo" => return history::restore(name == "undo"),
        "headings" | "outline" => {
            let pane: HtmlElement = by_id("blocks-list").unchecked_into();
            let button = by_id("headings");
            if name == "headings" {
                let show = pane.hidden()
                    || button.get_attribute("aria-pressed").as_deref() != Some("true");
                button.set_attribute("aria-pressed", &show.to_string())?;
                by_id("batch-tools").toggle_attribute_with_force("hidden", show)?;
                pane.set_hidden(false);
            } else {
                pane.set_hidden(!pane.hidden());
            }
            return outline();
        }
        "up" | "down" | "remove" if locked(&block) => return Ok(()),
        "up" | "down" | "remove" | "duplicate" | "before" | "after" => history::checkpoint(),
        _ => return format(&block, name),
    }
    let previous = block.previous_element_sibling();
    let next = block.next_element_sibling();
    let mut selected = block.clone();
    match name {
        "up" => {
            if let Some(row) = previous.filter(|row| !locked(row)) {
                row.before_with_node_1(&block)?
            }
        }
        "down" => {
            if let Some(row) = next.filter(|row| !locked(row)) {
                row.after_with_node_1(&block)?
            }
        }
        "before" | "after" => {
            selected = blank(&block, "paragraph")?;
            if name == "before" {
                block.before_with_node_1(&selected)?;
            } else {
                block.after_with_node_1(&selected)?;
            }
        }
        "duplicate" => {
            selected = history::copy(&block)?;
            block.after_with_node_1(&selected)?;
        }
        "remove" => {
            if let Some(row) = previous.or(next) {
                selected = row;
            } else {
                selected = blank(&block, "paragraph")?;
                block.after_with_node_1(&selected)?;
            }
            block.remove();
        }
        _ => {}
    }
    focus(&selected)?;
    outline()
}

fn click(target: &Element) -> Result {
    if target.id() == "save-pattern" || target.has_attribute("data-remove-pattern") {
        patterns::change(target)?;
    } else if let Some(name) = target.get_attribute("data-apply-pattern") {
        patterns::insert(&name)?;
    } else if let Some(operation) = target.get_attribute("data-media") {
        media::manage(target, &operation)?;
    } else if let Some(operation) = target.get_attribute("data-table") {
        table::edit(&active(), &operation)?;
    } else if let Some(path) = target.get_attribute("data-related") {
        let block = active();
        let label = target.text_content().unwrap_or_default();
        let value = format!("[{label}]({path})");
        history::checkpoint();
        let source = text(&block);
        source.set_value(&format!("{} {value}", source.value()));
        rich::show(&block);
        focus(&block)?;
    } else if let Some(name) = target.get_attribute("data-batch") {
        list::apply(&name)?;
    } else if let Some(name) = target.get_attribute("data-pattern") {
        dialog("inserter").close();
        pattern(&name)?;
    } else if let Some(name) = target.get_attribute("data-command") {
        dialog("inserter").close();
        action(&name, active())?;
    } else if let Some(ty) = target.get_attribute("data-insert") {
        dialog("inserter").close();
        insert(&ty)?;
    } else if let Some(index) = target.get_attribute("data-jump") {
        if let Ok(i) = index.parse::<usize>()
            && let Some(block) = units().get(i)
        {
            if narrow() {
                by_id("blocks-list")
                    .unchecked_into::<HtmlElement>()
                    .set_hidden(true);
            }
            focus(block)?;
            block.scroll_into_view();
        }
    } else if let Some(item) = target.closest("[data-file]")? {
        media::select(&item)?;
    } else if let Some(name) = target.get_attribute("data-do") {
        action(&name, target.closest(".unit")?.unwrap_or_else(active))?;
    }
    Ok(())
}

fn dispatch(event: Event) -> Result {
    let Some(target) = event.target().and_then(|e| e.dyn_into::<Element>().ok()) else {
        return Ok(());
    };
    let unit = target.closest(".unit")?;
    if matches!(event.type_().as_str(), "input" | "change")
        && target
            .closest("dialog,#blocks-list,[data-mode],.preview-mode")?
            .is_none()
    {
        autosave::changed();
    }
    match event.type_().as_str() {
        "submit" if media::busy() || target.query_selector("dialog[open]")?.is_some() => {
            event.prevent_default();
        }
        "focusin" => {
            if let Some(block) = unit {
                if target.has_attribute("data-row") && target.is_instance_of::<HtmlInputElement>() {
                    table::select(&block, &target)?;
                }
                history::focus_control(&target, &block)?;
                ACTIVE.set(Some(block))
            }
        }
        "mousedown" if target.has_attribute("data-do") && unit.is_some() => event.prevent_default(),
        "click" => click(&target)?,
        "paste" if unit.is_some() && target.closest(".rich")?.is_some() => {
            if let Some(data) = event
                .unchecked_ref::<web_sys::ClipboardEvent>()
                .clipboard_data()
            {
                event.prevent_default();
                if let Some(files) = data.files().filter(|files| files.length() != 0) {
                    media::batch(files);
                } else if let Some(block) = unit {
                    let value = data.get_data("text/plain")?;
                    let selection = document().get_selection()?;
                    if inline::safe_text_link(&value)
                        && selection.is_some_and(|s| !s.is_collapsed())
                    {
                        rich::apply(&block, "link", Some(&value))?;
                    } else {
                        clipboard::paste(&block, &data.get_data("text/html")?, &value)?;
                    }
                }
            }
        }
        "input" if target.has_attribute("data-column") => {
            table::edit(&active(), "")?;
            list::update(&active())?;
        }
        "input" if target.has_attribute("data-caption") => {
            media::caption(&active(), target.unchecked_ref())?;
            list::update(&active())?;
        }
        "input" if target.get_attribute("name").as_deref() == Some("block_width") => {
            if let Some(block) = unit {
                media::refresh(&block)?;
            }
        }
        "input" if target.closest(".rich")?.is_some() => {
            if let Some(block) = unit {
                rich::update(&block);
                list::update(&block)?;
            }
        }
        "input" if target.get_attribute("name").as_deref() == Some("block_text") => {
            list::update(&active())?
        }
        "keydown" => shortcuts::keydown(event.unchecked_ref(), &target)?,
        "beforeinput" if unit.is_some() => history::before_edit(),
        "input" if target.id() == "find-block" => {
            filter_choices(
                &target
                    .unchecked_into::<HtmlInputElement>()
                    .value()
                    .to_lowercase(),
            )?;
        }
        "input" if target.id() == "find-media" => media::search(target.unchecked_into()),
        "change" if target.closest("#design")?.is_some() => design::preview()?,
        "change" if target.has_attribute("data-select-index") => list::select(&target)?,
        "change" if target.has_attribute("data-mode") => {
            let mode = target.get_attribute("data-mode").unwrap_or_default();
            let checked = target.unchecked_ref::<HtmlInputElement>().checked();
            if mode == "focus" {
                by_id("inspector")
                    .unchecked_into::<HtmlElement>()
                    .set_hidden(checked)
            }
            by_id("editor").toggle_attribute_with_force(&format!("data-{mode}"), checked)?;
        }
        "change" if matches!(target.id().as_str(), "upload" | "choose-upload") => {
            media::upload(target.unchecked_into())
        }
        "change" if target.has_attribute("name") => {
            if let Some(block) = unit {
                history::control_changed(&target, &block);
                match target.get_attribute("name").as_deref() {
                    Some("block") => {
                        sync(&block)?;
                        outline()?;
                    }
                    Some("block_align" | "block_style" | "block_locked") => appearance(&block)?,
                    Some("block_url") => media::preview(&block)?,
                    Some("block_text") if media::multiple(&block) => media::preview(&block)?,
                    Some("block_alt") => media::refresh(&block)?,
                    _ if target.closest(".media-settings")?.is_some() => media::refresh(&block)?,
                    _ => {}
                }
            }
        }
        "dragstart" if target.has_attribute("draggable") => {
            DRAGGED.set(unit.filter(|block| !locked(block)))
        }
        "dragend" => DRAGGED.set(None),
        "dragover" => event.prevent_default(),
        "drop" => {
            event.prevent_default();
            if let Some(dragged) = DRAGGED.take() {
                if let Some(to) = unit {
                    history::checkpoint();
                    if !locked(&to) {
                        to.before_with_node_1(&dragged)?;
                    }
                    focus(&dragged)?;
                    outline()?;
                }
            } else if let Some(files) = event
                .unchecked_ref::<DragEvent>()
                .data_transfer()
                .and_then(|data| data.files())
            {
                if let Some(row) = unit {
                    ACTIVE.set(Some(row))
                }
                media::batch(files)
            }
        }
        _ => {}
    }
    Ok(())
}

#[wasm_bindgen(start)]
pub fn mount() -> Result {
    if document().get_element_by_id("blocks").is_none() {
        return insights::start();
    }
    let editor: HtmlFormElement = by_id("editor").unchecked_into();
    for block in units() {
        sync(&block)?;
    }
    let listener = Closure::<dyn Fn(Event)>::new(|event| {
        if let Err(error) = dispatch(event) {
            web_sys::console::error_1(&error);
        }
    });
    for name in [
        "focusin",
        "submit",
        "mousedown",
        "click",
        "paste",
        "keydown",
        "beforeinput",
        "input",
        "change",
        "dragstart",
        "dragend",
        "dragover",
        "drop",
    ] {
        editor.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())?;
    }
    listener.forget();
    patterns::load()?;
    autosave::start()?;
    insights::start()?;
    editor.set_attribute("data-ready", "true")
}
