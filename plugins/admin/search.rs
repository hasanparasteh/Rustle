use super::*;
use crate::{
    http::database_error,
    seo::{self, value},
};
use axum::Json;

#[path = "audit.rs"]
mod audit;

type Controls = &'static [(&'static str, &'static str)];
const SECTIONS: &[(&str, Controls)] = &[
    (
        "Site identity",
        &[
            ("siteName", "Site name"),
            ("headline", "Home heading"),
            ("baseUrl", "Public URL"),
            ("description", "Site description"),
            ("author", "Author"),
            ("language", "Language"),
            ("locale", "Locale"),
            ("home", "Home label"),
            ("separator", "Title separator"),
        ],
    ),
    (
        "Search templates",
        &[
            ("postsTitle", "Post title"),
            ("postsDescription", "Post description"),
            ("pagesTitle", "Page title"),
            ("pagesDescription", "Page description"),
        ],
    ),
    (
        "Organization & profiles",
        &[
            ("organization", "Organization"),
            ("logo", "Logo URL"),
            ("image", "Default social image"),
            ("twitter", "X account"),
            ("profiles", "Profile URLs"),
        ],
    ),
    (
        "Local business",
        &[
            ("business", "Business type"),
            ("street", "Street"),
            ("city", "City"),
            ("region", "Region"),
            ("zip", "Postal code"),
            ("country", "Country"),
            ("telephone", "Telephone"),
            ("hours", "Opening hours"),
        ],
    ),
    (
        "Site verification",
        &[
            ("google", "Google"),
            ("bing", "Bing"),
            ("yandex", "Yandex"),
            ("pinterest", "Pinterest"),
            ("baidu", "Baidu"),
            ("ahrefs", "Ahrefs"),
        ],
    ),
    (
        "Crawling & feeds",
        &[
            ("robots", "Extra robots.txt directives"),
            ("rssBefore", "Before RSS excerpt"),
            ("rssAfter", "After RSS excerpt"),
        ],
    ),
];

const FLAGS: &[(&str, &str, bool)] = &[
    ("noindex", "Hide the whole site from search", false),
    ("postsNoindex", "Exclude posts", false),
    ("pagesNoindex", "Exclude pages", false),
    ("schema", "JSON-LD", true),
    ("breadcrumbs", "Breadcrumbs", true),
    ("openGraph", "Open Graph", true),
    ("xCards", "X Cards", true),
    ("slack", "Slack previews", true),
    ("sitemap", "XML sitemaps", true),
    ("llms", "llms.txt", true),
    ("rss", "RSS", true),
    ("news", "News sitemap", false),
    ("video", "Video sitemap", false),
];

fn controls(site: &Value) -> Markup {
    let redirects = site["redirects"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| {
            let status = rule["status"]
                .as_u64()
                .or_else(|| rule["code"].as_u64())
                .unwrap_or(301);
            format!("{status} {} {}", value(rule, "from"), value(rule, "to"))
        })
        .collect::<Vec<_>>()
        .join("\n");
    html! {
        @for (title,controls) in SECTIONS{
            details open[*title=="Site identity"]{
                summary{(t(title))}
                @if *title=="Search templates"{
                    code dir="ltr"{"%%title%%  %%site%%  %%sep%%  %%excerpt%%  %%author%%  %%year%%"}
                }
                @if *title=="Organization & profiles"{
                    label{(t("Entity"))
                        select name="site_entity"{
                            @for item in ["Organization","Person"]{
                                option value=(item) selected[site["entity"]==item]{(t(item))}
                            }
                        }
                    }
                }
                div.seo-grid{
                    @for (key,label) in *controls{
                        label{
                            (t(label))
                            @if matches!(*key,"robots"|"profiles"|"description"){
                                textarea dir="auto" rows="3" name=(format!("site_{key}")){(value(site,key))}
                            }@else{
                                input dir="auto" name=(format!("site_{key}")) value=(value(site,key))
                                    type=(if *key=="baseUrl"{"url"}else{"text"}) maxlength="2048";
                            }
                        }
                    }
                }
            }
        }
        details{
            summary{(t("Features & indexing"))}
            div.seo-grid{
                @for (key,label,default) in FLAGS{
                    label{
                        input type="checkbox" name=(format!("flag_{key}")) checked[site[*key].as_bool().unwrap_or(*default)];
                        (t(label))
                    }
                }
            }
        }
        details{
            summary{(t("Redirects"))}
            p{(t("One rule per line. Use 301, 302, 307, 308, 410 or 451."))}
            textarea name="redirects" rows="6" dir="ltr" placeholder="301 /old/* /posts/$1&#10;410 /retired"{(redirects)}
        }
    }
}

pub async fn view(db: &Cms, user: &User, view: &View) -> Api<Markup> {
    let site = db
        .setting::<Value>("seo")
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!({}));
    let inventory = matches!(view.status.as_str(), "audit" | "notified");
    let rows = if inventory {
        audit::list(db, user, view, &site).await?
    } else {
        html! {}
    };
    Ok(html! {
        section{
            div.bar{
                h1{(t("SEO"))}
                a.file href=(if inventory{"/admin?view=seo"}else{"/admin?view=seo&status=audit"}){
                    (t(if inventory{"Settings"}else{"Content audit"}))
                }
            }
            @if view.status == "notified" {
                p role="status" { (t("IndexNow accepted the URL.")) }
            }
            @if inventory{(rows)}@else{
                form #seo-settings method="post" action="/admin"{
                    (csrf(user))
                    (controls(&site))
                    button.primary name="action" value="search-settings"{(t("Save settings"))}
                }
                details{
                    summary{(t("Import & export"))}
                    p{(t("Copy the current JSON or replace it with an exported configuration."))}
                    form method="post" action="/admin"{
                        (csrf(user))
                        textarea name="config" rows="10" dir="ltr"{(serde_json::to_string_pretty(&site).unwrap_or_default())}
                        button name="action" value="search-import"{(t("Import configuration"))}
                    }
                }
            }
        }
    })
}

fn parse_rules(text: &str) -> Api<Vec<Value>> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut parts = line.split_whitespace();
            let status = parts
                .next()
                .and_then(|s| s.parse::<u16>().ok())
                .ok_or(BAD)?;
            let from = parts.next().ok_or(BAD)?;
            let to = parts.next().unwrap_or_default();
            if parts.next().is_some() {
                return Err(BAD);
            }
            Ok(json!({"status":status,"from":from,"to":to}))
        })
        .collect()
}

pub async fn save(db: &Cms, fields: &Fields) -> Api<Response> {
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    if get("action") == "search-quick" {
        return audit::quick(db, fields).await;
    }
    let settings = if get("action") == "search-import" {
        serde_json::from_str(get("config")).map_err(|_| BAD)?
    } else {
        let mut settings = db
            .setting::<super::super::Settings>("seo")
            .await
            .map_err(database_error)?
            .unwrap_or_default();
        for (name, value) in fields {
            if let Some(key) = name.strip_prefix("site_") {
                settings.insert(key.into(), value.trim().into());
            }
        }
        for (key, _, _) in FLAGS {
            settings.insert(
                (*key).into(),
                fields.contains_key(&format!("flag_{key}")).into(),
            );
        }
        settings.insert(
            "redirects".into(),
            Value::Array(parse_rules(get("redirects"))?),
        );
        settings
    };
    let _ = super::super::set_seo(State(db.clone()), Json(settings)).await?;
    Ok(Redirect::to("/admin?view=seo").into_response())
}
