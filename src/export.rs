use crate::comments::{Comment, CommentStore};
use crate::config::Config;
use crate::git;
use crate::git::Snapshot;
use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(character),
        }
    }
    out
}

fn state(comment: &Comment) -> &'static str {
    if comment.resolved {
        "resolved"
    } else if comment.addressed {
        "likely fixed"
    } else if comment.sent {
        "sent"
    } else {
        "open"
    }
}

fn path_from_header(line: &str) -> Option<String> {
    let rest = line.strip_prefix("diff --git ")?;
    let index = rest.rfind(" b/")?;
    let mut path = &rest[index + 3..];
    if path.len() >= 2 && path.starts_with('"') && path.ends_with('"') {
        path = &path[1..path.len() - 1];
    }
    Some(path.to_string())
}

fn chunks(diff: &str) -> HashMap<String, String> {
    let mut map: HashMap<String, String> = HashMap::new();
    let mut current = String::new();
    let mut buffer = String::new();
    for line in diff.lines() {
        if let Some(path) = path_from_header(line) {
            if !current.is_empty() {
                map.insert(current.clone(), std::mem::take(&mut buffer));
            }
            current = path;
        }
        if !current.is_empty() {
            buffer.push_str(line);
            buffer.push('\n');
        }
    }
    if !current.is_empty() {
        map.insert(current, buffer);
    }
    map
}

struct View {
    base: String,
    scope: String,
    snapshot: Snapshot,
    chunks: HashMap<String, String>,
}

fn prepare(repo: &Path, scope: &str) -> Result<View> {
    if scope == "all" {
        let snapshot = git::snapshot(repo)?;
        let mut map = chunks(&git::diff_between(repo, "", false)?);
        map.extend(chunks(&git::diff_between(repo, "", true)?));
        return Ok(View {
            base: String::new(),
            scope: "all".to_string(),
            snapshot,
            chunks: map,
        });
    }
    let (config, _) = Config::load();
    let base = git::merge_base(repo, &config.base_branch).unwrap_or(config.base_branch);
    let snapshot = git::snapshot_branch(repo, &base)?;
    let body = chunks(&git::diff_between(repo, &base, false)?);
    Ok(View {
        base,
        scope: "branch".to_string(),
        snapshot,
        chunks: body,
    })
}

fn diff_for(repo: &Path, view: &View, path: &str, section: git::Section) -> String {
    match view.chunks.get(path) {
        Some(chunk) => chunk.clone(),
        None => git::diff_text(repo, path, section, 3, &view.base).unwrap_or_default(),
    }
}

pub fn json(repo: &Path, scope: &str) -> Result<String> {
    let view = prepare(repo, scope)?;
    let store = CommentStore::load(repo);
    let files: Vec<serde_json::Value> = view
        .snapshot
        .files
        .iter()
        .map(|entry| {
            serde_json::json!({
                "path": entry.path,
                "section": entry.section.tag(),
                "comments": store
                    .items
                    .iter()
                    .filter(|comment| comment.path == entry.path)
                    .count(),
            })
        })
        .collect();
    let comments: Vec<serde_json::Value> = store
        .items
        .iter()
        .map(|comment| {
            serde_json::json!({
                "id": comment.id,
                "path": comment.path,
                "side": comment.side.tag(),
                "line": comment.label(),
                "text": comment.text,
                "state": state(comment),
                "resolution": comment.resolution,
            })
        })
        .collect();
    Ok(serde_json::to_string_pretty(&serde_json::json!({
        "head": view.snapshot.head,
        "base": view.base,
        "scope": view.scope,
        "files": files,
        "comments": comments,
    }))?)
}

const STYLE: &str = "body{margin:0;padding:24px;background:#111418;color:#c9d1d9;font:14px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace}\
header{display:flex;gap:16px;align-items:baseline;border-bottom:1px solid #30363d;padding-bottom:12px;margin-bottom:24px}\
header h1{font-size:16px;margin:0}header span{color:#8b949e;font-size:12px}\
section{margin-bottom:32px}h2{font-size:13px;margin:0 0 8px;color:#58a6ff;font-weight:600}\
pre{margin:0;background:#161b22;border:1px solid #30363d;border-radius:6px;padding:12px;overflow-x:auto}\
pre span{display:block;white-space:pre}.add{background:#12261a;color:#7ee787}.del{background:#2d1214;color:#ffa198}\
.hunk{color:#8b949e;margin-top:8px}.ctx{color:#c9d1d9}\
ul{margin:8px 0 0;padding-left:20px}li{margin-bottom:6px}li b{color:#f0883e}.state{color:#8b949e;font-size:12px}";

pub fn html(repo: &Path, scope: &str) -> Result<String> {
    let view = prepare(repo, scope)?;
    let store = CommentStore::load(repo);
    let project = repo
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("diffnote")
        .to_string();
    let mut out = String::new();
    out.push_str("<!doctype html><html><head><meta charset=\"utf-8\">");
    out.push_str("<title>diffnote review</title><style>");
    out.push_str(STYLE);
    out.push_str("</style></head><body><header><h1>");
    out.push_str(&escape(&project));
    out.push_str("</h1><span>");
    if view.base.is_empty() {
        out.push_str("working tree");
    } else {
        out.push_str(&escape(&view.base));
        out.push_str(" → ");
        out.push_str(&escape(&view.snapshot.head));
    }
    out.push_str("</span><span>");
    out.push_str(&format!("{} files", view.snapshot.files.len()));
    out.push_str("</span></header>");
    for entry in &view.snapshot.files {
        out.push_str("<section><h2>");
        out.push_str(&escape(&entry.path));
        out.push_str("</h2><pre>");
        let body = diff_for(repo, &view, &entry.path, entry.section);
        for line in body.lines() {
            let class = if line.starts_with("+++") || line.starts_with("---") {
                "ctx"
            } else if line.starts_with('+') {
                "add"
            } else if line.starts_with('-') {
                "del"
            } else if line.starts_with("@@") {
                "hunk"
            } else {
                "ctx"
            };
            out.push_str("<span class=\"");
            out.push_str(class);
            out.push_str("\">");
            out.push_str(&escape(line));
            out.push_str("</span>\n");
        }
        out.push_str("</pre>");
        let related: Vec<&Comment> = store
            .items
            .iter()
            .filter(|comment| comment.path == entry.path)
            .collect();
        if !related.is_empty() {
            out.push_str("<ul>");
            for comment in related {
                out.push_str("<li><b>");
                out.push_str(&escape(&comment.label()));
                out.push_str("</b> ");
                out.push_str(&escape(&comment.text.replace('\n', " ")));
                out.push_str(" <span class=\"state\">");
                out.push_str(state(comment));
                out.push_str("</span></li>");
            }
            out.push_str("</ul>");
        }
        out.push_str("</section>");
    }
    out.push_str("</body></html>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_keeps_markup_inert() {
        assert_eq!(escape("<b>&</b>"), "&lt;b&gt;&amp;&lt;/b&gt;");
    }

    #[test]
    fn chunks_split_on_git_headers() {
        let diff = "diff --git a/one.rs b/one.rs\n--- a/one.rs\n+++ b/one.rs\n@@ -1 +1 @@\n-x\n+y\n\
diff --git a/two.rs b/two.rs\n--- a/two.rs\n+++ b/two.rs\n@@ -1 +1 @@\n-a\n+b\n";
        let map = chunks(diff);
        assert_eq!(map.len(), 2);
        assert!(map.get("one.rs").unwrap().contains("+y"));
        assert!(map.get("two.rs").unwrap().contains("+b"));
        assert!(
            map.get("one.rs").unwrap().contains("+y") && !map.get("one.rs").unwrap().contains("+b")
        );
    }

    #[test]
    fn state_prefers_resolution_over_sent() {
        let mut comment = Comment {
            id: 1,
            path: "a.rs".to_string(),
            section: git::Section::Unstaged,
            side: crate::comments::Side::Right,
            line_no: 1,
            end_line: None,
            line_text: "x".to_string(),
            content_hash: "h".to_string(),
            text: "t".to_string(),
            sent: true,
            orphan: false,
            addressed: false,
            resolved: false,
            sent_sha: None,
            resolution: None,
            code: Vec::new(),
            kind: crate::comments::Kind::Note,
            replies: Vec::new(),
        };
        assert_eq!(state(&comment), "sent");
        comment.addressed = true;
        assert_eq!(state(&comment), "likely fixed");
        comment.resolved = true;
        assert_eq!(state(&comment), "resolved");
    }
}
