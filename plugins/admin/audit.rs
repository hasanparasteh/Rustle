use super::*;
use crate::{content, domain::Entry, inline::safe_link};
use std::collections::{BTreeMap, BTreeSet};

struct Report {
    url: String,
    title: String,
    updated: i64,
    seo: Value,
    hidden: bool,
    links: BTreeSet<String>,
}

fn inspect(item: Entry, site: &Value) -> Report {
    let mut links = BTreeSet::new();
    let mut add = |path: &str| {
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let path = path
            .strip_prefix(value(site, "baseUrl").trim_end_matches('/'))
            .unwrap_or(path);
        if safe_link(path) && (path.starts_with("/posts/") || path.starts_with("/pages/")) {
            links.insert(path.trim_end_matches('/').to_owned());
        }
    };
    for block in content::blocks(&item.content).unwrap_or_default() {
        add(&block.url);
        if matches!(block.kind.as_str(), "cover" | "image") {
            add(&block.label)
        }
    }
    for text in item.content.body.split("](").skip(1) {
        if let Some((href, _)) = text.split_once(')') {
            add(href)
        }
    }
    Report {
        url: format!("/{}/{}", item.kind, item.slug),
        updated: item.updated,
        hidden: seo::hidden(site, &item),
        seo: item.content.fields.get("seo").cloned().unwrap_or_default(),
        title: item.content.title,
        links,
    }
}

pub(super) async fn list(db: &Cms, user: &User, view: &View, site: &Value) -> Api<Markup> {
    #[cfg(feature = "site")]
    let notify = crate::site::indexnow::enabled(site);
    #[cfg(not(feature = "site"))]
    let notify = false;
    let mut reports = Vec::new();
    let mut incoming = BTreeMap::<String, usize>::new();
    let mut phrases = BTreeMap::<String, usize>::new();
    for kind in ["posts", "pages"] {
        let mut offset = 0;
        loop {
            let rows = db.list(kind, false, offset).await.map_err(api_error)?;
            for row in &rows {
                let report = inspect(db.original(kind, &row.slug).await.map_err(api_error)?, site);
                let phrase = value(&report.seo, "focus").to_lowercase();
                if !phrase.is_empty() {
                    *phrases.entry(phrase).or_default() += 1;
                }
                for link in &report.links {
                    if *link != report.url {
                        *incoming.entry(link.clone()).or_default() += 1;
                    }
                }
                reports.push(report);
            }
            if rows.len() < 50 {
                break;
            }
            offset += 50;
        }
    }
    let paths = reports.iter().map(|row| &row.url).collect::<BTreeSet<_>>();
    let query = view.q.to_lowercase();
    let matches = reports
        .iter()
        .filter(|row| row.title.to_lowercase().contains(&query))
        .collect::<Vec<_>>();
    Ok(html! {
        form.filters method="get" action="/admin"{
            input type="hidden" name="view" value="seo";
            input type="hidden" name="status" value="audit";
            input type="search" name="q" placeholder=(t("Search")) value=(view.q);
            button{(t("Filter"))}
        }
        @for row in matches.iter().skip(view.offset as usize).take(50){
            @let focus=value(&row.seo,"focus").to_lowercase();
            @let duplicate=phrases.get(&focus).is_some_and(|n|*n>1);
            @let links=incoming.get(&row.url).copied().unwrap_or_default();
            @let old=crate::now()-row.updated>180*86_400_000;
            @let (kind,slug)=row.url[1..].split_once('/').ok_or(BAD)?;
            article.audit{
                a href=(format!("/admin?view=edit&kind={kind}&slug={slug}")) {(row.title)}
                small{(links) " " (t("incoming links")) " · " (row.url)}
                @for (label,warn) in [
                    ("Orphaned",links==0),("Review stale content",old),("Duplicate keyphrase",duplicate),
                    ("Missing description",value(&row.seo,"description").is_empty()),("noindex",row.hidden),
                    ("Cornerstone content",row.seo["cornerstone"]==true)
                ]{
                    @if warn{span.review{(t(label)) " · "}}
                }
                @for link in row.links.iter().filter(|link|!paths.contains(link)){
                    small.review{(t("Broken link")) " " (link)}
                }
                @if notify && !row.hidden {
                    form method="post" action="/admin" {
                        (csrf(user))
                        input type="hidden" name="kind" value=(kind);
                        input type="hidden" name="slug" value=(slug);
                        button name="action" value="indexnow" { (t("Send URL to IndexNow")) }
                    }
                }
                details{
                    summary{(t("Quick edit"))}
                    form method="post" action="/admin"{
                        (csrf(user))
                        input type="hidden" name="kind" value=(kind);
                        input type="hidden" name="slug" value=(slug);
                        input type="hidden" name="updated" value=(row.updated);
                        @for (key,name) in [("title","SEO title"),("description","Meta description")]{
                            label{(t(name)) input name=(key) value=(value(&row.seo,key));}
                        }
                        button name="action" value="search-quick"{(t("Save"))}
                    }
                }
            }
        }
        footer{
            @if view.offset>0{a href=(format!("/admin?view=seo&status=audit&offset={}",view.offset.saturating_sub(50))){(t("Newer"))}}
            @if matches.len()>view.offset as usize+50{a href=(format!("/admin?view=seo&status=audit&offset={}",view.offset.saturating_add(50))){(t("Older"))}}
        }
    })
}

pub(super) async fn quick(db: &Cms, fields: &Fields) -> Api<Response> {
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    let entry = db
        .original(get("kind"), get("slug"))
        .await
        .map_err(api_error)?;
    if get("updated") != entry.updated.to_string() {
        return Err((StatusCode::CONFLICT, "Entry changed"));
    }
    let mut seo = entry
        .content
        .fields
        .get("seo")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for key in ["title", "description"] {
        seo.insert(key.into(), get(key).into());
    }
    let _ = crate::admin::entry_seo(
        State(db.clone()),
        axum::extract::Path((entry.kind, entry.slug)),
        Json(seo),
    )
    .await?;
    Ok(Redirect::to("/admin?view=seo&status=audit").into_response())
}
