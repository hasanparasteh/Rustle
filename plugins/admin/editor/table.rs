//! The grid edits the same pipe-separated text as the Markdown view.
use super::*;

fn grid(block: &Element) -> HtmlElement {
    block
        .query_selector(".table-editor")
        .unwrap()
        .unwrap()
        .unchecked_into()
}

fn rows(block: &Element) -> Vec<Vec<String>> {
    text(block)
        .value()
        .split('\n')
        .map(|line| line.split('|').map(|s| s.replace("&#124;", "|")).collect())
        .collect()
}

fn store(block: &Element, rows: &[Vec<String>]) {
    let source = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell.replace('|', "&#124;"))
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect::<Vec<_>>()
        .join("\n");
    text(block).set_value(&source);
}

pub fn show(block: &Element) -> Result {
    let container = grid(block);
    container.set_hidden(true);
    if kind(block).value() != "table" || by_id("editor").has_attribute("data-source") {
        return Ok(());
    }
    let mut data = rows(block);
    if text(block).value().is_empty() {
        data = vec![vec![String::new(); 2]; 2];
    }
    let width = data.iter().map(Vec::len).max().unwrap_or(1);
    // Keep very large imports editable as source without allocating thousands of inputs.
    if width.saturating_mul(data.len()) > 1000 {
        return Ok(());
    }
    let table = container.query_selector("table")?.unwrap();
    table.set_text_content(None);
    let doc = document();
    for (r, row) in data.iter_mut().enumerate() {
        row.resize(width, String::new());
        let tr = doc.create_element("tr")?;
        for (c, value) in row.iter().enumerate() {
            let td = doc.create_element(if r == 0 { "th" } else { "td" })?;
            let input: HtmlInputElement = doc.create_element("input")?.unchecked_into();
            input.set_value(value);
            input.set_attribute("dir", "auto")?;
            input.set_attribute("aria-label", &format!("{} × {}", r + 1, c + 1))?;
            input.set_attribute("data-row", &r.to_string())?;
            input.set_attribute("data-column", &c.to_string())?;
            td.append_child(&input)?;
            tr.append_child(&td)?;
        }
        table.append_child(&tr)?;
    }
    text(block).set_hidden(true);
    container.set_hidden(false);
    Ok(())
}

pub fn select(block: &Element, cell: &Element) -> Result {
    for name in ["data-row", "data-column"] {
        grid(block).set_attribute(name, &cell.get_attribute(name).unwrap_or_default())?;
    }
    Ok(())
}

pub fn edit(block: &Element, action: &str) -> Result {
    let table = grid(block);
    let index = |name| {
        table
            .get_attribute(name)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0)
    };
    let mut data = Vec::new();
    let cells = table.query_selector_all("input")?;
    for i in 0..cells.length() {
        let input: HtmlInputElement = cells.item(i).unwrap().unchecked_into();
        if input.get_attribute("data-column").as_deref() == Some("0") {
            data.push(Vec::new());
        }
        data.last_mut().unwrap().push(input.value());
    }
    if action.is_empty() {
        store(block, &data);
        return Ok(());
    }
    let width = data[0].len();
    let mut row = index("data-row").min(data.len() - 1);
    let mut col = index("data-column").min(width - 1);
    history::checkpoint();
    match action {
        "row" => {
            row += 1;
            data.insert(row, vec![String::new(); width]);
        }
        "column" => {
            col += 1;
            for line in &mut data {
                line.insert(col, String::new())
            }
        }
        "delete-row" if data.len() > 1 => {
            data.remove(row);
            row = row.min(data.len() - 1);
        }
        "delete-column" if width > 1 => {
            for line in &mut data {
                line.remove(col);
            }
            col = col.min(width - 2);
        }
        _ => return Ok(()),
    }
    store(block, &data);
    show(block)?;
    let selector = format!("input[data-row='{row}'][data-column='{col}']");
    if let Some(input) = table.query_selector(&selector)? {
        input.unchecked_into::<HtmlInputElement>().focus()?;
    }
    Ok(())
}
