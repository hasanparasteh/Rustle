use super::*;
use std::collections::BTreeMap;
use wasm_bindgen_futures::{JsFuture, spawn_local};

fn catalog() -> Result<BTreeMap<String, Vec<Block>>> {
    let data = by_id("saved-patterns")
        .get_attribute("data-patterns")
        .unwrap_or_default();
    serde_json::from_str(&data).map_err(|_| "Invalid pattern library".into())
}

pub fn load() -> Result {
    let list = by_id("saved-patterns");
    list.set_text_content(None);
    let delete = list.get_attribute("data-delete").unwrap_or_default();
    for name in catalog()?.keys() {
        let row = document().create_element("div")?;
        for (attr, text) in [
            ("data-apply-pattern", name.as_str()),
            ("data-remove-pattern", "×"),
        ] {
            let button = document().create_element("button")?;
            button.set_attribute("type", "button")?;
            button.set_attribute(attr, name)?;
            button.set_text_content(Some(text));
            if attr == "data-remove-pattern" {
                button.set_attribute("aria-label", &format!("{delete} {name}"))?;
            }
            row.append_child(&button)?;
        }
        list.append_child(&row)?;
    }
    Ok(())
}

pub fn insert(name: &str) -> Result {
    let mut catalog = catalog()?;
    let Some(mut rows) = catalog.remove(name) else {
        return Ok(());
    };
    let mut cursor = active();
    let replace = !locked(&cursor)
        && kind(&cursor).value() == "paragraph"
        && text(&cursor).value().trim().is_empty();
    if rows.len() > available_blocks() + usize::from(replace) {
        return Ok(());
    }
    // A pasted layout next to its original must remain independently editable.
    let mut ids = list::free_ids(&units());
    let mut remapped = BTreeMap::new();
    for group in rows.iter_mut().filter_map(|row| row.group.as_mut()) {
        group.id = *remapped
            .entry(group.id)
            .or_insert_with(|| ids.next().unwrap());
    }
    dialog("inserter").close();
    history::checkpoint();
    for (i, row) in rows.iter().enumerate() {
        let node = row.build(&cursor)?;
        if i == 0 && replace {
            cursor.replace_with_with_node_1(&node)?;
        } else {
            cursor.after_with_node_1(&node)?;
        }
        cursor = node;
    }
    focus(&cursor)?;
    outline()
}

pub fn change(button: &Element) -> Result {
    let name: HtmlInputElement = by_id("pattern-name").unchecked_into();
    let status = by_id("pattern-status");
    let remove = button.get_attribute("data-remove-pattern");
    let params = autosave::fields(if remove.is_some() {
        "remove-pattern"
    } else {
        "save-pattern"
    })?;
    if let Some(remove) = remove {
        params.set("name", &remove);
    } else {
        let mut rows = units()
            .iter()
            .filter(|row| row.has_attribute("data-selected"))
            .map(Block::read)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            rows.push(Block::read(&active()));
        }
        params.set("name", &name.value());
        params.set(
            "data",
            &serde_json::to_string(&rows).map_err(|_| "Invalid pattern")?,
        );
    }
    status.set_text_content(Some("…"));
    spawn_local(async move {
        let result = async {
            let response = autosave::post(&params).await?;
            if !response.ok() {
                return Err("Pattern change failed".into());
            }
            let value = JsFuture::from(response.text()?)
                .await?
                .as_string()
                .ok_or("Invalid pattern")?;
            by_id("saved-patterns").set_attribute("data-patterns", &value)?;
            load()
        }
        .await;
        if result.is_ok() {
            name.set_value("");
            status.set_text_content(None);
        } else {
            status.set_text_content(status.get_attribute("data-error").as_deref());
        }
    });
    Ok(())
}
