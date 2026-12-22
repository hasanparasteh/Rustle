# Rustle

Keep the default Rust binary headless. Prefer small, direct changes. Share behavior between
backends and renderers. Avoid new dependencies unless they remove meaningful complexity.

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
- Keep fixed themes usable without the admin plugin. Test browser rendering and SSR.
- Follow [CONTRIBUTION.md](CONTRIBUTION.md) for checks. Update [README.md](README.md)
  when commands, interfaces or defaults change.
