use crate::app::*;
use crate::git::{self, Section};

impl App {
    pub(crate) fn reject_detached(&mut self) -> bool {
        if git::is_detached(&self.repo) {
            self.status = "detached HEAD: switch to a branch first".to_string();
            true
        } else {
            false
        }
    }

    pub(crate) fn confirm_push(&mut self) {
        if self.reject_detached() {
            return;
        }
        self.confirm_action = Some("push".to_string());
        self.mode = Mode::Confirm;
        self.status = format!("Push {}?", self.branch_state.current);
    }

    pub(crate) fn confirm_pull(&mut self) {
        if self.reject_detached() {
            return;
        }
        self.confirm_action = Some("pull".to_string());
        self.mode = Mode::Confirm;
        self.status = format!("Pull into {}?", self.branch_state.current);
    }

    pub(crate) fn confirm_force_push(&mut self) {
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

    pub(crate) fn reject_bulk_index_op(&mut self, action: &str) -> bool {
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

    pub(crate) fn stage_all(&mut self) {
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

    pub(crate) fn unstage_all(&mut self) {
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

    pub(crate) fn stage(&mut self, hunk: bool) {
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
                let index = doc
                    .lines
                    .get(self.cursor)
                    .map(|line| line.hunk)
                    .unwrap_or(0);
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

    pub(crate) fn unstage(&mut self) {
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

    pub(crate) fn discard(&mut self) {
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
            self.status =
                "resolve the conflict first (ga marks it resolved, gx aborts)".to_string();
            return;
        }
        self.confirm_action = Some(format!("discard:{}:{}", untracked as u8, entry.path));
        self.mode = Mode::Confirm;
        self.status = format!(
            "Discard all changes to {}? Enter confirms, Esc cancels",
            entry.path
        );
    }

    pub(crate) fn do_commit(&mut self, message: String) {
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

    pub(crate) fn open_stash_title(&mut self) {
        self.input.clear();
        self.mode = Mode::StashTitle;
        self.status = "stash title: type a message, Enter to stash (Esc cancels)".to_string();
    }

    pub(crate) fn handle_stash_title(&mut self, pressed: &str) {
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

    pub(crate) fn open_stash_picker(&mut self) {
        self.stashes = git::stash_list(&self.repo);
        if self.stashes.is_empty() {
            self.status = "no stashes".to_string();
            return;
        }
        self.stash_pick = 0;
        self.mode = Mode::StashPicker;
        self.status = "choose a stash to pop: j/k, Enter, Esc".to_string();
    }

    pub(crate) fn handle_stash_picker(&mut self, pressed: &str) {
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

    pub(crate) fn restore_discard(&mut self) {
        let Some(undo) = self.session.undo.clone() else {
            self.status = "nothing to restore".to_string();
            return;
        };
        let path = undo.path.clone();
        match git::restore_backup(&self.repo, &undo.backup, &path) {
            Ok(()) => {
                self.session.undo = None;
                self.save_session();
                self.report(Ok::<(), anyhow::Error>(()), &format!("restored {}", path));
            }
            Err(error) => self.status = format!("restore failed: {}", error),
        }
    }

    pub(crate) fn open_worktree_picker(&mut self) {
        self.worktrees = git::worktree_list(&self.repo);
        if self.worktrees.len() <= 1 {
            self.status = "no other worktrees for this repository".to_string();
            return;
        }
        self.worktree_pick = 0;
        self.mode = Mode::WorktreePicker;
        self.status = "worktrees: j/k select, Enter switches, Esc cancels".to_string();
    }

    pub(crate) fn handle_worktree_picker(&mut self, pressed: &str) {
        if pressed == "Esc" || pressed == self.config.key("cancel") || pressed == "q" {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == "Up" || pressed == self.config.key("up") {
            self.worktree_pick = self.worktree_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.worktree_pick =
                (self.worktree_pick + 1).min(self.worktrees.len().saturating_sub(1));
            return;
        }
        if pressed == "Enter" || pressed == self.config.key("confirm") {
            let Some((path, branch)) = self.worktrees.get(self.worktree_pick).cloned() else {
                self.mode = Mode::Normal;
                return;
            };
            self.mode = Mode::Normal;
            self.switch_worktree(&path, &branch);
        }
    }

    fn switch_worktree(&mut self, path: &str, branch: &str) {
        let target = std::path::PathBuf::from(path);
        if git::root_in(&target).is_err() {
            self.status = format!("{} is not a git worktree", path);
            return;
        }
        self.save_session();
        self.repo = target;
        self.session = crate::session::Session::load(&self.repo);
        self.comments = crate::comments::CommentStore::load(&self.repo);
        self.selected_comments.clear();
        self.round_pick = 0;
        self.selected = 0;
        self.cursor = 0;
        self.h_scroll = 0;
        self.blame_cache.clear();
        self.tree_token.clear();
        match self.refresh() {
            Ok(()) => self.status = format!("worktree {} ({})", path, branch),
            Err(error) => self.status = error.to_string(),
        }
    }
}
