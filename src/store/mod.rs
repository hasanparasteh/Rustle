use crate::{Entry, Summary};
use std::sync::Arc;

#[cfg(feature = "mongo")]
mod mongo;
#[cfg(feature = "sqlx")]
mod sql;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;
pub type Db = Arc<dyn Store>;

#[async_trait::async_trait]
pub trait Store: Send + Sync {
    async fn save(&self, entry: &Entry) -> Result<()>;
    async fn get(&self, kind: &str, slug: &str) -> Result<Option<Entry>>;
    async fn list(&self, kind: &str, drafts: bool, offset: u32) -> Result<Vec<Summary>>;
    async fn delete(&self, kind: &str, slug: &str) -> Result<bool>;
}

pub async fn connect(url: &str) -> Result<Db> {
    match url.split_once(':').map(|(scheme, _)| scheme) {
        #[cfg(feature = "sqlite")]
        Some("sqlite") => sql::connect(url, "sqlite").await,
        #[cfg(feature = "postgres")]
        Some("postgres" | "postgresql") => sql::connect(url, "postgres").await,
        #[cfg(feature = "mysql")]
        Some("mysql") => sql::connect(url, "mysql").await,
        #[cfg(feature = "mongo")]
        Some("mongodb" | "mongodb+srv") => mongo::connect(url).await,
        _ => Err(
            "unknown or disabled DATABASE_URL scheme (features: sqlite, postgres, mysql, mongo)"
                .into(),
        ),
    }
}
