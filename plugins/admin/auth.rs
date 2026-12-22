use super::{Access, Api, Cms, save_setting, setting};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    middleware,
    response::Response,
    routing::get,
};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, OsRng, rand_core::RngCore},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use totp_rs::{Builder, Secret, Totp};

#[cfg(feature = "sso")]
pub(crate) mod sso;

use super::roles::Permission;
pub(super) use super::roles::Role;

const FORBIDDEN: (StatusCode, &str) = (StatusCode::FORBIDDEN, "Insufficient permissions.");
const DENIED: (StatusCode, &str) = (
    StatusCode::UNAUTHORIZED,
    "Check your sign-in details and use a fresh code.",
);
const FAILED: (StatusCode, &str) = (
    StatusCode::INTERNAL_SERVER_ERROR,
    "Could not process account.",
);
const LIMITED: (StatusCode, &str) = (StatusCode::TOO_MANY_REQUESTS, "Try again in one minute.");

#[derive(Serialize, Deserialize)]
struct Account {
    role: Role,
    username: String,
    email: String,
    hash: String,
    factor: Option<Factor>,
}

#[derive(Serialize, Deserialize)]
struct Factor {
    salt: [u8; 16],
    nonce: [u8; 12],
    sealed: Vec<u8>,
    last_step: u64,
    recovery_hash: String,
}

pub(super) fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

fn hash(password: &str) -> Api<String> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|h| h.to_string())
        .map_err(|_| FAILED)
}

fn verify(password: &str, hash: &str) -> Api<()> {
    let parsed = PasswordHash::new(hash).map_err(|_| FAILED)?;
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .map_err(|_| DENIED)
}

// Derive a separate encryption key so a database backup alone cannot reveal the TOTP seed.
fn cipher(password: &str, salt: &[u8; 16]) -> Api<ChaCha20Poly1305> {
    let mut key = [0; 32];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|_| FAILED)?;
    Ok(ChaCha20Poly1305::new(&key.into()))
}

fn authenticator(secret: Secret, name: &str) -> Api<Totp> {
    Builder::new()
        .with_secret(secret)
        .with_issuer(Some("Rustle"))
        .with_account_name(name.to_owned())
        .build()
        .map_err(|_| FAILED)
}

impl Factor {
    fn seal(password: &str, secret: &Secret, last_step: u64, recovery_hash: String) -> Api<Self> {
        let salt = random();
        let nonce = random();
        let sealed = cipher(password, &salt)?
            .encrypt(&nonce.into(), secret.as_bytes())
            .map_err(|_| FAILED)?;
        Ok(Self {
            salt,
            nonce,
            sealed,
            last_step,
            recovery_hash,
        })
    }

    fn check(&mut self, password: &str, code: &str) -> Api<Secret> {
        let bytes = cipher(password, &self.salt)?
            .decrypt(&self.nonce.into(), self.sealed.as_ref())
            .map_err(|_| FAILED)?;
        let secret = Secret::from(bytes);
        let step = authenticator(secret.clone(), "admin")?
            .check_current(code)
            .ok_or(DENIED)?;
        if step <= self.last_step {
            return Err(DENIED);
        }
        self.last_step = step;
        Ok(secret)
    }
}

#[derive(Default, Clone)]
pub struct Sessions(Arc<Mutex<Logins>>);

struct Session {
    provider: String,
    name: String,
    local: bool,
    owner: bool,
    role: Role,
    bearer: String,
    created: Instant,
    csrf: String,
    pending: Option<(Instant, Secret)>,
}

#[derive(Default)]
struct Logins {
    sessions: Vec<Session>,
    attempts: Vec<Instant>,
}

impl Logins {
    fn current(&mut self, headers: &HeaderMap) -> Option<usize> {
        self.sessions
            .retain(|s| s.created.elapsed() < Duration::from_secs(8 * 3600));
        let value = headers.get(header::AUTHORIZATION)?.as_bytes();
        self.sessions
            .iter()
            .position(|s| bool::from(s.bearer.as_bytes().ct_eq(value)))
    }
}

impl Logins {
    fn issue(&mut self, name: String, provider: &str, owner: bool, role: Role) -> String {
        let token = Secret::new_stack(random()).to_base32();
        if self.sessions.len() >= 128 {
            self.sessions.remove(0);
        }
        self.sessions.push(Session {
            name,
            provider: provider.into(),
            local: provider == "local",
            owner,
            role,
            bearer: format!("Bearer {token}"),
            created: Instant::now(),
            csrf: Secret::new_stack(random()).to_base32(),
            pending: None,
        });
        token
    }
    fn throttle(&mut self) -> Api<()> {
        self.attempts
            .retain(|t| t.elapsed() < Duration::from_secs(60));
        if self.attempts.len() >= 8 {
            return Err(LIMITED);
        }
        self.attempts.push(Instant::now());
        Ok(())
    }
}

impl Sessions {
    pub async fn denied(
        &self,
        headers: &HeaderMap,
        method: &axum::http::Method,
        path: &str,
    ) -> Option<StatusCode> {
        let mut logins = self.0.lock().await;
        let Some(i) = logins.current(headers) else {
            return Some(StatusCode::UNAUTHORIZED);
        };
        let read = matches!(*method, axum::http::Method::GET | axum::http::Method::HEAD);
        let mut parts = path.trim_start_matches('/').split('/');
        let permission = match parts.next() {
            Some("posts" | "pages" | "media") if read => Permission::Read,
            Some("posts" | "pages" | "media") => Permission::Write,
            Some("seo") if parts.next().is_some() => Permission::Metadata,
            Some("seo") => Permission::SearchSettings,
            _ => Permission::Configure,
        };
        (!logins.sessions[i].role.allows(permission)).then_some(StatusCode::FORBIDDEN)
    }
}

#[derive(Deserialize)]
struct Profile {
    username: String,
    email: String,
}

impl Profile {
    fn validate(&self) -> Api<()> {
        if !(2..=64).contains(&self.username.len())
            || !self
                .username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err((
                StatusCode::BAD_REQUEST,
                "Use 2–64 letters, numbers, dots, hyphens or underscores.",
            ));
        }
        if self.email.len() > 254
            || self
                .email
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == ':')
            || !self.email.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty() && !domain.is_empty() && !domain.contains('@')
            })
        {
            return Err((StatusCode::BAD_REQUEST, "Enter a valid email address."));
        }
        Ok(())
    }
}

fn new_hash(password: &str) -> Api<String> {
    if password.chars().count() < 15 || password.len() > 512 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Use at least 15 characters and at most 512 bytes.",
        ));
    }
    hash(password)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Setup {
        profile: Profile,
    },
    Login {
        identity: String,
    },
    Update {
        profile: Profile,
        new_password: String,
    },
    Create {
        profile: Profile,
        role: Role,
        initial_password: String,
    },
    Manage {
        username: String,
        role: Option<Role>,
        remove: bool,
    },
    Users,
    Enroll,
    Enable,
    Disable,
    Logout,
}

#[derive(Deserialize)]
struct Input {
    #[serde(flatten)]
    action: Action,
    #[serde(default)]
    password: String,
    #[serde(default)]
    code: String,
}

fn authenticate(
    account: Option<Account>,
    input: Input,
    pending: Option<Secret>,
) -> Api<(Account, Option<String>)> {
    let Input {
        action,
        password,
        code,
    } = input;
    if let Action::Setup { profile } = action {
        if account.is_some() {
            return Err(DENIED);
        }
        profile.validate()?;
        return Ok((
            Account {
                role: Role::Admin,
                username: profile.username,
                email: profile.email,
                hash: new_hash(&password)?,
                factor: None,
            },
            None,
        ));
    }
    let mut account = account.ok_or(DENIED)?;
    verify(&password, &account.hash)?;
    let mut recovery = None;
    match action {
        Action::Login { identity } => {
            if !identity.eq_ignore_ascii_case(&account.username)
                && !identity.eq_ignore_ascii_case(&account.email)
            {
                return Err(DENIED);
            }
            if let Some(factor) = &mut account.factor {
                if code.len() == 32 {
                    verify(&code, &factor.recovery_hash)?;
                    account.factor = None;
                } else {
                    factor.check(&password, &code)?;
                }
            }
        }
        Action::Update {
            profile,
            new_password,
        } => {
            profile.validate()?;
            if let Some(factor) = &mut account.factor {
                let secret = factor.check(&password, &code)?;
                if !new_password.is_empty() {
                    *factor = Factor::seal(
                        &new_password,
                        &secret,
                        factor.last_step,
                        factor.recovery_hash.clone(),
                    )?;
                }
            }
            if !new_password.is_empty() {
                account.hash = new_hash(&new_password)?;
            }
            account.username = profile.username;
            account.email = profile.email;
        }
        Action::Enable if account.factor.is_none() => {
            let secret = pending.ok_or((
                StatusCode::BAD_REQUEST,
                "Start setup again to get a new QR code.",
            ))?;
            let step = authenticator(secret.clone(), &account.email)?
                .check_current(&code)
                .ok_or(DENIED)?;
            let recovery_code = Secret::new_stack(random()).to_base32();
            account.factor = Some(Factor::seal(
                &password,
                &secret,
                step,
                hash(&recovery_code)?,
            )?);
            recovery = Some(recovery_code);
        }
        Action::Disable => {
            account
                .factor
                .as_mut()
                .ok_or(DENIED)?
                .check(&password, &code)?;
            account.factor = None;
        }
        _ => return Err(DENIED),
    }
    Ok((account, recovery))
}

async fn accounts(db: &Cms) -> Api<Vec<Account>> {
    Ok(setting(db, "accounts").await?.unwrap_or_default())
}

fn local_enabled() -> bool {
    std::env::var("RUSTLE_SSO_ONLY").as_deref() != Ok("1")
}

async fn status(State(db): State<Cms>) -> Api<Json<Value>> {
    let accounts = accounts(&db).await?;
    #[cfg(feature = "sso")]
    let providers = sso::providers();
    #[cfg(not(feature = "sso"))]
    let providers = Vec::<String>::new();
    Ok(Json(
        json!({"setup":accounts.is_empty(),"local":local_enabled(),
        "two_factor":accounts.iter().any(|a|a.factor.is_some()),"providers":providers}),
    ))
}

fn unique(accounts: &[Account], profile: &Profile, skip: Option<usize>) -> Api<()> {
    profile.validate()?;
    if accounts.iter().enumerate().any(|(i, a)| {
        Some(i) != skip
            && (a.username.eq_ignore_ascii_case(&profile.username)
                || a.email.eq_ignore_ascii_case(&profile.email))
    }) {
        return Err((
            StatusCode::CONFLICT,
            "That username or email is already in use.",
        ));
    }
    Ok(())
}

async fn handle(
    db: State<Cms>,
    access: Extension<Access>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Api<Json<Value>> {
    let hook = match input.action {
        Action::Login { .. } => "auth.login",
        Action::Logout => "auth.logout",
        Action::Setup { .. } | Action::Update { .. } => "auth.account",
        Action::Create { .. } | Action::Manage { .. } | Action::Users => "auth.team",
        Action::Enroll | Action::Enable | Action::Disable => "auth.factor",
    };
    let hooks = db.hooks.clone();
    hooks.notify("auth.attempt", "local", "", None);
    let response = authorize(db, access, headers, Json(input)).await;
    hooks.notify(
        if response.is_ok() {
            hook
        } else {
            "auth.failed"
        },
        "local",
        "",
        None,
    );
    response
}

async fn authorize(
    State(db): State<Cms>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
    Json(input): Json<Input>,
) -> Api<Json<Value>> {
    // Serialize attempts so a second login can't reuse a code before the first write finishes.
    let mut logins = access.sessions.0.try_lock().map_err(|_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            "Sign-in in progress. Try again.",
        )
    })?;
    let session = logins.current(&headers);
    if matches!(input.action, Action::Logout) {
        logins.sessions.remove(session.ok_or(DENIED)?);
        return Ok(Json(json!({})));
    }
    if !local_enabled() {
        return Err(FORBIDDEN);
    }
    let mut users = accounts(&db).await?;
    let index = match &input.action {
        Action::Setup { .. } if access.is_api(&headers) && users.is_empty() => 0,
        Action::Setup { .. } => return Err(DENIED),
        Action::Login { identity } => {
            logins.throttle()?;
            users
                .iter()
                .position(|a| {
                    a.username.eq_ignore_ascii_case(identity)
                        || a.email.eq_ignore_ascii_case(identity)
                })
                .ok_or(DENIED)?
        }
        _ => {
            let session = &logins.sessions[session.ok_or(DENIED)?];
            if !session.local {
                return Err(FORBIDDEN);
            }
            let name = &session.name;
            users
                .iter()
                .position(|a| &a.username == name)
                .ok_or(DENIED)?
        }
    };
    let login = matches!(input.action, Action::Login { .. });
    if matches!(input.action, Action::Enroll) {
        let account = &users[index];
        if account.factor.is_some() {
            return Err(DENIED);
        }
        let secret = Secret::new_stack(random());
        let qr = authenticator(secret.clone(), &account.email)?
            .to_qr_base64()
            .map_err(|_| FAILED)?;
        let result = json!({"qr":qr,"secret":secret.to_base32()});
        logins.sessions[session.ok_or(DENIED)?].pending = Some((Instant::now(), secret));
        return Ok(Json(result));
    }
    if matches!(
        input.action,
        Action::Create { .. } | Action::Manage { .. } | Action::Users
    ) {
        if index != 0 {
            return Err(FORBIDDEN);
        }
        if matches!(input.action, Action::Users) {
            let rows=users.iter().map(|u|json!({"username":u.username,"email":u.email,"role":u.role,"two_factor":u.factor.is_some()})).collect::<Vec<_>>();
            return Ok(Json(json!(rows)));
        }
        logins.throttle()?;
        let (updated, revoked) = tokio::task::spawn_blocking(move || manage(users, input))
            .await
            .map_err(|_| FAILED)??;
        save_setting(&db, "accounts", &updated).await?;
        logins.sessions.retain(|s| !s.local || s.name != revoked);
        logins.attempts.clear();
        return Ok(Json(json!({})));
    }
    if !login {
        logins.throttle()?;
    }
    if let Action::Update { profile, .. } = &input.action {
        unique(&users, profile, Some(index))?;
    }
    let pending = session
        .and_then(|i| logins.sessions[i].pending.as_ref())
        .filter(|(time, _)| time.elapsed() < Duration::from_secs(600))
        .map(|(_, secret)| secret.clone());
    let account = (!users.is_empty()).then(|| users.remove(index));
    let previous = account.as_ref().map(|a| a.username.clone());
    let had_factor = account.as_ref().is_some_and(|a| a.factor.is_some());
    let (account, recovery) =
        tokio::task::spawn_blocking(move || authenticate(account, input, pending))
            .await
            .map_err(|_| FAILED)??;
    users.insert(index, account);
    let account = &users[index];
    if !login || had_factor {
        save_setting(&db, "accounts", &users).await?;
    }
    if !login || had_factor && account.factor.is_none() {
        logins
            .sessions
            .retain(|s| !s.local || previous.as_ref() != Some(&s.name));
    }
    logins.attempts.clear();
    let token = logins.issue(account.username.clone(), "local", index == 0, account.role);
    Ok(Json(
        json!({"token":token,"username":account.username,"email":account.email,"two_factor":account.factor.is_some(),"recovery":recovery,"role":account.role,"owner":index==0}),
    ))
}

fn manage(mut users: Vec<Account>, input: Input) -> Api<(Vec<Account>, String)> {
    verify(&input.password, &users[0].hash)?;
    if let Some(factor) = &mut users[0].factor {
        factor.check(&input.password, &input.code)?;
    }
    match input.action {
        Action::Create {
            profile,
            role,
            initial_password,
        } => {
            unique(&users, &profile, None)?;
            let name = profile.username;
            users.push(Account {
                username: name.clone(),
                email: profile.email,
                hash: new_hash(&initial_password)?,
                factor: None,
                role,
            });
            Ok((users, name))
        }
        Action::Manage {
            username,
            role,
            remove,
        } => {
            let i = users
                .iter()
                .position(|u| u.username == username)
                .filter(|i| *i != 0)
                .ok_or(FORBIDDEN)?;
            if remove {
                users.remove(i);
            } else {
                users[i].role = role.ok_or(FORBIDDEN)?;
            }
            Ok((users, username))
        }
        _ => Err(FORBIDDEN),
    }
}

pub fn routes(access: Access) -> Router<Cms> {
    let app = Router::new().route("/auth", get(status).post(handle));
    #[cfg(feature = "sso")]
    let app = app.merge(sso::routes());
    app.layer(DefaultBodyLimit::max(8192))
        .layer(Extension(access))
        .layer(middleware::map_response(|mut response: Response| async {
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-store"),
            );
            response
        }))
}

pub(super) struct User {
    pub provider: String,
    pub name: String,
    pub role: Role,
    pub csrf: String,
    pub local: bool,
    pub owner: bool,
}

impl Sessions {
    pub(super) async fn user(&self, headers: &HeaderMap) -> Option<User> {
        let mut logins = self.0.lock().await;
        let index = logins.current(headers)?;
        let s = &logins.sessions[index];
        Some(User {
            provider: s.provider.clone(),
            name: s.name.clone(),
            role: s.role,
            csrf: s.csrf.clone(),
            local: s.local,
            owner: s.owner,
        })
    }
}

pub(super) async fn options(db: &Cms) -> Api<Value> {
    Ok(status(State(db.clone())).await?.0)
}

pub(super) async fn submit(
    db: &Cms,
    access: &Access,
    headers: HeaderMap,
    input: Value,
) -> Api<Value> {
    let input =
        serde_json::from_value(input).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid form."))?;
    Ok(handle(
        State(db.clone()),
        Extension(access.clone()),
        headers,
        Json(input),
    )
    .await?
    .0)
}

pub(super) async fn profile(db: &Cms, user: &User) -> Api<(String, bool)> {
    let account = accounts(db)
        .await?
        .into_iter()
        .find(|a| a.username == user.name)
        .ok_or(DENIED)?;
    Ok((account.email, account.factor.is_some()))
}

pub(super) fn token() -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    URL_SAFE_NO_PAD.encode(random::<32>())
}

pub(super) async fn first_account(
    username: String,
    email: String,
    password: String,
) -> Result<Value, &'static str> {
    let input = Input {
        action: Action::Setup {
            profile: Profile { username, email },
        },
        password,
        code: String::new(),
    };
    let (owner, _) = tokio::task::spawn_blocking(move || authenticate(None, input, None))
        .await
        .map_err(|_| "Cannot create account.")?
        .map_err(|(_, msg)| msg)?;
    Ok(json!([owner]))
}
