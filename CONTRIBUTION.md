# Contributing to Rustle

Keep changes small enough to explain in a few sentences. Start with a concrete publishing
problem. Include a short example of the workflow your change improves.

## Where changes belong

- Put content validation and API behavior in `src/main.rs`. Keep the default server headless.
- Extend the storage contract in `src/store/mod.rs` only when all four backends can implement it.
- Use `src/plugins.rs` for trusted write hooks. Keep optional UI code under `src/plugins/admin/`.
- Put rendering in `themes/`. One host handles routing and caching for all four frameworks.

Prefer existing tools and libraries. Explain any new dependency, configuration option or
persistent format. Keep unrelated refactors separate.

## Local checks

Use stable Rust. From the repository root, run the checks relevant to your change.

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
cargo build
python3 tests/api.py
cargo build --all-features
python3 tests/api.py
(cd themes && npm ci && npm test -- --admin)
```

The Python checks need Python 3. Theme and panel checks need Node, npm and Google Chrome.
For storage changes rerun the API suite with `TEST_DATABASE_URL` set to a disposable database
for each driver. The suite overwrites and deletes entries. Never use a shared database.

## Releases

Run **Actions → Release binaries → Run workflow** to test packaging without publishing.
Each runner builds both executables and runs the API suite against each one. The Mac runner also cross-compiles the Apple Silicon slices and checks both architectures with `lipo`.
The archives remain available as workflow artifacts for seven days.

Publishing a GitHub release or prerelease triggers the same builds for the release tag.
After every build succeeds, the publish job attaches the archives and `SHA256SUMS`
to that release. A rerun replaces matching asset names. Pushing a tag alone runs CI.

## Pull requests

Explain the change, list tests run and flag compatibility or migration concerns.
Include screenshots for visible changes. Keep credentials, databases, generated graphs
and build output local. Review the [license](LICENSE) before contributing.
