# Operating Rustle

## First start

Build with stable Rust, a C/C++ toolchain, CMake and the Rust WebAssembly target.
The default build includes the admin plugin, four database drivers and public rendering.

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --locked
./target/release/rustle
```

On a fresh installation, copy the one-time setup code from the terminal to
[the installer](http://127.0.0.1:3000/setup). Choose an owner, email and password.
Select a database and enter its connection details. Use a fresh database.
The installer creates one welcome post and a page addressed to the owner.
If a database write fails midway, fix the storage issue and restart Rustle.
The encrypted `setup.hpke` file holds the connection details and owner hash
until setup finishes. Rustle resumes missing writes without resetting an
existing account.

Run future starts from the same directory. The private configuration remains in
`.rustle/` unless you set `RUSTLE_HOME`. See [security and migration](security.md)
before moving the installation. Access the admin at `/admin` and Scalar at `/docs/`.

Distribution archives include `rustle-admin` with the full interface and `rustle` for
API-only operation. Both include the database drivers, RustFS, TLS, the vault and
plugin support. On Windows, add `.exe`. Compare the downloaded archive with the
release's `SHA256SUMS`. Run the full binary first to use the browser installer.
The headless binary can then read that installation's sealed configuration.

## Build a smaller server

For an API backed only by SQLite, with explicit configuration and no admin or Wasm target,
run the following in a Unix shell. Store the generated bearer in a secret manager.

```sh
export RUSTLE_TOKEN="$(openssl rand -hex 32)"
export DATABASE_URL="sqlite://rustle.db?mode=rwc"
cargo run --release --locked --no-default-features --features sqlite
```

An explicit `RUSTLE_TOKEN` without a vault skips the wizard. This compatibility mode
uses the original unencrypted database format. The service token grants all API
permissions. A sealed installation takes precedence over environment credentials.

| Cargo feature | Adds |
| --- | --- |
| `sqlite`, `postgres`, `mysql`, `mongo` | Select one or more database drivers |
| `plugins` | Runtime WebAssembly plugins and theme registration |
| `vault` | Sealed configuration, record encryption and offline migration |
| `media` | The RustFS adapter and file routes |
| `tls` | Native HTTPS with hybrid key exchange |
| `site` | Public theme listener, rendering, discovery and cache |
| `admin` | Server-rendered editor, installer, accounts, roles, plugins, vault, TLS and media |
| `editor` | Admin with interactive editing compiled from Rust to WebAssembly |
| `sso` | Admin with directory, trusted gateway and OIDC sign-in |

The SQL drivers use a single table. MongoDB uses one collection in the database
named by the URL. Give the service permission to create its table or index.
Examples below use loopback addresses. The installer requests verified TLS for
non-loopback database hosts. In explicit URL mode configure verification in your
driver URL. Percent-encode reserved characters in credentials.

| Driver | Example URL |
| --- | --- |
| SQLite | `sqlite://rustle.db?mode=rwc` |
| PostgreSQL | `postgres://user:password@127.0.0.1:5432/rustle` |
| MySQL | `mysql://user:password@127.0.0.1:3306/rustle` |
| MongoDB | `mongodb://user:password@127.0.0.1:27017/rustle` |

## Bind addresses and proxies

| Variable | Purpose |
| --- | --- |
| `RUSTLE_BIND` | API, installer and admin, default `127.0.0.1:3000` |
| `RUSTLE_SITE_BIND` | Site listener, default `127.0.0.1:4000` for a sealed installation. Set `off` to disable. Set an address to opt in with explicit credentials. |
| `RUSTLE_SITE_URL` | Public origin used by search metadata. The SEO settings can override it. |
| `RUSTLE_ROOT` | Parent of `plugins/`, `themes/` and `locales/`, default working directory |
| `RUSTLE_HOME` | Directory containing private bootstrap data |
| `RUSTLE_KEY_FILE` | Path to the private recipient key |
| `RUSTLE_TLS_CERT`, `RUSTLE_TLS_KEY` | PEM certificate chain and private key for both listeners |
| `RUSTLE_SECURE_COOKIES=1` | Require HTTPS for the session cookie behind a TLS terminator |

The optional [nginx.conf](../nginx.conf) maps loopback ports 8080 and 8081 to the site
and API. To try it locally, create a writable prefix for Nginx.

```sh
mkdir -p .rustle/nginx/logs
nginx -p "$PWD/.rustle/nginx/" -c "$PWD/nginx.conf" -t
nginx -p "$PWD/.rustle/nginx/" -c "$PWD/nginx.conf"
```

For production use two hostnames, enable the TLS listener examples, replace the
certificate paths, set the public URL and enable secure cookies. Validate syntax
before reloading. The strict example requires OpenSSL 3.5+ with the hybrid group.
A different gateway works with the same upstreams. Keep the admin backend private,
pass the original host, remove untrusted identity headers and forward range requests.
Keep user-uploaded themes on a different origin from the admin.

## RustFS

Start [RustFS](https://docs.rustfs.com/en) independently and create a private bucket.
Set these on the CMS process before startup. Use separate application credentials
with list, get and put rights under the `rustle/` prefix.

```sh
export RUSTLE_S3_ENDPOINT=http://127.0.0.1:9000
export RUSTLE_S3_BUCKET=rustle
export RUSTLE_S3_REGION=us-east-1
export RUSTLE_S3_ACCESS_KEY="$(cat /run/secrets/rustfs-access)"
export RUSTLE_S3_SECRET_KEY="$(cat /run/secrets/rustfs-secret)"
```

Outside loopback the endpoint must use HTTPS. Region defaults to `us-east-1`.
An unconfigured bucket leaves text editing available. Uploaded files have public
Rustle links even when referenced by a draft. Keep confidential files elsewhere.

## Backups

Stop writes. Save a consistent database snapshot, the bucket, installed themes and
plugins, sealed configuration and separate copies of the keys and provider credentials.
Test a restore on isolated ports. Active sessions are in memory. Users sign in again
after a restart. Multiple workers have independent caches and sessions, so start with
one process or use sticky routing and disable caching.
