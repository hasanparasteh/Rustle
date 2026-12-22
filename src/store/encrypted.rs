//! Encrypt payloads at the storage boundary. Slugs, publication state and
//! timestamps stay queryable. The same row identifiers authenticate the data.
use super::{Db, Entry, Result, Store, Summary};
use base64::{Engine, engine::general_purpose::STANDARD};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, AeadCore, OsRng, Payload},
};
use rustle_core::media::MediaStore;
use std::sync::Arc;

pub struct Encrypted<T> {
    inner: T,
    cipher: ChaCha20Poly1305,
}

impl<T> Encrypted<T> {
    pub fn new(inner: T, key: &[u8; 32]) -> Self {
        Self {
            inner,
            cipher: ChaCha20Poly1305::new(key.into()),
        }
    }

    fn seal(&self, label: &str, data: &[u8]) -> Result<Vec<u8>> {
        let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut bytes = nonce.to_vec();
        let data = Payload {
            msg: data,
            aad: label.as_bytes(),
        };
        bytes.extend(
            self.cipher
                .encrypt(&nonce, data)
                .map_err(|_| "could not protect record")?,
        );
        Ok(bytes)
    }

    fn open(&self, label: &str, data: &[u8]) -> Result<Vec<u8>> {
        let (nonce, data) = data.split_at_checked(12).ok_or("truncated record")?;
        let data = Payload {
            msg: data,
            aad: label.as_bytes(),
        };
        self.cipher
            .decrypt(nonce.into(), data)
            .map_err(|_| "invalid encrypted record".into())
    }
}

fn label(kind: &str, slug: &str, updated: i64, published: bool) -> String {
    format!("rustle/1/{kind}/{slug}/{updated}/{published}")
}

#[async_trait::async_trait]
impl Store for Encrypted<Db> {
    async fn save(&self, entry: &Entry) -> Result<()> {
        let mut protected = entry.clone();
        let id = label(
            &entry.kind,
            &entry.slug,
            entry.updated,
            entry.content.published,
        );
        let title = self.seal(&format!("{id}/title"), entry.content.title.as_bytes())?;
        let payload = self.seal(&id, &serde_json::to_vec(&entry.content)?)?;
        protected.content.title = STANDARD.encode(title);
        protected.content.body = STANDARD.encode(payload);
        protected.content.fields.clear();
        self.inner.save(&protected).await
    }

    async fn get(&self, kind: &str, slug: &str) -> Result<Option<Entry>> {
        let Some(mut item) = self.inner.get(kind, slug).await? else {
            return Ok(None);
        };
        let id = label(kind, slug, item.updated, item.content.published);
        let data = self.open(&id, &STANDARD.decode(&item.content.body)?)?;
        item.content = serde_json::from_slice(&data)?;
        Ok(Some(item))
    }

    async fn list(&self, kind: &str, drafts: bool, offset: u32) -> Result<Vec<Summary>> {
        let mut rows = self.inner.list(kind, drafts, offset).await?;
        for row in &mut rows {
            let id = label(kind, &row.slug, row.updated, row.published);
            let bytes = self.open(&format!("{id}/title"), &STANDARD.decode(&row.title)?)?;
            row.title = String::from_utf8(bytes)?;
        }
        Ok(rows)
    }

    async fn delete(&self, kind: &str, slug: &str) -> Result<bool> {
        self.inner.delete(kind, slug).await
    }
}

#[async_trait::async_trait]
impl MediaStore for Encrypted<Arc<dyn MediaStore>> {
    async fn put(&self, key: &str, data: &[u8]) -> Result<()> {
        let bytes = self.seal(&format!("rustle/media/{key}"), data)?;
        self.inner.put(key, &bytes).await
    }
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        self.inner
            .get(key)
            .await?
            .map(|data| self.open(&format!("rustle/media/{key}"), &data))
            .transpose()
    }
    async fn list(&self) -> Result<Vec<String>> {
        self.inner.list().await
    }
}

#[test]
fn encrypted_bytes_are_bound_to_their_record() {
    let store = Encrypted::new((), &[3; 32]);
    let data = store.seal("item1", b"entry").unwrap();
    assert_eq!(store.open("item1", &data).unwrap(), b"entry");
    assert!(store.open("item2", &data).is_err());
    assert!(store.open("item1", &data[..8]).is_err());
}
