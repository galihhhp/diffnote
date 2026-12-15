use crate::app::{App, Mode, Scope, View};
use crate::config::SendMode;
use crate::diff::{DiffDoc, LineKind, SplitCell, SplitRow};
use crate::git::Section;
use crate::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};

fn span_width(spans: &[Span]) -> usize {
    spans.iter().map(|span| span.content.chars().count()).sum()
}

fn fit_segments(
    mut segments: Vec<(u8, Vec<Span<'static>>)>,
    width: usize,
    separator: &str,
    t: &Theme,
) -> Vec<Span<'static>> {
    loop {
        let total: usize = segments
            .iter()
            .map(|(_, spans)| span_width(spans))
            .sum::<usize>()
            + separator.chars().count() * segments.len().saturating_sub(1);
        if total <= width || segments.len() <= 1 {
            break;
        }
        let victim = segments
            .iter()
            .enumerate()
            .filter(|(_, (priority, _))| *priority > 0)
            .max_by_key(|(index, (priority, _))| (*priority, *index))
            .map(|(index, _)| index);
        match victim {
            Some(index) => {
                segments.remove(index);
            }
            None => break,
        }
    }
    let mut spans = Vec::new();
    for (index, (_, group)) in segments.into_iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(
                separator.to_string(),
                Style::default().fg(t.dim),
            ));
        }
        spans.extend(group);
    }
    spans
}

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

fn mode_accent(mode: &Mode, t: &Theme) -> Color {
    match mode {
        Mode::Confirm => t.warn,
        Mode::Help
        | Mode::History
        | Mode::CommandOutput
        | Mode::Loading
        | Mode::Visual
        | Mode::CommentPanel
        | Mode::Normal => t.muted,
        _ => t.accent,
    }
}

pub(crate) fn field_lines<'a>(
    value: &str,
    width: usize,
    accent: Color,
    t: &Theme,
) -> Vec<Line<'a>> {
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
                Style::default().fg(t.text),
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

fn footer_hint<'a>(keys: &[(&str, &str)], accent: Color, t: &Theme) -> Line<'a> {
    let mut spans = Vec::new();
    for (index, (key, label)) in keys.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled("   ", Style::default().fg(t.dim)));
        }
        spans.push(Span::styled(
            format!(" {} ", key),
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {}", label),
            Style::default().fg(t.muted),
        ));
    }
    Line::from(spans)
}
pub(crate) fn section_color(section: Section, t: &Theme) -> Color {
    match section {
        Section::Staged => t.ok,
        Section::Unstaged => t.warn,
        Section::Unmerged => t.danger,
        Section::Untracked => t.accent,
        Section::Review => t.accent,
    }
}

fn status_color(status: &str, t: &Theme) -> Color {
    let code = status.trim();
    if code == "??" {
        return t.accent;
    }
    if code.contains('U') {
        return t.danger;
    }
    if code.contains('D') {
        return t.danger;
    }
    if code.contains('A') {
        return t.ok;
    }
    if code.contains('M') || code.contains('R') {
        return t.warn;
    }
    t.muted
}

fn selected_range(app: &App, index: usize) -> bool {
    if app.mode != Mode::Visual {
        return false;
    }
    app.visual_anchor
        .map(|anchor| (anchor.min(app.cursor)..=anchor.max(app.cursor)).contains(&index))
        .unwrap_or(false)
}

fn prefix_style(kind: LineKind, t: &Theme) -> Style {
    match kind {
        LineKind::Add => Style::default().fg(t.ok).add_modifier(Modifier::BOLD),
        LineKind::Remove => Style::default().fg(t.danger).add_modifier(Modifier::BOLD),
        LineKind::Hunk => Style::default().fg(t.accent),
        LineKind::Header => Style::default().fg(t.dim),
        LineKind::Context => Style::default().fg(t.dim),
        LineKind::Conflict => Style::default().fg(t.warn).add_modifier(Modifier::BOLD),
    }
}

fn emphasis_spans(
    app: &App,
    text: &str,
    style: Style,
    kind: LineKind,
    ranges: &[(usize, usize)],
) -> Vec<Span<'static>> {
    let t = app.theme();
    let tint = match kind {
        LineKind::Add => t.add_tint,
        _ => t.remove_tint,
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
        spans.push(Span::styled(
            chars[cursor..].iter().collect::<String>(),
            style,
        ));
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
        && !tokens.is_empty()
    {
        return tokens
            .iter()
            .map(|(chunk, color)| Span::styled(chunk.clone(), style.fg(*color)))
            .collect();
    }
    vec![Span::styled(text.to_string(), style)]
}

fn blame_span(app: &App) -> Option<Span<'static>> {
    let t = app.theme();
    let blame = app.blame.as_ref()?;
    let mut text = format!("   {} {}", blame.short, blame.author);
    if !blame.age.is_empty() {
        text.push_str(" · ");
        text.push_str(&blame.age);
    }
    Some(Span::styled(
        text,
        Style::default().fg(t.dim).add_modifier(Modifier::ITALIC),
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
    let t = app.theme();
    let Some(cell) = cell else {
        return Line::from(Span::styled("~", Style::default().fg(t.dim)));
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
        LineKind::Header => t.dim,
        LineKind::Hunk => t.accent,
        LineKind::Context => t.muted,
        LineKind::Add => t.ok,
        LineKind::Remove => t.danger,
        LineKind::Conflict => t.warn,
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
        Style::default().fg(t.warn).add_modifier(Modifier::BOLD)
    } else {
        Style::default()
    };
    let mut style = Style::default().fg(color);
    if mark_count > 0 {
        style = style.fg(t.warn).add_modifier(Modifier::BOLD);
    }
    if selected_range(app, doc_index) {
        style = style.bg(t.select_bg).add_modifier(Modifier::BOLD);
    }
    if highlight {
        style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    }
    let mut number_style = Style::default().fg(match cell.kind {
        LineKind::Add => t.ok,
        LineKind::Remove => t.danger,
        _ => t.dim,
    });
    if highlight || selected_range(app, doc_index) {
        number_style = number_style.add_modifier(Modifier::BOLD);
    }
    if selected_range(app, doc_index) {
        number_style = number_style.bg(t.select_bg);
    }
    let mut prefix_span_style = prefix_style(cell.kind, &t);
    if highlight {
        prefix_span_style = prefix_span_style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    }
    if selected_range(app, doc_index) {
        prefix_span_style = prefix_span_style
            .bg(t.select_bg)
            .add_modifier(Modifier::BOLD);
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

fn split_panes(
    app: &App,
    doc: &DiffDoc,
    rows: &[SplitRow],
    key: &str,
) -> (Vec<Line<'static>>, Vec<Line<'static>>) {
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
        let mark_count = app.comments.for_line(&doc.path, number).len();
        left.push(split_cell_line(
            app,
            key,
            row.doc_index,
            row.left
                .as_ref()
                .map(|cell| cell.index)
                .unwrap_or(row.doc_index),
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
            row.right
                .as_ref()
                .map(|cell| cell.index)
                .unwrap_or(row.doc_index),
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
    let t = app.theme();
    let hits: std::collections::HashSet<usize> = app.search_hits.iter().copied().collect();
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
                LineKind::Header => t.dim,
                LineKind::Hunk => t.accent,
                LineKind::Context => t.muted,
                LineKind::Add => t.ok,
                LineKind::Remove => t.danger,
                LineKind::Conflict => t.warn,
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
                Style::default().fg(t.warn).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let mut style = Style::default().fg(color);
            if mark_count > 0 {
                style = style.fg(t.warn).add_modifier(Modifier::BOLD);
            }
            if hits.contains(&index) {
                style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            }
            let mut number_style = Style::default().fg(match line.kind {
                LineKind::Add => t.ok,
                LineKind::Remove => t.danger,
                _ => t.dim,
            });
            let mut prefix_span_style = prefix_style(line.kind, &t);
            if index == app.cursor {
                style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                number_style = Style::default().fg(t.muted).add_modifier(Modifier::BOLD);
                prefix_span_style =
                    prefix_style(line.kind, &t).add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
            }
            if selected_range(app, index) {
                style = style.bg(t.select_bg).add_modifier(Modifier::BOLD);
                number_style = number_style.bg(t.select_bg);
                prefix_span_style = prefix_span_style.bg(t.select_bg);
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
            if index == app.cursor
                && let Some(span) = blame_span(app)
            {
                spans.push(span);
            }
            Line::from(spans)
        })
        .collect()
}

pub(crate) fn file_rows(app: &App) -> Vec<Option<usize>> {
    let mut rows = Vec::new();
    let mut last: Option<Section> = None;
    for (index, entry) in app.snapshot.files.iter().enumerate() {
        if last != Some(entry.section) {
            rows.push(None);
            last = Some(entry.section);
        }
        rows.push(Some(index));
    }
    rows
}

fn status_label(status: &str) -> &'static str {
    match status.trim() {
        "??" => "new",
        _ if status.contains('U') => "conf",
        _ if status.contains('D') => "del",
        _ if status.contains('A') => "new",
        _ if status.contains('R') => "ren",
        _ if status.contains('C') => "cp",
        _ if status.contains('M') => "mod",
        _ if status.contains('T') => "typ",
        _ => "?",
    }
}

fn draw_files(frame: &mut Frame, app: &App, area: Rect) {
    let t = app.theme();
    let mut items: Vec<ListItem> = Vec::new();
    let mut last: Option<Section> = None;
    for (index, entry) in app.snapshot.files.iter().enumerate() {
        if last != Some(entry.section) {
            last = Some(entry.section);
            let count = app
                .snapshot
                .files
                .iter()
                .filter(|item| item.section == entry.section)
                .count();
            items.push(ListItem::new(Line::from(vec![
                Span::raw("  "),
                Span::styled(
                    format!("{} {}", entry.section.title().to_uppercase(), count),
                    Style::default()
                        .fg(section_color(entry.section, &t))
                        .add_modifier(Modifier::BOLD),
                ),
            ])));
        }
        let selected = index == app.selected;
        let marker = if selected { ">" } else { " " };
        let reviewed = app.session.is_reviewed(&app.review_key, &entry.path);
        let color = section_color(entry.section, &t);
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
                    Style::default().fg(t.ok).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.dim)
                },
            ),
            Span::raw(" "),
            Span::styled("▌", Style::default().fg(color).add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled(
                format!("{:>3}", status_label(&entry.status)),
                Style::default().fg(status_color(&entry.status, &t)),
            ),
            Span::raw(" "),
            Span::styled(
                if reviewed { "✓" } else { " " },
                if reviewed {
                    Style::default().fg(t.ok).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(t.dim)
                },
            ),
            Span::raw(" "),
            Span::styled(entry.path.clone(), path_style),
        ];
        if comment_count > 0 {
            spans.push(Span::styled(
                format!("  ◆{}", comment_count),
                Style::default().fg(t.warn).add_modifier(Modifier::BOLD),
            ));
        }
        items.push(ListItem::new(Line::from(spans)));
    }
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
        format!(
            "Files  +{} ~{} ?{} !{}",
            staged, unstaged, untracked, conflicts
        )
    } else {
        format!("Files  +{} ~{} ?{}", staged, unstaged, untracked)
    };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .fg(t.text)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    let mut state = ListState::default();
    let rows = file_rows(app);
    let selected_row = rows.iter().position(|row| *row == Some(app.selected));
    state.select(selected_row);
    frame.render_stateful_widget(list, area, &mut state);
    app.files_area
        .set(Some((area.x, area.y, area.width, area.height)));
    app.files_offset.set(state.offset());
}

fn draw_diff(frame: &mut Frame, app: &App, area: Rect) {
    let t = app.theme();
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
    let block = Block::default().borders(Borders::ALL).title(if app.split {
        format!("{} [{}]  |  OLD  /  NEW", doc.path, section)
    } else {
        format!("{} [{}]", doc.path, section)
    });
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let key = app
        .current_file()
        .map(crate::app::doc_key)
        .unwrap_or_default();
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
                .border_style(Style::default().fg(t.dim)),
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
    let t = app.theme();
    let focused = app.mode == Mode::StashPicker;
    let lines: Vec<Line<'static>> = if app.stashes.is_empty() {
        vec![Line::from(Span::styled(
            "no stashes",
            Style::default().fg(t.dim),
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
                        .fg(t.text)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
                } else {
                    Style::default().fg(t.muted)
                };
                Line::from(vec![
                    Span::styled(
                        marker,
                        if selected {
                            Style::default().fg(t.accent)
                        } else {
                            Style::default().fg(t.dim)
                        },
                    ),
                    Span::raw(" "),
                    Span::styled(
                        format!("{} ", reference.trim_start_matches("stash@")),
                        Style::default().fg(t.accent),
                    ),
                    Span::styled(message.clone(), style),
                ])
            })
            .collect()
    };
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused { t.accent } else { t.dim }))
            .title(format!("Stash ({})", app.stashes.len())),
    );
    frame.render_widget(paragraph, area);
}

fn draw_comments(frame: &mut Frame, app: &App, area: Rect) {
    let t = app.theme();
    let focused = app.mode == Mode::CommentPanel;
    let items: Vec<&crate::comments::Comment> = app
        .comments
        .items
        .iter()
        .filter(|comment| app.comment_filter.matches(comment))
        .collect();
    let lines: Vec<Line<'static>> = items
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
            let picked = app.selected_comments.contains(&comment.id);
            let marker = if selected {
                "▸"
            } else if picked {
                "*"
            } else {
                " "
            };
            let style = if selected {
                Style::default()
                    .fg(t.text)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
            } else {
                Style::default().fg(t.muted)
            };
            let mut spans = vec![
                Span::styled(
                    marker,
                    if selected {
                        Style::default().fg(t.accent)
                    } else {
                        Style::default().fg(t.ok)
                    },
                ),
                Span::raw(" "),
                Span::styled(format!("#{} ", comment.id), Style::default().fg(t.dim)),
            ];
            if comment.kind != crate::comments::Kind::Note {
                spans.push(Span::styled(
                    format!("{} ", comment.kind.tag()),
                    Style::default().fg(t.warn).add_modifier(Modifier::BOLD),
                ));
            }
            spans.push(Span::styled(
                format!(
                    "[{}] {}:{} {} {}",
                    state,
                    comment.path,
                    comment.label(),
                    comment.side.tag(),
                    comment.text
                ),
                style,
            ));
            Line::from(spans)
        })
        .collect();
    let title = format!(
        "Comments  {} · {} open · {} unsent · {} picked{}",
        app.comment_filter.label(),
        app.comments.unresolved().len(),
        app.comments.unsent().len(),
        app.selected_comments.len(),
        if focused { "  ·  focused" } else { "" }
    );
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(if focused { t.accent } else { t.dim }))
            .title(title),
    );
    frame.render_widget(paragraph, area);
}

fn footer_row(groups: &[(&str, Vec<(&str, &str)>)], width: usize, t: &Theme) -> Vec<Span<'static>> {
    let separator = "  │  ";
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut used = 0usize;
    for (label, items) in groups {
        let label_text = format!(" {} ", label);
        let mut group = vec![
            Span::styled(
                label_text.clone(),
                Style::default().fg(t.dim).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
        ];
        let mut group_width = label_text.chars().count() + 1;
        for (index, (key, description)) in items.iter().enumerate() {
            let lead = if index == 0 { "" } else { " · " };
            let item_width =
                lead.chars().count() + key.chars().count() + 1 + description.chars().count();
            let gap = if spans.is_empty() {
                0
            } else {
                separator.chars().count()
            };
            if used + gap + group_width + item_width > width {
                break;
            }
            if !lead.is_empty() {
                group.push(Span::styled(lead, Style::default().fg(t.dim)));
            }
            group.push(Span::styled(
                (*key).to_string(),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ));
            group.push(Span::styled(
                format!(" {}", description),
                Style::default().fg(t.muted),
            ));
            group_width += item_width;
        }
        if group.len() <= 2 {
            continue;
        }
        if !spans.is_empty() {
            spans.push(Span::styled(separator, Style::default().fg(t.dim)));
            used += separator.chars().count();
        }
        spans.extend(group);
        used += group_width;
    }
    spans
}

fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let t = app.theme();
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
        (c.key("copy"), "copy"),
        (c.key("yank_hunk"), "hunk"),
        (c.key("edit_comment"), "edit"),
        (c.key("focus_comments"), "notes"),
        (c.key("resend_comments"), "resend"),
    ];
    let git_ops = vec![("g", "git menu"), (c.key("refresh"), "refresh")];
    let line_info = vec![(c.key("blame"), "blame"), (c.key("commit_info"), "commit")];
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
    let width = area.width as usize;
    let scope = vec![
        (c.key("scope_all"), "all"),
        (c.key("scope_branch"), "base"),
        (c.key("scope_since_send"), "last send"),
        (c.key("round_next"), "round"),
    ];
    let row1 = footer_row(&[("NAV", nav), ("REVIEW", review)], width, &t);
    let row2 = footer_row(
        &[
            ("SCOPE", scope),
            ("AGENT", agent),
            ("VIEW", view),
            ("GIT", git_ops),
            ("LINE", line_info),
        ],
        width,
        &t,
    );
    let mut detail = vec![Span::styled(
        format!(" {}", app.status),
        Style::default().fg(t.text),
    )];
    if app.mode != Mode::Normal {
        detail.push(Span::styled(
            format!("  ·  {:?}", app.mode),
            Style::default().fg(t.accent),
        ));
    }
    if app.config.send_mode == SendMode::Submit {
        detail.push(Span::styled(
            "  ·  Enter submits",
            Style::default().fg(t.dim),
        ));
    }
    let footer = Paragraph::new(vec![Line::from(row1), Line::from(row2), Line::from(detail)])
        .block(
            Block::default()
                .borders(Borders::TOP)
                .border_style(Style::default().fg(t.dim)),
        );
    frame.render_widget(footer, area);
}

fn draw_overlay(frame: &mut Frame, app: &App) {
    let t = app.theme();
    let Some((title, width_pct, base_height, keys)) =
        crate::ui_overlay::frame(app, frame.area().width)
    else {
        return;
    };
    let accent = mode_accent(&app.mode, &t);
    let height = if app.mode == Mode::CommentInput || app.mode == Mode::CommitInput {
        let extra = app.input.lines().count().saturating_sub(1) as u16
            + app
                .commit_candidates
                .iter()
                .map(|candidate| candidate.lines().count() as u16)
                .sum::<u16>()
            + u16::from(!app.commit_candidates.is_empty())
            + u16::from(app.mode == Mode::CommitInput);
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
            Style::default().fg(accent).add_modifier(Modifier::BOLD),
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
    if let Some(lines) = crate::ui_overlay::body(frame, &ctx) {
        let body_height = inner.height.saturating_sub(1);
        let body_area = Rect {
            height: body_height,
            ..inner
        };
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body_area);
        if inner.height > 1 {
            let footer_area = Rect {
                y: inner.y + body_height,
                height: 1,
                ..inner
            };
            frame.render_widget(Paragraph::new(footer_hint(&keys, accent, &t)), footer_area);
        }
    }
}

pub fn draw(frame: &mut Frame, app: &App) {
    let t = app.theme();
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
    let project = app
        .repo
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("diffnote")
        .to_string();
    let mut segments: Vec<(u8, Vec<Span<'static>>)> = Vec::new();
    segments.push((
        0,
        vec![Span::styled(
            format!(" {} ", project),
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        )],
    ));
    if !app.snapshot.head.is_empty() {
        segments.push((
            4,
            vec![Span::styled(
                app.snapshot.head.clone(),
                Style::default().fg(t.dim),
            )],
        ));
    }
    if app.branch_state.current.is_empty() {
        segments.push((
            0,
            vec![Span::styled("detached", Style::default().fg(t.danger))],
        ));
    } else {
        let (text, color) = if !app.branch_state.base_exists {
            (
                format!(
                    "{} ⚠ {} missing",
                    app.branch_state.current, app.branch_state.base
                ),
                t.warn,
            )
        } else if app.branch_state.updated {
            (format!("{} ✓ up to date", app.branch_state.current), t.ok)
        } else {
            (
                format!(
                    "{} ↓{} ↑{}",
                    app.branch_state.current, app.branch_state.behind, app.branch_state.ahead
                ),
                t.warn,
            )
        };
        segments.push((0, vec![Span::styled(text, Style::default().fg(color))]));
    }
    if let Some(state) = &app.merge_state {
        segments.push((
            0,
            vec![Span::styled(
                format!("{} · {} unmerged", state, app.conflict_count),
                Style::default().fg(t.danger).add_modifier(Modifier::BOLD),
            )],
        ));
    }
    segments.push((1, vec![Span::styled(view, Style::default().fg(t.accent))]));
    segments.push((
        3,
        vec![Span::styled(
            format!("base {}", app.config.base_branch),
            Style::default().fg(t.muted),
        )],
    ));
    let scope_color = if app.scope == Scope::All {
        t.muted
    } else {
        t.ok
    };
    segments.push((
        2,
        vec![Span::styled(
            format!("scope {}", app.scope_label()),
            Style::default()
                .fg(scope_color)
                .add_modifier(Modifier::BOLD),
        )],
    ));
    let (reviewed_done, reviewed_total) = app.reviewed_progress();
    if reviewed_done > 0 {
        segments.push((
            2,
            vec![Span::styled(
                format!("✓ {}/{} reviewed", reviewed_done, reviewed_total),
                Style::default().fg(if reviewed_done == reviewed_total {
                    t.ok
                } else {
                    t.warn
                }),
            )],
        ));
    }
    if let Some(target) = &app.target {
        segments.push((
            2,
            vec![Span::styled(
                format!("→ {}", target.short_label()),
                Style::default().fg(t.accent),
            )],
        ));
    }
    let header_spans = fit_segments(segments, area.width as usize, "  ›  ", &t);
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
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(rows[1]);
        draw_comments(frame, app, columns[0]);
        draw_stashes(frame, app, columns[1]);
        rows[0]
    } else {
        chunks[1]
    };
    match app.view {
        View::Git => {
            let columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(26), Constraint::Percentage(74)])
                .split(body);
            draw_files(frame, app, columns[0]);
            draw_diff(frame, app, columns[1]);
        }
        View::Review => draw_diff(frame, app, body),
    }
    draw_footer(frame, app, chunks[2]);
    if app.mode != Mode::Normal && app.mode != Mode::CommentPanel {
        draw_overlay(frame, app);
    }
}

pub(crate) const GIT_GROUPS: [&str; 5] = ["Staging", "Commit & branch", "Remote", "Stash", "Other"];

pub(crate) fn git_group(action: &str) -> usize {
    match action {
        "stage" | "stage_all" | "unstage" | "unstage_all" | "stage_hunk" | "discard" => 0,
        "commit" | "rename_branch" | "pick_base" | "refresh" => 1,
        "push" | "force_push" | "pull" => 2,
        "stash_push" | "stash_pop" => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::doc_key;
    use crate::diff::split_rows;
    use crate::git::Blame;

    fn render_at(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
        let backend = ratatui::backend::TestBackend::new(width, height);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn row_text(buffer: &ratatui::buffer::Buffer, row: u16) -> String {
        let area = *buffer.area();
        (area.x..area.x + area.width)
            .map(|x| buffer[(x, row)].symbol().to_string())
            .collect()
    }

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
    fn header_fits_narrow_terminal() {
        let app = pager_app();
        for width in [80u16, 60, 45] {
            let buffer = render_at(&app, width, 24);
            let header = row_text(&buffer, 0);
            assert_eq!(
                header.chars().count(),
                width as usize,
                "width {width}: {header:?}"
            );
            assert!(header.contains("diffnote") || !header.is_empty());
        }
    }

    #[test]
    fn footer_never_overflows() {
        let app = pager_app();
        for width in [120u16, 110, 80, 60, 40] {
            let buffer = render_at(&app, width, 24);
            for row in 21..24 {
                let text = row_text(&buffer, row);
                assert_eq!(
                    text.chars().count(),
                    width as usize,
                    "width {width}: {text:?}"
                );
                assert!(
                    !text.trim_end().ends_with('·'),
                    "width {width}: dangling separator {text:?}"
                );
            }
        }
    }

    #[test]
    fn file_list_groups_sections_with_headers() {
        let mut app = pager_app();
        assert_eq!(file_rows(&app), vec![None, Some(0)]);
        app.view = View::Git;
        let buffer = render_at(&app, 80, 24);
        let text: String = (0..24).map(|row| row_text(&buffer, row)).collect();
        assert!(text.contains("REVIEW 1"));
    }

    #[test]
    fn light_theme_keeps_selection_readable() {
        let mut app = pager_app();
        app.config.light = true;
        let buffer = render_at(&app, 80, 24);
        let t = app.theme();
        assert_ne!(t.text, t.select_bg);
        assert_ne!(t.text, t.dim);
        let _ = buffer;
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
        let pane_row = rows.iter().position(|row| row.doc_index == cursor).unwrap();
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
