use super::*;
use crate::{content, inline::safe_link};
use std::fs;

fn file(theme: &str, path: &str, limit: u64) -> Option<Vec<u8>> {
    if theme == "Rustle" || !extensions::safe_path(path) {
        return None;
    }
    let dir = extensions::public_dir(&extensions::root("themes").join(theme))
        .canonicalize()
        .ok()?;
    let item = dir.join(path).canonicalize().ok()?;
    if !item.starts_with(dir) {
        return None;
    }
    let meta = item.metadata().ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    fs::read(item).ok()
}

pub(super) fn asset(theme: &str, path: &str) -> Option<Response> {
    let path = path.trim_start_matches('/');
    let (_, ext) = path.rsplit_once('.')?;
    let mime = match ext {
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "json" if path.starts_with("assets/") => "application/json",
        ext => {
            let (kind, mime) = rustle_core::media::media_type(ext);
            if kind == "file" {
                return None;
            }
            mime
        }
    };
    let body = match (theme, path) {
        (_, "_rustle/blocks.css") => include_bytes!("../../assets/blocks.css").to_vec(),
        ("Rustle", "style.css") => include_bytes!("../../themes/Rustle/style.css").to_vec(),
        ("Rustle", "manrope.woff2") => include_bytes!("../../assets/manrope.woff2").to_vec(),
        (_, file_name) => file(theme, file_name, 16 * 1024 * 1024).or_else(|| {
            (file_name == "favicon.svg")
                .then(|| include_bytes!("../../assets/favicon.svg").to_vec())
        })?,
    };
    Some(
        (
            [
                ("content-type", mime),
                ("x-content-type-options", "nosniff"),
                ("cache-control", "no-cache"),
            ],
            body,
        )
            .into_response(),
    )
}

pub(super) fn load(theme: &str, path: &str, entry: Option<&Entry>) -> Option<String> {
    if theme == "Rustle" {
        return entry.map(|_| include_str!("../../themes/Rustle/index.html").into());
    }
    let template = |name: &str| String::from_utf8(file(theme, name, 1024 * 1024)?).ok();
    let name = path.trim_matches('/');
    if !name.is_empty()
        && let Some(specific) = template(&format!("{name}.html"))
    {
        return Some(specific);
    }
    let item = entry?;
    if !item.slug.is_empty() {
        let template_name = if item.kind == "posts" {
            "post.html"
        } else {
            "page.html"
        };
        if let Some(view) = template(template_name) {
            return Some(view);
        }
    }
    template("index.html")
}

pub(super) struct Document<'a> {
    pub entry: &'a Entry,
    pub settings: &'a Value,
    pub base: &'a str,
    pub path: &'a str,
    pub list: &'a [Summary],
    pub offset: u32,
}

fn escape(text: &str) -> String {
    html! {(text)}.into_string()
}

impl Document<'_> {
    fn links(&self) -> String {
        let kind = &self.entry.kind;
        let items = self.list;
        html!{
            div.entries {
                @for item in items{
                    a href=(format!("/{kind}/{}",item.slug)){
                        span dir="auto"{ (item.title) }
                        time{ (seo::iso_date(item.updated).get(..10).unwrap_or_default()) }
                    }
                }
            }
            nav.paging{
                @if self.offset>0{a rel="prev" href=(format!("/{kind}?offset={}",self.offset.saturating_sub(50))){"← Previous"}}
                @if items.len()==50{a rel="next" href=(format!("/{kind}?offset={}",self.offset.saturating_add(50))){"Next →"}}
            }
        }.into_string()
    }

    pub async fn render(
        &self,
        db: &Cms,
        source: &str,
        theme: &theme::Theme,
        renderer: &renderer::Renderer,
    ) -> Api<String> {
        let ssr = theme.ssr;
        let entry = self.entry;
        let settings = self.settings;
        let single = !entry.slug.is_empty();
        let meta = Metadata::new(settings, self.base, self.path, entry);
        let head = seo::head(settings, self.base, entry, &meta).into_string();
        let fields = &entry.content.fields;
        let featured = fields
            .get("featured")
            .and_then(Value::as_str)
            .filter(|s| safe_link(s));
        let alt = fields
            .get("alt")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let links = self.links();
        let body = content::render(db, &entry.content, entry.updated, Some(settings))
            .await
            .map_err(api_error)?
            .into_string();
        let document = if single {
            html! {
                article {
                    @if let Some(minutes)=fields.get("reading_minutes").and_then(Value::as_u64){
                        small { (minutes) " min read" }
                    }
                    @if let Some(image)=featured{ img.cover src=(image) alt=(alt); }
                    (maud::Html::from_already_escaped(body.clone()))
                }
            }
            .into_string()
        } else {
            links.clone()
        };
        let mut page = json!(entry);
        page["html"] = document.clone().into();
        if !single {
            page["links"] = Value::Array(
                self.list
                    .iter()
                    .map(|item| {
                        json!({
                            "title":item.title,"href":format!("/{}/{}",entry.kind,item.slug)
                        })
                    })
                    .collect(),
            );
        }
        let mount = if ssr && source.contains("{{mount}}") {
            renderer.render(&theme.name, &page).await?
        } else {
            None
        };
        let crumbs=html!{
            @if single&&settings["breadcrumbs"]!=false{
                nav.breadcrumb aria-label="Breadcrumb" {
                    a href="/" { (first(&[value(settings,"home"),"Home"])) }
                    " / "
                    a href=(format!("/{}",entry.kind)){ (if entry.kind=="posts"{"Posts"}else{"Pages"}) }
                }
            }
        }.into_string();

        // Substitutions are single pass. A field that looks like a template
        // variable is ordinary user text and must never be expanded again.
        let mut result = String::new();
        let mut rest = source;
        while let Some((before, after)) = rest.split_once("{{") {
            let Some((key, next)) = after.split_once("}}") else {
                break;
            };
            rest = next;
            result.push_str(before);
            match key.trim() {
                "head" => result.push_str(&head),
                "title" => result.push_str(&escape(&entry.content.title)),
                "site" => result.push_str(&escape(seo::site_name(settings))),
                "description" => result.push_str(&escape(&meta.description)),
                "language" => result.push_str(&escape(first(&[value(settings, "language"), "en"]))),
                "slug" => result.push_str(&entry.slug),
                "kind" => result.push_str(&entry.kind),
                "url" => result.push_str(&escape(&meta.canonical)),
                "featured" => result.push_str(&escape(featured.unwrap_or_default())),
                "links" => result.push_str(&links),
                "breadcrumbs" => result.push_str(&crumbs),
                "body" => result.push_str(&body),
                "content" => result.push_str(&document),
                "mount" if ssr => result.push_str(mount.as_deref().unwrap_or(&document)),
                "client" if !ssr => {
                    result.push_str(r#"<script type="module" src="/client.js"></script>"#)
                }
                "mount" | "client" => {}
                "page" => result.push_str(&seo::script_json(&page)),
                field if field.starts_with("fields.") => {
                    if let Some(data) = fields.get(&field[7..]) {
                        match data {
                            Value::String(s) => result.push_str(&escape(s)),
                            Value::Null => {}
                            other => result.push_str(&escape(&other.to_string())),
                        }
                    }
                }
                _ => {
                    result.push_str("{{");
                    result.push_str(key);
                    result.push_str("}}");
                }
            }
            if result.len() > 8 * 1024 * 1024 {
                return Err((StatusCode::PAYLOAD_TOO_LARGE, "Theme output exceeds 8 MiB"));
            }
        }
        result.push_str(rest);
        Ok(result)
    }
}
