//! Server-side framework rendering is an explicit operator choice. A theme
//! upload cannot start a process, change its target or forward request headers.
use super::*;
use reqwest::{Client, Url, redirect::Policy};
use std::collections::HashMap;

#[derive(Clone)]
pub(super) struct Renderer {
    client: Client,
    endpoints: HashMap<String, Url>,
}

impl Renderer {
    pub fn configured() -> StorageResult<Self> {
        let mut endpoints = HashMap::new();
        for (key, value) in env::vars_os() {
            let Some(name) = key.to_str().and_then(|s| s.strip_prefix("RUSTLE_SSR_")) else {
                continue;
            };
            let url = Url::parse(value.to_str().ok_or("invalid SSR address")?)?;
            if !matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
                || url.scheme() != "http"
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err("SSR endpoints must be local HTTP URLs".into());
            }
            endpoints.insert(name.to_owned(), url);
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(std::time::Duration::from_secs(8))
            .build()?;
        Ok(Self { client, endpoints })
    }

    pub async fn render(&self, theme: &str, page: &Value) -> Api<Option<String>> {
        let Some(endpoint) = self.endpoints.get(theme) else {
            return Ok(None);
        };
        let error = (StatusCode::BAD_GATEWAY, "Theme renderer failed");
        let mut response = self
            .client
            .post(endpoint.clone())
            .json(page)
            .send()
            .await
            .map_err(|_| error)?;
        if !response.status().is_success() {
            return Err(error);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| error)? {
            if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
                return Err(error);
            }
            bytes.extend_from_slice(&chunk);
        }
        String::from_utf8(bytes).map(Some).map_err(|_| error)
    }
}
