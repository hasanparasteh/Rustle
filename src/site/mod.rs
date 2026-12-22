//! Public themes run on a separate listener without admin routes or sessions.
mod cache;
mod discover;
#[cfg(feature = "admin")]
pub(crate) mod indexnow;
mod renderer;
mod template;

use crate::{
    application::{Cms, StorageResult},
    domain::{Content, Entry, Summary},
    extensions::{self, theme},
    http::{self, Api, MISSING, api_error, database_error},
    seo::{self, Metadata, first, value},
};
use axum::{
    Extension, Router,
    extract::{Query, State},
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
};
use maud::html;
use serde::Deserialize;
use serde_json::{Value, json};
use std::env;
use tokio::net::TcpListener;

#[derive(Clone)]
struct Site {
    fallback: String,
    cache: cache::Cache,
    renderer: renderer::Renderer,
}

pub async fn bind(
    managed: bool,
    db: Cms,
    scheme: &str,
) -> StorageResult<Option<(TcpListener, Router)>> {
    let address = match env::var("RUSTLE_SITE_BIND") {
        Ok(value) if value == "off" => return Ok(None),
        Ok(value) => value,
        Err(_) if managed => "127.0.0.1:4000".into(),
        Err(_) => return Ok(None),
    };
    let listener = TcpListener::bind(address).await?;
    let fallback =
        env::var("RUSTLE_SITE_URL").unwrap_or(format!("{scheme}://{}", listener.local_addr()?));
    if !crate::inline::safe_link(&fallback) || url::Url::parse(&fallback).is_err() {
        return Err("RUSTLE_SITE_URL must be an absolute HTTP or HTTPS URL".into());
    }
    let site = Site {
        fallback,
        cache: Default::default(),
        renderer: renderer::Renderer::configured()?,
    };
    let app = Router::new()
        .route("/", get(page))
        .route("/{*path}", get(page))
        .nest("/api", http::reads())
        .layer(Extension(site));
    #[cfg(feature = "media")]
    let app = crate::media::public(app);
    Ok(Some((listener, app.with_state(db))))
}

#[derive(Deserialize, Default)]
struct Page {
    #[serde(default)]
    offset: u32,
}

async fn page(
    State(db): State<Cms>,
    Extension(site): Extension<Site>,
    uri: Uri,
    Query(query): Query<Page>,
) -> Api<Response> {
    let path = uri.path();
    let offset = if matches!(path, "/" | "/posts" | "/pages") {
        query.offset
    } else {
        0
    };
    let route = if offset > 0 {
        format!("{path}?offset={offset}")
    } else {
        path.to_owned()
    };
    let version = db.generation();
    if let Some(hit) = site.cache.lookup(&route, version) {
        db.hooks.notify("site.cache_hit", "", &route, None);
        return Ok(hit);
    }
    let settings = db
        .setting::<Value>("seo")
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    let base = seo::origin(&settings, &site.fallback);
    if let Some(response) = discover::resource(&db, &settings, &base, path).await? {
        return Ok(response);
    }
    let theme = theme::current(&db).await?;
    let mut parts = path.trim_matches('/').split('/');
    let kind = match parts.next().unwrap_or_default() {
        "" => "posts",
        other => other,
    };
    let slug = parts.next().unwrap_or_default();
    let standard = matches!(kind, "posts" | "pages") && parts.next().is_none();
    if !standard && let Some(asset) = template::asset(&theme.name, path) {
        return Ok(asset);
    }
    let mut list = Vec::new();
    let entry = if !standard {
        let name = path.trim_matches('/');
        if !extensions::safe_path(name) || name.contains('.') {
            return Err(MISSING);
        }
        collection("pages", name)
    } else if slug.is_empty() {
        list = db.list(kind, false, offset).await.map_err(api_error)?;
        let heading = if path == "/" {
            first(&[value(&settings, "headline"), "Latest posts"])
        } else if kind == "pages" {
            "Pages"
        } else {
            "Posts"
        };
        collection(kind, heading)
    } else {
        db.read(kind, slug, false).await.map_err(api_error)?
    };
    db.hooks.notify("site.before_render", kind, slug, None);
    let source = template::load(
        &theme.name,
        path,
        if standard { Some(&entry) } else { None },
    )
    .ok_or(MISSING)?;
    let document = template::Document {
        entry: &entry,
        settings: &settings,
        base: &base,
        path: &route,
        list: &list,
        offset,
    };
    let rendered = document
        .render(&db, &source, &theme, &site.renderer)
        .await?;
    db.hooks.notify("site.after_render", kind, slug, None);
    Ok(site
        .cache
        .response(route, version, theme.cache_seconds, rendered))
}

fn collection(kind: &str, title: &str) -> Entry {
    Entry {
        kind: kind.into(),
        slug: String::new(),
        updated: 0,
        content: Content {
            title: title.into(),
            body: String::new(),
            published: true,
            fields: Default::default(),
        },
    }
}
