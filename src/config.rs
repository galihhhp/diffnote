use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum SendMode {
    Queue,
    Submit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub keys: HashMap<String, String>,
    pub send_mode: SendMode,
    pub adapters: Vec<String>,
    pub agents: Vec<String>,
    pub split: bool,
    pub show_comments: bool,
    pub new_tab_agent: String,
    pub new_tab_command: String,
    pub spawn_command: String,
    pub notify: bool,
    pub watch: bool,
    pub templates: HashMap<String, String>,
    pub clipboard_command: String,
    pub editor_command: String,
    pub generate_command: String,
    pub generate_harness: String,
    pub base_branch: String,
    pub light: bool,
    pub theme: String,
    pub ignore: Vec<String>,
    pub on_send: String,
}

fn default_keys() -> HashMap<String, String> {
    let pairs = [
        ("quit", "q"),
        ("toggle_view", "Tab"),
        ("down", "j"),
        ("up", "k"),
        ("next_hunk", "]"),
        ("prev_hunk", "["),
        ("next_file", "f"),
        ("prev_file", "F"),
        ("comment", "c"),
        ("delete", "d"),
        ("send", "s"),
        ("pick_target", "S"),
        ("copy", "y"),
        ("yank_hunk", "Y"),
        ("refresh", "gr"),
        ("stage", "ga"),
        ("stage_all", "gA"),
        ("unstage", "gu"),
        ("unstage_all", "gU"),
        ("stage_hunk", "gh"),
        ("discard", "gd"),
        ("commit", "gc"),
        ("help", "?"),
        ("toggle_split", "v"),
        ("toggle_comments", "b"),
        ("goto_file", "o"),
        ("focus_comments", "p"),
        ("toggle_whole_file", "M"),
        ("toggle_wrap", "w"),
        ("palette", "C-p"),
        ("context_more", "+"),
        ("context_less", "-"),
        ("edit_comment", "m"),
        ("resend_comments", "R"),
        ("history", "L"),
        ("search", "/"),
        ("next_match", "n"),
        ("prev_match", "N"),
        ("open_editor_tab", "e"),
        ("open_editor_float", "E"),
        ("newline", "C-j"),
        ("confirm", "Enter"),
        ("cancel", "Esc"),
        ("scroll_left", "h"),
        ("scroll_right", "l"),
        ("scroll_reset", "0"),
        ("pick_base", "gB"),
        ("rename_branch", "gn"),
        ("push", "gp"),
        ("stash_push", "gz"),
        ("stash_pop", "gZ"),
        ("force_push", "gP"),
        ("pull", "gl"),
        ("visual_select", "V"),
        ("stage_selection", "A"),
        ("blame", "B"),
        ("commit_info", "K"),
        ("scope_all", "g0"),
        ("scope_branch", "g1"),
        ("scope_since_send", "g4"),
        ("mark_reviewed", "x"),
        ("next_unreviewed", "X"),
        ("comment_file", "gC"),
        ("comment_kind", "C-t"),
        ("filter_comments", "gf"),
        ("restore_discard", "gD"),
        ("switch_worktree", "W"),
        ("round_prev", "g["),
        ("round_next", "g]"),
    ];
    pairs
        .iter()
        .map(|(action, key)| (action.to_string(), key.to_string()))
        .collect()
}

pub fn default_agents() -> Vec<String> {
    ["pi", "claude"]
        .iter()
        .map(|name| name.to_string())
        .collect()
}

pub fn default_templates() -> HashMap<String, String> {
    [
        (
            "pi",
            r#"pi -- @{file} "Please address these review comments""#,
        ),
        (
            "claude",
            r#"claude "Please address the review comments in {file}""#,
        ),
    ]
    .iter()
    .map(|(name, command)| (name.to_string(), command.to_string()))
    .collect()
}

fn config_path() -> PathBuf {
    if let Ok(path) = std::env::var("DIFFNOTE_CONFIG") {
        return PathBuf::from(path);
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".config")
        });
    base.join("diffnote/config.toml")
}

fn parse_value(raw: &str) -> String {
    let text = raw.trim();
    if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        return text[1..text.len() - 1].to_string();
    }
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        return text[1..text.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
    }
    text.to_string()
}

fn parse_list(value: &str) -> Vec<String> {
    value
        .trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .map(|item| item.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_bool(
    value: &str,
    label: &str,
    at: usize,
    current: bool,
    warnings: &mut Vec<String>,
) -> bool {
    if value == "true" {
        return true;
    }
    if value == "false" {
        return false;
    }
    warnings.push(format!(
        "line {}: {} must be true or false, not {}",
        at, label, value
    ));
    current
}

fn summarize(warnings: &[String]) -> String {
    let shown = warnings
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    if warnings.len() > 3 {
        return format!("{} (+{} more)", shown, warnings.len() - 3);
    }
    shown
}

fn default_clipboard() -> String {
    for program in ["pbcopy", "wl-copy", "xclip", "xsel"] {
        if which(program) {
            return program.to_string();
        }
    }
    "pbcopy".to_string()
}

fn default_editor() -> String {
    if let Ok(editor) = std::env::var("DIFFNOTE_NVIM") {
        return editor;
    }
    if let Ok(editor) = std::env::var("VISUAL") {
        return editor;
    }
    if let Ok(editor) = std::env::var("EDITOR") {
        return editor;
    }
    "nvim".to_string()
}

fn which(program: &str) -> bool {
    let path = std::env::var("PATH").unwrap_or_default();
    path.split(':')
        .any(|dir| std::path::Path::new(dir).join(program).is_file())
}

fn wildcard(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    let (mut star, mut resume) = (None, 0usize);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            resume = t;
            p += 1;
        } else if let Some(at) = star {
            p = at + 1;
            resume += 1;
            t = resume;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

impl Config {
    pub(crate) fn defaults() -> Config {
        Config {
            keys: default_keys(),
            send_mode: SendMode::Submit,
            adapters: vec![
                "rex".to_string(),
                "tmux".to_string(),
                "zellij".to_string(),
                "inbox".to_string(),
                "clipboard".to_string(),
            ],
            agents: default_agents(),
            split: true,
            show_comments: true,
            new_tab_agent: "pi".to_string(),
            new_tab_command: default_templates().get("pi").cloned().unwrap_or_default(),
            spawn_command: String::new(),
            generate_command: String::new(),
            generate_harness: "pi".to_string(),
            notify: true,
            watch: true,
            templates: default_templates(),
            clipboard_command: default_clipboard(),
            editor_command: default_editor(),
            base_branch: "main".to_string(),
            light: false,
            theme: "dark".to_string(),
            ignore: Vec::new(),
            on_send: String::new(),
        }
    }

    pub fn load() -> (Config, String) {
        let mut config = Config::defaults();
        let path = config_path();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                return (
                    config,
                    format!("no config at {}, using defaults", path.display()),
                );
            }
        };
        let mut warnings = config.apply(&text);
        warnings.extend(config.validate().err());
        (config, summarize(&warnings))
    }

    fn apply(&mut self, text: &str) -> Vec<String> {
        let mut warnings = Vec::new();
        let mut section = String::new();
        for (index, line) in text.lines().enumerate() {
            let at = index + 1;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            let Some((name, value)) = line.split_once('=') else {
                warnings.push(format!("line {}: expected name = value", at));
                continue;
            };
            let name = name.trim();
            let value = parse_value(value);
            if section == "keys" {
                if !self.keys.contains_key(name) && name != "new_tab" {
                    warnings.push(format!("line {}: unknown action {}", at, name));
                    continue;
                }
                self.keys.insert(name.to_string(), value);
                continue;
            }
            if section == "templates" || section == "new_tab_templates" {
                self.templates.insert(name.to_string(), value);
                continue;
            }
            match name {
                "send_mode" => match value.as_str() {
                    "submit" => self.send_mode = SendMode::Submit,
                    "queue" => self.send_mode = SendMode::Queue,
                    other => warnings.push(format!(
                        "line {}: send_mode must be submit or queue, not {}",
                        at, other
                    )),
                },
                "split" => self.split = parse_bool(&value, name, at, self.split, &mut warnings),
                "show_comments" => {
                    self.show_comments =
                        parse_bool(&value, name, at, self.show_comments, &mut warnings)
                }
                "agents" => {
                    let list = parse_list(&value);
                    if list.is_empty() {
                        warnings.push(format!("line {}: agents is empty", at));
                    } else {
                        self.agents = list;
                    }
                }
                "new_tab_agent" => self.new_tab_agent = value.to_string(),
                "new_tab_command" => self.new_tab_command = value.to_string(),
                "generate_command" => self.generate_command = value.to_string(),
                "generate_harness" => self.generate_harness = value.to_string(),
                "spawn_command" => self.spawn_command = value.to_string(),
                "notify" => self.notify = parse_bool(&value, name, at, self.notify, &mut warnings),
                "watch" => self.watch = parse_bool(&value, name, at, self.watch, &mut warnings),
                "clipboard_command" => self.clipboard_command = value.to_string(),
                "editor_command" => self.editor_command = value.to_string(),
                "base_branch" => self.base_branch = value.to_string(),
                "ignore" => self.ignore = parse_list(&value),
                "on_send" => self.on_send = value.to_string(),
                "theme" => {
                    if crate::theme::Theme::from_name(&value).is_some() {
                        self.theme = value.to_ascii_lowercase();
                        self.light = self.theme.contains("light");
                    } else {
                        warnings.push(format!(
                            "line {}: unknown theme {}; pick one of {}",
                            at,
                            value,
                            crate::theme::NAMES.join(", ")
                        ));
                    }
                }
                "adapters" => {
                    let list = parse_list(&value);
                    if list.is_empty() {
                        warnings.push(format!("line {}: adapters is empty", at));
                    } else {
                        self.adapters = list;
                    }
                }
                _ => warnings.push(format!("line {}: unknown setting {}", at, name)),
            }
        }
        if let Some(template) = self.templates.get(&self.new_tab_agent).cloned() {
            let default_pi = default_templates().get("pi").cloned().unwrap_or_default();
            if self.new_tab_command.is_empty() || self.new_tab_command == default_pi {
                self.new_tab_command = template;
            }
        }
        warnings
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for (action, key) in &self.keys {
            if !seen.insert(key.clone()) {
                return Err(format!("duplicate key {} for action {}", key, action));
            }
        }
        Ok(())
    }

    pub fn ignored(&self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        self.ignore
            .iter()
            .filter(|pattern| !pattern.trim().is_empty())
            .any(|pattern| {
                wildcard(
                    pattern.trim(),
                    if pattern.contains('/') { path } else { name },
                )
            })
    }

    pub fn action_for(&self, key: &str) -> Option<String> {
        self.keys
            .iter()
            .find(|(_, bound)| bound.as_str() == key)
            .map(|(action, _)| action.clone())
    }

    pub fn key(&self, action: &str) -> &str {
        self.keys.get(action).map(String::as_str).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_single_quoted_template_with_embedded_quotes() {
        assert_eq!(
            parse_value(r#"'pi -- @{file} "Please address these review comments"'"#),
            r#"pi -- @{file} "Please address these review comments""#
        );
    }

    #[test]
    fn default_new_tab_command_is_pi() {
        let (config, _) = {
            let c = Config {
                keys: default_keys(),
                send_mode: SendMode::Submit,
                adapters: vec!["rex".to_string()],
                agents: default_agents(),
                split: true,
                show_comments: true,
                new_tab_agent: "pi".to_string(),
                generate_command: String::new(),
                generate_harness: "pi".to_string(),
                new_tab_command: default_templates().get("pi").cloned().unwrap(),
                spawn_command: String::new(),
                notify: true,
                watch: true,
                templates: default_templates(),
                clipboard_command: "pbcopy".to_string(),
                editor_command: "nvim".to_string(),
                base_branch: "main".to_string(),
                light: false,
                theme: "dark".to_string(),
                ignore: Vec::new(),
                on_send: String::new(),
            };
            c.validate().unwrap();
            (c, String::new())
        };
        assert!(config.new_tab_command.starts_with("pi -- @{file}"));
        assert_eq!(config.templates.len(), 2);
    }

    #[test]
    fn parse_list_handles_quoted_names() {
        assert_eq!(
            parse_list(r#"["pi", "claude", "codex"]"#),
            vec!["pi".to_string(), "claude".to_string(), "codex".to_string()]
        );
    }

    #[test]
    fn example_config_matches_defaults() {
        let mut config = Config::defaults();
        let warnings = config.apply(include_str!("../config.example.toml"));
        assert!(warnings.is_empty(), "example warnings: {:?}", warnings);
        assert_eq!(config, Config::defaults());
    }

    #[test]
    fn apply_warns_on_typos_and_keeps_defaults() {
        let mut config = Config::defaults();
        let warnings = config.apply("[keys]\nnotfy = false\n[general]\nsplit = yes\n");
        assert_eq!(
            warnings,
            vec![
                "line 2: unknown action notfy".to_string(),
                "line 4: split must be true or false, not yes".to_string(),
            ]
        );
        assert!(!config.keys.contains_key("notfy"));
        assert!(config.split);
    }
    #[test]
    fn ignore_patterns_match_names_and_paths() {
        let mut config = Config::defaults();
        config.ignore = vec!["*.lock".to_string(), "dist/**".to_string()];
        assert!(config.ignored("Cargo.lock"));
        assert!(config.ignored("web/Cargo.lock"));
        assert!(config.ignored("dist/bundle.js"));
        assert!(!config.ignored("src/main.rs"));
        assert!(!config.ignored("dist"));
        assert!(wildcard("a*b*c", "axxbyyc"));
        assert!(!wildcard("a*b*c", "axxbyy"));
        assert!(wildcard("?.rs", "a.rs"));
    }

    #[test]
    fn named_themes_parse_and_unknown_theme_warns() {
        let mut config = Config::defaults();
        let warnings = config.apply("[general]\ntheme = \"dracula\"\n");
        assert!(warnings.is_empty());
        assert_eq!(config.theme, "dracula");
        assert!(!config.light);
        let warnings = config.apply("[general]\ntheme = \"dracula\"\ntheme = \"nope\"\n");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("unknown theme nope"));
        assert_eq!(config.theme, "dracula");
    }
}
