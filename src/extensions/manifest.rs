use serde::Serialize;
use std::{fs, path::Path};

#[derive(Clone, Debug, Serialize, Default)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub features: Vec<String>,
    pub hooks: Vec<String>,
    pub priority: i16,
    pub framework: String,
    pub ready: bool,
    pub active: bool,
}

fn list(value: &str) -> Vec<String> {
    value
        .trim_matches(['[', ']'])
        .split(',')
        .map(|s| s.trim().trim_matches('"'))
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub fn parse(id: &str, text: &str) -> Option<Package> {
    if text.len() > 32 * 1024 || !valid_id(id) {
        return None;
    }
    let mut pkg = Package {
        id: id.into(),
        ..Default::default()
    };
    let mut bullets = "";
    let mut lines = text.trim().lines().peekable();
    if lines.peek().is_some_and(|s| s.trim() == "---") {
        lines.next();
    }
    for line in lines {
        let line = line.trim();
        if line == "---" {
            break;
        }
        if let Some(item) = line.strip_prefix("- ") {
            match bullets {
                "features" => pkg.features.push(item.into()),
                "hooks" => pkg.hooks.push(item.into()),
                _ => {}
            }
            continue;
        }
        if let Some(title) = line.strip_prefix("# ") {
            pkg.name = title.into();
            continue;
        }
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let val = val.trim().trim_matches('"');
        bullets = key.trim();
        match bullets {
            "name" => pkg.name = val.into(),
            "description" => pkg.description = val.into(),
            "features" => pkg.features = list(val),
            "version" => pkg.version = val.into(),
            "hooks" => pkg.hooks = list(val),
            "priority" => pkg.priority = val.parse().ok()?,
            _ => {}
        }
    }
    (!pkg.name.is_empty() && pkg.name.len() <= 128).then_some(pkg)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

pub fn file(path: &Path, max: u64) -> Option<Vec<u8>> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    fs::read(path).ok()
}

pub fn detect(dir: &Path) -> String {
    let package = file(&dir.join("package.json"), 512 * 1024)
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .unwrap_or_default();
    for (key, name) in [
        ("@angular/core", "Angular"),
        ("svelte", "Svelte"),
        ("vue", "Vue"),
        ("react", "React"),
        ("solid-js", "Solid"),
        ("preact", "Preact"),
        ("astro", "Astro"),
        ("lit", "Lit"),
    ] {
        if ["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .any(|k| package[k].get(key).is_some())
        {
            return name.into();
        }
    }
    let mut pending = vec![dir.to_owned()];
    let mut count = 0;
    let mut framework = "HTML";
    while let Some(folder) = pending.pop() {
        for e in fs::read_dir(folder).into_iter().flatten().flatten() {
            count += 1;
            if count > 1024 {
                return framework.into();
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target") {
                continue;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                pending.push(e.path());
                continue;
            }
            if !t.is_file() {
                continue;
            }
            if name == "angular.json" || name.ends_with(".component.ts") {
                return "Angular".into();
            }
            match name.rsplit('.').next() {
                Some("svelte") => return "Svelte".into(),
                Some("vue") => return "Vue".into(),
                Some("jsx" | "tsx") => framework = "React",
                Some("wasm") if framework == "HTML" => framework = "WebAssembly",
                _ => {}
            }
        }
    }
    framework.into()
}

#[test]
fn metadata_cannot_force_framework() {
    let p = parse(
        "Asar",
        "---\nname: Asar\nframework: React\nfeatures:\n  - Dark\n  - Blog\n---\n",
    )
    .unwrap();
    assert_eq!(p.features, ["Dark", "Blog"]);
    assert_eq!(p.framework, "");
    assert!(parse("../outside", "name: Test").is_none());
}
