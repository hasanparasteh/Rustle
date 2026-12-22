//! The dialog is shared by all blocks. Only Apply changes the document.
use super::*;

#[derive(Clone)]
struct Styles {
    preset: String,
    alignment: String,
    design: String,
}

thread_local! {
    static COPIED: RefCell<Option<Styles>> = const { RefCell::new(None) };
}

fn input(block: &Element) -> HtmlInputElement {
    field(block, "block_design")
}

pub fn copy(block: &Element) {
    COPIED.set(Some(Styles {
        preset: field::<HtmlSelectElement>(block, "block_style").value(),
        alignment: field::<HtmlSelectElement>(block, "block_align").value(),
        design: input(block).value(),
    }));
}

pub fn paste(block: &Element) -> Result {
    if let Some(styles) = COPIED.with_borrow(Clone::clone) {
        history::checkpoint();
        field::<HtmlSelectElement>(block, "block_style").set_value(&styles.preset);
        field::<HtmlSelectElement>(block, "block_align").set_value(&styles.alignment);
        input(block).set_value(&styles.design);
        appearance(block)?;
    }
    focus(block)
}

fn controls() -> Result<Vec<HtmlSelectElement>> {
    let nodes = by_id("design").query_selector_all("select")?;
    Ok((0..nodes.length())
        .map(|i| nodes.item(i).unwrap().unchecked_into())
        .collect())
}

fn display(value: &str) -> Result {
    for control in controls()? {
        let selected = (1..control.length()).find(|&index| {
            let option = control.item(index).unwrap();
            let id = option.get_attribute("value").unwrap_or_default();
            value.split_ascii_whitespace().any(|token| token == id)
        });
        control.set_selected_index(selected.unwrap_or(0) as i32);
    }
    preview()
}

pub fn open(block: &Element) -> Result {
    ACTIVE.set(Some(block.clone()));
    let sample = by_id("design-sample");
    let title: String = text(block).value().chars().take(140).collect();
    if title.is_empty() {
        sample.set_text_content(sample.get_attribute("data-default").as_deref());
    } else {
        sample.set_inner_html(&inline::render(&title));
    }
    display(&input(block).value())?;
    dialog("design").show_modal()
}

pub fn preview() -> Result {
    let selected = controls()?
        .iter()
        .map(HtmlSelectElement::value)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    by_id("design-sample").set_attribute("data-design", &selected.join(" "))
}

pub fn reset() -> Result {
    display("")
}

pub fn apply() -> Result {
    let block = active();
    let value = by_id("design-sample")
        .get_attribute("data-design")
        .unwrap_or_default();
    if input(&block).value() != value {
        history::checkpoint();
        input(&block).set_value(&value);
        appearance(&block)?;
    }
    dialog("design").close();
    focus(&block)
}
