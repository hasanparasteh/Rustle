//! Public search metadata and the admin preview share the same defaults.
use crate::{content, domain::Entry, inline::safe_link};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use url::Url;

pub fn value<'a>(object: &'a Value, key: &str) -> &'a str {
    object[key].as_str().unwrap_or("").trim()
}

pub fn first<'a>(options: &[&'a str]) -> &'a str {
    options
        .iter()
        .copied()
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

pub fn social_image<'a>(site: &'a Value, entry: &'a Entry) -> &'a str {
    let fields = &entry.content.fields;
    let seo = fields.get("seo").unwrap_or(&Value::Null);
    let featured = fields.get("featured").and_then(Value::as_str).unwrap_or("");
    first(&[value(seo, "socialImage"), featured, value(site, "image")])
}

pub fn site_name(site: &Value) -> &str {
    first(&[value(site, "siteName"), "Rustle"])
}

pub fn origin(site: &Value, fallback: &str) -> String {
    let base = value(site, "baseUrl");
    if safe_link(base)
        && let Ok(url) = Url::parse(base)
    {
        return url.origin().ascii_serialization();
    }
    fallback.trim_end_matches('/').to_owned()
}

pub fn absolute(base: &str, link: &str) -> String {
    if !safe_link(link) {
        return String::new();
    }
    Url::parse(base)
        .and_then(|base| base.join(link))
        .map(String::from)
        .unwrap_or_default()
}

pub fn iso_date(updated: i64) -> String {
    OffsetDateTime::from_unix_timestamp(updated / 1000)
        .ok()
        .and_then(|t| t.format(&Rfc3339).ok())
        .unwrap_or_default()
}

pub fn hidden(site: &Value, entry: &Entry) -> bool {
    site["noindex"] == true
        || site[format!("{}Noindex", entry.kind)] == true
        || entry
            .content
            .fields
            .get("seo")
            .is_some_and(|s| s["noindex"] == true)
}

pub mod templates;
pub use templates::summary;

pub struct Metadata {
    pub title: String,
    pub description: String,
    pub canonical: String,
    pub social_title: String,
    pub social_description: String,
    pub image: String,
    pub author: String,
}

impl Metadata {
    pub fn video_urls(&self, base: &str, block: &content::Block) -> Option<(String, String)> {
        if block.kind != "video" {
            return None;
        }
        let video = absolute(base, &block.url);
        let poster = absolute(base, &block.media.poster);
        let image = first(&[&poster, &self.image]);
        if video.is_empty() || image.is_empty() {
            return None;
        }
        Some((video, image.to_owned()))
    }

    pub fn new(site: &Value, base: &str, path: &str, entry: &Entry) -> Self {
        let fields = &entry.content.fields;
        let seo = fields.get("seo").unwrap_or(&Value::Null);
        let kind = &entry.kind;
        let name = site_name(site);
        let author = first(&[value(seo, "author"), value(site, "author"), name]);
        let text = summary(&entry.content.body, 155);
        let excerpt = first(&[
            fields.get("excerpt").and_then(Value::as_str).unwrap_or(""),
            &text,
            value(site, "description"),
        ]);
        let vars = templates::Variables {
            title: &entry.content.title,
            site: name,
            separator: first(&[value(site, "separator"), "·"]),
            excerpt,
            author,
            year: &OffsetDateTime::now_utc().year().to_string(),
        };
        let default_title = if path == "/" {
            "%%site%%"
        } else {
            templates::DEFAULT_TITLE
        };
        let title = vars.expand(first(&[
            value(seo, "title"),
            value(site, &format!("{kind}Title")),
            default_title,
        ]));
        let description = vars.expand(first(&[
            value(seo, "description"),
            value(site, &format!("{kind}Description")),
            templates::DEFAULT_DESCRIPTION,
        ]));
        let canonical = absolute(base, value(seo, "canonical"));
        Self {
            canonical: if canonical.is_empty() {
                absolute(base, path)
            } else {
                canonical
            },
            social_title: first(&[value(seo, "socialTitle"), &title]).to_owned(),
            social_description: first(&[value(seo, "socialDescription"), &description]).to_owned(),
            image: absolute(base, social_image(site, entry)),
            title,
            description,
            author: author.to_owned(),
        }
    }

    pub fn graph(&self, site: &Value, base: &str, entry: &Entry) -> Value {
        let seo = entry.content.fields.get("seo").unwrap_or(&Value::Null);
        let name = site_name(site);
        let url = &self.canonical;
        let website = format!("{base}/#website");
        let publisher = format!("{base}/#publisher");
        let page = format!("{url}#webpage");
        let mut identity = json!({"@id":publisher,"@type":if site["entity"]=="Person"{"Person"}else{"Organization"},
            "name":first(&[value(site,"organization"),name]),"url":base});
        let business = value(site, "business");
        if !business.is_empty() {
            identity["@type"] = business.into();
            identity["address"] = json!({"@type":"PostalAddress","streetAddress":value(site,"street"),
                "addressLocality":value(site,"city"),"addressRegion":value(site,"region"),
                "postalCode":value(site,"zip"),"addressCountry":value(site,"country")});
            identity["telephone"] = value(site, "telephone").into();
            identity["openingHours"] = value(site, "hours").into();
        }
        let logo = absolute(base, value(site, "logo"));
        if !logo.is_empty() {
            identity["logo"] = logo.into()
        }
        let profiles = value(site, "profiles")
            .lines()
            .filter(|s| safe_link(s) && s.starts_with("https://"))
            .collect::<Vec<_>>();
        if !profiles.is_empty() {
            identity["sameAs"] = json!(profiles)
        }
        let mut graph = vec![
            identity,
            json!({"@type":"WebSite","@id":website,"url":format!("{base}/"),"name":name,
                "description":value(site,"description"),"publisher":{"@id":publisher}}),
        ];
        let single = !entry.slug.is_empty();
        let kind = if !single {
            "CollectionPage"
        } else {
            first(&[value(seo, "pageType"), "WebPage"])
        };
        let mut web = json!({"@type":kind,"@id":page,"url":url,"name":self.title,"description":self.description,
            "isPartOf":{"@id":website},"inLanguage":first(&[value(site,"language"),"en"])});
        if single {
            let trail = format!("{url}#breadcrumb");
            web["breadcrumb"] = json!({"@id":trail});
            let crumbs = [
                (first(&[value(site, "home"), "Home"]), format!("{base}/")),
                (
                    if entry.kind == "posts" {
                        "Posts"
                    } else {
                        "Pages"
                    },
                    format!("{base}/{}", entry.kind),
                ),
                (&entry.content.title, url.clone()),
            ];
            let items=crumbs.iter().enumerate().map(|(i,(label,link))|
                json!({"@type":"ListItem","position":i+1,"name":label,"item":link})
            ).collect::<Vec<_>>();
            graph.push(json!({"@type":"BreadcrumbList","@id":trail,"itemListElement":items}));
            let modified = iso_date(entry.updated);
            web["dateModified"] = modified.clone().into();
            let article = first(&[
                value(seo, "articleType"),
                if entry.kind == "posts" {
                    "BlogPosting"
                } else {
                    "none"
                },
            ]);
            if article != "none" {
                let mut post = json!({"@type":article,"@id":format!("{url}#article"),"headline":entry.content.title,
                    "publisher":{"@id":publisher},"mainEntityOfPage":{"@id":page},"dateModified":modified,
                    "author":{"@type":"Person","name":self.author},"wordCount":entry.content.body.split_whitespace().count()});
                if !self.image.is_empty() {
                    post["image"] = self.image.clone().into()
                }
                if !value(seo, "published").is_empty() {
                    post["datePublished"] = seo["published"].clone()
                }
                graph.push(post);
            }
            let mut faq = Vec::new();
            let mut steps = Vec::new();
            for b in content::blocks(&entry.content).unwrap_or_default() {
                if let Some((video, thumbnail)) = self.video_urls(base, &b) {
                    graph.push(json!({"@type":"VideoObject","name":self.title,"description":self.description,
                        "contentUrl":video,"thumbnailUrl":thumbnail,
                        "uploadDate":first(&[value(seo,"published"),&modified])}));
                }
                if b.label.is_empty() || b.text.is_empty() {
                    continue;
                }
                match b.kind.as_str(){
                    "faq"=>faq.push(json!({"@type":"Question","name":b.label,"acceptedAnswer":{"@type":"Answer","text":b.text}})),
                    "howto"=>steps.push(json!({"@type":"HowToStep","name":b.label,"text":b.text})),
                    _=>{}
                }
            }
            if !faq.is_empty() {
                web["@type"] = "FAQPage".into();
                web["mainEntity"] = json!(faq)
            }
            if !steps.is_empty() {
                graph.push(json!({"@type":"HowTo","name":entry.content.title,"step":steps}))
            }
        }
        graph.push(web);
        json!({"@context":"https://schema.org","@graph":graph})
    }
}

#[cfg(feature = "site")]
mod head;
#[cfg(feature = "site")]
pub use head::{head, script_json};
