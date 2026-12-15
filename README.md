# diffnote

A terminal UI for reviewing git diffs, leaving line comments, staging changes, committing, and sending those comments to a coding agent.

Repo: [github.com/galihhhp/diffnote](https://github.com/galihhhp/diffnote) · Changelog: [CHANGELOG.md](CHANGELOG.md)

It combines a focused one-file-at-a-time review (like `reviewr`) with a git panel (like `lazygit`). By default it shows the file list, a split diff, and the comment list. Each pane can be toggled.

Works in any terminal. Agent delivery works through Rex, tmux, a filesystem inbox, or the clipboard. Opening a file in your editor and spawning a new agent tab work in Rex, tmux, and zellij.

## Install

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/galihhhp/diffnote/releases/latest/download/diffnote-installer.sh | sh
```

Installs to `~/.local/bin/diffnote`. Prebuilt for macOS (Intel and Apple Silicon) and Linux (x86_64 and aarch64), so no Rust toolchain is needed. Windows gets a zip in the release assets: unzip `diffnote-x86_64-pc-windows-msvc.zip` and put `diffnote.exe` on your PATH.

Check it:

```sh
diffnote --version
```

From source, Rust 1.98+:

```sh
cargo install --git https://github.com/galihhhp/diffnote.git
```

| Feature | Needs |
| --- | --- |
| Core review/staging/commit | `git` |
| Send to a running agent | `rex` or `tmux` |
| New agent tab / editor open | `rex`, `tmux`, or `zellij` |
| Clipboard target | `pbcopy` (macOS), `wl-copy`, `xclip`, or `xsel` |
| Editor open | `$EDITOR` / `$VISUAL` (default `nvim`) |
| `diffnote upgrade` | `curl`, `tar`, and `shasum` or `sha256sum` for the checksum |
| Background update check | `curl`; skipped silently without it |

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `command not found: diffnote` | `~/.local/bin` is not on PATH: `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc && exec zsh` |
| `no such file or directory: …/diffnote` | your shell cached a path from a removed install: `rehash` (zsh) or `hash -r` (bash), or open a new tab |
| Upgraded, but `--version` shows the old one | a second copy is shadowing it: `rm -f ~/.cargo/bin/diffnote` |
| `diffnote` starts, then quits | you are not in a repo: `diffnote --repo PATH` |

## Upgrading

Re-run the installer. Same path, overwritten in place.

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/galihhhp/diffnote/releases/latest/download/diffnote-installer.sh | sh
diffnote --version
```

## Uninstall

```sh
pkill -x diffnote             # if it's running
rm -f ~/.local/bin/diffnote   # 0.2.0 and later
rm -f ~/.cargo/bin/diffnote   # 0.1.0 and earlier
cargo uninstall diffnote      # if installed with cargo install --git
rm -rf ~/.config/diffnote     # theme, key remaps, agent commands
```

Review state lives inside your repos: remove `.diffnote/` in any repo whose comments you no longer need.

## Quick start

```sh
cd your-repo
diffnote
```

`s` opens the send picker: active agent, new tab, inbox, or clipboard. `q` quits.

A patch works without a repository:

```sh
git diff | diffnote -
git show HEAD~2 | diffnote -
diffnote - < /tmp/pull.patch
```

Pager mode is read-only: comments, blame, search and the commit popup work; `Tab`, staging and git commands are refused.

## Keys

`?` inside diffnote lists everything. Defaults:

| Group | Keys |
| --- | --- |
| Navigate | `Tab` view, `f`/`F` file, `]`/`[` hunk, `o` jump to file, `/` search, `n`/`N` match, `h`/`l`/`0` pan split view |
| Review | `c` comment, `C-t` change kind while typing (`issue`/`nit`/`question`), `gC` file-level comment, `m` edit note, `1` focus notes, `Space` pick a note, `gf` filter notes, `x` mark reviewed, `X` next unreviewed, `R` resend, `s` send, `S` target |
| Git | `g` opens the git command menu, `ga` stage, `gA` stage all, `gu` unstage, `gU` unstage all, `gh` stage hunk, `gd` discard changes to a file (confirmed, backed up), `gD` restore the last discard, `gc` commit, `gr` refresh, `gB` choose base, `gn` rename, `gl` pull, `gp` push, `gP` force-with-lease push, `gz` stash push (asks for a title), `gZ` stash pop (pick from a list), `W` switch worktree |
| View | `v` split, `b` comments, `w` wrap, `+`/`-` more/less context, `L` commit log, `J`/`K` scroll log diff, `B` inline blame, `K` commit of the cursor line |
| Tools | `C-p` command palette, `t` new agent tab, `e` editor tab, `E` editor float, `?` help |
| Select | `V` select lines, then `A` stage selection or `c` range comment |
| Scope | `g0` everything, `g1` branch vs base, `g4` since your last send, `g[`/`g]` step through send rounds |

`C-p` filters every bound key by name. Mouse works: wheel scrolls, horizontal wheel pans, click selects a file.

Git commands confirm first and show output in an overlay. `gp`/`gP` refuse on a detached HEAD; `gP` rewrites remote history, so it warns in red.

Input: `C-j` or `Shift+Enter` for a newline, `Enter` to send, `C-u` to clear.

## Review scopes

| Key | Shows | Underneath |
| --- | --- | --- |
| `g0` | everything | staged + unstaged + untracked |
| `g1` | the branch against the fork point | `git diff $(git merge-base <base> HEAD)` |
| `g4` | what changed since your last send | `git diff <sent-head>` |
| `g[` `g]` | step through send rounds | `git diff <round-head>` |

`g1` diffs the merge base to the working tree, so commits, staged and unstaged land in one list tagged `Review`; work added to the base branch afterwards is ignored, and untracked files are not listed. `g4` diffs the HEAD recorded at your last send, falling back to the branch base until you send something. The header shows `scope <name>` off `g0`.

## Blame and commit info

Blame rides on the right of the cursor line; `B` toggles it, `K` opens that line's commit message and diffstat. It runs one `git blame -L` per visited line and caches the answer. Uncommitted and untracked lines have neither.

## Conflicts

A conflicted file appears once under `Conflicts`, labelled `UU`/`AA`/`DU`/…, and the diff shows the working tree with markers highlighted so line numbers match the file.

diffnote does not resolve conflicts: edit with `e` until the markers are gone, stage with `ga`, finish or abort with git. Commit, `gA` and `gU` are blocked while conflicts exist.

## Sending comments

`s` sends every unsent comment; `p` then `Space` picks a subset, which is the main reason agents stop dropping items. Each send records HEAD, so `g4` afterwards shows what changed, and `g[`/`g]` walk the rounds.

`.diffnote/last-send.json` carries the same batch as JSON with stable ids. Comments move `open` → `sent` → `resolved`, and one whose anchored line disappeared is marked **likely fixed** instead of orphan.

Agents read and write the same store. Stable since 1.0, see [Stability](#stability):

```sh
diffnote review --json                # open comments with ids, kinds, code
diffnote review add src/a.rs:12 "use the shared helper" --kind issue
diffnote review reply 12 "renamed in 4f2a, the rest is unchanged"
diffnote review wontfix 13 "intentional: this path stays public"
diffnote resolve 12 --note "renamed the field"
diffnote check                        # exits 1 while comments stay open, for CI
```

| Command | Exit codes | Stdout |
| --- | --- | --- |
| `review list --json` (or `review --json`) | 0 | JSON array of open comments |
| `review add <path>:<line> <text> [--kind note\|nit\|issue\|question]` | 0 added, 1 line not in the diff, 2 usage | `added comment #<id> on <path>:<line>` |
| `review reply <id> <text>` | 0 replied, 1 unknown id, 2 usage | `replied to comment <id>` |
| `review wontfix <id> [text]` | 0 closed, 1 unknown id, 2 usage | `closed comment <id>` |
| `resolve <id> [--note text]` | 0 resolved, 1 unknown id, 2 usage | `resolved comment <id>` |
| `check` | 0 none open, 1 open | one `#<id> <path>:<line> <first line>` per open comment |
| `export --json [--scope branch\|all]` | 0 | JSON object, see below |

A `review list --json` item and a `last-send.json` item are the same shape:

```json
{ "id": 12, "kind": "issue", "path": "src/a.rs", "side": "right",
  "line": "4-6", "text": "use the shared helper", "code": ["..."],
  "addressed": false, "replies": [] }
```

`line` is `"file"` for a file-level comment (`review add <path> <text>` with no `:line`), otherwise `N` or `N-M`. `export --json` returns `{ "head", "base", "scope", "files": [{ "path", "section", "comments" }], "comments": [{ "id", "path", "side", "line", "text", "state", "resolution" }] }`, where `state` is `open`, `sent`, `likely fixed` or `resolved`. `.diffnote/last-send-meta.json` holds `{ "count", "payload", "repo" }` for the `on_send` hook.

`resolve` and `wontfix` close a comment. `review reply` records the answer and ships it in the next payload as `You replied: …`. `check` lists open comments and exits 1 if any remain.

## Terminals without Rex, tmux, or zellij

Rex and tmux can also enumerate running panes, so they appear in the send picker. Zellij exposes no pane list from its CLI, so it only powers new tabs and editor opens. Everywhere else the picker falls back to:

| Target | Needs | What it does |
| --- | --- | --- |
| `clipboard` | nothing | Copies the payload, ready to paste into any chat |
| `inbox` | `inbox` in `adapters` | Writes a markdown payload to `.diffnote/inbox/` |
| `headless` | `spawn_command` set | Runs your agent CLI detached, with the payload as a file |

"New tab" appears only inside Rex, tmux, or zellij. For a plain terminal, set a headless command:

```toml
spawn_command = 'claude -p "$(cat {file})"'
notify = true
```

`{file}` is the shell-quoted payload path. The command runs detached, logging to `.diffnote/out/<stamp>.log`. `notify` uses `osascript` on macOS and `notify-send` elsewhere, silent when neither exists.

`watch` reloads when `.git/index`, `.git/HEAD` or a reviewed file changes, and never interrupts a comment you are typing. New untracked files need `gr`.

## Export

```sh
diffnote export                # writes .diffnote/review.html, prints the path
diffnote export --json         # same data on stdout
diffnote export --scope all    # working tree instead of branch vs base
```

One self-contained HTML file: colored diff per file, comments underneath.

## Config

`~/.config/diffnote/config.toml`, or `$XDG_CONFIG_HOME/diffnote/config.toml`, or `$DIFFNOTE_CONFIG`. Copy `config.example.toml`, which lists every default binding, template and setting.

`{file}` is the shell-quoted payload path. `new_tab_agent` picks a template (default `pi`); `new_tab_command` overrides it.

| Setting | Meaning |
| --- | --- |
| `agents` | Process names diffnote recognizes when detecting running agents |
| `adapters` | Delivery backends: `rex`, `tmux`, `zellij`, `inbox`, `clipboard` |
| `send_mode` | `submit` presses Enter, `queue` only pastes |
| `clipboard_command` | Any program reading stdin; auto-detected across macOS/Wayland/X11 |
| `editor_command` | Overridden by `$DIFFNOTE_NVIM`, then `$VISUAL`, then `$EDITOR` |
| `spawn_command` | Headless agent command with a `{file}` placeholder; empty disables the target |
| `generate_harness` | Which CLI writes commit messages: `pi` (default) or `claude` |
| `generate_command` | Override the harness entirely; prompt on stdin, 3 lines on stdout |
| `notify` | Desktop notification on payload write and agent start |
| `watch` | Reload the diff when tracked files change, instead of pressing `gr` |
| `split`, `show_comments` | Default pane visibility; toggled with `v` and `b` |
| `ignore` | Glob patterns removed from the file list, e.g. `["*.lock", "dist/**"]`; a pattern without `/` matches the file name only |
| `on_send` | Shell command run after every send; gets `DIFFNOTE_PAYLOAD`, `DIFFNOTE_META`, `DIFFNOTE_COUNT`, `DIFFNOTE_REPO` in the environment |
| `theme` | One of `dark`, `light`, `catppuccin-mocha`, `catppuccin-latte`, `dracula`, `gruvbox-dark`, `nord`, `solarized-dark`, `solarized-light`, `tokyo-night`; an unknown name warns and keeps the current one |
| `base_branch` | Branch to compare against; header shows ahead/behind and "up to date"; `p` picks another for the session |

Unknown settings, unknown actions and non-boolean values warn in the status line with the line number and keep the default. Duplicate bindings warn too.

## Line selection and range comments

`V` selects lines, starting at the nearest change, `j`/`k` extend, `A` stages them via `git apply --cached --recount`, `c` comments the range. Ranges read `start-end` in the notes panel and carry the selected code into the payload. `Esc` cancels.

## Bottom panel

Comments take 60% on the left, the stash list 40% on the right. `p` focuses comments; `gz` stashes the working tree including untracked files; `gZ` lists every stash to pop one.

## Local state

One `.diffnote/` per repo: `comments.json`, `inbox/*.md`, `session.json`, `last-send.json`, `review.html`. It is added to `.git/info/exclude`, never committed, so your projects need no `.gitignore` changes. `comments.json` and `session.json` carry a `version` field (currently `1`); see [Stability](#stability).

Comments survive restarts and re-anchor when the diff moves; unmatched ones are marked orphan, not dropped. Reviewed marks reset when HEAD moves.

## Optional Rex integration
`rex/diffnote.lua` adds a `diffnote_open` action to Rex. It opens diffnote in a floating pane on the focused agent, and opens it on the folder that agent is working in.

```sh
mkdir -p ~/.config/rex/plugins/diffnote && curl -fsSL https://raw.githubusercontent.com/galihhhp/diffnote/main/rex/diffnote.lua -o ~/.config/rex/plugins/diffnote/init.lua
```

Then add this to `~/.config/rex/init.lua`, and run `rex api call server.config_reload '{}'`:

```lua
require("plugins.diffnote").setup({ key = "cmd+shift+r" })
```

Without `key`, only the `diffnote_open` palette action is defined. `command`, `ratio`, `float` and `bounds` are overridable too; `float = false` opens a split instead of a floating pane.

The plugin resolves the binary through an interactive shell because the Rex server runs with a minimal `PATH`.

## Stability

1.0 freezes what other tools depend on:

| Frozen | May change |
| --- | --- |
| CLI subcommands, flags, exit codes and JSON fields in the agent contract | TUI layout, keymap defaults, status-line wording, help text |
| `.diffnote/comments.json`, `session.json`, `last-send.json` fields | New optional config keys and new JSON fields, added without breaking existing ones |
| Config keys in `config.example.toml`; a rename warns and keeps the old key working | Internal modules and file formats outside `.diffnote/` |

`comments.json` and `session.json` carry `version: 1`. A file written by a newer diffnote is loaded read-only: the CLI warns and refuses to overwrite it, so an old binary never eats new notes.

## Contributing

Issues and pull requests are welcome at [github.com/galihhhp/diffnote](https://github.com/galihhhp/diffnote).

```sh
cargo test
cargo clippy --all-targets
```

Release a version (refuses a dirty tree or an existing tag, runs tests, bumps `Cargo.toml` and `Cargo.lock`, commits `chore(release): vX.Y.Z`, tags `vX.Y.Z`, pushes branch and tag; the pushed tag makes cargo-dist publish the GitHub release):

```sh
scripts/release.sh 1.0.0
scripts/release.sh --push
```

## License

MIT. See [LICENSE](LICENSE).
