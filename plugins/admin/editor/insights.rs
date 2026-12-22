use super::*;
use checks::Article;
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
    let site = snippet.get_attribute("data-site").unwrap_or_default();
    let base = snippet.get_attribute("data-origin").unwrap_or_default();
    let title = nonempty(input("seo_title").value(), &format!("{} · {site}", title()));
    let slug = input("slug").value();
    let url = format!("{base}/{}/{slug}", input("kind").value());
    let mut body = String::new();
    let mut headings = String::new();
    let mut article = Article::default();
    for block in units() {
        let value = text(&block).value();
        if !body.is_empty() {
            body.push_str("\n\n")
        }
        body.push_str(&value);
        let tag = kind(&block).value();
        match tag.as_str() {
            "h2" | "h3" | "h4" | "h5" | "h6" => {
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
    let fallback = nonempty(excerpt, &body.chars().take(155).collect::<String>());
    let description = nonempty(description().value(), &fallback);
    display(
        "#snippet small",
        &nonempty(input("seo_canonical").value(), &url),
    )?;
    display("#snippet h3", &title)?;
    display("#snippet p", &description)?;
    let social_title = nonempty(input("seo_socialTitle").value(), &title);
    let social_description = nonempty(input("seo_socialDescription").value(), &description);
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
