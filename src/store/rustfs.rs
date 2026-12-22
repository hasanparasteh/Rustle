use crate::application::StorageResult;
use rustle_core::media::MediaStore;
use s3::{Bucket, creds::Credentials, region::Region};
use std::env;

pub struct RustFs(Box<Bucket>);

impl RustFs {
    pub fn configured() -> StorageResult<Option<Self>> {
        if env::var_os("RUSTLE_S3_ENDPOINT").is_none() {
            return Ok(None);
        }
        Self::bucket(env::var("RUSTLE_S3_BUCKET")?).map(Some)
    }

    pub fn bucket(bucket: String) -> StorageResult<Self> {
        let endpoint = env::var("RUSTLE_S3_ENDPOINT")?;
        let url = url::Url::parse(&endpoint)?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if url.scheme() != "https" && !(local && url.scheme() == "http") {
            return Err("RustFS needs HTTPS outside loopback".into());
        }
        let region = Region::Custom {
            region: env::var("RUSTLE_S3_REGION").unwrap_or_else(|_| "us-east-1".into()),
            endpoint,
        };
        let key = env::var("RUSTLE_S3_ACCESS_KEY")?;
        let secret = env::var("RUSTLE_S3_SECRET_KEY")?;
        let credentials = Credentials::new(Some(&key), Some(&secret), None, None, None)?;
        Ok(Self(
            Bucket::new(&bucket, region, credentials)?.with_path_style(),
        ))
    }
}

#[async_trait::async_trait]
impl MediaStore for RustFs {
    async fn put(&self, key: &str, data: &[u8]) -> StorageResult<()> {
        let response = self.0.put_object(format!("rustle/{key}"), data).await?;
        if !(200..300).contains(&response.status_code()) {
            return Err("RustFS refused upload".into());
        }
        Ok(())
    }
    async fn get(&self, key: &str) -> StorageResult<Option<Vec<u8>>> {
        let response = self.0.get_object(format!("rustle/{key}")).await?;
        match response.status_code() {
            200 => Ok(Some(response.into_bytes().to_vec())),
            404 => Ok(None),
            _ => Err("RustFS read failed".into()),
        }
    }
    async fn list(&self) -> StorageResult<Vec<String>> {
        let pages = self.0.list("rustle/".into(), None).await?;
        let mut files = pages
            .into_iter()
            .flat_map(|page| page.contents)
            .collect::<Vec<_>>();
        files.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));
        Ok(files
            .into_iter()
            .filter_map(|o| o.key.strip_prefix("rustle/").map(String::from))
            .collect())
    }
}
