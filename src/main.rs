use application::{Cms, StorageResult};
use rustle_core::{application, domain};
#[cfg(any(not(feature = "plugins"), feature = "media", feature = "vault"))]
use std::sync::Arc;
use std::{env, time::SystemTime};
use tokio::net::TcpListener;

#[cfg(feature = "admin")]
#[path = "../plugins/admin/mod.rs"]
mod admin;
#[cfg(any(feature = "admin", feature = "site"))]
mod content;
#[cfg(feature = "plugins")]
mod extensions;
mod http;
#[cfg(any(feature = "admin", feature = "site"))]
mod inline;
#[cfg(feature = "media")]
mod media;
mod reference;
#[cfg(any(feature = "site", feature = "admin"))]
mod seo;
#[cfg(feature = "site")]
mod site;
mod store;
mod transport;
#[cfg(feature = "vault")]
mod vault;
#[path = "../plugins/WordCount/lib.rs"]
mod word_count;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

async fn connect(url: &str, key: Option<&[u8; 32]>) -> StorageResult<Cms> {
    let db = store::connect(url).await.map_err(
        |_| "could not open database, check the connection settings and enabled drivers",
    )?;
    #[cfg(feature = "vault")]
    let db: application::Db = match key {
        Some(key) => Arc::new(store::encrypted::Encrypted::new(db, key)),
        None => db,
    };
    #[cfg(not(feature = "vault"))]
    let _ = key;
    let cms = Cms::new(db, Default::default(), now);
    #[cfg(feature = "media")]
    let cms = {
        let mut app = cms;
        if let Some(bucket) = store::rustfs::RustFs::configured()? {
            let bucket: Arc<dyn rustle_core::media::MediaStore> = Arc::new(bucket);
            #[cfg(feature = "vault")]
            let bucket: Arc<dyn rustle_core::media::MediaStore> = match key {
                Some(key) => Arc::new(store::encrypted::Encrypted::new(bucket, key)),
                None => bucket,
            };
            app.media = Some(bucket);
        }
        app
    };
    #[cfg(feature = "plugins")]
    extensions::start(&cms).await?;
    #[cfg(not(feature = "plugins"))]
    {
        let mut registry = rustle_core::hooks::Registry::default();
        registry.register(
            &["content.before_save".into()],
            Arc::new(word_count::WordCount),
        );
        cms.hooks.replace(registry);
    }
    Ok(cms)
}

fn service_token() -> StorageResult<String> {
    let token = env::var("RUSTLE_TOKEN").map_err(|_| "set RUSTLE_TOKEN to a random secret")?;
    if token.len() < 32 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("use at least 32 visible ASCII characters for RUSTLE_TOKEN".into());
    }
    Ok(token)
}

async fn configured(
    _transport: &transport::Transport,
    _socket: &std::net::TcpListener,
) -> StorageResult<(Cms, String, bool)> {
    #[cfg(feature = "vault")]
    if let Some(secrets) = vault::Vault::from_env().load()? {
        let cms = connect(&secrets.database, Some(&secrets.data_key)).await?;
        return Ok((cms, secrets.token, true));
    }
    #[cfg(feature = "admin")]
    if env::var_os("RUSTLE_TOKEN").is_none() {
        let (cms, token) = admin::setup::run(_transport, _socket).await?;
        return Ok((cms, token, true));
    }
    let token = service_token()?;
    let database =
        env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://rustle.db?mode=rwc".into());
    Ok((connect(&database, None).await?, token, false))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> StorageResult<()> {
    let transport = transport::Transport::from_env()?;
    if let Some(command) = env::args().nth(1) {
        #[cfg(feature = "vault")]
        if command == "--seal" {
            return vault::migrate::seal_copy(service_token()?).await;
        }
        return Err(format!("unknown command {command}").into());
    }
    let listener =
        TcpListener::bind(env::var("RUSTLE_BIND").unwrap_or_else(|_| "127.0.0.1:3000".into()))
            .await?;
    let socket = listener.into_std()?;
    let (cms, token, _managed) = configured(&transport, &socket).await?;
    let listener = TcpListener::from_std(socket)?;
    let hooks = cms.hooks.clone();
    hooks.notify("app.start", "", "", None);
    #[cfg(feature = "site")]
    let site = site::bind(_managed, cms.clone(), transport.scheme()).await?;
    let app = http::router(cms, token);
    eprintln!(
        "Rustle listening on {}://{}",
        transport.scheme(),
        listener.local_addr()?
    );
    hooks.notify("app.ready", "", "", None);
    let shutdown = || async {
        let _ = tokio::signal::ctrl_c().await;
    };
    let api = transport.clone().serve(listener, app, shutdown());
    #[cfg(feature = "site")]
    if let Some((pages, router)) = site {
        eprintln!(
            "Rustle site on {}://{}",
            transport.scheme(),
            pages.local_addr()?
        );
        tokio::try_join!(api, transport.serve(pages, router, shutdown()))?;
    } else {
        api.await?;
    }
    #[cfg(not(feature = "site"))]
    api.await?;
    hooks.notify("app.stop", "", "", None);
    Ok(())
}
