//! Downloads Organizer screen: read-only scan, preview and safe moves.

use chrono::{DateTime, Local};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::screens::ConfirmKind;
use crate::ui::widgets::{self, ACCENT, BAD, DIM, GOOD, MUTED, VALUE, WARN};
use crate::util;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 1, 1);
    let has_plan = app.organizer.plan.is_some();
    let [summary_area, body_area, plan_area] = Layout::vertical([
        Constraint::Length(4),
        Constraint::Min(6),
        Constraint::Length(if has_plan { 10 } else { 0 }),
    ])
    .areas(inner);

    let scan = app.organizer.scan.as_ref();
    let file_count = scan.map(|s| s.file_count()).unwrap_or(0);
    let total_bytes = scan.map(|s| s.total_bytes).unwrap_or(0);
    let dirs = scan.map(|s| s.directory_count).unwrap_or(0);
    let summary = vec![
        Line::from(vec![
            Span::styled("Downloads ", Style::new().fg(MUTED)),
            Span::styled(
                app.config.downloads_dir.display().to_string(),
                Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "   {} files   {}   {} folders",
                    file_count,
                    util::format_bytes(total_bytes),
                    dirs
                ),
                Style::new().fg(ACCENT),
            ),
        ]),
        Line::from(vec![
            Span::styled("Sort ", Style::new().fg(MUTED)),
            Span::styled(app.organizer.sort.label(), Style::new().fg(VALUE)),
            Span::styled("    Large files ", Style::new().fg(MUTED)),
            Span::styled(
                format!(
                    "{} (≥ {} MiB)",
                    app.organizer.large_count(),
                    app.config.organizer.large_file_threshold_mb
                ),
                Style::new().fg(WARN),
            ),
            Span::styled("    Mode ", Style::new().fg(MUTED)),
            Span::styled(
                if app.config.organizer.scan_subdirectories {
                    "recursive"
                } else {
                    "top-level"
                },
                Style::new().fg(VALUE),
            ),
        ]),
        Line::from(Span::styled(
            "Scanning is read-only. Nothing moves until you preview and confirm.",
            Style::new().fg(DIM),
        )),
    ];
    frame.render_widget(
        Paragraph::new(summary).block(widgets::section("Downloads Organizer", ACCENT)),
        summary_area,
    );

    let [left, right] =
        Layout::horizontal([Constraint::Percentage(62), Constraint::Percentage(38)])
            .areas(body_area);

    if let Some(error) = &app.organizer.error {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    error.clone(),
                    Style::new().fg(BAD).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "Press s to rescan after fixing the path or permissions.",
                    Style::new().fg(MUTED),
                )),
            ])
            .block(widgets::section("Scan failed", BAD))
            .wrap(Wrap { trim: true }),
            left,
        );
    } else {
        render_file_table(frame, app, left);
    }
    render_summary(frame, app, right);
    if has_plan {
        render_plan(frame, app, plan_area);
    }
    if let Some(confirm) = app.organizer.confirm {
        render_confirm(frame, app, area, confirm);
    }
}

fn render_file_table(frame: &mut Frame, app: &App, area: Rect) {
    let files = app.organizer.sorted();
    let rows: Vec<Row> = files
        .iter()
        .take(500)
        .map(|file| {
            let modified = file
                .modified
                .map(|t| {
                    DateTime::<Local>::from(t)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| "-".to_string());
            let name_style = if file.is_large {
                Style::new().fg(WARN).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(VALUE)
            };
            Row::new(vec![
                ratatui::widgets::Cell::from(util::truncate(&file.name, 34)).style(name_style),
                ratatui::widgets::Cell::from(util::format_bytes(file.size))
                    .style(Style::new().fg(MUTED)),
                ratatui::widgets::Cell::from(modified).style(Style::new().fg(DIM)),
                ratatui::widgets::Cell::from(file.category.clone()).style(Style::new().fg(ACCENT)),
                ratatui::widgets::Cell::from(if file.is_large { "LARGE" } else { "" })
                    .style(Style::new().fg(WARN).add_modifier(Modifier::BOLD)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Min(14),
            Constraint::Length(10),
            Constraint::Length(16),
            Constraint::Length(12),
            Constraint::Length(6),
        ],
    )
    .header(
        Row::new(vec!["Name", "Size", "Modified", "Category", "Flag"])
            .style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(widgets::section(format!("Files ({})", files.len()), GOOD))
    .row_highlight_style(
        Style::new()
            .bg(Color::Rgb(30, 50, 60))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▸");
    let mut state = if files.is_empty() {
        TableState::default()
    } else {
        TableState::default().with_selected(Some(app.organizer.selected.min(files.len() - 1)))
    };
    frame.render_stateful_widget(table, area, &mut state);
}

fn render_summary(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![
        Line::from(Span::styled(
            "Category preview",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    if let Some(scan) = &app.organizer.scan {
        for (name, count, bytes) in scan.counts_by_category() {
            lines.push(Line::from(vec![
                Span::styled(format!("{name:<14}"), Style::new().fg(VALUE)),
                Span::styled(format!("{count:>4}  "), Style::new().fg(GOOD)),
                Span::styled(util::format_bytes(bytes), Style::new().fg(DIM)),
            ]));
        }
        if scan.skipped_symlinks > 0 {
            lines.push(Line::from(Span::styled(
                format!("{} symlink(s) skipped", scan.skipped_symlinks),
                Style::new().fg(WARN),
            )));
        }
        if !scan.errors.is_empty() {
            lines.push(Line::from(Span::styled(
                format!("{} scan warning(s)", scan.errors.len()),
                Style::new().fg(WARN),
            )));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Large files",
        Style::new().fg(WARN).add_modifier(Modifier::BOLD),
    )));
    let mut large = 0;
    if let Some(scan) = &app.organizer.scan {
        for file in scan.files.iter().filter(|f| f.is_large).take(5) {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{}  ", util::format_bytes(file.size)),
                    Style::new().fg(WARN),
                ),
                Span::styled(util::truncate(&file.name, 24), Style::new().fg(VALUE)),
            ]));
            large += 1;
        }
    }
    if large == 0 {
        lines.push(Line::from(Span::styled(
            "None above threshold",
            Style::new().fg(DIM),
        )));
    }
    if let Some(message) = &app.organizer.message {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            message.clone(),
            Style::new().fg(GOOD),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Journal and undo are stored in the FileDrop data directory.",
        Style::new().fg(DIM),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Summary", GOOD))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_plan(frame: &mut Frame, app: &App, area: Rect) {
    let Some(plan) = &app.organizer.plan else {
        return;
    };
    let offset = app
        .organizer
        .plan_scroll
        .min(plan.moves.len().saturating_sub(1));
    let items: Vec<ListItem> = plan
        .moves
        .iter()
        .skip(offset)
        .take(8)
        .map(|mv| {
            let source = mv
                .source
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| mv.source.display().to_string());
            let dest = mv
                .destination
                .strip_prefix(&plan.root)
                .unwrap_or(&mv.destination)
                .display()
                .to_string();
            let mut spans = vec![
                Span::styled(format!(" {source:<32}"), Style::new().fg(VALUE)),
                Span::styled("→ ", Style::new().fg(DIM)),
                Span::styled(dest, Style::new().fg(ACCENT)),
            ];
            if mv.collision_resolved {
                spans.push(Span::styled(
                    "  (renamed to avoid collision)",
                    Style::new().fg(WARN),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let list = List::new(items).block(widgets::section(
        format!(
            "Plan preview — {}/{} file(s), {}   [ [ / ] ] scroll   [X] move   [Esc] discard",
            (offset + 1).min(plan.moves.len()),
            plan.moves.len(),
            util::format_bytes(plan.total_bytes)
        ),
        WARN,
    ));
    frame.render_widget(list, area);
}

fn render_confirm(frame: &mut Frame, app: &App, area: Rect, kind: ConfirmKind) {
    let (title, color, text) = match kind {
        ConfirmKind::Execute => {
            let (count, bytes) = app
                .organizer
                .plan
                .as_ref()
                .map(|p| (p.moves.len(), p.total_bytes))
                .unwrap_or((0, 0));
            (
                "Confirm move",
                WARN,
                vec![
                    Line::from(Span::styled(
                        format!(
                            "Move {count} file(s), {}, into category folders?",
                            util::format_bytes(bytes)
                        ),
                        Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
                    )),
                    Line::from(""),
                    Line::from("Existing files are never overwritten; collisions are renamed."),
                    Line::from("Every successful move is journaled and can be undone."),
                    Line::from(""),
                    Line::from(Span::styled(
                        "Enter confirms • Esc cancels",
                        Style::new().fg(GOOD),
                    )),
                ],
            )
        }
        ConfirmKind::Undo => (
            "Confirm undo",
            ACCENT,
            vec![
                Line::from(Span::styled(
                    "Restore the files from the most recent move batch?",
                    Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from("Only files whose destination still exists and whose original path is free are restored."),
                Line::from("Nothing is deleted."),
                Line::from(""),
                Line::from(Span::styled(
                    "Enter confirms • Esc cancels",
                    Style::new().fg(GOOD),
                )),
            ],
        ),
    };
    let popup = widgets::centered_rect(58, 40, area);
    frame.render_widget(Clear, popup);
    frame.render_widget(
        Paragraph::new(text)
            .block(widgets::section(title, color))
            .wrap(Wrap { trim: true }),
        popup,
    );
}
