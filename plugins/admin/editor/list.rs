use super::*;

pub fn outline() -> Result {
    let pane: HtmlElement = by_id("blocks-list").unchecked_into();
    if pane.hidden() {
        return Ok(());
    }
    let list = by_id("outline-items");
    list.set_text_content(None);
    let select = list.get_attribute("data-select").unwrap_or_default();
    for (i, block) in units().iter().enumerate() {
        let item = document().create_element("div")?;
        let checkbox: HtmlInputElement = document().create_element("input")?.unchecked_into();
        checkbox.set_type("checkbox");
        checkbox.set_checked(block.has_attribute("data-selected"));
        checkbox.set_attribute("data-select-index", &i.to_string())?;
        checkbox.set_attribute("aria-label", &format!("{select} {}", i + 1))?;
        let button = document().create_element("button")?;
        button.set_attribute("type", "button")?;
        button.set_attribute("data-jump", &i.to_string())?;
        let title = text(block).value();
        let label = if title.is_empty() {
            kind(block).value()
        } else {
            title
        };
        button.set_text_content(Some(&format!("{}  {}", i + 1, label)));
        item.append_child(&checkbox)?;
        item.append_child(&button)?;
        list.append_child(&item)?;
    }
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
