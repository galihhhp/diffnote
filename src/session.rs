use crate::comments::Draft;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SavedDraft {
    pub draft: Draft,
    #[serde(default)]
    pub text: String,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Round {
    pub sha: String,
    #[serde(default)]
    pub ids: Vec<u64>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct UndoDiscard {
    pub backup: String,
    pub path: String,
    pub untracked: bool,
}
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Session {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub split: Option<bool>,
    #[serde(default)]
    pub show_comments: Option<bool>,
    #[serde(default)]
    pub whole_file: Option<bool>,
    #[serde(default)]
    pub wrap: Option<bool>,
    #[serde(default)]
    pub extra_context: Option<u32>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub view: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub draft: Option<SavedDraft>,
    #[serde(default)]
    pub sent_base: Option<String>,
    #[serde(default)]
    pub reviewed: HashMap<String, BTreeSet<String>>,
    #[serde(default)]
    pub reviewed_order: Vec<String>,
    #[serde(default)]
    pub rounds: Vec<Round>,
    #[serde(default)]
    pub undo: Option<UndoDiscard>,
    #[serde(skip)]
    blocked: bool,
}

impl Session {
    pub fn load(repo: &Path) -> Session {
        let path = repo.join(".diffnote/session.json");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Session::default();
        };
        let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Session::default();
        };
        let Some(found) = crate::state::version_of(&value) else {
            return Session::default();
        };
        if found > crate::state::VERSION {
            eprintln!(
                "{} is version {}; this diffnote reads up to {} - upgrade before saving",
                path.display(),
                found,
                crate::state::VERSION
            );
            return Session {
                blocked: true,
                ..Session::default()
            };
        }
        crate::state::stamp(&mut value);
        serde_json::from_value(value).unwrap_or_default()
    }

    pub fn save(&self, repo: &Path) {
        if self.blocked {
            return;
        }
        let dir = repo.join(".diffnote");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let Ok(mut value) = serde_json::to_value(self) else {
            return;
        };
        crate::state::stamp(&mut value);
        if let Ok(text) = serde_json::to_string_pretty(&value) {
            let _ = std::fs::write(dir.join("session.json"), text);
        }
    }

    fn touch_review(&mut self, key: &str) {
        self.reviewed_order.retain(|seen| seen != key);
        self.reviewed_order.push(key.to_string());
        while self.reviewed_order.len() > 8 {
            let stale = self.reviewed_order.remove(0);
            self.reviewed.remove(&stale);
        }
    }

    pub fn is_reviewed(&self, key: &str, path: &str) -> bool {
        self.reviewed
            .get(key)
            .is_some_and(|paths| paths.contains(path))
    }

    pub fn toggle_reviewed(&mut self, key: &str, path: &str) -> bool {
        if key.is_empty() {
            return false;
        }
        self.touch_review(key);
        let paths = self.reviewed.entry(key.to_string()).or_default();
        if paths.remove(path) {
            return false;
        }
        paths.insert(path.to_string());
        true
    }

    pub fn push_round(&mut self, sha: &str, ids: Vec<u64>) {
        if sha.is_empty() {
            return;
        }
        self.rounds.push(Round {
            sha: sha.to_string(),
            ids,
        });
        while self.rounds.len() > 20 {
            self.rounds.remove(0);
        }
    }

    pub fn remember_discard(&mut self, backup: &str, path: &str, untracked: bool) {
        self.undo = Some(UndoDiscard {
            backup: backup.to_string(),
            path: path.to_string(),
            untracked,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_marks_round_trip_through_json() {
        let mut session = Session::default();
        assert!(session.toggle_reviewed("abc..def", "src/a.rs"));
        assert!(session.is_reviewed("abc..def", "src/a.rs"));
        assert!(!session.is_reviewed("abc..def", "src/b.rs"));
        let text = serde_json::to_string(&session).unwrap();
        let parsed: Session = serde_json::from_str(&text).unwrap();
        assert_eq!(
            parsed.reviewed.get("abc..def").map(|paths| paths.len()),
            Some(1)
        );
    }

    #[test]
    fn toggling_twice_clears_the_mark() {
        let mut session = Session::default();
        session.toggle_reviewed("k", "a.rs");
        assert!(!session.toggle_reviewed("k", "a.rs"));
        assert!(
            session
                .reviewed
                .get("k")
                .is_none_or(|paths| paths.is_empty())
        );
    }

    #[test]
    fn rounds_accumulate_and_undo_discard_round_trips() {
        let mut session = Session::default();
        session.push_round("abcdef1", vec![1, 2]);
        session.push_round("1234567", vec![3]);
        session.remember_discard("deadbee", "src/a.rs", false);
        let text = serde_json::to_string(&session).unwrap();
        let parsed: Session = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.rounds.len(), 2);
        assert_eq!(parsed.rounds[1].ids, vec![3]);
        let undo = parsed.undo.unwrap();
        assert_eq!(undo.backup, "deadbee");
        assert_eq!(undo.path, "src/a.rs");
    }

    #[test]
    fn state_file_round_trips_its_version_and_refuses_a_newer_one() {
        let repo = std::env::temp_dir().join(format!("diffnote-session-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let mut session = Session::default();
        session.split = Some(true);
        session.save(&repo);
        let text = std::fs::read_to_string(repo.join(".diffnote/session.json")).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(saved["version"], crate::state::VERSION as u32);
        let loaded = Session::load(&repo);
        assert!(loaded.blocked == false);
        assert_eq!(loaded.split, Some(true));

        std::fs::write(
            repo.join(".diffnote/session.json"),
            r#"{"version": 99, "split": true}"#,
        )
        .unwrap();
        let newer = Session::load(&repo);
        newer.save(&repo);
        let untouched = std::fs::read_to_string(repo.join(".diffnote/session.json")).unwrap();
        assert_eq!(untouched, r#"{"version": 99, "split": true}"#);
        let _ = std::fs::remove_dir_all(&repo);
    }
}
