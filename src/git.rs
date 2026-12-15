use anyhow::{Result, anyhow};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Section {
    Staged,
    Unstaged,
    Unmerged,
    Untracked,
    Review,
}

impl Section {
    pub fn tag(self) -> &'static str {
        match self {
            Section::Staged => "staged",
            Section::Unstaged => "unstaged",
            Section::Unmerged => "unmerged",
            Section::Untracked => "untracked",
            Section::Review => "review",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Staged => "Staged",
            Section::Unstaged => "Unstaged",
            Section::Unmerged => "Conflicts",
            Section::Untracked => "Untracked",
            Section::Review => "Review",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: String,
    pub section: Section,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub files: Vec<FileEntry>,
    pub head: String,
}

pub fn install_tool_path() {
    let current = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").ok();
    let next = augment_path(home.as_deref().map(Path::new), &current);
    if next != current {
        unsafe { std::env::set_var("PATH", next) };
    }
}

fn augment_path(home: Option<&Path>, current: &str) -> String {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home {
        let mut managers = versioned_bins(&home.join(".nvm/versions/node"), &["bin"]);
        managers.extend(versioned_bins(
            &home.join(".local/share/fnm/node-versions"),
            &["installation", "bin"],
        ));
        if !managers.iter().any(|dir| contains_path(current, dir)) {
            dirs.extend(managers);
        }
        for extra in [
            "Library/pnpm",
            ".local/share/pnpm",
            ".bun/bin",
            ".volta/bin",
            ".yarn/bin",
            ".npm-global/bin",
        ] {
            let dir = home.join(extra);
            if dir.is_dir() {
                dirs.push(dir);
            }
        }
    }
    dirs.retain(|dir| !contains_path(current, dir));
    if dirs.is_empty() {
        return current.to_string();
    }
    let extra = dirs
        .iter()
        .map(|dir| dir.display().to_string())
        .collect::<Vec<_>>()
        .join(":");
    format!("{}:{}", extra, current)
}

fn versioned_bins(root: &Path, tail: &[&str]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<(Vec<u32>, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let key = version_key(&entry.file_name().to_string_lossy());
            let mut bin = entry.path();
            for part in tail {
                bin = bin.join(part);
            }
            bin.is_dir().then_some((key, bin))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.reverse();
    found.into_iter().map(|(_, bin)| bin).collect()
}

fn version_key(name: &str) -> Vec<u32> {
    name.trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

fn contains_path(current: &str, dir: &Path) -> bool {
    current.split(':').any(|entry| Path::new(entry) == dir)
}

fn run(repo: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).current_dir(repo).output()?;
    if !output.status.success() {
        return Err(anyhow!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn root_in(repo: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(
        run(repo, &["rev-parse", "--show-toplevel"])?
            .trim()
            .to_string(),
    ))
}

pub fn status_lines(repo: &Path) -> Vec<String> {
    run(repo, &["status", "--porcelain=v1", "-uall"])
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

pub fn snapshot(repo: &Path) -> Result<Snapshot> {
    let mut files = Vec::new();
    for line in status_lines(repo) {
        if line.len() < 4 {
            continue;
        }
        let status = line[..2].to_string();
        let raw_path = &line[3..];
        let path = if let Some((_, renamed)) = raw_path.split_once(" -> ") {
            renamed.trim_matches('"').to_string()
        } else {
            raw_path.trim_matches('"').to_string()
        };
        if status == "??" {
            files.push(FileEntry {
                path,
                section: Section::Untracked,
                status,
            });
            continue;
        }
        if is_unmerged(&status) {
            files.push(FileEntry {
                path,
                section: Section::Unmerged,
                status,
            });
            continue;
        }
        let bytes = status.as_bytes();
        let x = bytes[0] as char;
        let y = bytes[1] as char;
        if x != ' ' && x != '?' {
            files.push(FileEntry {
                path: path.clone(),
                section: Section::Staged,
                status: status.clone(),
            });
        }
        if y != ' ' && y != '?' {
            files.push(FileEntry {
                path,
                section: Section::Unstaged,
                status,
            });
        }
    }
    files.sort_by(|a, b| {
        (a.section as usize, a.path.as_str()).cmp(&(b.section as usize, b.path.as_str()))
    });
    Ok(Snapshot {
        files,
        head: head_short(repo),
    })
}

pub fn merge_base(repo: &Path, base: &str) -> Result<String> {
    let sha = run(repo, &["merge-base", base, "HEAD"])?;
    let sha = sha.trim().to_string();
    if sha.is_empty() {
        return Err(anyhow!("no merge base with {}", base));
    }
    Ok(sha)
}

fn head_short(repo: &Path) -> String {
    run(repo, &["rev-parse", "--short", "HEAD"])
        .unwrap_or_else(|_| "no-head".to_string())
        .trim()
        .to_string()
}

pub fn snapshot_branch(repo: &Path, base: &str) -> Result<Snapshot> {
    let raw = run(
        repo,
        &["diff", "--name-status", "--no-ext-diff", base.as_ref()],
    )?;
    let mut files = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split('\t');
        let Some(code) = parts.next() else {
            continue;
        };
        let mut path = String::new();
        for part in parts {
            path = part.trim_matches('"').to_string();
        }
        if path.is_empty() {
            continue;
        }
        files.push(FileEntry {
            path,
            section: Section::Review,
            status: code.chars().next().unwrap_or('M').to_string(),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Snapshot {
        files,
        head: head_short(repo),
    })
}

pub fn content_hash(repo: &Path, path: &str, section: Section) -> String {
    let text = match section {
        Section::Staged => {
            let spec = format!(":{}", path);
            run(repo, &["show", spec.as_str()]).unwrap_or_default()
        }
        _ => std::fs::read_to_string(repo.join(path)).unwrap_or_default(),
    };
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub fn tree_token(repo: &Path) -> String {
    let mut hasher = DefaultHasher::new();
    for line in status_lines(repo) {
        line.hash(&mut hasher);
        if line.len() >= 4 {
            let path = line[3..]
                .split_once(" -> ")
                .map(|(_, p)| p)
                .unwrap_or(&line[3..]);
            if let Ok(bytes) = std::fs::read(repo.join(path.trim_matches('"'))) {
                bytes.hash(&mut hasher);
            }
        }
    }
    format!("{:016x}", hasher.finish())
}

fn is_unmerged(status: &str) -> bool {
    status.len() == 2 && (status.contains('U') || status == "AA" || status == "DD")
}

pub fn conflict_label(status: &str) -> &'static str {
    match status {
        "UU" => "both modified",
        "AA" => "both added",
        "DD" => "both deleted",
        "AU" => "added by us",
        "UA" => "added by them",
        "DU" => "deleted by us",
        "UD" => "deleted by them",
        _ => "unmerged",
    }
}

pub fn conflict_count(repo: &Path) -> usize {
    status_lines(repo)
        .iter()
        .filter(|line| line.len() >= 2 && is_unmerged(&line[..2]))
        .count()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Op {
    pub fn label(self, repo: &Path) -> String {
        match self {
            Op::Merge => "MERGING".to_string(),
            Op::Rebase => {
                let Some(path) = git_path(repo, "rebase-merge") else {
                    return "REBASING".to_string();
                };
                let step = std::fs::read_to_string(path.join("msgnum")).unwrap_or_default();
                let end = std::fs::read_to_string(path.join("end")).unwrap_or_default();
                let (step, end) = (step.trim(), end.trim());
                if step.is_empty() || end.is_empty() {
                    "REBASING".to_string()
                } else {
                    format!("REBASING {}/{}", step, end)
                }
            }
            Op::CherryPick => "CHERRY-PICKING".to_string(),
            Op::Revert => "REVERTING".to_string(),
        }
    }
}

fn git_path(repo: &Path, name: &str) -> Option<PathBuf> {
    let raw = run(repo, &["rev-parse", "--git-path", name]).ok()?;
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        repo.join(path)
    })
}

fn present(repo: &Path, name: &str) -> bool {
    git_path(repo, name).is_some_and(|path| path.exists())
}

pub fn current_op(repo: &Path) -> Option<Op> {
    if present(repo, "MERGE_HEAD") {
        return Some(Op::Merge);
    }
    if present(repo, "rebase-merge") || present(repo, "rebase-apply") {
        return Some(Op::Rebase);
    }
    if present(repo, "CHERRY_PICK_HEAD") {
        return Some(Op::CherryPick);
    }
    if present(repo, "REVERT_HEAD") {
        return Some(Op::Revert);
    }
    None
}

pub fn stage_file(repo: &Path, path: &str) -> Result<()> {
    run(repo, &["add", "--", path]).map(|_| ())
}

pub fn unstage_file(repo: &Path, path: &str) -> Result<()> {
    run(repo, &["restore", "--staged", "--", path]).map(|_| ())
}

pub fn discard_file(repo: &Path, path: &str, untracked: bool) -> Result<()> {
    if untracked {
        run(repo, &["clean", "-fd", "--", path]).map(|_| ())
    } else {
        run(repo, &["restore", "--", path]).map(|_| ())
    }
}

pub fn stage_patch(repo: &Path, patch: &str, recount: bool) -> Result<()> {
    let mut args = vec!["apply", "--cached"];
    if recount {
        args.push("--recount");
    }
    args.push("-");
    let mut child = Command::new("git")
        .args(&args)
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(patch.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(anyhow!(
            "git apply --cached failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

pub fn stage_hunk(repo: &Path, patch: &str) -> Result<()> {
    stage_patch(repo, patch, false)
}

pub fn stage_all(repo: &Path) -> Result<()> {
    run(repo, &["add", "-A"]).map(|_| ())
}

pub fn unstage_all(repo: &Path) -> Result<()> {
    match run(repo, &["rev-parse", "--verify", "HEAD"]) {
        Ok(_) => run(repo, &["reset", "HEAD", "--"]).map(|_| ()),
        Err(_) => run(repo, &["rm", "-r", "--cached", "."]).map(|_| ()),
    }
}

#[derive(Clone, Debug)]
pub struct CommitEntry {
    pub sha: String,
    pub subject: String,
    pub author: String,
    pub date: String,
}

#[derive(Clone, Debug, Default)]
pub struct BranchState {
    pub current: String,
    pub base: String,
    pub base_exists: bool,
    pub ahead: usize,
    pub behind: usize,
    pub updated: bool,
}

pub fn list_branches(repo: &Path) -> Result<Vec<String>> {
    let text = run(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname:short)",
            "--sort=refname",
            "refs/heads/",
        ],
    )?;
    Ok(text
        .lines()
        .map(str::to_string)
        .filter(|name| !name.is_empty())
        .collect())
}

pub fn rename_branch(repo: &Path, name: &str) -> Result<String> {
    run(repo, &["branch", "-m", name])
}

pub fn all_changes_diff(repo: &Path) -> Result<String> {
    let tracked = run(repo, &["diff", "HEAD", "--no-color", "--no-ext-diff"])?;
    let status = run(repo, &["status", "--porcelain"])?;
    let untracked: Vec<String> = status
        .lines()
        .filter(|line| line.starts_with("?? "))
        .map(|line| format!("new file: {}", line[3..].trim()))
        .collect();
    Ok(format!("{}{}", tracked, untracked.join("\n")))
}

pub fn is_valid_branch_name(name: &str) -> bool {
    if name.is_empty() || name.chars().count() > 60 {
        return false;
    }
    if name
        .chars()
        .any(|c| c.is_control() || " ~^:?*[\\".contains(c))
    {
        return false;
    }
    if name.contains("..") || name.contains("//") || name.contains("@{") {
        return false;
    }
    if name.starts_with('-') || name.starts_with('.') || name.starts_with('/') {
        return false;
    }
    if name.ends_with('.') || name.ends_with('/') || name.ends_with(".lock") {
        return false;
    }
    true
}

fn looks_like_branch(token: &str) -> bool {
    let Some((kind, _)) = token.split_once('/') else {
        return false;
    };
    COMMIT_TYPES.contains(&kind)
}

pub fn parse_branch_candidates(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        let cleaned = clean_line(line);
        for part in cleaned.split(',') {
            let token = part
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(['`', '"', '\'', ':', '.', ',', ';']);
            if looks_like_branch(token)
                && is_valid_branch_name(token)
                && !names.iter().any(|name| name == token)
            {
                names.push(token.to_string());
            }
        }
    }
    names.into_iter().take(3).collect()
}

pub fn pull_branch(repo: &Path) -> Result<String> {
    let output = no_prompt(Command::new("git"))
        .args(["pull"])
        .current_dir(repo)
        .output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(anyhow!("{}", text.trim()));
    }
    Ok(text)
}

pub fn push_branch(repo: &Path, force_with_lease: bool) -> Result<String> {
    let branch = current_branch(repo)?;
    let mut args = vec!["push", "-u", "origin", branch.as_str()];
    if force_with_lease {
        args.push("--force-with-lease");
    }
    let output = no_prompt(Command::new("git"))
        .args(&args)
        .current_dir(repo)
        .output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(anyhow!("{}", text.trim()));
    }
    Ok(text)
}

pub fn current_branch(repo: &Path) -> Result<String> {
    let name = run(repo, &["symbolic-ref", "-q", "--short", "HEAD"])?;
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(anyhow!("HEAD is detached, checkout a branch first"));
    }
    Ok(name)
}

pub fn is_detached(repo: &Path) -> bool {
    run(repo, &["symbolic-ref", "-q", "--short", "HEAD"]).is_err()
}

pub fn branch_state(repo: &Path, base: &str) -> BranchState {
    let current = run(repo, &["symbolic-ref", "--short", "HEAD"])
        .unwrap_or_default()
        .trim()
        .to_string();
    let mut state = BranchState {
        current,
        base: base.to_string(),
        ..Default::default()
    };
    let base_ref = format!("refs/heads/{}", base);
    if run(repo, &["show-ref", "--verify", "--quiet", &base_ref]).is_err() {
        return state;
    }
    state.base_exists = true;
    let Ok(count) = run(
        repo,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{}...HEAD", base),
        ],
    ) else {
        return state;
    };
    let parts: Vec<&str> = count.split_whitespace().collect();
    if parts.len() >= 2 {
        state.behind = parts[0].parse().unwrap_or(0);
        state.ahead = parts[1].parse().unwrap_or(0);
    }
    state.updated = state.behind == 0;
    state
}

fn no_prompt(cmd: Command) -> Command {
    let mut cmd = cmd;
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "/usr/bin/true")
        .env("GIT_EDITOR", "true")
        .env("GIT_PAGER", "cat")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    cmd
}

pub fn log(repo: &Path, limit: usize) -> Result<Vec<CommitEntry>> {
    let text = run(
        repo,
        &[
            "log",
            &format!("-{}", limit),
            "--format=%h%x1f%s%x1f%an%x1f%ad",
            "--date=short",
        ],
    )?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\x1f').collect();
            if fields.len() < 4 {
                return None;
            }
            Some(CommitEntry {
                sha: fields[0].to_string(),
                subject: fields[1].to_string(),
                author: fields[2].to_string(),
                date: fields[3].to_string(),
            })
        })
        .collect())
}

pub fn ensure_excluded(repo: &Path) {
    let Ok(output) = Command::new("git")
        .args(["rev-parse", "--git-path", "info/exclude"])
        .current_dir(repo)
        .output()
    else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return;
    }
    let path = if Path::new(&raw).is_absolute() {
        std::path::PathBuf::from(raw)
    } else {
        repo.join(raw)
    };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if text.lines().any(|line| line.trim() == ".diffnote/") {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut next = text;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str("\n# diffnote local state\n.diffnote/\n");
    let _ = std::fs::write(path, next);
}

pub fn worktree_line(repo: &Path, path: &str, index_line: usize) -> usize {
    let Ok(raw) = run(repo, &["diff", "--no-ext-diff", "--unified=0", "--", path]) else {
        return index_line;
    };
    let mut offset: isize = 0;
    for line in raw.lines() {
        let Some(header) = line.strip_prefix("@@") else {
            continue;
        };
        let tokens: Vec<&str> = header.split_whitespace().collect();
        let Some(old) = tokens.first() else { continue };
        let Some(new) = tokens.get(1) else { continue };
        let old_start = old
            .trim_start_matches('-')
            .split(',')
            .next()
            .and_then(|value| value.parse::<usize>().ok());
        let old_count = old
            .trim_start_matches('-')
            .split(',')
            .nth(1)
            .and_then(|value| value.parse::<isize>().ok())
            .unwrap_or(1);
        let new_count = new
            .trim_start_matches('+')
            .split(',')
            .nth(1)
            .and_then(|value| value.parse::<isize>().ok())
            .unwrap_or(1);
        let Some(start) = old_start else { continue };
        let applies = if old_count == 0 {
            start < index_line
        } else {
            start + old_count.max(0) as usize <= index_line
        };
        if applies {
            offset += new_count - old_count;
        }
    }
    ((index_line as isize) + offset).max(1) as usize
}

#[derive(Clone, Debug)]
pub struct CommitFile {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

pub fn commit_files(repo: &Path, sha: &str) -> Result<Vec<CommitFile>> {
    let text = run(
        repo,
        &[
            "show",
            "--numstat",
            "--no-renames",
            "--format=",
            "--no-ext-diff",
            sha,
        ],
    )?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let added = fields.next()?;
            let removed = fields.next()?;
            let path = fields.next()?;
            if path.is_empty() {
                return None;
            }
            Some(CommitFile {
                path: path.to_string(),
                added: added.parse().unwrap_or(0),
                removed: removed.parse().unwrap_or(0),
            })
        })
        .collect())
}

pub fn commit_file_diff(repo: &Path, sha: &str, path: &str) -> Result<String> {
    run(
        repo,
        &[
            "show",
            "--format=",
            "--no-ext-diff",
            "--unified=3",
            sha,
            "--",
            path,
        ],
    )
}

#[derive(Clone, Debug)]
pub struct Blame {
    pub sha: String,
    pub short: String,
    pub author: String,
    pub age: String,
}

fn age_label(time: u64) -> String {
    if time == 0 {
        return String::new();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or(time);
    let days = now.saturating_sub(time) / 86_400;
    match days {
        0 => "today".to_string(),
        1..=30 => format!("{}d", days),
        31..=364 => format!("{}mo", days / 30),
        _ => format!("{}y", days / 365),
    }
}

pub fn blame_line(repo: &Path, path: &str, line: usize) -> Option<Blame> {
    let range = format!("{},{}", line, line);
    let raw = run(repo, &["blame", "--porcelain", "-L", &range, "--", path]).ok()?;
    let sha = raw.lines().next()?.split_whitespace().next()?.to_string();
    if sha.len() < 7 || sha.bytes().all(|byte| byte == b'0') {
        return None;
    }
    let mut author = String::new();
    let mut time = 0u64;
    for row in raw.lines().skip(1) {
        if row.starts_with('\t') {
            break;
        }
        if let Some(value) = row.strip_prefix("author ") {
            author = value.to_string();
        } else if let Some(value) = row.strip_prefix("author-time ") {
            time = value.trim().parse().unwrap_or(0);
        }
    }
    Some(Blame {
        short: sha.chars().take(7).collect(),
        sha,
        author,
        age: age_label(time),
    })
}

pub fn commit_summary(repo: &Path, sha: &str) -> Result<String> {
    run(
        repo,
        &[
            "show",
            "--stat",
            "--date=short",
            "--no-ext-diff",
            "--format=commit %h%nAuthor: %an <%ae>%nDate:   %ad%n%n    %s%n%n%b",
            sha,
        ],
    )
}

pub fn diff_between(repo: &Path, base: &str, staged: bool) -> Result<String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo)
        .arg("diff")
        .arg("--no-ext-diff")
        .arg("--unified=3");
    if staged {
        command.arg("--cached");
    }
    if !base.is_empty() {
        command.arg(base);
    }
    let output = no_prompt(command).output()?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn diff_text(
    repo: &Path,
    path: &str,
    section: Section,
    context: usize,
    base: &str,
) -> Result<String> {
    if section == Section::Untracked {
        let content = std::fs::read_to_string(repo.join(path)).unwrap_or_default();
        let count = content.lines().count().max(1);
        let mut patch = format!(
            "diff --git a/{p} b/{p}\nnew file mode 100644\n--- /dev/null\n+++ b/{p}\n@@ -0,0 +1,{n} @@\n",
            p = path,
            n = count
        );
        for line in content.lines() {
            patch.push('+');
            patch.push_str(line);
            patch.push('\n');
        }
        return Ok(patch);
    }
    if section == Section::Unmerged {
        // shortcut: whole conflict file as a context-only patch, no vs-ours/theirs view.
        // Upgrade to a combined-diff parser if side-by-side comparison is needed.
        let content = std::fs::read_to_string(repo.join(path)).ok();
        let lines: Vec<&str> = content
            .as_deref()
            .unwrap_or("(not in working tree)")
            .lines()
            .collect();
        let count = lines.len().max(1);
        let mut patch = format!(
            "diff --git a/{p} b/{p}\n--- a/{p}\n+++ b/{p}\n@@ -1,{n} +1,{n} @@\n",
            p = path,
            n = count
        );
        for line in lines {
            patch.push(' ');
            patch.push_str(line);
            patch.push('\n');
        }
        return Ok(patch);
    }
    let mut args: Vec<String> = vec!["diff".to_string()];
    match section {
        Section::Staged => args.push("--cached".to_string()),
        Section::Review => args.push(base.to_string()),
        _ => {}
    }
    args.push("--no-ext-diff".to_string());
    args.push(format!("--unified={}", context));
    args.push("--".to_string());
    args.push(path.to_string());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run(repo, &refs)
}

pub fn stash_list(repo: &Path) -> Vec<(String, String)> {
    let Ok(text) = run(repo, &["stash", "list", "--format=%gd%x1f%gs"]) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(2, '\u{1f}');
            let reference = parts.next()?.trim().to_string();
            let message = parts.next().unwrap_or("").trim().to_string();
            Some((reference, message))
        })
        .collect()
}

pub fn stash_push(repo: &Path, title: &str) -> Result<String> {
    let message = if title.trim().is_empty() {
        "diffnote stash".to_string()
    } else {
        title.trim().to_string()
    };
    run(repo, &["stash", "push", "-u", "-m", &message])
}

pub fn stash_pop(repo: &Path, reference: &str) -> Result<String> {
    run(repo, &["stash", "pop", reference])
}

pub fn backup_file(repo: &Path, path: &str) -> Result<String> {
    let source = repo.join(path);
    let dir = repo.join(".diffnote/undo");
    std::fs::create_dir_all(&dir)?;
    ensure_excluded(repo);
    let name = path.replace('/', "_");
    let target = dir.join(name);
    std::fs::copy(&source, &target)?;
    Ok(target.display().to_string())
}

pub fn restore_backup(repo: &Path, backup: &str, path: &str) -> Result<()> {
    let target = repo.join(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(backup, &target)?;
    Ok(())
}

pub fn worktree_list(repo: &Path) -> Vec<(String, String)> {
    let Ok(text) = run(repo, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut current: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                items.push(entry);
            }
            current = Some((rest.trim().to_string(), "detached".to_string()));
        } else if let Some(rest) = line.strip_prefix("branch ")
            && let Some(entry) = current.as_mut()
        {
            entry.1 = rest.trim().trim_start_matches("refs/heads/").to_string();
        }
    }
    if let Some(entry) = current.take() {
        items.push(entry);
    }
    items
}

pub fn commit(repo: &Path, message: &str) -> Result<String> {
    run(repo, &["commit", "-m", message])
}

pub fn staged_diff(repo: &Path) -> Result<String> {
    run(repo, &["diff", "--cached", "--no-color", "--no-ext-diff"])
}

pub fn recent_subjects(repo: &Path, limit: usize) -> Result<String> {
    run(repo, &["log", &format!("-{}", limit), "--format=%s"])
}

pub fn generate(repo: &Path, command: &str, prompt: &str) -> Result<String> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(prompt.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        return Err(anyhow!(
            "{}",
            if message.is_empty() {
                "generate_command failed"
            } else {
                message
            }
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn clean_line(line: &str) -> String {
    line.trim()
        .trim_start_matches(['-', '*', '>'])
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')' || c == ':')
        .trim()
        .trim_matches(['"', '\'', '`'])
        .to_string()
}

const META_PREFIXES: [&str; 6] = [
    "Skipped:", "Risk:", "Note:", "Notes:", "Caveat:", "Warning:",
];

fn clean_block(block: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    for (index, line) in block.lines().enumerate() {
        let trimmed = line.trim();
        if index > 0
            && META_PREFIXES
                .iter()
                .any(|prefix| trimmed.starts_with(prefix))
        {
            break;
        }
        if index == 0 {
            let first = clean_line(line);
            if first.is_empty() {
                return String::new();
            }
            kept.push(first);
        } else {
            kept.push(line.trim_end().to_string());
        }
    }
    if let Some(last) = kept.iter().rposition(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("- ") || trimmed.starts_with("* ")
    }) {
        kept.truncate(last + 1);
    }
    kept.join("\n").trim().to_string()
}

const COMMIT_TYPES: [&str; 10] = [
    "feat", "fix", "docs", "style", "refactor", "test", "chore", "perf", "ci", "build",
];

fn is_conventional_subject(line: &str) -> bool {
    let Some((head, subject)) = line.split_once(':') else {
        return false;
    };
    if subject.trim().is_empty() || line.chars().count() > 72 {
        return false;
    }
    let kind = head.split('(').next().unwrap_or(head).trim_end_matches('!');
    COMMIT_TYPES.contains(&kind) && !head.contains(' ')
}

fn labelled_value<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let head = line.get(..label.len())?;
    if head.eq_ignore_ascii_case(label) {
        let rest = line[label.len()..].trim();
        if rest.is_empty() { None } else { Some(rest) }
    } else {
        None
    }
}

fn compose_labelled(text: &str) -> Vec<String> {
    let mut subject = String::new();

    let mut bullets: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = labelled_value(line, "SUBJECT:") {
            if subject.is_empty() {
                subject = clean_line(rest);
            }
        } else if let Some(rest) = labelled_value(line, "BULLET:") {
            let item = rest.trim_start_matches(['-', '*', ' ']).trim().to_string();
            if !item.is_empty() && !bullets.contains(&item) {
                bullets.push(item);
            }
        }
    }
    if !is_conventional_subject(&subject) {
        return Vec::new();
    }

    let mut out = vec![subject.clone()];
    if bullets.len() >= 2 {
        out.push(format!("{}\n\n{}", subject, bullet_list(&bullets, 4)));
    }
    if bullets.len() > 4 {
        out.push(format!("{}\n\n{}", subject, bullet_list(&bullets, 10)));
    }
    out
}

fn bullet_list(bullets: &[String], limit: usize) -> String {
    bullets
        .iter()
        .take(limit)
        .map(|item| format!("- {}", item))
        .collect::<Vec<String>>()
        .join("\n")
}

pub fn parse_candidates(text: &str) -> Vec<String> {
    let composed = compose_labelled(text);
    if !composed.is_empty() {
        return composed;
    }
    let mut blocks: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim() == "---" {
            blocks.push(current.join("\n"));
            current.clear();
        } else {
            current.push(line);
        }
    }
    blocks.push(current.join("\n"));
    let mut unique: Vec<String> = Vec::new();
    for block in blocks.iter().map(|block| clean_block(block)) {
        let conventional = block.lines().next().is_some_and(is_conventional_subject);
        if conventional && !unique.contains(&block) {
            unique.push(block);
        }
    }
    if unique.len() > 1 {
        return unique.into_iter().take(3).collect();
    }
    if unique.first().is_some_and(|single| single.contains("\n\n")) {
        return unique;
    }
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines().map(clean_line).filter(|line| !line.is_empty()) {
        if is_conventional_subject(&line) && !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines.into_iter().take(3).collect()
}

#[cfg(test)]
mod tests {
    use super::{
        Op, Section, age_label, augment_path, blame_line, commit_file_diff, commit_files,
        commit_summary, conflict_count, current_op, diff_text, discard_file, is_valid_branch_name,
        merge_base, parse_branch_candidates, parse_candidates, push_branch, run, snapshot,
        snapshot_branch, stage_patch, worktree_line,
    };

    #[test]
    fn branch_candidates_reject_invalid_refs() {
        let text = "1. feat/branch-names\nfix nav\n../x\nfeat/branch-names\n";
        assert_eq!(
            parse_branch_candidates(text),
            vec!["feat/branch-names".to_string()]
        );
        assert!(is_valid_branch_name("feat/branch-names"));
        assert!(!is_valid_branch_name("feat x"));
        assert!(!is_valid_branch_name("../x"));
        assert!(!is_valid_branch_name("main.lock"));
        assert!(!is_valid_branch_name("-x"));
        assert!(!is_valid_branch_name("a..b"));
    }
    use std::path::Path;
    use std::process::Command;

    #[test]
    fn discard_file_restores_tracked_and_removes_untracked() {
        let repo = scratch("discard");
        run(&repo, &["reset", "-q", "--hard"]).unwrap();
        std::fs::write(repo.join("a.txt"), "rewritten\n").unwrap();
        std::fs::write(repo.join("fresh.txt"), "new\n").unwrap();
        discard_file(&repo, "a.txt", false).unwrap();
        discard_file(&repo, "fresh.txt", true).unwrap();
        let restored = std::fs::read_to_string(repo.join("a.txt")).unwrap();
        assert_ne!(restored, "rewritten\n");
        assert!(!repo.join("fresh.txt").exists());
        assert!(snapshot(&repo).unwrap().files.is_empty());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn branch_scope_lists_and_diffs_against_the_base() {
        let repo = scratch("branch-scope");
        run(&repo, &["reset", "-q", "--hard"]).unwrap();
        let base = run(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        run(&repo, &["checkout", "-q", "-b", "feature"]).unwrap();
        std::fs::write(repo.join("b.txt"), "second\n").unwrap();
        run(&repo, &["add", "."]).unwrap();
        run(&repo, &["commit", "-qm", "feature work"]).unwrap();
        std::fs::write(repo.join("a.txt"), "changed\n").unwrap();
        let snapshot = snapshot_branch(&repo, &base).unwrap();
        let paths: Vec<&str> = snapshot
            .files
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(paths.contains(&"b.txt"));
        assert!(paths.contains(&"a.txt"));
        assert!(
            snapshot
                .files
                .iter()
                .all(|entry| entry.section == Section::Review)
        );
        let patch = diff_text(&repo, "b.txt", Section::Review, 3, &base).unwrap();
        assert!(patch.contains("+second"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn merge_base_ignores_work_that_landed_on_the_base_after_the_fork() {
        let repo = scratch("merge-base");
        run(&repo, &["reset", "-q", "--hard"]).unwrap();
        let base = run(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        let fork = run(&repo, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        run(&repo, &["checkout", "-q", "-b", "feature"]).unwrap();
        std::fs::write(repo.join("b.txt"), "mine\n").unwrap();
        run(&repo, &["add", "."]).unwrap();
        run(&repo, &["commit", "-qm", "mine"]).unwrap();
        run(&repo, &["checkout", "-q", &base]).unwrap();
        std::fs::write(repo.join("c.txt"), "theirs\n").unwrap();
        run(&repo, &["add", "."]).unwrap();
        run(&repo, &["commit", "-qm", "theirs"]).unwrap();
        run(&repo, &["checkout", "-q", "feature"]).unwrap();

        let merge = merge_base(&repo, &base).unwrap();
        assert_eq!(merge, fork);
        let vs_merge = snapshot_branch(&repo, &merge).unwrap();
        let mine: Vec<&str> = vs_merge
            .files
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(mine.contains(&"b.txt"));
        assert!(!mine.contains(&"c.txt"));
        let vs_tip = snapshot_branch(&repo, &base).unwrap();
        let theirs: Vec<&str> = vs_tip
            .files
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(theirs.contains(&"c.txt"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn push_uses_the_branch_name_not_head() {
        let repo = scratch("push");
        let remote = repo.join("remote.git");
        std::fs::create_dir_all(&remote).unwrap();
        run(&remote, &["init", "-q", "--bare"]).unwrap();
        run(
            &repo,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        )
        .unwrap();
        let branch = run(&repo, &["symbolic-ref", "--short", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        push_branch(&repo, false).unwrap();
        let listed = run(
            &remote,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        )
        .unwrap();
        assert_eq!(listed.trim(), branch);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn push_refuses_a_detached_head() {
        let repo = scratch("push-detached");
        let sha = run(&repo, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        run(&repo, &["checkout", "-q", &sha]).unwrap();
        assert!(push_branch(&repo, false).is_err());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn age_label_buckets_days() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert_eq!(age_label(0), "");
        assert_eq!(age_label(now), "today");
        assert_eq!(age_label(now - 86_400 * 3), "3d");
        assert_eq!(age_label(now - 86_400 * 70), "2mo");
        assert_eq!(age_label(now - 86_400 * 800), "2y");
    }

    #[test]
    fn blame_line_names_the_commit_that_touched_the_line() {
        let repo = scratch("blame");
        run(&repo, &["reset", "-q", "--hard"]).unwrap();
        let blame = blame_line(&repo, "a.txt", 3).unwrap();
        assert_eq!(blame.author, "t");
        assert_eq!(blame.age, "today");
        assert_eq!(blame.short.len(), 7);
        assert!(blame.sha.starts_with(&blame.short));
        let summary = commit_summary(&repo, &blame.sha).unwrap();
        assert!(summary.contains("init"));
        assert!(summary.contains("a.txt"));
        assert!(blame_line(&repo, "a.txt", 99).is_none());
        std::fs::write(repo.join("a.txt"), "l1\nl2\nfresh\nl4\nl5\nl6\nl7\nl8\n").unwrap();
        assert!(blame_line(&repo, "a.txt", 3).is_none());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn commit_files_and_diff_narrow_to_one_path() {
        let repo = scratch("commit-files");
        run(&repo, &["reset", "-q", "--hard"]).unwrap();
        std::fs::write(repo.join("a.txt"), "l1\nNEW\nl3\nl4\nl5\nl6\nl7\nl8\n").unwrap();
        std::fs::write(repo.join("b.txt"), "fresh\n").unwrap();
        run(&repo, &["add", "."]).unwrap();
        run(&repo, &["commit", "-qm", "touch both"]).unwrap();
        let sha = run(&repo, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        let files = commit_files(&repo, &sha).unwrap();
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert!(paths.contains(&"a.txt"), "{:?}", files);
        assert!(paths.contains(&"b.txt"), "{:?}", files);
        let a = files.iter().find(|file| file.path == "a.txt").unwrap();
        assert_eq!((a.added, a.removed), (1, 1));
        let patch = commit_file_diff(&repo, &sha, "a.txt").unwrap();
        assert!(patch.contains("+NEW"), "{}", patch);
        assert!(!patch.contains("b.txt"), "{}", patch);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn parse_candidates_keeps_three_depths() {
        let text = "feat(a): one\n---\nfeat(a): one\n\nbody line\n---\nfeat(a): one\n\n- bullet\n- bullet\n---\nfourth dropped\n";
        let candidates = parse_candidates(text);
        assert_eq!(candidates.len(), 3, "{:?}", candidates);
        assert_eq!(candidates[0], "feat(a): one");
        assert_eq!(candidates[1], "feat(a): one\n\nbody line");
        assert_eq!(candidates[2], "feat(a): one\n\n- bullet\n- bullet");
        let lines =
            parse_candidates("1. feat: add one\n2) fix: two\n- refactor: three\n4. dropped\n");
        assert_eq!(lines.len(), 3, "{:?}", lines);
        assert_eq!(lines[0], "feat: add one");
        assert_eq!(lines[1], "fix: two");
        assert_eq!(lines[2], "refactor: three");
        let noisy = parse_candidates(
            "feat(a): one\n\n- bullet\n- bullet\n\nI only reviewed part of the diff.\n",
        );
        assert_eq!(noisy.len(), 1, "{:?}", noisy);
        assert_eq!(noisy[0], "feat(a): one\n\n- bullet\n- bullet");
        assert!(parse_candidates("   \n\n").is_empty());
    }

    #[test]
    fn parse_candidates_builds_three_depths_from_labels() {
        let text = "SUBJECT: feat(history): list changed files\nBULLET: one\nBULLET: two\nBULLET: three\nBULLET: four\nBULLET: five\nBULLET: six\n";
        let candidates = parse_candidates(text);
        assert_eq!(candidates.len(), 3, "{:?}", candidates);
        assert_eq!(candidates[0], "feat(history): list changed files");
        assert_eq!(
            candidates[1],
            "feat(history): list changed files\n\n- one\n- two\n- three\n- four"
        );
        assert_eq!(
            candidates[2],
            "feat(history): list changed files\n\n- one\n- two\n- three\n- four\n- five\n- six"
        );
        let short = parse_candidates("SUBJECT: feat(a): one\nBULLET: only\n");
        assert_eq!(short.len(), 1, "{:?}", short);
        assert!(parse_candidates("SUBJECT: not a conventional subject\n").is_empty());
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("dn-map-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "t@t"])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "t"])
            .current_dir(&path)
            .status()
            .unwrap();
        std::fs::write(path.join("a.txt"), "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\n").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-qm", "init"])
            .current_dir(&path)
            .status()
            .unwrap();
        std::fs::write(
            path.join("a.txt"),
            "l1\nNEW-A\nNEW-B\nl2\nl3\nl4\nl5\nl6\nl7\nl8\n",
        )
        .unwrap();
        Command::new("git")
            .args(["add", "a.txt"])
            .current_dir(&path)
            .status()
            .unwrap();
        std::fs::write(
            path.join("a.txt"),
            "l1\nNEW-A\nNEW-B\nl2\nEXTRA\nl3\nl4\nl5\nl6\nl7\nl8\n",
        )
        .unwrap();
        path
    }

    #[test]
    fn maps_staged_line_past_an_insertion() {
        let repo = scratch("map");
        assert_eq!(worktree_line(&repo, "a.txt", 1), 1);
        assert_eq!(worktree_line(&repo, "a.txt", 4), 4);
        assert_eq!(worktree_line(&repo, "a.txt", 5), 6);
        assert_eq!(worktree_line(&repo, "a.txt", 10), 11);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn selection_patch_applies_only_selected_lines() {
        let repo = std::env::temp_dir().join(format!("dn-sel-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@t"],
            vec!["config", "user.name", "t"],
        ] {
            Command::new("git")
                .args(&args)
                .current_dir(&repo)
                .status()
                .unwrap();
        }
        std::fs::write(repo.join("a.txt"), "l1\nl2\nl3\n").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&repo)
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-qm", "init"])
            .current_dir(&repo)
            .status()
            .unwrap();
        std::fs::write(repo.join("a.txt"), "l1\nNEW-A\nNEW-B\nl2\n").unwrap();
        let raw = run(
            &repo,
            &["diff", "--no-ext-diff", "--unified=3", "--", "a.txt"],
        )
        .unwrap();
        let doc = crate::diff::parse(&raw, "a.txt");
        let remove_index = doc
            .lines
            .iter()
            .position(|line| line.kind == crate::diff::LineKind::Remove)
            .unwrap();
        let add_index = doc
            .lines
            .iter()
            .position(|line| line.kind == crate::diff::LineKind::Add)
            .unwrap();
        let patch = crate::diff::patch_for_selection(&doc, remove_index, add_index).unwrap();
        stage_patch(&repo, &patch, true).unwrap();
        let staged = run(&repo, &["show", ":a.txt"]).unwrap();
        assert!(staged.contains("NEW-A"), "{}", staged);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn augment_path_prepends_new_tool_dirs_in_order() {
        let root = std::env::temp_dir().join(format!("dn-path-a-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [
            ".nvm/versions/node/v18.19.0/bin",
            ".nvm/versions/node/v22.14.0/bin",
            ".bun/bin",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let out = augment_path(Some(&root), "/usr/bin");
        let expect = format!(
            "{}:{}:{}:/usr/bin",
            root.join(".nvm/versions/node/v22.14.0/bin").display(),
            root.join(".nvm/versions/node/v18.19.0/bin").display(),
            root.join(".bun/bin").display(),
        );
        assert_eq!(out, expect);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn augment_path_keeps_active_node_version() {
        let root = std::env::temp_dir().join(format!("dn-path-b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in [
            ".nvm/versions/node/v18.19.0/bin",
            ".nvm/versions/node/v22.14.0/bin",
            ".bun/bin",
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let active = root.join(".nvm/versions/node/v18.19.0/bin");
        let current = format!("{}:/usr/bin", active.display());
        let out = augment_path(Some(&root), &current);
        assert!(!out.contains("v22.14.0"));
        assert!(out.starts_with(&root.join(".bun/bin").display().to_string()));
        assert!(out.ends_with(&current));
        let _ = std::fs::remove_dir_all(&root);
    }

    fn scratch_conflict(tag: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("dn-cf-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@t"],
            vec!["config", "user.name", "t"],
        ] {
            Command::new("git")
                .args(&args)
                .current_dir(&path)
                .status()
                .unwrap();
        }
        std::fs::write(path.join("f.txt"), "one\ntwo\nthree\n").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-qm", "base"])
            .current_dir(&path)
            .status()
            .unwrap();
        let base = super::run(&path, &["rev-parse", "--abbrev-ref", "HEAD"])
            .unwrap()
            .trim()
            .to_string();
        Command::new("git")
            .args(["checkout", "-q", "-b", "side"])
            .current_dir(&path)
            .status()
            .unwrap();
        std::fs::write(path.join("f.txt"), "one\nSIDE\nthree\n").unwrap();
        Command::new("git")
            .args(["commit", "-qam", "side"])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["checkout", "-q", &base])
            .current_dir(&path)
            .status()
            .unwrap();
        std::fs::write(path.join("f.txt"), "one\nMAIN\nthree\n").unwrap();
        Command::new("git")
            .args(["commit", "-qam", "main"])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["merge", "side"])
            .current_dir(&path)
            .status()
            .unwrap();
        path
    }

    #[test]
    fn conflict_is_one_unmerged_entry() {
        let repo = scratch_conflict("entry");
        let snap = snapshot(&repo).unwrap();
        let hits: Vec<_> = snap
            .files
            .iter()
            .filter(|entry| entry.path == "f.txt")
            .collect();
        assert_eq!(hits.len(), 1, "{:?}", snap.files);
        assert_eq!(hits[0].section, Section::Unmerged);
        assert_eq!(hits[0].status, "UU");
        assert_eq!(conflict_count(&repo), 1);
        assert_eq!(current_op(&repo), Some(Op::Merge));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn conflict_diff_shows_working_tree_with_markers() {
        let repo = scratch_conflict("diff");
        let raw = diff_text(&repo, "f.txt", Section::Unmerged, 3, "main").unwrap();
        assert!(raw.contains("\n <<<<<<< HEAD"), "{}", raw);
        assert!(raw.contains("\n MAIN"), "{}", raw);
        let mut doc = crate::diff::parse(&raw, "f.txt");
        crate::diff::mark_conflicts(&mut doc);
        assert_eq!(
            doc.lines
                .iter()
                .filter(|line| line.kind == crate::diff::LineKind::Conflict)
                .count(),
            3,
            "{:?}",
            doc.lines
        );
        let main = doc.lines.iter().find(|line| line.text == "MAIN").unwrap();
        assert_eq!(main.new_no, Some(3));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn maps_untracked_path_unchanged() {
        let path = Path::new("/nonexistent");
        assert_eq!(worktree_line(path, "a.txt", 7), 7);
    }
}
