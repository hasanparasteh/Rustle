mod manifest;
pub mod theme;
mod upload;
mod wasm;

use crate::{
    application::{Cms, StorageResult},
    http::{Api, MISSING, database_error},
    word_count::WordCount,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    routing::{get, post, put},
};
pub use manifest::Package;
use manifest::{file, parse, valid_id};
use rustle_core::hooks::{Plugin, Registry};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path as FsPath, PathBuf},
    sync::Arc,
};
use tokio::sync::Mutex;
#[cfg(feature = "site")]
pub use upload::safe_path;

static CHANGE: Mutex<()> = Mutex::const_new(());
const BAD: (StatusCode, &str) = (StatusCode::BAD_REQUEST, "Invalid or incomplete package.");
const CONFLICT: (StatusCode, &str) = (StatusCode::CONFLICT, "This package is already installed.");
pub const LIMIT: usize = 16 * 1024 * 1024;

pub const HOOKS: &[&str] = &[
    "app.start",
    "app.routes",
    "app.ready",
    "app.stop",
    "http.request",
    "http.response",
    "http.denied",
    "auth.authorize",
    "auth.attempt",
    "auth.login",
    "auth.logout",
    "auth.failed",
    "auth.account",
    "auth.factor",
    "auth.team",
    "content.before_list",
    "content.after_list",
    "content.before_read",
    "content.after_read",
    "content.before_validate",
    "content.after_validate",
    "content.before_save",
    "content.after_save",
    "content.before_publish",
    "content.after_publish",
    "content.before_draft",
    "content.after_draft",
    "content.before_delete",
    "content.after_delete",
    "content.error",
    "store.before",
    "store.after",
    "store.error",
    "settings.read",
    "settings.before_save",
    "settings.after_save",
    "settings.deleted",
    "media.before_upload",
    "media.after_upload",
    "media.read",
    "theme.installed",
    "theme.activated",
    "plugin.installed",
    "plugin.enabled",
    "plugin.disabled",
    "site.before_render",
    "site.after_render",
    "site.cache_hit",
    "admin.view",
    "seo.updated",
];

pub fn root(kind: &str) -> PathBuf {
    env::var_os("RUSTLE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(kind)
}

pub fn public_dir(dir: &FsPath) -> PathBuf {
    let dist = dir.join("dist");
    if dist.symlink_metadata().is_ok_and(|m| m.is_dir()) && dist.join("index.html").is_file() {
        dist
    } else {
        dir.to_owned()
    }
}

fn read_package(dir: &FsPath, id: &str, kind: &str) -> Option<Package> {
    if !valid_id(id) || !dir.symlink_metadata().ok()?.is_dir() {
        return None;
    }
    let md = if kind == "themes" {
        "theme.md"
    } else {
        "plugin.md"
    };
    let raw = file(&dir.join(md), 32 * 1024)?;
    let mut pkg = parse(id, std::str::from_utf8(&raw).ok()?)?;
    if kind == "themes" {
        pkg.framework = manifest::detect(dir);
        pkg.ready = file(&public_dir(dir).join("index.html"), 1024 * 1024)
            .is_some_and(|b| std::str::from_utf8(&b).is_ok());
    } else {
        let mut unique = BTreeSet::new();
        pkg.ready = !pkg.hooks.is_empty()
            && pkg
                .hooks
                .iter()
                .all(|hook| HOOKS.contains(&hook.as_str()) && unique.insert(hook))
            && dir
                .join("plugin.wasm")
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= 2 * 1024 * 1024);
    }
    Some(pkg)
}
pub fn package(kind: &str, id: &str) -> Option<Package> {
    if !valid_id(id) {
        return None;
    }
    let mut p = match (kind, id) {
        ("plugins", "WordCount") => parse(id, include_str!("../../plugins/WordCount/plugin.md"))?,
        ("plugins", "Roles") if cfg!(feature = "admin") => {
            parse(id, include_str!("../../plugins/Roles/plugin.md"))?
        }
        ("plugins", "admin") if cfg!(feature = "admin") => {
            parse(id, include_str!("../../plugins/admin/plugin.md"))?
        }
        ("themes", "Rustle") => {
            let mut p = parse(id, include_str!("../../themes/Rustle/theme.md"))?;
            p.framework = "HTML".into();
            p
        }
        _ => return read_package(&root(kind).join(id), id, kind),
    };
    p.ready = true;
    Some(p)
}

fn load(id: &str) -> StorageResult<(Package, Arc<dyn Plugin>)> {
    let p = package("plugins", id)
        .filter(|p| p.ready)
        .ok_or("missing or incomplete plugin")?;
    let plugin: Arc<dyn Plugin> = if id == "WordCount" {
        Arc::new(WordCount)
    } else {
        let bytes = file(
            &root("plugins").join(id).join("plugin.wasm"),
            2 * 1024 * 1024,
        )
        .ok_or("missing plugin.wasm")?;
        Arc::new(wasm::Guest::load(&bytes)?)
    };
    Ok((p, plugin))
}

async fn enabled(db: &Cms) -> StorageResult<BTreeSet<String>> {
    Ok(db
        .setting("plugins")
        .await?
        .unwrap_or_else(|| BTreeSet::from(["WordCount".to_owned()])))
}

fn prepare(ids: &BTreeSet<String>) -> StorageResult<Registry> {
    let mut listeners = ids
        .iter()
        .map(|id| load(id))
        .collect::<StorageResult<Vec<_>>>()?;
    listeners.sort_by_key(|(p, _)| p.priority);
    let mut registry = Registry::default();
    for (p, plugin) in listeners {
        registry.register(&p.hooks, plugin)
    }
    Ok(registry)
}

pub async fn start(db: &Cms) -> StorageResult<()> {
    let ids = enabled(db).await?;
    db.hooks.replace(prepare(&ids)?);
    db.invalidate();
    Ok(())
}

pub async fn catalog(db: &Cms, kind: &str) -> Api<Vec<Package>> {
    let mut ids = BTreeSet::new();
    let mut active = BTreeSet::new();
    match kind {
        "plugins" => {
            ids.insert("WordCount".to_owned());
            active = enabled(db).await.map_err(database_error)?;
            if cfg!(feature = "admin") {
                for name in ["admin", "Roles"] {
                    ids.insert(name.into());
                    active.insert(name.into());
                }
            }
        }
        "themes" => {
            ids.insert("Rustle".to_owned());
            let saved = db
                .setting::<serde_json::Value>("theme")
                .await
                .map_err(database_error)?
                .unwrap_or_default();
            let id = saved["name"]
                .as_str()
                .filter(|id| package(kind, id).is_some_and(|p| p.ready))
                .unwrap_or("Rustle");
            active.insert(id.into());
        }
        _ => return Err(MISSING),
    }
    if let Ok(entries) = fs::read_dir(root(kind)) {
        for entry in entries.flatten() {
            if let Ok(name) = entry.file_name().into_string() {
                ids.insert(name);
            }
        }
    }
    Ok(ids
        .into_iter()
        .filter_map(|id| package(kind, &id))
        .map(|mut p| {
            p.active = active.contains(&p.id);
            p
        })
        .collect())
}

pub async fn toggle(db: &Cms, id: String, enable: bool) -> Api<()> {
    if matches!(id.as_str(), "admin" | "Roles") || !valid_id(&id) {
        return Err(BAD);
    }
    let _guard = CHANGE.lock().await;
    let mut ids = enabled(db).await.map_err(database_error)?;
    if enable {
        ids.insert(id.clone());
    } else {
        ids.remove(&id);
    }
    if ids.len() > 32 {
        return Err((StatusCode::BAD_REQUEST, "At most 32 active plugins."));
    }
    let next = ids.clone();
    let registry = tokio::task::spawn_blocking(move || prepare(&next))
        .await
        .map_err(|_| BAD)?
        .map_err(|_| BAD)?;
    db.save_setting("plugins", &ids)
        .await
        .map_err(database_error)?;
    db.hooks.replace(registry);
    db.invalidate();
    db.hooks.notify(
        if enable {
            "plugin.enabled"
        } else {
            "plugin.disabled"
        },
        "plugins",
        &id,
        None,
    );
    Ok(())
}

#[derive(Deserialize)]
struct Change {
    enabled: bool,
}
async fn change(
    State(db): State<Cms>,
    Path(id): Path<String>,
    Json(data): Json<Change>,
) -> Api<StatusCode> {
    toggle(&db, id, data.enabled).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes(admin: Router<Cms>) -> Router<Cms> {
    admin
        .route("/theme", put(theme::activate))
        .route(
            "/plugins",
            get(|State(db): State<Cms>| async move { catalog(&db, "plugins").await.map(Json) }),
        )
        .route("/plugins/{id}", put(change))
        .route(
            "/themes",
            get(|State(db): State<Cms>| async move { catalog(&db, "themes").await.map(Json) }),
        )
        .route("/hooks", get(|| async { Json(HOOKS) }))
        .route(
            "/packages/{kind}",
            post(upload::api).layer(DefaultBodyLimit::max(LIMIT)),
        )
}
#[cfg(feature = "admin")]
pub use upload::install;
