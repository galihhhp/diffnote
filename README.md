# diffnote

A terminal UI for reviewing git diffs, leaving line comments, staging changes, committing, and sending those comments to a coding agent.

Repo: [github.com/galihhhp/diffnote](https://github.com/galihhhp/diffnote)

It combines a focused one-file-at-a-time review (like `reviewr`) with a git panel (like `lazygit`). By default it shows the file list, a split diff, and the comment list. Each pane can be toggled.

Works in any terminal. Agent delivery works through Rex, tmux, a filesystem inbox, or the clipboard. Opening a file in your editor and spawning a new agent tab work in Rex and tmux.

## Install

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/galihhhp/diffnote/releases/latest/download/diffnote-installer.sh | sh
```


Every release ships prebuilt binaries for macOS (Apple Silicon and Intel) and Linux (x86_64 and aarch64), so no Rust toolchain is needed. To build from source instead:

```sh
cargo install --git https://github.com/galihhhp/diffnote.git
```

Requires Rust 1.98+ and `git`. Everything else is optional:

| Feature | Needs |
| --- | --- |
| Core review/staging/commit | `git` |
| Send to a running agent | `rex` or `tmux` |
| New agent tab / editor open | `rex` or `tmux` |
| Clipboard target | `pbcopy` (macOS), `wl-copy`, `xclip`, or `xsel` |
| Editor open | `$EDITOR` / `$VISUAL` (default `nvim`) |

## Upgrading

Re-run the installer. It overwrites the binary in place, so nothing else changes.

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/galihhhp/diffnote/releases/latest/download/diffnote-installer.sh | sh
diffnote --version
```

Up to 0.1.0 the installer wrote to `~/.cargo/bin`; from 0.2.0 it writes to `~/.local/bin`. If you installed an older version, delete the old copy once so it cannot shadow the new one:

```sh
rm -f ~/.cargo/bin/diffnote
```

## Uninstall

```sh
pkill -x diffnote             # if it's running
rm -f ~/.local/bin/diffnote   # installer, 0.2.0 and later
rm -f ~/.cargo/bin/diffnote   # installer, 0.1.0 and earlier
cargo uninstall diffnote      # if installed with cargo install --git
rm -rf ~/.config/diffnote     # theme, key remaps, agent commands
```

Review state lives inside your repos, not here: remove `.diffnote/` in any repo whose comments you no longer need.

## Quick start

```sh
cd your-repo
diffnote
```

diffnote detects staged, unstaged, and untracked files. `s` opens a picker asking where to send your comments — pick the active agent, a new tab, the inbox, or the clipboard. `q` quits.

A patch from anywhere works too, with no repository needed:

```sh
git diff | diffnote -
git show HEAD~2 | diffnote -
diffnote - < /tmp/pull.patch
```

Pager mode opens one diff, read-only. Comments, blame, search, and the commit popup still work; `Tab`, staging, and git commands are refused. `q` quits.

## Keys

Run `?` inside diffnote for the full list. Defaults:

| Group | Keys |
| --- | --- |
| Navigate | `Tab` view, `f`/`F` file, `]`/`[` hunk, `o` jump to file, `/` search, `n`/`N` match, `h`/`l`/`0` pan split view |
| Review | `c` comment, `C-t` change kind while typing (`issue`/`nit`/`question`), `gC` file-level comment, `m` edit note, `1` focus notes, `Space` pick a note, `gf` filter notes, `x` mark reviewed, `X` next unreviewed, `R` resend, `s` send, `S` target |
| Git | `g` opens the git command menu, `ga` stage, `gA` stage all, `gu` unstage, `gU` unstage all, `gh` stage hunk, `gd` discard changes to a file (confirmed, backed up), `gD` restore the last discard, `gc` commit, `gr` refresh, `gB` choose base, `gn` rename, `gl` pull, `gp` push, `gP` force-with-lease push, `gz` stash push (asks for a title), `gZ` stash pop (pick from a list), `W` switch worktree |
| View | `v` split, `b` comments, `w` wrap, `+`/`-` more/less context, `L` commit log, `J`/`K` scroll log diff, `B` inline blame, `K` commit of the cursor line |
| Tools | `C-p` command palette, `t` new agent tab, `e` editor tab, `E` editor float, `?` help |
| Select | `V` select lines, then `A` stage selection or `c` range comment |
| Scope | `g0` everything, `g1` branch vs base, `g4` since your last send, `g[`/`g]` step through send rounds |

`C-p` filters every bound key by name, in case you forget one. The mouse works too: the wheel scrolls the diff, the horizontal wheel pans, and a click in the file list selects that file.

Every git command confirms before running and shows its output in an overlay. `gp` and `gP` refuse on a detached HEAD, and `gP` warns in red because it rewrites remote history.

Multiline input: `C-j` or `Shift+Enter` for a newline, `Enter` to commit, `C-u` to clear. Pasting multiline text works too.

## Review scopes

Four lenses on the same repo, plus the default that shows everything:

| Key | Shows | Underneath |
| --- | --- | --- |
| `g0` | everything, as before | staged + unstaged + untracked |
| `g1` | the whole branch against the fork point | `git diff $(git merge-base <base> HEAD)` |
| `g4` | only what changed since your last send | `git diff <sent-head>` |
| `g[` `g]` | step back and forward through send rounds | `git diff <round-head>` |

`g1` diffs the **merge base** — the commit where your branch left the base — against the working tree, so it includes commits, staged, and unstaged in one list, tagged `Review`. Work that landed on the base branch after you forked is ignored, the same way a pull request shows it. It does not list untracked files, because `git diff` cannot see them. The header shows `scope <name>` whenever you are not on `g0`.

`g4` diffs the HEAD recorded when you pressed `s`, against the working tree. It falls back to the branch base until you have sent something, and it is the fastest way to review what an agent changed after a round of comments.


## Blame and commit info

The cursor line carries its blame on the right: short hash, author, and how old the commit is. It runs one `git blame -L` per line you visit and caches the answer, so moving around stays cheap. `B` turns it off, `K` opens the full commit message and diffstat for that line.

Lines you have not committed yet have no blame and no commit popup. Untracked files are the same.

## Conflicts

A conflicted file appears once, under `Conflicts`, labelled `UU`/`AA`/`DU`/... in the list and `both modified`/`deleted by us`/... in the diff title. The diff shows the working tree with the markers highlighted, so line numbers match the real file and comments land on the right line.

diffnote does not resolve conflicts. Edit the file with `e` until the markers are gone, then stage it with `ga`. Finish or abort the merge, rebase, cherry-pick, or revert with git in the shell.

Commit, `gA`, and `gU` are blocked while conflicts exist, because staging a conflicted file records the markers and `git reset` throws away the conflict stages.

## Sending comments and closing the loop

`s` sends every unsent comment. Pick specific ones first (`p`, then `Space` on each, `s`) when a batch is too big for one pass — a smaller batch is the main reason an agent stops dropping items. diffnote records the HEAD it was at, so `g4` afterwards shows only what changed since that send, and `g[` / `g]` walk back through earlier rounds.

`.diffnote/last-send.json` carries the same batch as JSON with stable ids, for a harness that would rather parse than read markdown. Comments move through `open` → `sent` → `resolved`, and a comment whose anchored line has disappeared is marked **likely fixed** instead of orphan, so you can see what the agent actually addressed.

The agent also reads and writes the same store, so the loop closes without you retyping anything:

```sh
diffnote review --json          # open comments with ids, kinds, code
diffnote review reply 12 "renamed in 4f2a, the rest is unchanged"
diffnote review wontfix 13 "intentional: this path stays public"
diffnote resolve 12 --note "renamed the field"
diffnote check                  # exits 1 while comments stay open, for CI
```

`resolve` and `wontfix` close a comment. `review reply` records the agent's answer next to the comment, and it ships in the next payload as `You replied: ...`, so the round after that carries its own history. `check` lists every open comment and exits 1 if any remain.

## Terminals without Rex or tmux

diffnote does not need a multiplexer. Rex and tmux are the only two targets that can type into a live pane, so outside them the send picker falls back to the delivery backends that work anywhere:

| Target | Needs | What it does |
| --- | --- | --- |
| `clipboard` | nothing | Copies the review payload, ready to paste into any chat |
| `inbox` | `inbox` in `adapters` | Writes a markdown payload to `.diffnote/inbox/` |
| `headless` | `spawn_command` set | Runs your agent CLI detached, with the payload as a file |

The "new tab" target is offered only inside Rex or tmux, because it needs one of them to open a pane. Everything else is independent of the terminal.

For a plain terminal, the useful setup is a headless command. Set it once and it appears in the send picker as `headless: <command>`:

```toml
spawn_command = 'claude -p "$(cat {file})"'
notify = true
```

`{file}` expands to the shell-quoted absolute path of the saved payload, the same placeholder `[templates]` uses. The command runs detached with stdout and stderr captured to `.diffnote/out/<stamp>.log`, so a long agent run does not block the review. `notify` raises a desktop notification when a payload is written or an agent starts, using `osascript` on macOS and `notify-send` elsewhere; it is silent when neither exists.

`watch` keeps the diff current while an agent edits files. diffnote fingerprints `.git/index`, `.git/HEAD` and the files under review on every idle tick, and reloads when any of them change. It only does this in the normal review mode, so it never interrupts a comment you are typing. New untracked files that appeared after the last load are not seen until the next manual `gr`.

For a non-interactive pipeline there is still `diffnote -`, which reads a diff from stdin and renders it in the pager instead of scanning a repository.

## Export

```sh
diffnote export                # writes .diffnote/review.html, prints the path
diffnote export --json         # same data on stdout
diffnote export --scope all    # working tree instead of branch vs base
```

The HTML is one self-contained file: colored diff per file with its comments underneath. For a reviewer who will not install a TUI.

## Config

`~/.config/diffnote/config.toml` (or `$XDG_CONFIG_HOME/diffnote/config.toml`, or `$DIFFNOTE_CONFIG`). Copy `config.example.toml` — it lists every default key binding, every template, and every setting below.

`{file}` expands to a shell-quoted absolute path of the saved review payload. `new_tab_agent` selects a template from `[templates]`; the default is `pi`. Set `new_tab_command` directly to override the selected template. Add your own harness by adding it to `agents` and giving it a template.

| Setting | Meaning |
| --- | --- |
| `agents` | Process names diffnote recognizes when detecting running agents |
| `adapters` | Delivery backends: `rex`, `tmux`, `inbox`, `clipboard` |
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
| `on_send` | Shell command run after every send; it gets `DIFFNOTE_PAYLOAD`, `DIFFNOTE_META`, `DIFFNOTE_COUNT`, and `DIFFNOTE_REPO` in the environment |
| `theme` | One of `dark`, `light`, `catppuccin-mocha`, `catppuccin-latte`, `dracula`, `gruvbox-dark`, `nord`, `solarized-dark`, `solarized-light`, `tokyo-night`; an unknown name warns and keeps the current one |
| `base_branch` | Branch to compare against; header shows ahead/behind and "up to date"; `p` changes it for the session from a list of local branches |


Unknown settings, unknown action names under `[keys]`, and values that are not `true` or `false` produce a warning in the status line with the line number, and the default stays. Duplicate key bindings warn too.

## Line selection and range comments

`V` starts visual line selection and jumps to the nearest `+`/`-` line, so a single `V` already selects a real change. `j`/`k` extend it, `A` stages just the selected lines via `git apply --cached --recount`, and `c` opens a comment covering the whole range. Range comments show as `start-end` in the notes panel and include the selected code in the payload sent to your agent. `Esc` cancels.

## Bottom panel

The bottom row is split in two: comments take 60% on the left, the stash list 40% on the right (`Stash (n)` shows how many you have). `p` focuses the comments panel; `gz` asks for a title and stashes the working tree including untracked files; `gZ` opens a picker listing every stash so you choose which one to pop.

## Local state

diffnote writes one `.diffnote/` directory inside each repo: `comments.json` for your review notes, `inbox/*.md` for payload snapshots, `session.json` for reviewed marks, pane layout, and an unsent comment draft, `last-send.json` for the last batch, and `review.html` when you export. It adds `.diffnote/` to that repo's `.git/info/exclude`, which is local and never committed — no `.gitignore` changes needed in your projects.

Comments survive restarts and re-anchor to the matching line when the diff changes; comments that no longer match are marked orphan instead of being dropped. Reviewed marks and pane toggles come back too, and a comment you were typing is restored to the same file and line after a crash. Reviewed marks are keyed to the commit pair under review, so they reset when HEAD moves.

## Optional Rex integration

`rex/diffnote.lua` binds `cmd+shift+r` to open diffnote in a floating pane beside the focused agent. It is optional — diffnote works without Rex. The plugin resolves the `diffnote` binary through an interactive shell at setup time, because the Rex server runs with a minimal `PATH`; override `command` with an absolute path if yours is elsewhere. After editing `init.lua`, run `rex api call server.config_reload '{}'` so the binding registers. Load it from your Rex `init.lua`:

```lua
dofile(os.getenv("HOME") .. "/path/to/diffnote/rex/diffnote.lua")
  .setup({ key = "cmd+shift+r" })
```

Override `key` to any free chord, or set `key = false` to keep only the `diffnote_open` action in Rex's action palette. `command`, `ratio`, `float`, and `bounds` are overridable the same way.

## Contributing

Issues and pull requests are welcome at [github.com/galihhhp/diffnote](https://github.com/galihhhp/diffnote).

```sh
cargo test
cargo clippy --all-targets
```

## License

MIT. See [LICENSE](LICENSE).
