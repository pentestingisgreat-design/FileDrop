//! Transfer history screen.

use chrono::Local;
use ratatui::layout::{Constraint, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::transfer::{Direction, TransferStatus};
use crate::ui::widgets::{self, ACCENT, BAD, DIM, GOOD, MUTED, VALUE, WARN};
use crate::util;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 1, 1);
    let entries = app.history.recent(200);
    if entries.is_empty() {
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    "No transfers yet",
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(
                    "Completed, failed, rejected and cancelled transfers are recorded here.",
                ),
                Line::from(""),
                Line::from(Span::styled(
                    format!("History file: {}", app.history.path().display()),
                    Style::new().fg(DIM),
                )),
            ])
            .block(widgets::section("Transfer History", ACCENT))
            .wrap(Wrap { trim: true }),
            inner,
        );
        return;
    }
    let rows: Vec<Row> = entries
        .iter()
        .map(|entry| {
            let (status_text, status_color) = match entry.status {
                TransferStatus::Completed => ("completed", GOOD),
                TransferStatus::Failed => ("failed", BAD),
                TransferStatus::Cancelled => ("cancelled", WARN),
                TransferStatus::Rejected => ("rejected", MUTED),
            };
            let direction_color = match entry.direction {
                Direction::Sent => ACCENT,
                Direction::Received => GOOD,
            };
            let time = entry
                .finished_at
                .with_timezone(&Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            let detail = entry
                .error
                .clone()
                .unwrap_or_else(|| format!("{} file(s)", entry.file_count));
            Row::new(vec![
                ratatui::widgets::Cell::from(time).style(Style::new().fg(DIM)),
                ratatui::widgets::Cell::from(entry.direction.label()).style(
                    Style::new()
                        .fg(direction_color)
                        .add_modifier(Modifier::BOLD),
                ),
                ratatui::widgets::Cell::from(util::truncate(&entry.peer, 20))
                    .style(Style::new().fg(VALUE)),
                ratatui::widgets::Cell::from(format!(
                    "{} / {}",
                    entry.file_count,
                    util::format_bytes(entry.bytes)
                ))
                .style(Style::new().fg(MUTED)),
                ratatui::widgets::Cell::from(status_text)
                    .style(Style::new().fg(status_color).add_modifier(Modifier::BOLD)),
                ratatui::widgets::Cell::from(util::truncate(&detail, 36))
                    .style(Style::new().fg(DIM)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(19),
            Constraint::Length(6),
            Constraint::Length(20),
            Constraint::Length(16),
            Constraint::Length(11),
            Constraint::Min(10),
        ],
    )
    .header(
        Row::new(vec![
            "Finished",
            "Dir",
            "Peer",
            "Files / size",
            "Status",
            "Detail",
        ])
        .style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(widgets::section(
        format!(
            "Transfer History — {} entries   ({})",
            app.history.len(),
            app.history.path().display()
        ),
        ACCENT,
    ))
    .row_highlight_style(
        Style::new()
            .bg(Color::Rgb(30, 50, 60))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▸");
    let mut state = TableState::default().with_selected(Some(
        app.history_selected.min(entries.len().saturating_sub(1)),
    ));
    frame.render_stateful_widget(table, inner, &mut state);
}
