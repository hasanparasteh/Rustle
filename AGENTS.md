# Rustle

Keep the Rust core headless. Prefer small, direct changes. Share behavior between
backends and renderers. Avoid new dependencies unless they remove meaningful complexity.

## Write for people

Every AI agent must judge whether a human can read and understand each change before
writing it and again before handing it off. Read the diff as a maintainer who has never
seen the conversation. Can they follow the main path, see what changes state and tell
what happens on failure? If they have to guess, rewrite it.

Use the project's vocabulary, descriptive names and straightforward control flow.
Keep related logic together. Remove redundant layers, clever shortcuts and comments
that repeat the code. Explain a surprising decision where the reader encounters it.
Apply the same standard to tests, templates, scripts and configuration.

## Workflow

- Load Caveman, Ponytail (ultra) and Graphify from `~/.codex/skills/<name>/SKILL.md`.
  Use RTK for supported shell commands. Keep replies concise.
- Consult the local Graphify graph for code questions. Refresh stale graphs with
  `graphify update .`. Keep generated graphs local.
- Respect required repository checks and the user's merge and deployment instructions.
  Do not impose an independent approval requirement on pull requests.

## Boundaries

- Keep panel routes and embedded assets behind the `admin` Cargo feature.
- Reuse the authenticated admin API for edits. Never expose the bearer token to a theme.
- Preserve draft privacy and the posts/pages allowlist. Keep settings outside public content.
- Keep database drivers selectable independently. Run API checks against disposable stores.
- Keep themes usable without the admin plugin. Test browser rendering and SSR.
- Implement panel interactions in Rust and compile them to WebAssembly. Keep generated
  browser bindings in the build output.
- Record every new task in the local, ignored `todos.md`. Revisit it after every
  completed task. Keep credentials and personal information out of that file.
- Never commit `todos.md`, generated graphs, live data, credentials or uploaded packages.
- Follow [CONTRIBUTION.md](CONTRIBUTION.md) for checks. Update [README.md](README.md)
  when commands, interfaces or defaults change.
