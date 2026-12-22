#[cfg(feature = "admin")]
use crate::admin;
use crate::{
    application::{Cms, Error, StorageError},
    domain::{Content, Entry, RuleError, Summary},
};
use axum::{
    Extension, Json, Router,
    extract::{Path, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use subtle::ConstantTimeEq;
#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    offset: u32,
}

pub type Api<T> = Result<T, (StatusCode, &'static str)>;
pub const MISSING: (StatusCode, &str) = (StatusCode::NOT_FOUND, "not found");

pub fn database_error(error: StorageError) -> (StatusCode, &'static str) {
    eprintln!("database error: {error}");
    (StatusCode::INTERNAL_SERVER_ERROR, "database error")
}

pub fn api_error(error: Error) -> (StatusCode, &'static str) {
    match error {
        Error::Rule(RuleError::Missing) => MISSING,
        Error::Rule(RuleError::InvalidSlug) => (
            StatusCode::BAD_REQUEST,
            "expected a lowercase slug with optional hyphens",
        ),
        Error::Rule(RuleError::Rejected(message)) => (StatusCode::UNPROCESSABLE_ENTITY, message),
        Error::Storage(e) => database_error(e),
    }
}

async fn list(
    State(db): State<Cms>,
    Extension(admin): Extension<bool>,
    Path(kind): Path<String>,
    Query(page): Query<Page>,
) -> Api<Json<Vec<Summary>>> {
    db.list(&kind, admin, page.offset)
        .await
        .map(Json)
        .map_err(api_error)
}
async fn read(
    State(db): State<Cms>,
    Extension(admin): Extension<bool>,
    Path((kind, slug)): Path<(String, String)>,
) -> Api<Json<Entry>> {
    db.read(&kind, &slug, admin)
        .await
        .map(Json)
        .map_err(api_error)
}
async fn save(
    State(db): State<Cms>,
    Path((kind, slug)): Path<(String, String)>,
    Json(content): Json<Content>,
) -> Api<Json<Entry>> {
    db.save(kind, slug, content)
        .await
        .map(Json)
        .map_err(api_error)
}
async fn remove(
    State(db): State<Cms>,
    Path((kind, slug)): Path<(String, String)>,
) -> Api<StatusCode> {
    db.remove(&kind, &slug).await.map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Clone)]
pub struct Access {
    pub(crate) hooks: rustle_core::hooks::Hooks,
    pub(crate) api: String,
    #[cfg(feature = "admin")]
    pub(crate) sessions: admin::Sessions,
}

impl Access {
    pub fn is_api(&self, headers: &axum::http::HeaderMap) -> bool {
        let value = headers
            .get(header::AUTHORIZATION)
            .map(|h| h.as_bytes())
            .unwrap_or_default();
        bool::from(self.api.as_bytes().ct_eq(value))
    }
}

async fn authorize(State(access): State<Access>, request: Request, next: Next) -> Response {
    access
        .hooks
        .notify("auth.authorize", request.method().as_str(), "", None);
    let denied = (!access.is_api(request.headers())).then_some(StatusCode::UNAUTHORIZED);
    #[cfg(feature = "admin")]
    let denied = if denied.is_some() {
        access
            .sessions
            .denied(request.headers(), request.method(), request.uri().path())
            .await
    } else {
        None
    };
    let mut response = match denied {
        Some(status) => status.into_response(),
        None => next.run(request).await,
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

pub fn reads() -> Router<Cms> {
    Router::new()
        .route("/{kind}", get(list))
        .route("/{kind}/{slug}", get(read))
        .layer(Extension(false))
}

pub fn router(db: Cms, token: String) -> Router {
    let access = Access {
        hooks: db.hooks.clone(),
        api: format!("Bearer {token}"),
        #[cfg(feature = "admin")]
        sessions: Default::default(),
    };
    let admin = Router::new()
        .route("/{kind}", get(list))
        .route("/{kind}/{slug}", get(read).put(save).delete(remove));
    #[cfg(feature = "plugins")]
    let admin = crate::extensions::routes(admin);
    #[cfg(feature = "admin")]
    let admin = admin::protected(admin);
    #[cfg(feature = "media")]
    let admin = crate::media::protected(admin);
    let admin = admin
        .layer(Extension(true))
        .layer(middleware::from_fn_with_state(access.clone(), authorize));
    let app = reads()
        .nest("/admin", admin)
        .merge(crate::reference::routes());
    #[cfg(feature = "admin")]
    let app = admin::public(app, access);
    #[cfg(feature = "plugins")]
    let app = app.route("/theme", get(crate::extensions::theme::active));
    #[cfg(feature = "media")]
    let app = crate::media::public(app);
    let hooks = db.hooks.clone();
    hooks.notify("app.routes", "", "", None);
    app.layer(middleware::from_fn(move |request: Request, next: Next| {
        let hooks = hooks.clone();
        async move {
            let method = request.method().to_string();
            let route = request
                .extensions()
                .get::<axum::extract::MatchedPath>()
                .map(|p| p.as_str())
                .unwrap_or("unknown")
                .to_owned();
            hooks.notify("http.request", &method, &route, None);
            let response = next.run(request).await;
            if matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                hooks.notify("http.denied", &method, &route, None);
            }
            hooks.notify("http.response", &method, response.status().as_str(), None);
            response
        }
    }))
    .with_state(db)
}
