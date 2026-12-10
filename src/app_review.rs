use crate::app::*;
use crate::comments::{CommentStore, Draft, Side};
use crate::config::SendMode;
use crate::diff::{DiffDoc, LineKind, patch_for_selection};
use crate::git::{self, Section};
use crate::transport::{self, Target};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub(crate) fn start_edit_comment(&mut self) {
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

    pub(crate) fn resend_comments(&mut self) {
        let count = self.comments.resend_all();
        let _ = self.comments.save(&self.repo);
        self.status = if count == 0 {
            "no sent comments to resend".to_string()
        } else {
            format!("{} comment(s) queued again", count)
        };
    }

    pub(crate) fn focus_comments(&mut self) {
        if self.comments.items.is_empty() {
            self.status = "no comments yet".to_string();
            return;
        }
        if self.comment_pick >= self.visible_comment_ids().len() {
            self.comment_pick = 0;
        }
        self.mode = Mode::CommentPanel;
        self.status =
            "comments: j/k select · Space pick · f filter · m edit · d delete · Enter jump"
                .to_string();
    }

    pub(crate) fn handle_comment_panel(&mut self, pressed: &str) {
        if pressed == "Esc"
            || pressed == "q"
            || pressed == self.config.key("cancel")
            || pressed == self.config.key("focus_comments")
        {
            self.mode = Mode::Normal;
            return;
        }
        if pressed == self.config.key("filter_comments") {
            self.comment_filter = self.comment_filter.next();
            self.comment_pick = 0;
            self.status = format!("comments: {} only", self.comment_filter.label());
            return;
        }
        let visible = self.visible_comment_ids();
        if pressed == "Up" || pressed == self.config.key("up") {
            self.comment_pick = self.comment_pick.saturating_sub(1);
            return;
        }
        if pressed == "Down" || pressed == self.config.key("down") {
            self.comment_pick = (self.comment_pick + 1).min(visible.len().saturating_sub(1));
            return;
        }
        if pressed == " " {
            if let Some(id) = visible.get(self.comment_pick).copied()
                && self.comments.get(id).is_some()
            {
                if self.selected_comments.remove(&id) {
                    self.status = format!("comment {} unselected", id);
                } else {
                    self.selected_comments.insert(id);
                    self.status = format!(
                        "comment {} picked · {} picked · s sends only these",
                        id,
                        self.selected_comments.len()
                    );
                }
            }
            return;
        }
        let Some(comment) = visible
            .get(self.comment_pick)
            .and_then(|id| self.comments.get(*id))
            .cloned()
        else {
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
            self.selected_comments.remove(&comment.id);
            let _ = self.comments.save(&self.repo);
            let remaining = self.visible_comment_ids().len();
            self.comment_pick = self.comment_pick.min(remaining.saturating_sub(1));
            self.status = "comment deleted".to_string();
            if remaining == 0 {
                self.mode = Mode::Normal;
            }
            return;
        }
        self.handle_normal(pressed);
    }

    pub(crate) fn visible_comment_ids(&self) -> Vec<u64> {
        self.comments
            .items
            .iter()
            .filter(|comment| self.comment_filter.matches(comment))
            .map(|comment| comment.id)
            .collect()
    }

    pub(crate) fn cycle_comment_filter(&mut self) {
        self.comment_filter = self.comment_filter.next();
        self.comment_pick = 0;
        self.status = format!(
            "comment filter: {} ({} shown)",
            self.comment_filter.label(),
            self.visible_comment_ids().len()
        );
    }

    pub(crate) fn open_file_comment(&mut self) {
        let Some(entry) = self.current_file().cloned() else {
            self.status = "no file selected".to_string();
            return;
        };
        let key = doc_key(&entry);
        self.pending_comment = Some(Draft {
            path: entry.path.clone(),
            section: entry.section,
            side: Side::Right,
            line_no: 0,
            end_line: None,
            line_text: String::new(),
            code: Vec::new(),
            content_hash: String::new(),
            kind: crate::comments::Kind::Note,
        });
        self.editing_id = None;
        self.visual_anchor = None;
        self.input.clear();
        self.status = "file-level comment: Enter saves, C-t changes kind".to_string();
        let _ = key;
        self.mode = Mode::CommentInput;
    }

    pub(crate) fn send_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self.selected_comments.iter().copied().collect();
        ids.sort_unstable();
        ids
    }

    pub(crate) fn finish_if_waiting(&mut self, payload: &str) {
        if !self.wait_send {
            return;
        }
        self.sent_payload = Some(payload.to_string());
        self.should_quit = true;
    }

    pub(crate) fn open_comment(&mut self) {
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
            kind: crate::comments::Kind::Note,
        });
        self.editing_id = None;
        self.visual_anchor = None;
        self.input.clear();
        self.mode = Mode::CommentInput;
    }

    pub(crate) fn delete_comment(&mut self) {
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

    pub(crate) fn open_send_picker(&mut self) {
        if self.comments.unsent_selected(&self.send_ids()).is_empty() {
            self.status = if self.selected_comments.is_empty() {
                "no unsent comments".to_string()
            } else {
                "the picked comments are already sent; Space deselects them".to_string()
            };
            return;
        }
        self.candidates = transport::candidates(
            &self.repo,
            &self.config.adapters,
            &self.config.agents,
            &self.config.new_tab_agent,
            &self.config.spawn_command,
        );
        if self.candidates.is_empty() {
            self.status = "no agent detected; copy with y".to_string();
            return;
        }
        self.selected_target = 0;
        self.pending_send = true;
        self.mode = Mode::TargetPicker;
    }

    pub(crate) fn deliver(&mut self, target: &Target) {
        let ids = self.send_ids();
        let payload = self.comments.payload_of(&ids);
        match transport::send(
            target,
            &payload,
            self.config.send_mode.clone(),
            &self.repo,
            &self.config,
        ) {
            Ok(message) => {
                let sha = self.snapshot.head.clone();
                let json = CommentStore::payload_json(&self.comments.unsent_selected(&ids));
                self.comments.mark_ids_sent(&sha, &ids);
                self.record_send(&sha, &ids, json);
                let _ = self.comments.save(&self.repo);
                self.selected_comments.clear();
                self.status = message;
                self.finish_if_waiting(&payload);
            }
            Err(error) => self.status = format!("send failed: {}", error),
        }
    }

    pub(crate) fn send_new_tab(&mut self) {
        if self.comments.unsent().is_empty() {
            self.status = "no unsent comments".to_string();
            return;
        }
        let ids = self.send_ids();
        let payload = self.comments.payload_of(&ids);
        match transport::send(
            &Target::NewTab,
            &payload,
            SendMode::Submit,
            &self.repo,
            &self.config,
        ) {
            Ok(message) => {
                let sha = self.snapshot.head.clone();
                let json = CommentStore::payload_json(&self.comments.unsent_selected(&ids));
                self.comments.mark_ids_sent(&sha, &ids);
                self.record_send(&sha, &ids, json);
                let _ = self.comments.save(&self.repo);
                self.selected_comments.clear();
                self.status = message;
                self.finish_if_waiting(&payload);
            }
            Err(error) => self.status = format!("new tab failed: {}", error),
        }
    }

    pub(crate) fn yank_hunk(&mut self) {
        let found = self.current_doc().and_then(|doc| {
            let index = doc.lines.get(self.cursor)?.hunk;
            let hunk = doc.hunks.get(index)?;
            patch_for_selection(doc, hunk.start, hunk.end)
                .map(|patch| (patch, format!("{} {}", doc.path, hunk.header)))
        });
        let Some((patch, label)) = found else {
            self.status = "no hunk under cursor".to_string();
            return;
        };
        match transport::send(
            &Target::Clipboard,
            &patch,
            SendMode::Queue,
            &self.repo,
            &self.config,
        ) {
            Ok(_) => self.status = format!("yanked hunk {}", label),
            Err(error) => self.status = error.to_string(),
        }
    }

    pub(crate) fn copy_payload(&mut self) {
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

    pub(crate) fn is_newline_key(key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Enter => key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT | KeyModifiers::CONTROL),
            KeyCode::Char('j') => key.modifiers.contains(KeyModifiers::CONTROL),
            KeyCode::Char('\n') | KeyCode::Char('\r') => true,
            _ => false,
        }
    }

    pub(crate) fn handle_input(&mut self, pressed: &str, key: KeyEvent) {
        if pressed == "Esc" || pressed == self.config.key("cancel") {
            self.mode = Mode::Normal;
            self.input.clear();
            self.commit_candidates.clear();
            self.pending_comment = None;
            self.editing_id = None;
            self.session.draft = None;
            self.save_session();
            return;
        }
        if self.mode == Mode::CommentInput && pressed == self.config.key("comment_kind") {
            if let Some(draft) = self.pending_comment.as_mut() {
                draft.kind = draft.kind.next();
                let tag = draft.kind.tag();
                self.status = format!("comment kind: {}", tag);
            } else if let Some(id) = self.editing_id {
                if let Some(comment) = self.comments.items.iter_mut().find(|item| item.id == id) {
                    comment.kind = comment.kind.next();
                    let tag = comment.kind.tag();
                    self.status = format!("comment kind: {}", tag);
                }
                let _ = self.comments.save(&self.repo);
            }
            return;
        }

        if pressed == "C-g" && self.mode == Mode::CommitInput && self.pending_generate.is_none() {
            self.generate_commit_message();
            return;
        }
        if self.mode == Mode::CommitInput && !self.commit_candidates.is_empty() {
            let picked = match pressed {
                "1" => Some(0),
                "2" => Some(1),
                "3" => Some(2),
                _ => None,
            };
            if let Some(candidate) =
                picked.and_then(|index| self.commit_candidates.get(index).cloned())
            {
                self.input = candidate;
                self.commit_candidates.clear();
                self.status = "Enter commits".to_string();
                return;
            }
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
            && !key.modifiers.contains(KeyModifiers::CONTROL)
        {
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
                self.session.draft = None;
                self.save_session();
                return;
            }
            if let Some(draft) = self.pending_comment.take()
                && !self.input.trim().is_empty()
            {
                self.comments.add(draft, self.input.trim().to_string());
                let _ = self.comments.save(&self.repo);
                self.status = "comment added".to_string();
            }
            self.mode = Mode::Normal;
            self.input.clear();
            self.session.draft = None;
            self.save_session();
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

    pub(crate) fn start_visual(&mut self) {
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
            && let Some(index) = (self.cursor..doc.lines.len()).find(|index| content(*index))
        {
            self.cursor = index;
        }
        self.visual_anchor = Some(self.cursor);
        self.mode = Mode::Visual;
        self.selection_status();
    }

    pub(crate) fn range_details(
        &self,
        doc: &DiffDoc,
        anchor: usize,
        cursor: usize,
    ) -> (Option<usize>, Vec<String>) {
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

    pub(crate) fn selection_status(&mut self) {
        let Some(doc) = self.current_doc() else {
            return;
        };
        let Some(anchor) = self.visual_anchor else {
            return;
        };
        let low = anchor.min(self.cursor);
        let high = anchor
            .max(self.cursor)
            .min(doc.lines.len().saturating_sub(1));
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

    pub(crate) fn handle_visual(&mut self, pressed: &str) {
        if pressed == "Esc"
            || pressed == self.config.key("cancel")
            || pressed == self.config.key("visual_select")
        {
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
                self.queue(
                    PendingCommand::ApplySelection { start: anchor, end },
                    "staging selected lines",
                );
            }
            return;
        }
        if pressed == self.config.key("comment") {
            self.open_comment();
        }
    }

    pub(crate) fn apply_selection(&mut self, start: usize, end: usize) {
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
        self.report(
            git::stage_patch(&self.repo, &patch, true),
            "selected lines staged",
        );
    }
}
