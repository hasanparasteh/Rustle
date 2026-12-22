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
                | "h1"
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
    } else {
        view.set_text_content(None);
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
    if right.is_empty() {
        return;
    }
    // Markdown emphasis delimiters must touch a non-space character.
    let inner = out.split_off(before + left.len());
    out.truncate(before);
    let value = inner.trim();
    if value.is_empty() {
        out.push_str(&inner);
        return;
    }
    out.push_str(&inner[..inner.len() - inner.trim_start().len()]);
    out.push_str(left);
    out.push_str(value);
    out.push_str(right);
    if name == "A" {
        let href = node
            .unchecked_ref::<Element>()
            .get_attribute("href")
            .unwrap_or_default();
        out.push('(');
        out.push_str(&inline::destination(&href));
        out.push(')');
    }
    out.push_str(&inner[inner.trim_end().len()..]);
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
    let link = parent_tag(&range, "a")?
        .or(range.clone_contents()?.query_selector("a")?)
        .and_then(|el| el.get_attribute("href"));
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
        "clear" => "*:not(br)",
        _ => return Ok(()),
    };
    let href = url.unwrap_or_default();
    if !href.is_empty() && !inline::safe_text_link(href) {
        return Ok(());
    }
    history::checkpoint();
    if tag == "a"
        && let Some(link) = parent_tag(&range, tag)?
    {
        if action == "unlink" {
            unwrap_mark(&link)?;
        } else {
            link.set_attribute("href", href)?;
        }
        update(block);
        return Ok(());
    }

    // Split at both selection boundaries. Changing part of a bold word must
    // preserve its siblings, including the text on either side of the caret.
    let view = surface(block);
    let prefix = document().create_range()?;
    prefix.select_node_contents(&view)?;
    prefix.set_end(&range.start_container()?, range.start_offset()?)?;
    let suffix = document().create_range()?;
    suffix.select_node_contents(&view)?;
    suffix.set_start(&range.end_container()?, range.end_offset()?)?;
    let before = prefix.clone_contents()?;
    let after = suffix.clone_contents()?;
    let caret = range.collapsed();
    let marker = document().create_text_node(if href.is_empty() { "\u{200b}" } else { href });
    let mut fragment: Node = if caret {
        marker.clone().into()
    } else {
        range.clone_contents()?.into()
    };

    // cloneContents leaves out the common ancestor and its formatting.
    let root = range.common_ancestor_container()?;
    let mut parent = root
        .dyn_ref::<Element>()
        .cloned()
        .or_else(|| root.parent_element());
    while let Some(element) = parent {
        if element.is_same_node(Some(&view)) {
            break;
        }
        let wrapper = element.clone_node()?;
        wrapper.append_child(&fragment)?;
        fragment = wrapper;
        parent = element.parent_element();
    }
    let middle = document().create_element("span")?;
    middle.append_child(&fragment)?;
    let remove = match action {
        "unlink" | "clear" => true,
        "link" => false,
        _ => fully_marked(&middle, tag)?,
    };
    while let Some(existing) = middle.query_selector(tag)? {
        unwrap_mark(&existing)?;
    }
    if !remove {
        let wrapper = document().create_element(tag)?;
        if tag == "a" {
            wrapper.set_attribute("href", href)?;
        }
        while let Some(child) = middle.first_child() {
            wrapper.append_child(&child)?;
        }
        middle.append_child(&wrapper)?;
    }
    view.set_text_content(None);
    view.append_child(&before)?;
    let start = view.child_nodes().length();
    while let Some(child) = middle.first_child() {
        view.append_child(&child)?;
    }
    let end = view.child_nodes().length();
    view.append_child(&after)?;
    if caret {
        range.set_start(&marker, marker.length())?;
        range.collapse_with_to_start(true);
    } else {
        range.set_start(&view, start)?;
        range.set_end(&view, end)?;
    }
    restore(&selection, &range)?;
    update(block);
    Ok(())
}

fn fully_marked(container: &Element, tag: &str) -> Result<bool> {
    let copy: Element = container.clone_node_with_deep(true)?.unchecked_into();
    let mut found = false;
    while let Some(mark) = copy.query_selector(tag)? {
        mark.remove();
        found = true;
    }
    Ok(found && copy.text_content().unwrap_or_default().trim().is_empty())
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
