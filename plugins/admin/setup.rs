use super::{
    asset, auth,
    i18n::{self, t},
    panel, svg,
};
use crate::{
    application::{Cms, StorageResult},
    domain::Content,
    transport::Transport,
    vault::{Secrets, Vault},
};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, State},
    http::header,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use maud::html;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{Mutex, Notify},
};

struct Setup {
    code: String,
    ready: Notify,
    result: Mutex<Option<(Cms, String)>>,
}

#[derive(Deserialize)]
struct Install {
    code: String,
    username: String,
    email: String,
    password: String,
    driver: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: String,
    #[serde(default)]
    database: String,
    #[serde(default)]
    db_user: String,
    #[serde(default)]
    db_password: String,
}

impl Install {
    fn connection(&self) -> Result<String, &'static str> {
        let invalid = "Check the database name, host and port.";
        let driver = self.driver.as_str();
        if driver == "sqlite" {
            if self.file.trim().is_empty()
                || self.file.contains(['?', '#', '\0'])
                || self.file == ":memory:"
            {
                return Err("Choose a persistent SQLite file.");
            }
            return Ok(format!("sqlite://{}?mode=rwc", self.file));
        }
        let security = match driver {
            "postgres" => "sslmode=verify-full",
            "mysql" => "ssl-mode=VERIFY_IDENTITY",
            "mongodb" => "tls=true",
            _ => return Err(invalid),
        };
        if self.database.trim().is_empty()
            || self.database.contains(['/', '?', '#'])
            || matches!(self.database.as_str(), "." | "..")
        {
            return Err(invalid);
        }
        let mut url = url::Url::parse(&format!("{driver}://localhost")).map_err(|_| invalid)?;
        url.set_host(Some(&self.host)).map_err(|_| invalid)?;
        if !self.port.is_empty() {
            url.set_port(Some(self.port.parse().map_err(|_| invalid)?))
                .map_err(|_| invalid)?;
        }
        url.set_path(&self.database);
        if !self.db_user.is_empty() {
            url.set_username(&self.db_user).map_err(|_| invalid)?;
            url.set_password(Some(&self.db_password))
                .map_err(|_| invalid)?;
        }
        if !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")) {
            url.set_query(Some(security));
        }
        Ok(url.into())
    }
}

fn form(error: &str) -> Response {
    let drivers = [
        (cfg!(feature = "sqlite"), "sqlite", "SQLite"),
        (cfg!(feature = "postgres"), "postgres", "PostgreSQL"),
        (cfg!(feature = "mysql"), "mysql", "MySQL"),
        (cfg!(feature = "mongo"), "mongodb", "MongoDB"),
    ];
    panel::document(
        "login",
        "Set up Rustle",
        html! {
            main{
                form.auth.setup #login action="/setup" method="post"{
                    div.bar { (panel::brand()) (i18n::picker()) }
                    h1{ (t("Set up Rustle")) }
                    @if !error.is_empty(){ p.alert role="alert"{ (t(error)) } }
                    label{
                        (t("Setup code from your terminal"))
                        input name="code" autocomplete="off" dir="ltr" required;
                    }
                    h2{ "1 · " (t("Owner")) }
                    label{ (t("Username")) input name="username" autocomplete="username" required; }
                    label{ (t("Email")) input type="email" name="email" autocomplete="email" required; }
                    label{
                        (t("Password"))
                        input type="password" name="password" autocomplete="new-password" minlength="15" required;
                        small { (t("Use at least 15 characters and at most 512 bytes.")) }
                    }
                    h2{ "2 · " (t("Database")) }
                    select name="driver" aria-label=(t("Database")) {
                        @for (enabled,id,label) in drivers{
                            @if enabled{ option value=(id){ (label) } }
                        }
                    }
                    label.sqlite { (t("Database file")) input name="file" value="rustle.db" dir="ltr"; }
                    div.remote {
                        label { (t("Host")) input name="host" value="127.0.0.1" dir="ltr"; }
                        label { (t("Port")) input type="number" min="1" max="65535" name="port"; }
                        label { (t("Database")) input name="database" value="rustle"; }
                        label { (t("Database user")) input name="db_user" autocomplete="off"; }
                        label { (t("Database password")) input name="db_password" type="password" autocomplete="off"; }
                    }
                    button.primary { (t("Create workspace")) }
                }
            }
        },
    )
}

// Keep only the password hash and connection secrets while the first writes
// are pending. A restart can safely finish after a partial database failure.
#[derive(Serialize, Deserialize)]
struct Pending {
    config: Secrets,
    owner: Value,
}

const RETRY: &str = "Setup was interrupted. Check storage access and restart Rustle to resume.";

async fn install(input: Install) -> Result<(Cms, String), &'static str> {
    let config = Secrets {
        database: input.connection()?,
        token: auth::token(),
        data_key: auth::random(),
    };
    let owner = auth::first_account(input.username, input.email, input.password).await?;
    let db = crate::connect(&config.database, Some(&config.data_key))
        .await
        .map_err(|_| "Cannot connect. Check the database settings and try again.")?;
    let existing = "Choose an empty database or restore its original secret files.";
    if !db.is_empty().await.map_err(|_| existing)? {
        return Err(existing);
    }
    let pending = Pending { config, owner };
    Vault::from_env()
        .pending()
        .save(&pending)
        .map_err(|_| "Could not create the private settings files.")?;
    finish(db, pending).await
}

async fn finish(db: Cms, pending: Pending) -> Result<(Cms, String), &'static str> {
    let Pending { config, owner } = pending;
    let username = owner[0]["username"].as_str().ok_or(RETRY)?;
    match db.setting::<Value>("accounts").await.map_err(|_| RETRY)? {
        Some(accounts) if accounts != owner => return Err(RETRY),
        Some(_) => {}
        None => db
            .save_setting("accounts", &owner)
            .await
            .map_err(|_| RETRY)?,
    }
    for (kind, slug, title, body) in [
        (
            "posts",
            "hello-world",
            "Hello World".into(),
            "This is your first post. Open Posts to make it your own.",
        ),
        (
            "pages",
            "hello",
            format!("Hello {username}"),
            "Welcome to Rustle. This is your first page.",
        ),
    ] {
        match db.original(kind, slug).await {
            Ok(_) => continue,
            Err(crate::application::Error::Rule(crate::domain::RuleError::Missing)) => {}
            Err(_) => return Err(RETRY),
        }
        let content = Content {
            title,
            body: body.into(),
            published: true,
            fields: Default::default(),
        };
        db.save(kind.into(), slug.into(), content)
            .await
            .map_err(|_| RETRY)?;
    }
    Vault::from_env().finish_setup(&config).map_err(|_| RETRY)?;
    Ok((db, config.token))
}

async fn submit(State(setup): State<Arc<Setup>>, Form(input): Form<Install>) -> Response {
    if !bool::from(setup.code.as_bytes().ct_eq(input.code.as_bytes())) {
        return form("Check the setup code in your terminal.");
    }
    let Ok(mut result) = setup.result.try_lock() else {
        return form("Setup already in progress.");
    };
    if result.is_some() {
        return Redirect::to("/admin").into_response();
    }
    match install(input).await {
        Err(error) => form(error),
        Ok(done) => {
            *result = Some(done);
            setup.ready.notify_one();
            ([(header::CONNECTION, "close")], Redirect::to("/admin")).into_response()
        }
    }
}

pub(crate) async fn run(
    transport: &Transport,
    socket: &std::net::TcpListener,
) -> StorageResult<(Cms, String)> {
    if let Some(pending) = Vault::from_env().pending().read::<Pending>()? {
        let config = &pending.config;
        let db = crate::connect(&config.database, Some(&config.data_key)).await?;
        return Ok(finish(db, pending).await?);
    }
    let address = socket.local_addr()?;
    if !address.ip().is_loopback() && transport.scheme() != "https" {
        return Err(
            "run setup on loopback or configure HTTPS before binding a public address".into(),
        );
    }
    let setup = Arc::new(Setup {
        code: auth::token()[..16].to_owned(),
        ready: Notify::new(),
        result: Mutex::new(None),
    });
    let app = Router::new()
        .route("/setup", get(|| async { form("") }).post(submit))
        .route("/panel/{name}", get(asset))
        .route(
            "/favicon.svg",
            get(|| async { svg(include_str!("../../assets/favicon.svg")) }),
        )
        .fallback(|| async { Redirect::to("/setup") })
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(axum::middleware::from_fn(i18n::localize))
        .with_state(setup.clone());
    eprintln!("Rustle setup {}://{address}/setup", transport.scheme());
    eprintln!("Setup code: {}", setup.code);
    let listener = TcpListener::from_std(socket.try_clone()?)?;
    let done = setup.clone();
    transport
        .clone()
        .serve(listener, app, async move { done.ready.notified().await })
        .await?;
    setup
        .result
        .lock()
        .await
        .take()
        .ok_or_else(|| "setup incomplete".into())
}
