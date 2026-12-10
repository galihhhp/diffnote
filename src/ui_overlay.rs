use crate::app::{App, Mode};
use crate::diff::LineKind;
use crate::ui::{action_key, field_lines, git_group, section_color, GIT_GROUPS};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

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

pub fn frame(app: &App) -> Option<(&'static str, u16, u16, Vec<(&'static str, &'static str)>)> {
    let frame = match app.mode {
        Mode::CommentInput => (
            if app.editing_id.is_some() {
                " Edit comment "
            } else {
                " New comment "
            },
            64,
            10,
            vec![("Enter", "save"), ("C-j / S-Enter", "new line"), ("Esc", "cancel")],
        ),
        Mode::CommitInput => (
            " Commit message ",
            64,
            10,
            vec![("Enter", "commit"), ("C-j / S-Enter", "new line"), ("Esc", "cancel")],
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
            84,
            (app.config.keys.len().div_ceil(2) as u16 + 6).min(34),
            vec![("?", "close")],
        ),
        Mode::FilePicker => (
            " Jump to file ",
            78,
            (app.file_matches.len() as u16 + 9).min(30),
            vec![("Enter", "jump"), ("Esc", "cancel")],
        ),
        Mode::PendingG => (
            " Git commands ",
            72,
            (app.config
                .keys
                .values()
                .filter(|key| key.starts_with('g') && key.len() > 1)
                .count() as u16
                / 2
                + 12)
                .min(28),
            vec![("Esc", "cancel")],
        ),
        Mode::History => (
            " Commit history ",
            84,
            26,
            vec![("↑/↓", "select"), ("Enter", "close"), ("Esc", "close")],
        ),
        Mode::DiffSearch => (
            " Search in diff ",
            72,
            9,
            vec![("Enter", "close"), ("n/N", "next/prev"), ("Esc", "close")],
        ),
        Mode::CommandOutput => (
            " Command output ",
            84,
            24,
            vec![("Esc", "close")],
        ),
        Mode::BranchInput => (
            " New branch from base ",
            64,
            10,
            vec![("Enter", "create"), ("Esc", "cancel")],
        ),
        Mode::BasePicker => (
            " Choose base branch ",
            62,
            (app.base_branches.len() as u16 + 9).clamp(12, 26),
            vec![("Enter", "select"), ("Esc", "cancel")],
        ),
        Mode::RenameInput => (
            " Rename branch ",
            64,
            10,
            vec![("Enter", "continue"), ("Esc", "cancel")],
        ),
        Mode::Loading => (
            " Working ",
            62,
            8,
            vec![("Esc", "wait")],
        ),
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
        Mode::Visual | Mode::CommentPanel | Mode::PullPanel | Mode::Normal => return None,
    };
    Some(frame)
}

pub fn body(frame: &mut Frame, ctx: &Ctx) -> Option<Vec<Line<'static>>> {
    let app = ctx.app;
    let accent = ctx.accent;
    let height = ctx.height;
    let field_width = ctx.width();
    let mut lines: Vec<Line<'static>> = Vec::new();
    match app.mode {
        Mode::Palette => {
            lines.push(Line::from(Span::styled(
                format!("> {}", app.palette_query),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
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
                        Style::default().fg(Color::LightCyan),
                    ),
                    Span::styled(
                        format!("{:<26}", action),
                        if selected {
                            Style::default()
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                    Span::styled(action_key(app, action), Style::default().fg(Color::DarkGray)),
                ]));
            }
        }
        Mode::StashTitle => {
            lines.push(Line::from(Span::styled(
                "Stash the working tree (including untracked) under this title.",
                Style::default().fg(Color::Gray),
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
                Style::default().fg(Color::DarkGray),
            )));
        }
        Mode::StashPicker => {
            lines.push(Line::from(Span::styled(
                "Choose a stash to pop into the working tree.",
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            for (index, (reference, message)) in app.stashes.iter().enumerate() {
                let selected = index == app.stash_pick;
                lines.push(Line::from(vec![
                    Span::styled(
                        if selected { "▸ " } else { "  " },
                        Style::default().fg(if selected { accent } else { Color::DarkGray }),
                    ),
                    Span::styled(
                        format!("{:<10}", reference),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(
                        message.clone(),
                        if selected {
                            Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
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
            lines.push(Line::from(Span::styled(
                label,
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.input, field_width, accent));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("·", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    format!(" {} chars", app.input.chars().count()),
                    Style::default().fg(Color::DarkGray),
                ),
            ]));
        }
        Mode::Confirm => {
            let (head, sub) = confirm_copy(app);
            let head_color = if app.confirm_action.as_deref() == Some("force_push")
                || app.confirm_action.as_deref() == Some("abort_op")
                || app
                    .confirm_action
                    .as_deref()
                    .is_some_and(|action| action.starts_with("discard:"))
            {
                Color::Red
            } else {
                Color::Yellow
            };
            lines.push(Line::from(Span::styled(
                head,
                Style::default().fg(head_color).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                sub,
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
        }
        Mode::TargetPicker => {
            let hint = if app.pending_send {
                "Choose a destination for your comments."
            } else {
                "Choose the default target."
            };
            lines.push(Line::from(Span::styled(
                hint,
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            for (index, candidate) in app.candidates.iter().enumerate() {
                let selected = index == app.selected_target;
                let marker = if selected { "▸" } else { " " };
                let marker_style = if selected {
                    Style::default().fg(accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                let label_style = if selected {
                    Style::default().fg(Color::White).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                };
                let mut spans = vec![
                    Span::styled(marker, marker_style),
                    Span::raw(" "),
                    Span::styled(candidate.label.clone(), label_style),
                ];
                if candidate.active {
                    spans.push(Span::styled(
                        "  active",
                        Style::default().fg(Color::Green),
                    ));
                }
                lines.push(Line::from(spans));
            }
            lines.push(Line::from(""));
        }
        Mode::Help => {
            let mut entries: Vec<(&String, &String)> = app.config.keys.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            let half = entries.len().div_ceil(2);
            for row in 0..half {
                let mut spans = Vec::new();
                for column in 0..2 {
                    let Some((action, key)) = entries.get(row + column * half) else {
                        continue;
                    };
                    if column > 0 {
                        spans.push(Span::raw("   "));
                    }
                    spans.push(Span::styled(
                        format!(" {:>8} ", key),
                        Style::default()
                            .fg(accent)
                            .add_modifier(Modifier::BOLD),
                    ));
                    spans.push(Span::styled(
                        format!("  {:<22}", action),
                        Style::default().fg(Color::Gray),
                    ));
                }
                lines.push(Line::from(spans));
            }
            lines.push(Line::from(""));
        }
        Mode::FilePicker => {
            lines.push(Line::from(Span::styled(
                format!(
                    "Type a filename  ·  {} of {} files",
                    app.file_matches.len(),
                    app.snapshot.files.len()
                ),
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.file_query, field_width, accent));
            lines.push(Line::from(""));
            let visible = (height as usize).saturating_sub(9).min(app.file_matches.len());
            let start = app
                .file_pick
                .saturating_sub(visible.saturating_sub(1));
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
                            Style::default().fg(Color::DarkGray)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        entry.section.title(),
                        Style::default().fg(section_color(entry.section)),
                    ),
                    Span::raw(" "),
                    Span::styled(
                        entry.path.clone(),
                        if selected {
                            Style::default()
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                ]));
            }
            lines.push(Line::from(""));
        }
        Mode::PendingG => {
            lines.push(Line::from(Span::styled(
                "Git commands",
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            let mut entries: Vec<(String, String)> = app
                .config
                .keys
                .iter()
                .filter(|(_, key)| key.starts_with('g') && key.len() > 1)
                .map(|(action, key)| (key.clone(), action.clone()))
                .collect();
            entries.sort_by(|a, b| {
                git_group(&a.1)
                    .cmp(&git_group(&b.1))
                    .then(a.0.cmp(&b.0))
            });
            let mut groups: Vec<(usize, Vec<(String, String)>)> = Vec::new();
            for (key, action) in entries {
                let group = git_group(&action);
                match groups.last_mut() {
                    Some((current, items)) if *current == group => items.push((key, action)),
                    _ => groups.push((group, vec![(key, action)])),
                }
            }
            for (group, items) in groups.iter() {
                lines.push(Line::from(Span::styled(
                    format!(" {}", GIT_GROUPS[*group]),
                    Style::default()
                        .fg(Color::DarkGray)
                        .add_modifier(Modifier::BOLD),
                )));
                let half = items.len().div_ceil(2);
                for row in 0..half {
                    let mut spans = Vec::new();
                    for item in [items.get(row), items.get(row + half)] {
                        match item {
                            Some((key, action)) => {
                                spans.push(Span::styled(
                                    format!(" {:<3}", key),
                                    Style::default().fg(accent).add_modifier(Modifier::BOLD),
                                ));
                                spans.push(Span::styled(
                                    format!("{:<17}", action),
                                    Style::default().fg(Color::Gray),
                                ));
                            }
                            None => spans.push(Span::raw(" ".repeat(20))),
                        }
                    }
                    lines.push(Line::from(spans));
                }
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
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.search_query, field_width, accent));
            lines.push(Line::from(""));
        }
        Mode::CommandOutput => {
            lines.push(Line::from(Span::styled(
                app.command_title.clone(),
                Style::default().fg(Color::LightBlue),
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
                    Style::default().fg(Color::Gray),
                )));
            }
        }
        Mode::BranchInput => {
            lines.push(Line::from(Span::styled(
                format!("Create a branch from '{}'", app.config.base_branch),
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.branch_input, field_width, accent));
            lines.push(Line::from(""));
        }
        Mode::BasePicker => {
            lines.push(Line::from(Span::styled(
                format!("Comparing against '{}'", app.config.base_branch),
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            let visible = (height as usize).saturating_sub(7).min(app.base_branches.len()).max(1);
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
                            Style::default().fg(Color::DarkGray)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        name.clone(),
                        if selected {
                            Style::default()
                                .fg(Color::White)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default().fg(Color::Gray)
                        },
                    ),
                    if name == &app.config.base_branch {
                        Span::styled("  current", Style::default().fg(Color::Green))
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
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
            lines.extend(field_lines(&app.rename_input, field_width, accent));
            lines.push(Line::from(""));
        }
        Mode::Loading => {
            lines.push(Line::from(Span::styled(
                "Running git command, please wait...",
                Style::default().fg(Color::LightGreen).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                app.loading_label.clone(),
                Style::default().fg(Color::Gray),
            )));
            lines.push(Line::from(""));
        }
        Mode::Visual | Mode::CommentPanel | Mode::PullPanel | Mode::Normal => {}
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
        Some("abort_op") => (
            "Abort the operation?".to_string(),
            "Drops the in-progress merge, rebase, cherry-pick, or revert and every conflict resolution you made.".to_string(),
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
    let accent = ctx.accent;
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(4), Constraint::Length(1)])
        .split(ctx.inner);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(rows[0]);
    let visible = columns[0].height as usize;
    let mut list_lines: Vec<Line<'static>> = Vec::new();
    let mut line_of_pick = 0usize;
    let mut last_date = String::new();
    for (index, entry) in app.history.iter().enumerate() {
        if entry.date != last_date {
            list_lines.push(Line::from(vec![
                Span::styled("  ── ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    entry.date.clone(),
                    Style::default()
                        .fg(Color::LightBlue)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ──", Style::default().fg(Color::DarkGray)),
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
                    Style::default().fg(Color::DarkGray)
                },
            ),
            Span::raw(" "),
            Span::styled(entry.sha.clone(), Style::default().fg(Color::Yellow)),
            Span::raw(" "),
            Span::styled(
                entry.subject.clone(),
                if selected {
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                },
            ),
        ]));
        if selected {
            list_lines.push(Line::from(Span::styled(
                format!("    {} · {}", entry.author, entry.date),
                Style::default().fg(Color::DarkGray),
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
        columns[0],
    );
    let mut diff_lines: Vec<Line<'static>> = Vec::new();
    if let Some(entry) = app.history.get(app.history_pick) {
        diff_lines.push(Line::from(vec![
            Span::styled(
                entry.sha.clone(),
                Style::default().fg(Color::Yellow),
            ),
            Span::styled(
                format!("  {}", entry.subject),
                Style::default().fg(Color::White),
            ),
        ]));
        diff_lines.push(Line::from(""));
    }
    if let Some(doc) = &app.history_diff {
        for diff_line in &doc.lines {
            let (prefix, color) = match diff_line.kind {
                LineKind::Header => ("  ", Color::DarkGray),
                LineKind::Hunk => ("", Color::Cyan),
                LineKind::Context => ("  ", Color::Gray),
                LineKind::Add => ("+ ", Color::Green),
                LineKind::Remove => ("- ", Color::Red),
                LineKind::Conflict => ("! ", Color::LightYellow),
            };
            diff_lines.push(Line::from(Span::styled(
                format!("{}{}", prefix, diff_line.text),
                Style::default().fg(color),
            )));
        }
    } else {
        diff_lines.push(Line::from(Span::styled(
            "no diff",
            Style::default().fg(Color::DarkGray),
        )));
    }
    frame.render_widget(
        Paragraph::new(diff_lines).scroll((app.history_scroll as u16, 0)),
        columns[1],
    );
    let hint = Line::from(vec![
        Span::styled(
            format!("  {}/{}", app.history_pick + 1, app.history.len()),
            Style::default().fg(Color::LightBlue),
        ),
        Span::styled("   ", Style::default()),
        Span::styled("↑/↓", Style::default().fg(accent)),
        Span::styled(" select   ", Style::default().fg(Color::Gray)),
        Span::styled("J/K", Style::default().fg(accent)),
        Span::styled(" scroll diff   ", Style::default().fg(Color::Gray)),
        Span::styled("Enter/Esc", Style::default().fg(accent)),
        Span::styled(" close", Style::default().fg(Color::Gray)),
    ]);
    frame.render_widget(Paragraph::new(hint), rows[1]);
}
