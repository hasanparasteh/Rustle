use super::*;
use sqlx::{AnyPool, Row, any::AnyPoolOptions};

struct Sql {
    pool: AnyPool,
    dialect: &'static str,
}

pub async fn connect(url: &str, dialect: &'static str) -> Result<Db> {
    sqlx::any::install_default_drivers();
    let pool = AnyPoolOptions::new()
        .max_connections(if dialect == "sqlite" { 1 } else { 8 })
        .connect(url)
        .await?;
    let text = if dialect == "mysql" {
        "LONGTEXT"
    } else {
        "TEXT"
    };
    sqlx::query(&format!(
        "CREATE TABLE IF NOT EXISTS rustle_entries (
        kind VARCHAR(8) NOT NULL, slug VARCHAR(128) NOT NULL,
        title TEXT NOT NULL, published BIGINT NOT NULL, updated BIGINT NOT NULL,
        payload {text} NOT NULL, PRIMARY KEY (kind, slug)
    ){}",
        if dialect == "mysql" {
            " DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_bin"
        } else {
            ""
        }
    ))
    .execute(&pool)
    .await?;
    Ok(Arc::new(Sql { pool, dialect }))
}

// MySQL can report text with a binary collation as bytes.
fn text(row: &sqlx::any::AnyRow, i: usize) -> Result<String> {
    match row.try_get(i) {
        Ok(value) => Ok(value),
        Err(sqlx::Error::ColumnDecode { .. }) => Ok(String::from_utf8(row.try_get(i)?)?),
        Err(error) => Err(error.into()),
    }
}

impl Sql {
    // Any forwards placeholders unchanged. Only static SQL goes through here.
    fn query(&self, sql: &str) -> String {
        if self.dialect != "postgres" {
            return sql.to_owned();
        }
        let mut parts = sql.split('?');
        let mut out = parts.next().unwrap().to_owned();
        for (i, part) in parts.enumerate() {
            out.push_str(&format!("${}{part}", i + 1));
        }
        out
    }
}

#[async_trait::async_trait]
impl Store for Sql {
    async fn save(&self, entry: &Entry) -> Result<()> {
        let update = if self.dialect == "mysql" {
            "ON DUPLICATE KEY UPDATE title=VALUES(title), published=VALUES(published),
             updated=VALUES(updated), payload=VALUES(payload)"
        } else {
            "ON CONFLICT(kind,slug) DO UPDATE SET title=excluded.title,
             published=excluded.published, updated=excluded.updated, payload=excluded.payload"
        };
        let sql = self.query(&format!(
            "INSERT INTO rustle_entries
            (kind,slug,title,published,updated,payload) VALUES (?,?,?,?,?,?) {update}"
        ));
        sqlx::query(&sql)
            .bind(&entry.kind)
            .bind(&entry.slug)
            .bind(&entry.content.title)
            .bind(i64::from(entry.content.published))
            .bind(entry.updated)
            .bind(serde_json::to_string(entry)?)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn get(&self, kind: &str, slug: &str) -> Result<Option<Entry>> {
        let sql = self.query("SELECT payload FROM rustle_entries WHERE kind=? AND slug=?");
        let row = sqlx::query(&sql)
            .bind(kind)
            .bind(slug)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|r| Ok(serde_json::from_str(&text(&r, 0)?)?))
            .transpose()
    }

    async fn list(&self, kind: &str, drafts: bool, offset: u32) -> Result<Vec<Summary>> {
        let sql = self.query(
            "SELECT slug,title,published,updated FROM rustle_entries
            WHERE kind=? AND published>=? ORDER BY updated DESC,slug ASC LIMIT 50 OFFSET ?",
        );
        sqlx::query(&sql)
            .bind(kind)
            .bind(i64::from(!drafts))
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(|row| {
                Ok(Summary {
                    slug: text(&row, 0)?,
                    title: text(&row, 1)?,
                    published: row.try_get::<i64, _>(2)? != 0,
                    updated: row.try_get(3)?,
                })
            })
            .collect()
    }

    async fn delete(&self, kind: &str, slug: &str) -> Result<bool> {
        let sql = self.query("DELETE FROM rustle_entries WHERE kind=? AND slug=?");
        Ok(sqlx::query(&sql)
            .bind(kind)
            .bind(slug)
            .execute(&self.pool)
            .await?
            .rows_affected()
            > 0)
    }
}
