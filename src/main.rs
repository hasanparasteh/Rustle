mod plugins;
mod store;

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use std::{env, time::SystemTime};
use store::Db;
use subtle::ConstantTimeEq;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Content {
    title: String,
    body: String,
    #[serde(default)]
    published: bool,
    #[serde(default)]
    fields: serde_json::Map<String, serde_json::Value>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    kind: String,
    slug: String,
    updated: i64,
    #[serde(flatten)]
    content: Content,
}

#[derive(Serialize, Deserialize)]
struct Summary {
    slug: String,
    title: String,
    updated: i64,
    published: bool,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    offset: u32,
}

type Api<T> = Result<T, (StatusCode, &'static str)>;
const MISSING: (StatusCode, &str) = (StatusCode::NOT_FOUND, "not found");

fn database_error(error: store::Error) -> (StatusCode, &'static str) {
    eprintln!("database error: {error}");
    (StatusCode::INTERNAL_SERVER_ERROR, "database error")
}

fn validate_kind(kind: &str) -> Api<()> {
    if !matches!(kind, "posts" | "pages") {
        return Err(MISSING);
    }
    Ok(())
}

fn validate(kind: &str, slug: &str) -> Api<()> {
    validate_kind(kind)?;
    if slug.len() > 128
        || slug.split('-').any(|s| {
            s.is_empty()
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "expected a lowercase slug with optional hyphens",
        ));
    }
    Ok(())
}

async fn list(
    State(db): State<Db>,
    Extension(admin): Extension<bool>,
    Path(kind): Path<String>,
    Query(page): Query<Page>,
) -> Api<Json<Vec<Summary>>> {
    validate_kind(&kind)?;
    Ok(Json(
        db.list(&kind, admin, page.offset)
            .await
            .map_err(database_error)?,
    ))
}

async fn read(
    State(db): State<Db>,
    Extension(admin): Extension<bool>,
    Path((kind, slug)): Path<(String, String)>,
) -> Api<Json<Entry>> {
    validate(&kind, &slug)?;
    db.get(&kind, &slug)
        .await
        .map_err(database_error)?
        .filter(|e| admin || e.content.published)
        .map(Json)
        .ok_or(MISSING)
}

async fn save(
    State(db): State<Db>,
    Path((kind, slug)): Path<(String, String)>,
    Json(mut content): Json<Content>,
) -> Api<Json<Entry>> {
    validate(&kind, &slug)?;
    for plugin in plugins::BEFORE_SAVE {
        plugin(&kind, &slug, &mut content)
            .map_err(|msg| (StatusCode::UNPROCESSABLE_ENTITY, msg))?;
    }
    if content.title.trim().is_empty() || content.title.len() > 512 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "title required, maximum 512 bytes",
        ));
    }
    let entry = Entry {
        kind,
        slug,
        content,
        updated: SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    };
    db.save(&entry).await.map_err(database_error)?;
    Ok(Json(entry))
}

async fn remove(
    State(db): State<Db>,
    Path((kind, slug)): Path<(String, String)>,
) -> Api<StatusCode> {
    validate(&kind, &slug)?;
    if db.delete(&kind, &slug).await.map_err(database_error)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(MISSING)
    }
}

async fn authorize(State(expected): State<String>, request: Request, next: Next) -> Response {
    let value = request
        .headers()
        .get(header::AUTHORIZATION)
        .map(|h| h.as_bytes())
        .unwrap_or_default();
    let mut response = if bool::from(expected.as_bytes().ct_eq(value)) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), store::Error> {
    let token = env::var("RUSTLE_TOKEN").map_err(|_| "set RUSTLE_TOKEN to a random secret")?;
    if token.len() < 32 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("use at least 32 visible ASCII characters for RUSTLE_TOKEN".into());
    }
    let url = match env::var("DATABASE_URL") {
        Ok(url) => url,
        Err(env::VarError::NotPresent) => "sqlite://rustle.db?mode=rwc".into(),
        Err(e) => return Err(e.into()),
    };
    let db = store::connect(&url).await?;
    let admin = Router::new()
        .route("/{kind}", get(list))
        .route("/{kind}/{slug}", get(read).put(save).delete(remove));
    #[cfg(feature = "admin")]
    let admin = plugins::admin::protected(admin);
    let admin = admin
        .layer(Extension(true))
        .layer(middleware::from_fn_with_state(
            format!("Bearer {token}"),
            authorize,
        ));
    let app = Router::new()
        .route("/{kind}", get(list))
        .route("/{kind}/{slug}", get(read))
        .layer(Extension(false))
        .nest("/admin", admin);
    #[cfg(feature = "admin")]
    let app = plugins::admin::public(app);
    let app = app.with_state(db);
    let listener = tokio::net::TcpListener::bind(
        env::var("RUSTLE_BIND").unwrap_or_else(|_| "127.0.0.1:3000".into()),
    )
    .await?;
    eprintln!("Rustle listening on http://{}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

#[test]
fn routes_use_portable_keys() {
    assert!(validate("posts", "rust-2026").is_ok());
    assert!(validate("pages", &"x".repeat(128)).is_ok());
    assert!(validate("admin", "posts").is_err());
    for slug in ["", "-a", "a-", "a--b", "A", "a/b", "a.b", &"x".repeat(129)] {
        assert!(validate("posts", slug).is_err());
    }
}
