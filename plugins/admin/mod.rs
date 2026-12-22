mod auth;
mod i18n;
mod panel;
#[path = "../Roles/lib.rs"]
mod roles;
pub(crate) mod setup;
use crate::{
    application::Cms,
    http::{Access, Api, database_error},
};
pub use auth::Sessions;
use axum::{
    Json, Router,
    extract::Path,
    extract::State,
    http::StatusCode,
    routing::{get, put},
};
use serde::Serialize;

fn svg(data: &'static str) -> impl axum::response::IntoResponse {
    ([("content-type", "image/svg+xml")], data)
}

async fn asset(Path(name): Path<String>) -> Api<impl axum::response::IntoResponse> {
    let (kind, data): (&str, &[u8]) = match name.as_str() {
        #[cfg(feature = "editor")]
        "editor.js" => (
            "text/javascript",
            include_bytes!(concat!(env!("OUT_DIR"), "/rustle_editor.js")),
        ),
        #[cfg(feature = "editor")]
        "rustle_editor_bg.wasm" => (
            "application/wasm",
            include_bytes!(concat!(env!("OUT_DIR"), "/rustle_editor_bg.wasm")),
        ),
        "blocks.css" => ("text/css", include_bytes!("../../assets/blocks.css")),
        "panel.css" => ("text/css", include_bytes!("panel.css")),
        "manrope.woff2" => ("font/woff2", include_bytes!("../../assets/manrope.woff2")),
        _ => return Err(crate::http::MISSING),
    };
    Ok((
        [("content-type", kind), ("cache-control", "no-cache")],
        data,
    ))
}

pub fn public(app: Router<Cms>, access: Access) -> Router<Cms> {
    let app = app
        .route(
            "/logo.svg",
            get(|| async { svg(include_str!("../../assets/logo.svg")) }),
        )
        .route(
            "/favicon.svg",
            get(|| async { svg(include_str!("../../assets/favicon.svg")) }),
        )
        .merge(panel::routes(access.clone()))
        .route("/panel/{name}", get(asset))
        .route("/seo", get(seo))
        .merge(auth::routes(access));
    #[cfg(feature = "sso")]
    let app = app.layer(axum::Extension(auth::sso::Flows::default()));
    app.layer(axum::middleware::from_fn(i18n::localize))
}

pub fn protected(admin: Router<Cms>) -> Router<Cms> {
    admin
        .route("/seo", put(set_seo))
        .route("/seo/{kind}/{slug}", put(entry_seo))
        .route("/roles", get(|| async { Json(roles::ROLES) }))
}

async fn setting<T: serde::de::DeserializeOwned>(cms: &Cms, key: &str) -> Api<Option<T>> {
    cms.setting(key).await.map_err(database_error)
}
async fn save_setting(cms: &Cms, key: &str, value: &impl Serialize) -> Api<()> {
    cms.save_setting(key, value).await.map_err(database_error)
}
type Settings = serde_json::Map<String, serde_json::Value>;

async fn seo(State(db): State<Cms>) -> Api<Json<Settings>> {
    Ok(Json(setting(&db, "seo").await?.unwrap_or_default()))
}

async fn set_seo(State(db): State<Cms>, Json(settings): Json<Settings>) -> Api<Json<Settings>> {
    if serde_json::to_vec(&settings)
        .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid settings"))?
        .len()
        > 262144
    {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Settings exceed 256 KiB"));
    }
    validate(&settings)?;
    save_setting(&db, "seo", &settings).await?;
    db.hooks.notify("seo.updated", "settings", "seo", None);
    Ok(Json(settings))
}

fn validate(settings: &Settings) -> Api<()> {
    use crate::{inline::safe_link, seo::value};
    let bad = (
        StatusCode::UNPROCESSABLE_ENTITY,
        "Invalid site URL or redirect configuration",
    );
    if let Some(base) = settings.get("baseUrl").and_then(|v| v.as_str())
        && !base.is_empty()
        && (!safe_link(base) || url::Url::parse(base).is_err())
    {
        return Err(bad);
    }
    let Some(redirects) = settings.get("redirects") else {
        return Ok(());
    };
    let mut paths = std::collections::BTreeSet::new();
    for rule in redirects.as_array().ok_or(bad)? {
        let from = value(rule, "from");
        let target = value(rule, "to");
        let status = rule["status"]
            .as_u64()
            .or_else(|| rule["code"].as_u64())
            .unwrap_or(301);
        if !from.starts_with('/')
            || !safe_link(from)
            || !paths.insert(from)
            || !matches!(status, 301 | 302 | 307 | 308 | 410 | 451)
            || (status < 400
                && (!safe_link(target)
                    || target == from
                    || target.starts_with('#')
                    || !target.is_ascii()))
        {
            return Err(bad);
        }
    }
    Ok(())
}

async fn entry_seo(
    State(db): State<Cms>,
    Path((kind, slug)): Path<(String, String)>,
    Json(metadata): Json<Settings>,
) -> Api<Json<crate::domain::Entry>> {
    if serde_json::to_vec(&metadata)
        .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid metadata"))?
        .len()
        > 65536
    {
        return Err((StatusCode::PAYLOAD_TOO_LARGE, "Metadata exceeds 64 KiB"));
    }
    let mut entry = db
        .original(&kind, &slug)
        .await
        .map_err(crate::http::api_error)?;
    entry.content.fields.insert("seo".into(), metadata.into());
    db.save(kind, slug, entry.content)
        .await
        .map(Json)
        .map_err(crate::http::api_error)
}
