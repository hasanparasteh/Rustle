# ![Rustle](assets/logo.svg)

[Website](https://hasanparasteh.github.io/Rustle/) · [Quick start](#run) · [Admin](#optional-admin-panel) · [Themes](#themes) · [Contributing](CONTRIBUTION.md)

A headless CMS for posts and pages. One Rust binary serves JSON. SQLite is the default.
Themes run separately, so the API needs no JavaScript runtime.

## Download

Choose a [release](https://github.com/hasanparasteh/Rustle/releases) archive for your system.
Linux supports x86_64 and aarch64. The universal macOS archive supports Intel and Apple Silicon. Windows builds cover x86_64.
Compare the archive's SHA-256 digest with `SHA256SUMS` before extracting.

Each archive contains two standalone executables with all four database drivers.
Run `rustle` for the headless API or `rustle-admin` for the same API with the panel.
Set `RUSTLE_TOKEN` first. On Windows the executables end in `.exe`.
The optional Node theme host runs separately from the source checkout.

## Run

Use stable Rust. If you just installed rustup, run `. "$HOME/.cargo/env"` first.

```sh
export RUSTLE_TOKEN="$(openssl rand -hex 32)"
cargo run --release &
# Wait for "Rustle listening" before publishing.
curl -i -X PUT http://127.0.0.1:3000/admin/posts/hello \
  -H "Authorization: Bearer $RUSTLE_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"title":"Hello","body":"First post.","published":true,"fields":{"tags":["news"]}}'
curl http://127.0.0.1:3000/posts/hello
```

Keep the token private. It grants full editorial access. Use at least 32 visible ASCII characters.
The API listens on `127.0.0.1:3000` by default. Change it with `RUSTLE_BIND`.
Use HTTPS at the reverse proxy for remote access.

## Optional admin panel

Start the API with the admin plugin enabled. Use the same token and database as the headless build.

```sh
cargo run --release --features admin
```

Open [the panel](http://127.0.0.1:3000/admin) and enter your `RUSTLE_TOKEN`.
The plugin embeds HTML, CSS and JavaScript into the binary. The token stays in tab memory.
Reload to sign out. No Node installation is needed for editing.

- **Posts** and **Pages** support creating drafts, editing, publishing, unpublishing and deleting.
  Slugs are fixed after creation. Custom fields accept a JSON object.
- **Themes** sets the framework, server rendering and cache lifetime for managed theme hosts.
  In a separate terminal, run `cd themes && npm ci && THEME=managed npm start`.
  Open [the site](http://127.0.0.1:4000). The host checks settings on requests at most once
  per second and discards its page cache when settings change. Fixed hosts ignore these settings.

The default build omits the panel, [logo](assets/logo.svg), [favicon](assets/favicon.svg)
and theme configuration routes. The authenticated content API works in both builds.

## Storage

Set `DATABASE_URL` before startup. Rustle creates its table or collection on connection.
Create the SQL database and grant schema and data permissions first.

| Cargo feature | Example URL |
| --- | --- |
| sqlite (default) | `sqlite://rustle.db?mode=rwc` |
| postgres | `postgres://user:password@localhost/rustle` |
| mysql | `mysql://user:password@localhost/rustle` |
| mongo | `mongodb://localhost:27017/rustle` |

```sh
DATABASE_URL=postgres://localhost/rustle cargo run --release --no-default-features --features postgres
```

Build with `cargo build --release --features postgres,mysql,mongo` to select any backend at runtime.
Changing URLs switches stores. It does not migrate data.

## HTTP

Replace `posts` with `pages` for standalone content.

| Request | Result |
| --- | --- |
| GET /posts?offset=0 | Up to 50 published summaries by latest edit, then slug |
| GET /posts/hello | Published entry, or 404 |
| GET /admin/posts | Summaries including drafts, same pagination |
| GET /admin/posts/hello | Entry including draft content |
| PUT /admin/posts/hello | Create or replace the entire entry |
| DELETE /admin/posts/hello | Delete the entry, returning 204 or 404 |

With the plugin enabled, public `GET /theme` returns the active configuration.
Authenticated `PUT /admin/theme` replaces it, for example
`{"name":"vue","ssr":true,"cache_seconds":30}`. Cache lifetime ranges from 0 to 65535 seconds.
The login shell and static assets are public.

All admin API requests require the bearer token. Use lowercase ASCII letters and digits
separated by single hyphens for slugs (128 bytes maximum). Send JSON up to 2 MiB.
Supply a nonblank `title` (512 bytes maximum) and a string `body`.
Omit `published` or set it to false to save a draft. Optional `fields` holds custom JSON.
The server sets `updated` in Unix milliseconds. Concurrent edits use last write wins.

## Plugins

Register trusted Rust functions in [src/plugins.rs](src/plugins.rs) and rebuild.
Each hook receives the collection, slug and mutable content in registration order.
Return `Err("reason")` to reject a write with HTTP 422. Keep hooks short and nonblocking.
The included plugin sets `fields.words` for posts. Set `BEFORE_SAVE` to `&[]` and remove
the example function to disable it.

## Themes

With the API running, use Node 22.12+ or 24 LTS in another terminal.

```sh
cd themes
npm ci
THEME=svelte SSR=1 npm start
```

Open [localhost:4000](http://127.0.0.1:4000). Choose `angular`, `vue`, `react` (default),
or `svelte`. Edit the matching component and `style.css`, then restart.
The host builds the selected framework on startup. By default the browser renders the
content. Set `SSR=1` for static HTML per request without browser JavaScript or hydration.
Bodies render as plain text. Set `API` to the Rust server origin without a trailing slash,
and `PORT` to change the theme port.

The theme caches up to 128 successful public documents in memory for 30 seconds.
Edits, deletions and unpublishing can remain visible until expiry. Set `CACHE_SECONDS=0`
for immediate updates. Admin routes are never proxied.

## Checks

[GitHub Actions](https://github.com/hasanparasteh/Rustle/actions/workflows/ci.yml)
runs the test suite on each push and pull request. These commands test locally with SQLite.

```sh
cargo test --all-features
cargo build --all-features
python3 tests/api.py
cd themes && npm ci && npm test -- --admin
```

The Python test uses in-memory SQLite by default. Only point `TEST_DATABASE_URL` at an
empty disposable database. It writes and deletes test entries. Theme tests use installed
Google Chrome and check all four frameworks with and without JavaScript.

## License

[MITNC-1.0](LICENSE) grants MIT-style permissions subject to the Anthropic exclusion.
This is source-available software. See the [upstream license](https://github.com/the-shop/mitnc).
