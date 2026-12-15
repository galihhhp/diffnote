# Changelog

Entries start at 1.0.0; 0.1.0 to 0.3.0 shipped without one.

## 1.0.0

First stable release. The agent contract is frozen: CLI subcommands, flags, exit codes, the JSON fields in `review list --json`, `export --json` and `last-send.json`, and the `.diffnote/` file schema. See README `Stability` and `Agent contract`.

### Added

- `diffnote review add <path>:<line> <text> [--kind note|nit|issue|question]` so an agent can file a comment, not only reply to one. Anchors the line text and content hash from the current working tree diff.
- `version: 1` in `.diffnote/comments.json` and `.diffnote/session.json`. A file from a newer diffnote now loads read-only, warns, and refuses to save, so an older binary cannot drop notes it does not understand.
- README sections for the agent contract (exit codes and JSON shapes) and for what 1.0 freezes.

### Fixed

- `diffnote review --json` no longer fails as an unknown action; it is the documented alias for `review list --json`.
- `--help` lists the real flags: `review [list] [--json]`, `review add`, `export [--json] [--scope branch|all]`.
- README requirements table no longer claims git is the only runtime need; `diffnote upgrade` needs `curl`, `tar` and `shasum` or `sha256sum`, and the background update check needs `curl`. Windows zip in the release assets is documented.
