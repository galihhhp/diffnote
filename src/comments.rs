use crate::diff::{DiffDoc, LineKind};
use crate::git::Section;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn tag(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    #[default]
    Note,
    Nit,
    Issue,
    Question,
}

impl Kind {
    pub fn tag(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Nit => "nit",
            Kind::Issue => "issue",
            Kind::Question => "question",
        }
    }

    pub fn next(self) -> Kind {
        match self {
            Kind::Note => Kind::Issue,
            Kind::Issue => Kind::Nit,
            Kind::Nit => Kind::Question,
            Kind::Question => Kind::Note,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Kind::Note => "",
            Kind::Issue => "[ISSUE] ",
            Kind::Nit => "[nit] ",
            Kind::Question => "[question] ",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Comment {
    pub id: u64,
    pub path: String,
    pub section: Section,
    pub side: Side,
    pub line_no: usize,
    pub line_text: String,
    pub content_hash: String,
    pub text: String,
    pub sent: bool,
    pub orphan: bool,
    #[serde(default)]
    pub addressed: bool,
    #[serde(default)]
    pub resolved: bool,
    #[serde(default)]
    pub sent_sha: Option<String>,
    #[serde(default)]
    pub resolution: Option<String>,
    #[serde(default)]
    pub end_line: Option<usize>,
    #[serde(default)]
    pub code: Vec<String>,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub replies: Vec<String>,
}

impl Comment {
    pub fn label(&self) -> String {
        if self.line_no == 0 {
            return "file".to_string();
        }
        match self.end_line {
            Some(end) if end != self.line_no => format!("{}-{}", self.line_no, end),
            _ => self.line_no.to_string(),
        }
    }

    pub fn is_file_level(&self) -> bool {
        self.line_no == 0
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Draft {
    pub path: String,
    pub section: Section,
    pub side: Side,
    pub line_no: usize,
    pub end_line: Option<usize>,
    pub line_text: String,
    pub code: Vec<String>,
    pub content_hash: String,
    #[serde(default)]
    pub kind: Kind,
}

#[derive(Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct CommentStore {
    #[serde(default)]
    pub version: u32,
    pub items: Vec<Comment>,
    next_id: u64,
    #[serde(skip)]
    blocked: bool,
}

impl CommentStore {
    pub fn add(&mut self, draft: Draft, text: String) {
        self.next_id += 1;
        self.items.push(Comment {
            id: self.next_id,
            path: draft.path,
            section: draft.section,
            side: draft.side,
            line_no: draft.line_no,
            line_text: draft.line_text,
            content_hash: draft.content_hash,
            text,
            sent: false,
            orphan: false,
            addressed: false,
            resolved: false,
            sent_sha: None,
            resolution: None,
            end_line: draft.end_line,
            code: draft.code,
            kind: draft.kind,
            replies: Vec::new(),
        });
    }

    pub fn get(&self, id: u64) -> Option<&Comment> {
        self.items.iter().find(|comment| comment.id == id)
    }

    pub fn unsent(&self) -> Vec<&Comment> {
        self.items
            .iter()
            .filter(|comment| !comment.sent && !comment.resolved)
            .collect()
    }

    pub fn unsent_selected(&self, ids: &[u64]) -> Vec<&Comment> {
        if ids.is_empty() {
            return self.unsent();
        }
        self.items
            .iter()
            .filter(|comment| !comment.sent && !comment.resolved && ids.contains(&comment.id))
            .collect()
    }

    pub fn mark_ids_sent(&mut self, sha: &str, ids: &[u64]) {
        let sha = (!sha.is_empty()).then(|| sha.to_string());
        for comment in &mut self.items {
            if comment.resolved || comment.sent {
                continue;
            }
            if !ids.is_empty() && !ids.contains(&comment.id) {
                continue;
            }
            comment.sent = true;
            comment.sent_sha = sha.clone();
        }
    }

    pub fn resolve(&mut self, id: u64, note: Option<String>) -> bool {
        match self.items.iter_mut().find(|comment| comment.id == id) {
            Some(comment) => {
                comment.resolved = true;
                comment.sent = true;
                comment.resolution = note;
                true
            }
            None => false,
        }
    }

    pub fn reply(&mut self, id: u64, text: String) -> bool {
        match self.items.iter_mut().find(|comment| comment.id == id) {
            Some(comment) => {
                comment.replies.push(text);
                true
            }
            None => false,
        }
    }

    pub fn unresolved(&self) -> Vec<&Comment> {
        self.items
            .iter()
            .filter(|comment| !comment.resolved && !comment.addressed)
            .collect()
    }

    pub fn for_line(&self, path: &str, line_no: usize) -> Vec<&Comment> {
        self.items
            .iter()
            .filter(|comment| {
                comment.path == path
                    && !comment.is_file_level()
                    && (comment.line_no == line_no
                        || comment.end_line.is_some_and(|end| {
                            (comment.line_no.min(end)..=comment.line_no.max(end)).contains(&line_no)
                        }))
            })
            .collect()
    }

    pub fn payload(&self) -> String {
        let unsent = self.unsent();
        self.payload_from(&unsent)
    }

    pub fn payload_of(&self, ids: &[u64]) -> String {
        let batch = self.unsent_selected(ids);
        self.payload_from(&batch)
    }

    pub fn payload_all(&self) -> String {
        let all: Vec<&Comment> = self.items.iter().collect();
        self.payload_from(&all)
    }

    pub fn payload_json(comments: &[&Comment]) -> Option<String> {
        let items: Vec<serde_json::Value> = comments
            .iter()
            .map(|comment| {
                serde_json::json!({
                    "id": comment.id,
                    "kind": comment.kind.tag(),
                    "path": comment.path,
                    "side": comment.side.tag(),
                    "line": comment.label(),
                    "text": comment.text,
                    "code": comment.code,
                    "addressed": comment.addressed,
                    "replies": comment.replies,
                })
            })
            .collect();
        serde_json::to_string_pretty(&items).ok()
    }

    fn payload_from(&self, comments: &[&Comment]) -> String {
        let mut blocks = vec!["Code review comments from my editor:".to_string()];
        for (index, comment) in comments.iter().enumerate() {
            let mut block = format!(
                "{}. {}{}:{}",
                index + 1,
                comment.kind.prefix(),
                comment.path,
                comment.label()
            );
            if comment.code.is_empty() && !comment.line_text.is_empty() {
                block.push_str(&format!("\n   │ {}", comment.line_text));
            }
            for line in &comment.code {
                block.push_str(&format!("\n   │ {}", line));
            }
            let mut text = comment.text.lines();
            if let Some(first) = text.next() {
                block.push_str(&format!("\n   │ Comment: {}", first));
            }
            for line in text {
                block.push_str(&format!("\n   │ {}", line));
            }
            for reply in &comment.replies {
                block.push_str(&format!("\n   │ You replied: {}", reply));
            }
            if comment.addressed {
                block.push_str("\n   │ (the reviewed line is gone; likely addressed)");
            } else if comment.orphan {
                block.push_str("\n   │ (line moved or removed)");
            }
            blocks.push(block);
        }
        blocks.push(
            "Make the requested changes and answer any questions. Reply per item.".to_string(),
        );
        format!("{}\n", blocks.join("\n\n"))
    }

    pub fn reanchor(&mut self, docs: &HashMap<String, DiffDoc>, hashes: &HashMap<String, String>) {
        for comment in &mut self.items {
            if comment.is_file_level() {
                comment.orphan = false;
                comment.addressed = false;
                continue;
            }
            let key = format!("{}:{}", comment.path, comment.section.tag());
            let Some(new_hash) = hashes.get(&key) else {
                comment.orphan = true;
                continue;
            };
            if new_hash == &comment.content_hash {
                comment.orphan = false;
                comment.addressed = false;
                continue;
            }
            let found = docs.get(&key).and_then(|doc| {
                doc.lines.iter().find(|line| {
                    line.text == comment.line_text
                        && line.kind != LineKind::Header
                        && line.kind != LineKind::Hunk
                })
            });
            match found {
                Some(line) => {
                    let next = line.new_no.or(line.old_no).unwrap_or(comment.line_no);
                    let delta = next as isize - comment.line_no as isize;
                    comment.line_no = next;
                    comment.end_line = comment
                        .end_line
                        .map(|end| ((end as isize) + delta).max(1) as usize);
                    comment.orphan = false;
                    comment.addressed = false;
                }
                None => {
                    comment.orphan = true;
                    comment.addressed = true;
                }
            }
            comment.content_hash = new_hash.clone();
        }
    }

    pub fn save(&self, repo: &Path) -> std::io::Result<()> {
        if self.blocked {
            return Err(std::io::Error::other(
                "comments.json was written by a newer diffnote; upgrade before saving",
            ));
        }
        let dir = repo.join(".diffnote");
        std::fs::create_dir_all(&dir)?;
        crate::git::ensure_excluded(repo);
        let mut value = serde_json::to_value(self)?;
        crate::state::stamp(&mut value);
        let text = serde_json::to_string_pretty(&value).unwrap_or_default();
        std::fs::write(dir.join("comments.json"), text)
    }

    pub fn load(repo: &Path) -> CommentStore {
        let path = repo.join(".diffnote/comments.json");
        let legacy = repo.join(".reviewr/comments.json");
        let Ok(text) = std::fs::read_to_string(&path).or_else(|_| std::fs::read_to_string(&legacy))
        else {
            return CommentStore::default();
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return CommentStore::default();
        };
        let Some(found) = crate::state::version_of(&value) else {
            return CommentStore::default();
        };
        if found > crate::state::VERSION {
            eprintln!(
                "{} is version {}; this diffnote reads up to {} - upgrade before editing comments",
                path.display(),
                found,
                crate::state::VERSION
            );
            return CommentStore {
                blocked: true,
                ..CommentStore::default()
            };
        }
        crate::state::stamp(&mut value);
        let Ok(mut store) = serde_json::from_value::<CommentStore>(value) else {
            return CommentStore::default();
        };
        store.next_id = store.items.iter().map(|item| item.id).max().unwrap_or(0);
        store
    }

    pub fn edit_text(&mut self, id: u64, text: String) -> bool {
        match self.items.iter_mut().find(|item| item.id == id) {
            Some(comment) => {
                comment.text = text;
                comment.sent = false;
                true
            }
            None => false,
        }
    }

    pub fn resend_all(&mut self) -> usize {
        let mut count = 0;
        for comment in &mut self.items {
            if comment.sent {
                comment.sent = false;
                count += 1;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        Draft {
            path: "a.rs".to_string(),
            section: Section::Unstaged,
            side: Side::Right,
            line_no: 4,
            end_line: Some(6),
            line_text: "let x = 1;".to_string(),
            code: vec!["let x = 1;".to_string(), "let y = 2;".to_string()],
            content_hash: "abc".to_string(),
            kind: Kind::Note,
        }
    }

    fn file_draft() -> Draft {
        Draft {
            line_no: 0,
            end_line: None,
            line_text: String::new(),
            code: Vec::new(),
            ..draft()
        }
    }

    #[test]
    fn range_comment_payload_includes_range_and_code() {
        let mut store = CommentStore::default();
        store.add(draft(), "rename this".to_string());
        let payload = store.payload();
        assert!(payload.starts_with("Code review comments from my editor:"));
        assert!(payload.contains("1. a.rs:4-6"));
        assert!(payload.contains("│ let y = 2;"));
        assert!(payload.contains("│ Comment: rename this"));
        assert!(
            payload.ends_with(
                "Make the requested changes and answer any questions. Reply per item.\n"
            )
        );
    }

    #[test]
    fn payload_all_includes_sent_comments() {
        let mut store = CommentStore::default();
        store.add(draft(), "note".to_string());
        store.mark_ids_sent("abc", &[]);
        assert!(!store.payload().contains("note"));
        assert!(store.payload_all().contains("note"));
    }

    #[test]
    fn resolved_comments_leave_the_open_set() {
        let mut store = CommentStore::default();
        store.add(draft(), "note".to_string());
        assert_eq!(store.unresolved().len(), 1);
        assert!(store.resolve(1, Some("done".to_string())));
        assert!(store.unresolved().is_empty());
        assert!(store.unsent().is_empty());
        assert!(!store.resolve(9, None));
    }

    #[test]
    fn addressed_is_set_when_the_reviewed_line_disappears() {
        let mut store = CommentStore::default();
        store.add(draft(), "note".to_string());
        let doc = crate::diff::parse(
            "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1,2 @@\n untouched\n+rewritten\n",
            "a.rs",
        );
        let mut docs = HashMap::new();
        docs.insert(format!("a.rs:{}", Section::Unstaged.tag()), doc);
        let mut hashes = HashMap::new();
        hashes.insert(
            format!("a.rs:{}", Section::Unstaged.tag()),
            "different".to_string(),
        );
        store.reanchor(&docs, &hashes);
        assert!(store.items[0].addressed);
        assert_eq!(store.unresolved().len(), 0);
    }

    #[test]
    fn payload_json_carries_ids_and_text() {
        let mut store = CommentStore::default();
        store.add(draft(), "rename this".to_string());
        let json = CommentStore::payload_json(&store.unsent()).unwrap();
        assert!(json.contains("\"id\": 1"));
        assert!(json.contains("rename this"));
        assert!(json.contains("\"side\": \"right\""));
        assert!(json.contains("\"kind\": \"note\""));
    }

    #[test]
    fn for_line_matches_inside_range() {
        let mut store = CommentStore::default();
        store.add(draft(), "rename this".to_string());
        assert_eq!(store.for_line("a.rs", 5).len(), 1);
        assert_eq!(store.for_line("a.rs", 9).len(), 0);
    }

    #[test]
    fn legacy_json_without_new_fields_loads() {
        let raw = r#"{"items":[{"id":1,"path":"a.rs","section":"Unstaged","side":"Right","line_no":2,"line_text":"x","content_hash":"h","text":"note","sent":false,"orphan":false}],"next_id":1}"#;
        let store: CommentStore = serde_json::from_str(raw).unwrap();
        assert_eq!(store.items.len(), 1);
        assert_eq!(store.items[0].end_line, None);
        assert!(store.items[0].code.is_empty());
        assert_eq!(store.items[0].kind, Kind::Note);
        assert!(store.items[0].replies.is_empty());
    }

    #[test]
    fn kind_prefixes_the_payload() {
        let mut store = CommentStore::default();
        let mut issue = draft();
        issue.kind = Kind::Issue;
        store.add(issue, "handle the error".to_string());
        let payload = store.payload();
        assert!(payload.contains("1. [ISSUE] a.rs:4-6"));
        assert_eq!(Kind::Note.next(), Kind::Issue);
        assert_eq!(Kind::Question.next(), Kind::Note);
    }

    #[test]
    fn file_level_comments_stay_off_lines_and_skip_reanchoring() {
        let mut store = CommentStore::default();
        store.add(file_draft(), "wrong module".to_string());
        assert_eq!(store.items[0].label(), "file");
        assert!(store.for_line("a.rs", 0).is_empty());
        assert!(store.for_line("a.rs", 4).is_empty());
        let mut hashes = HashMap::new();
        hashes.insert(
            format!("a.rs:{}", Section::Unstaged.tag()),
            "different".to_string(),
        );
        store.reanchor(&HashMap::new(), &hashes);
        assert!(!store.items[0].orphan);
        assert!(!store.items[0].addressed);
        assert!(store.payload().contains("a.rs:file"));
    }

    #[test]
    fn selection_limits_the_batch_and_replies_round_trip() {
        let mut store = CommentStore::default();
        store.add(draft(), "first".to_string());
        store.add(draft(), "second".to_string());
        assert_eq!(store.unsent_selected(&[]).len(), 2);
        assert_eq!(store.unsent_selected(&[2]).len(), 1);
        assert!(store.payload_of(&[2]).contains("second"));
        assert!(!store.payload_of(&[2]).contains("first"));
        assert!(store.reply(1, "done in 4f2a".to_string()));
        assert!(!store.reply(99, "nope".to_string()));
        assert!(store.payload().contains("You replied: done in 4f2a"));
        store.mark_ids_sent("sha", &[2]);
        assert!(!store.items[0].sent);
        assert!(store.items[1].sent);
    }

    #[test]
    fn state_file_stamps_version_and_refuses_a_newer_one() {
        let repo = std::env::temp_dir().join(format!("diffnote-comments-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(repo.join(".diffnote")).unwrap();
        std::fs::write(
            repo.join(".diffnote/comments.json"),
            r#"{"items": [], "next_id": 0}"#,
        )
        .unwrap();
        let store = CommentStore::load(&repo);
        assert_eq!(store.version, crate::state::VERSION as u32);
        store.save(&repo).unwrap();
        let text = std::fs::read_to_string(repo.join(".diffnote/comments.json")).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["version"], crate::state::VERSION);

        std::fs::write(
            repo.join(".diffnote/comments.json"),
            r#"{"version": 99, "items": [], "next_id": 0}"#,
        )
        .unwrap();
        let newer = CommentStore::load(&repo);
        assert!(newer.save(&repo).is_err());
        let untouched = std::fs::read_to_string(repo.join(".diffnote/comments.json")).unwrap();
        assert!(untouched.contains("99"));
        let _ = std::fs::remove_dir_all(&repo);
    }
}
