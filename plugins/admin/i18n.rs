use axum::{
    extract::Request,
    http::{Method, header},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use maud::{Html, html};
use serde::Deserialize;
use std::{collections::BTreeMap, fs, sync::LazyLock};
use url::form_urlencoded;

#[derive(Default, Deserialize)]
pub struct Language {
    #[serde(skip)]
    pub code: String,
    name: String,
    #[serde(default)]
    rtl: bool,
    messages: BTreeMap<String, String>,
}

impl Language {
    pub fn direction(&self) -> &'static str {
        if self.rtl { "rtl" } else { "ltr" }
    }
}

type Catalog = BTreeMap<String, Language>;
static LANGUAGES: LazyLock<Catalog> = LazyLock::new(|| load(crate::extensions::root("locales")));

fn load(dir: std::path::PathBuf) -> Catalog {
    let mut languages = Catalog::new();
    let english = Language {
        name: "English".into(),
        ..Language::default()
    };
    languages.insert("en".into(), english);
    let persian = serde_json::from_str(include_str!("locales/fa.json")).expect("built-in locale");
    languages.insert("fa".into(), persian);

    for file in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = file.path();
        let Some(code) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !(2..=3).contains(&code.len())
            || !code.bytes().all(|c| c.is_ascii_lowercase())
            || path.extension().is_none_or(|ext| ext != "json")
            || !file.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        let Some(locale) = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Language>(&bytes).ok())
        else {
            eprintln!("Skipping unreadable translation file {}", path.display());
            continue;
        };
        let language = languages.entry(code.into()).or_default();
        language.name = locale.name;
        language.rtl = locale.rtl;
        language.messages.extend(locale.messages);
    }
    for (code, language) in &mut languages {
        language.code.clone_from(code);
    }
    languages
}

tokio::task_local!(static LANGUAGE: &'static Language);
tokio::task_local!(static PAGE: String);

pub async fn localize(request: Request, next: Next) -> Response {
    let path = if request.uri().path() == "/setup" {
        "/setup"
    } else {
        "/admin"
    };
    let mut page = path.to_owned();
    if request.method() == Method::GET && request.uri().path() == path {
        let query = request.uri().query().unwrap_or_default();
        let mut choice = None;
        let mut keep = form_urlencoded::Serializer::new(String::new());
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            match key.as_ref() {
                "lang" => choice = LANGUAGES.get(value.as_ref()),
                // Never copy an OIDC authorization code or state into a link.
                "view" | "kind" | "slug" | "restore" | "q" | "status" | "offset" => {
                    keep.append_pair(&key, &value);
                }
                _ => {}
            }
        }
        let query = keep.finish();
        if !query.is_empty() {
            page.push('?');
            page.push_str(&query);
        }
        if let Some(language) = choice {
            let cookie = format!(
                "rustle_lang={}; Path=/; Max-Age=31536000; SameSite=Lax",
                language.code
            );
            return ([(header::SET_COOKIE, cookie)], Redirect::to(&page)).into_response();
        }
    }

    let headers = request.headers();
    let cookie = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.split(';')
                .find_map(|part| part.trim().strip_prefix("rustle_lang="))
        })
        .and_then(|code| LANGUAGES.get(code));
    let language = cookie
        .or_else(|| {
            headers
                .get(header::ACCEPT_LANGUAGE)?
                .to_str()
                .ok()?
                .split(',')
                .find_map(|tag| LANGUAGES.get(tag.trim().split(['-', ';']).next()?))
        })
        .unwrap_or(&LANGUAGES["en"]);
    LANGUAGE
        .scope(language, PAGE.scope(page, next.run(request)))
        .await
}

pub fn current() -> &'static Language {
    LANGUAGE
        .try_with(|language| *language)
        .unwrap_or(&LANGUAGES["en"])
}

pub fn picker() -> Html {
    let mut page = PAGE.with(Clone::clone);
    page.push(if page.contains('?') { '&' } else { '?' });
    html! {
        @for language in LANGUAGES.values().filter(|l| l.code != current().code) {
            a.language href=(format!("{page}lang={}", language.code)) lang=(language.code) { (language.name) }
        }
    }
}

pub fn t(text: &str) -> &str {
    current()
        .messages
        .get(text)
        .map(String::as_str)
        .unwrap_or(text)
}
