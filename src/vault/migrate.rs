//! Offline migration to a new database. Publish the configuration after
//! verifying that every record can be decrypted and read back.
use super::{Secrets, StorageResult, Vault};
use crate::{application::Store, store};
use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use std::env;

pub fn destination(source: &str, target: String) -> StorageResult<String> {
    if source == target || target.contains(":memory:") {
        return Err("use a separate persistent destination".into());
    }
    Ok(target)
}

pub async fn seal_copy(token: String) -> StorageResult<()> {
    let vault = Vault::from_env();
    if vault.config.try_exists()? {
        return Err("select a new RUSTLE_HOME for the sealed copy".into());
    }
    let source = env::var("DATABASE_URL")?;
    let database = destination(&source, env::var("RUSTLE_DESTINATION_URL")?)?;
    let source = store::connect(&source)
        .await
        .map_err(|_| "cannot open source database")?;
    let destination = store::connect(&database)
        .await
        .map_err(|_| "cannot open destination database")?;
    let kinds = ["settings", "pages", "posts"];
    for kind in kinds {
        if !destination.list(kind, true, 0).await?.is_empty() {
            return Err("destination must be empty".into());
        }
    }
    let mut data_key = [0; 32];
    OsRng.fill_bytes(&mut data_key);
    let sealed = store::encrypted::Encrypted::new(destination, &data_key);
    for kind in kinds {
        let mut count = 0;
        loop {
            let batch = source.list(kind, true, count).await?;
            for row in &batch {
                let entry = source.get(kind, &row.slug).await?.ok_or("source changed")?;
                sealed.save(&entry).await?;
                let read = sealed
                    .get(kind, &row.slug)
                    .await?
                    .ok_or("missing copied entry")?;
                if serde_json::to_value(read)? != serde_json::to_value(entry)? {
                    return Err("copy verification failed".into());
                }
                count += 1;
            }
            if batch.len() < 50 {
                break;
            }
        }
        eprintln!("Verified {count} {kind}");
    }
    #[cfg(feature = "media")]
    if let Some(storage) = store::rustfs::RustFs::configured()? {
        copy_media(storage, &data_key).await?;
    }
    vault.save(&Secrets {
        database,
        token,
        data_key,
    })?;
    eprintln!("Sealed copy ready. Original data was left in place.");
    Ok(())
}

#[cfg(feature = "media")]
async fn copy_media(source: crate::store::rustfs::RustFs, key: &[u8; 32]) -> StorageResult<()> {
    use crate::store::{encrypted::Encrypted, rustfs::RustFs};
    use rustle_core::media::{Asset, MediaStore};
    use std::sync::Arc;
    let bucket = env::var("RUSTLE_DESTINATION_BUCKET")?;
    if env::var("RUSTLE_S3_BUCKET")? == bucket {
        return Err("use a separate media bucket".into());
    }
    let target: Arc<dyn MediaStore> = Arc::new(RustFs::bucket(bucket)?);
    if !target.list().await?.is_empty() {
        return Err("destination bucket must be empty".into());
    }
    let sealed = Encrypted::new(target, key);
    let files = source.list().await?;
    for name in &files {
        Asset::from_key(name).ok_or("unexpected media object")?;
        let data = source.get(name).await?.ok_or("missing media object")?;
        sealed.put(name, &data).await?;
        if sealed.get(name).await?.as_ref() != Some(&data) {
            return Err("media copy verification failed".into());
        }
    }
    eprintln!("Verified {} media files", files.len());
    Ok(())
}
