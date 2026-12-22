use super::{
    Api, BAD, CHANGE, CONFLICT, Cms, Json, LIMIT, MISSING, Package, Path, State, StatusCode, file,
    fs, read_package, root, valid_id, wasm,
};
use axum::extract::Multipart;
use std::{
    io::{Cursor, Read, Write},
    path::Path as FsPath,
};
use subtle::ConstantTimeEq;

pub async fn api(
    State(db): State<Cms>,
    Path(kind): Path<String>,
    form: Multipart,
) -> Api<Json<Package>> {
    install(&db, kind, form, None).await.map(Json)
}

pub async fn install(
    db: &Cms,
    kind: String,
    mut form: Multipart,
    csrf: Option<&str>,
) -> Api<Package> {
    if !matches!(kind.as_str(), "themes" | "plugins") {
        return Err(MISSING);
    }
    let mut files = Vec::new();
    let mut verified = csrf.is_none();
    while let Some(field) = form.next_field().await.map_err(|_| BAD)? {
        if field.name() == Some("csrf") {
            let text = field.text().await.map_err(|_| BAD)?;
            if let Some(expected) = csrf {
                verified = bool::from(expected.as_bytes().ct_eq(text.as_bytes()));
            }
        } else if let Some(name) = field.file_name().filter(|v| !v.is_empty()) {
            if files.len() >= 1024 {
                return Err(BAD);
            }
            files.push((
                name.to_owned(),
                field.bytes().await.map_err(|_| BAD)?.to_vec(),
            ));
        }
    }
    if !verified {
        return Err((StatusCode::FORBIDDEN, "Invalid form."));
    }
    let _guard = CHANGE.lock().await;
    let dest = root(&kind);
    let task_kind = kind.clone();
    let pkg = tokio::task::spawn_blocking(move || extract(&dest, &task_kind, files))
        .await
        .map_err(|_| BAD)??;
    db.hooks.notify(
        if kind == "themes" {
            "theme.installed"
        } else {
            "plugin.installed"
        },
        &kind,
        &pkg.id,
        None,
    );
    Ok(pkg)
}

pub fn safe_path(path: &str) -> bool {
    path.len() <= 384
        && path.split('/').count() <= 12
        && path.split('/').all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && !s.ends_with(['.', ' '])
                && s.len() <= 128
                && !matches!(s, "node_modules" | "target")
                && s.chars()
                    .all(|c| c.is_alphanumeric() || ".-_ @+".contains(c))
                && !matches!(
                    s.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "NUL"
                        | "PRN"
                        | "AUX"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        })
}

fn unzip(data: &[u8]) -> Api<Vec<(String, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| BAD)?;
    if zip.len() > 1024 {
        return Err(BAD);
    }
    let mut left = LIMIT * 2;
    let mut files = Vec::new();
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|_| BAD)?;
        if entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err(BAD);
        }
        if entry.is_dir() {
            continue;
        }
        let path = entry.name().map_err(|_| BAD)?.into_owned();
        if path.starts_with("__MACOSX/") || path.ends_with(".DS_Store") {
            continue;
        }
        if !entry.is_file() || !safe_path(&path) || entry.size() > left as u64 {
            return Err(BAD);
        }
        let mut bytes = Vec::new();
        entry
            .take(left as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| BAD)?;
        left = left.checked_sub(bytes.len()).ok_or(BAD)?;
        files.push((path, bytes));
    }
    Ok(files)
}

fn extract(dest: &FsPath, kind: &str, mut files: Vec<(String, Vec<u8>)>) -> Api<Package> {
    let mut stem = String::new();
    if files.len() == 1 && files[0].0.to_ascii_lowercase().ends_with(".zip") {
        stem = files[0].0[..files[0].0.len() - 4].into();
        files = unzip(&files[0].1)?;
    }
    files.retain(|(n, _)| !n.ends_with(".DS_Store"));
    let md = if kind == "plugins" {
        "plugin.md"
    } else {
        "theme.md"
    };
    let path = files
        .iter()
        .map(|(n, _)| n.as_str())
        .find(|n| n.rsplit('/').next() == Some(md))
        .ok_or(BAD)?;
    let (id, strip) = match path.rsplit_once('/') {
        Some((parent, _)) => (parent.to_owned(), true),
        None => (stem, false),
    };
    if !valid_id(&id)
        || ["admin", "Roles", "WordCount", "Rustle"]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&id))
    {
        return Err(BAD);
    }
    let output = dest.join(&id);
    fs::create_dir_all(dest).map_err(|_| BAD)?;
    if output.symlink_metadata().is_ok() {
        return Err(CONFLICT);
    }
    let tmp = tempfile::tempdir_in(dest).map_err(|_| BAD)?;
    for (name, data) in files {
        if !safe_path(&name) {
            return Err(BAD);
        }
        let relative = if strip {
            name.strip_prefix(&id)
                .and_then(|s| s.strip_prefix('/'))
                .ok_or(BAD)?
        } else {
            &name
        };
        let path = tmp.path().join(relative);
        fs::create_dir_all(path.parent().ok_or(BAD)?).map_err(|_| BAD)?;
        fs::File::create_new(&path)
            .and_then(|mut f| f.write_all(&data))
            .map_err(|_| BAD)?;
    }
    let pkg = read_package(tmp.path(), &id, kind).ok_or(BAD)?;
    if !pkg.ready {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            if kind == "plugins" {
                "Provide plugin.wasm and valid hooks in plugin.md."
            } else {
                "Include index.html or a browser build in dist/index.html."
            },
        ));
    }
    if kind == "plugins" {
        let bytes = file(&tmp.path().join("plugin.wasm"), 2 * 1024 * 1024).ok_or(BAD)?;
        wasm::Guest::load(&bytes).map_err(|_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Invalid WebAssembly plugin or ABI.",
            )
        })?;
    }
    fs::rename(tmp.path(), output).map_err(|_| BAD)?;
    Ok(pkg)
}

#[test]
fn rejects_partial_install_and_preserves_packages() {
    let dir = tempfile::tempdir().unwrap();
    let valid = vec![
        ("Asar/theme.md".into(), b"name: Asar".to_vec()),
        ("Asar/index.html".into(), b"hello".to_vec()),
    ];
    for path in [
        "../other",
        "Asar/../other",
        "/absolute",
        "Asar/.env",
        "Asar/d:\\test",
        "Asar/aux.txt",
        "Other/foo",
    ] {
        let mut invalid = valid.clone();
        invalid.push((path.into(), vec![]));
        assert!(extract(dir.path(), "themes", invalid).is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
    assert_eq!(
        extract(dir.path(), "themes", valid.clone())
            .unwrap()
            .framework,
        "HTML"
    );
    assert_eq!(extract(dir.path(), "themes", valid).unwrap_err(), CONFLICT);
}
