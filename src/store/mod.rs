use crate::{
    application::{Db, StorageResult as Result, Store},
    domain::{Entry, Summary},
};
use std::sync::Arc;
#[cfg(feature = "mongo")]
mod mongo;
#[cfg(feature = "sqlx")]
mod sql;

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

#[cfg(feature = "media")]
pub mod rustfs;

#[cfg(feature = "vault")]
pub mod encrypted;
