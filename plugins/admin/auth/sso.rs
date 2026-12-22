use super::{Access, Api, Cms, DENIED, FORBIDDEN, Role};
use axum::{
    Extension, Form, Json, Router,
    http::{HeaderMap, header},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use ldap3::{LdapConnAsync, Scope, SearchEntry, ldap_escape};
use openidconnect::{
    AdditionalClaims, AuthorizationCode, ClientId, ClientSecret, CsrfToken, IdToken, IssuerUrl,
    Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope as OidcScope, TokenResponse,
    core::{
        CoreAuthenticationFlow, CoreClient, CoreGenderClaim, CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm, CoreProviderMetadata,
    },
    reqwest,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env,
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;

const UNAVAILABLE: (axum::http::StatusCode, &str) = (
    axum::http::StatusCode::SERVICE_UNAVAILABLE,
    "Check the identity provider configuration.",
);

fn config(key: &str) -> Api<String> {
    env::var(format!("RUSTLE_{key}"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or(UNAVAILABLE)
}

pub fn providers() -> Vec<&'static str> {
    [
        ("oidc", "OIDC_ISSUER"),
        ("ad", "AD_URL"),
        ("proxy", "PROXY_SECRET"),
    ]
    .into_iter()
    .filter_map(|(name, key)| config(key).is_ok().then_some(name))
    .collect()
}

async fn issue(
    access: &Access,
    provider: &str,
    username: &str,
    groups: &[String],
) -> Api<Json<Value>> {
    if username.trim().is_empty() {
        return Err(DENIED);
    }
    let roles: HashMap<String, Role> =
        serde_json::from_str(&config("SSO_GROUPS")?).map_err(|_| UNAVAILABLE)?;
    let role = groups
        .iter()
        .filter_map(|g| roles.get(&format!("{provider}:{g}")))
        .copied()
        .max_by_key(Role::precedence)
        .ok_or(FORBIDDEN)?;
    let token = access
        .sessions
        .0
        .lock()
        .await
        .issue(username.to_owned(), provider, false, role);
    access.hooks.notify("auth.login", provider, "", None);
    Ok(Json(
        json!({"token":token,"username":username,"role":role,"provider":provider}),
    ))
}

// Only accept assertions from a trusted, authenticated front end. Never trust a client-supplied role.
async fn proxy(Extension(access): Extension<Access>, headers: HeaderMap) -> Api<Json<Value>> {
    let read = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .ok_or(DENIED)
    };
    let key = config("PROXY_SECRET")?;
    if key.len() < 32
        || key == access.api.trim_start_matches("Bearer ")
        || !bool::from(key.as_bytes().ct_eq(read("x-rustle-key")?.as_bytes()))
    {
        return Err(DENIED);
    }
    let groups = read("x-rustle-groups")?
        .split(';')
        .map(|s| s.trim().to_owned())
        .collect::<Vec<_>>();
    issue(&access, "proxy", read("x-rustle-user")?, &groups).await
}

#[derive(Deserialize)]
struct Credentials {
    identity: String,
    password: String,
}

async fn ad(
    Extension(access): Extension<Access>,
    Json(auth): Json<Credentials>,
) -> Api<Json<Value>> {
    let url = config("AD_URL")?;
    let base = config("AD_BASE")?;
    if !url.starts_with("ldaps://") {
        return Err(UNAVAILABLE);
    }
    if auth.identity.is_empty()
        || auth.password.is_empty()
        || auth.identity.contains(['\\', '\0', ',', '='])
    {
        return Err(DENIED);
    }
    access.sessions.0.lock().await.throttle()?;
    let upn = if auth.identity.contains('@') {
        auth.identity
    } else {
        format!("{}@{}", auth.identity, config("AD_DOMAIN")?)
    };
    let entry = tokio::time::timeout(Duration::from_secs(10), async {
        let (conn, mut ldap) = LdapConnAsync::new(&url).await.map_err(|_| UNAVAILABLE)?;
        ldap3::drive!(conn);
        ldap.simple_bind(&upn, &auth.password)
            .await
            .map_err(|_| UNAVAILABLE)?
            .success()
            .map_err(|_| DENIED)?;
        let filter = format!(
            "(&(objectClass=user)(userPrincipalName={}))",
            ldap_escape(&upn)
        );
        let (mut entries, _) = ldap
            .search(&base, Scope::Subtree, &filter, vec!["memberOf"])
            .await
            .map_err(|_| UNAVAILABLE)?
            .success()
            .map_err(|_| UNAVAILABLE)?;
        let _ = ldap.unbind().await;
        if entries.len() != 1 {
            return Err(DENIED);
        }
        Ok(SearchEntry::construct(entries.remove(0)))
    })
    .await
    .map_err(|_| UNAVAILABLE)??;
    let groups = entry
        .attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("memberOf"))
        .map(|(_, v)| v)
        .ok_or(FORBIDDEN)?;
    let result = issue(&access, "ad", &upn, groups).await?;
    access.sessions.0.lock().await.attempts.clear();
    Ok(result)
}

struct Flow {
    state: String,
    created: Instant,
    nonce: Nonce,
    verifier: PkceCodeVerifier,
}
#[derive(Clone, Default)]
pub(crate) struct Flows(Arc<Mutex<Vec<Flow>>>);

#[derive(Debug, Clone, Deserialize, Serialize)]
struct Groups {
    #[serde(default)]
    groups: Vec<String>,
}
impl AdditionalClaims for Groups {}
type Token =
    IdToken<Groups, CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm>;

#[derive(Deserialize)]
struct Callback {
    code: String,
    state: String,
}

fn secure_url(raw: String) -> Api<String> {
    let url = reqwest::Url::parse(&raw).map_err(|_| UNAVAILABLE)?;
    if url.scheme() == "https"
        || url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1"))
    {
        Ok(raw)
    } else {
        Err(UNAVAILABLE)
    }
}

enum Exchange {
    Start { url: String, cookie: String },
    Session(Json<Value>),
}

async fn exchange(
    access: &Access,
    flows: &Flows,
    headers: HeaderMap,
    callback: Option<Callback>,
) -> Api<Exchange> {
    let issuer = IssuerUrl::new(secure_url(config("OIDC_ISSUER")?)?).map_err(|_| UNAVAILABLE)?;
    let redirect =
        RedirectUrl::new(secure_url(config("OIDC_REDIRECT")?)?).map_err(|_| UNAVAILABLE)?;
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| UNAVAILABLE)?;
    let metadata = CoreProviderMetadata::discover_async(issuer, &http)
        .await
        .map_err(|_| UNAVAILABLE)?;
    secure_url(metadata.authorization_endpoint().to_string())?;
    secure_url(metadata.token_endpoint().ok_or(UNAVAILABLE)?.to_string())?;
    let client = CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(config("OIDC_CLIENT_ID")?),
        config("OIDC_CLIENT_SECRET").ok().map(ClientSecret::new),
    )
    .set_redirect_uri(redirect.clone());
    let Some(callback) = callback else {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let mut request = client
            .authorize_url(
                CoreAuthenticationFlow::AuthorizationCode,
                CsrfToken::new_random,
                Nonce::new_random,
            )
            .set_pkce_challenge(challenge);
        for scope in config("OIDC_SCOPES")
            .unwrap_or_else(|_| "profile email".into())
            .split_whitespace()
        {
            request = request.add_scope(OidcScope::new(scope.to_owned()));
        }
        let (url, state, nonce) = request.url();
        let mut pending = flows.0.lock().await;
        pending.retain(|f| f.created.elapsed() < Duration::from_secs(300));
        if pending.len() >= 128 {
            return Err(super::LIMITED);
        }
        let cookie = format!(
            "rustle_flow={}; HttpOnly; SameSite=Lax; Path=/; Max-Age=300{}",
            state.secret(),
            if redirect.as_str().starts_with("https://") {
                "; Secure"
            } else {
                ""
            }
        );
        pending.push(Flow {
            state: state.secret().to_owned(),
            created: Instant::now(),
            nonce,
            verifier,
        });
        return Ok(Exchange::Start {
            url: url.into(),
            cookie,
        });
    };
    let cookie = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(';')
                .find_map(|s| s.trim().strip_prefix("rustle_flow="))
        })
        .ok_or(DENIED)?;
    if cookie != callback.state {
        return Err(DENIED);
    }
    let flow = {
        let mut pending = flows.0.lock().await;
        let i = pending
            .iter()
            .position(|f| {
                f.state == callback.state && f.created.elapsed() < Duration::from_secs(300)
            })
            .ok_or(DENIED)?;
        pending.swap_remove(i)
    };
    let response = client
        .exchange_code(AuthorizationCode::new(callback.code))
        .map_err(|_| UNAVAILABLE)?
        .set_pkce_verifier(flow.verifier)
        .request_async(&http)
        .await
        .map_err(|_| DENIED)?;
    let token: Token = response
        .id_token()
        .ok_or(DENIED)?
        .to_string()
        .parse()
        .map_err(|_| DENIED)?;
    let claims = token
        .claims(&client.id_token_verifier(), &flow.nonce)
        .map_err(|_| DENIED)?;
    let username = claims
        .preferred_username()
        .map(|n| n.as_str())
        .unwrap_or_else(|| claims.subject().as_str());
    let session = issue(access, "oidc", username, &claims.additional_claims().groups).await?;
    Ok(Exchange::Session(session))
}

async fn oidc(
    Extension(access): Extension<Access>,
    Extension(flows): Extension<Flows>,
    headers: HeaderMap,
    Json(callback): Json<Option<Callback>>,
) -> Api<Response> {
    Ok(match exchange(&access, &flows, headers, callback).await? {
        Exchange::Start { url, cookie } => {
            ([(header::SET_COOKIE, cookie)], Json(json!({"url":url}))).into_response()
        }
        Exchange::Session(data) => data.into_response(),
    })
}

pub(crate) async fn browser_oidc(
    access: &Access,
    flows: &Flows,
    headers: HeaderMap,
    code: String,
    state: String,
) -> Api<Response> {
    let callback = (!code.is_empty()).then_some(Callback { code, state });
    match exchange(access, flows, headers, callback).await? {
        Exchange::Start { url, cookie } => {
            Ok(([(header::SET_COOKIE, cookie)], Redirect::to(&url)).into_response())
        }
        Exchange::Session(data) => browser_session(data),
    }
}

fn browser_session(data: Json<Value>) -> Api<Response> {
    let token = data["token"].as_str().ok_or(DENIED)?;
    Ok(super::super::panel::sign_in(token))
}

async fn directory_login(
    access: Extension<Access>,
    headers: HeaderMap,
    Form(input): Form<Credentials>,
) -> Api<Response> {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|s| s != "same-origin")
    {
        return Err(FORBIDDEN);
    }
    browser_session(ad(access, Json(input)).await?)
}

async fn kerberos_login(access: Extension<Access>, headers: HeaderMap) -> Api<Response> {
    browser_session(proxy(access, headers).await?)
}

pub fn routes() -> Router<Cms> {
    Router::new()
        .route("/sso/proxy", post(proxy))
        .route("/sso/ad", post(ad))
        .route("/sso/oidc", post(oidc))
        .route("/login/kerberos", get(kerberos_login))
        .route("/login/directory", post(directory_login))
}
