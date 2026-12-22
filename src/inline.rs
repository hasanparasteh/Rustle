//! A small inline-only Markdown subset shared by the public renderer and
//! the WebAssembly editor. Never pass the source to the browser as HTML.
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

pub fn safe_link(raw: &str) -> bool {
    if raw.contains('\\') || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if raw.starts_with('#') || raw.starts_with('/') && !raw.starts_with("//") {
        return true;
    }
    url::Url::parse(raw).is_ok_and(|url| {
        matches!(url.scheme(), "https" | "http")
            && url.username().is_empty()
            && url.password().is_none()
    })
}

// Contact links are for text only. Assets and redirects keep the HTTP allowlist.
pub fn safe_text_link(raw: &str) -> bool {
    safe_link(raw)
        || (raw.starts_with("mailto:") || raw.starts_with("tel:"))
            && !raw.chars().any(|c| c.is_control() || c.is_whitespace())
            && url::Url::parse(raw).is_ok_and(|url| !url.path().is_empty())
}

#[cfg(target_arch = "wasm32")]
pub fn destination(url: &str) -> String {
    url.replace('(', "%28").replace(')', "%29")
}

pub fn render(text: &str) -> String {
    let mut result = String::new();
    for (index, paragraph) in text.split("\n\n").enumerate() {
        if index != 0 {
            result.push_str("<br><br>");
        }
        render_paragraph(paragraph, &mut result);
    }
    result
}

fn render_paragraph(text: &str, result: &mut String) {
    // Preserve blank lines in pasted text. The Markdown parser strips them.
    let body = text.trim_matches('\n');
    if text.starts_with('\n') {
        result.push_str("<br>");
    }
    let parser = Parser::new_ext(
        body,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_SUPERSCRIPT | Options::ENABLE_SUBSCRIPT,
    );
    let events = parser.filter_map(|event| match event {
        Event::InlineHtml(s) if matches!(s.as_ref(), "<u>" | "</u>" | "<mark>" | "</mark>") => {
            Some(Event::InlineHtml(s))
        }
        Event::Html(s) | Event::InlineHtml(s) => Some(Event::Text(s)),
        Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => None,
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = if safe_text_link(&dest_url) {
                dest_url
            } else {
                "#".into()
            };
            Some(Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }))
        }
        Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => None,
        Event::SoftBreak | Event::HardBreak => Some(Event::InlineHtml("<br>".into())),
        Event::Start(
            Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Subscript | Tag::Superscript,
        )
        | Event::End(
            TagEnd::Strong
            | TagEnd::Emphasis
            | TagEnd::Strikethrough
            | TagEnd::Subscript
            | TagEnd::Superscript
            | TagEnd::Link,
        )
        | Event::Text(_)
        | Event::Code(_) => Some(event),
        _ => None,
    });
    pulldown_cmark::html::push_html(result, events);
    if !body.is_empty() && text.ends_with('\n') {
        result.push_str("<br>");
    }
}

#[test]
fn renders_line_breaks_once() {
    assert_eq!(render("a\nb\n\nc"), "a<br>b<br><br>c");
    assert_eq!(
        render("\n**نام**\n\n\n🙂\n"),
        "<br><strong>نام</strong><br><br><br>🙂<br>"
    );
}
