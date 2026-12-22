use super::*;

// Use the physical key for shortcuts when the active layout produces Persian
// characters or macOS Option symbols. Ordinary typing still uses the typed key.
pub fn keydown(key: &KeyboardEvent, target: &Element) -> Result {
    if key.is_composing() {
        return Ok(());
    }
    let command = key.meta_key() || key.ctrl_key();
    let shift = key.shift_key();
    let alt = key.alt_key();
    let name = key.key();
    let code = key.code();
    if target.closest("dialog")?.is_some() {
        if command && code == "KeyS" {
            key.prevent_default();
        }
        return dialog_key(key, target);
    }
    let global = match code.as_str() {
        "KeyS" if command => "save",
        "Slash" if command => "add",
        "KeyK" if command && !shift && (alt || target.closest(".unit")?.is_none()) => "commands",
        "KeyH" if alt && (shift || key.ctrl_key()) => "shortcuts",
        "KeyO" if (shift && (command || alt)) || (alt && key.ctrl_key()) => "outline",
        "KeyM" if command && shift && alt => "source",
        "KeyF" if command && shift && alt => "fullscreen",
        "Comma" if command && shift => "settings",
        "F10" if alt => "toolbar",
        _ => "",
    };
    if !global.is_empty() {
        key.prevent_default();
        return match global {
            "save" => {
                if !media::busy()
                    && let Some(save) = by_id("editor").query_selector("[value=save]")?
                {
                    save.unchecked_into::<HtmlElement>().click();
                }
                Ok(())
            }
            "toolbar" => kind(&active()).focus(),
            _ => action(global, active()),
        };
    }
    if command && code == "KeyG" && by_id("blocks").query_selector("[data-selected]")?.is_some() {
        key.prevent_default();
        return list::apply(if shift { "ungroup" } else { "group" });
    }
    if target.closest("#blocks-list")?.is_some() && matches!(name.as_str(), "Backspace" | "Delete")
    {
        key.prevent_default();
        return list::apply("remove");
    }
    if target.id() == "title"
        && name == "Enter"
        && !shift
        && !command
        && !alt
        && let Some(first) = by_id("blocks").first_element_child()
    {
        key.prevent_default();
        return rich::place(&first, false);
    }
    let Some(block) = target.closest(".unit")? else {
        return Ok(());
    };
    let visual = target.closest(".rich")?.is_some();
    let nested_input = target.has_attribute("data-column") || target.has_attribute("data-caption");
    if !visual && !nested_input && !target.is_instance_of::<HtmlTextAreaElement>() {
        return Ok(());
    }
    if alt && shift && code == "KeyZ" {
        key.prevent_default();
        return action("remove", block);
    }
    if command {
        if let Some(operation) = shortcut(&code, shift, alt) {
            key.prevent_default();
            if let Some(kind) = operation.strip_prefix("type-") {
                return transform(&block, kind, false);
            }
            return action(operation, block);
        }
        return Ok(());
    }
    if alt {
        return Ok(());
    }
    if target.has_attribute("data-column") && name == "Enter" {
        key.prevent_default();
        return table::edit(&block, "row");
    }
    if visual
        && !shift
        && matches!(
            name.as_str(),
            "ArrowUp" | "ArrowDown" | "Backspace" | "Delete"
        )
        && rich::cross_boundary(&block, &name)?
    {
        key.prevent_default();
        return Ok(());
    }
    let editor = text(&block);
    if visual
        && name == " "
        && kind(&block).value() == "paragraph"
        && let Some(kind) = marker(&editor.value())
        && document()
            .get_selection()?
            .is_some_and(|s| s.is_collapsed() && s.focus_offset() == editor.value().len() as u32)
    {
        key.prevent_default();
        return transform(&block, kind, true);
    }
    if nested_input {
        if name == "Enter" {
            key.prevent_default();
        }
        return Ok(());
    }
    if name == "/" && editor.value().is_empty() {
        key.prevent_default();
        return show_picker(false);
    }
    if name == "Backspace"
        && editor.value().is_empty()
        && field::<HtmlInputElement>(&block, "block_url")
            .value()
            .is_empty()
        && field::<HtmlInputElement>(&block, "block_label")
            .value()
            .is_empty()
        && field::<HtmlInputElement>(&block, "block_anchor")
            .value()
            .is_empty()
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
        list::set_group(&new, list::group(&block))?;
        editor.set_value(&String::from_utf16_lossy(&value[..start]));
        text(&new).set_value(&String::from_utf16_lossy(&value[end..]));
        block.after_with_node_1(&new)?;
        focus(&new)?;
        text(&new).set_selection_range(0, 0)?;
        outline()?;
    }
    Ok(())
}

fn dialog_key(key: &KeyboardEvent, target: &Element) -> Result {
    let name = key.key();
    if name == "Enter" {
        match target.id().as_str() {
            "pattern-name" => {
                key.prevent_default();
                return patterns::change(&by_id("save-pattern"));
            }
            "href" => {
                key.prevent_default();
                return media::apply_link();
            }
            "find-block" => {
                key.prevent_default();
                if let Some(choice) = picker_choices().query_selector("button:not([hidden])")? {
                    click(&choice)?;
                }
            }
            _ => {}
        }
    }
    if matches!(name.as_str(), "ArrowUp" | "ArrowDown")
        && (target.id() == "find-block"
            || target.has_attribute("data-insert")
            || target.has_attribute("data-command"))
    {
        key.prevent_default();
        let buttons = picker_choices().query_selector_all("button:not([hidden])")?;
        let current =
            (0..buttons.length()).find(|&i| target.is_same_node(buttons.item(i).as_ref()));
        let index = if name == "ArrowDown" {
            current.map_or(0, |i| i + 1)
        } else {
            current
                .and_then(|i| i.checked_sub(1))
                .unwrap_or(buttons.length())
        };
        let next: HtmlElement = buttons
            .item(index)
            .map(|el| el.unchecked_into())
            .unwrap_or_else(|| by_id("find-block").unchecked_into());
        next.focus()?;
    }
    Ok(())
}

fn shortcut(code: &str, shift: bool, alt: bool) -> Option<&'static str> {
    Some(match (alt, code) {
        (true, "Digit0") => "type-paragraph",
        (true, "Digit1") => "type-h1",
        (true, "Digit2") => "type-h2",
        (true, "Digit3") => "type-h3",
        (true, "Digit4") => "type-h4",
        (true, "Digit5") => "type-h5",
        (true, "Digit6") => "type-h6",
        (true, "KeyT") if shift => "up",
        (true, "KeyY") if shift => "down",
        (true, "KeyT") => "before",
        (true, "KeyY") => "after",
        (true, "KeyC") => "copy-style",
        (true, "KeyV") => "paste-style",
        (false, "KeyB") => "bold",
        (false, "KeyI") => "italic",
        (false, "KeyU") => "underline",
        (false, "KeyK") if shift => "unlink",
        (false, "KeyK") => "link",
        (false, "KeyD") if shift => "duplicate",
        (false, "KeyZ") if shift => "redo",
        (false, "KeyZ") => "undo",
        (false, "KeyY") => "redo",
        (false, "ArrowUp") if shift => "up",
        (false, "ArrowDown") if shift => "down",
        (false, "Backspace") if shift => "remove",
        _ => return None,
    })
}

fn marker(value: &str) -> Option<&'static str> {
    Some(match value {
        "#" => "h1",
        "##" => "h2",
        "###" => "h3",
        "####" => "h4",
        "#####" => "h5",
        "######" => "h6",
        ">" => "quote",
        "1." => "ordered",
        "-" | "*" => "list",
        "[]" => "checklist",
        "```" => "code",
        _ => return None,
    })
}

fn transform(block: &Element, ty: &str, clear: bool) -> Result {
    if !matches!(
        kind(block).value().as_str(),
        "paragraph" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "quote"
    ) {
        return Ok(());
    }
    history::checkpoint();
    if clear {
        text(block).set_value("");
    }
    kind(block).set_value(ty);
    sync(block)?;
    focus(block)?;
    outline()
}
