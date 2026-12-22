# Contributing to Rustle

Start with a publishing problem and a small example. Keep the change easy to
explain. Read the [license](LICENSE) and [maintenance rules](AGENTS.md).

## Where changes belong

| Location | Responsibility |
| --- | --- |
| `core/src/domain.rs` | Portable content rules |
| `core/src/application.rs` | Use cases and the storage port |
| `core/src/hooks.rs`, `core/src/media.rs` | Extension and media contracts |
| `src/store/`, `src/vault/`, `src/transport.rs` | Drivers, encryption and network adapters |
| `src/http.rs`, `src/main.rs` | HTTP entry points and dependency wiring |
| `plugins/<ID>/`, `sdk/`, `src/extensions/` | Plugin code, guest ABI and host |
| `plugins/admin/`, `plugins/Roles/` | Rust HTML forms, Rust Wasm and permissions |
| `themes/`, `src/site/`, `src/seo/` | Site templates, SSR and search metadata |
| `examples/frameworks/` | Optional frontend build tools and browser tests |
| `site/api/openapi.json` | Interactive reference schema served by Scalar |

Keep the core independent of HTTP frameworks, databases and UI. Check equivalent
behavior across adapters. Preserve drafts, setting privacy and server-side
authorization. Reuse shared Rust rendering code before adding another parser.

## Run the checks

Use stable Rust. The browser suite needs Node 24, npm and Chrome. Use a disposable
working directory for data. Unset credentials for any production services.

```sh
rustup target add wasm32-unknown-unknown
cargo fmt --all --check
cargo fmt --manifest-path plugins/admin/editor/Cargo.toml --check
cargo clippy --workspace --locked --all-features --all-targets -- -D warnings
cargo clippy --manifest-path plugins/admin/editor/Cargo.toml --locked --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace --locked --all-features
cargo build --locked --no-default-features --features sqlite
python3 tests/api.py
cargo build --release --locked --target wasm32-unknown-unknown -p reading-time
cargo build --locked --all-features
for suite in api auth setup extensions site seal; do python3 tests/$suite.py || exit 1; done
(cd examples/frameworks && npm ci && npm test -- --admin)
```

Use a dedicated `TEST_DATABASE_URL` to rerun the API suite against other drivers.
The suite overwrites and deletes fixtures. For media tests supply disposable
[storage variables](docs/operations.md#rustfs) and run `python3 tests/media.py`.
For a sealed media copy, set `RUSTLE_DESTINATION_BUCKET` to another empty bucket.
The TLS suite needs OpenSSL 3.5+ via `OPENSSL`. The proxy suite accepts
`NGINX_BIN` and `CHECK_PROXY_TLS=1`.

Run **Actions → Release binaries → Run workflow** to verify packaging without
publishing. Each runner tests both executables. The macOS runner cross-compiles
the arm64 slices and verifies the universal archives. Published GitHub releases
and prereleases receive the archives and SHA-256 checksums after all builds pass.

Keep secrets, databases, compiled packages, personal checklists and generated
graphs out of commits. Explain user-visible changes, compatibility and tests.
Include a screenshot for visible interface changes.
