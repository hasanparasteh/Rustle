//! Scalar is isolated from the admin plugin. Hide routes that were compiled out
//! of the running binary and keep the raw document available without a CDN.
use axum::{
    Json, Router,
    response::{Html, IntoResponse, Redirect},
    routing::get,
};
use serde_json::Value;

pub fn routes() -> Router<crate::application::Cms> {
    Router::new()
        .route("/docs", get(|| async { Redirect::permanent("/docs/") }))
        .route("/docs/", get(index))
        .route("/docs/openapi.json", get(spec))
        .route("/openapi.json", get(spec))
        .route(
            "/assets/favicon.svg",
            get(|| async {
                (
                    [("content-type", "image/svg+xml")],
                    include_str!("../assets/favicon.svg"),
                )
            }),
        )
}

async fn index() -> impl IntoResponse {
    (
        [
            (
                "content-security-policy",
                "default-src 'none'; script-src https://cdn.jsdelivr.net; style-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; font-src data:; base-uri 'none'; frame-ancestors 'none'",
            ),
            ("referrer-policy", "no-referrer"),
            ("x-content-type-options", "nosniff"),
        ],
        Html(include_str!("../site/api/index.html")),
    )
}

async fn spec() -> Json<Value> {
    let mut spec: Value =
        serde_json::from_str(include_str!("../site/api/openapi.json")).expect("bundled OpenAPI");
    spec["paths"]
        .as_object_mut()
        .unwrap()
        .retain(|path, _| match path.as_str() {
            "/auth" | "/admin/roles" | "/seo" | "/admin/seo" | "/admin/seo/{kind}/{slug}" => {
                cfg!(feature = "admin")
            }
            "/admin/media" | "/media/{id}/{name}" => cfg!(feature = "media"),
            "/theme"
            | "/admin/theme"
            | "/admin/themes"
            | "/admin/plugins"
            | "/admin/plugins/{id}"
            | "/admin/hooks"
            | "/admin/packages/{packageType}" => cfg!(feature = "plugins"),
            _ if path.starts_with("/sso/") => cfg!(feature = "sso"),
            _ => true,
        });
    Json(spec)
}
