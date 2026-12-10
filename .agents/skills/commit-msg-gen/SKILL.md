---
name: commit-msg-gen
description: Write conventional commit messages for diffnote's staged diff. Three depth options separated by ---, prompt on stdin.
---

# Commit message generation for diffnote

diffnote runs your command with `sh -c`, writes the prompt to **stdin**, and reads
**stdout**. That contract is the whole interface. Anything printed that is not a
commit message becomes a candidate and corrupts the picker.

## Wire it up

In `config.toml`:

```toml
generate_harness = "pi"            # pi (default) or claude
generate_command = ''              # empty = use the harness above
```

Any CLI works if it reads a prompt from stdin and prints to stdout:

```toml
generate_command = 'my-agent --stdin --print'
```

Recommended commands, both measured on a warm machine:

- `pi -p --no-tools --thinking off --model deepseek/deepseek-v4-flash` — about 3.8s
- `claude -p --model haiku` — needs `claude` logged in via `/login`

A cold agent start is 3-4s no matter how small the prompt. Do not chase prompt
trimming for speed; pin a fast model instead.

## Output contract

Print **three options describing the same change at increasing depth**, separated
by a line containing only `---`:

```
feat(history): list changed files per commit
---
feat(history): list changed files per commit

The history overlay now shows the files each commit touched instead of one
flat scroll, so a multi-file commit has a visible boundary.
---
feat(history): list changed files per commit

- git: commit_files reads --numstat, commit_file_diff diffs one path
- ui: three bordered sections, commits and files on top, diff below
- key hints read from config instead of hardcoded literals
```

- Option 1: subject line only.
- Option 2: subject, blank line, one or two sentences of body.
- Option 3: subject, blank line, body with 2-4 bullet points.

No numbering, no labels, no code fences, no preamble, no closing notes. Diffnote
splits on `---` and drops anything past the third option.

A single-line-per-message answer is still accepted as a fallback, but it collapses
the three depths into three unrelated subjects. Do not choose that format.

## Message rules

- Conventional Commits: `type(scope): subject`
- Types: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`, `perf`, `ci`, `build`
- Imperative mood, lowercase after the colon, no trailing period, subject max 72 chars
- Match the scope names and tone of the last ten subjects — diffnote's own history
  uses `feat(diffnote):`, `fix(diffnote):`, and bare `refactor:`

## Hard rule: no quotes

Never emit `"`, `'`, or a backtick.

diffnote passes the message to `git commit -m` as an argv entry, not through a
shell, so quoting will not break the commit here. Emit none anyway: the same text
gets copied into `git commit -m "..."` by hand, and a quote there is a shell parse
error. Write the phrase bare instead.

```
wrong: fix(proc): show "command not found" when yarn is missing
right: fix(proc): show command not found when yarn is missing
```

## What diffnote sends

- The staged diff only. Nothing staged = generation refuses, no worktree fallback.
- The last ten commit subjects, for tone and scope naming.
- The diff is capped at 8000 characters.

## Speed and consistency

- Pinning `--model` is what makes output consistent. Unpinned, the harness picks
  whatever model is default and the format drifts.
- `--thinking off` removes reasoning tokens you do not need for a 72-char subject.
- Do not add `-ne` / `--no-extensions` to strip startup: providers registered by
  extensions disappear, and `--model` starts failing as ambiguous across providers.
