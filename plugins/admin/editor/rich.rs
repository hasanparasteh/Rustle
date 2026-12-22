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

pub(super) fn markdown(node: &Node, out: &mut String) {
    if node.node_type() == Node::TEXT_NODE {
        if let Some(value) = node.node_value() {
            out.extend(value.chars().filter(|&ch| ch != '\u{200b}'));
        }
        return;
    }
    let name = node.node_name();
    let link = node
        .dyn_ref::<Element>()
        .filter(|_| name == "A")
        .and_then(|a| a.get_attribute("href"))
        .filter(|href| inline::safe_text_link(href));
    let (left, right) = match name.as_str() {
        "SCRIPT" | "STYLE" | "IFRAME" | "SVG" | "MATH" | "OBJECT" | "TEMPLATE" | "NOSCRIPT" => {
            return;
        }
        "P" | "DIV" | "BLOCKQUOTE" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6"
            if !out.trim_end().is_empty() =>
        {
            out.truncate(out.trim_end().len());
            ("\n\n", "")
        }
        "LI" | "TR" if !out.is_empty() => ("\n", ""),
        "TD" | "TH" if node.previous_sibling().is_some() => ("\t", ""),
        "STRONG" | "B" => ("**", "**"),
        "I" | "EM" => ("*", "*"),
        "DEL" | "S" | "STRIKE" => ("~~", "~~"),
        "SUP" => ("^", "^"),
        "SUB" => ("~", "~"),
        "MARK" => ("<mark>", "</mark>"),
        "U" => ("<u>", "</u>"),
        "CODE" => ("\u{60}", "\u{60}"),
        "A" if link.is_some() => ("[", "]"),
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
    if let Some(href) = link {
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
    insert_node(block, document().create_text_node(value).into())
}

pub(super) fn insert_node(block: &Element, node: Node) -> Result {
    let (selection, range) = selected(block)?;
    history::checkpoint();
    range.delete_contents()?;
    let end = node.last_child().unwrap_or_else(|| node.clone());
    range.insert_node(&node)?;
    range.set_start_after(&end)?;
    range.collapse_with_to_start(true);
    restore(&selection, &range)?;
    update(block);
    list::update(block)
}

pub fn split(block: &Element) -> Result {
    let (selection, range) = selected(block)?;
    history::checkpoint();
    range.delete_contents()?;
    let view = surface(block);
    range.set_end(&view, view.child_nodes().length())?;
    let rest = range.extract_contents()?;
    let new = blank(block, "paragraph")?;
    list::set_group(&new, list::group(block))?;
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

pub fn place(block: &Element, at_end: bool) -> Result {
    focus(block)?;
    if enabled(block) {
        let selection = document().get_selection()?.ok_or("Missing selection")?;
        selection.select_all_children(&surface(block))?;
        if at_end {
            selection.collapse_to_end()?;
        } else {
            selection.collapse_to_start()?;
        }
    } else if !text(block).hidden() {
        let offset = if at_end { text(block).text_length() } else { 0 };
        text(block).set_selection_range(offset, offset)?;
    }
    Ok(())
}

// The browser handles navigation within a contenteditable. Cross into
// another block only when there is no text or line break left on that side.
pub fn cross_boundary(block: &Element, key: &str) -> Result<bool> {
    let (selection, caret) = selected(block)?;
    if !caret.collapsed() {
        return Ok(false);
    }
    let previous = matches!(key, "ArrowUp" | "Backspace");
    let start = caret.start_container()?;
    let offset = caret.start_offset()?;
    if let Some(text) = start.dyn_ref::<web_sys::Text>()
        && (previous && offset > 0 || !previous && offset < text.length())
    {
        return Ok(false);
    }
    let other = if previous {
        block.previous_element_sibling()
    } else {
        block.next_element_sibling()
    };
    let Some(other) = other else { return Ok(false) };
    let edge = document().create_range()?;
    edge.select_node_contents(&surface(block))?;
    if previous {
        edge.set_end(&start, offset)?;
    } else {
        edge.set_start(&start, offset)?;
    }
    let rest = edge.clone_contents()?;
    if rest
        .text_content()
        .is_some_and(|s| !s.trim_matches('\u{200b}').is_empty())
        || rest.query_selector("br")?.is_some()
    {
        return Ok(false);
    }
    if matches!(key, "ArrowUp" | "ArrowDown") {
        place(&other, previous)?;
        return Ok(true);
    }

    let (left, right) = if previous {
        (&other, block)
    } else {
        (block, &other)
    };
    if kind(left).value() != "paragraph"
        || kind(right).value() != "paragraph"
        || locked(left)
        || locked(right)
        || list::group(left) != list::group(right)
        || !field::<HtmlInputElement>(right, "block_anchor")
            .value()
            .is_empty()
    {
        return Ok(false);
    }
    history::checkpoint();
    let first = surface(left);
    let second = surface(right);
    // Keep typing at the join outside the inline styles on either side.
    let join = document().create_text_node("\u{200b}");
    first.append_child(&join)?;
    while let Some(node) = second.first_child() {
        first.append_child(&node)?;
    }
    right.remove();
    update(left);
    focus(left)?;
    caret.set_start(&join, 1)?;
    caret.collapse_with_to_start(true);
    restore(&selection, &caret)?;
    outline()?;
    Ok(true)
}
