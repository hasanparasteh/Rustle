use super::*;

impl Block {
    pub fn read(element: &Element) -> Self {
        let input = |name: &str| field::<HtmlInputElement>(element, name).value();
        Self {
            kind: kind(element).value(),
            text: text(element).value(),
            group: list::group(element),
            media: block::Media::read(element),
            align: field::<HtmlSelectElement>(element, "block_align").value(),
            anchor: input("block_anchor"),
            style: field::<HtmlSelectElement>(element, "block_style").value(),
            design: input("block_design")
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect(),
            locked: locked(element),
            label: input("block_label"),
            url: input("block_url"),
            alt: input("block_alt"),
        }
    }

    pub fn build(&self, template: &Element) -> Result<Element> {
        let row = blank(template, &self.kind)?;
        text(&row).set_value(&self.text);
        list::set_group(&row, self.group)?;
        self.media.set_fields(&row);
        field::<HtmlSelectElement>(&row, "block_align").set_value(&self.align);
        field::<HtmlSelectElement>(&row, "block_style").set_value(&self.style);
        field::<HtmlInputElement>(&row, "block_locked").set_checked(self.locked);
        field::<HtmlInputElement>(&row, "block_design").set_value(&self.design.join(" "));
        for (name, value) in [
            ("block_anchor", &self.anchor),
            ("block_label", &self.label),
            ("block_url", &self.url),
            ("block_alt", &self.alt),
        ] {
            field::<HtmlInputElement>(&row, name).set_value(value);
        }
        sync(&row)?;
        Ok(row)
    }
}

pub fn copy(block: &Element) -> Result<Element> {
    Block::read(block).build(block)
}

type Snapshot = Vec<Block>;

#[derive(Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_edit: f64,
    control: Option<(Element, Block)>,
}

thread_local!(static HISTORY:RefCell<History>=RefCell::default());

fn snapshot() -> Snapshot {
    units().iter().map(Block::read).collect()
}

pub fn checkpoint() {
    record(snapshot());
}

fn record(rows: Snapshot) {
    autosave::changed();
    HISTORY.with_borrow_mut(|history| {
        if history.undo.len() >= 30 {
            history.undo.remove(0);
        }
        history.undo.push(rows);
        history.redo.clear();
        history.last_edit = 0.;
    })
}

// Selects and checkboxes have no beforeinput event. Keep just the focused
// block until a real change, so opening a menu alone creates no undo step.
pub fn focus_control(target: &Element, block: &Element) -> Result {
    HISTORY.with_borrow_mut(|h| h.last_edit = 0.);
    if target.matches("select[name], input[type=checkbox][name]")? {
        HISTORY.with_borrow_mut(|h| h.control = Some((target.clone(), Block::read(block))));
    }
    Ok(())
}

pub fn control_changed(target: &Element, block: &Element) {
    let saved = HISTORY.with_borrow_mut(|h| h.control.take());
    if let Some((control, before)) = saved
        && control == *target
    {
        let nodes = units();
        if let Some(index) = nodes.iter().position(|node| node == block) {
            let mut rows: Snapshot = nodes.iter().map(Block::read).collect();
            rows[index] = before;
            record(rows);
        }
        HISTORY.with_borrow_mut(|h| h.control = Some((target.clone(), Block::read(block))));
    }
}

pub fn before_edit() {
    let now = js_sys::Date::now();
    if HISTORY.with_borrow(|h| now - h.last_edit > 800.) {
        checkpoint();
    }
    HISTORY.with_borrow_mut(|h| h.last_edit = now);
}

pub fn restore(undo: bool) -> Result {
    let rows = HISTORY.with_borrow_mut(|history| {
        history.last_edit = 0.;
        history.control = None;
        let rows = if undo {
            history.undo.pop()
        } else {
            history.redo.pop()
        }?;
        if undo {
            history.redo.push(snapshot());
        } else {
            history.undo.push(snapshot());
        }
        Some(rows)
    });
    let Some(rows) = rows else { return Ok(()) };
    autosave::changed();
    let template = active();
    let container = by_id("blocks");
    container.set_text_content(None);
    for state in rows {
        let node = state.build(&template)?;
        container.append_child(&node)?;
    }
    focus(&active())?;
    outline()
}
