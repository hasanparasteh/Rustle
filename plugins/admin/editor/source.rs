//! A Markdown selection in the source field, a table cell or a media caption.
//! Keep the original target across the library dialog and its asynchronous uploads.
use super::*;

pub struct Selection {
    block: Element,
    input: Option<HtmlInputElement>,
    start: u32,
    end: u32,
}

impl Selection {
    pub fn capture(block: &Element) -> Result<Self> {
        let input = document()
            .active_element()
            .filter(|input| {
                block.contains(Some(input))
                    && (input.has_attribute("data-column") || input.has_attribute("data-caption"))
            })
            .and_then(|input| input.dyn_into::<HtmlInputElement>().ok());
        let (start, end) = if let Some(cell) = &input {
            (cell.selection_start()?, cell.selection_end()?)
        } else {
            let editor = text(block);
            (editor.selection_start()?, editor.selection_end()?)
        };
        Ok(Self {
            block: block.clone(),
            input,
            start: start.unwrap_or_default(),
            end: end.unwrap_or_default(),
        })
    }

    pub fn apply(&self, action: &str, href: &str) -> Result {
        let editor = text(&self.block);
        if editor.read_only() || (self.input.is_none() && editor.hidden()) {
            return Ok(());
        }
        let value = self
            .input
            .as_ref()
            .map(|i| i.value())
            .unwrap_or_else(|| editor.value());
        // Browser offsets count UTF-16 code units. Never index a UTF-8 string with them.
        let units = value.encode_utf16().collect::<Vec<_>>();
        let mut start = self.start as usize;
        let mut end = self.end as usize;
        let Some(range) = units.get(start..end) else {
            return Ok(());
        };
        let mut selected = String::from_utf16_lossy(range);
        let before = String::from_utf16_lossy(&units[..start]);
        let after = String::from_utf16_lossy(&units[end..]);
        let (left, right) = match action {
            "link" | "unlink" => {
                if before.ends_with('[')
                    && let Some((url, _)) = after.strip_prefix("](").and_then(|s| s.split_once(')'))
                {
                    start -= 1;
                    end += 3 + url.encode_utf16().count();
                } else if let Some(label) = link_label(&selected) {
                    selected = label.to_owned();
                } else if action == "unlink" {
                    return Ok(());
                }
                if selected.is_empty() {
                    selected.push_str(href)
                }
                if action == "unlink" {
                    ("", String::new())
                } else {
                    ("[", format!("]({})", inline::destination(href)))
                }
            }
            "clear" if !selected.is_empty() => {
                let plain = document().create_element("span")?;
                plain.set_inner_html(&inline::render(&selected));
                selected = plain.text_content().unwrap_or_default();
                ("", String::new())
            }
            _ => {
                let Some((left, right)) = marks(action) else {
                    return Ok(());
                };
                if before.ends_with(left) && after.starts_with(right) {
                    start -= left.len();
                    end += right.len();
                    ("", String::new())
                } else {
                    (left, right.to_owned())
                }
            }
        };
        history::checkpoint();
        let replacement = format!("{left}{selected}{right}");
        let offset = (start + left.len()) as u32;
        let limit = offset + selected.encode_utf16().count() as u32;
        self.replace(&replacement, start as u32, end as u32, offset, limit)
    }

    fn replace(&self, value: &str, start: u32, end: u32, offset: u32, limit: u32) -> Result {
        if let Some(input) = &self.input {
            input.set_range_text_with_start_and_end(value, start, end)?;
            if input.has_attribute("data-column") {
                table::edit(&self.block, "")?;
            } else {
                media::caption(&self.block, input)?;
            }
            input.focus()?;
            input.set_selection_range(offset, limit)
        } else {
            let editor = text(&self.block);
            editor.set_range_text_with_start_and_end(value, start, end)?;
            editor.focus()?;
            editor.set_selection_range(offset, limit)
        }
    }
}

fn marks(action: &str) -> Option<(&'static str, &'static str)> {
    Some(match action {
        "bold" => ("**", "**"),
        "italic" => ("*", "*"),
        "strike" => ("~~", "~~"),
        "underline" => ("<u>", "</u>"),
        "highlight" => ("<mark>", "</mark>"),
        "sup" => ("^", "^"),
        "sub" => ("~", "~"),
        "code" => ("`", "`"),
        _ => return None,
    })
}

fn link_label(value: &str) -> Option<&str> {
    let (label, url) = value
        .strip_prefix('[')?
        .strip_suffix(')')?
        .split_once("](")?;
    // Unlink only a single complete selection. Never discard text following a link.
    (!url.contains(')') && inline::safe_text_link(url)).then_some(label)
}
