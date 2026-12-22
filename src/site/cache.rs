use axum::{
    body::Bytes,
    response::{IntoResponse, Response},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub(super) struct Cache(Arc<Mutex<HashMap<String, Cached>>>);

struct Cached {
    version: u64,
    expires: Instant,
    html: Bytes,
}

fn document(body: Bytes, status: &'static str) -> Response {
    (
        [
            ("content-type", "text/html; charset=utf-8"),
            ("cache-control", "no-cache"),
            ("x-rustle-cache", status),
        ],
        body,
    )
        .into_response()
}

impl Cache {
    pub fn lookup(&self, path: &str, version: u64) -> Option<Response> {
        let pages = self.0.lock().ok()?;
        let item = pages.get(path)?;
        (item.version == version && item.expires > Instant::now())
            .then(|| document(item.html.clone(), "hit"))
    }

    pub fn response(&self, path: String, version: u64, seconds: u16, body: String) -> Response {
        let html = Bytes::from(body);
        if seconds == 0 || html.len() > 128 * 1024 {
            return document(html, "bypass");
        }
        if let Ok(mut pages) = self.0.lock() {
            if pages.len() >= 128 {
                pages.retain(|_, entry| entry.version == version && entry.expires > Instant::now());
                if let Some(key) = pages.keys().next().cloned() {
                    pages.remove(&key);
                }
            }
            let expires = Instant::now() + Duration::from_secs(u64::from(seconds));
            pages.insert(
                path,
                Cached {
                    version,
                    expires,
                    html: html.clone(),
                },
            );
        }
        document(html, "miss")
    }
}
