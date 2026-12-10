# diffnote

A terminal UI for reviewing git diffs, leaving line comments, staging changes, committing, and sending those comments to a coding agent.

Repo: [github.com/galihhhp/diffnote](https://github.com/galihhhp/diffnote)

It combines a focused one-file-at-a-time review (like `reviewr`) with a git panel (like `lazygit`). By default it shows the file list, a split diff, and the comment list. Each pane can be toggled.

Works in any terminal. Agent delivery works through Rex, tmux, a filesystem inbox, or the clipboard. Opening a file in your editor and spawning a new agent tab work in Rex and tmux.

## Install

```sh
git clone git@github.com:galihhhp/diffnote.git
cd diffnote
cargo install --path .
```

Or install straight from GitHub:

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
| Review | `c` comment, `m` edit note, `1` focus notes, `x` mark reviewed, `X` next unreviewed, `R` resend, `s` send, `S` target |
| Git | `g` opens the git command menu, `ga` stage, `gA` stage all, `gu` unstage, `gU` unstage all, `gh` stage hunk, `gd` discard changes to a file (confirmed), `gc` commit, `gr` refresh, `gs` update branch, `gb` new branch, `gB` choose base, `gn` rename, `gl` pull, `gp` push, `gP` force-with-lease push, `gz` stash push (asks for a title), `gZ` stash pop (pick from a list) |
| View | `v` split, `b` comments, `w` wrap, `+`/`-` more/less context, `L` commit log, `J`/`K` scroll log diff, `B` inline blame, `K` commit of the cursor line |
| Tools | `C-p` command palette, `t` new agent tab, `e` editor tab, `E` editor float, `?` help |
| Select | `V` select lines, then `A` stage selection or `c` range comment |
| Scope | `g0` everything, `g1` branch vs base, `g2` staged only, `g3` unstaged only, `g4` since last send |

`C-p` filters every bound key by name, in case you forget one. The mouse works too: the wheel scrolls the diff, the horizontal wheel pans, and a click in the file list selects that file.

Multiline input: `C-j` or `Shift+Enter` for a newline, `Enter` to commit, `C-u` to clear. Pasting multiline text works too.

## Review scopes

Four lenses on the same repo, plus the default that shows everything:

| Key | Shows | Underneath |
| --- | --- | --- |
| `g0` | everything, as before | staged + unstaged + untracked |
| `g1` | the whole branch against the fork point | `git diff $(git merge-base <base> HEAD)` |
| `g2` | only what the next commit will contain | `git diff --cached` |
| `g3` | only work done since you last staged | `git diff` |
| `g4` | only what changed since you last sent comments | `git diff <sent-head>` |

`g1` diffs the **merge base** — the commit where your branch left the base — against the working tree, so it includes commits, staged, and unstaged in one list, tagged `Review`. Work that landed on the base branch after you forked is ignored, the same way a pull request shows it. It does not list untracked files, because `git diff` cannot see them. The header shows `scope <name>` whenever you are not on `g0`.

`g4` diffs the HEAD recorded when you pressed `s`, against the working tree. It falls back to the branch base until you have sent something, and it is the fastest way to review what an agent changed after a round of comments.

Staging while in `g2` or `g3` still works, but the file then moves out of that lens on the next refresh. That is git, not a bug.

## Blame and commit info

The cursor line carries its blame on the right: short hash, author, and how old the commit is. It runs one `git blame -L` per line you visit and caches the answer, so moving around stays cheap. `B` turns it off, `K` opens the full commit message and diffstat for that line.

Lines you have not committed yet have no blame and no commit popup. Untracked files are the same.

## Conflicts

A conflicted file appears once, under `Conflicts`, labelled `UU`/`AA`/`DU`/... in the list and `both modified`/`deleted by us`/... in the diff title. The diff shows the working tree with the markers highlighted, so line numbers match the real file and comments land on the right line.

diffnote does not resolve conflicts. Edit the file with `e` until the markers are gone, then stage it with `ga`. Finish or abort the merge, rebase, cherry-pick, or revert with git in the shell.

Commit, `gA`, and `gU` are blocked while conflicts exist, because staging a conflicted file records the markers and `git reset` throws away the conflict stages.

## Sending comments and closing the loop

`s` sends every unsent comment. diffnote records the HEAD it was at, so `g4` afterwards shows only what changed since that send — you review the agent's work instead of the whole branch again.

`.diffnote/last-send.json` carries the same batch as JSON with stable ids, for a harness that would rather parse than read markdown. Comments move through `open` → `sent` → `resolved`, and a comment whose anchored line has disappeared is marked **likely fixed** instead of orphan, so you can see what the agent actually addressed.

Two commands let the agent close the loop, and let CI gate on it:

```sh
diffnote resolve 12 --note "renamed the field"
diffnote check
```

`resolve` marks a comment resolved. `check` lists every open comment and exits 1 if any remain.

## Export

```sh
diffnote export                # writes .diffnote/review.html, prints the path
diffnote export --json         # same data on stdout
diffnote export --scope all    # working tree instead of branch vs base
```

The HTML is one self-contained file: colored diff per file with its comments underneath. For a reviewer who will not install a TUI.

## Config

`~/.config/diffnote/config.toml` (or `$XDG_CONFIG_HOME/diffnote/config.toml`, or `$DIFFNOTE_CONFIG`). Copy `config.example.toml` to start.

```toml
send_mode = "submit"
split = true
show_comments = true
adapters = ["rex", "tmux", "inbox", "clipboard"]
agents = ["pi", "claude", "codex", "opencode", "aider", "goose", "cline"]

new_tab_agent = "pi"
clipboard_command = "pbcopy"
editor_command = "nvim"
base_branch = "main"
theme = "dark"
update_command = "{update_script} {base}"
branchup_command = "{branchup_script} {branch} --base {base}"

[templates]
pi = 'pi -- @{file} "Please address these review comments"'
claude = 'claude "Please address the review comments in {file}"'
codex = 'codex "Please address the review comments in {file}"'
opencode = 'opencode run "Please address the review comments in {file}"'
aider = 'aider --message-file {file}'
goose = 'goose run --instructions {file}'
cline = 'cline "Please address the review comments in {file}"'
```

`{file}` expands to a shell-quoted absolute path of the saved review payload. `new_tab_agent` selects a template from `[templates]`; the default is `pi`. Set `new_tab_command` directly to override the selected template. Add your own harness by adding it to `agents` and giving it a template.

| Setting | Meaning |
| --- | --- |
| `agents` | Process names diffnote recognizes when detecting running agents |
| `adapters` | Delivery backends: `rex`, `tmux`, `inbox`, `clipboard` |
| `send_mode` | `submit` presses Enter, `queue` only pastes |
| `clipboard_command` | Any program reading stdin; auto-detected across macOS/Wayland/X11 |
| `editor_command` | Overridden by `$DIFFNOTE_NVIM`, then `$VISUAL`, then `$EDITOR` |
| `split`, `show_comments` | Default pane visibility; toggled with `v` and `b` |
| `theme` | `dark` or `light`; the light palette swaps the tints used for changed words and added/removed lines |
| `base_branch` | Branch to compare against; header shows ahead/behind and "up to date"; `p` changes it for the session from a list of local branches |
| `rename_branch`, `push` | Key bindings for `gn` (rename current branch) and `gp` (`git push -u origin HEAD`), both confirmed before running |
| `update_command`, `branchup_command` | Shell commands run with `gs` / `gb`; `{base}` and `{branch}` expand before running |

All git command keys start with `g` (like `gc` for commit). Press `g` to open the menu, then the second key. `gB` opens a list of local branches to pick the base for this session; the header and `gs`/`gb` update immediately. `gn` prompts for a new name and renames the current local branch. `gl` runs `git pull`, `gp` runs `git push -u origin HEAD`, and `gP` runs `git push -u origin HEAD --force-with-lease`. All of them ask for confirmation first. `gP` uses a red warning because it can rewrite remote history. Every git command shows a loading overlay while it runs, then the command output. `gp` and `gP` refuse to run on a detached HEAD.

`U` runs `update_command` and `B` prompts for a branch name then runs `branchup_command`. Both run through `$SHELL -ic` (falling back to `/bin/sh`), and output appears in a dismissible overlay before the view refreshes. `{update_script}` and `{branchup_script}` expand to bundled POSIX-sh scripts in `scripts/`, which diffnote writes to `$XDG_DATA_HOME/diffnote/scripts/` on first use. Replace those tokens with any command you like — including shell functions from your own `.zshrc`.

The bundled scripts stash uncommitted changes, pull the base branch, and rebase/create a branch. They mutate the worktree; review `scripts/git_update.sh` and `scripts/branchup.sh` before using them. If the base branch does not exist locally, the header says so.

Unknown keys are ignored. Duplicate key bindings produce a warning in the status line.

## Line selection and range comments

`V` starts visual line selection and jumps to the nearest `+`/`-` line, so a single `V` already selects a real change. `j`/`k` extend it, `A` stages just the selected lines via `git apply --cached --recount`, and `c` opens a comment covering the whole range. Range comments show as `start-end` in the notes panel and include the selected code in the payload sent to your agent. `Esc` cancels.

## Bottom panel

The bottom row is split in two: comments take 70% on the left, the stash list 30% on the right (`Stash (n)` shows how many you have). `p` focuses the comments panel; `gz` asks for a title and stashes the working tree including untracked files; `gZ` opens a picker listing every stash so you choose which one to pop.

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
