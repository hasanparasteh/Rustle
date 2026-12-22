//! An autosave belongs to one author and one base version. Editorial revisions
//! are shared by writers and restored to the form before an explicit save.
use super::*;
use crate::http::database_error;
use sha2::{Digest, Sha256};

pub(super) fn key(kind: &str, slug: &str, author: Option<&User>) -> String {
    let mut digest = Sha256::new();
    digest.update(format!("{kind}/{slug}"));
    if let Some(user) = author {
        digest.update(format!("/{}/{}", user.provider, user.name))
    }
    format!(
        "{}-{:x}",
        if author.is_some() { "auto" } else { "versions" },
        digest.finalize()
    )
}

pub struct Versions {
    previous: Vec<Entry>,
    unsaved: Option<Entry>,
}

impl Versions {
    pub async fn load(db: &Cms, user: &User, entry: &Entry) -> Api<Self> {
        let kind = &entry.kind;
        let slug = &entry.slug;
        let previous = if slug.is_empty() {
            Vec::new()
        } else {
            db.setting(&key(kind, slug, None))
                .await
                .map_err(database_error)?
                .unwrap_or_default()
        };
        let unsaved = db
            .setting::<Entry>(&key(kind, slug, Some(user)))
            .await
            .map_err(database_error)?
            .filter(|copy| copy.updated == entry.updated);
        Ok(Self { previous, unsaved })
    }

    pub fn restore(&self, choice: &str, entry: &mut Entry) -> Api<()> {
        if choice.is_empty() {
            return Ok(());
        }
        let source = if choice == "auto" {
            self.unsaved.as_ref()
        } else {
            choice
                .parse::<usize>()
                .ok()
                .and_then(|index| self.previous.get(index))
        }
        .ok_or(BAD)?;
        if entry.updated == 0 {
            entry.slug = source.slug.clone();
        }
        entry.content = source.content.clone();
        Ok(())
    }

    pub fn controls(&self, entry: &Entry) -> Markup {
        let slug = if entry.updated == 0 { "" } else { &entry.slug };
        let edit = format!("/admin?view=edit&kind={}&slug={slug}", entry.kind);
        html! {
            @if self.unsaved.is_some(){
                div.recover{
                    a href=(format!("{edit}&restore=auto")){(t("Recover autosave"))}
                    button type="submit" name="action" value="discard" formnovalidate { (t("Discard")) }
                }
            }
            @if !self.previous.is_empty(){
                details {
                    summary{(t("Revisions"))}
                    @for (i,copy) in self.previous.iter().enumerate(){
                        a.revision href=(format!("{edit}&restore={i}")) {
                            time dir="ltr"{(crate::seo::iso_date(copy.updated))}
                            bdi{(copy.content.title)}
                        }
                    }
                }
            }
        }
    }
}

pub async fn keep(db: &Cms, entry: Entry) -> Api<()> {
    let key = key(&entry.kind, &entry.slug, None);
    let mut previous: Vec<Entry> = db
        .setting(&key)
        .await
        .map_err(database_error)?
        .unwrap_or_default();
    if previous
        .first()
        .is_some_and(|last| last.updated == entry.updated)
    {
        return Ok(());
    }
    previous.insert(0, entry);
    previous.truncate(10);
    let mut bytes = 0;
    previous.retain(|version| {
        bytes += serde_json::to_vec(version).map_or(usize::MAX, |value| value.len());
        bytes <= 4 * 1024 * 1024
    });
    db.save_setting(&key, &previous)
        .await
        .map_err(database_error)
}

pub async fn autosave(db: &Cms, user: &User, entry: Entry) -> Api<Response> {
    let slug = if entry.updated == 0 { "" } else { &entry.slug };
    db.save_setting(&key(&entry.kind, slug, Some(user)), &entry)
        .await
        .map_err(database_error)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn discard(db: &Cms, user: &User, kind: &str, slug: &str, deleted: bool) -> Api<()> {
    db.remove_setting(&key(kind, slug, Some(user)))
        .await
        .map_err(database_error)?;
    if deleted {
        db.remove_setting(&key(kind, slug, None))
            .await
            .map_err(database_error)?;
    }
    Ok(())
}
