use crate::comments::{CommentStore, Draft, Side};
use crate::config::{Config, SendMode};
use crate::diff::{DiffDoc, LineKind};
use crate::git::{self, FileEntry, Section, Snapshot};
use crate::highlight::Token;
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
    Staged,
    Worktree,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::All => "all",
            Scope::Branch => "branch vs base",
            Scope::Staged => "staged",
            Scope::Worktree => "unstaged",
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
    PullPanel,
    CommandOutput,
    BranchInput,
    BasePicker,
    RenameInput,
    Loading,
    StashPicker,
    StashTitle,
    Visual,
}

type PendingComment = Draft;

pub enum PendingCommand {
    Shell { title: String, command: String },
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
    pub history_diff: Option<crate::diff::DiffDoc>,
    pub history_scroll: usize,
    pub branch_state: git::BranchState,
    pub command_title: String,
    pub command_output: String,
    pub branch_input: String,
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
    pub outside_repo: bool,
    pub visual_anchor: Option<usize>,
    pub tokens: HashMap<String, Vec<Vec<Token>>>,
    pub whole_file: bool,
    pub stashes: Vec<(String, String)>,
    pub stash_pick: usize,
    pub merge_state: Option<String>,
    pub conflict_count: usize,
    pub pulls: Vec<crate::pulls::Pull>,
    pub pull_pick: usize,
    pub pulls_error: Option<String>,
    pub pulls_fetcher: crate::pulls::Fetcher,
    pub blame: Option<git::Blame>,
    pub blame_visible: bool,
    pub blame_cache: HashMap<(String, usize), Option<git::Blame>>,
    pub pager: bool,
}

pub fn doc_key(entry: &FileEntry) -> String {
    format!("{}:{}", entry.path, entry.section.tag())
}

fn scoped(snapshot: Snapshot, sections: &[Section]) -> Snapshot {
    Snapshot {
        files: snapshot
            .files
            .into_iter()
            .filter(|entry| sections.contains(&entry.section))
            .collect(),
        head: snapshot.head,
    }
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
    pub fn new(repo: &Path, session: Option<String>, block: Option<String>) -> Result<App> {
        let root = git::root_in(repo).unwrap_or_else(|_| repo.to_path_buf());
        let comments = CommentStore::load(&root);
        let (config, warning) = Config::load();
        let split = config.split;
        let show_comments = config.show_comments;
        let mut app = App {
            repo: root,
            pending_job: None,
            config,
            snapshot: Snapshot {
                files: Vec::new(),
                head: String::new(),
            },
            docs: HashMap::new(),
            hashes: HashMap::new(),
            view: View::Git,
            scope: Scope::All,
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
            history_diff: None,
            history_scroll: 0,
            branch_state: git::BranchState::default(),
            command_title: String::new(),
            command_output: String::new(),
            branch_input: String::new(),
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
            whole_file: false,
            stashes: Vec::new(),
            stash_pick: 0,
            merge_state: None,
            conflict_count: 0,
            pulls: Vec::new(),
            pull_pick: 0,
            pulls_error: None,
            pulls_fetcher: crate::pulls::Fetcher::default(),
            blame: None,
            blame_visible: true,
            blame_cache: HashMap::new(),
            pager: false,
        };
        app.refresh()?;
        app.candidates = transport::candidates(
            &app.repo,
            &app.config.adapters,
            &app.config.agents,
            &app.config.new_tab_agent,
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

    fn load_pager(&mut self, raw: String) {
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
        let base_rev = git::merge_base(&self.repo, &self.config.base_branch)
            .unwrap_or_else(|_| self.config.base_branch.clone());
        self.snapshot = match self.scope {
            Scope::All => git::snapshot(&self.repo)?,
            Scope::Branch => git::snapshot_branch(&self.repo, &base_rev)?,
            Scope::Staged => scoped(git::snapshot(&self.repo)?, &[Section::Staged]),
            Scope::Worktree => scoped(
                git::snapshot(&self.repo)?,
                &[Section::Unstaged, Section::Untracked, Section::Unmerged],
            ),
        };
        self.docs.clear();
        self.hashes.clear();
        self.blame_cache.clear();
        self.blame = None;
        self.tokens.clear();
        let entries = self.snapshot.files.clone();
        for entry in &entries {
            let key = doc_key(entry);
            let context = if self.whole_file { 100_000 } else { 3 };
            let raw = git::diff_text(
                &self.repo,
                &entry.path,
                entry.section,
                context,
                &base_rev,
            )
            .unwrap_or_default();
            let mut doc = crate::diff::parse(&raw, &entry.path);
            if entry.section == Section::Unmerged {
                crate::diff::mark_conflicts(&mut doc);
            }
            let lines: Vec<String> = doc.lines.iter().map(|line| line.text.clone()).collect();
            self.tokens
                .insert(key.clone(), crate::highlight::highlight(&entry.path, &lines));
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
        let length = self
            .current_doc()
            .map(|doc| doc.lines.len())
            .unwrap_or(1);
        self.cursor = self.cursor.min(length.saturating_sub(1));
        Ok(())
    }

    fn guard(&self) -> bool {
        git::tree_token(&self.repo) == self.tree_token
    }

    fn report<T>(&mut self, result: Result<T>, success: &str) {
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
            Mode::PullPanel => self.handle_pull_panel(&pressed),
            Mode::CommandOutput => {
                if pressed == "Esc" || pressed == "q" || pressed == self.config.key("quit") {
                    self.mode = Mode::Normal;
                }
            }
            Mode::BranchInput => self.handle_branch_input(&pressed, key),
            Mode::BasePicker => self.handle_base_picker(&pressed),
            Mode::RenameInput => self.handle_rename_input(&pressed, key),
            Mode::StashPicker => self.handle_stash_picker(&pressed),
            Mode::StashTitle => self.handle_stash_title(&pressed),
            Mode::Visual => self.handle_visual(&pressed),
            Mode::Loading => {}
        }
    }

    fn handle_normal(&mut self, pressed: &str) {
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

    fn start_job(&mut self, label: String, job: Box<dyn FnOnce(&Path) -> Result<String> + Send>) {
        let repo = self.repo.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(job(&repo));
        });
        self.pending_job = Some((label, receiver));
    }

    fn poll_pending_job(&mut self) {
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

    pub fn execute_pending(&mut self) {
        if self.pending_job.is_some() {
            self.poll_pending_job();
            return;
        }
        let Some(command) = self.pending_command.take() else {
            self.mode = Mode::Normal;
            return;
        };
        match command {
            PendingCommand::Shell { title, command } => {
                self.command_title = format!("{}: {}", title, command);
                self.start_job(
                    title,
                    Box::new(move |repo: &Path| git::run_shell(repo, &command)),
                );
            }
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
                    let label = format!("discarded {}", path);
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

    fn handle_pending_g(&mut self, pressed: &str) {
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

    fn dispatch_action(&mut self, action: &str) {
        match action {
            "commit" => {
                self.input.clear();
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
            "scope_staged" => self.set_scope(Scope::Staged),
            "scope_worktree" => self.set_scope(Scope::Worktree),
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
            );
                self.pending_send = false;
                self.selected_target = 0;
                self.mode = Mode::TargetPicker;
            }
            "copy" => self.copy_payload(),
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
            "goto_file" => self.open_file_picker(),
            "focus_comments" => self.focus_comments(),
            "focus_pulls" => self.focus_pulls(),
            "edit_comment" => self.start_edit_comment(),
            "resend_comments" => self.resend_comments(),
            "history" => self.open_history(),
            "update_branch" => self.run_update(),
            "branchup" => self.open_branch_input(),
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
            "take_ours" => self.take_side(true),
            "take_theirs" => self.take_side(false),
            "continue_op" => self.run_op(true),
            "abort_op" => self.confirm_abort(),
            "next_conflict" => self.jump_conflict(1),
            "prev_conflict" => self.jump_conflict(-1),
            "stage_selection" => {
                if let Some(anchor) = self.visual_anchor {
                    self.queue(
                        PendingCommand::ApplySelection { start: anchor, end: self.cursor },
                        "staging selected lines",
                    );
                } else {
                    self.status = "press V to select lines first".to_string();
                }
            }
            _ => {}
        }
    }

    fn open_editor(&mut self, placement: transport::EditorPlacement) {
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

    fn start_edit_comment(&mut self) {
        let Some(entry) = self.current_file().cloned() else {
            self.status = "no file selected".to_string();
            return;
        };
        let line_no = self
            .current_doc()
            .and_then(|doc| doc.lines.get(self.cursor))
            .and_then(|line| line.new_no.or(line.old_no))
            .unwrap_or(0);
        let Some(comment) = self
            .comments
            .for_line(&entry.path, line_no)
            .first()
            .copied()
        else {
            self.focus_comments();
            return;
        };
        self.input = comment.text.clone();
        self.editing_id = Some(comment.id);
        self.pending_comment = None;
        self.mode = Mode::CommentInput;
    }

    fn resend_comments(&mut self) {
        let count = self.comments.resend_all();
        let _ = self.comments.save(&self.repo);
        self.status = if count == 0 {
            "no sent comments to resend".to_string()
        } else {
            format!("{} comment(s) queued again", count)
        };
    }

    fn open_history(&mut self) {
        self.history = git::log(&self.repo, 40).unwrap_or_default();
        self.history_pick = 0;
        self.update_history_diff();
        self.mode = Mode::History;
        if self.history.is_empty() {
            self.status = "no commits yet".to_string();
        }
    }

    fn update_history_diff(&mut self) {
        self.history_diff = self
            .history
            .get(self.history_pick)
            .and_then(|entry| git::commit_diff(&self.repo, &entry.sha).ok())
            .map(|raw| crate::diff::parse(&raw, "commit"));
    }

    fn handle_history(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == "q" || pressed == self.config.key("quit") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            if self.history_pick > 0 {
                self.history_pick -= 1;
                self.history_scroll = 0;
                self.update_history_diff();
            }
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            if self.history_pick + 1 < self.history.len() {
                self.history_pick += 1;
                self.history_scroll = 0;
                self.update_history_diff();
            }
            return;
        }
        if pressed == "J" {
            self.history_scroll = self.history_scroll.saturating_add(6);
            return;
        }
        if pressed == "K" {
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

    fn open_search(&mut self) {
        self.search_query.clear();
        self.search_hits.clear();
        self.search_pick = 0;
        self.mode = Mode::DiffSearch;
    }

    fn update_search(&mut self) {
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

    fn jump_to_match(&mut self) {
        if let Some(&index) = self.search_hits.get(self.search_pick) {
            self.cursor = index;
            self.status = format!(
                "match {} of {}",
                self.search_pick + 1,
                self.search_hits.len()
            );
        }
    }

    fn cycle_match(&mut self, delta: i32) {
        if self.search_hits.is_empty() {
            self.status = "no active search".to_string();
            return;
        }
        let length = self.search_hits.len() as i32;
        let current = self.search_pick as i32;
        self.search_pick = (current + delta).rem_euclid(length) as usize;
        self.jump_to_match();
    }

    fn handle_search(&mut self, pressed: &str, key: KeyEvent) {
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

    fn focus_comments(&mut self) {
        if self.comments.items.is_empty() {
            self.status = "no comments yet".to_string();
            return;
        }
        if self.comment_pick >= self.comments.items.len() {
            self.comment_pick = 0;
        }
        self.mode = Mode::CommentPanel;
        self.status = "comments: j/k select, m edit, d delete, Enter jump, Esc back"
            .to_string();
    }

    pub fn poll_pulls(&mut self) {
        if self.pager {
            return;
        }
        if let Some(result) = self.pulls_fetcher.poll() {
            match result {
                Ok(pulls) => {
                    if self.pull_pick >= pulls.len() {
                        self.pull_pick = pulls.len().saturating_sub(1);
                    }
                    self.pulls = pulls;
                    self.pulls_error = None;
                }
                Err(error) => self.pulls_error = Some(error),
            }
        }
        if self.pulls_fetcher.due() {
            self.pulls_fetcher.start();
        }
    }

    fn focus_pulls(&mut self) {
        if self.pulls.is_empty() {
            self.pulls_fetcher.force();
            self.status = match &self.pulls_error {
                Some(error) => format!("prs: {}", error),
                None if self.pulls_fetcher.loading() => "prs: loading".to_string(),
                None => "no open prs".to_string(),
            };
            return;
        }
        if self.pull_pick >= self.pulls.len() {
            self.pull_pick = 0;
        }
        self.mode = Mode::PullPanel;
        self.status = "prs: j/k select, Enter open in browser, y copy url, r refresh, Esc back"
            .to_string();
    }

    fn handle_pull_panel(&mut self, pressed: &str) {
        if pressed == "Esc"
            || pressed == "q"
            || pressed == self.config.key("cancel")
            || pressed == self.config.key("focus_pulls")
        {
            self.mode = Mode::Normal;
            return;
        }
        let length = self.pulls.len();
        if pressed == "Up" || pressed == self.config.key("up") {
            self.pull_pick = self.pull_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.pull_pick = (self.pull_pick + 1).min(length.saturating_sub(1));
            return;
        }
        if pressed == "r" || pressed == self.config.key("refresh") {
            self.pulls_fetcher.force();
            self.status = "refreshing prs".to_string();
            return;
        }
        let Some(pull) = self.pulls.get(self.pull_pick).cloned() else {
            self.mode = Mode::Normal;
            return;
        };
        if pressed == self.config.key("copy") {
            match transport::send(
                &Target::Clipboard,
                &pull.url,
                SendMode::Queue,
                &self.repo,
                &self.config,
            ) {
                Ok(message) => self.status = message,
                Err(error) => self.status = error.to_string(),
            }
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            match crate::pulls::open(&pull.url) {
                Ok(()) => {
                    self.status = format!("#{} {} opened", pull.number, pull.repo);
                    self.mode = Mode::Normal;
                }
                Err(error) => self.status = format!("open failed: {}", error),
            }
        }
    }

    fn handle_comment_panel(&mut self, pressed: &str) {
        if pressed == "Esc"
            || pressed == "q"
            || pressed == self.config.key("cancel")
            || pressed == self.config.key("focus_comments")
        {
            self.mode = Mode::Normal;
            return;
        }
        let length = self.comments.items.len();
        if pressed == "Up" || pressed == self.config.key("up") {
            self.comment_pick = self.comment_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.comment_pick = (self.comment_pick + 1).min(length.saturating_sub(1));
            return;
        }
        let Some(comment) = self.comments.items.get(self.comment_pick).cloned() else {
            self.mode = Mode::Normal;
            return;
        };
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            if let Some(index) = self
                .snapshot
                .files
                .iter()
                .position(|entry| entry.path == comment.path)
            {
                self.selected = index;
                self.cursor = 0;
            }
            self.mode = Mode::Normal;
            self.status = format!("jumped to {}", comment.path);
            return;
        }
        if pressed == self.config.key("edit_comment") {
            self.input = comment.text.clone();
            self.editing_id = Some(comment.id);
            self.pending_comment = None;
            self.mode = Mode::CommentInput;
            return;
        }
        if pressed == self.config.key("delete") {
            self.comments.items.retain(|item| item.id != comment.id);
            let _ = self.comments.save(&self.repo);
            self.comment_pick = self.comment_pick.min(self.comments.items.len().saturating_sub(1));
            self.status = "comment deleted".to_string();
            if self.comments.items.is_empty() {
                self.mode = Mode::Normal;
            }
            return;
        }
        self.handle_normal(pressed);
    }

    fn open_base_picker(&mut self) {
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

    fn handle_base_picker(&mut self, pressed: &str) {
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

    fn open_rename_input(&mut self) {
        self.rename_input.clear();
        self.mode = Mode::RenameInput;
    }

    fn handle_rename_input(&mut self, pressed: &str, key: KeyEvent) {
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

    fn reject_detached(&mut self) -> bool {
        if git::is_detached(&self.repo) {
            self.status = "detached HEAD: switch to a branch first".to_string();
            true
        } else {
            false
        }
    }

    fn confirm_push(&mut self) {
        if self.reject_detached() {
            return;
        }
        self.confirm_action = Some("push".to_string());
        self.mode = Mode::Confirm;
        self.status = format!("Push {}?", self.branch_state.current);
    }

    fn confirm_pull(&mut self) {
        if self.reject_detached() {
            return;
        }
        self.confirm_action = Some("pull".to_string());
        self.mode = Mode::Confirm;
        self.status = format!("Pull into {}?", self.branch_state.current);
    }

    fn confirm_force_push(&mut self) {
        if self.reject_detached() {
            return;
        }
        self.confirm_action = Some("force_push".to_string());
        self.mode = Mode::Confirm;
        self.status = format!(
            "Force-with-lease push {}? Verify remote state first",
            self.branch_state.current
        );
    }

    fn open_branch_input(&mut self) {
        self.branch_input.clear();
        self.mode = Mode::BranchInput;
    }

    fn handle_branch_input(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Backspace" {
            self.branch_input.pop();
            return;
        }
        if pressed == "C-u" {
            self.branch_input.clear();
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let name = self.branch_input.trim().to_string();
            self.mode = Mode::Normal;
            if name.is_empty() {
                self.status = "branch name is empty".to_string();
                return;
            }
            let command = self
                .config
                .branchup_command
                .replace("{branch}", &name)
                .replace("{base}", &self.config.base_branch);
            self.run_command("branchup", &command);
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT)
            {
                self.branch_input.push(character);
            }
    }

    fn run_update(&mut self) {
        let command = self
            .config
            .update_command
            .replace("{base}", &self.config.base_branch);
        self.run_command("git_update", &command);
    }

    fn run_command(&mut self, title: &str, template: &str) {
        let mut command = template.to_string();
        for token in ["{update_script}", "{branchup_script}"] {
            if let Some(path) = crate::scripts::command_path(token) {
                command = command.replace(token, &crate::transport::shell_quote(&path.display().to_string()));
            }
        }
        self.queue(
            PendingCommand::Shell { title: title.to_string(), command },
            &format!("running {}", title),
        );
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

    fn cursor_line(&self) -> Option<(String, usize)> {
        let entry = self.current_file()?;
        let doc = self.current_doc()?;
        let line = doc.lines.get(self.cursor)?;
        let number = line.new_no.or(line.old_no)?;
        Some((entry.path.clone(), number))
    }

    fn lookup_blame(&mut self, path: &str, number: usize) -> Option<git::Blame> {
        let key = (path.to_string(), number);
        if let Some(cached) = self.blame_cache.get(&key) {
            return cached.clone();
        }
        let computed = git::blame_line(&self.repo, path, number);
        self.blame_cache.insert(key, computed.clone());
        computed
    }

    fn set_scope(&mut self, scope: Scope) {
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
    fn open_commit_info(&mut self) {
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

    fn move_cursor(&mut self, delta: i32) {
        let length = self.current_doc().map(|doc| doc.lines.len()).unwrap_or(1);
        if delta > 0 {
            self.cursor = (self.cursor + 1).min(length.saturating_sub(1));
        } else {
            self.cursor = self.cursor.saturating_sub(1);
        }
    }

    fn move_file(&mut self, delta: i32) {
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

    fn jump_hunk(&mut self, delta: i32) {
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

    fn open_comment(&mut self) {
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        let key = doc_key(&entry);
        let Some(doc) = self.docs.get(&key) else {
            return;
        };
        let selection = self.visual_anchor.map(|anchor| (anchor, self.cursor));
        let low = selection.map(|(a, b)| a.min(b)).unwrap_or(self.cursor);
        let high = selection.map(|(a, b)| a.max(b)).unwrap_or(self.cursor);
        let is_content = |index: usize| {
            doc.lines
                .get(index)
                .is_some_and(|line| line.kind != LineKind::Header && line.kind != LineKind::Hunk)
        };
        let target = (low..=high)
            .find(|index| is_content(*index))
            .or_else(|| (0..doc.lines.len()).find(|index| is_content(*index)));
        let Some(target) = target else {
            self.status = "this file has no content lines to comment on".to_string();
            self.visual_anchor = None;
            self.mode = Mode::Normal;
            return;
        };
        let line = &doc.lines[target];
        let side = if line.kind == LineKind::Remove {
            Side::Left
        } else {
            Side::Right
        };
        let line_no = line.new_no.or(line.old_no).unwrap_or(0);
        let (range_end, mut code) = selection
            .map(|(anchor, cursor)| self.range_details(doc, anchor, cursor))
            .unwrap_or((None, vec![line.text.clone()]));
        if code.is_empty() {
            code.push(line.text.clone());
        }
        self.pending_comment = Some(Draft {
            path: entry.path.clone(),
            section: entry.section,
            side,
            line_no,
            end_line: range_end,
            line_text: line.text.clone(),
            code,
            content_hash: self.hashes.get(&key).cloned().unwrap_or_default(),
        });
        self.editing_id = None;
        self.visual_anchor = None;
        self.input.clear();
        self.mode = Mode::CommentInput;
    }

    fn delete_comment(&mut self) {
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        let key = doc_key(&entry);
        let line_no = self
            .docs
            .get(&key)
            .and_then(|doc| doc.lines.get(self.cursor))
            .and_then(|line| line.new_no.or(line.old_no))
            .unwrap_or(0);
        self.comments.items.retain(|comment| {
            !(comment.path == entry.path
                && (comment.line_no == line_no
                    || comment.end_line.is_some_and(|end| {
                        (comment.line_no.min(end)..=comment.line_no.max(end)).contains(&line_no)
                    })))
        });
        let _ = self.comments.save(&self.repo);
        self.status = "comment removed".to_string();
    }

    fn open_send_picker(&mut self) {
        if self.comments.unsent().is_empty() {
            self.status = "no unsent comments".to_string();
            return;
        }
        self.candidates = transport::candidates(
                &self.repo,
                &self.config.adapters,
                &self.config.agents,
                &self.config.new_tab_agent,
            );
        if self.candidates.is_empty() {
            self.status = "no agent detected; copy with y".to_string();
            return;
        }
        self.selected_target = 0;
        self.pending_send = true;
        self.mode = Mode::TargetPicker;
    }

    fn deliver(&mut self, target: &Target) {
        let payload = self.comments.payload();
        match transport::send(
            target,
            &payload,
            self.config.send_mode.clone(),
            &self.repo,
            &self.config,
        ) {
            Ok(message) => {
                self.comments.mark_sent();
                let _ = self.comments.save(&self.repo);
                self.status = message;
            }
            Err(error) => self.status = format!("send failed: {}", error),
        }
    }

    fn send_new_tab(&mut self) {
        if self.comments.unsent().is_empty() {
            self.status = "no unsent comments".to_string();
            return;
        }
        let payload = self.comments.payload();
        match transport::send(
            &Target::NewTab,
            &payload,
            SendMode::Submit,
            &self.repo,
            &self.config,
        ) {
            Ok(message) => {
                self.comments.mark_sent();
                let _ = self.comments.save(&self.repo);
                self.status = message;
            }
            Err(error) => self.status = format!("new tab failed: {}", error),
        }
    }

    fn copy_payload(&mut self) {
        let payload = if self.comments.unsent().is_empty() {
            self.comments.payload_all()
        } else {
            self.comments.payload()
        };
        match transport::send(
            &Target::Clipboard,
            &payload,
            SendMode::Queue,
            &self.repo,
            &self.config,
        ) {
            Ok(message) => self.status = message,
            Err(error) => self.status = error.to_string(),
        }
    }

    fn reject_bulk_index_op(&mut self, action: &str) -> bool {
        let conflicts = git::conflict_count(&self.repo);
        if conflicts == 0 {
            return false;
        }
        self.status = format!(
            "{} would touch {} unmerged path(s): resolve them first (ga marks one resolved, gx aborts)",
            action, conflicts
        );
        true
    }

    fn stage_all(&mut self) {
        if self.reject_bulk_index_op("staging all") {
            return;
        }
        self.confirm_action = Some("stage_all".to_string());
        self.mode = Mode::Confirm;
        self.status = format!(
            "Stage all {} files? Enter confirms, Esc cancels",
            self.snapshot.files.len()
        );
    }

    fn unstage_all(&mut self) {
        if self.reject_bulk_index_op("unstaging all") {
            return;
        }
        self.confirm_action = Some("unstage_all".to_string());
        self.mode = Mode::Confirm;
        self.status = format!(
            "Unstage all {} files? Enter confirms, Esc cancels",
            self.snapshot.files.len()
        );
    }

    fn stage(&mut self, hunk: bool) {
        if !self.guard() {
            self.status = "tree changed since render; press gr to refresh".to_string();
            return;
        }
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        let key = doc_key(&entry);
        if hunk {
            if entry.section == Section::Untracked {
                self.status = "use ga to stage new files".to_string();
                return;
            }
            if entry.section == Section::Unmerged {
                self.status = "hunk staging does not work on conflicts; press ga to mark resolved"
                    .to_string();
                return;
            }
            let patch = self.docs.get(&key).and_then(|doc| {
                let index = doc.lines.get(self.cursor).map(|line| line.hunk).unwrap_or(0);
                crate::diff::patch_for_hunk(doc, index)
            });
            let Some(patch) = patch else {
                self.status = "no hunk under cursor".to_string();
                return;
            };
            self.report(git::stage_hunk(&self.repo, &patch), "hunk staged");
            return;
        }
        if entry.section == Section::Staged {
            self.status = "already staged".to_string();
            return;
        }
        let success = if entry.section == Section::Unmerged {
            "conflict marked resolved"
        } else {
            "file staged"
        };
        self.report(git::stage_file(&self.repo, &entry.path), success);
    }

    fn unstage(&mut self) {
        if !self.guard() {
            self.status = "tree changed since render; press gr to refresh".to_string();
            return;
        }
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        if entry.section != Section::Staged {
            self.status = "file is not staged".to_string();
            return;
        }
        self.report(git::unstage_file(&self.repo, &entry.path), "file unstaged");
    }

    fn discard(&mut self) {
        if !self.guard() {
            self.status = "tree changed since render; press gr to refresh".to_string();
            return;
        }
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        let untracked = entry.section == Section::Untracked;
        if entry.section == Section::Staged {
            self.status = "file is staged; press gu to unstage it first".to_string();
            return;
        }
        if entry.section == Section::Unmerged {
            self.status = "resolve the conflict first (ga marks it resolved, gx aborts)".to_string();
            return;
        }
        self.confirm_action = Some(format!("discard:{}:{}", untracked as u8, entry.path));
        self.mode = Mode::Confirm;
        self.status = format!(
            "Discard all changes to {}? Enter confirms, Esc cancels",
            entry.path
        );
    }

    fn do_commit(&mut self, message: String) {
        if message.trim().is_empty() {
            self.status = "commit message is empty".to_string();
            self.mode = Mode::Normal;
            return;
        }
        self.report(git::commit(&self.repo, message.trim()), "committed");
        self.mode = Mode::Normal;
        self.input.clear();
        self.confirm_action = None;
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
            Mode::BranchInput => {
                let clean = text.replace(['\r', '\n'], "");
                self.branch_input.push_str(&clean);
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

    fn open_file_picker(&mut self) {
        self.file_query.clear();
        self.file_pick = 0;
        self.mode = Mode::FilePicker;
        self.update_file_matches();
    }

    fn update_file_matches(&mut self) {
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

    fn handle_file_picker(&mut self, pressed: &str, key: KeyEvent) {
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
            self.file_pick = (self.file_pick + 1)
                .min(self.file_matches.len().saturating_sub(1));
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

    fn is_newline_key(key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Enter => key.modifiers.intersects(
                KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL,
            ),
            KeyCode::Char('j') => key.modifiers.contains(KeyModifiers::CONTROL),
            KeyCode::Char('\n') | KeyCode::Char('\r') => true,
            _ => false,
        }
    }

    fn handle_input(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            self.input.clear();
            self.pending_comment = None;
            self.editing_id = None;
            return;
        }
        if Self::is_newline_key(key)
            || pressed == "S-Enter"
            || pressed == self.config.key("newline")
        {
            if self.mode == Mode::CommentInput || self.mode == Mode::CommitInput {
                self.input.push('\n');
            }
            return;
        }
        if pressed == "C-u" {
            self.input.clear();
            return;
        }
        if pressed == "Backspace" {
            self.input.pop();
            return;
        }
        if let KeyCode::Char(character) = key.code
            && !key.modifiers.contains(KeyModifiers::CONTROL) {
                self.input.push(character);
                return;
            }
        if pressed != "Enter" && pressed != self.config.key("confirm") {
            return;
        }
        if self.mode == Mode::CommentInput {
            if let Some(id) = self.editing_id.take() {
                if !self.input.trim().is_empty() {
                    self.comments.edit_text(id, self.input.trim().to_string());
                    let _ = self.comments.save(&self.repo);
                    self.status = "comment updated".to_string();
                }
                self.mode = Mode::Normal;
                self.input.clear();
                return;
            }
            if let Some(draft) = self.pending_comment.take()
                && !self.input.trim().is_empty() {
                    self.comments.add(draft, self.input.trim().to_string());
                    let _ = self.comments.save(&self.repo);
                    self.status = "comment added".to_string();
                }
            self.mode = Mode::Normal;
            self.input.clear();
            return;
        }
        let message = self.input.clone();
        let conflicts = git::conflict_count(&self.repo);
        if conflicts > 0 {
            self.status = format!(
                "{} unmerged path(s); press g then o/t to pick a side, k to continue, x to abort",
                conflicts
            );
            self.mode = Mode::Normal;
            return;
        }
        if !self.guard() {
            self.confirm_action = Some(format!("commit:{}", message));
            self.mode = Mode::Confirm;
            self.status = "tree changed since render; Enter commits anyway".to_string();
            return;
        }
        self.do_commit(message);
    }

    fn handle_target_picker(&mut self, pressed: &str) {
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
            self.selected_target = (self.selected_target + 1)
                .min(self.candidates.len().saturating_sub(1));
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

    fn handle_confirm(&mut self, pressed: &str) {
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
            if action == "abort_op" {
                self.run_op(false);
                return;
            }
            let (command, label) = match action.as_str() {
                "stage_all" => (PendingCommand::StageAll, "staging all files"),
                "unstage_all" => (PendingCommand::UnstageAll, "unstaging all files"),
                "pull" => (PendingCommand::Pull, "pulling from upstream"),
                "push" => (PendingCommand::Push { force: false }, "pushing to origin"),
                "force_push" => (PendingCommand::Push { force: true }, "force-with-lease pushing to origin"),
                _ => {
                    if let Some(name) = action.strip_prefix("rename:") {
                        (PendingCommand::Rename { name: name.to_string() }, "renaming branch")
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

    fn start_visual(&mut self) {
        let Some(doc) = self.current_doc() else {
            self.status = "no diff to select".to_string();
            return;
        };
        let content = |index: usize| {
            doc.lines
                .get(index)
                .is_some_and(|line| !matches!(line.kind, LineKind::Header | LineKind::Hunk))
        };
        if !content(self.cursor)
            && let Some(index) = (self.cursor..doc.lines.len()).find(|index| content(*index)) {
                self.cursor = index;
            }
        self.visual_anchor = Some(self.cursor);
        self.mode = Mode::Visual;
        self.selection_status();
    }

    fn range_details(&self, doc: &DiffDoc, anchor: usize, cursor: usize) -> (Option<usize>, Vec<String>) {
        let low = anchor.min(cursor);
        let high = anchor.max(cursor);
        let mut numbers = Vec::new();
        let mut code = Vec::new();
        for line in &doc.lines[low..=high.min(doc.lines.len().saturating_sub(1))] {
            if matches!(line.kind, LineKind::Header | LineKind::Hunk) {
                continue;
            }
            if let Some(number) = line.new_no.or(line.old_no) {
                numbers.push(number);
            }
            code.push(line.text.clone());
        }
        let end = numbers.last().copied();
        (end, code)
    }

    fn selection_status(&mut self) {
        let Some(doc) = self.current_doc() else {
            return;
        };
        let Some(anchor) = self.visual_anchor else {
            return;
        };
        let low = anchor.min(self.cursor);
        let high = anchor.max(self.cursor).min(doc.lines.len().saturating_sub(1));
        let mut numbers = Vec::new();
        for line in &doc.lines[low..=high] {
            if matches!(line.kind, LineKind::Header | LineKind::Hunk) {
                continue;
            }
            if let Some(number) = line.new_no.or(line.old_no) {
                numbers.push(number);
            }
        }
        let label = match (numbers.first(), numbers.last()) {
            (Some(first), Some(last)) if first != last => format!("lines {}-{}", first, last),
            (Some(first), _) => format!("line {}", first),
            _ => "no changed lines".to_string(),
        };
        self.status = format!(
            "{} selected  ·  j/k extend  ·  A stage  ·  c comment  ·  Esc cancel",
            label
        );
    }

    fn handle_visual(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") || pressed == self.config.key("visual_select") {
            self.visual_anchor = None;
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.move_cursor(-1);
            self.selection_status();
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.move_cursor(1);
            self.selection_status();
            return;
        }
        if pressed == self.config.key("stage_selection") {
            if let Some(anchor) = self.visual_anchor {
                let end = self.cursor;
                self.visual_anchor = None;
                self.mode = Mode::Normal;
                self.queue(PendingCommand::ApplySelection { start: anchor, end }, "staging selected lines");
            }
            return;
        }
        if pressed == self.config.key("comment") {
            self.open_comment();
        }
    }

    fn apply_selection(&mut self, start: usize, end: usize) {
        if !self.guard() {
            self.status = "tree changed since render; press gr to refresh".to_string();
            return;
        }
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        if entry.section != Section::Unstaged {
            self.status = "line staging works on unstaged changes".to_string();
            return;
        }
        let key = doc_key(&entry);
        let patch = self
            .docs
            .get(&key)
            .and_then(|doc| crate::diff::patch_for_selection(doc, start, end));
        let Some(patch) = patch else {
            self.status = "selection has no changed lines".to_string();
            return;
        };
        self.report(git::stage_patch(&self.repo, &patch, true), "selected lines staged");
    }

    fn resolved(&mut self, result: Result<()>, success: &str) {
        let status = match &result {
            Ok(_) => success.to_string(),
            Err(error) => error.to_string(),
        };
        let _ = self.refresh();
        self.status = status;
    }

    fn take_side(&mut self, ours: bool) {
        if !self.guard() {
            self.status = "tree changed since render; press gr to refresh".to_string();
            return;
        }
        let Some(entry) = self.current_file().cloned() else {
            return;
        };
        if entry.section != Section::Unmerged {
            self.status = "this file has no conflicts".to_string();
            return;
        }
        let label = if ours { "kept ours" } else { "kept theirs" };
        self.resolved(
            git::checkout_side(&self.repo, &entry.path, ours),
            &format!("{} {}", entry.path, label),
        );
    }

    fn confirm_abort(&mut self) {
        if git::current_op(&self.repo).is_none() {
            self.status = "no merge, rebase, cherry-pick, or revert in progress".to_string();
            return;
        }
        self.confirm_action = Some("abort_op".to_string());
        self.mode = Mode::Confirm;
        self.status = "Abort? Conflict resolutions in the working tree are lost".to_string();
    }

    fn run_op(&mut self, cont: bool) {
        let Some(op) = git::current_op(&self.repo) else {
            self.status = "no merge, rebase, cherry-pick, or revert in progress".to_string();
            return;
        };
        let label = op.label(&self.repo);
        let result = if cont {
            git::continue_op(&self.repo)
        } else {
            git::abort_op(&self.repo)
        };
        let done = if cont {
            format!("{} continued", label)
        } else {
            format!("{} aborted", label)
        };
        self.resolved(result, &done);
    }

    fn jump_conflict(&mut self, delta: i32) {
        let positions: Vec<usize> = self
            .current_doc()
            .map(|doc| {
                doc.lines
                    .iter()
                    .enumerate()
                    .filter(|(_, line)| line.kind == LineKind::Conflict)
                    .map(|(index, _)| index)
                    .collect()
            })
            .unwrap_or_default();
        if positions.is_empty() {
            self.status = "no conflict markers in this file".to_string();
            return;
        }
        let target = if delta > 0 {
            positions.iter().find(|&&item| item > self.cursor)
        } else {
            positions.iter().rev().find(|&&item| item < self.cursor)
        };
        if let Some(&position) = target {
            self.cursor = position;
        }
    }

    fn open_stash_title(&mut self) {
        self.input.clear();
        self.mode = Mode::StashTitle;
        self.status = "stash title: type a message, Enter to stash (Esc cancels)".to_string();
    }

    fn handle_stash_title(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            self.input.clear();
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let title = self.input.trim().to_string();
            self.input.clear();
            self.queue(PendingCommand::StashPush { title }, "stashing changes");
            return;
        }
        if pressed == "Backspace" {
            self.input.pop();
            return;
        }
        let mut characters = pressed.chars();
        if let (Some(character), None) = (characters.next(), characters.next()) {
            self.input.push(character);
        }
    }

    fn open_stash_picker(&mut self) {
        self.stashes = git::stash_list(&self.repo);
        if self.stashes.is_empty() {
            self.status = "no stashes".to_string();
            return;
        }
        self.stash_pick = 0;
        self.mode = Mode::StashPicker;
        self.status = "choose a stash to pop: j/k, Enter, Esc".to_string();
    }

    fn handle_stash_picker(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.stash_pick = self.stash_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.stash_pick = (self.stash_pick + 1).min(self.stashes.len().saturating_sub(1));
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            if let Some((reference, _)) = self.stashes.get(self.stash_pick).cloned() {
                self.queue(PendingCommand::StashPop { reference }, "popping stash");
            } else {
                self.mode = Mode::Normal;
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::LineKind;
    use std::process::Command;

    fn scratch(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("dn-app-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        for args in [
            vec!["init", "-q"],
            vec!["config", "user.email", "t@t"],
            vec!["config", "user.name", "Reviewer"],
        ] {
            Command::new("git").args(&args).current_dir(&path).status().unwrap();
        }
        std::fs::write(path.join("a.txt"), "l1\nl2\nl3\nl4\nl5\nl6\n").unwrap();
        Command::new("git").args(["add", "."]).current_dir(&path).status().unwrap();
        Command::new("git")
            .args(["commit", "-qm", "seed"])
            .current_dir(&path)
            .status()
            .unwrap();
        path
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
        app.set_scope(Scope::Staged);
        assert_eq!(app.snapshot.files.len(), 1);
        assert_eq!(app.snapshot.files[0].section, Section::Staged);
        app.set_scope(Scope::Worktree);
        assert!(app.snapshot.files.is_empty());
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
        let git = |args: &[&str]| Command::new("git").args(args).current_dir(&repo).status().unwrap();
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
        assert!(app.snapshot.files.iter().all(|entry| entry.section == Section::Review));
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
}
