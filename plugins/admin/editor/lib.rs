//! Progressive enhancement for the server-rendered editor. The form remains
//! the source of truth, including submission and permission checks.
mod autosave;
#[path = "../../../src/content/block.rs"]
mod block;
use block::Block;
#[path = "../checks.rs"]
mod checks;
mod history;
mod insights;
mod list;
mod patterns;
use list::outline;
#[path = "../../../src/inline.rs"]
mod inline;
mod media;
mod rich;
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
fn active() -> Element {
    ACTIVE
        .with_borrow(Clone::clone)
        .filter(|node| node.is_connected())
        .unwrap_or_else(|| by_id("blocks").last_element_child().unwrap())
}
fn focus(block: &Element) -> Result {
    ACTIVE.set(Some(block.clone()));
    if let Some(input) = block.query_selector(".table-editor:not([hidden]) input")? {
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

fn sync(block: &Element) -> Result {
    let align: HtmlSelectElement = field(block, "block_align");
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
        | "row" | "social" | "playlist" | "buttons" => "data-items",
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
    block.set_attribute("data-align", &align.value())?;
    block.set_attribute(
        "data-style",
        &field::<HtmlSelectElement>(block, "block_style").value(),
    )?;
    block.set_attribute("data-locked", if locked(block) { "true" } else { "false" })?;
    rich::show(block);
    table::show(block)?;
    media::preview(block)?;
    Ok(())
}

fn blank(block: &Element, ty: &str) -> Result<Element> {
    let new: Element = block.clone_node_with_deep(true)?.unchecked_into();
    new.remove_attribute("data-selected")?;
    kind(&new).set_value(ty);
    text(&new).set_value("");
    for name in ["block_label", "block_url", "block_alt", "block_anchor"] {
        field::<HtmlInputElement>(&new, name).set_value("");
    }
    field::<HtmlSelectElement>(&new, "block_align").set_value("");
    field::<HtmlSelectElement>(&new, "block_style").set_value("");
    field::<HtmlInputElement>(&new, "block_locked").set_checked(false);
    if let Some(settings) = new.query_selector(".block-settings")? {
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

fn show_picker() -> Result {
    let search: HtmlInputElement = by_id("find-block").unchecked_into();
    search.set_value("");
    filter_choices("")?;
    dialog("inserter").set_scroll_top(0);
    dialog("inserter").show_modal()?;
    search.focus()
}

fn filter_choices(query: &str) -> Result {
    by_id("patterns")
        .unchecked_into::<HtmlElement>()
        .set_hidden(!query.is_empty());
    let choices = by_id("choices").query_selector_all("[data-insert]")?;
    for i in 0..choices.length() {
        let choice: HtmlElement = choices.item(i).unwrap().unchecked_into();
        let name = choice.text_content().unwrap_or_default().to_lowercase();
        let id = choice.get_attribute("data-insert").unwrap_or_default();
        choice.set_hidden(!name.contains(query) && !id.contains(query));
    }
    Ok(())
}

fn format(block: &Element, action: &str, href: &str) -> Result {
    if rich::enabled(block) {
        return rich::apply(block, action, None);
    }
    let editor = text(block);
    let start = editor.selection_start()?.unwrap_or_default();
    let end = editor.selection_end()?.unwrap_or(start);
    // Browser selections are UTF-16 offsets, including when writing emoji.
    let utf16 = editor.value().encode_utf16().collect::<Vec<_>>();
    let mut selected = String::from_utf16_lossy(&utf16[start as usize..end as usize]);
    if action == "link" && selected.is_empty() {
        selected.push_str(href);
    }
    let (left, right) = match action {
        "bold" => ("**", "**".into()),
        "italic" => ("*", "*".into()),
        "strike" => ("~~", "~~".into()),
        "underline" => ("<u>", "</u>".into()),
        "highlight" => ("<mark>", "</mark>".into()),
        "sup" => ("^", "^".into()),
        "sub" => ("~", "~".into()),
        "code" => ("`", "`".into()),
        "link" => ("[", format!("]({})", inline::destination(href))),
        _ => return Ok(()),
    };
    history::checkpoint();
    editor.set_range_text_with_start_and_end(&format!("{left}{selected}{right}"), start, end)?;
    editor.focus()?;
    let shift = left.len() as u32;
    editor.set_selection_range(
        start + shift,
        start + shift + selected.encode_utf16().count() as u32,
    )
}

fn action(name: &str, block: Element) -> Result {
    match name {
        "add" => return show_picker(),
        "suggest" => return insights::suggest(),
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
            pane.set_hidden(!pane.hidden());
            return Ok(());
        }
        "source" => {
            let source = by_id("editor").toggle_attribute("data-source")?;
            by_id("source").set_attribute("aria-pressed", if source { "true" } else { "false" })?;
            for block in units() {
                rich::show(&block);
                table::show(&block)?;
            }
            return focus(&block);
        }
        "close" => {
            dialog("inserter").close();
            dialog("library").close();
            return Ok(());
        }
        "library" | "featured" | "link" | "seo_socialImage" | "seo_xImage" => {
            return media::library(name, &block);
        }
        "apply-link" => return media::apply_link(),
        "undo" | "redo" => return history::restore(name == "undo"),
        "outline" => {
            let pane: HtmlElement = by_id("blocks-list").unchecked_into();
            pane.set_hidden(!pane.hidden());
            return outline();
        }
        "up" | "down" | "remove" if locked(&block) => return Ok(()),
        "up" | "down" | "remove" | "duplicate" => history::checkpoint(),
        _ => return format(&block, name, ""),
    }
    let previous = block.previous_element_sibling();
    let next = block.next_element_sibling();
    let mut selected = block.clone();
    match name {
        "up" => {
            if let Some(row) = previous {
                row.before_with_node_1(&block)?
            }
        }
        "down" => {
            if let Some(row) = next {
                row.after_with_node_1(&block)?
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
    } else if let Some(ty) = target.get_attribute("data-insert") {
        dialog("inserter").close();
        insert(&ty)?;
    } else if let Some(index) = target.get_attribute("data-jump") {
        if let Ok(i) = index.parse::<usize>()
            && let Some(block) = units().get(i)
        {
            focus(block)?;
        }
    } else if let Some(item) = target.closest("[data-file]")? {
        media::select(&item)?;
    } else if let Some(name) = target.get_attribute("data-do") {
        action(&name, target.closest(".unit")?.unwrap_or_else(active))?;
    }
    Ok(())
}

fn keydown(key: &KeyboardEvent, target: &Element) -> Result {
    if key.is_composing() {
        return Ok(());
    }
    let command = key.meta_key() || key.ctrl_key();
    let name = key.key();
    if command && name == "/" {
        key.prevent_default();
        return show_picker();
    }
    if command && key.shift_key() && name.eq_ignore_ascii_case("o") {
        key.prevent_default();
        return action("outline", active());
    }
    if command && name.eq_ignore_ascii_case("s") {
        key.prevent_default();
        if target.closest("dialog")?.is_some() || media::busy() {
            return Ok(());
        }
        if let Some(save) = by_id("editor").query_selector("[value=save]")? {
            save.unchecked_into::<HtmlElement>().click();
        }
    }
    if target.has_attribute("data-column") && name == "Enter" {
        key.prevent_default();
        return table::edit(&active(), "row");
    }
    if target.id() == "pattern-name" && name == "Enter" {
        key.prevent_default();
        return patterns::change(&by_id("save-pattern"));
    }
    if target.id() == "href" && name == "Enter" {
        key.prevent_default();
        return media::apply_link();
    }
    if target.id() == "find-block" && name == "Enter" {
        key.prevent_default();
        if let Some(choice) = by_id("choices").query_selector("button:not([hidden])")? {
            click(&choice)?
        }
    }
    let Some(block) = target.closest(".unit")? else {
        return Ok(());
    };
    let visual = target.closest(".rich")?.is_some();
    if !visual && !target.is_instance_of::<HtmlTextAreaElement>() {
        return Ok(());
    }
    let editor = text(&block);
    if command {
        let action_name = match name.to_ascii_lowercase().as_str() {
            "b" => "bold",
            "i" => "italic",
            "u" => "underline",
            "k" if key.shift_key() => "unlink",
            "k" => "link",
            "d" if key.shift_key() => "duplicate",
            "z" if key.shift_key() => "redo",
            "z" => "undo",
            "y" => "redo",
            "arrowup" if key.shift_key() => "up",
            "arrowdown" if key.shift_key() => "down",
            _ => return Ok(()),
        };
        key.prevent_default();
        return action(action_name, block);
    }
    if name == "/" && editor.value().is_empty() {
        key.prevent_default();
        return show_picker();
    }
    if name == "Backspace"
        && editor.value().is_empty()
        && block.previous_element_sibling().is_some()
    {
        key.prevent_default();
        return action("remove", block);
    }
    if visual && name == "Enter" {
        key.prevent_default();
        if key.shift_key() {
            return rich::insert(&block, "\n");
        }
        return rich::split(&block);
    }
    if name == "Enter"
        && !key.shift_key()
        && matches!(
            kind(&block).value().as_str(),
            "paragraph" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "quote"
        )
    {
        key.prevent_default();
        history::checkpoint();
        let start = editor.selection_start()?.unwrap_or_default() as usize;
        let end = editor.selection_end()?.unwrap_or_default() as usize;
        let value = editor.value().encode_utf16().collect::<Vec<_>>();
        let new = blank(&block, "paragraph")?;
        editor.set_value(&String::from_utf16_lossy(&value[..start]));
        text(&new).set_value(&String::from_utf16_lossy(&value[end..]));
        block.after_with_node_1(&new)?;
        focus(&new)?;
        text(&new).set_selection_range(0, 0)?;
        outline()?;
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
                        rich::insert(&block, &value)?;
                    }
                }
            }
        }
        "input" if target.has_attribute("data-column") => table::edit(&active(), "")?,
        "change" if target.has_attribute("data-column") => {}
        "input" if target.closest(".rich")?.is_some() => {
            if let Some(block) = unit {
                rich::update(&block);
            }
        }
        "keydown" => keydown(event.unchecked_ref(), &target)?,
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
        "change" => {
            if let Some(block) = unit {
                sync(&block)?;
                outline()?;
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
