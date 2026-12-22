use crate::{Api, Content, Db, Entry, database_error};
use axum::{
    Json, Router,
    extract::State,
    response::Html,
    routing::{get, put},
};
use serde::{Deserialize, Serialize};

fn svg(data: &'static str) -> impl axum::response::IntoResponse {
    ([("content-type", "image/svg+xml")], data)
}

async fn panel() -> impl axum::response::IntoResponse {
    const POLICY: &str = "default-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
    (
        [
            ("content-security-policy", POLICY),
            ("cache-control", "no-store"),
        ],
        Html(include_str!("index.html")),
    )
}

async fn script() -> impl axum::response::IntoResponse {
    (
        [
            ("content-type", "text/javascript"),
            ("cache-control", "no-store"),
        ],
        include_str!("admin.js"),
    )
}

pub fn public(app: Router<Db>) -> Router<Db> {
    app.route(
        "/logo.svg",
        get(|| async { svg(include_str!("../../../assets/logo.svg")) }),
    )
    .route(
        "/favicon.svg",
        get(|| async { svg(include_str!("../../../assets/favicon.svg")) }),
    )
    .route("/admin", get(panel))
    .route("/admin.js", get(script))
    .route("/theme", get(theme))
}

pub fn protected(admin: Router<Db>) -> Router<Db> {
    admin.route("/theme", put(set_theme))
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Framework {
    #[default]
    React,
    Vue,
    Angular,
    Svelte,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Theme {
    name: Framework,
    ssr: bool,
    cache_seconds: u16,
}

// Private collection, unreachable through the posts and pages API.
async fn theme(State(db): State<Db>) -> Api<Json<Theme>> {
    let entry = db.get("settings", "theme").await.map_err(database_error)?;
    let settings = match entry {
        Some(e) => serde_json::from_str(&e.content.body).map_err(|e| database_error(e.into()))?,
        None => Theme {
            cache_seconds: 30,
            ..Theme::default()
        },
    };
    Ok(Json(settings))
}

async fn set_theme(State(db): State<Db>, Json(settings): Json<Theme>) -> Api<Json<Theme>> {
    let entry = Entry {
        kind: "settings".into(),
        slug: "theme".into(),
        updated: 0,
        content: Content {
            title: "Theme".into(),
            body: serde_json::to_string(&settings).map_err(|e| database_error(e.into()))?,
            published: false,
            fields: Default::default(),
        },
    };
    db.save(&entry).await.map_err(database_error)?;
    Ok(Json(settings))
}
