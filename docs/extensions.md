# Themes and plugins

Every package has its own directory below `RUSTLE_ROOT`. The directory name is the
stable ID. Use 1–64 ASCII letters, numbers, underscores or hyphens. The display name
can use any language. Install through **Themes** or **Plugins** with a folder picker
or a ZIP. Direct copies to disk also appear the next time you open the list.

Archives can contain up to 1,024 files, 16 MiB uploaded and 32 MiB expanded.
Mac metadata is ignored. Hidden paths, traversal, symlinks and overwriting a package
are rejected. Install updates under a new ID, switch over, then remove the old
directory. Install code only from authors you trust.

## Build a theme

```text
themes/
  Asar/
    theme.md
    index.html
    paper.css
    page.html
    posts/
      welcome.html
```

```md
---
name: Asar
description: A paper journal for essays and field notes.
version: 1.0
features: Posts, Pages, Custom layouts
---
```

Rustle detects dependencies in `package.json` and common source markers during
discovery. A minified bundle alone may look like HTML. Include the build manifest
when you want accurate detection. The admin selects a design by ID. There is no
framework switch.

Put plain HTML next to the manifest or put a browser build under `dist/`.
An `index.html` in `dist/` makes it the public directory. Rustle never runs
uploaded shell scripts or package installers. The default `Rustle` theme is
compiled in. It also works when the themes directory is empty.

```html
<!doctype html>
<html lang="{{language}}">
  <head><meta charset="utf-8">{{head}}</head>
  <body>
    <a href="/">{{site}}</a>
    {{breadcrumbs}}
    <h1 dir="auto">{{title}}</h1>
    {{content}}
  </body>
</html>
```

| Variable | Output |
| --- | --- |
| `{{head}}` | Metadata, canonical link, social cards, block stylesheet and JSON-LD |
| `{{site}}`, `{{title}}`, `{{description}}`, `{{language}}` | Escaped text |
| `{{url}}`, `{{featured}}`, `{{kind}}`, `{{slug}}` | Canonical URL, cover URL and entry identifiers |
| `{{content}}`, `{{body}}`, `{{links}}`, `{{breadcrumbs}}` | Rendered document or individual HTML sections |
| `{{fields.reading_minutes}}` | A custom field as escaped text |
| `{{page}}` | JSON for a `script type="application/json"` element. Includes HTML and listing links. |
| `{{mount}}`, `{{client}}` | Initial HTML when SSR is on, or a module tag for `/client.js` when off |

Use text tokens in HTML text and quoted attributes. Keep generated HTML tokens in
the document body. Avoid interpolating author-controlled data into executable
code. Templates are expanded once. A request for `/posts/welcome` uses
`posts/welcome.html`, then `post.html`, then `index.html`. Page entries use
`page.html`. A standalone `about.html` is available at `/about`. The site exposes
published JSON under `/api` and media under `/media` without exposing admin routes.

Set the cache lifetime in **Themes → Rendering**. Zero disables it. The bounded
cache drops stale pages on writes in this process. Re-save a theme after editing
its files to clear the local cache immediately.

## Optional framework examples

The default site uses Rust. Only the optional examples need Node 24 and npm.

```sh
cd examples/frameworks
npm ci
npm run package
```

Upload any generated folder under `packages/themes/`. Cedar uses React, Iris uses
Vue, Mosaic uses Angular and Dawn uses Svelte. With SSR off, each runs its own
browser bundle. With SSR on, Rust renders the entry by default. To run the
framework's server renderer too, start `npm start` in the same folder and set an
explicit loopback endpoint on the CMS process for each trusted theme.

```sh
export RUSTLE_SSR_Cedar=http://127.0.0.1:4100/Cedar
export RUSTLE_SSR_Iris=http://127.0.0.1:4100/Iris
export RUSTLE_SSR_Mosaic=http://127.0.0.1:4100/Mosaic
export RUSTLE_SSR_Dawn=http://127.0.0.1:4100/Dawn
```

The optional renderer receives the public page as JSON and returns an HTML
fragment for `{{mount}}`. The operator controls the endpoint. Rustle sends no user
cookies or authorization headers to it.

## Build a runtime plugin

[ReadingTime](../plugins/ReadingTime/) is a complete Rust example. Its manifest
registers a filter on reads, so enabling it adds an estimated time to old posts
immediately. It leaves the stored body untouched.

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --locked --target wasm32-unknown-unknown -p reading-time
cp target/wasm32-unknown-unknown/release/reading_time.wasm plugins/ReadingTime/plugin.wasm
```

For another installation copy only `plugin.md` and `plugin.wasm` into a
`ReadingTime/` folder. Choose **Plugins → Install**, then **Enable**. There is no
server rebuild or restart. The release archive already contains this package.

```md
---
name: Reading time
description: Show estimated minutes for every post.
hooks: content.after_read
priority: 10
---
```

The [Rust SDK](../sdk/) exposes `register!(handler)`. Each call receives a JSON
object with `hook`, `kind`, `slug` and optional `content`. A filter returns a JSON
object with optional `fields`, `body`, `title`, `reject` and `log`. A field patch
merges into the entry. A rejected filter stops the operation. Observers cannot
undo a completed action. Lower priorities run first. Ties use directory order.

| Family | When to use it |
| --- | --- |
| `app.*`, `http.*` | Startup, route registration, readiness, shutdown, requests, denials, responses |
| `auth.*`, `admin.view` | Authorization, sign-in, session, profile, team and factor events |
| `content.before_list`, `content.before_read`, `content.after_read` | Reject a query or add transient output after reading |
| `content.before_validate`, `content.before_save`, `content.before_publish`, `content.before_draft`, `content.before_delete` | Validate or transform a pending edit |
| Other `content.*`, `store.*`, `settings.*` | Observe completed work and errors. Settings expose the key only. |
| `media.*`, `site.*`, `theme.*`, `plugin.*`, `seo.updated` | Upload, read, rendering, cache, package and search events |

Find the current hook list in [Scalar](https://hasanparasteh.github.io/Rustle/api/).
The runtime permits up to 32 enabled plugins. Each event gets a fresh Wasmi
instance with no host imports, 16 MiB of linear memory, an instruction fuel limit
and a 256 KiB output limit. Modules are limited to 2 MiB. Plugins may observe
private editorial content. Review them before activation.

Native adapters live in their own directories too. WordCount is a native write
filter. The optional admin and its Roles policy are selected at compile time.
They cannot be disabled by an editor or a runtime package.
