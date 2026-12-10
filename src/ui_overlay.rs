use crate::app::{App, HISTORY_SCROLL_DOWN, HISTORY_SCROLL_UP, Mode};
use crate::diff::LineKind;
use crate::ui::{GIT_GROUPS, action_key, field_lines, git_group, section_color};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

pub struct Ctx<'a> {
    pub app: &'a App,
    pub inner: Rect,
    pub height: u16,
    pub accent: Color,
}

impl Ctx<'_> {
    fn width(&self) -> usize {
        self.inner.width as usize
    }
}

pub fn frame(
    app: &App,
    width: u16,
) -> Option<(&'static str, u16, u16, Vec<(&'static str, &'static str)>)> {
    let frame = match app.mode {
        Mode::WorktreePicker => (
            " Switch worktree ",
            72,
            12,
            vec![("j/k", "select"), ("Enter", "switch"), ("Esc", "cancel")],
        ),
        Mode::CommentInput => (
            if app.editing_id.is_some() {
                " Edit comment "
            } else {
                " New comment "
            },
            64,
            10,
            vec![
                ("Enter", "save"),
                ("C-j / S-Enter", "new line"),
                ("Esc", "cancel"),
            ],
        ),
        Mode::CommitInput => (
            " Commit message ",
            64,
            10,
            vec![
                ("Enter", "commit"),
                ("C-g", "generate"),
                ("C-j / S-Enter", "new line"),
                ("Esc", "cancel"),
            ],
        ),
        Mode::Confirm => (
            " Confirm ",
            58,
            8,
            vec![("Enter", "confirm"), ("Esc", "cancel")],
        ),
        Mode::TargetPicker => (
            " Where to send ",
            76,
            (app.candidates.len() as u16 + 7).min(24),
            vec![("Enter", "send"), ("Esc", "cancel")],
        ),
        Mode::Help => (
            " Keys ",
            96,
            help_height(app, width as usize),
            vec![("?", "close"), ("j/k", "scroll")],
        ),
        Mode::FilePicker => (
            " Jump to file ",
            78,
            (app.file_matches.len() as u16 + 9).min(30),
            vec![("Enter", "jump"), ("Esc", "cancel")],
        ),
        Mode::PendingG => {
            let mut groups = std::collections::BTreeSet::new();
            let mut count = 0u16;
            let mut longest = 0u16;
            for (action, key) in app.config.keys.iter() {
                if key.starts_with('g') && key.len() > 1 {
                    groups.insert(git_group(action));
                    count += 1;
                    longest = longest.max(action.chars().count() as u16);
                }
            }
            (
                " Git commands ",
                (longest + 8).clamp(18, 40),
                (count + groups.len() as u16 * 2 + 3).clamp(10, 34),
                vec![("Esc", "cancel")],
            )
        }
        Mode::History => (
            " Commit history ",
            84,
            40,
            vec![("↑/↓", "select"), ("Enter", "close"), ("Esc", "close")],
        ),
        Mode::DiffSearch => (
            " Search in diff ",
            72,
            9,
            vec![("Enter", "close"), ("n/N", "next/prev"), ("Esc", "close")],
        ),
        Mode::CommandOutput => (" Command output ", 84, 24, vec![("Esc", "close")]),
        Mode::BasePicker => (
            " Choose base branch ",
            62,
            (app.base_branches.len() as u16 + 9).clamp(12, 26),
            vec![("Enter", "select"), ("Esc", "cancel")],
        ),
        Mode::RenameInput => (
            " Rename branch ",
            64,
            (app.branch_candidates.len() as u16 + 11).clamp(10, 22),
            vec![
                ("Enter", "continue"),
                ("C-g", "name"),
                ("1-3", "pick"),
                ("Esc", "cancel"),
            ],
        ),
        Mode::Loading => (" Working ", 62, 8, vec![("Esc", "wait")]),
        Mode::StashPicker => (
            " Pop which stash ",
            76,
            (app.stashes.len() as u16 + 7).min(24),
            vec![("j/k", "move"), ("Enter", "pop"), ("Esc", "cancel")],
        ),
        Mode::StashTitle => (
            " Stash title ",
            64,
            9,
            vec![("Enter", "stash"), ("Esc", "cancel")],
        ),
        Mode::Palette => (
            " Commands ",
            66,
            (app.palette_items().len() as u16 + 8).min(26),
            vec![("Enter", "run"), ("Esc", "cancel")],
        ),
        Mode::Visual | Mode::CommentPanel | Mode::Normal => return None,
    };
    Some(frame)
}

const HELP_GROUPS: [(&str, &[&str]); 8] = [
    (
        "Move",
        &[
            "up",
            "down",
            "prev_hunk",
            "next_hunk",
            "scroll_left",
            "scroll_right",
            "scroll_reset",
            "search",
            "prev_match",
            "next_match",
            "goto_file",
        ],
    ),
    (
        "Files",
        &[
            "prev_file",
            "next_file",
            "toggle_whole_file",
            "mark_reviewed",
            "next_unreviewed",
            "visual_select",
            "copy",
            "yank_hunk",
        ],
    ),
    (
        "Notes",
        &[
            "comment",
            "comment_file",
            "comment_kind",
            "filter_comments",
            "focus_comments",
            "edit_comment",
            "delete",
            "resend_comments",
        ],
    ),
    ("Send", &["send", "pick_target"]),
    (
        "Scope",
        &[
            "scope_all",
            "scope_branch",
            "scope_since_send",
            "round_prev",
            "round_next",
            "pick_base",
        ],
    ),
    (
        "Git",
        &[
            "stage",
            "stage_all",
            "stage_hunk",
            "stage_selection",
            "unstage",
            "unstage_all",
            "discard",
            "restore_discard",
            "commit",
            "commit_info",
            "rename_branch",
            "push",
            "force_push",
            "pull",
            "stash_push",
            "stash_pop",
            "refresh",
            "switch_worktree",
        ],
    ),
    (
        "View",
        &[
            "toggle_split",
            "toggle_comments",
            "toggle_view",
            "toggle_wrap",
            "context_more",
            "context_less",
            "history",
            "blame",
            "open_editor_tab",
            "open_editor_float",
        ],
    ),
    (
        "System",
        &["palette", "help", "newline", "confirm", "cancel", "quit"],
    ),
];

struct HelpSection {
    title: &'static str,
    items: Vec<(String, String)>,
}

fn help_sections(keys: &std::collections::HashMap<String, String>) -> Vec<HelpSection> {
    let mut sections: Vec<HelpSection> = Vec::new();
    let mut used: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for (title, actions) in HELP_GROUPS {
        let mut items: Vec<(String, String)> = Vec::new();
        for action in actions {
            if let Some(key) = keys.get(*action) {
                used.insert(action);
                items.push((key.clone(), action.replace('_', " ")));
            }
        }
        if !items.is_empty() {
            sections.push(HelpSection { title, items });
        }
    }
    let mut rest: Vec<(&String, &String)> = keys
        .iter()
        .filter(|(action, _)| !used.contains(action.as_str()))
        .collect();
    rest.sort_by(|a, b| a.0.cmp(b.0));
    if !rest.is_empty() {
        sections.push(HelpSection {
            title: "Other",
            items: rest
                .into_iter()
                .map(|(action, key)| (key.clone(), action.replace('_', " ")))
                .collect(),
        });
    }
    sections
}

fn help_widths(sections: &[HelpSection]) -> (usize, usize) {
    let key_w = sections
        .iter()
        .flat_map(|section| section.items.iter())
        .map(|(key, _)| key.chars().count())
        .max()
        .unwrap_or(4)
        .clamp(3, 9);
    let label_w = sections
        .iter()
        .flat_map(|section| section.items.iter())
        .map(|(_, label)| label.chars().count())
        .max()
        .unwrap_or(12)
        .clamp(10, 24);
    (key_w, label_w)
}

fn help_columns(sections: Vec<HelpSection>, cols: usize) -> Vec<Vec<HelpSection>> {
    let total: usize = sections
        .iter()
        .map(|section| 1 + section.items.len())
        .sum::<usize>()
        + sections.len().saturating_sub(1);
    let target = total.div_ceil(cols.max(1));
    let mut columns: Vec<Vec<HelpSection>> = vec![Vec::new()];
    let mut height = 0usize;
    for section in sections {
        let own = 1 + section.items.len();
        let extra = if height == 0 { own } else { own + 1 };
        if height > 0 && height + extra > target && columns.len() < cols {
            columns.push(Vec::new());
            height = 0;
        }
        height += if height == 0 { own } else { own + 1 };
        if let Some(last) = columns.last_mut() {
            last.push(section);
        }
    }
    columns.retain(|column| !column.is_empty());
    columns
}

fn help_column_lines(
    column: &[HelpSection],
    key_w: usize,
    label_w: usize,
    t: crate::theme::Theme,
) -> Vec<Line<'static>> {
    let col_w = key_w + label_w + 1;
    let mut lines = Vec::new();
    for (index, section) in column.iter().enumerate() {
        if index > 0 {
            lines.push(Line::default());
        }
        let rule = col_w.saturating_sub(section.title.chars().count() + 2);
        lines.push(Line::from(vec![
            Span::styled(
                format!("{} ", section.title),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ),
            Span::styled("─".repeat(rule), Style::default().fg(t.dim)),
        ]));
        for (key, label) in &section.items {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{:>width$}", key, width = key_w),
                    Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
                Span::styled(label.clone(), Style::default().fg(t.muted)),
            ]));
        }
    }
    lines
}

fn help_block(
    keys: &std::collections::HashMap<String, String>,
    t: crate::theme::Theme,
    width: usize,
) -> (Vec<Line<'static>>, usize) {
    let sections = help_sections(keys);
    let (key_w, label_w) = help_widths(&sections);
    let col_w = key_w + label_w + 1;
    let cols = (width / (col_w + 2)).clamp(1, 6);
    let columns = help_columns(sections, cols);
    let rendered: Vec<Vec<Line<'static>>> = columns
        .iter()
        .map(|column| help_column_lines(column, key_w, label_w, t))
        .collect();
    let rows = rendered.iter().map(Vec::len).max().unwrap_or(0);
    let mut lines: Vec<Line<'static>> = Vec::with_capacity(rows);
    for r in 0..rows {
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (index, column) in rendered.iter().enumerate() {
            match column.get(r) {
                Some(line) => {
                    let used = line.width();
                    spans.extend(line.spans.iter().cloned());
                    let gap = if index + 1 < rendered.len() { 2 } else { 0 };
                    let pad = col_w.saturating_sub(used) + gap;
                    if pad > 0 {
                        spans.push(Span::raw(" ".repeat(pad)));
                    }
                }
                None => {
                    if index + 1 < rendered.len() {
                        spans.push(Span::raw(" ".repeat(col_w + 2)));
                    }
                }
            }
        }
        lines.push(Line::from(spans));
    }
    (lines, rows)
}

fn help_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    help_block(&app.config.keys, app.theme(), width).0
}

fn help_height(app: &App, width: usize) -> u16 {
    let inner = (width as usize * 96 / 100).saturating_sub(4);
    let (_, rows) = help_block(&app.config.keys, app.theme(), inner);
    (rows + 4) as u16
}

pub fn body(frame: &mut Frame, ctx: &Ctx) -> Option<Vec<Line<'static>>> {
    let app = ctx.app;
    let t = app.theme();
    let accent = ctx.accent;
    let height = ctx.height;
    let field_width = ctx.width();
    let mut lines: Vec<Line<'static>> = Vec::new();
    match app.mode {
        Mode::WorktreePicker => {
            for (position, (path, branch)) in app.worktrees.iter().enumerate() {
                let selected = position == app.worktree_pick;
                lines.push(Line::from(vec![
                    Span::styled(
                        if selected { "▸ " } else { "  " },
                        Style::default().fg(t.accent),
                    ),
                    Span::styled(
                        format!("{:<32}", branch),
                        if selected {
                            Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                    Span::styled(path.clone(), Style::default().fg(t.dim)),
                ]));
            }
        }
        Mode::Palette => {
            lines.push(Line::from(Span::styled(
                format!("> {}", app.palette_query),
                Style::default().fg(t.text).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            let items = app.palette_items();
            let visible = (height as usize).saturating_sub(9).max(4);
            let start = app.palette_pick.saturating_sub(visible.saturating_sub(1));
            for (position, action) in items[start..].iter().take(visible).enumerate() {
                let selected = start + position == app.palette_pick;
                lines.push(Line::from(vec![
                    Span::styled(
                        if selected { "▸ " } else { "  " },
                        Style::default().fg(t.accent),
                    ),
                    Span::styled(
                        format!("{:<26}", action),
                        if selected {
                            Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                    Span::styled(action_key(app, action), Style::default().fg(t.dim)),
                ]));
            }
        }
        Mode::StashTitle => {
            lines.push(Line::from(Span::styled(
                "Stash the working tree (including untracked) under this title.",
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("> ", Style::default().fg(accent)),
                Span::raw(app.input.clone()),
                Span::styled("▏", Style::default().fg(accent)),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                if app.input.trim().is_empty() {
                    "empty title uses \"diffnote stash\""
                } else {
                    ""
                },
                Style::default().fg(t.dim),
            )));
        }
        Mode::StashPicker => {
            lines.push(Line::from(Span::styled(
                "Choose a stash to pop into the working tree.",
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            for (index, (reference, message)) in app.stashes.iter().enumerate() {
                let selected = index == app.stash_pick;
                lines.push(Line::from(vec![
                    Span::styled(
                        if selected { "▸ " } else { "  " },
                        Style::default().fg(if selected { accent } else { t.dim }),
                    ),
                    Span::styled(format!("{:<10}", reference), Style::default().fg(t.accent)),
                    Span::styled(
                        message.clone(),
                        if selected {
                            Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                ]));
            }
        }
        Mode::CommentInput | Mode::CommitInput => {
            let label = if app.mode == Mode::CommentInput {
                if app.editing_id.is_some() {
                    "Edit this comment. It will be queued again."
                } else {
                    "Comment on the selected diff line."
                }
            } else {
                "Message for the staged changes."
            };
            if app.mode == Mode::CommitInput {
                lines.push(Line::from(vec![
                    Span::styled("harness: ", Style::default().fg(t.dim)),
                    Span::styled(
                        if app.pending_generate.is_some() {
                            format!("{}  generating...", app.config.generate_harness)
                        } else {
                            app.config.generate_harness.clone()
                        },
                        Style::default().fg(accent),
                    ),
                ]));
            }
            for (index, candidate) in app.commit_candidates.iter().enumerate() {
                for (line_index, text) in candidate.lines().map(|line| line.to_string()).enumerate()
                {
                    let head = if line_index == 0 {
                        Span::styled(format!(" {}. ", index + 1), Style::default().fg(accent))
                    } else {
                        Span::raw("    ")
                    };
                    lines.push(Line::from(vec![
                        head,
                        Span::styled(text, Style::default().fg(t.text)),
                    ]));
                }
                lines.push(Line::from(""));
            }
            if !app.commit_candidates.is_empty() {
                lines.push(Line::from(""));
            }
            lines.push(Line::from(Span::styled(
                label,
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.input, field_width, accent, &t));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("·", Style::default().fg(t.dim)),
                Span::styled(
                    format!(" {} chars", app.input.chars().count()),
                    Style::default().fg(t.dim),
                ),
            ]));
        }
        Mode::Confirm => {
            let (head, sub) = confirm_copy(app);
            let head_color = if app.confirm_action.as_deref() == Some("force_push")
                || app
                    .confirm_action
                    .as_deref()
                    .is_some_and(|action| action.starts_with("discard:"))
            {
                t.danger
            } else {
                t.warn
            };
            lines.push(Line::from(Span::styled(
                head,
                Style::default().fg(head_color).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(sub, Style::default().fg(t.muted))));
            lines.push(Line::from(""));
        }
        Mode::TargetPicker => {
            let hint = if app.pending_send {
                "Choose a destination for your comments."
            } else {
                "Choose the default target."
            };
            lines.push(Line::from(Span::styled(hint, Style::default().fg(t.muted))));
            lines.push(Line::from(""));
            for (index, candidate) in app.candidates.iter().enumerate() {
                let selected = index == app.selected_target;
                let marker = if selected { "▸" } else { " " };
                let marker_style = if selected {
                    Style::default().fg(accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.dim)
                };
                let label_style = if selected {
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.muted)
                };
                let mut spans = vec![
                    Span::styled(marker, marker_style),
                    Span::raw(" "),
                    Span::styled(candidate.label.clone(), label_style),
                ];
                if candidate.active {
                    spans.push(Span::styled("  active", Style::default().fg(t.ok)));
                }
                lines.push(Line::from(spans));
            }
            lines.push(Line::from(""));
        }
        Mode::Help => {
            lines = help_lines(app, ctx.width());
        }
        Mode::FilePicker => {
            lines.push(Line::from(Span::styled(
                format!(
                    "Type a filename  ·  {} of {} files",
                    app.file_matches.len(),
                    app.snapshot.files.len()
                ),
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.file_query, field_width, accent, &t));
            lines.push(Line::from(""));
            let visible = (height as usize)
                .saturating_sub(9)
                .min(app.file_matches.len());
            let start = app.file_pick.saturating_sub(visible.saturating_sub(1));
            for (position, &index) in app.file_matches[start..].iter().take(visible).enumerate() {
                let selected = start + position == app.file_pick;
                let entry = &app.snapshot.files[index];
                let marker = if selected { "▸" } else { " " };
                lines.push(Line::from(vec![
                    Span::styled(
                        marker,
                        if selected {
                            Style::default().fg(accent).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.dim)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        entry.section.title(),
                        Style::default().fg(section_color(entry.section, &t)),
                    ),
                    Span::raw(" "),
                    Span::styled(
                        entry.path.clone(),
                        if selected {
                            Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                ]));
            }
            lines.push(Line::from(""));
        }
        Mode::PendingG => {
            let width = ctx.width().max(28);
            let inner_width = width.saturating_sub(2);
            let mut entries: Vec<(String, String)> = app
                .config
                .keys
                .iter()
                .filter(|(_, key)| key.starts_with('g') && key.len() > 1)
                .map(|(action, key)| (key.clone(), action.clone()))
                .collect();
            entries.sort_by(|a, b| git_group(&a.1).cmp(&git_group(&b.1)).then(a.0.cmp(&b.0)));
            let mut groups: Vec<(usize, Vec<(String, String)>)> = Vec::new();
            for (key, action) in entries {
                let group = git_group(&action);
                match groups.last_mut() {
                    Some((current, items)) if *current == group => items.push((key, action)),
                    _ => groups.push((group, vec![(key, action)])),
                }
            }
            for (group, items) in groups.iter() {
                let title = format!("─ {} ", GIT_GROUPS[*group]);
                let fill = inner_width.saturating_sub(title.chars().count());
                lines.push(Line::from(Span::styled(
                    format!("┌{}{}┐", title, "─".repeat(fill)),
                    Style::default().fg(t.dim),
                )));
                for (key, action) in items.iter() {
                    let head = format!(" {} ", key);
                    let cell = inner_width.saturating_sub(head.chars().count());
                    lines.push(Line::from(vec![
                        Span::styled("│", Style::default().fg(t.dim)),
                        Span::styled(
                            head,
                            Style::default().fg(accent).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            format!("{:<width$}", action, width = cell),
                            Style::default().fg(t.muted),
                        ),
                        Span::styled("│", Style::default().fg(t.dim)),
                    ]));
                }
                lines.push(Line::from(Span::styled(
                    format!("└{}┘", "─".repeat(inner_width)),
                    Style::default().fg(t.dim),
                )));
            }
            lines.push(Line::from(""));
        }
        Mode::History => {
            render_history(frame, ctx);
            return None;
        }
        Mode::DiffSearch => {
            lines.push(Line::from(Span::styled(
                format!("{} match(es)", app.search_hits.len()),
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.search_query, field_width, accent, &t));
            lines.push(Line::from(""));
        }
        Mode::CommandOutput => {
            lines.push(Line::from(Span::styled(
                app.command_title.clone(),
                Style::default().fg(t.accent),
            )));
            lines.push(Line::from(""));
            let body = if app.command_output.trim().is_empty() {
                "(no output)".to_string()
            } else {
                app.command_output.clone()
            };
            for text in body.lines() {
                lines.push(Line::from(Span::styled(
                    text.to_string(),
                    Style::default().fg(t.muted),
                )));
            }
        }
        Mode::BasePicker => {
            lines.push(Line::from(Span::styled(
                format!("Comparing against '{}'", app.config.base_branch),
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
            let visible = (height as usize)
                .saturating_sub(7)
                .min(app.base_branches.len())
                .max(1);
            let start = app.base_pick.saturating_sub(visible.saturating_sub(1));
            for (position, name) in app.base_branches[start..].iter().take(visible).enumerate() {
                let selected = start + position == app.base_pick;
                let marker = if selected { "▸" } else { " " };
                lines.push(Line::from(vec![
                    Span::styled(
                        marker,
                        if selected {
                            Style::default().fg(accent)
                        } else {
                            Style::default().fg(t.dim)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        name.clone(),
                        if selected {
                            Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(t.muted)
                        },
                    ),
                    if name == &app.config.base_branch {
                        Span::styled("  current", Style::default().fg(t.ok))
                    } else {
                        Span::raw("")
                    },
                ]));
            }
            lines.push(Line::from(""));
        }
        Mode::RenameInput => {
            lines.push(Line::from(Span::styled(
                format!("Rename '{}' to:", app.branch_state.current),
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(vec![
                Span::styled("harness: ", Style::default().fg(t.dim)),
                Span::styled(
                    if app.pending_generate.is_some() {
                        format!("{}  generating...", app.config.generate_harness)
                    } else {
                        app.config.generate_harness.clone()
                    },
                    Style::default().fg(accent),
                ),
            ]));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.rename_input, field_width, accent, &t));
            lines.push(Line::from(""));
            for (index, candidate) in app.branch_candidates.iter().enumerate() {
                lines.push(Line::from(vec![
                    Span::styled(format!(" {}. ", index + 1), Style::default().fg(accent)),
                    Span::styled(candidate.clone(), Style::default().fg(t.text)),
                ]));
            }
        }
        Mode::Loading => {
            lines.push(Line::from(Span::styled(
                "Running git command, please wait...",
                Style::default().fg(t.ok).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                app.loading_label.clone(),
                Style::default().fg(t.muted),
            )));
            lines.push(Line::from(""));
        }
        Mode::Visual | Mode::CommentPanel | Mode::Normal => {}
    }
    Some(lines)
}

fn confirm_copy(app: &App) -> (String, String) {
    match app.confirm_action.as_deref() {
        Some("stage_all") => (
            "Stage every changed file?".to_string(),
            "This adds all files to the index.".to_string(),
        ),
        Some("unstage_all") => (
            "Unstage every staged file?".to_string(),
            "Your working files are not changed.".to_string(),
        ),
        Some("pull") => (
            "Pull into this branch?".to_string(),
            "Runs git pull against the configured upstream.".to_string(),
        ),
        Some("push") => (
            "Push this branch to origin?".to_string(),
            format!("Runs git push -u origin {}.", app.branch_state.current),
        ),
        Some("force_push") => (
            "Force-with-lease push to origin?".to_string(),
            format!(
                "Runs git push -u origin {} --force-with-lease. Rewrites remote history.",
                app.branch_state.current
            ),
        ),
        Some(action) if action.starts_with("rename:") => (
            "Rename the current branch?".to_string(),
            "Only the local branch name changes.".to_string(),
        ),
        Some(action) if action.starts_with("discard:") => (
            "Throw away every change in this file?".to_string(),
            "Runs git restore, or git clean for an untracked file. The changes cannot be recovered.".to_string(),
        ),
        _ => (
            "The tree changed since the last render.".to_string(),
            "Refresh with r, or commit anyway.".to_string(),
        ),
    }
}

fn render_history(frame: &mut Frame, ctx: &Ctx) {
    let app = ctx.app;
    let t = app.theme();
    let accent = ctx.accent;
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(1)])
        .split(ctx.inner);
    let halves = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(rows[0]);
    let top = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(halves[0]);
    let panes = [top[0], top[1], halves[1]];
    let commit_keys = format!("{}/{}", app.config.key("down"), app.config.key("up"));
    let file_keys = format!(
        "{}/{}",
        app.config.key("scroll_left"),
        app.config.key("scroll_right")
    );
    let scroll_keys = format!("{}/{}", HISTORY_SCROLL_DOWN, HISTORY_SCROLL_UP);
    let mut bodies: Vec<Rect> = Vec::new();
    for (pane, label, keys) in [
        (panes[0], "commits", commit_keys.as_str()),
        (panes[1], "files", file_keys.as_str()),
        (panes[2], "diff", scroll_keys.as_str()),
    ] {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(t.dim))
            .title(Line::from(vec![
                Span::styled(format!(" {}  ", label), Style::default().fg(t.muted)),
                Span::styled(keys.to_string(), Style::default().fg(accent)),
                Span::raw(" "),
            ]));
        bodies.push(block.inner(pane));
        frame.render_widget(block, pane);
    }
    let visible = bodies[0].height as usize;

    let mut list_lines: Vec<Line<'static>> = Vec::new();
    let mut line_of_pick = 0usize;
    let mut last_date = String::new();
    for (index, entry) in app.history.iter().enumerate() {
        if entry.date != last_date {
            list_lines.push(Line::from(vec![
                Span::styled("  ── ", Style::default().fg(t.dim)),
                Span::styled(
                    entry.date.clone(),
                    Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ──", Style::default().fg(t.dim)),
            ]));
            last_date = entry.date.clone();
        }
        if index == app.history_pick {
            line_of_pick = list_lines.len();
        }
        let selected = index == app.history_pick;
        let marker = if selected { "▸" } else { " " };
        list_lines.push(Line::from(vec![
            Span::styled(
                marker,
                if selected {
                    Style::default().fg(accent)
                } else {
                    Style::default().fg(t.dim)
                },
            ),
            Span::raw(" "),
            Span::styled(entry.sha.clone(), Style::default().fg(t.warn)),
            Span::raw(" "),
            Span::styled(
                entry.subject.clone(),
                if selected {
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.muted)
                },
            ),
        ]));
        if selected {
            list_lines.push(Line::from(Span::styled(
                format!("    {} · {}", entry.author, entry.date),
                Style::default().fg(t.dim),
            )));
        }
    }
    let offset = if line_of_pick >= visible {
        line_of_pick - visible + 1
    } else {
        0
    };
    frame.render_widget(
        Paragraph::new(list_lines).scroll((offset as u16, 0)),
        bodies[0],
    );
    let mut file_lines: Vec<Line<'static>> = Vec::new();
    for (index, file) in app.history_files.iter().enumerate() {
        let selected = index == app.history_file_pick;
        let marker = if selected { "▸" } else { " " };
        file_lines.push(Line::from(vec![
            Span::styled(
                marker,
                if selected {
                    Style::default().fg(accent)
                } else {
                    Style::default().fg(t.dim)
                },
            ),
            Span::raw(" "),
            Span::styled(
                file.path.clone(),
                if selected {
                    Style::default().fg(t.text).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.muted)
                },
            ),
            Span::styled(format!(" +{}", file.added), Style::default().fg(t.ok)),
            Span::styled(format!(" -{}", file.removed), Style::default().fg(t.danger)),
        ]));
    }
    if file_lines.is_empty() {
        file_lines.push(Line::from(Span::styled(
            "  no files",
            Style::default().fg(t.dim),
        )));
    }
    let file_offset = if app.history_file_pick >= bodies[1].height as usize {
        app.history_file_pick - bodies[1].height as usize + 1
    } else {
        0
    };
    frame.render_widget(
        Paragraph::new(file_lines).scroll((file_offset as u16, 0)),
        bodies[1],
    );
    let mut diff_lines: Vec<Line<'static>> = Vec::new();
    if let Some(entry) = app.history.get(app.history_pick) {
        diff_lines.push(Line::from(vec![
            Span::styled(entry.sha.clone(), Style::default().fg(t.warn)),
            Span::styled(format!("  {}", entry.subject), Style::default().fg(t.text)),
        ]));
        diff_lines.push(Line::from(""));
    }
    if let Some(doc) = &app.history_diff {
        for diff_line in &doc.lines {
            let (prefix, color) = match diff_line.kind {
                LineKind::Header => ("  ", t.dim),
                LineKind::Hunk => ("", t.accent),
                LineKind::Context => ("  ", t.muted),
                LineKind::Add => ("+ ", t.ok),
                LineKind::Remove => ("- ", t.danger),
                LineKind::Conflict => ("! ", t.warn),
            };
            diff_lines.push(Line::from(Span::styled(
                format!("{}{}", prefix, diff_line.text),
                Style::default().fg(color),
            )));
        }
    } else {
        diff_lines.push(Line::from(Span::styled(
            "no diff",
            Style::default().fg(t.dim),
        )));
    }
    frame.render_widget(
        Paragraph::new(diff_lines).scroll((app.history_scroll as u16, 0)),
        bodies[2],
    );
    let hint = Line::from(vec![
        Span::styled(
            format!("  {}/{}", app.history_pick + 1, app.history.len()),
            Style::default().fg(t.accent),
        ),
        Span::styled("   ", Style::default()),
        Span::styled(commit_keys, Style::default().fg(accent)),
        Span::styled(" select   ", Style::default().fg(t.muted)),
        Span::styled(scroll_keys, Style::default().fg(accent)),
        Span::styled(" scroll diff   ", Style::default().fg(t.muted)),
        Span::styled(file_keys, Style::default().fg(accent)),
        Span::styled(" file   ", Style::default().fg(t.muted)),
        Span::styled("Enter/Esc", Style::default().fg(accent)),
        Span::styled(" close", Style::default().fg(t.muted)),
    ]);
    frame.render_widget(Paragraph::new(hint), rows[1]);
}

#[cfg(test)]
mod help_layout_tests {
    use super::*;

    #[test]
    fn every_default_key_lands_in_a_named_section() {
        let config = crate::config::Config::defaults();
        let sections = help_sections(&config.keys);
        let items: usize = sections.iter().map(|section| section.items.len()).sum();
        assert_eq!(items, config.keys.len());
        assert!(
            !sections.iter().any(|section| section.title == "Other"),
            "an action is missing from HELP_GROUPS"
        );
        assert!(sections.len() >= 8);
    }

    #[test]
    fn sections_stay_whole_and_the_block_fits_the_width() {
        let config = crate::config::Config::defaults();
        let theme = crate::theme::Theme::new(false);
        let (lines, rows) = help_block(&config.keys, theme, 240);
        assert!(lines.iter().all(|line| line.width() <= 240));
        assert!(rows < config.keys.len(), "columns should compress the list");
        let flat: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
        for title in [
            "Move", "Files", "Notes", "Send", "Scope", "Git", "View", "System",
        ] {
            assert!(
                flat.iter().any(|line| line.contains(title)),
                "section {title} missing"
            );
        }
    }

    #[test]
    fn narrow_terminals_fall_back_to_one_column() {
        let config = crate::config::Config::defaults();
        let theme = crate::theme::Theme::new(false);
        let (lines, rows) = help_block(&config.keys, theme, 30);
        assert_eq!(rows, lines.len());
        assert!(lines.iter().all(|line| line.width() <= 30));
        let joined = lines
            .iter()
            .map(|line| line.to_string())
            .collect::<Vec<String>>()
            .join("\n");
        assert!(joined.contains("Move"));
        assert!(joined.contains("System"));
    }
}
