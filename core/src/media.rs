use crate::application::StorageResult;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub kind: &'static str,
}

#[async_trait::async_trait]
pub trait MediaStore: Send + Sync {
    async fn put(&self, key: &str, data: &[u8]) -> StorageResult<()>;
    async fn get(&self, key: &str) -> StorageResult<Option<Vec<u8>>>;
    async fn list(&self) -> StorageResult<Vec<String>>;
}

pub fn media_type(name: &str) -> (&'static str, &'static str) {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => ("image", "image/png"),
        "webp" => ("image", "image/webp"),
        "jpeg" | "jpg" => ("image", "image/jpeg"),
        "gif" => ("image", "image/gif"),
        "avif" => ("image", "image/avif"),
        "mp4" | "m4v" => ("video", "video/mp4"),
        "webm" => ("video", "video/webm"),
        "mov" => ("video", "video/quicktime"),
        "mp3" => ("audio", "audio/mpeg"),
        "ogg" => ("audio", "audio/ogg"),
        "wav" => ("audio", "audio/wav"),
        "m4a" => ("audio", "audio/mp4"),
        _ => ("file", "application/octet-stream"),
    }
}

impl Asset {
    pub fn from_key(key: &str) -> Option<Self> {
        let (id, name) = key.split_once('/')?;
        if id.len() != 32
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
            || name.is_empty()
            || name.len() > 160
            || name.starts_with('.')
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || ".-_".contains(c))
        {
            return None;
        }
        Some(Self {
            name: name.into(),
            url: format!("/media/{key}"),
            kind: media_type(name).0,
        })
    }
}

#[test]
fn active_documents_are_downloads() {
    for file in ["note.html", "icon.svg", "code.js", "run.exe", "page.pdf"] {
        assert_eq!(media_type(file).0, "file");
    }
    assert!(Asset::from_key("bad/../x").is_none());
}
