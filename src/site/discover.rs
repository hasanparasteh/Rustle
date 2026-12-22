use super::*;
use crate::inline::safe_link;
use axum::{Json, http::header::LOCATION};

pub(super) fn indexnow_key() -> Option<String> {
    env::var("RUSTLE_INDEXNOW_KEY").ok().filter(|key| {
        (8..=128).contains(&key.len())
            && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    })
}

const XML: &str = "application/xml; charset=utf-8";
const TEXT: &str = "text/plain; charset=utf-8";
const CHUNK: u32 = 500;

fn reply(mime: &'static str, body: String) -> Response {
    (
        [
            ("content-type", mime),
            ("x-content-type-options", "nosniff"),
        ],
        body,
    )
        .into_response()
}

fn xml(text: &str) -> String {
    html! {(text)}.into_string()
}

pub(super) fn redirect(site: &Value, path: &str) -> Option<Response> {
    for rule in site["redirects"].as_array()? {
        let from = value(rule, "from");
        let tail = match from.strip_suffix('*') {
            Some(prefix) => match path.strip_prefix(prefix) {
                Some(s) => s,
                None => continue,
            },
            None if from == path => "",
            _ => continue,
        };
        let status = rule["status"]
            .as_u64()
            .or_else(|| rule["code"].as_u64())
            .unwrap_or(301);
        if matches!(status, 410 | 451) {
            return Some(StatusCode::from_u16(status as u16).ok()?.into_response());
        }
        let to = value(rule, "to").replace("$1", tail);
        if !matches!(status, 301 | 302 | 307 | 308) || !safe_link(&to) || to == path {
            continue;
        }
        let code = StatusCode::from_u16(status as u16).ok()?;
        return Some((code, [(LOCATION, to)]).into_response());
    }
    None
}

pub(super) async fn resource(
    db: &Cms,
    site: &Value,
    base: &str,
    path: &str,
) -> Api<Option<Response>> {
    if let Some(response) = redirect(site, path) {
        return Ok(Some(response));
    }
    if let Some(key) = indexnow_key()
        && path == format!("/{key}.txt")
    {
        return Ok(Some(reply(TEXT, key)));
    }
    let map = site["sitemap"] != false && site["noindex"] != true;
    let response = match path {
        "/robots.txt" => {
            let mut text = "User-agent: *\n".to_string();
            if site["noindex"] == true {
                text.push_str("Disallow: /\n")
            } else {
                text.push_str("Allow: /\nDisallow: /api/\n");
                text.push_str(value(site, "robots"));
                if map {
                    text.push_str(&format!("\nSitemap: {base}/sitemap.xml\n"))
                }
            }
            reply(TEXT, text)
        }
        "/sitemap.xml" | "/sitemap_index.xml" if map => reply(XML, index(db, site, base).await?),
        "/rss.xml" | "/feed.xml" if site["rss"] != false => reply(
            "application/rss+xml; charset=utf-8",
            feed(db, site, base).await?,
        ),
        "/llms.txt" if site["llms"] != false && site["noindex"] != true => {
            let mut out = format!(
                "# {}\n\n> {}\n",
                seo::site_name(site),
                value(site, "description")
            );
            for kind in ["pages", "posts"] {
                visible(db, site, kind, 0, 50, |entry| {
                    out.push_str(&format!(
                        "\n- [{}]({base}/{kind}/{})",
                        entry.content.title, entry.slug
                    ));
                })
                .await?;
            }
            reply(TEXT, out)
        }
        "/schema.json" if site["schema"] != false => {
            let home = collection("posts", seo::site_name(site));
            Json(Metadata::new(site, base, "/", &home).graph(site, base, &home)).into_response()
        }
        _ if path.starts_with("/seo/") => {
            let (kind, slug) = path[5..].split_once('/').ok_or(MISSING)?;
            let entry = db.read(kind, slug, false).await.map_err(api_error)?;
            let meta = Metadata::new(site, base, &format!("/{kind}/{slug}"), &entry);
            Json(json!({"title":meta.title,"description":meta.description,"canonical":meta.canonical,
                "image":meta.image,"noindex":seo::hidden(site,&entry),
                "schema":meta.graph(site,base,&entry),"head":seo::head(site,base,&entry,&meta).into_string()})).into_response()
        }
        _ if map && path.ends_with(".xml") && path.contains("-sitemap") => {
            let (kind, suffix) = path[1..path.len() - 4]
                .split_once("-sitemap")
                .ok_or(MISSING)?;
            if !matches!(kind, "posts" | "pages" | "news" | "video")
                || site[format!("{kind}Noindex")] == true
            {
                return Err(MISSING);
            }
            let part = if suffix.is_empty() {
                0
            } else {
                suffix
                    .strip_prefix('-')
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or(MISSING)?
            };
            let offset = part
                .checked_mul(CHUNK)
                .filter(|n| *n < 25_000_000)
                .ok_or(MISSING)?;
            match kind {
                "news" | "video" if site[kind] == true => {
                    reply(XML, special(db, site, base, kind, offset).await?)
                }
                "news" | "video" => return Err(MISSING),
                _ => reply(XML, sitemap(db, site, base, kind, offset).await?),
            }
        }
        _ => return Ok(None),
    };
    Ok(Some(response))
}

async fn index(db: &Cms, site: &Value, base: &str) -> Api<String> {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">"#,
    );
    for kind in ["posts", "pages"] {
        if site[format!("{kind}Noindex")] == true {
            continue;
        }
        for part in 0..25000 {
            if part != 0
                && db
                    .list(kind, false, part * CHUNK)
                    .await
                    .map_err(api_error)?
                    .is_empty()
            {
                break;
            }
            let suffix = if part == 0 {
                String::new()
            } else {
                format!("-{part}")
            };
            out.push_str(&format!(
                "<sitemap><loc>{base}/{kind}-sitemap{suffix}.xml</loc></sitemap>"
            ));
            if kind == "posts" {
                for extra in ["news", "video"] {
                    if site[extra] == true {
                        out.push_str(&format!(
                            "<sitemap><loc>{base}/{extra}-sitemap{suffix}.xml</loc></sitemap>"
                        ))
                    }
                }
            }
        }
    }
    out.push_str("</sitemapindex>");
    Ok(out)
}

async fn visible(
    db: &Cms,
    site: &Value,
    kind: &str,
    offset: u32,
    limit: u32,
    mut visit: impl FnMut(&Entry),
) -> Api<()> {
    if site["noindex"] == true || site[format!("{kind}Noindex")] == true {
        return Ok(());
    }
    for start in (offset..offset + limit).step_by(50) {
        let rows = db.list(kind, false, start).await.map_err(api_error)?;
        for row in &rows {
            let entry = match db.read(kind, &row.slug, false).await.map_err(api_error) {
                Ok(item) => item,
                Err(MISSING) => continue,
                Err(error) => return Err(error),
            };
            let path = format!("/{kind}/{}", entry.slug);
            if !seo::hidden(site, &entry) && redirect(site, &path).is_none() {
                visit(&entry)
            }
        }
        if rows.len() < 50 {
            break;
        }
    }
    Ok(())
}

async fn sitemap(db: &Cms, site: &Value, base: &str, kind: &str, offset: u32) -> Api<String> {
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">"#,
    );
    if offset == 0 {
        if kind == "pages" {
            out.push_str(&format!("<url><loc>{base}/</loc></url>"))
        }
        out.push_str(&format!("<url><loc>{base}/{kind}</loc></url>"));
    }
    visible(db, site, kind, offset, CHUNK, |entry| {
        let route = format!("/{kind}/{}", entry.slug);
        let meta = Metadata::new(site, base, &route, entry);
        if meta.canonical != format!("{base}{route}") {
            return;
        }
        out.push_str(&format!(
            "<url><loc>{}</loc><lastmod>{}</lastmod>",
            xml(&meta.canonical),
            seo::iso_date(entry.updated)
        ));
        let mut images = std::collections::BTreeSet::from([meta.image]);
        for block in crate::content::blocks(&entry.content).unwrap_or_default() {
            if matches!(
                block.kind.as_str(),
                "image" | "gallery" | "cover" | "media-text"
            ) {
                images.extend(
                    block
                        .url
                        .split_whitespace()
                        .map(|src| seo::absolute(base, src)),
                );
            }
        }
        for image in images.iter().filter(|url| !url.is_empty()).take(1000) {
            out.push_str(&format!(
                "<image:image><image:loc>{}</image:loc></image:image>",
                xml(image)
            ));
        }
        out.push_str("</url>");
    })
    .await?;
    out.push_str("</urlset>");
    Ok(out)
}

async fn feed(db: &Cms, site: &Value, base: &str) -> Api<String> {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>{}</title><link>{base}/</link><description>{}</description>"#,
        xml(seo::site_name(site)),
        xml(value(site, "description"))
    );
    visible(db, site, "posts", 0, 50, |entry| {
        let route = format!("/posts/{}", entry.slug);
        let meta = Metadata::new(site, base, &route, entry);
        out.push_str(&format!(
            "<item><title>{}</title><link>{base}{route}</link><guid>{base}{route}</guid>\
             <description>{} {} {}</description></item>",
            xml(&entry.content.title),
            xml(value(site, "rssBefore")),
            xml(&meta.description),
            xml(value(site, "rssAfter"))
        ));
    })
    .await?;
    out.push_str("</channel></rss>");
    Ok(out)
}

async fn special(db: &Cms, site: &Value, base: &str, kind: &str, offset: u32) -> Api<String> {
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let mut out = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:news="http://www.google.com/schemas/sitemap-news/0.9" xmlns:video="http://www.google.com/schemas/sitemap-video/1.1">"#,
    );
    visible(db, site, "posts", offset, CHUNK, |entry| {
        let path = format!("/posts/{}", entry.slug);
        let meta = Metadata::new(site, base, &path, entry);
        if meta.canonical != format!("{base}{path}") {
            return;
        }
        let mut tags = String::new();
        if kind == "news" {
            let seo = entry.content.fields.get("seo").unwrap_or(&Value::Null);
            if seo["articleType"] != "NewsArticle" {
                return;
            }
            let stamp = value(seo, "published");
            let Ok(date) = OffsetDateTime::parse(stamp, &Rfc3339) else {
                return;
            };
            let age = OffsetDateTime::now_utc() - date;
            if age.is_negative() || age > time::Duration::days(2) {
                return;
            }
            let language = first(&[value(site, "language"), "en"]);
            tags = format!(
                "<news:news><news:publication><news:name>{}</news:name>\
                 <news:language>{}</news:language></news:publication>\
                 <news:publication_date>{}</news:publication_date>\
                 <news:title>{}</news:title></news:news>",
                xml(seo::site_name(site)),
                xml(language),
                xml(stamp),
                xml(&entry.content.title)
            );
        } else if !meta.image.is_empty() && !meta.description.is_empty() {
            for block in crate::content::blocks(&entry.content).unwrap_or_default() {
                if block.kind != "video" || !safe_link(&block.url) {
                    continue;
                }
                let video = seo::absolute(base, &block.url);
                tags.push_str(&format!(
                    "<video:video><video:thumbnail_loc>{}</video:thumbnail_loc>\
                     <video:title>{}</video:title><video:description>{}</video:description>\
                     <video:content_loc>{}</video:content_loc></video:video>",
                    xml(&meta.image),
                    xml(&meta.title),
                    xml(&meta.description),
                    xml(&video)
                ));
            }
        }
        if !tags.is_empty() {
            out.push_str(&format!("<url><loc>{base}{path}</loc>{tags}</url>"));
        }
    })
    .await?;
    out.push_str("</urlset>");
    Ok(out)
}
