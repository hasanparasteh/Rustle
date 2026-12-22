use super::*;
use futures_util::TryStreamExt;
use mongodb::{
    Client, Collection, IndexModel,
    bson::{Document, doc},
};

struct Mongo(Collection<Document>);

pub async fn connect(url: &str) -> Result<Db> {
    let db = Client::with_uri_str(url)
        .await?
        .default_database()
        .ok_or("include a database name in DATABASE_URL")?;
    let entries = db.collection("rustle_entries");
    entries
        .create_index(
            IndexModel::builder()
                .keys(doc! {"kind":1,"updated":-1,"slug":1})
                .build(),
        )
        .await?;
    Ok(Arc::new(Mongo(entries)))
}

#[async_trait::async_trait]
impl Store for Mongo {
    async fn save(&self, e: &Entry) -> Result<()> {
        let key = doc! {"_id":format!("{}/{}",e.kind,e.slug)};
        let record = doc! {"kind":&e.kind,"slug":&e.slug,"title":&e.content.title,
        "updated":e.updated,"published":e.content.published,"payload":serde_json::to_string(e)?};
        self.0.replace_one(key, record).upsert(true).await?;
        Ok(())
    }

    async fn get(&self, kind: &str, slug: &str) -> Result<Option<Entry>> {
        self.0
            .find_one(doc! {"_id":format!("{kind}/{slug}")})
            .await?
            .map(|r| Ok(serde_json::from_str(r.get_str("payload")?)?))
            .transpose()
    }

    async fn list(&self, kind: &str, drafts: bool, offset: u32) -> Result<Vec<Summary>> {
        let mut filter = doc! {"kind":kind};
        if !drafts {
            filter.insert("published", true);
        }
        Ok(self
            .0
            .clone_with_type::<Summary>()
            .find(filter)
            .projection(doc! {"payload":0})
            .sort(doc! {"updated":-1,"slug":1})
            .skip(u64::from(offset))
            .limit(50)
            .await?
            .try_collect()
            .await?)
    }

    async fn delete(&self, kind: &str, slug: &str) -> Result<bool> {
        Ok(self
            .0
            .delete_one(doc! {"_id":format!("{kind}/{slug}")})
            .await?
            .deleted_count
            > 0)
    }
}
