#[path = "account.rs"]
mod account;
#[path = "checks.rs"]
mod checks;
#[path = "insights.rs"]
mod insights;
#[path = "library.rs"]
mod library;
#[path = "packages.rs"]
mod packages;
#[path = "search.rs"]
mod search;

use super::{
    Access, Api, Cms,
    auth::{self, Role, User},
    i18n::{self, t},
    roles::Permission,
};
use crate::{domain::Content, http::api_error};
use axum::{
    Extension, Form, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use maud::{DOCTYPE, Html as Markup, html};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use subtle::ConstantTimeEq;
use time::OffsetDateTime;

type Fields = HashMap<String, String>;
const BAD: (StatusCode, &str) = (StatusCode::BAD_REQUEST, "Invalid form.");
const DENIED: (StatusCode, &str) = (StatusCode::FORBIDDEN, "Permission denied.");

pub fn routes(access: Access) -> Router<Cms> {
    Router::new()
        .route("/admin", get(page).post(submit))
        .route(
            "/admin/install/{kind}",
            post(packages::upload).layer(DefaultBodyLimit::max(crate::extensions::LIMIT)),
        )
        .route(
            "/admin/files/upload",
            post(library::upload).layer(DefaultBodyLimit::max(crate::media::MAX_UPLOAD + 8192)),
        )
        .route("/admin/files/list", get(library::list))
        .layer(Extension(access))
}

pub fn document(view: &str, title: &str, body: Markup) -> Response {
    let language = i18n::current();
    let html = html! {
        (DOCTYPE)
        html lang=(language.code) dir=(language.direction()) {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (t(title)) " · Rustle" }
                link rel="icon" href="/favicon.svg";
                link rel="stylesheet" href="/panel/panel.css";
                @if matches!(view,"editor"|"editor-preview"){
                    link rel="stylesheet" href="/panel/blocks.css";
                }
                @if view=="editor"&&cfg!(feature="editor"){
                    script type="module" src="/panel/editor.js" {}
                }
            }
            body data-view=(view) { (body) }
        }
    };
    ([
        ("content-security-policy","default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' data: https:; frame-src https://www.youtube-nocookie.com https://player.vimeo.com; style-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
        ("cache-control","no-store"), ("x-robots-tag","noindex, nofollow"),
        ("referrer-policy","no-referrer"),("x-content-type-options","nosniff")
    ],Html(html.into_string())).into_response()
}

pub(super) fn brand() -> Markup {
    html! {
        a.brand href="/admin" dir="ltr" {
            img src="/favicon.svg" width="32" height="32" alt="";
            "Rustle"
        }
    }
}

fn login(options: &Value, error: &str) -> Response {
    let setup = options["setup"] == true && options["local"] == true;
    document(
        "login",
        "Sign in",
        html! {
            main {
                section.auth #login {
                    div.bar { (brand()) (i18n::picker()) }
                    h1 { (t(if setup {"Create your account"}else{"Welcome back"})) }
                    p { (t(if setup {"Set up the first administrator."}else{"Sign in to your workspace."})) }
                    @if !error.is_empty(){ p.alert role="alert"{ (t(error)) } }
                    @if options["local"]==true {
                        form action="/admin" method="post" {
                            @if setup {
                                label {
                                    (t("Setup token"))
                                    input type="password" name="token" autocomplete="off" required;
                                }
                                label {
                                    (t("Email"))
                                    input name="email" type="email" autocomplete="email" required;
                                }
                            }
                            label {
                                (t(if setup {"Username"} else {"Username or email"}))
                                input name="identity" id="identity" autocomplete="username" autofocus required;
                            }
                            label {
                                (t("Password"))
                                input id="password" type="password" name="password"
                                    minlength=[setup.then_some("15")]
                                    autocomplete=(if setup{"new-password"}else{"current-password"}) required;
                            }
                            @if options["two_factor"]==true {
                                label {
                                    (t("Authenticator or recovery code"))
                                    input name="code" autocomplete="one-time-code";
                                }
                            }
                            button.primary name="action" value=(if setup{"setup"}else{"login"}) {
                                (t(if setup {"Create account"}else{"Sign in"}))
                            }
                        }
                    }
                    @if cfg!(feature="sso") { (providers(options)) }
                }
            }
        },
    )
}

fn providers(options: &Value) -> Markup {
    let configured = |name: &str| {
        options["providers"]
            .as_array()
            .is_some_and(|list| list.iter().any(|v| v == name))
    };
    html! {
        div.sso{
            div.divider { (t("Single sign-on")) }
            @if configured("oidc"){
                a.file #oidc href="/admin?provider=oidc" {
                    (t("Continue with")) " " (std::env::var("RUSTLE_OIDC_LABEL").unwrap_or_else(|_|"Keycloak".into()))
                }
            } @else { (inactive("Keycloak / OIDC")) }
            @if configured("ad"){
                details {
                    summary { "Microsoft Active Directory" }
                    form action="/login/directory" method="post" {
                        label { (t("Directory username")) input name="identity" required autocomplete="username"; }
                        label { (t("Password")) input name="password" type="password" autocomplete="current-password" required; }
                        button { (t("Continue with")) " Active Directory" }
                    }
                }
            } @else { (inactive("Microsoft Active Directory")) }
            @if configured("proxy"){
                a.file href="/login/kerberos" { (t("Continue with")) " Kerberos" }
            } @else { (inactive("Kerberos")) }
        }
    }
}

fn inactive(provider: &str) -> Markup {
    html! { div.inactive{ (provider) small{ (t("Not configured")) } } }
}

fn headers_for_session(mut headers: HeaderMap) -> HeaderMap {
    let token = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.split(';')
                .find_map(|s| s.trim().strip_prefix("rustle_session="))
        })
        .unwrap_or_default();
    if let Ok(value) = format!("Bearer {token}").parse() {
        headers.insert(header::AUTHORIZATION, value);
    }
    headers
}

fn with_cookie(token: &str, response: Response) -> Response {
    let secure = if std::env::var_os("RUSTLE_TLS_CERT").is_some()
        || std::env::var("RUSTLE_SECURE_COOKIES").as_deref() == Ok("1")
    {
        "; Secure"
    } else {
        ""
    };
    let ttl = if token.is_empty() { 0 } else { 28800 };
    let cookie = format!(
        "rustle_session={token}; HttpOnly; SameSite=Strict; Path=/admin; Max-Age={ttl}{secure}"
    );
    ([(header::SET_COOKIE, cookie)], response).into_response()
}

pub(super) fn sign_in(token: &str) -> Response {
    with_cookie(token, Redirect::to("/admin").into_response())
}

fn csrf(user: &User) -> Markup {
    html! {input type="hidden" name="csrf" value=(user.csrf);}
}

fn nav(view: &str, user: &User) -> Markup {
    let link = |id: &str, name: &str, path: &str| {
        html! {
            a href=(format!("/admin?view={id}")) aria-current=(view==id) {
                svg viewBox="0 0 24 24" fill="none" stroke="currentColor"
                    stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" {
                    path d=(path) {}
                }
                (t(name))
            }
        }
    };
    html! {
        header {
            (brand())
            nav {
                small { (t("Content")) }
                (link("posts","Posts","M4 20h4L21 7l-4-4L4 16zM14 6l4 4"))
                (link("pages","Pages","M5 3h10l4 4v14H5zM14 3v6h5M9 13h6m-6 4h6"))
                @if user.role.allows(Permission::Write){
                    (link("media","Media","M3 4h18v16H3zM4 17l6-6 4 4 2-2 5 5M15 8a1 1 0 1 0 2 0a1 1 0 1 0-2 0"))
                }
                small { (t("Workspace")) }
                @if user.role.allows(Permission::SearchSettings){
                    (link("seo","SEO","M3 19h18M5 15l5-6 4 3 6-8M15 4h5v5"))
                }
                @if user.role.allows(Permission::Configure){
                    (link("themes","Themes","M3 4h18v16H3zM3 9h18M10 9v11"))
                    (link("plugins","Plugins","M4 3h7v7H4zM14 3h6v7h-6zM4 14h7v7H4zM14 17h7m-3.5-3.5v7"))
                }
                @if user.owner {
                    (link("users","Users","M3 20v-1a6 5 0 1 1 12 0v1M9 4a3 3 0 1 0 0 6a3 3 0 1 0 0-6M16 4a3 3 0 0 1 0 6M18 14q4 1 3 6"))
                }
                (link("account","Account","M4 21v-2a8 5 0 0 1 16 0v2M12 3a4 4 0 1 0 0 8a4 4 0 1 0 0-8"))
            }
            (i18n::picker())
            form method="post" action="/admin" {
                (csrf(user))
                small #me { (user.name) " · " (t(user.role.label())) }
                button name="action" value="logout" { (t("Sign out")) }
            }
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct View {
    #[cfg(feature = "sso")]
    code: String,
    #[cfg(feature = "sso")]
    state: String,
    #[cfg(feature = "sso")]
    provider: String,
    view: String,
    kind: String,
    slug: String,
    restore: String,
    q: String,
    status: String,
    offset: u32,
}

async fn page(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    Query(mut v): Query<View>,
    #[cfg(feature = "sso")] Extension(flows): Extension<auth::sso::Flows>,
) -> Api<Response> {
    #[cfg(feature = "sso")]
    if !v.code.is_empty() || v.provider == "oidc" {
        return auth::sso::browser_oidc(&access, &flows, headers, v.code, v.state).await;
    }
    let headers = headers_for_session(headers);
    let Some(user) = access.sessions.user(&headers).await else {
        return Ok(login(&auth::options(&db).await?, ""));
    };
    if v.view.is_empty() {
        v.view = "posts".into()
    }
    db.hooks.notify("admin.view", "admin", &v.view, None);
    let (title, body) = match v.view.as_str() {
        "posts" | "pages" => {
            let title = if v.view == "posts" { "Posts" } else { "Pages" };
            (title, listing(&db, &v, title, &user).await?)
        }
        "themes" | "plugins" if user.role.allows(Permission::Configure) => {
            let title = if v.view == "themes" {
                "Themes"
            } else {
                "Plugins"
            };
            (title, packages::view(&db, &v.view, &user).await?)
        }
        "seo" if user.role.allows(Permission::SearchSettings) => {
            ("SEO", search::view(&db, &user, &v).await?)
        }
        "edit" => return write::edit(&db, &v, &user).await,
        "media" if user.role.allows(Permission::Write) => {
            ("Media", library::view(&db, &user).await?)
        }
        "account" => ("Account", account::account(&db, &user).await?),
        "users" if user.owner => ("Users", account::users(&db, &access, headers, &user).await?),
        _ => return Err(crate::http::MISSING),
    };
    Ok(document(
        &v.view,
        title,
        html! {(nav(&v.view,&user))main{(body)}},
    ))
}

async fn listing(db: &Cms, v: &View, title: &str, user: &User) -> Api<Markup> {
    let kind = &v.view;
    let rows = db.list(kind, true, v.offset).await.map_err(api_error)?;
    let q = v.q.to_lowercase();
    let results = rows
        .iter()
        .filter(|r| match v.status.as_str() {
            "live" => r.published,
            "draft" => !r.published,
            _ => true,
        })
        .filter(|r| r.title.to_lowercase().contains(&q) || r.slug.contains(&q))
        .collect::<Vec<_>>();
    Ok(html! {
        section {
            div.bar {
                h1 { (t(title)) }
                @if user.role.allows(Permission::Write) {
                    a.file.primary href=(format!("/admin?view=edit&kind={kind}")) {
                        "+ " (t(if kind=="posts"{"New post"}else{"New page"}))
                    }
                }
            }
            form.filters method="get" action="/admin" {
                input type="hidden" name="view" value=(kind);
                input type="search" name="q" value=(v.q) placeholder=(format!("{}…",t("Search"))) aria-label=(t("Search"));
                select name="status" aria-label=(t("Filter")) {
                    option value="" { (t("All statuses")) }
                    option value="live" selected[v.status=="live"] { (t("Published")) }
                    option value="draft" selected[v.status=="draft"] { (t("Drafts")) }
                }
                button { (t("Filter")) }
            }
            div #rows {
                @if results.is_empty(){ p{ (t("No entries found.")) } }
                @for row in results {
                    a.row href=(format!("/admin?view=edit&kind={kind}&slug={}",row.slug)){
                        span { bdi { (row.title) } small dir="ltr"{ "/" (kind) "/" (row.slug) } }
                        b.live[row.published] { (t(if row.published{"Published"}else{"Draft"})) }
                        time dir="ltr" { (OffsetDateTime::from_unix_timestamp(row.updated/1000).map(|d|d.date().to_string()).unwrap_or_default()) }
                    }
                }
            }
            footer{
                @if v.offset>0{a href=(format!("/admin?view={kind}&offset={}",v.offset.saturating_sub(50))){ (t("Newer")) }}
                @if rows.len()==50{a href=(format!("/admin?view={kind}&offset={}",v.offset.saturating_add(50))){ (t("Older")) }}
            }
        }
    })
}
#[path = "write.rs"]
mod write;

async fn submit(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    Form(values): Form<Vec<(String, String)>>,
) -> Api<Response> {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|s| s != "same-origin")
    {
        return Err(DENIED);
    }
    let (fields, blocks) = write::parse(values)?;
    let get = |key: &str| fields.get(key).map(String::as_str).unwrap_or_default();
    let action = get("action");
    let mut headers = headers_for_session(headers);
    if matches!(action, "login" | "setup") {
        if action == "setup" {
            headers.insert(
                header::AUTHORIZATION,
                format!("Bearer {}", get("token"))
                    .parse()
                    .map_err(|_| BAD)?,
            );
        }
        let input = json!({
            "action":action,"identity":get("identity"),
            "profile":{"username":get("identity"),"email":get("email")},
            "password":get("password"),"code":get("code")
        });
        return Ok(match auth::submit(&db, &access, headers, input).await {
            Ok(data) => sign_in(data["token"].as_str().ok_or(BAD)?),
            Err((_, error)) => login(&auth::options(&db).await?, error),
        });
    }

    let user = access.sessions.user(&headers).await.ok_or(DENIED)?;
    if !bool::from(get("csrf").as_bytes().ct_eq(user.csrf.as_bytes())) {
        return Err(DENIED);
    }
    match action {
        "logout" => {
            auth::submit(&db, &access, headers, json!({"action":"logout"})).await?;
            Ok(sign_in(""))
        }
        "update" | "factor-on" | "factor-off" | "enroll" | "create" | "manage" | "remove-user" => {
            account::update(&db, &access, headers, &user, &fields).await
        }
        #[cfg(feature = "site")]
        "indexnow" if user.role.allows(Permission::SearchSettings) => {
            crate::site::indexnow::send(&db, get("kind"), get("slug")).await?;
            Ok(Redirect::to("/admin?view=seo&status=notified").into_response())
        }
        "search-settings" | "search-import" | "search-quick"
            if user.role.allows(Permission::SearchSettings) =>
        {
            search::save(&db, &fields).await
        }
        "activate" | "enable" | "disable" if user.role.allows(Permission::Configure) => {
            packages::change(&db, &fields).await
        }
        _ => write::apply(&db, &user, fields, blocks).await,
    }
}
