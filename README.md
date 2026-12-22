# ![Rustle](assets/logo.svg)

**A small, self-hosted CMS for pages and blogs, written in Rust.**

[Website](https://hasanparasteh.github.io/Rustle/) · [API playground](https://hasanparasteh.github.io/Rustle/api/) · [Guides](docs/) · [Contribute](CONTRIBUTION.md)

## Why another CMS?

We wanted to keep our writing when we changed our frontend. We also wanted to run
a blog from one executable and a SQLite file. Rust gives us a small headless core,
checked interfaces and control over which features ship in each build.

## The suckless philosophy

[Simplicity, clarity and frugality](https://suckless.org/philosophy/) guide Rustle.
Keep publishing rules readable. Let a plugin own optional behavior.
Make it easy to remove a feature without rewriting the rest of the system.

- **Publish** through JSON or an optional Rust and WebAssembly block editor.
- **Store** content in SQLite, PostgreSQL, MySQL or MongoDB and files in RustFS.
- **Extend** with runtime plugins, hooks and themes in HTML or your preferred framework.
- **Manage** roles, two-factor sign-in, SSO and SEO in English or Persian.

## Run

```sh
rustup target add wasm32-unknown-unknown
cargo run --release --locked
```

Open [setup](http://127.0.0.1:3000/setup) with the code printed in the terminal.
Then visit the [editor](http://127.0.0.1:3000/admin), [site](http://127.0.0.1:4000/)
or [local API reference](http://127.0.0.1:3000/docs/).

[API-only builds and deployment](docs/operations.md) · [License](LICENSE) · Source available under MITNC-1.0, with the Anthropic exclusion.
