//! The textarea remains the form value. The visual editor can only create
//! the inline elements accepted by the shared Markdown renderer.
use super::*;
use web_sys::{Node, Range, Selection};

pub fn surface(block: &Element) -> HtmlElement {
    block
        .query_selector(".rich")
        .unwrap()
        .unwrap()
        .unchecked_into()
}

pub fn enabled(block: &Element) -> bool {
    !surface(block).hidden()
}

pub fn show(block: &Element) {
    let view = surface(block);
    let visual = !by_id("editor").has_attribute("data-source")
        && matches!(
            kind(block).value().as_str(),
            "paragraph"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "quote"
                | "pullquote"
                | "details"
                | "howto"
                | "faq"
                | "image"
                | "video"
                | "cover"
                | "audio"
                | "notice"
                | "group"
                | "media-text"
        );
    text(block).set_hidden(visual);
    view.set_hidden(!visual);
    if visual {
        view.set_inner_html(&inline::render(&text(block).value()));
    }
}

pub fn update(block: &Element) {
    let mut source = String::new();
    markdown(&surface(block), &mut source);
    text(block).set_value(&source);
}

fn markdown(node: &Node, out: &mut String) {
    if node.node_type() == Node::TEXT_NODE {
        if let Some(value) = node.node_value() {
            out.extend(value.chars().filter(|&ch| ch != '\u{200b}'));
        }
        return;
    }
    let name = node.node_name();
    let (left, right) = match name.as_str() {
        "STRONG" | "B" => ("**", "**"),
        "I" | "EM" => ("*", "*"),
        "DEL" | "S" | "STRIKE" => ("~~", "~~"),
        "SUP" => ("^", "^"),
        "SUB" => ("~", "~"),
        "MARK" => ("<mark>", "</mark>"),
        "U" => ("<u>", "</u>"),
        "CODE" => ("\u{60}", "\u{60}"),
        "A" => ("[", "]"),
        "BR" if node.next_sibling().is_some() || node.previous_sibling().is_some() => ("\n", ""),
        _ => ("", ""),
    };
    let before = out.len();
    out.push_str(left);
    let mut child = node.first_child();
    while let Some(current) = child {
        markdown(&current, out);
        child = current.next_sibling();
    }
    if !right.is_empty() && out.len() == before + left.len() {
        out.truncate(before);
        return;
    }
    out.push_str(right);
    if name == "A" {
        let href = node
            .unchecked_ref::<Element>()
            .get_attribute("href")
            .unwrap_or_default();
        out.push('(');
        out.push_str(&href.replace('(', "%28").replace(')', "%29"));
        out.push(')');
    }
}

fn selected(block: &Element) -> Result<(Selection, Range)> {
    let selection = document().get_selection()?.ok_or("Select a block first")?;
    let range = selection.get_range_at(0)?;
    if !surface(block).contains(Some(&range.common_ancestor_container()?)) {
        return Err("Selection is outside the block".into());
    }
    Ok((selection, range))
}

fn restore(selection: &Selection, range: &Range) -> Result {
    selection.remove_all_ranges()?;
    selection.add_range(range)
}

fn parent_tag(range: &Range, tag: &str) -> Result<Option<Element>> {
    let root = range.common_ancestor_container()?;
    let element = root
        .dyn_ref::<Element>()
        .cloned()
        .or_else(|| root.parent_element());
    match element {
        Some(element) => element.closest(tag),
        None => Ok(None),
    }
}

fn unwrap_mark(element: &Element) -> Result {
    while let Some(child) = element.first_child() {
        element.before_with_node_1(&child)?;
    }
    element.remove();
    Ok(())
}

pub fn link_selection(block: &Element) -> Result<(Range, String)> {
    let (_, range) = selected(block)?;
    let link = parent_tag(&range, "a")?.and_then(|el| el.get_attribute("href"));
    Ok((range.clone_range(), link.unwrap_or_default()))
}

pub fn link(block: &Element, range: &Range, href: &str) -> Result {
    focus(block)?;
    let selection = document().get_selection()?.ok_or("Select a block first")?;
    restore(&selection, range)?;
    apply(block, "link", Some(href))
}

pub fn apply(block: &Element, action: &str, url: Option<&str>) -> Result {
    let (selection, range) = selected(block)?;
    let tag = match action {
        "bold" => "strong",
        "italic" => "em",
        "strike" => "del",
        "code" => "code",
        "highlight" => "mark",
        "underline" => "u",
        "sub" => "sub",
        "sup" => "sup",
        "link" | "unlink" => "a",
        "clear" => {
            if range.collapsed() {
                return Ok(());
            }
            return insert(block, &String::from(range.to_string()));
        }
        _ => return Ok(()),
    };
    let current = parent_tag(&range, tag)?;
    let href = url.unwrap_or_default();
    if !href.is_empty() && !inline::safe_link(href) {
        return Ok(());
    }
    history::checkpoint();
    if let Some(existing) = current {
        if tag == "a" && !href.is_empty() {
            existing.set_attribute("href", href)?;
        } else {
            unwrap_mark(&existing)?;
        }
        surface(block).focus()?;
    } else if tag != "a" || !href.is_empty() {
        let wrapper = document().create_element(tag)?;
        let caret = range.collapsed();
        if caret {
            wrapper.set_text_content(Some(if tag == "a" { href } else { "\u{200b}" }));
        } else {
            let contents = range.extract_contents()?;
            wrapper.append_child(&contents)?;
        }
        if tag == "a" {
            wrapper.set_attribute("href", href)?;
        }
        range.insert_node(&wrapper)?;
        range.select_node_contents(&wrapper)?;
        if caret {
            range.collapse_with_to_start(false);
        }
        restore(&selection, &range)?;
    }
    update(block);
    Ok(())
}

pub fn insert(block: &Element, value: &str) -> Result {
    let (selection, range) = selected(block)?;
    history::checkpoint();
    range.delete_contents()?;
    let node = document().create_text_node(value);
    range.insert_node(&node)?;
    range.set_start_after(&node)?;
    range.collapse_with_to_start(true);
    restore(&selection, &range)?;
    update(block);
    Ok(())
}

pub fn split(block: &Element) -> Result {
    let (selection, range) = selected(block)?;
    history::checkpoint();
    range.delete_contents()?;
    let view = surface(block);
    range.set_end(&view, view.child_nodes().length())?;
    let rest = range.extract_contents()?;
    let new = blank(block, "paragraph")?;
    let next = surface(&new);
    next.append_child(&rest)?;
    update(block);
    update(&new);
    block.after_with_node_1(&new)?;
    focus(&new)?;
    range.select_node_contents(&next)?;
    range.collapse_with_to_start(true);
    restore(&selection, &range)?;
    outline()
}
