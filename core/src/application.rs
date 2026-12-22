use crate::{
    domain::{Content, Entry, RuleError, Summary, validate, validate_kind},
    hooks::Hooks,
};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub type StorageError = Box<dyn std::error::Error + Send + Sync>;
pub type StorageResult<T> = Result<T, StorageError>;
pub type Db = Arc<dyn Store>;

#[async_trait::async_trait]
pub trait Store: Send + Sync {
    async fn save(&self, entry: &Entry) -> StorageResult<()>;
    async fn get(&self, kind: &str, slug: &str) -> StorageResult<Option<Entry>>;
    async fn list(&self, kind: &str, drafts: bool, offset: u32) -> StorageResult<Vec<Summary>>;
    async fn delete(&self, kind: &str, slug: &str) -> StorageResult<bool>;
}

#[derive(Debug)]
pub enum Error {
    Rule(RuleError),
    Storage(StorageError),
}
impl From<RuleError> for Error {
    fn from(e: RuleError) -> Self {
        Self::Rule(e)
    }
}
impl From<StorageError> for Error {
    fn from(e: StorageError) -> Self {
        Self::Storage(e)
    }
}

#[derive(Clone)]
pub struct Cms {
    store: Db,
    pub media: Option<Arc<dyn crate::media::MediaStore>>,
    pub hooks: Hooks,
    now: fn() -> i64,
    generation: Arc<AtomicU64>,
}

impl Cms {
    pub fn new(store: Db, hooks: Hooks, now: fn() -> i64) -> Self {
        Self {
            store,
            hooks,
            now,
            media: None,
            generation: Default::default(),
        }
    }

    /// Cache entries belong to a snapshot. Mutations invalidate all older views.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
    pub fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::Release);
    }

    async fn query<T>(
        &self,
        op: &'static str,
        kind: &str,
        slug: &str,
        work: impl Future<Output = StorageResult<T>>,
    ) -> StorageResult<T> {
        self.hooks.notify("store.before", op, kind, None);
        let result = work.await;
        self.hooks.notify(
            if result.is_ok() {
                "store.after"
            } else {
                "store.error"
            },
            op,
            kind,
            None,
        );
        if result.is_err() && kind != "settings" {
            self.hooks.notify("content.error", kind, slug, None);
        }
        result
    }

    /// A settings-only store belongs to an existing installation too.
    pub async fn is_empty(&self) -> StorageResult<bool> {
        for kind in ["settings", "posts", "pages"] {
            let entries = self
                .query("list", kind, "", self.store.list(kind, true, 0))
                .await?;
            if !entries.is_empty() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub async fn list(&self, kind: &str, admin: bool, offset: u32) -> Result<Vec<Summary>, Error> {
        validate_kind(kind)?;
        self.hooks.filter("content.before_list", kind, "", None)?;
        let rows = self
            .query("list", kind, "", self.store.list(kind, admin, offset))
            .await?;
        self.hooks.notify("content.after_list", kind, "", None);
        Ok(rows)
    }

    /// Editing starts with the stored fields. Read-time filters are transient
    /// and must never be copied into a saved document by the admin interface.
    pub async fn original(&self, kind: &str, slug: &str) -> Result<Entry, Error> {
        validate(kind, slug)?;
        self.hooks.filter("content.before_read", kind, slug, None)?;
        self.query("get", kind, slug, self.store.get(kind, slug))
            .await?
            .ok_or(RuleError::Missing.into())
    }

    pub async fn read(&self, kind: &str, slug: &str, admin: bool) -> Result<Entry, Error> {
        let mut entry = self.original(kind, slug).await?;
        if !admin && !entry.content.published {
            return Err(RuleError::Missing.into());
        }
        self.hooks
            .filter("content.after_read", kind, slug, Some(&mut entry.content))?;
        Ok(entry)
    }

    pub async fn save(
        &self,
        kind: String,
        slug: String,
        mut content: Content,
    ) -> Result<Entry, Error> {
        validate(&kind, &slug)?;
        self.hooks
            .filter("content.before_validate", &kind, &slug, Some(&mut content))?;
        content.validate()?;
        self.hooks
            .notify("content.after_validate", &kind, &slug, Some(&content));
        self.hooks
            .filter("content.before_save", &kind, &slug, Some(&mut content))?;
        let (before, after) = if content.published {
            ("content.before_publish", "content.after_publish")
        } else {
            ("content.before_draft", "content.after_draft")
        };
        self.hooks
            .filter(before, &kind, &slug, Some(&mut content))?;
        content.validate()?;
        let entry = Entry {
            kind,
            slug,
            content,
            updated: (self.now)(),
        };
        self.query("save", &entry.kind, &entry.slug, self.store.save(&entry))
            .await?;
        self.invalidate();
        self.hooks
            .notify(after, &entry.kind, &entry.slug, Some(&entry.content));
        self.hooks.notify(
            "content.after_save",
            &entry.kind,
            &entry.slug,
            Some(&entry.content),
        );
        Ok(entry)
    }

    pub async fn remove(&self, kind: &str, slug: &str) -> Result<(), Error> {
        validate(kind, slug)?;
        self.hooks
            .filter("content.before_delete", kind, slug, None)?;
        if !self
            .query("delete", kind, slug, self.store.delete(kind, slug))
            .await?
        {
            return Err(RuleError::Missing.into());
        }
        self.invalidate();
        self.hooks.notify("content.after_delete", kind, slug, None);
        Ok(())
    }

    // Settings can contain credentials. Only the key is observable.
    pub async fn setting<T: serde::de::DeserializeOwned>(
        &self,
        key: &str,
    ) -> StorageResult<Option<T>> {
        let record = self
            .query("get", "settings", key, self.store.get("settings", key))
            .await?;
        self.hooks.notify("settings.read", "settings", key, None);
        record
            .map(|e| Ok(serde_json::from_str(&e.content.body)?))
            .transpose()
    }
    pub async fn remove_setting(&self, key: &str) -> StorageResult<()> {
        self.query(
            "delete",
            "settings",
            key,
            self.store.delete("settings", key),
        )
        .await?;
        self.hooks.notify("settings.deleted", "settings", key, None);
        self.invalidate();
        Ok(())
    }

    pub async fn save_setting(
        &self,
        key: &str,
        value: &impl serde::Serialize,
    ) -> StorageResult<()> {
        let entry = Entry {
            kind: "settings".into(),
            slug: key.into(),
            updated: (self.now)(),
            content: Content {
                title: key.into(),
                body: serde_json::to_string(value)?,
                published: false,
                fields: Default::default(),
            },
        };
        self.hooks
            .notify("settings.before_save", "settings", key, None);
        self.query("save", "settings", key, self.store.save(&entry))
            .await?;
        if matches!(key, "theme" | "plugins" | "seo") {
            self.invalidate();
        }
        self.hooks
            .notify("settings.after_save", "settings", key, None);
        Ok(())
    }
}
