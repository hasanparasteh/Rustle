use super::*;
use block::BlockGroup;
use std::collections::BTreeSet;

pub fn group(block: &Element) -> Option<BlockGroup> {
    let value = field::<HtmlInputElement>(block, "block_group").value();
    serde_json::from_str(&value).ok().flatten()
}

pub fn set_group(block: &Element, group: Option<BlockGroup>) -> Result {
    let value = serde_json::to_string(&group).map_err(|_| "Invalid layout")?;
    field::<HtmlInputElement>(block, "block_group").set_value(&value);
    if let Some(group) = group {
        block.set_attribute("data-layout", group.layout.name())?;
    } else {
        block.remove_attribute("data-layout")?;
    }
    Ok(())
}

pub fn free_ids(rows: &[Element]) -> impl Iterator<Item = u32> + use<> {
    let used = rows
        .iter()
        .filter_map(group)
        .map(|g| g.id)
        .collect::<BTreeSet<_>>();
    (1..).filter(move |id| !used.contains(id))
}

fn layout(rows: &[Element], remove: bool) -> Result {
    let selected = rows
        .iter()
        .filter(|row| row.has_attribute("data-selected"))
        .collect::<Vec<_>>();
    let notice = by_id("group-notice");
    notice.set_text_content(None);
    if remove {
        let ids = selected
            .into_iter()
            .filter_map(group)
            .map(|g| g.id)
            .collect::<BTreeSet<_>>();
        if ids.is_empty() {
            return Ok(());
        }
        history::checkpoint();
        for row in rows {
            if group(row).is_some_and(|g| ids.contains(&g.id)) {
                set_group(row, None)?;
            }
        }
    } else {
        let adjacent = selected
            .windows(2)
            .all(|pair| pair[0].next_element_sibling().as_ref() == Some(pair[1]));
        if selected.len() < 2 || !adjacent || selected.iter().any(|row| locked(row)) {
            notice.set_text_content(notice.get_attribute("data-error").as_deref());
            return Ok(());
        }
        let choice: HtmlSelectElement = by_id("group-layout").unchecked_into();
        let layout = serde_json::from_value(choice.value().into()).map_err(|_| "Invalid layout")?;
        let group = BlockGroup {
            id: free_ids(rows).next().unwrap(),
            layout,
        };
        history::checkpoint();
        for row in selected {
            set_group(row, Some(group))?;
        }
    }
    outline()
}

pub fn outline() -> Result {
    if by_id("blocks-list").has_attribute("hidden") {
        return Ok(());
    }
    let headings = by_id("batch-tools").has_attribute("hidden");
    let list = by_id("outline-items");
    list.set_text_content(None);
    let select = list.get_attribute("data-select").unwrap_or_default();
    let rows = units();
    by_id("word-total").set_text_content(Some("0"));
    by_id("block-total").set_text_content(Some(&rows.len().to_string()));
    for (i, block) in rows.iter().enumerate() {
        let item = document().create_element("div")?;
        if let Some(group) = group(block) {
            item.set_attribute("data-layout", group.layout.name())?;
        }
        let ty = kind(block).value();
        if headings {
            if !matches!(ty.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                item.set_attribute("hidden", "")?;
            }
        } else {
            let checkbox: HtmlInputElement = document().create_element("input")?.unchecked_into();
            checkbox.set_type("checkbox");
            checkbox.set_checked(block.has_attribute("data-selected"));
            checkbox.set_attribute("data-select-index", &i.to_string())?;
            checkbox.set_attribute("aria-label", &format!("{select} {}", i + 1))?;
            item.append_child(&checkbox)?;
        }
        let button = document().create_element("button")?;
        button.set_attribute("type", "button")?;
        button.set_attribute("data-jump", &i.to_string())?;
        let prefix = if headings {
            ty.to_uppercase()
        } else {
            (i + 1).to_string()
        };
        button.set_attribute("data-prefix", &prefix)?;
        item.append_child(&button)?;
        list.append_child(&item)?;
        block.set_attribute("data-index", &i.to_string())?;
        update(block)?;
    }
    Ok(())
}

// Keep the focused list item intact when the author edits a heading.
pub fn update(block: &Element) -> Result {
    if by_id("blocks-list").has_attribute("hidden") {
        return Ok(());
    }
    let Some(index) = block
        .get_attribute("data-index")
        .and_then(|n| n.parse().ok())
    else {
        return Ok(());
    };
    let Some(button) = by_id("outline-items")
        .children()
        .item(index)
        .and_then(|row| row.last_element_child())
    else {
        return Ok(());
    };
    let title = if rich::enabled(block) {
        rich::surface(block).inner_text()
    } else {
        text(block).value()
    };
    let words = title.split_whitespace().count();
    let total = by_id("word-total");
    let number = |value: Option<String>| {
        value
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or_default()
    };
    let previous = number(button.get_attribute("data-words"));
    let count = number(total.text_content()).saturating_sub(previous) + words;
    total.set_text_content(Some(&count.to_string()));
    button.set_attribute("data-words", &words.to_string())?;
    let prefix = button.get_attribute("data-prefix").unwrap_or_default();
    let label = if title.trim().is_empty() {
        kind(block).value()
    } else {
        title
    };
    button.set_text_content(Some(&format!("{prefix}  {label}")));
    Ok(())
}

pub fn select(input: &Element) -> Result {
    let index = input
        .get_attribute("data-select-index")
        .and_then(|i| i.parse::<usize>().ok());
    if let Some(index) = index
        && let Some(block) = units().get(index)
    {
        block.toggle_attribute_with_force(
            "data-selected",
            input.unchecked_ref::<HtmlInputElement>().checked(),
        )?;
    }
    Ok(())
}

pub fn apply(name: &str) -> Result {
    let rows = units();
    if matches!(name, "group" | "ungroup") {
        return layout(&rows, name == "ungroup");
    }
    let mut selected = rows
        .iter()
        .filter(|row| row.has_attribute("data-selected") && !locked(row))
        .collect::<Vec<_>>();
    if selected.is_empty() {
        return Ok(());
    }
    history::checkpoint();
    if name == "down" {
        selected.reverse();
    }
    let container = by_id("blocks");
    for block in selected {
        match name {
            "up" => {
                if let Some(row) = block.previous_element_sibling()
                    && !row.has_attribute("data-selected")
                    && !locked(&row)
                {
                    row.before_with_node_1(block)?;
                }
            }
            "down" => {
                if let Some(row) = block.next_element_sibling()
                    && !row.has_attribute("data-selected")
                    && !locked(&row)
                {
                    row.after_with_node_1(block)?;
                }
            }
            "duplicate" => {
                let copy = history::copy(block)?;
                block.after_with_node_1(&copy)?;
            }
            "remove" => block.remove(),
            _ => return Ok(()),
        }
    }
    if container.child_element_count() == 0 {
        let empty = blank(&rows[0], "paragraph")?;
        container.append_child(&empty)?;
    }
    outline()
}
