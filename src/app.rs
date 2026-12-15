use crate::comments::{CommentStore, Draft};
use crate::config::Config;
use crate::diff::{DiffDoc, LineKind};
use crate::git::{self, FileEntry, Section, Snapshot};
use crate::highlight::Token;
use crate::session::{SavedDraft, Session};
use crate::transport::{self, Candidate, Target};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    Review,
    Git,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    All,
    Branch,
    SinceSend,
    Round,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::All => "all changes",
            Scope::Branch => "branch vs base",
            Scope::SinceSend => "since your last send",
            Scope::Round => "round",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CommentFilter {
    All,
    Open,
    Sent,
    Resolved,
}

impl CommentFilter {
    pub fn label(self) -> &'static str {
        match self {
            CommentFilter::All => "all",
            CommentFilter::Open => "open",
            CommentFilter::Sent => "sent",
            CommentFilter::Resolved => "resolved",
        }
    }

    pub fn next(self) -> CommentFilter {
        match self {
            CommentFilter::All => CommentFilter::Open,
            CommentFilter::Open => CommentFilter::Sent,
            CommentFilter::Sent => CommentFilter::Resolved,
            CommentFilter::Resolved => CommentFilter::All,
        }
    }

    pub fn matches(self, comment: &crate::comments::Comment) -> bool {
        match self {
            CommentFilter::All => true,
            CommentFilter::Open => !comment.resolved,
            CommentFilter::Sent => comment.sent && !comment.resolved,
            CommentFilter::Resolved => comment.resolved || comment.addressed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Normal,
    PendingG,
    CommentInput,
    CommitInput,
    TargetPicker,
    Help,
    FilePicker,
    Confirm,
    History,
    DiffSearch,
    CommentPanel,
    CommandOutput,
    BasePicker,
    RenameInput,
    Loading,
    StashPicker,
    StashTitle,
    Visual,
    Palette,
    WorktreePicker,
}

type PendingComment = Draft;

pub enum PendingCommand {
    Push { force: bool },
    Pull,
    Rename { name: String },
    StageAll,
    UnstageAll,
    Discard { path: String, untracked: bool },
    Refresh,
    ApplySelection { start: usize, end: usize },
    StashPush { title: String },
    StashPop { reference: String },
}

fn subsequence(query: &str, text: &str) -> bool {
    let mut chars = text.chars();
    query
        .chars()
        .all(|needle| chars.any(|candidate| candidate == needle))
}

pub struct App {
    pub repo: PathBuf,
    pub config: Config,
    pub snapshot: Snapshot,
    pub docs: HashMap<String, DiffDoc>,
    pub hashes: HashMap<String, String>,
    pub view: View,
    pub scope: Scope,
    pub mode: Mode,
    pub selected: usize,
    pub cursor: usize,
    pub selected_target: usize,
    pub comments: CommentStore,
    pub candidates: Vec<Candidate>,
    pub target: Option<Target>,
    pub input: String,
    pub status: String,
    pub tree_token: String,
    pub last_tree_check: std::time::Instant,
    pub watch_stamp: Option<u64>,
    pub split: bool,
    pub show_comments: bool,
    pub should_quit: bool,
    pub confirm_action: Option<String>,
    pub pending_comment: Option<PendingComment>,
    pub pending_send: bool,
    pub file_query: String,
    pub file_matches: Vec<usize>,
    pub file_pick: usize,
    pub edit_marker: Option<std::path::PathBuf>,
    pub editing_id: Option<u64>,
    pub history: Vec<git::CommitEntry>,
    pub history_pick: usize,
    pub history_files: Vec<git::CommitFile>,
    pub history_file_pick: usize,
    pub history_diff: Option<crate::diff::DiffDoc>,
    pub history_scroll: usize,
    pub branch_state: git::BranchState,
    pub command_title: String,
    pub command_output: String,
    pub h_scroll: u16,
    pub base_branches: Vec<String>,
    pub base_pick: usize,
    pub rename_input: String,
    pub search_query: String,
    pub search_hits: Vec<usize>,
    pub search_pick: usize,
    pub comment_pick: usize,
    pub pending_command: Option<PendingCommand>,
    pub loading_label: String,
    pub pending_job: Option<(String, std::sync::mpsc::Receiver<Result<String>>)>,
    pub pending_generate: Option<std::sync::mpsc::Receiver<Result<String>>>,
    pub commit_candidates: Vec<String>,
    pub branch_candidates: Vec<String>,
    pub generate_branch: bool,
    pub branch_source_staged: bool,
    pub outside_repo: bool,
    pub visual_anchor: Option<usize>,
    pub tokens: HashMap<String, Vec<Vec<Token>>>,
    pub whole_file: bool,
    pub wrap: bool,
    pub extra_context: u32,
    pub stashes: Vec<(String, String)>,
    pub stash_pick: usize,
    pub merge_state: Option<String>,
    pub conflict_count: usize,
    pub blame: Option<git::Blame>,
    pub blame_visible: bool,
    pub blame_cache: HashMap<(String, usize), Option<git::Blame>>,
    pub pager: bool,
    pub session: Session,
    pub review_key: String,
    pub palette_query: String,
    pub palette_pick: usize,
    pub files_area: std::cell::Cell<Option<(u16, u16, u16, u16)>>,
    pub files_offset: std::cell::Cell<usize>,
    pub draft_saved_at: std::cell::Cell<Option<std::time::Instant>>,
    pub comment_filter: CommentFilter,
    pub selected_comments: std::collections::HashSet<u64>,
    pub wait_send: bool,
    pub sent_payload: Option<String>,
    pub round_pick: usize,
    pub worktrees: Vec<(String, String)>,
    pub worktree_pick: usize,
}

pub fn doc_key(entry: &FileEntry) -> String {
    format!("{}:{}", entry.path, entry.section.tag())
}

pub(crate) const HISTORY_SCROLL_DOWN: &str = "C-d";
pub(crate) const HISTORY_SCROLL_UP: &str = "C-u";

pub(crate) const GENERATE_HARNESSES: [(&str, &str); 2] = [
    (
        "pi",
        "pi -p --no-tools --thinking off --model deepseek/deepseek-v4-flash",
    ),
    ("claude", "claude -p --model haiku"),
];

pub(crate) fn harness_command(harness: &str, override_command: &str) -> Option<String> {
    if !override_command.trim().is_empty() {
        return Some(override_command.to_string());
    }
    GENERATE_HARNESSES
        .iter()
        .find(|(name, _)| *name == harness)
        .map(|(_, command)| (*command).to_string())
}

fn key_to_string(key: KeyEvent) -> String {
    match key.code {
        KeyCode::Char(character) => {
            if key.modifiers.contains(KeyModifiers::CONTROL) {
                format!("C-{}", character)
            } else {
                character.to_string()
            }
        }
        KeyCode::Enter => {
            if key.modifiers.contains(KeyModifiers::SHIFT) {
                "S-Enter".to_string()
            } else {
                "Enter".to_string()
            }
        }
        KeyCode::Esc => "Esc".to_string(),
        KeyCode::Tab => "Tab".to_string(),
        KeyCode::Backspace => "Backspace".to_string(),
        KeyCode::Up => "Up".to_string(),
        KeyCode::Down => "Down".to_string(),
        KeyCode::Left => "Left".to_string(),
        KeyCode::Right => "Right".to_string(),
        _ => String::new(),
    }
}

impl App {
    pub fn theme(&self) -> crate::theme::Theme {
        crate::theme::Theme::from_name(&self.config.theme)
            .unwrap_or_else(|| crate::theme::Theme::new(self.config.light))
    }

    pub fn new(repo: &Path, session: Option<String>, block: Option<String>) -> Result<App> {
        let root = git::root_in(repo).unwrap_or_else(|_| repo.to_path_buf());
        let comments = CommentStore::load(&root);
        let (config, warning) = Config::load();
        let saved = Session::load(&root);
        let split = saved.split.unwrap_or(config.split);
        let show_comments = saved.show_comments.unwrap_or(config.show_comments);
        let whole_file = saved.whole_file.unwrap_or(false);
        let view = match saved.view.as_deref() {
            Some("review") => View::Review,
            _ => View::Git,
        };
        let scope = match saved.scope.as_deref() {
            Some("branch") => Scope::Branch,
            Some("since_send") => Scope::SinceSend,
            Some("round") => Scope::Round,
            _ => Scope::All,
        };
        let mut app = App {
            repo: root,
            pending_job: None,
            pending_generate: None,
            commit_candidates: Vec::new(),
            branch_candidates: Vec::new(),
            generate_branch: false,
            branch_source_staged: true,
            config,
            snapshot: Snapshot {
                files: Vec::new(),
                head: String::new(),
            },
            docs: HashMap::new(),
            hashes: HashMap::new(),
            view,
            scope,
            mode: Mode::Normal,
            selected: 0,
            cursor: 0,
            selected_target: 0,
            comments,
            candidates: Vec::new(),
            target: None,
            input: String::new(),
            status: String::new(),
            tree_token: String::new(),
            last_tree_check: std::time::Instant::now(),
            watch_stamp: None,
            split,
            show_comments,
            should_quit: false,
            confirm_action: None,
            pending_comment: None,
            pending_send: false,
            file_query: String::new(),
            file_matches: Vec::new(),
            file_pick: 0,
            edit_marker: None,
            editing_id: None,
            history: Vec::new(),
            history_pick: 0,
            history_files: Vec::new(),
            history_file_pick: 0,
            history_diff: None,
            history_scroll: 0,
            branch_state: git::BranchState::default(),
            command_title: String::new(),
            command_output: String::new(),
            h_scroll: 0,
            base_branches: Vec::new(),
            base_pick: 0,
            rename_input: String::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            search_pick: 0,
            comment_pick: 0,
            pending_command: None,
            loading_label: String::new(),
            outside_repo: false,
            visual_anchor: None,
            tokens: HashMap::new(),
            whole_file,
            wrap: saved.wrap.unwrap_or(false),
            extra_context: saved.extra_context.unwrap_or(0),
            stashes: Vec::new(),
            stash_pick: 0,
            merge_state: None,
            conflict_count: 0,
            blame: None,
            blame_visible: true,
            blame_cache: HashMap::new(),
            pager: false,
            session: saved,
            review_key: String::new(),
            palette_query: String::new(),
            palette_pick: 0,
            files_area: std::cell::Cell::new(None),
            files_offset: std::cell::Cell::new(0),
            draft_saved_at: std::cell::Cell::new(None),
            comment_filter: CommentFilter::All,
            selected_comments: std::collections::HashSet::new(),
            wait_send: false,
            sent_payload: None,
            round_pick: 0,
            worktrees: Vec::new(),
            worktree_pick: 0,
        };
        git::ensure_excluded(&app.repo);
        app.refresh()?;
        app.restore_session();
        app.candidates = transport::candidates(
            &app.repo,
            &app.config.adapters,
            &app.config.agents,
            &app.config.new_tab_agent,
            &app.config.spawn_command,
        );
        if let (Some(session), Some(block)) = (session, block) {
            app.status = format!("paired with Rex block {}", block);
            app.target = Some(Target::Rex { session, block });
        } else {
            app.status = "press s to choose where to send".to_string();
        }
        if !warning.is_empty() {
            app.status = warning;
        }
        if app.outside_repo {
            app.status = "not a git repository; open diffnote from a repo directory".to_string();
        }
        if matches!(
            app.session.scope.as_deref(),
            Some("staged" | "unstaged" | "staged only" | "unstaged only")
        ) {
            app.status = "saved scope no longer exists; showing everything".to_string();
        }
        Ok(app)
    }

    pub fn new_pager(root: &Path, raw: String) -> Result<App> {
        let mut app = App::new(root, None, None)?;
        app.pager = true;
        app.outside_repo = false;
        app.view = View::Review;
        app.load_pager(raw);
        app.status = "pager mode · B blame · K commit · q quit".to_string();
        Ok(app)
    }

    pub(crate) fn load_pager(&mut self, raw: String) {
        let path = raw
            .lines()
            .find_map(|line| line.strip_prefix("+++ b/"))
            .map(str::to_string)
            .or_else(|| {
                raw.lines()
                    .find_map(|line| line.strip_prefix("diff --git a/"))
                    .and_then(|rest| rest.split(" b/").next())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "stdin".to_string());
        let entry = FileEntry {
            path: path.clone(),
            section: Section::Review,
            status: "M".to_string(),
        };
        let doc = crate::diff::parse(&raw, &path);
        let lines: Vec<String> = doc.lines.iter().map(|line| line.text.clone()).collect();
        let key = doc_key(&entry);
        self.tokens
            .insert(key.clone(), crate::highlight::highlight(&path, &lines));
        self.docs.insert(key, doc);
        self.snapshot.files = vec![entry];
        self.selected = 0;
        self.cursor = 0;
        self.h_scroll = 0;
    }

    pub fn current_file(&self) -> Option<&FileEntry> {
        self.snapshot.files.get(self.selected)
    }

    pub fn current_doc(&self) -> Option<&DiffDoc> {
        self.current_file()
            .and_then(|entry| self.docs.get(&doc_key(entry)))
    }

    pub fn refresh(&mut self) -> Result<()> {
        if self.pager {
            return Ok(());
        }
        if git::root_in(&self.repo).is_err() {
            self.outside_repo = true;
            self.snapshot = Snapshot {
                files: Vec::new(),
                head: String::new(),
            };
            self.docs.clear();
            self.hashes.clear();
            self.status = "not a git repository; open diffnote from a repo directory".to_string();
            return Ok(());
        }
        self.outside_repo = false;
        let branch_base = git::merge_base(&self.repo, &self.config.base_branch)
            .unwrap_or_else(|_| self.config.base_branch.clone());
        let base_rev = match self.scope {
            Scope::SinceSend => self
                .session
                .sent_base
                .clone()
                .filter(|sha| !sha.is_empty())
                .unwrap_or_else(|| branch_base.clone()),
            Scope::Round => self
                .session
                .rounds
                .get(self.round_pick)
                .map(|round| round.sha.clone())
                .filter(|sha| !sha.is_empty())
                .unwrap_or_else(|| branch_base.clone()),
            _ => branch_base,
        };
        self.snapshot = match self.scope {
            Scope::All => git::snapshot(&self.repo)?,
            Scope::Branch | Scope::SinceSend | Scope::Round => {
                git::snapshot_branch(&self.repo, &base_rev)?
            }
        };
        self.snapshot
            .files
            .retain(|entry| !self.config.ignored(&entry.path));
        self.review_key = format!("{}..{}", base_rev, self.snapshot.head);
        self.docs.clear();
        self.hashes.clear();
        self.blame_cache.clear();
        self.blame = None;
        self.tokens.clear();
        let entries = self.snapshot.files.clone();
        for entry in &entries {
            let key = doc_key(entry);
            let context = if self.whole_file {
                100_000
            } else {
                3 + self.extra_context as usize
            };
            let raw = git::diff_text(&self.repo, &entry.path, entry.section, context, &base_rev)
                .unwrap_or_default();
            let mut doc = crate::diff::parse(&raw, &entry.path);
            if entry.section == Section::Unmerged {
                crate::diff::mark_conflicts(&mut doc);
            }
            let lines: Vec<String> = doc.lines.iter().map(|line| line.text.clone()).collect();
            self.tokens.insert(
                key.clone(),
                crate::highlight::highlight(&entry.path, &lines),
            );
            self.docs.insert(key.clone(), doc);
            self.hashes.insert(
                key,
                git::content_hash(&self.repo, &entry.path, entry.section),
            );
        }
        self.conflict_count = git::conflict_count(&self.repo);
        self.merge_state = git::current_op(&self.repo).map(|op| op.label(&self.repo));
        self.stashes = git::stash_list(&self.repo);
        if self.stash_pick >= self.stashes.len() {
            self.stash_pick = self.stashes.len().saturating_sub(1);
        }
        self.comments.reanchor(&self.docs, &self.hashes);
        let _ = self.comments.save(&self.repo);
        self.branch_state = git::branch_state(&self.repo, &self.config.base_branch);
        self.tree_token = git::tree_token(&self.repo);
        if self.selected >= self.snapshot.files.len() {
            self.selected = 0;
        }
        let length = self.current_doc().map(|doc| doc.lines.len()).unwrap_or(1);
        self.cursor = self.cursor.min(length.saturating_sub(1));
        Ok(())
    }

    pub(crate) fn guard(&self) -> bool {
        git::tree_token(&self.repo) == self.tree_token
    }

    pub(crate) fn report<T>(&mut self, result: Result<T>, success: &str) {
        match result {
            Ok(_) => {
                if let Err(error) = self.refresh() {
                    self.status = error.to_string();
                } else {
                    self.status = success.to_string();
                }
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    pub fn palette_items(&self) -> Vec<String> {
        let mut items: Vec<String> = self
            .config
            .keys
            .keys()
            .filter(|action| {
                self.palette_query.is_empty() || subsequence(&self.palette_query, action)
            })
            .cloned()
            .collect();
        for (harness, _) in GENERATE_HARNESSES {
            let label = format!("commit message with {}", harness);
            if self.palette_query.is_empty() || subsequence(&self.palette_query, &label) {
                items.push(label);
            }
        }
        for label in [
            "rename branch from staged",
            "rename branch from all changes",
        ] {
            if self.palette_query.is_empty() || subsequence(&self.palette_query, label) {
                items.push(label.to_string());
            }
        }
        items.sort();
        items
    }

    pub(crate) fn open_palette(&mut self) {
        self.palette_query.clear();
        self.palette_pick = 0;
        self.mode = Mode::Palette;
    }

    pub(crate) fn handle_palette(&mut self, pressed: &str, key: KeyEvent) {
        let items = self.palette_items();
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.palette_pick = self.palette_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            let max = items.len().saturating_sub(1);
            self.palette_pick = (self.palette_pick + 1).min(max);
            return;
        }
        if pressed == "Backspace" {
            self.palette_query.pop();
            self.palette_pick = 0;
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL)
        {
            self.palette_query.push(character);
            self.palette_pick = 0;
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let Some(action) = items.get(self.palette_pick).cloned() else {
                return;
            };
            self.mode = Mode::Normal;
            self.dispatch_action(&action);
        }
    }

    pub(crate) fn toggle_reviewed_file(&mut self) {
        let Some(entry) = self.current_file().cloned() else {
            self.status = "no file selected".to_string();
            return;
        };
        if self.pager || self.review_key.is_empty() {
            self.status = "review marks need a git repository".to_string();
            return;
        }
        let path = entry.path.clone();
        let marked = self.session.toggle_reviewed(&self.review_key, &path);
        self.save_session();
        self.status = if marked {
            format!("reviewed: {}", path)
        } else {
            format!("unreviewed: {}", path)
        };
    }

    pub(crate) fn jump_unreviewed(&mut self) {
        let total = self.snapshot.files.len();
        if total == 0 {
            self.status = "no files to review".to_string();
            return;
        }
        for step in 1..=total {
            let index = (self.selected + step) % total;
            let path = &self.snapshot.files[index].path;
            if !self.session.is_reviewed(&self.review_key, path) {
                self.selected = index;
                self.cursor = 0;
                self.h_scroll = 0;
                self.status = format!("next unreviewed: {}", path);
                return;
            }
        }
        self.status = "every file is reviewed".to_string();
    }

    pub fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) {
        use crossterm::event::{MouseButton, MouseEventKind};
        if !matches!(self.mode, Mode::Normal | Mode::Visual) {
            return;
        }
        match mouse.kind {
            MouseEventKind::ScrollDown => self.move_cursor(1),
            MouseEventKind::ScrollUp => self.move_cursor(-1),
            MouseEventKind::ScrollRight => self.h_scroll = self.h_scroll.saturating_add(4),
            MouseEventKind::ScrollLeft => self.h_scroll = self.h_scroll.saturating_sub(4),
            MouseEventKind::Down(MouseButton::Left) => {
                let Some((x, y, width, height)) = self.files_area.get() else {
                    return;
                };
                let inside = mouse.column >= x
                    && mouse.column < x.saturating_add(width)
                    && mouse.row > y
                    && mouse.row < y.saturating_add(height);
                if !inside {
                    return;
                }
                let row = (mouse.row - y - 1) as usize;
                let row = self.files_offset.get() + row;
                if let Some(Some(index)) = crate::ui::file_rows(self).get(row) {
                    self.selected = *index;
                    self.cursor = 0;
                    self.h_scroll = 0;
                }
            }
            _ => {}
        }
    }

    pub fn h_scroll_or_wrap(&self) -> u16 {
        if self.wrap { 0 } else { self.h_scroll }
    }

    pub fn reviewed_progress(&self) -> (usize, usize) {
        let mut seen = std::collections::HashSet::new();
        let mut done = 0;
        let mut total = 0;
        for entry in &self.snapshot.files {
            if seen.insert(entry.path.as_str()) {
                total += 1;
                if self.session.is_reviewed(&self.review_key, &entry.path) {
                    done += 1;
                }
            }
        }
        (done, total)
    }

    pub fn save_session(&mut self) {
        if self.pager || self.outside_repo {
            return;
        }
        self.session.split = Some(self.split);
        self.session.show_comments = Some(self.show_comments);
        self.session.whole_file = Some(self.whole_file);
        self.session.wrap = Some(self.wrap);
        self.session.extra_context = Some(self.extra_context);
        self.session.scope = Some(
            match self.scope {
                Scope::All => "all",
                Scope::Branch => "branch",
                Scope::SinceSend => "since_send",
                Scope::Round => "round",
            }
            .to_string(),
        );
        self.session.view = Some(
            match self.view {
                View::Review => "review",
                View::Git => "git",
            }
            .to_string(),
        );
        self.session.target = self.target.as_ref().map(|target| target.encode());
        self.session.save(&self.repo);
    }

    pub fn save_draft(&mut self) {
        if self.pager || self.mode != Mode::CommentInput {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(last) = self.draft_saved_at.get()
            && now.duration_since(last) < std::time::Duration::from_millis(500)
        {
            return;
        }
        self.draft_saved_at.set(Some(now));
        let draft = self.pending_comment.clone();
        self.session.draft = draft.map(|draft| SavedDraft {
            draft,
            text: self.input.clone(),
        });
        self.save_session();
    }
    pub(crate) fn record_send(&mut self, sha: &str, ids: &[u64], payload: Option<String>) {
        if !sha.is_empty() {
            self.session.sent_base = Some(sha.to_string());
        }
        self.session.push_round(sha, ids.to_vec());
        if let Some(payload) = payload {
            let dir = self.repo.join(".diffnote");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("last-send.json"), payload);
            self.run_on_send_hook(ids.len());
        }
        self.save_session();
    }

    fn run_on_send_hook(&self, count: usize) {
        let command = self.config.on_send.trim().to_string();
        if command.is_empty() {
            return;
        }
        let dir = self.repo.join(".diffnote");
        let _ = std::fs::create_dir_all(&dir);
        let payload = dir.join("last-send.json");
        let meta = dir.join("last-send-meta.json");
        let body = serde_json::json!({
            "count": count,
            "payload": payload.display().to_string(),
            "repo": self.repo.display().to_string(),
        });
        let _ = std::fs::write(&meta, body.to_string());
        let _ = std::process::Command::new("sh")
            .arg("-c")
            .arg(&command)
            .env("DIFFNOTE_REPO", &self.repo)
            .env("DIFFNOTE_PAYLOAD", &payload)
            .env("DIFFNOTE_META", &meta)
            .env("DIFFNOTE_COUNT", count.to_string())
            .current_dir(&self.repo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    pub(crate) fn restore_session(&mut self) {
        if self.pager {
            return;
        }
        if let Some(raw) = self.session.target.clone() {
            self.target = Target::decode(&raw);
        }
        let Some(saved) = self.session.draft.clone() else {
            return;
        };
        if saved.text.trim().is_empty() {
            return;
        }
        let Some(index) = self
            .snapshot
            .files
            .iter()
            .position(|entry| entry.path == saved.draft.path)
        else {
            return;
        };
        self.selected = index;
        let key = doc_key(&self.snapshot.files[index]);
        if let Some(position) = self.docs.get(&key).and_then(|doc| {
            doc.lines.iter().position(|line| {
                line.new_no.or(line.old_no) == Some(saved.draft.line_no)
                    || line.text == saved.draft.line_text
            })
        }) {
            self.cursor = position;
        }
        self.pending_comment = Some(saved.draft);
        self.input = saved.text;
        self.mode = Mode::CommentInput;
        self.status = "restored draft comment".to_string();
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        let pressed = key_to_string(key);
        if pressed.is_empty() {
            return;
        }
        match self.mode {
            Mode::Normal => self.handle_normal(&pressed),
            Mode::PendingG => self.handle_pending_g(&pressed),
            Mode::CommentInput | Mode::CommitInput => self.handle_input(&pressed, key),
            Mode::TargetPicker => self.handle_target_picker(&pressed),
            Mode::Help => self.mode = Mode::Normal,
            Mode::Confirm => self.handle_confirm(&pressed),
            Mode::FilePicker => self.handle_file_picker(&pressed, key),
            Mode::History => self.handle_history(&pressed),
            Mode::DiffSearch => self.handle_search(&pressed, key),
            Mode::CommentPanel => self.handle_comment_panel(&pressed),
            Mode::CommandOutput => {
                if pressed == "Esc" || pressed == "q" || pressed == self.config.key("quit") {
                    self.mode = Mode::Normal;
                }
            }
            Mode::BasePicker => self.handle_base_picker(&pressed),
            Mode::RenameInput => self.handle_rename_input(&pressed, key),
            Mode::StashPicker => self.handle_stash_picker(&pressed),
            Mode::StashTitle => self.handle_stash_title(&pressed),
            Mode::Visual => self.handle_visual(&pressed),
            Mode::Palette => self.handle_palette(&pressed, key),
            Mode::WorktreePicker => self.handle_worktree_picker(&pressed),
            Mode::Loading => {}
        }
    }

    pub(crate) fn handle_normal(&mut self, pressed: &str) {
        if pressed == "Up" || pressed == self.config.key("up") {
            self.move_cursor(-1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.move_cursor(1);
            return;
        }
        if pressed == "g"
            && self
                .config
                .keys
                .values()
                .any(|key| key.starts_with('g') && key.len() > 1)
        {
            self.mode = Mode::PendingG;
            return;
        }
        let Some(action) = self.config.action_for(pressed) else {
            return;
        };
        self.dispatch_action(&action);
    }

    pub fn queue(&mut self, command: PendingCommand, label: &str) {
        self.pending_command = Some(command);
        self.loading_label = label.to_string();
        self.status = label.to_string();
        self.mode = Mode::Loading;
    }

    pub(crate) fn start_job(
        &mut self,
        label: String,
        job: Box<dyn FnOnce(&Path) -> Result<String> + Send>,
    ) {
        let repo = self.repo.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(job(&repo));
        });
        self.pending_job = Some((label, receiver));
    }

    pub(crate) fn poll_pending_job(&mut self) {
        let Some((label, receiver)) = self.pending_job.take() else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.pending_job = Some((label, receiver));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("command thread exited"))
            }
        };
        match result {
            Ok(output) => {
                self.command_output = output;
                self.status = format!("{} finished", label);
            }
            Err(error) => {
                self.command_output = error.to_string();
                self.status = format!("{} failed", label);
            }
        }
        let _ = self.refresh();
        self.mode = Mode::CommandOutput;
    }

    pub(crate) fn generate_commit_message(&mut self) {
        let Some(command) =
            harness_command(&self.config.generate_harness, &self.config.generate_command)
        else {
            self.status = format!("unknown generate_harness: {}", self.config.generate_harness);
            return;
        };
        let diff = git::staged_diff(&self.repo).unwrap_or_default();
        if diff.trim().is_empty() {
            self.status = "stage something first".to_string();
            return;
        }
        let subjects = git::recent_subjects(&self.repo, 10).unwrap_or_default();
        let prompt = format!(
            "Write one commit message for the staged diff below.\n\nOutput exactly these labelled lines, in this order, nothing else:\nSUBJECT: type(scope): subject\nBULLET: first concrete detail\nBULLET: second concrete detail\nBULLET: third concrete detail\nBULLET: fourth concrete detail\nBULLET: fifth concrete detail\n\nRules:\n- SUBJECT must be Conventional Commits: type(scope): subject\n- Types: feat, fix, docs, style, refactor, test, chore, perf, ci, build\n- Imperative mood, lowercase after the colon, no trailing period, SUBJECT max 72 chars.\n- Output 5 to 10 BULLET lines. Each one concrete, distinct, and under 100 chars.\n- No blank lines, no numbering, no code fences, no quotes, no backticks.\n- Reuse the scope names and tone of the recent subjects below.\n\nRecent subjects:\n{}\n\nStaged diff:\n{}",
            subjects,
            diff.chars().take(8000).collect::<String>()
        );
        self.status = format!("generating with {}", self.config.generate_harness);
        let repo = self.repo.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(git::generate(&repo, &command, &prompt));
        });
        self.pending_generate = Some(receiver);
        self.generate_branch = false;
    }

    pub(crate) fn generate_branch_names(&mut self, from_staged: bool) {
        let Some(command) =
            harness_command(&self.config.generate_harness, &self.config.generate_command)
        else {
            self.status = format!("unknown generate_harness: {}", self.config.generate_harness);
            return;
        };
        let diff = if from_staged {
            git::staged_diff(&self.repo)
        } else {
            git::all_changes_diff(&self.repo)
        }
        .unwrap_or_default();
        if diff.trim().is_empty() {
            self.status = if from_staged {
                "stage something first".to_string()
            } else {
                "no changes to describe".to_string()
            };
            return;
        }
        let subjects = git::recent_subjects(&self.repo, 10).unwrap_or_default();
        let prompt = format!(
            "Name the git branch that holds the work below.\n\nOutput exactly 3 branch names, one per line, nothing else.\n\nRules:\n- Format: type/kebab-case-topic, lowercase, no spaces.\n- Types: feat, fix, docs, style, refactor, test, chore, perf, ci, build\n- Max 50 chars. No numbering, no quotes, no backticks, no code fences.\n- Name the work, not the person. Reuse the vocabulary of the recent subjects below.\n\nRecent subjects:\n{}\n\nChanges:\n{}",
            subjects,
            diff.chars().take(8000).collect::<String>()
        );
        let repo = self.repo.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(git::generate(&repo, &command, &prompt));
        });
        self.pending_generate = Some(receiver);
        self.generate_branch = true;
        self.status = format!("naming branch with {}", self.config.generate_harness);
    }

    pub(crate) fn poll_generate(&mut self) {
        let Some(receiver) = self.pending_generate.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(text)) => {
                if self.generate_branch {
                    self.branch_candidates = git::parse_branch_candidates(&text);
                    self.status = if self.branch_candidates.is_empty() {
                        "generator returned no usable branch names".to_string()
                    } else {
                        "1-3 to use, Esc to discard".to_string()
                    };
                } else {
                    self.commit_candidates = git::parse_candidates(&text);
                    self.status = if self.commit_candidates.is_empty() {
                        "generator returned nothing usable".to_string()
                    } else {
                        "1-3 to use, Esc to discard".to_string()
                    };
                }
            }
            Ok(Err(error)) => self.status = format!("generate failed: {}", error),
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.pending_generate = Some(receiver);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.status = "generator thread exited".to_string();
            }
        }
    }

    pub fn execute_pending(&mut self) {
        self.poll_generate();
        if self.pending_job.is_some() {
            self.poll_pending_job();
            return;
        }
        let Some(command) = self.pending_command.take() else {
            self.mode = Mode::Normal;
            return;
        };
        match command {
            PendingCommand::Push { force } => {
                self.command_title = if force {
                    "git push -u origin HEAD --force-with-lease".to_string()
                } else {
                    "git push -u origin HEAD".to_string()
                };
                let label = if force { "force push" } else { "push" }.to_string();
                self.start_job(
                    label,
                    Box::new(move |repo: &Path| git::push_branch(repo, force)),
                );
            }
            PendingCommand::Pull => {
                self.command_title = "git pull".to_string();
                self.start_job(
                    "pull".to_string(),
                    Box::new(|repo: &Path| git::pull_branch(repo)),
                );
            }
            PendingCommand::Rename { name } => {
                self.command_title = format!("git branch -m {}", name);
                match git::rename_branch(&self.repo, &name) {
                    Ok(_) => {
                        self.command_output = format!("renamed to {}", name);
                        self.status = format!("renamed to {}", name);
                    }
                    Err(error) => {
                        self.command_output = error.to_string();
                        self.status = format!("rename failed: {}", error);
                    }
                }
                let _ = self.refresh();
                self.mode = Mode::CommandOutput;
            }
            PendingCommand::StageAll => {
                if self.guard() {
                    self.report(git::stage_all(&self.repo), "staged all files");
                } else {
                    self.status = "tree changed since render; press gr to refresh".to_string();
                }
                self.mode = Mode::Normal;
            }
            PendingCommand::UnstageAll => {
                if self.guard() {
                    self.report(git::unstage_all(&self.repo), "unstaged all files");
                } else {
                    self.status = "tree changed since render; press gr to refresh".to_string();
                }
                self.mode = Mode::Normal;
            }
            PendingCommand::Discard { path, untracked } => {
                if self.guard() {
                    if let Ok(backup) = git::backup_file(&self.repo, &path) {
                        self.session.remember_discard(&backup, &path, untracked);
                        self.save_session();
                    }
                    let label = format!("discarded {} · gD restores it", path);
                    self.report(git::discard_file(&self.repo, &path, untracked), &label);
                } else {
                    self.status = "tree changed since render; press gr to refresh".to_string();
                }
                self.mode = Mode::Normal;
            }
            PendingCommand::Refresh => {
                self.report(Ok::<(), anyhow::Error>(()), "refreshed");
                self.mode = Mode::Normal;
            }
            PendingCommand::StashPush { title } => {
                self.report(git::stash_push(&self.repo, &title), "stashed");
                self.mode = Mode::Normal;
            }
            PendingCommand::StashPop { reference } => {
                self.report(
                    git::stash_pop(&self.repo, &reference),
                    &format!("popped {}", reference),
                );
                self.mode = Mode::Normal;
            }
            PendingCommand::ApplySelection { start, end } => {
                self.apply_selection(start, end);
                self.visual_anchor = None;
                self.mode = Mode::Normal;
            }
        }
    }

    pub(crate) fn handle_pending_g(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        let combo = format!("g{}", pressed);
        let Some(action) = self.config.action_for(&combo) else {
            self.status = format!("unknown git command {}", combo);
            self.mode = Mode::Normal;
            return;
        };
        self.mode = Mode::Normal;
        self.dispatch_action(&action);
    }

    pub(crate) fn dispatch_action(&mut self, action: &str) {
        if let Some(harness) = action.strip_prefix("commit message with ") {
            self.config.generate_harness = harness.to_string();
            self.input.clear();
            self.mode = Mode::CommitInput;
            self.generate_commit_message();
            return;
        }
        if let Some(source) = action.strip_prefix("rename branch from ") {
            self.branch_source_staged = source == "staged";
            self.open_rename_input();
            self.generate_branch_names(self.branch_source_staged);
            return;
        }
        match action {
            "commit" => {
                self.input.clear();
                self.commit_candidates.clear();
                self.mode = Mode::CommitInput;
            }
            "quit" => self.should_quit = true,
            "toggle_view" => {
                if self.pager {
                    self.status = "pager mode: review only".to_string();
                    return;
                }
                self.view = match self.view {
                    View::Review => View::Git,
                    View::Git => View::Review,
                }
            }
            "blame" => {
                self.blame_visible = !self.blame_visible;
                let state = if self.blame_visible { "on" } else { "off" };
                self.status = format!("inline blame: {}", state);
            }
            "commit_info" => self.open_commit_info(),
            "scope_all" => self.set_scope(Scope::All),
            "scope_branch" => self.set_scope(Scope::Branch),
            "scope_since_send" => self.set_scope(Scope::SinceSend),
            "next_hunk" => self.jump_hunk(1),
            "prev_hunk" => self.jump_hunk(-1),
            "next_file" => self.move_file(1),
            "prev_file" => self.move_file(-1),
            "comment" => self.open_comment(),
            "delete" => self.delete_comment(),
            "send" => self.open_send_picker(),
            "new_tab" => self.send_new_tab(),
            "pick_target" => {
                self.candidates = transport::candidates(
                    &self.repo,
                    &self.config.adapters,
                    &self.config.agents,
                    &self.config.new_tab_agent,
                    &self.config.spawn_command,
                );
                self.pending_send = false;
                self.selected_target = 0;
                self.mode = Mode::TargetPicker;
            }
            "copy" => self.copy_payload(),
            "yank_hunk" => self.yank_hunk(),
            "refresh" => self.queue(PendingCommand::Refresh, "refreshing files"),
            "stage" => self.stage(false),
            "stage_all" => self.stage_all(),
            "unstage" => self.unstage(),
            "unstage_all" => self.unstage_all(),
            "stage_hunk" => self.stage(true),
            "discard" => self.discard(),
            "help" => self.mode = Mode::Help,
            "toggle_split" => self.split = !self.split,
            "scroll_left" => self.h_scroll = self.h_scroll.saturating_sub(4),
            "scroll_right" => self.h_scroll = self.h_scroll.saturating_add(4).min(400),
            "scroll_reset" => self.h_scroll = 0,
            "pick_base" => self.open_base_picker(),
            "rename_branch" => self.open_rename_input(),
            "push" => self.confirm_push(),
            "force_push" => self.confirm_force_push(),
            "pull" => self.confirm_pull(),
            "toggle_comments" => self.show_comments = !self.show_comments,
            "toggle_wrap" => {
                self.wrap = !self.wrap;
                let state = if self.wrap { "on" } else { "off" };
                self.status = format!("wrap: {}", state);
            }
            "context_more" => {
                self.extra_context = (self.extra_context + 3).min(300);
                let _ = self.refresh();
                self.status = format!("context: {} lines", 3 + self.extra_context);
            }
            "context_less" => {
                self.extra_context = self.extra_context.saturating_sub(3);
                let _ = self.refresh();
                self.status = format!("context: {} lines", 3 + self.extra_context);
            }
            "goto_file" => self.open_file_picker(),
            "focus_comments" => self.focus_comments(),
            "edit_comment" => self.start_edit_comment(),
            "resend_comments" => self.resend_comments(),
            "palette" => self.open_palette(),
            "mark_reviewed" => self.toggle_reviewed_file(),
            "next_unreviewed" => self.jump_unreviewed(),
            "comment_file" => self.open_file_comment(),
            "comment_kind" => self.status.clone_from(&format!(
                "comment kind is chosen while typing ({})",
                self.config.key("comment_kind")
            )),
            "filter_comments" => self.cycle_comment_filter(),
            "restore_discard" => self.restore_discard(),
            "switch_worktree" => self.open_worktree_picker(),
            "round_prev" => self.step_round(-1),
            "round_next" => self.step_round(1),
            "history" => self.open_history(),
            "search" => self.open_search(),
            "next_match" => self.cycle_match(1),
            "prev_match" => self.cycle_match(-1),
            "open_editor_tab" => self.open_editor(transport::EditorPlacement::Tab),
            "open_editor_float" => self.open_editor(transport::EditorPlacement::Float),
            "visual_select" => self.start_visual(),
            "toggle_whole_file" => {
                self.whole_file = !self.whole_file;
                let state = if self.whole_file { "on" } else { "off" };
                let _ = self.refresh();
                self.status = format!("whole file: {}", state);
            }
            "stash_push" => self.open_stash_title(),
            "stash_pop" => self.open_stash_picker(),
            "stage_selection" => {
                if let Some(anchor) = self.visual_anchor {
                    self.queue(
                        PendingCommand::ApplySelection {
                            start: anchor,
                            end: self.cursor,
                        },
                        "staging selected lines",
                    );
                } else {
                    self.status = "press V to select lines first".to_string();
                }
            }
            _ => self.status = format!("unknown action: {action}"),
        }
    }

    pub(crate) fn open_editor(&mut self, placement: transport::EditorPlacement) {
        let Some(entry) = self.current_file().cloned() else {
            self.status = "no file selected".to_string();
            return;
        };
        let index_line = self
            .current_doc()
            .and_then(|doc| doc.lines.get(self.cursor))
            .and_then(|diff_line| diff_line.new_no.or(diff_line.old_no))
            .unwrap_or(1);
        let line = if entry.section == Section::Staged {
            git::worktree_line(&self.repo, &entry.path, index_line)
        } else {
            index_line
        };
        let paired = match &self.target {
            Some(Target::Rex { session, .. }) => Some(session.as_str()),
            _ => None,
        };
        match transport::open_editor(
            &self.repo,
            &entry.path,
            line,
            placement,
            &self.config.editor_command,
            paired,
        ) {
            Ok(marker) => {
                self.edit_marker = Some(marker);
                let label = match placement {
                    transport::EditorPlacement::Tab => "new tab",
                    transport::EditorPlacement::Float => "float",
                };
                self.status = format!(
                    "opened {} at line {} in {} (AstroVim)",
                    entry.path, line, label
                );
            }
            Err(error) => self.status = format!("editor: {}", error),
        }
    }

    pub(crate) fn open_history(&mut self) {
        self.history = git::log(&self.repo, 40).unwrap_or_default();
        self.history_pick = 0;
        self.update_history_diff();
        self.mode = Mode::History;
        if self.history.is_empty() {
            self.status = "no commits yet".to_string();
        }
    }

    pub(crate) fn update_history_diff(&mut self) {
        self.history_files = self
            .history
            .get(self.history_pick)
            .and_then(|entry| git::commit_files(&self.repo, &entry.sha).ok())
            .unwrap_or_default();
        self.history_file_pick = 0;
        self.update_history_file_diff();
    }

    pub(crate) fn update_history_file_diff(&mut self) {
        self.history_scroll = 0;
        let Some(entry) = self.history.get(self.history_pick) else {
            self.history_diff = None;
            return;
        };
        let sha = entry.sha.clone();
        let Some(path) = self
            .history_files
            .get(self.history_file_pick)
            .map(|file| file.path.clone())
        else {
            self.history_diff = None;
            return;
        };
        self.history_diff = git::commit_file_diff(&self.repo, &sha, &path)
            .ok()
            .map(|raw| crate::diff::parse(&raw, &path));
    }

    pub(crate) fn handle_history(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == "q" || pressed == self.config.key("quit") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            if self.history_pick > 0 {
                self.history_pick -= 1;
                self.update_history_diff();
            }
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            if self.history_pick + 1 < self.history.len() {
                self.history_pick += 1;
                self.update_history_diff();
            }
            return;
        }
        if (pressed == "Left" || pressed == self.config.key("scroll_left"))
            && self.history_file_pick > 0
        {
            self.history_file_pick -= 1;
            self.update_history_file_diff();
            return;
        }
        if (pressed == "Right" || pressed == self.config.key("scroll_right"))
            && self.history_file_pick + 1 < self.history_files.len()
        {
            self.history_file_pick += 1;
            self.update_history_file_diff();
            return;
        }
        if pressed == HISTORY_SCROLL_DOWN {
            self.history_scroll = self.history_scroll.saturating_add(6);
            return;
        }
        if pressed == HISTORY_SCROLL_UP {
            self.history_scroll = self.history_scroll.saturating_sub(6);
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            self.mode = Mode::Normal;
            if let Some(entry) = self.history.get(self.history_pick) {
                self.status = format!("selected {}", entry.sha);
            }
        }
    }

    pub(crate) fn open_search(&mut self) {
        self.search_query.clear();
        self.search_hits.clear();
        self.search_pick = 0;
        self.mode = Mode::DiffSearch;
    }

    pub(crate) fn update_search(&mut self) {
        let query = self.search_query.to_lowercase();
        self.search_hits = match self.current_doc() {
            Some(doc) if !query.is_empty() => doc
                .lines
                .iter()
                .enumerate()
                .filter(|(_, line)| line.text.to_lowercase().contains(&query))
                .map(|(index, _)| index)
                .collect(),
            _ => Vec::new(),
        };
        self.search_pick = 0;
        self.jump_to_match();
    }

    pub(crate) fn jump_to_match(&mut self) {
        if let Some(&index) = self.search_hits.get(self.search_pick) {
            self.cursor = index;
            self.status = format!(
                "match {} of {}",
                self.search_pick + 1,
                self.search_hits.len()
            );
        }
    }

    pub(crate) fn cycle_match(&mut self, delta: i32) {
        if self.search_hits.is_empty() {
            self.status = "no active search".to_string();
            return;
        }
        let length = self.search_hits.len() as i32;
        let current = self.search_pick as i32;
        self.search_pick = (current + delta).rem_euclid(length) as usize;
        self.jump_to_match();
    }

    pub(crate) fn handle_search(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Backspace" {
            self.search_query.pop();
            self.update_search();
            return;
        }
        if pressed == "C-u" {
            self.search_query.clear();
            self.update_search();
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            self.search_query.push(character);
            self.update_search();
        }
    }

    pub(crate) fn open_base_picker(&mut self) {
        self.base_branches = git::list_branches(&self.repo).unwrap_or_default();
        self.base_pick = self
            .base_branches
            .iter()
            .position(|name| name == &self.config.base_branch)
            .unwrap_or(0);
        self.mode = Mode::BasePicker;
        if self.base_branches.is_empty() {
            self.status = "no local branches".to_string();
        }
    }

    pub(crate) fn handle_base_picker(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") || pressed == "q" {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.base_pick = self.base_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.base_pick = (self.base_pick + 1).min(self.base_branches.len().saturating_sub(1));
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            if let Some(name) = self.base_branches.get(self.base_pick).cloned() {
                self.config.base_branch = name.clone();
                self.branch_state = git::branch_state(&self.repo, &name);
                self.status = format!("base branch set to {}", name);
            }
            self.mode = Mode::Normal;
        }
    }

    pub(crate) fn open_rename_input(&mut self) {
        self.rename_input.clear();
        self.branch_candidates.clear();
        self.mode = Mode::RenameInput;
    }

    pub(crate) fn handle_rename_input(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Backspace" {
            self.rename_input.pop();
            return;
        }
        if pressed == "C-u" {
            self.rename_input.clear();
            return;
        }
        if pressed == "C-g" && self.pending_generate.is_none() {
            self.generate_branch_names(self.branch_source_staged);
            return;
        }
        if !self.branch_candidates.is_empty() {
            let picked = match pressed {
                "1" => Some(0),
                "2" => Some(1),
                "3" => Some(2),
                _ => None,
            };
            if let Some(candidate) =
                picked.and_then(|index| self.branch_candidates.get(index).cloned())
            {
                self.rename_input = candidate;
                self.branch_candidates.clear();
                return;
            }
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let name = self.rename_input.trim().to_string();
            self.mode = Mode::Normal;
            if name.is_empty() {
                self.status = "branch name is empty".to_string();
                return;
            }
            self.confirm_action = Some(format!("rename:{}", name));
            self.mode = Mode::Confirm;
            self.status = format!("Rename {} to {}?", self.branch_state.current, name);
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            self.rename_input.push(character);
        }
    }

    pub fn poll_watch(&mut self) {
        if !self.config.watch || self.pager || self.outside_repo || self.mode != Mode::Normal {
            return;
        }
        let stamp = self.watch_fingerprint();
        let previous = self.watch_stamp;
        self.watch_stamp = Some(stamp);
        if previous.is_none() || previous == Some(stamp) {
            return;
        }
        let _ = self.refresh();
        self.status = "reloaded on file change".to_string();
    }

    fn watch_fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let mut paths = vec![self.repo.join(".git/index"), self.repo.join(".git/HEAD")];
        paths.extend(
            self.snapshot
                .files
                .iter()
                .map(|file| self.repo.join(&file.path)),
        );
        for path in paths {
            match std::fs::metadata(&path) {
                Ok(meta) => {
                    meta.len().hash(&mut hasher);
                    let changed = meta
                        .modified()
                        .ok()
                        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|duration| duration.as_nanos())
                        .unwrap_or(0);
                    changed.hash(&mut hasher);
                }
                Err(_) => 0u8.hash(&mut hasher),
            }
        }
        hasher.finish()
    }

    pub fn poll_tree(&mut self) {
        if self.mode != Mode::Normal || self.pager {
            return;
        }
        if self.last_tree_check.elapsed() < std::time::Duration::from_millis(900) {
            return;
        }
        self.last_tree_check = std::time::Instant::now();
        if git::root_in(&self.repo).is_err() {
            return;
        }
        let token = git::tree_token(&self.repo);
        if token == self.tree_token {
            return;
        }
        match self.refresh() {
            Ok(()) => self.status = "auto-refreshed: files changed".to_string(),
            Err(error) => self.status = error.to_string(),
        }
    }

    pub fn poll_blame(&mut self) {
        if self.pager || !self.blame_visible {
            self.blame = None;
            return;
        }
        let Some((path, number)) = self.cursor_line() else {
            self.blame = None;
            return;
        };
        self.blame = self.lookup_blame(&path, number);
    }

    pub(crate) fn cursor_line(&self) -> Option<(String, usize)> {
        let entry = self.current_file()?;
        let doc = self.current_doc()?;
        let line = doc.lines.get(self.cursor)?;
        let number = line.new_no.or(line.old_no)?;
        Some((entry.path.clone(), number))
    }

    pub(crate) fn lookup_blame(&mut self, path: &str, number: usize) -> Option<git::Blame> {
        let key = (path.to_string(), number);
        if let Some(cached) = self.blame_cache.get(&key) {
            return cached.clone();
        }
        let computed = git::blame_line(&self.repo, path, number);
        self.blame_cache.insert(key, computed.clone());
        computed
    }

    pub(crate) fn set_scope(&mut self, scope: Scope) {
        if self.pager {
            self.status = "pager mode: one scope only".to_string();
            return;
        }
        if self.scope == scope {
            self.status = format!("scope: {}", scope.label());
            return;
        }
        self.scope = scope;
        self.selected = 0;
        self.cursor = 0;
        self.h_scroll = 0;
        match self.refresh() {
            Ok(()) => self.status = format!("scope: {}", scope.label()),
            Err(error) => self.status = error.to_string(),
        }
    }
    pub fn scope_label(&self) -> String {
        match self.scope {
            Scope::Round => format!(
                "round {}/{}",
                self.round_pick + 1,
                self.session.rounds.len().max(1)
            ),
            other => other.label().to_string(),
        }
    }

    pub(crate) fn step_round(&mut self, delta: i32) {
        let last = self.session.rounds.len();
        if last == 0 {
            self.status = "no sends recorded yet; press s to send comments".to_string();
            return;
        }
        let current = if self.scope == Scope::Round {
            self.round_pick as i32
        } else {
            (last - 1) as i32
        };
        self.round_pick = (current + delta).clamp(0, (last - 1) as i32) as usize;
        self.scope = Scope::Round;
        self.selected = 0;
        self.cursor = 0;
        self.h_scroll = 0;
        match self.refresh() {
            Ok(()) => self.status = self.scope_label(),
            Err(error) => self.status = error.to_string(),
        }
    }

    pub(crate) fn open_commit_info(&mut self) {
        let Some((path, number)) = self.cursor_line() else {
            self.status = "no line under the cursor".to_string();
            return;
        };
        let Some(blame) = self.lookup_blame(&path, number) else {
            self.status = format!("no commit for {}:{}", path, number);
            return;
        };
        match git::commit_summary(&self.repo, &blame.sha) {
            Ok(output) => {
                self.command_title =
                    format!("commit {} · {} · {}", blame.short, blame.author, blame.age);
                self.command_output = output;
                self.mode = Mode::CommandOutput;
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    pub fn poll_editor(&mut self) {
        let Some(marker) = self.edit_marker.clone() else {
            return;
        };
        if !marker.exists() {
            return;
        }
        let _ = std::fs::remove_file(&marker);
        self.edit_marker = None;
        self.report(Ok::<(), anyhow::Error>(()), "refreshed after editor");
    }

    pub(crate) fn move_cursor(&mut self, delta: i32) {
        let length = self.current_doc().map(|doc| doc.lines.len()).unwrap_or(1);
        if delta > 0 {
            self.cursor = (self.cursor + 1).min(length.saturating_sub(1));
        } else {
            self.cursor = self.cursor.saturating_sub(1);
        }
    }

    pub(crate) fn move_file(&mut self, delta: i32) {
        let length = self.snapshot.files.len();
        if length == 0 {
            return;
        }
        if delta > 0 {
            self.selected = (self.selected + 1) % length;
        } else {
            self.selected = (self.selected + length - 1) % length;
        }
        self.cursor = 0;
        self.h_scroll = 0;
    }

    pub(crate) fn jump_hunk(&mut self, delta: i32) {
        let positions: Vec<usize> = self
            .current_doc()
            .map(|doc| {
                doc.lines
                    .iter()
                    .enumerate()
                    .filter(|(_, line)| line.kind == LineKind::Hunk)
                    .map(|(index, _)| index)
                    .collect()
            })
            .unwrap_or_default();
        if positions.is_empty() {
            return;
        }
        if delta > 0 {
            if let Some(position) = positions.iter().find(|&&item| item > self.cursor) {
                self.cursor = *position;
            }
        } else if let Some(position) = positions.iter().rev().find(|&&item| item < self.cursor) {
            self.cursor = *position;
        }
    }

    pub fn handle_paste(&mut self, text: String) {
        match self.mode {
            Mode::FilePicker => {
                let clean = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
                self.file_query.push_str(&clean);
                self.file_pick = 0;
                self.update_file_matches();
            }
            Mode::CommentInput | Mode::CommitInput => {
                let clean = text.replace("\r\n", "\n").replace('\r', "\n");
                self.input.push_str(&clean);
            }
            Mode::DiffSearch => {
                let clean = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
                self.search_query.push_str(&clean);
                self.update_search();
            }
            Mode::RenameInput => {
                let clean = text.replace(['\r', '\n'], "");
                self.rename_input.push_str(&clean);
            }
            Mode::StashTitle => {
                let clean = text.replace("\r\n", " ").replace(['\r', '\n'], " ");
                self.input.push_str(&clean);
            }
            _ => {}
        }
    }

    pub(crate) fn open_file_picker(&mut self) {
        self.file_query.clear();
        self.file_pick = 0;
        self.mode = Mode::FilePicker;
        self.update_file_matches();
    }

    pub(crate) fn update_file_matches(&mut self) {
        let query = self.file_query.to_lowercase();
        self.file_matches = self
            .snapshot
            .files
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if query.is_empty() {
                    return true;
                }
                let path = entry.path.to_lowercase();
                path.contains(&query) || subsequence(&query, &path)
            })
            .map(|(index, _)| index)
            .collect();
        if self.file_pick >= self.file_matches.len() {
            self.file_pick = self.file_matches.len().saturating_sub(1);
        }
    }

    pub(crate) fn handle_file_picker(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            self.file_query.clear();
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.file_pick = self.file_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.file_pick = (self.file_pick + 1).min(self.file_matches.len().saturating_sub(1));
            return;
        }
        if pressed == "Backspace" {
            self.file_query.pop();
            self.update_file_matches();
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            if let Some(&index) = self.file_matches.get(self.file_pick) {
                self.selected = index;
                self.cursor = 0;
                let path = self.snapshot.files[index].path.clone();
                self.status = format!("jumped to {}", path);
            }
            self.mode = Mode::Normal;
            self.file_query.clear();
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT)
        {
            self.file_query.push(character);
            self.file_pick = 0;
            self.update_file_matches();
        }
    }

    pub(crate) fn handle_target_picker(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            self.pending_send = false;
            self.status = "send cancelled".to_string();
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.selected_target = self.selected_target.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.selected_target =
                (self.selected_target + 1).min(self.candidates.len().saturating_sub(1));
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let Some(candidate) = self.candidates.get(self.selected_target).cloned() else {
                self.mode = Mode::Normal;
                self.pending_send = false;
                return;
            };
            self.target = Some(candidate.target.clone());
            self.status = format!("target: {}", candidate.label);
            self.mode = Mode::Normal;
            let should_send = self.pending_send;
            self.pending_send = false;
            if should_send {
                self.deliver(&candidate.target);
            }
        }
    }

    pub(crate) fn handle_confirm(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.confirm_action = None;
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            self.mode = Mode::Normal;
            let Some(action) = self.confirm_action.take() else {
                return;
            };
            if let Some(message) = action.strip_prefix("commit:") {
                self.do_commit(message.to_string());
                return;
            }
            let (command, label) = match action.as_str() {
                "stage_all" => (PendingCommand::StageAll, "staging all files"),
                "unstage_all" => (PendingCommand::UnstageAll, "unstaging all files"),
                "pull" => (PendingCommand::Pull, "pulling from upstream"),
                "push" => (PendingCommand::Push { force: false }, "pushing to origin"),
                "force_push" => (
                    PendingCommand::Push { force: true },
                    "force-with-lease pushing to origin",
                ),
                _ => {
                    if let Some(name) = action.strip_prefix("rename:") {
                        (
                            PendingCommand::Rename {
                                name: name.to_string(),
                            },
                            "renaming branch",
                        )
                    } else if let Some(rest) = action.strip_prefix("discard:") {
                        let (flag, path) = rest.split_once(':').unwrap_or(("0", rest));
                        (
                            PendingCommand::Discard {
                                path: path.to_string(),
                                untracked: flag == "1",
                            },
                            "discarding changes",
                        )
                    } else {
                        return;
                    }
                }
            };
            self.queue(command, label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::LineKind;
    use std::process::Command;

    #[test]
    fn harness_defaults_to_pi_and_respects_override() {
        assert_eq!(
            harness_command("pi", ""),
            Some("pi -p --no-tools --thinking off --model deepseek/deepseek-v4-flash".to_string())
        );
        assert_eq!(
            harness_command("claude", ""),
            Some("claude -p --model haiku".to_string())
        );
        assert_eq!(
            harness_command("pi", "my-agent --stdin"),
            Some("my-agent --stdin".to_string())
        );
        assert_eq!(harness_command("gemini", ""), None);
    }

    fn scratch(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("dn-app-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@t"],
            vec!["config", "user.name", "Reviewer"],
        ] {
            Command::new("git")
                .args(&args)
                .current_dir(&path)
                .status()
                .unwrap();
        }
        std::fs::write(path.join("a.txt"), "l1\nl2\nl3\nl4\nl5\nl6\n").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&path)
            .status()
            .unwrap();
        Command::new("git")
            .args(["commit", "-qm", "seed"])
            .current_dir(&path)
            .status()
            .unwrap();
        path
    }

    #[test]
    fn watch_fingerprint_tracks_file_changes() {
        let repo = scratch("watch");
        let app = App::new_pager(&repo, String::new()).unwrap();
        let first = app.watch_fingerprint();
        std::fs::write(repo.join(".git/index"), b"two-longer-content").unwrap();
        let second = app.watch_fingerprint();
        assert_ne!(first, second);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn blame_follows_the_cursor() {
        let repo = scratch("blame");
        std::fs::write(repo.join("a.txt"), "l1\nl2\nCHANGED\nl4\nl5\nl6\n").unwrap();
        let mut app = App::new(&repo, None, None).unwrap();
        app.selected = app
            .snapshot
            .files
            .iter()
            .position(|entry| entry.path == "a.txt")
            .unwrap();
        let context = app
            .current_doc()
            .unwrap()
            .lines
            .iter()
            .position(|line| line.kind == LineKind::Context)
            .unwrap();
        app.view = View::Review;
        for _ in 0..context {
            app.move_cursor(1);
        }
        assert_eq!(app.cursor, context);
        app.poll_blame();
        let blame = app.blame.clone().expect("blame on a committed line");
        assert_eq!(blame.author, "Reviewer");
        assert_eq!(blame.short.len(), 7);
        app.move_cursor(-1);
        app.poll_blame();
        assert!(app.blame.is_none());
        app.blame_visible = false;
        app.cursor = context;
        app.poll_blame();
        assert!(app.blame.is_none());
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn scopes_narrow_the_file_list() {
        let repo = scratch("scope");
        let base = String::from_utf8(
            Command::new("git")
                .args(["rev-parse", "--abbrev-ref", "HEAD"])
                .current_dir(&repo)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string();
        std::fs::write(repo.join("a.txt"), "l1\nl2\nCHANGED\nl4\nl5\nl6\n").unwrap();
        Command::new("git")
            .args(["add", "a.txt"])
            .current_dir(&repo)
            .status()
            .unwrap();
        let mut app = App::new(&repo, None, None).unwrap();
        app.config.base_branch = base;
        app.set_scope(Scope::Branch);
        assert_eq!(app.snapshot.files.len(), 1);
        assert_eq!(app.snapshot.files[0].section, Section::Review);
        assert!(app.current_doc().is_some());
        app.set_scope(Scope::All);
        assert_eq!(app.snapshot.files.len(), 1);
        assert_eq!(app.snapshot.files[0].section, Section::Staged);
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn branch_scope_ignores_work_that_landed_on_the_base_after_the_fork() {
        let repo = scratch("scope-merge-base");
        let git = |args: &[&str]| {
            Command::new("git")
                .args(args)
                .current_dir(&repo)
                .status()
                .unwrap()
        };
        git(&["reset", "-q", "--hard"]);
        git(&["checkout", "-q", "-b", "feature"]);
        std::fs::write(repo.join("b.txt"), "mine\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "mine"]);
        git(&["checkout", "-q", "main"]);
        std::fs::write(repo.join("c.txt"), "theirs\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "theirs"]);
        git(&["checkout", "-q", "feature"]);
        std::fs::write(repo.join("a.txt"), "dirty\n").unwrap();

        let mut app = App::new(&repo, None, None).unwrap();
        app.config.base_branch = "main".to_string();
        app.set_scope(Scope::Branch);
        let paths: Vec<&str> = app
            .snapshot
            .files
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert!(paths.contains(&"a.txt"));
        assert!(paths.contains(&"b.txt"));
        assert!(!paths.contains(&"c.txt"));
        assert!(
            app.snapshot
                .files
                .iter()
                .all(|entry| entry.section == Section::Review)
        );
        assert!(app.current_doc().is_some());
        app.set_scope(Scope::All);
        assert!(app.snapshot.files.iter().all(|entry| entry.path != "c.txt"));
        let _ = std::fs::remove_dir_all(&repo);
    }

    #[test]
    fn pager_loads_a_piped_patch() {
        let root = std::env::temp_dir().join(format!("dn-app-pager-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let raw = "diff --git a/sample.txt b/sample.txt\n--- a/sample.txt\n+++ b/sample.txt\n@@ -1,2 +1,2 @@\n one\n-two\n+three\n";
        let mut app = App::new_pager(&root, raw.to_string()).unwrap();
        assert!(app.pager);
        assert_eq!(app.snapshot.files.len(), 1);
        assert_eq!(app.snapshot.files[0].path, "sample.txt");
        assert!(app.current_doc().unwrap().lines.len() > 3);
        app.refresh().unwrap();
        assert_eq!(app.snapshot.files.len(), 1);
        app.poll_blame();
        assert!(app.blame.is_none());
        app.dispatch_action("toggle_view");
        assert_eq!(app.view, View::Review);
        app.dispatch_action("commit_info");
        assert_eq!(app.mode, Mode::Normal);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ignore_patterns_rounds_and_filters_hold_together() {
        let repo = scratch("ignore-round");
        std::fs::write(repo.join("keep.rs"), "one\n").unwrap();
        std::fs::write(repo.join("Cargo.lock"), "lock\n").unwrap();
        let mut app = App::new(&repo, None, None).unwrap();
        app.config.ignore = vec!["*.lock".to_string()];
        app.refresh().unwrap();
        assert!(
            app.snapshot
                .files
                .iter()
                .all(|entry| entry.path != "Cargo.lock")
        );
        assert!(
            app.snapshot
                .files
                .iter()
                .any(|entry| entry.path == "keep.rs")
        );

        let head = app.snapshot.head.clone();
        app.comments.add(
            crate::comments::Draft {
                path: "keep.rs".to_string(),
                section: Section::Untracked,
                side: crate::comments::Side::Right,
                line_no: 1,
                end_line: None,
                line_text: "one".to_string(),
                code: Vec::new(),
                content_hash: "h".to_string(),
                kind: crate::comments::Kind::Issue,
            },
            "rename this".to_string(),
        );
        assert!(app.send_ids().is_empty());
        assert_eq!(app.visible_comment_ids(), vec![1]);
        app.comment_filter = CommentFilter::Resolved;
        assert!(app.visible_comment_ids().is_empty());
        app.comment_filter = CommentFilter::All;

        app.record_send(&head, &[1], None);
        assert_eq!(app.session.rounds.len(), 1);
        app.step_round(0);
        assert_eq!(app.scope, Scope::Round);
        assert_eq!(app.scope_label(), "round 1/1");
        let _ = std::fs::remove_dir_all(&repo);
    }
}
