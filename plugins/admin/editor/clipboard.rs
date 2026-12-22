//! Read the clipboard in a detached template. No incoming elements or attributes
//! enter the editor. Only the output of the shared inline renderer is inserted.
use super::*;
use web_sys::{DocumentFragment, HtmlTemplateElement, Node};

pub fn paste(block: &Element, html: &str, plain: &str) -> Result {
    if html.is_empty() || html.len() > 2 * 1024 * 1024 {
        return rich::insert(block, plain);
    }
    let template: HtmlTemplateElement = document().create_element("template")?.unchecked_into();
    template.set_inner_html(html);
    let source = template.content();
    if kind(block).value() == "paragraph"
        && text(block).value().is_empty()
        && !locked(block)
        && let Some(rows) = paragraphs(&source)
        && rows.len() - 1 <= available_blocks()
    {
        return insert_blocks(block, rows);
    }

    let mut value = String::new();
    rich::markdown(&source, &mut value);
    template.set_inner_html(&inline::render(&value));
    let rendered = template.content();
    if !rendered.has_child_nodes() {
        return rich::insert(block, plain);
    }
    rich::insert_node(block, rendered.into())
}

// Mixed inline content stays together at the caret. Split a whole document
// only if every top-level node has a matching native block.
fn paragraphs(source: &DocumentFragment) -> Option<Vec<(String, String)>> {
    let nodes = source.child_nodes();
    let mut rows = Vec::new();
    for index in 0..nodes.length() {
        let node = nodes.item(index)?;
        if node.node_type() == Node::COMMENT_NODE
            || (node.node_type() == Node::TEXT_NODE && node.node_value()?.trim().is_empty())
        {
            continue;
        }
        let name = node.node_name().to_ascii_lowercase();
        let kind = match name.as_str() {
            "p" => "paragraph",
            "blockquote" => "quote",
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => &name,
            "ul" => "list",
            "ol" => "ordered",
            "meta" | "style" | "script" => continue,
            _ => return None,
        };
        let mut value = String::new();
        rich::markdown(&node, &mut value);
        rows.push((kind.to_owned(), value.trim_matches('\n').to_owned()));
    }
    (!rows.is_empty()).then_some(rows)
}

fn insert_blocks(first: &Element, rows: Vec<(String, String)>) -> Result {
    history::checkpoint();
    let mut block = first.clone();
    for (i, (ty, value)) in rows.into_iter().enumerate() {
        if i != 0 {
            let next = blank(first, &ty)?;
            list::set_group(&next, list::group(first))?;
            block.after_with_node_1(&next)?;
            block = next;
        }
        kind(&block).set_value(&ty);
        text(&block).set_value(&value);
        sync(&block)?;
    }
    rich::place(&block, true)?;
    outline()
}
