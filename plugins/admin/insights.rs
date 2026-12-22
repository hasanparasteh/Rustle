use super::checks::{Article, Review};
use super::*;
use crate::http::database_error;
use crate::{
    content,
    domain::Entry,
    seo::{self, Metadata, value},
};

const FLAGS: &[(&str, &str)] = &[
    ("cornerstone", "Cornerstone content"),
    ("noindex", "noindex"),
    ("nofollow", "nofollow"),
    ("noarchive", "noarchive"),
    ("nosnippet", "nosnippet"),
    ("noimageindex", "noimageindex"),
    ("notranslate", "notranslate"),
];

pub fn update(content: &mut Content, fields: &Fields) {
    let mut seo = content
        .fields
        .get("seo")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (name, value) in fields {
        if let Some(key) = name.strip_prefix("seo_") {
            if value.trim().is_empty() {
                seo.remove(key);
            } else {
                seo.insert(key.into(), value.trim().into());
            }
        }
    }
    for (key, _) in FLAGS {
        let selected = fields.contains_key(&format!("seo_{key}"));
        if selected || seo.contains_key(*key) {
            seo.insert((*key).into(), selected.into());
        }
    }
    if !seo.is_empty() {
        content.fields.insert("seo".into(), Value::Object(seo));
    }
}

fn report(content: &Content, slug: &str, meta: &Metadata) -> Review {
    let seo = content.fields.get("seo").unwrap_or(&Value::Null);
    let mut headings = String::new();
    let mut article = Article {
        body: &content.body,
        slug,
        title: &meta.title,
        description: &meta.description,
        focus: value(seo, "focus"),
        synonyms: value(seo, "synonyms"),
        related: value(seo, "related"),
        cornerstone: seo["cornerstone"] == true,
        ..Default::default()
    };
    for block in content::blocks(content).unwrap_or_default() {
        match block.kind.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                headings.push_str(&block.text);
                headings.push('\n');
            }
            "image" | "gallery" | "cover" | "media-text" if block.alt.is_empty() => {
                article.missing_alt += 1
            }
            "button" | "file" | "embed" | "more" => {
                article.internal |= block.url.starts_with('/');
                article.external |= block.url.starts_with("http");
            }
            _ => {}
        }
    }
    article.headings = &headings;
    article.review()
}

async fn related(db: &Cms, entry: &Entry) -> Api<Markup> {
    let mut candidates = Vec::new();
    let title = entry.content.title.to_lowercase();
    let words = title
        .split_whitespace()
        .filter(|w| w.chars().count() > 2)
        .take(16)
        .collect::<Vec<_>>();
    for kind in ["posts", "pages"] {
        for row in db.list(kind, false, 0).await.map_err(api_error)? {
            let path = format!("/{kind}/{}", row.slug);
            if kind == entry.kind && row.slug == entry.slug || entry.content.body.contains(&path) {
                continue;
            }
            let other = row.title.to_lowercase();
            let matches = words.iter().filter(|w| other.contains(**w)).count();
            candidates.push((matches, path, row.title));
        }
    }
    candidates.sort_by_key(|(score, _, _)| std::cmp::Reverse(*score));
    Ok(html! {
        @if !candidates.is_empty(){
            details #related-links{
                summary{(t("Internal link suggestions"))}
                @for (_,path,title) in candidates.iter().take(5){
                    button type="button" data-related=(path) {(title)}
                    small dir="ltr"{(path)}
                }
            }
        }
    })
}

pub async fn metadata(db: &Cms, entry: &Entry, editable: bool) -> Api<Markup> {
    let site = db
        .setting::<Value>("seo")
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    let base = seo::origin(
        &site,
        &std::env::var("RUSTLE_SITE_URL").unwrap_or_else(|_| "http://127.0.0.1:4000".into()),
    );
    let content = &entry.content;
    let seo = content.fields.get("seo").unwrap_or(&Value::Null);
    let path = format!("/{}/{}", entry.kind, entry.slug);
    let meta = Metadata::new(&site, &base, &path, entry);
    let review = report(content, &entry.slug, &meta);
    let score = review.checks.iter().filter(|(_, ok)| *ok).count();
    let suggestions = if editable {
        related(db, entry).await?
    } else {
        html! {}
    };
    let text = |key: &str, label: &str| {
        html! {
            label{
                (t(label))
                input name=(format!("seo_{key}")) value=(value(seo,key)) dir="auto" maxlength="1024";
            }
        }
    };
    let choice = |key: &str, label: &str, options: &[&str]| {
        html! {
            label{(t(label))
                select name=(format!("seo_{key}")){
                    option value=""{(t("Default"))}
                    @for item in options{
                        option value=(item) selected[*item==value(seo,key)]{(item)}
                    }
                }
            }
        }
    };
    Ok(html! {
        details #seo-inspector {
            summary{(t("SEO"))}
            (text("focus","Focus keyphrase"))
            (text("synonyms","Synonyms"))
            (text("related","Related keyphrases"))
            (text("title","SEO title"))
            label{
                (t("Meta description"))
                textarea name="seo_description" rows="4" dir="auto" maxlength="2048"{(value(seo,"description"))}
            }
            @if editable{
                button type="button" data-do="suggest" {(t("Use title and excerpt"))}
            }
            label.preview-mode { input type="checkbox" id="desktop-snippet"; (t("Desktop preview")) }
            div #snippet data-site=(seo::site_name(&site)) data-origin=(base)
                data-year=(OffsetDateTime::now_utc().year()) data-author=(value(&site,"author"))
                data-title=(value(&site,&format!("{}Title",entry.kind)))
                data-description=(value(&site,&format!("{}Description",entry.kind)))
                data-summary=(value(&site,"description")) data-separator=(value(&site,"separator"))
                data-image=(value(&site,"image")) {
                small dir="ltr"{(meta.canonical)}
                h3 dir="auto"{(meta.title)}
                p dir="auto"{(meta.description)}
            }
            details{
                summary{(t("Analysis & readability"))}
                div #score{
                    span data-stat="checks"{(score) "/" (review.checks.len())}
                    " · " span data-stat="words"{(review.words)} " " (t("words"))
                    " · " span data-stat="mentions"{(review.mentions)} " " (t("mentions"))
                    small{"Flesch " span data-stat="ease"{(review.ease.map(|n|n.to_string()).unwrap_or_else(||"—".into()))}}
                }
                ul #checks{
                    @for (i,(hint,ok)) in review.checks.iter().enumerate(){
                        li data-review=(i) class=(if *ok{"good"}else{"review"}){(t(hint))}
                    }
                    @if review.ease.is_none(){
                        @for (i,name) in ["Prefer active sentences","Connect ideas with transitions","Keep English easy to read","Review potentially exclusionary wording"].iter().enumerate(){
                            li hidden data-review=(review.checks.len()+i) {(t(name))}
                        }
                    }
                }
            }
            (suggestions)
            details{
                summary{(t("Social previews"))}
                @for (key,label) in [("socialTitle","Social title"),("socialDescription","Social description"),("socialImage","Social image"),
                    ("xTitle","X title"),("xDescription","X description"),("xImage","X image")]{
                    (text(key,label))
                    @if editable && matches!(key, "socialImage" | "xImage") {
                        button type="button" data-do=(format!("seo_{key}")){(t("Choose image"))}
                    }
                }
                div #social-preview{
                    small dir="ltr" { "Open Graph" }
                    img loading="lazy" alt="" src=[(!meta.image.is_empty()).then_some(&meta.image)];
                    strong{(meta.social_title)}
                    p{(meta.social_description)}
                }
                @let x_image = seo::absolute(&base,value(seo,"xImage"));
                @let x_image = seo::first(&[&x_image,&meta.image]);
                div #x-preview{
                    small dir="ltr" { "X" }
                    img loading="lazy" alt="" src=[(!x_image.is_empty()).then_some(x_image)];
                    strong{(seo::first(&[value(seo,"xTitle"),&meta.social_title]))}
                    p{(seo::first(&[value(seo,"xDescription"),&meta.social_description]))}
                }
            }
            details{
                summary{(t("Schema & indexing"))}
                (text("canonical","Canonical URL"))
                (text("author","Author"))
                (text("published","Publication date (ISO 8601)"))
                (choice("pageType","Page type",&["WebPage","AboutPage","FAQPage","ContactPage","CollectionPage","ProfilePage","ItemPage","CheckoutPage","SearchResultsPage"]))
                (choice("articleType","Article type",&["none","Article","BlogPosting","NewsArticle","TechArticle","Report","ScholarlyArticle","SocialMediaPosting"]))
                (choice("maxImagePreview","Image preview",&["large","standard","none"]))
                @for (key,name) in FLAGS{
                    label{input type="checkbox" name=(format!("seo_{key}")) checked[seo[*key]==true];(t(name))}
                }
                details {summary{"JSON-LD"}pre{(serde_json::to_string_pretty(&meta.graph(&site,&base,entry)).unwrap_or_default())}}
            }
        }
    })
}
