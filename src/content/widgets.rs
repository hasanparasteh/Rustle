use super::*;
use crate::{
    application::{Cms, Error},
    domain::Summary,
    seo::{self, value},
};
use serde_json::Value;

pub(super) struct Widgets<'a> {
    pub blocks: &'a [Block],
    pub content: &'a Content,
    pub site: &'a Value,
    pub updated: i64,
    pub posts: Vec<Summary>,
    pub pages: Vec<Summary>,
}

pub(super) async fn list(
    db: &Cms,
    blocks: &[Block],
    widget: &str,
    kind: &str,
) -> Result<Vec<Summary>, Error> {
    // All instances on a page share one public query. Never use an admin list here.
    if blocks.iter().any(|b| b.kind == widget) {
        db.list(kind, false, 0).await
    } else {
        Ok(Vec::new())
    }
}

impl Widgets<'_> {
    pub fn render(&self, block: &Block) -> Option<Html> {
        let fields = &self.content.fields;
        let field = |key: &str| fields.get(key).and_then(Value::as_str).unwrap_or_default();
        let meta = fields.get("seo").unwrap_or(&Value::Null);
        let name = seo::site_name(self.site);
        let title = block.text.trim();
        Some(match block.kind.as_str() {
            "toc" => html! { nav.toc { ol {
                @for (id, heading) in self.blocks.iter().enumerate().filter(|(_, b)| b.heading()) {
                    li { a href=(format!("#{}", heading.id(id).unwrap_or_default())) { (heading.text) } }
                }
            }}},
            "latest-posts" | "page-list" => {
                let (kind, items) = if block.kind == "page-list" {
                    ("pages", &self.pages)
                } else {
                    ("posts", &self.posts)
                };
                let limit = title.parse::<usize>().unwrap_or(10).clamp(1, 50);
                html! { nav.widget { ul {
                    @for item in items.iter().take(limit) {
                        li { a href=(format!("/{kind}/{}",item.slug)) { (item.title) } }
                    }
                }}}
            }
            "site-title" => html! {a href="/" { (name) }},
            "site-logo" => {
                let logo = value(self.site, "logo");
                html! { @if safe_link(logo) {a href="/" { img src=(logo) alt=(name); }} }
            }
            "site-description" => html! {p{(value(self.site,"description"))}},
            "home-link" => {
                html! {a href="/"{(seo::first(&[title, value(self.site,"home"), "Home"]))}}
            }
            "feed-link" => html! {
                @if self.site["rss"]!=false {a href="/rss.xml" {(seo::first(&[title,"RSS"]))}}
            },
            "post-title" => html! {h2{(self.content.title)}},
            "post-author" => {
                html! {span{(seo::first(&[value(meta,"author"),value(self.site,"author"),name]))}}
            }
            "post-excerpt" => html! {p{(field("excerpt"))}},
            "post-image" => html! {
                @if safe_link(field("featured")) { img src=(field("featured")) alt=(field("alt")); }
            },
            "post-date" => {
                let updated = seo::iso_date(self.updated);
                let date = seo::first(&[value(meta, "published"), &updated]);
                html! {time datetime=(date){(date.get(..10).unwrap_or(date))}}
            }
            "word-count" => html! {span{(self.content.body.split_whitespace().count())}},
            "custom-field" => match fields.get(title).unwrap_or(&Value::Null) {
                Value::String(text) => html! {(text)},
                value @ (Value::Number(_) | Value::Bool(_)) => html! {(value)},
                _ => html! {},
            },
            _ => return None,
        })
    }
}
