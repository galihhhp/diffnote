use crate::app::{App, Mode, Scope, View};
use crate::diff::{DiffDoc, LineKind, SplitCell, SplitRow};
use crate::git::Section;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use ratatui::Frame;

fn dialog_rect(width_pct: u16, height: u16, area: Rect) -> Rect {
    let width = (area.width * width_pct / 100).min(area.width);
    let height = height.min(area.height.saturating_sub(2));
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length((area.height.saturating_sub(height)) / 2),
            Constraint::Length(height),
            Constraint::Min(0),
        ])
        .split(area);
    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length((area.width.saturating_sub(width)) / 2),
            Constraint::Length(width),
            Constraint::Min(0),
        ])
        .split(vertical[1]);
    horizontal[1]
}

fn mode_accent(mode: &Mode) -> Color {
    match mode {
        Mode::CommentInput | Mode::CommitInput | Mode::PendingG => Color::Cyan,
        Mode::Confirm => Color::Yellow,
        Mode::TargetPicker => Color::Green,
        Mode::Help => Color::Magenta,
        Mode::FilePicker => Color::LightBlue,
        Mode::History => Color::LightYellow,
        Mode::DiffSearch => Color::LightCyan,
        Mode::CommentPanel => Color::LightMagenta,
        Mode::PullPanel => Color::LightCyan,
        Mode::CommandOutput => Color::LightGreen,
        Mode::BranchInput => Color::LightCyan,
        Mode::BasePicker => Color::LightBlue,
        Mode::RenameInput => Color::LightYellow,
        Mode::Loading => Color::LightGreen,
        Mode::Visual => Color::LightYellow,
        Mode::StashPicker => Color::LightBlue,
        Mode::StashTitle => Color::LightCyan,
        Mode::Palette => Color::LightCyan,
        Mode::Normal => Color::Gray,
    }
}

pub(crate) fn field_lines<'a>(value: &str, width: usize, accent: Color) -> Vec<Line<'a>> {
    let inner = width.saturating_sub(4).max(8);
    let text_width = inner.saturating_sub(2);
    let mut rows: Vec<String> = Vec::new();
    for raw in value.split('\n') {
        if raw.is_empty() {
            rows.push(String::new());
            continue;
        }
        let mut current = String::new();
        for character in raw.chars() {
            if current.chars().count() >= text_width {
                rows.push(current);
                current = String::new();
            }
            current.push(character);
        }
        rows.push(current);
    }
    if let Some(last) = rows.last_mut() {
        last.push('▌');
    }
    let mut lines = vec![Line::from(Span::styled(
        format!("╭{}╮", "─".repeat(inner)),
        Style::default().fg(accent),
    ))];
    for row in rows {
        lines.push(Line::from(vec![
            Span::styled("│", Style::default().fg(accent)),
            Span::styled(
                format!(" {:<width$} ", row, width = text_width),
                Style::default().fg(Color::White),
            ),
            Span::styled("│", Style::default().fg(accent)),
        ]));
    }
    lines.push(Line::from(Span::styled(
        format!("╰{}╯", "─".repeat(inner)),
        Style::default().fg(accent),
    )));
    lines
}

pub(crate) fn action_key(app: &App, action: &str) -> String {
    app.config.keys.get(action).cloned().unwrap_or_default()
}

fn footer_hint<'a>(keys: &[(&str, &str)], accent: Color) -> Line<'a> {
    let mut spans = Vec::new();
    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled("   ", Style::default().fg(Color::DarkGray)));
        }
        spans.push(Span::styled(
            format!(" {} ", key),
            Style::default()
                .fg(accent)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {}", label),
            Style::default().fg(Color::Gray),
        ));
    }
    Line::from(spans)
}
pub(crate) fn section_color(section: Section) -> Color {
    match section {
        Section::Staged => Color::Green,
        Section::Unstaged => Color::Yellow,
        Section::Unmerged => Color::LightRed,
        Section::Untracked => Color::Cyan,
        Section::Review => Color::LightMagenta,
    }
}

fn status_color(status: &str) -> Color {
    let code = status.trim();
    if code == "??" {
        return Color::Cyan;
    }
    if code.contains('U') {
        return Color::LightRed;
    }
    if code.contains('D') {
        return Color::Red;
    }
    if code.contains('A') {
        return Color::Green;
    }
    if code.contains('M') || code.contains('R') {
        return Color::Yellow;
    }
    Color::Gray
}

const SELECT_BG: Color = Color::Rgb(38, 50, 68);

fn selected_range(app: &App, index: usize) -> bool {
    if app.mode != Mode::Visual {
        return false;
    }
    app.visual_anchor
        .map(|anchor| (anchor.min(app.cursor)..=anchor.max(app.cursor)).contains(&index))
        .unwrap_or(false)
}

fn prefix_style(kind: LineKind) -> Style {
    match kind {
        LineKind::Add => Style::default()
            .fg(Color::LightGreen)
            .add_modifier(Modifier::BOLD),
        LineKind::Remove => Style::default()
            .fg(Color::LightRed)
            .add_modifier(Modifier::BOLD),
        LineKind::Hunk => Style::default().fg(Color::Cyan),
        LineKind::Header => Style::default().fg(Color::DarkGray),
        LineKind::Context => Style::default().fg(Color::DarkGray),
        LineKind::Conflict => Style::default()
            .fg(Color::LightYellow)
            .add_modifier(Modifier::BOLD),
    }
}

fn add_tint(app: &App) -> Color {
    if app.config.light {
        Color::Rgb(198, 232, 198)
    } else {
        Color::Rgb(24, 58, 32)
    }
}

fn remove_tint(app: &App) -> Color {
    if app.config.light {
        Color::Rgb(240, 205, 205)
    } else {
        Color::Rgb(70, 26, 30)
    }
}

fn emphasis_spans(
    app: &App,
    text: &str,
    style: Style,
    kind: LineKind,
    ranges: &[(usize, usize)],
) -> Vec<Span<'static>> {
    let tint = match kind {
        LineKind::Add => add_tint(app),
        _ => remove_tint(app),
    };
    let chars: Vec<char> = text.chars().collect();
    let mut spans = Vec::new();
    let mut cursor = 0;
    for (start, end) in ranges {
        let start = (*start).min(chars.len());
        let end = (*end).min(chars.len());
        if start > cursor {
            spans.push(Span::styled(
                chars[cursor..start].iter().collect::<String>(),
                style,
            ));
        }
        if end > start {
            spans.push(Span::styled(
                chars[start..end].iter().collect::<String>(),
                style.bg(tint),
            ));
        }
        cursor = cursor.max(end);
    }
    if cursor < chars.len() {
        spans.push(Span::styled(chars[cursor..].iter().collect::<String>(), style));
    }
    spans
}

fn text_spans(
    app: &App,
    key: &str,
    index: usize,
    text: &str,
    style: Style,
    kind: LineKind,
    emphasis: Option<&Vec<(usize, usize)>>,
) -> Vec<Span<'static>> {
    if matches!(kind, LineKind::Add | LineKind::Remove)
        && let Some(ranges) = emphasis
        && !ranges.is_empty()
    {
        return emphasis_spans(app, text, style, kind, ranges);
    }
    if kind == LineKind::Context
        && let Some(tokens) = app.tokens.get(key).and_then(|lines| lines.get(index))
            && !tokens.is_empty() {
                return tokens
                    .iter()
                    .map(|(chunk, color)| Span::styled(chunk.clone(), style.fg(*color)))
                    .collect();
            }
    vec![Span::styled(text.to_string(), style)]
}

fn blame_span(app: &App) -> Option<Span<'static>> {
    let blame = app.blame.as_ref()?;
    let mut text = format!("   {} {}", blame.short, blame.author);
    if !blame.age.is_empty() {
        text.push_str(" · ");
        text.push_str(&blame.age);
    }
    Some(Span::styled(
        text,
        Style::default()
            .fg(Color::DarkGray)
            .add_modifier(Modifier::ITALIC),
    ))
}

fn split_cell_line(
    app: &App,
    key: &str,
    doc_index: usize,
    cell_index: usize,
    cell: Option<&SplitCell>,
    highlight: bool,
    mark_count: usize,
    show_blame: bool,
    emphasis: &std::collections::HashMap<usize, Vec<(usize, usize)>>,
) -> Line<'static> {
    let Some(cell) = cell else {
        return Line::from(Span::styled("~", Style::default().fg(Color::DarkGray)));
    };
    let prefix = match cell.kind {
        LineKind::Header => "  ",
        LineKind::Hunk => "",
        LineKind::Context => "  ",
        LineKind::Add => "+ ",
        LineKind::Remove => "- ",
        LineKind::Conflict => "! ",
    };
    let color = match cell.kind {
        LineKind::Header => Color::DarkGray,
        LineKind::Hunk => Color::Cyan,
        LineKind::Context => Color::Gray,
        LineKind::Add => Color::LightGreen,
        LineKind::Remove => Color::LightRed,
        LineKind::Conflict => Color::LightYellow,
    };
    let number = cell
        .number
        .map(|value| format!("{:>5} ", value))
        .unwrap_or_else(|| "      ".to_string());
    let badge = if mark_count > 0 {
        format!(
            "◆{}",
            if mark_count > 1 {
                mark_count.to_string()
            } else {
                " ".to_string()
            }
        )
    } else {
        "  ".to_string()
    };
    let badge_style = if mark_count > 0 {
        Style::default()
            .fg(Color::LightYellow)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let mut style = Style::default().fg(color);
    if mark_count > 0 {
        style = style.fg(Color::LightYellow).add_modifier(Modifier::BOLD);
    }
    if selected_range(app, doc_index) {
        style = style.bg(SELECT_BG).add_modifier(Modifier::BOLD);
    }
    if highlight {
        style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    }
    let mut number_style = Style::default().fg(match cell.kind {
        LineKind::Add => Color::Green,
        LineKind::Remove => Color::Red,
        _ => Color::DarkGray,
    });
    if highlight || selected_range(app, doc_index) {
        number_style = number_style.add_modifier(Modifier::BOLD);
    }
    if selected_range(app, doc_index) {
        number_style = number_style.bg(SELECT_BG);
    }
    let mut prefix_span_style = prefix_style(cell.kind);
    if highlight {
        prefix_span_style = prefix_span_style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    }
    if selected_range(app, doc_index) {
        prefix_span_style = prefix_span_style.bg(SELECT_BG).add_modifier(Modifier::BOLD);
    }
    let mut spans = vec![
        Span::styled(badge, badge_style),
        Span::styled(number, number_style),
        Span::styled(prefix.to_string(), prefix_span_style),
    ];
    spans.extend(text_spans(
        app,
        key,
        doc_index,
        &cell.text,
        style,
        cell.kind,
        emphasis.get(&cell_index),
    ));
    if show_blame && let Some(span) = blame_span(app) {
        spans.push(span);
    }
    Line::from(spans)
}

fn split_panes(app: &App, doc: &DiffDoc, rows: &[SplitRow], key: &str) -> (Vec<Line<'static>>, Vec<Line<'static>>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let emphasis = crate::diff::pair_word_changes(doc);
    for row in rows {
        let highlight = row.doc_index == app.cursor;
        let number = row
            .left
            .as_ref()
            .or(row.right.as_ref())
            .and_then(|cell| cell.number)
            .unwrap_or(0);
        let mark_count = app
            .comments
            .for_line(&doc.path, number)
            .len();
        left.push(split_cell_line(
            app,
            key,
            row.doc_index,
            row.left.as_ref().map(|cell| cell.index).unwrap_or(row.doc_index),
            row.left.as_ref(),
            highlight,
            mark_count,
            false,
            &emphasis,
        ));
        right.push(split_cell_line(
            app,
            key,
            row.doc_index,
            row.right.as_ref().map(|cell| cell.index).unwrap_or(row.doc_index),
            row.right.as_ref(),
            highlight,
            mark_count,
            highlight,
            &emphasis,
        ));
    }
    (left, right)
}

fn diff_lines(app: &App, doc: &DiffDoc, key: &str) -> Vec<Line<'static>> {
    let hits: std::collections::HashSet<usize> =
        app.search_hits.iter().copied().collect();
    let emphasis = crate::diff::pair_word_changes(doc);
    doc.lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let prefix = match line.kind {
                LineKind::Header => "  ",
                LineKind::Hunk => "",
                LineKind::Context => "  ",
                LineKind::Add => "+ ",
                LineKind::Remove => "- ",
                LineKind::Conflict => "! ",
            };
            let color = match line.kind {
                LineKind::Header => Color::DarkGray,
                LineKind::Hunk => Color::Cyan,
                LineKind::Context => Color::Gray,
                LineKind::Add => Color::LightGreen,
                LineKind::Remove => Color::LightRed,
                LineKind::Conflict => Color::LightYellow,
            };
            let number = line
                .new_no
                .or(line.old_no)
                .map(|value| format!("{:>5} ", value))
                .unwrap_or_else(|| "      ".to_string());
            let mark_count = app
                .comments
                .for_line(&doc.path, line.new_no.or(line.old_no).unwrap_or(0))
                .len();
            let badge = if mark_count > 0 {
                format!(
                    "◆{}",
                    if mark_count > 1 {
                        mark_count.to_string()
                    } else {
                        " ".to_string()
                    }
                )
            } else {
                "  ".to_string()
            };
            let badge_style = if mark_count > 0 {
                Style::default()
                    .fg(Color::LightYellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let mut style = Style::default().fg(color);
            if mark_count > 0 {
                style = style.fg(Color::LightYellow).add_modifier(Modifier::BOLD);
            }
            if hits.contains(&index) {
                style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            }
            let mut number_style = Style::default().fg(match line.kind {
                LineKind::Add => Color::Green,
                LineKind::Remove => Color::Red,
                _ => Color::DarkGray,
            });
            let mut prefix_span_style = prefix_style(line.kind);
            if index == app.cursor {
                style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                number_style = Style::default()
                    .fg(Color::Gray)
                    .add_modifier(Modifier::BOLD);
                prefix_span_style = prefix_style(line.kind)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            }
            if selected_range(app, index) {
                style = style.bg(SELECT_BG).add_modifier(Modifier::BOLD);
                number_style = number_style.bg(SELECT_BG);
                prefix_span_style = prefix_span_style.bg(SELECT_BG);
            }
            let mut spans = vec![
                Span::styled(badge, badge_style),
                Span::styled(number, number_style),
                Span::styled(prefix.to_string(), prefix_span_style),
            ];
            spans.extend(text_spans(
                app,
                key,
                index,
                &line.text,
                style,
                line.kind,
                emphasis.get(&index),
            ));
            if index == app.cursor && let Some(span) = blame_span(app) {
                spans.push(span);
            }
            Line::from(spans)
        })
        .collect()
}

fn draw_files(frame: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .snapshot
        .files
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let selected = index == app.selected;
            let marker = if selected { ">" } else { " " };
            let reviewed = app.session.is_reviewed(&app.review_key, &entry.path);
            let color = section_color(entry.section);
            let comment_count = app
                .comments
                .items
                .iter()
                .filter(|comment| comment.path == entry.path)
                .count();
            let path_style = if selected {
                Style::default().fg(color).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(color)
            };
            let path_style = if reviewed {
                path_style.add_modifier(Modifier::DIM)
            } else {
                path_style
            };
            let mut spans = vec![
                Span::styled(
                    marker,
                    if selected {
                        Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
                Span::raw(" "),
                Span::styled(
                    "▌",
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
                Span::styled(
                    format!("{:>2}", entry.status),
                    Style::default().fg(status_color(&entry.status)),
                ),
                Span::raw(" "),
                Span::styled(
                    if reviewed { "✓" } else { " " },
                    if reviewed {
                        Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
                Span::raw(" "),
                Span::styled(entry.path.clone(), path_style),
            ];
            if comment_count > 0 {
                spans.push(Span::styled(
                    format!("  ◆{}", comment_count),
                    Style::default()
                        .fg(Color::LightYellow)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let mut staged = 0usize;
    let mut unstaged = 0usize;
    let mut untracked = 0usize;
    let mut conflicts = 0usize;
    let mut vs_base = 0usize;
    for entry in &app.snapshot.files {
        match entry.section {
            Section::Staged => staged += 1,
            Section::Unstaged => unstaged += 1,
            Section::Unmerged => conflicts += 1,
            Section::Untracked => untracked += 1,
            Section::Review => vs_base += 1,
        }
    }
    let title = if vs_base > 0 {
        format!("Files  {} vs base", vs_base)
    } else if conflicts > 0 {
        format!("Files  +{} ~{} ?{} !{}", staged, unstaged, untracked, conflicts)
    } else {
        format!("Files  +{} ~{} ?{}", staged, unstaged, untracked)
    };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    let mut state = ListState::default();
    state.select(Some(app.selected));
    frame.render_stateful_widget(list, area, &mut state);
    app.files_area
        .set(Some((area.x, area.y, area.width, area.height)));
    app.files_offset.set(state.offset());
}

fn draw_diff(frame: &mut Frame, app: &App, area: Rect) {
    let Some(doc) = app.current_doc() else {
        let empty = Paragraph::new("no changes")
            .block(Block::default().borders(Borders::ALL).title("Diff"));
        frame.render_widget(empty, area);
        return;
    };
    let section = match app.current_file() {
        Some(entry) if entry.section == Section::Unmerged => {
            format!("Conflicts · {}", crate::git::conflict_label(&entry.status))
        }
        Some(entry) => entry.section.title().to_string(),
        None => "Diff".to_string(),
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(if app.split {
            format!("{} [{}]  |  OLD  /  NEW", doc.path, section)
        } else {
            format!("{} [{}]", doc.path, section)
        });
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let key = app.current_file().map(crate::app::doc_key).unwrap_or_default();
    let mut offset = app.cursor.saturating_sub(inner.height as usize / 2) as u16;
    if app.split {
        let rows = crate::diff::split_rows(doc);
        let row_cursor = rows
            .iter()
            .position(|row| row.doc_index >= app.cursor)
            .unwrap_or(rows.len().saturating_sub(1));
        offset = row_cursor.saturating_sub(inner.height as usize / 2) as u16;
        let (left_lines, right_lines) = split_panes(app, doc, &rows, &key);
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(inner);
        frame.render_widget(
            Block::default()
                .borders(Borders::RIGHT)
                .border_style(Style::default().fg(Color::DarkGray)),
            columns[0],
        );
        frame.render_widget(
            Paragraph::new(left_lines).scroll((offset, app.h_scroll)),
            columns[0],
        );
        frame.render_widget(
            Paragraph::new(right_lines).scroll((offset, app.h_scroll)),
            columns[1],
        );
    } else {
        let mut paragraph =
            Paragraph::new(diff_lines(app, doc, &key)).scroll((offset, app.h_scroll_or_wrap()));
        if app.wrap {
            paragraph = paragraph.wrap(Wrap { trim: false });
        }
        frame.render_widget(paragraph, inner);
    }
}


fn draw_stashes(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.mode == Mode::StashPicker;
    let lines: Vec<Line<'static>> = if app.stashes.is_empty() {
        vec![Line::from(Span::styled(
            "no stashes",
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        app.stashes
            .iter()
            .enumerate()
            .map(|(index, (reference, message))| {
                let selected = focused && index == app.stash_pick;
                let marker = if selected { "▸" } else { " " };
                let style = if selected {
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                } else {
                    Style::default().fg(Color::Gray)
                };
                Line::from(vec![
                    Span::styled(
                        marker,
                        if selected {
                            Style::default().fg(Color::LightBlue)
                        } else {
                            Style::default().fg(Color::DarkGray)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        format!("{} ", reference.trim_start_matches("stash@")),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(message.clone(), style),
                ])
            })
            .collect()
    };
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused {
                Color::LightBlue
            } else {
                Color::DarkGray
            }))
            .title(format!("Stash ({})", app.stashes.len())),
    );
    frame.render_widget(paragraph, area);
}

fn draw_comments(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.mode == Mode::CommentPanel;
    let lines: Vec<Line<'static>> = app
        .comments
        .items
        .iter()
        .enumerate()
        .map(|(index, comment)| {
            let state = if comment.resolved {
                "resolved"
            } else if comment.addressed {
                "fixed?"
            } else if comment.sent {
                "sent"
            } else if comment.orphan {
                "orphan"
            } else {
                "unsent"
            };
            let selected = focused && index == app.comment_pick;
            let marker = if selected { "▸" } else { " " };
            let style = if selected {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                Style::default().fg(Color::Gray)
            };
            Line::from(vec![
                Span::styled(
                    marker,
                    if selected {
                        Style::default().fg(Color::LightMagenta)
                    } else {
                        Style::default().fg(Color::DarkGray)
                    },
                ),
                Span::raw(" "),
                Span::styled(
                    format!(
                        "[{}] {}:{}-{} {}",
                        state,
                        comment.path,
                        comment.label(),
                        comment.side.tag(),
                        comment.text
                    ),
                    style,
                ),
            ])
        })
        .collect();
    let title = format!(
        "Comments  {} open · {} unsent{}",
        app.comments.unresolved().len(),
        app.comments.unsent().len(),
        if focused { "  ·  focused" } else { "" }
    );
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused {
                Color::LightMagenta
            } else {
                Color::DarkGray
            }))
            .title(title),
    );
    frame.render_widget(paragraph, area);
}

fn draw_pulls(frame: &mut Frame, app: &App, area: Rect) {
    let focused = app.mode == Mode::PullPanel;
    let lines: Vec<Line<'static>> = if let Some(error) = &app.pulls_error {
        vec![Line::from(Span::styled(
            error.clone(),
            Style::default().fg(Color::Red),
        ))]
    } else if app.pulls.is_empty() {
        let label = if app.pulls_fetcher.loading() {
            "fetching"
        } else {
            "no open prs"
        };
        vec![Line::from(Span::styled(
            label,
            Style::default().fg(Color::DarkGray),
        ))]
    } else {
        app.pulls
            .iter()
            .enumerate()
            .map(|(index, pull)| {
                let selected = focused && index == app.pull_pick;
                let marker = if selected { "▸" } else { " " };
                let style = if selected {
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                } else {
                    Style::default().fg(Color::Gray)
                };
                let mut spans = vec![
                    Span::styled(
                        marker,
                        if selected {
                            Style::default().fg(Color::LightCyan)
                        } else {
                            Style::default().fg(Color::DarkGray)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        format!("#{} ", pull.number),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(
                        format!("{} ", pull.repo),
                        Style::default().fg(Color::DarkGray),
                    ),
                ];
                if pull.draft {
                    spans.push(Span::styled("draft ", Style::default().fg(Color::Yellow)));
                }
                spans.push(Span::styled(pull.title.clone(), style));
                Line::from(spans)
            })
            .collect()
    };
    let title = if app.pulls_fetcher.loading() {
        format!("PRs ({})  ·  refreshing", app.pulls.len())
    } else {
        format!("PRs ({})", app.pulls.len())
    };
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused {
                Color::LightCyan
            } else {
                Color::DarkGray
            }))
            .title(title),
    );
    frame.render_widget(paragraph, area);
}

fn group_spans<'a>(
    label: &str,
    color: Color,
    items: &[(&str, &str)],
) -> Vec<Span<'a>> {
    let mut spans = vec![
        Span::styled(
            format!(" {} ", label),
            Style::default()
                .fg(color)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];
    for (index, (key, description)) in items.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(Color::DarkGray)));
        }
        spans.push(Span::styled(
            (*key).to_string(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {}", description),
            Style::default().fg(Color::Gray),
        ));
    }
    spans
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let c = &app.config;
    let nav = vec![
        (c.key("toggle_view"), "view"),
        ("f/F", "file"),
        ("]/[", "hunk"),
        ("h/l/0", "pan"),
        (c.key("goto_file"), "jump"),
        (c.key("search"), "find"),
        ("n/N", "match"),
    ];
    let review = vec![
        (c.key("comment"), "note"),
        (c.key("visual_select"), "select"),
        (c.key("stage_selection"), "stage"),
        (c.key("edit_comment"), "edit"),
        (c.key("focus_comments"), "notes"),
        (c.key("focus_pulls"), "prs"),
        (c.key("resend_comments"), "resend"),
    ];
    let git_ops = vec![
        ("g", "git menu"),
        (c.key("refresh"), "refresh"),
    ];
    let line_info = vec![
        (c.key("blame"), "blame"),
        (c.key("commit_info"), "commit"),
    ];
    let agent = vec![
        (c.key("send"), "send"),
        (c.key("pick_target"), "target"),
        (c.key("new_tab"), "new tab"),
        (c.key("open_editor_tab"), "nvim"),
        (c.key("open_editor_float"), "float"),
    ];
    let view = vec![
        (c.key("toggle_split"), "split"),
        (c.key("toggle_whole_file"), "whole"),
        (c.key("toggle_comments"), "comments"),
        (c.key("history"), "log"),
        (c.key("help"), "help"),
        (c.key("quit"), "quit"),
    ];
    let mut row1 = group_spans("NAV", Color::Cyan, &nav);
    row1.push(Span::styled("  │  ", Style::default().fg(Color::DarkGray)));
    row1.extend(group_spans("REVIEW", Color::LightYellow, &review));
    row1.push(Span::styled("  │  ", Style::default().fg(Color::DarkGray)));
    row1.extend(group_spans("VIEW", Color::Magenta, &view));
    let mut row2 = group_spans("GIT", Color::Green, &git_ops);
    row2.push(Span::styled("  │  ", Style::default().fg(Color::DarkGray)));
    row2.extend(group_spans("LINE", Color::LightGreen, &line_info));
    row2.push(Span::styled("  │  ", Style::default().fg(Color::DarkGray)));
    row2.extend(group_spans("AGENT", Color::LightBlue, &agent));
    let detail = Line::from(vec![
        Span::styled(" mode ", Style::default().fg(Color::DarkGray)),
        Span::styled(format!("{:?}", app.mode), Style::default().fg(Color::White)),
        Span::styled("  ·  ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            format!("{:?}", app.config.send_mode),
            Style::default().fg(Color::LightBlue),
        ),
        Span::styled("  ·  ", Style::default().fg(Color::DarkGray)),
        Span::styled(format!("split:{}", app.split), Style::default().fg(Color::Gray)),
        Span::styled("  ·  ", Style::default().fg(Color::DarkGray)),
        Span::styled(app.status.clone(), Style::default().fg(Color::LightYellow)),
    ]);
    let footer = Paragraph::new(vec![
        Line::from(row1),
        Line::from(row2),
        detail,
    ])
    .block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(footer, area);
}

fn draw_overlay(frame: &mut Frame, app: &App) {
    let Some((title, width_pct, base_height, keys)) = crate::ui_overlay::frame(app) else {
        return;
    };
    let accent = mode_accent(&app.mode);
    let height = if app.mode == Mode::CommentInput || app.mode == Mode::CommitInput {
        let extra = app.input.lines().count().saturating_sub(1) as u16;
        base_height.saturating_add(extra).min(30)
    } else {
        base_height
    };
    let area = dialog_rect(width_pct, height, frame.area());
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent))
        .title(Line::from(Span::styled(
            title,
            Style::default()
                .fg(accent)
                .add_modifier(Modifier::BOLD),
        )))
        .style(Style::default());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let ctx = crate::ui_overlay::Ctx {
        app,
        inner,
        height,
        accent,
    };
    if let Some(mut lines) = crate::ui_overlay::body(frame, &ctx) {
        lines.push(footer_hint(&keys, accent));
        frame.render_widget(Paragraph::new(lines), inner);
    }
}

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(4),
            Constraint::Length(4),
        ])
        .split(area);
    let view = match app.view {
        View::Review => "Review",
        View::Git => "Git",
    };
    let sep = || Span::styled("  ›  ", Style::default().fg(Color::DarkGray));
    let project = app
        .repo
        .file_name()
        .and_then(|name| name.to_str()).unwrap_or("diffnote").to_string();
    let mut header_spans = vec![
        Span::styled(
            format!(" {} ", project),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ),
        sep(),
        Span::styled(
            app.snapshot.head.clone(),
            Style::default().fg(Color::DarkGray),
        ),
        sep(),
    ];
    if app.branch_state.current.is_empty() {
        header_spans.push(Span::styled(
            "detached",
            Style::default().fg(Color::Red),
        ));
    } else {
        let (text, color) = if !app.branch_state.base_exists {
            (
                format!("{} ⚠ {} missing", app.branch_state.current, app.branch_state.base),
                Color::Yellow,
            )
        } else if app.branch_state.updated {
            (
                format!("{} ✓ up to date", app.branch_state.current),
                Color::Green,
            )
        } else {
            (
                format!(
                    "{} ↓{} ↑{}",
                    app.branch_state.current, app.branch_state.behind, app.branch_state.ahead
                ),
                Color::Yellow,
            )
        };
        header_spans.push(Span::styled(text, Style::default().fg(color)));
    }
    if let Some(state) = &app.merge_state {
        header_spans.push(sep());
        header_spans.push(Span::styled(
            format!("{} · {} unmerged", state, app.conflict_count),
            Style::default().fg(Color::LightRed).add_modifier(Modifier::BOLD),
        ));
    }
    header_spans.push(sep());
    header_spans.push(Span::styled(view, Style::default().fg(Color::Cyan)));
    header_spans.push(sep());
    header_spans.push(Span::styled(
        format!("base {}", app.config.base_branch),
        Style::default().fg(Color::Gray),
    ));
    if app.scope != Scope::All {
        header_spans.push(sep());
        header_spans.push(Span::styled(
            format!("scope {}", app.scope.label()),
            Style::default()
                .fg(Color::LightGreen)
                .add_modifier(Modifier::BOLD),
        ));
    }
    let (reviewed_done, reviewed_total) = app.reviewed_progress();
    if reviewed_done > 0 {
        header_spans.push(sep());
        header_spans.push(Span::styled(
            format!("✓ {}/{} reviewed", reviewed_done, reviewed_total),
            Style::default().fg(if reviewed_done == reviewed_total {
                Color::Green
            } else {
                Color::Yellow
            }),
        ));
    }
    header_spans.push(sep());
    let paired = match &app.target {
        Some(target) => format!("→ {}", target.short_label()),
        None => "no agent".to_string(),
    };
    header_spans.push(Span::styled(
        paired,
        Style::default().fg(Color::LightBlue),
    ));
    let header = Paragraph::new(vec![
        Line::from(header_spans),
        Line::from(app.status.clone()),
    ])
    .block(Block::default().borders(Borders::BOTTOM));
    frame.render_widget(header, chunks[0]);
    let body = if app.show_comments {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(6), Constraint::Length(9)])
            .split(chunks[1]);
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(42),
                Constraint::Percentage(32),
                Constraint::Percentage(26),
            ])
            .split(rows[1]);
        draw_comments(frame, app, columns[0]);
        draw_pulls(frame, app, columns[1]);
        draw_stashes(frame, app, columns[2]);
        rows[0]
    } else {
        chunks[1]
    };
    match app.view {
        View::Git => {
            let columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(26),
                    Constraint::Percentage(74),
                ])
                .split(body);
            draw_files(frame, app, columns[0]);
            draw_diff(frame, app, columns[1]);
        }
        View::Review => draw_diff(frame, app, body),
    }
    draw_footer(frame, app, chunks[2]);
    if app.mode != Mode::Normal
        && app.mode != Mode::CommentPanel
        && app.mode != Mode::PullPanel
    {
        draw_overlay(frame, app);
    }
}

pub(crate) const GIT_GROUPS: [&str; 6] = [
    "Staging",
    "Commit & branch",
    "Remote",
    "Conflicts",
    "Stash",
    "Other",
];

pub(crate) fn git_group(action: &str) -> usize {
    match action {
        "stage" | "stage_all" | "unstage" | "unstage_all" | "stage_hunk" | "discard" => 0,
        "commit" | "branchup" | "rename_branch" | "update_branch" | "pick_base" | "refresh" => 1,
        "push" | "force_push" | "pull" => 2,
        "prev_conflict" | "next_conflict" | "take_ours" | "take_theirs" | "continue_op"
        | "abort_op" => 3,
        "stash_push" | "stash_pop" => 4,
        _ => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::doc_key;
    use crate::diff::split_rows;
    use crate::git::Blame;

    fn pager_app() -> App {
        let raw = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1,2 +1,2 @@\n one\n-two\n+three\n";
        App::new_pager(std::env::temp_dir().as_path(), raw.to_string()).unwrap()
    }

    fn blame() -> Blame {
        Blame {
            sha: "abcdef1234".to_string(),
            short: "abcdef1".to_string(),
            author: "ada".to_string(),
            age: "3d".to_string(),
        }
    }

    #[test]
    fn cursor_line_shows_inline_blame_only_when_visible() {
        let mut app = pager_app();
        let doc = app.current_doc().unwrap().clone();
        let key = doc_key(&app.snapshot.files[0]);
        let cursor = doc
            .lines
            .iter()
            .position(|line| line.kind == LineKind::Context)
            .unwrap();
        app.cursor = cursor;
        app.blame = Some(blame());
        let rows = split_rows(&doc);
        let (_, right) = split_panes(&app, &doc, &rows, &key);
        let pane_row = rows
            .iter()
            .position(|row| row.doc_index == cursor)
            .unwrap();
        assert!(
            right[pane_row]
                .spans
                .iter()
                .any(|span| span.content.contains("abcdef1 ada"))
        );
        let lines = diff_lines(&app, &doc, &key);
        let text: Vec<String> = lines[cursor]
            .spans
            .iter()
            .map(|span| span.content.to_string())
            .collect();
        assert!(text.iter().any(|chunk| chunk.contains("abcdef1 ada")));
        assert!(text.iter().any(|chunk| chunk.contains("3d")));
        app.cursor = cursor + 1;
        let other = diff_lines(&app, &doc, &key);
        assert!(
            !other[cursor]
                .spans
                .iter()
                .any(|span| span.content.contains("abcdef1"))
        );
        app.cursor = cursor;
        app.blame = None;
        let hidden = diff_lines(&app, &doc, &key);
        assert!(
            !hidden[cursor]
                .spans
                .iter()
                .any(|span| span.content.contains("abcdef1"))
        );
    }
}
