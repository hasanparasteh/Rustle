//! Private per-writer templates. Inserting a pattern makes an independent copy.
use super::*;
use crate::http::database_error;
use std::collections::BTreeMap;

type Patterns = BTreeMap<String, Vec<Block>>;

fn key(user: &User) -> String {
    revisions::key("patterns", "", Some(user))
}

async fn load(db: &Cms, user: &User) -> Api<Patterns> {
    Ok(db
        .setting(&key(user))
        .await
        .map_err(database_error)?
        .unwrap_or_default())
}

pub(super) async fn controls(db: &Cms, user: &User) -> Api<Markup> {
    let patterns = load(db, user).await?;
    Ok(html! {
        details #my-patterns {
            summary { (t("My patterns")) }
            p { (t("Save the current block or the blocks selected in list view.")) }
            div.tools {
                input #pattern-name maxlength="60" placeholder=(t("Pattern name")) aria-label=(t("Pattern name"));
                button #save-pattern type="button" { (t("Save pattern")) }
            }
            small #pattern-status role="status" data-error=(t("Choose a unique name and up to 30 blocks.")) {}
            div #saved-patterns data-patterns=(json!(patterns)) data-delete=(t("Delete pattern")) {}
        }
    })
}

pub(super) async fn change(db: &Cms, user: &User, fields: &Fields) -> Api<Response> {
    static CHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let name = fields.get("name").ok_or(BAD)?.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(BAD);
    }
    let _guard = CHANGE.lock().await;
    let mut patterns = load(db, user).await?;
    if fields["action"] == "remove-pattern" {
        patterns.remove(name);
    } else {
        let data = fields.get("data").ok_or(BAD)?;
        let blocks: Vec<Block> = serde_json::from_str(data).map_err(|_| BAD)?;
        if patterns.len() >= 20
            || patterns.contains_key(name)
            || !(1..=30).contains(&blocks.len())
            || blocks
                .iter()
                .any(|b| !TYPES.iter().any(|(id, _)| *id == b.kind))
        {
            return Err(BAD);
        }
        patterns.insert(name.to_owned(), blocks);
    }
    if serde_json::to_vec(&patterns).map_err(|_| BAD)?.len() > 256 * 1024 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Pattern library exceeds 256 KiB.",
        ));
    }
    db.save_setting(&key(user), &patterns)
        .await
        .map_err(database_error)?;
    Ok(axum::Json(patterns).into_response())
}
