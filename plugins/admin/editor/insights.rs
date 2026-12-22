use super::*;
use checks::Article;
#[path = "../../../src/seo/templates.rs"]
mod templates;
use std::cell::Cell;
thread_local!(static PENDING:Cell<bool>=const{Cell::new(true)});

pub fn changed() {
    PENDING.set(true)
}

fn input(key: &str) -> HtmlInputElement {
    field(&by_id("editor"), key)
}
fn description() -> HtmlTextAreaElement {
    field(&by_id("editor"), "seo_description")
}
fn title() -> String {
    by_id("title")
        .unchecked_into::<HtmlTextAreaElement>()
        .value()
}

fn nonempty(value: String, fallback: &str) -> String {
    if value.trim().is_empty() {
        fallback.to_owned()
    } else {
        value
    }
}

fn display(selector: &str, value: &str) -> Result {
    if let Some(node) = document().query_selector(selector)? {
        node.set_text_content(Some(value))
    }
    Ok(())
}

fn show_image(selector: &str, src: &str) -> Result {
    if let Some(node) = document().query_selector(selector)? {
        if inline::safe_link(src) && (src.starts_with("/media/") || src.starts_with("https://")) {
            if node.get_attribute("src").as_deref() != Some(src) {
                node.set_attribute("src", src)?;
            }
        } else {
            node.remove_attribute("src")?;
        }
    }
    Ok(())
}

pub fn suggest() -> Result {
    let summary = units()
        .iter()
        .map(|block| text(block).value())
        .collect::<Vec<_>>()
        .join(" ");
    let excerpt = field::<HtmlTextAreaElement>(&by_id("editor"), "excerpt").value();
    description().set_value(
        &nonempty(excerpt, &summary)
            .chars()
            .take(155)
            .collect::<String>(),
    );
    input("seo_title").set_value(&title());
    autosave::changed();
    update()
}

fn update() -> Result {
    let snippet = by_id("snippet");
    let attr = |name| snippet.get_attribute(name).unwrap_or_default();
    let site = attr("data-site");
    let base = attr("data-origin");
    let slug = input("slug").value();
    let url = format!("{base}/{}/{slug}", input("kind").value());
    let mut body = String::new();
    let mut headings = String::new();
    let mut article = Article::default();
    if let Some(proof) = document().get_element_by_id("proof") {
        body = proof.unchecked_ref::<HtmlElement>().inner_text();
        let nodes = proof.query_selector_all("h1,h2,h3,h4,h5,h6")?;
        for i in 0..nodes.length() {
            if let Some(text) = nodes.get(i).and_then(|node| node.text_content()) {
                headings.push_str(&text);
                headings.push('\n');
            }
        }
        article.missing_alt = proof
            .query_selector_all(r#"img:not([alt]),img[alt=""]"#)?
            .length() as usize;
        article.internal = proof.query_selector(r#"a[href^="/"]"#)?.is_some();
        article.external = proof.query_selector(r#"a[href^="http"]"#)?.is_some();
    }
    for block in units() {
        let value = text(&block).value();
        if !body.is_empty() {
            body.push_str("\n\n")
        }
        let label = field::<HtmlInputElement>(&block, "block_label").value();
        if !label.is_empty() {
            body.push_str(&label);
            body.push('\n');
        }
        body.push_str(&value);
        let tag = kind(&block).value();
        match tag.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                headings.push_str(&value);
                headings.push('\n');
            }
            "image" | "gallery" | "cover" | "media-text" => {
                let alt = field::<HtmlInputElement>(&block, "block_alt");
                if alt.value().is_empty() {
                    article.missing_alt += 1
                }
            }
            "button" | "file" | "embed" | "more" => {
                let link = field::<HtmlInputElement>(&block, "block_url").value();
                article.internal |= link.starts_with('/');
                article.external |= link.starts_with("http");
            }
            _ => {}
        }
    }
    let excerpt = field::<HtmlTextAreaElement>(&by_id("editor"), "excerpt").value();
    let fallback = nonempty(templates::summary(&body, 155), &attr("data-summary"));
    let vars = templates::Variables {
        title: &title(),
        site: &site,
        separator: &nonempty(attr("data-separator"), "·"),
        author: &nonempty(
            input("seo_author").value(),
            &nonempty(attr("data-author"), &site),
        ),
        year: &attr("data-year"),
        excerpt: &nonempty(excerpt, &fallback),
    };
    let default_title = nonempty(attr("data-title"), templates::DEFAULT_TITLE);
    let default_description = nonempty(attr("data-description"), templates::DEFAULT_DESCRIPTION);
    let title = vars.expand(&nonempty(input("seo_title").value(), &default_title));
    let description = vars.expand(&nonempty(description().value(), &default_description));
    display(
        "#snippet small",
        &nonempty(input("seo_canonical").value(), &url),
    )?;
    display("#snippet h3", &title)?;
    display("#snippet p", &description)?;
    let social_title = nonempty(input("seo_socialTitle").value(), &title);
    let social_description = nonempty(input("seo_socialDescription").value(), &description);
    let featured = nonempty(input("featured").value(), &attr("data-image"));
    let image = nonempty(input("seo_socialImage").value(), &featured);
    show_image("#social-preview img", &image)?;
    show_image(
        "#x-preview img",
        &nonempty(input("seo_xImage").value(), &image),
    )?;
    display("#social-preview strong", &social_title)?;
    display("#social-preview p", &social_description)?;
    display(
        "#x-preview strong",
        &nonempty(input("seo_xTitle").value(), &social_title),
    )?;
    display(
        "#x-preview p",
        &nonempty(input("seo_xDescription").value(), &social_description),
    )?;
    let review = Article {
        body: &body,
        slug: &slug,
        description: &description,
        title: &title,
        headings: &headings,
        focus: &input("seo_focus").value(),
        synonyms: &input("seo_synonyms").value(),
        related: &input("seo_related").value(),
        cornerstone: input("seo_cornerstone").checked(),
        ..article
    }
    .review();
    let score = review.checks.iter().filter(|(_, ok)| *ok).count();
    display(
        "[data-stat=checks]",
        &format!("{score}/{}", review.checks.len()),
    )?;
    display("[data-stat=words]", &review.words.to_string())?;
    display("[data-stat=mentions]", &review.mentions.to_string())?;
    display(
        "[data-stat=ease]",
        &review
            .ease
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into()),
    )?;
    let nodes = by_id("checks").children();
    for i in 0..nodes.length() {
        let node: HtmlElement = nodes.item(i).unwrap().unchecked_into();
        let check = review.checks.get(i as usize);
        node.set_hidden(check.is_none());
        if let Some((_, ok)) = check {
            node.set_class_name(if *ok { "good" } else { "review" })
        }
    }
    Ok(())
}

pub fn start() -> Result {
    let Some(pane) = document().get_element_by_id("seo-inspector") else {
        return Ok(());
    };
    // Metadata-only sessions have no block editor or autosave listener.
    if document().get_element_by_id("proof").is_some() {
        let listener = Closure::<dyn Fn()>::new(changed);
        pane.add_event_listener_with_callback("input", listener.as_ref().unchecked_ref())?;
        listener.forget();
    }
    let timer = Closure::<dyn Fn()>::new(move || {
        if pane.has_attribute("open")
            && PENDING.replace(false)
            && let Err(error) = update()
        {
            web_sys::console::warn_1(&error)
        }
    });
    web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(
            timer.as_ref().unchecked_ref(),
            750,
        )?;
    timer.forget();
    Ok(())
}
