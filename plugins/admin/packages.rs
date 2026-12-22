use super::*;
use crate::extensions::{self, theme};
use axum::extract::{Multipart, Path};

pub(super) async fn upload(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    Path(kind): Path<String>,
    headers: HeaderMap,
    form: Multipart,
) -> Api<Response> {
    let user = access
        .sessions
        .user(&headers_for_session(headers))
        .await
        .ok_or(DENIED)?;
    if user.role != Role::Admin {
        return Err(DENIED);
    }
    match extensions::install(&db,kind.clone(),form,Some(&user.csrf)).await{
        Ok(_)=>Ok(Redirect::to(&format!("/admin?view={kind}")).into_response()),
        Err((code,error))=>Ok((code,document("packages","Installation failed",html!{
            (nav(&kind,&user))main{section{h1{"Installation failed"}p{(error)} a href=(format!("/admin?view={kind}")){"Back to installed packages"}}}
        })).into_response())
    }
}

pub(super) async fn change(db: &Cms, fields: &Fields) -> Api<Response> {
    let id = fields.get("package").ok_or(BAD)?.clone();
    let kind = match fields.get("action").map(String::as_str) {
        Some("enable" | "disable") => {
            extensions::toggle(db, id, fields["action"] == "enable").await?;
            "plugins"
        }
        Some("activate") => {
            let value = theme::Theme {
                name: id,
                ssr: fields.contains_key("ssr"),
                cache_seconds: fields
                    .get("cache_seconds")
                    .ok_or(BAD)?
                    .parse()
                    .map_err(|_| BAD)?,
            };
            let _ = theme::activate(State(db.clone()), axum::Json(value)).await?;
            "themes"
        }
        _ => return Err(BAD),
    };
    Ok(Redirect::to(&format!("/admin?view={kind}")).into_response())
}

pub(super) async fn view(db: &Cms, kind: &str, user: &User) -> Api<Markup> {
    let themes = kind == "themes";
    let pkgs = extensions::catalog(db, kind).await?;
    let current = theme::current(db).await?;
    Ok(html! {
        section {
            div.bar {h1{(t(if themes{"Themes"}else{"Plugins"}))}
                a.file href="#install" {"+ " (t("Install"))}
            }
            p{(t(if themes{"Choose the design visitors see. Rustle detects the framework from the package."}else{"Activate extensions to run them on their registered hooks."}))}
            div.packages {
                @for p in pkgs {
                    article.package.active[p.active] {
                        div.bar {
                            h2{(p.name)}
                            @if p.active{span.live{(t("Active"))}} @else if !p.ready {span.review {(t("Build required"))}}
                        }
                        p{(p.description)}
                        @if !p.features.is_empty(){small{(p.features.join("  ·  "))}}
                        small{
                            @if themes{(p.framework)} @else{code{(p.hooks.join(", "))}}
                            @if !p.version.is_empty(){" · v"(p.version)}
                        }
                        @if matches!(p.id.as_str(),"admin"|"Roles") {small{(t("Bundled with this installation"))}}
                        @else if p.ready {form method="post" action="/admin" {
                            (csrf(user))input type="hidden" name="package" value=(p.id);
                            @if themes {
                                details {
                                    summary{(t("Rendering"))}
                                    label{input type="checkbox" name="ssr" checked[current.ssr];(t("Server rendering"))}
                                    label{(t("Cache in seconds")) input name="cache_seconds" type="number" min="0" max="65535" value=(current.cache_seconds) required;}
                                }
                                button.primary[!p.active] name="action" value="activate" { (t(if p.active{"Save settings"}else{"Activate"})) }
                            } @else {
                                footer{button.primary[!p.active] name="action" value=(if p.active{"disable"}else{"enable"}) {(t(if p.active{"Disable"}else{"Enable"}))}}
                            }
                        }}
                    }
                }
            }
            div #install{
                h2{(t(if themes{"Install a theme"}else{"Install a plugin"}))}
                p{(t(if themes{"Include theme.md and index.html or dist/index.html."}else{"Include plugin.md and plugin.wasm. New plugins start disabled."})) " " (t("Up to 16 MiB."))}
                @for (label,folder) in [("ZIP archive",false),("Folder",true)]{
                    form.tools method="post" enctype="multipart/form-data" action=(format!("/admin/install/{kind}")){
                        (csrf(user))
                        label{(t(label))input name="files" type="file" webkitdirectory[folder] multiple[folder] accept=[(!folder).then_some(".zip")] required;}
                        button{(t("Install"))}
                    }
                }
            }
        }
    })
}
