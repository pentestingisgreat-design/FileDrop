//! Receive Files screen: pairing code, approvals and live sessions.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::network::server::SessionStatus;
use crate::ui::widgets::{self, ACCENT, BAD, DIM, GOOD, MUTED, VALUE, WARN};
use crate::util;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 2, 1);
    let [top, bottom] = Layout::vertical([Constraint::Length(8), Constraint::Min(4)]).areas(inner);

    let Some(state) = &app.receiver else {
        let message = vec![
            Line::from(Span::styled(
                "Receiver is not running",
                Style::new().fg(BAD).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(app.server_error.clone().unwrap_or_else(|| {
                "The encrypted receiver could not start.".to_string()
            })),
            Line::from(""),
            Line::from(Span::styled(
                "Check that the configured port is free, the selected interface has a private IPv4 address, and the receive directory is writable.",
                Style::new().fg(MUTED),
            )),
            Line::from(""),
            Line::from(Span::styled(
                format!("Configuration: {}", app.config_path.display()),
                Style::new().fg(DIM),
            )),
        ];
        frame.render_widget(
            Paragraph::new(message)
                .block(widgets::section("Receive Files", BAD))
                .wrap(Wrap { trim: true }),
            inner,
        );
        return;
    };

    let code = state.pairing_code();
    let formatted_code = if code.len() == 6 {
        format!("{}-{}", &code[..3], &code[3..])
    } else {
        code.clone()
    };
    let remaining = state.pairing_remaining_secs();
    let top_lines = vec![
        Line::from(vec![
            Span::styled("Listening   ", Style::new().fg(MUTED)),
            Span::styled(
                format!("https://{}", state.listen_addr),
                Style::new().fg(GOOD).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Pairing code ", Style::new().fg(MUTED)),
            Span::styled(
                format!("  {formatted_code}  "),
                Style::new()
                    .fg(Color::Black)
                    .bg(GOOD)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  expires in {remaining}s"), Style::new().fg(WARN)),
        ]),
        Line::from(vec![
            Span::styled("Certificate  ", Style::new().fg(MUTED)),
            Span::styled(
                app.fingerprint
                    .as_deref()
                    .map(|fp| format!("{}…{}", &fp[..12], &fp[52..]))
                    .unwrap_or_else(|| "-".to_string()),
                Style::new().fg(DIM),
            ),
        ]),
        Line::from(vec![
            Span::styled("Save to      ", Style::new().fg(MUTED)),
            Span::styled(
                state.receive_dir.display().to_string(),
                Style::new().fg(VALUE),
            ),
        ]),
        Line::from(vec![
            Span::styled("Approval     ", Style::new().fg(MUTED)),
            Span::styled(
                "every transfer requires your approval".to_string(),
                Style::new().fg(GOOD),
            ),
            Span::styled(
                format!(
                    "    pending: {}    active: {}",
                    state.pending_count(),
                    state.active_count()
                ),
                Style::new().fg(ACCENT),
            ),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(top_lines)
            .block(widgets::section("Receiver", ACCENT))
            .wrap(Wrap { trim: true }),
        top,
    );

    render_sessions(frame, app, bottom);
}

fn render_sessions(frame: &mut Frame, app: &App, area: Rect) {
    let Some(state) = &app.receiver else {
        return;
    };
    let sessions = state.sessions_snapshot();
    let rows: Vec<Row> = sessions
        .iter()
        .take(60)
        .map(|session| {
            let status_color = match session.status {
                SessionStatus::Pending => WARN,
                SessionStatus::Approved | SessionStatus::Transferring => ACCENT,
                SessionStatus::Completed => GOOD,
                SessionStatus::Failed => BAD,
                SessionStatus::Cancelled | SessionStatus::Rejected => MUTED,
            };
            let percent = if session.total_bytes == 0 {
                if session.status == SessionStatus::Completed {
                    100
                } else {
                    0
                }
            } else {
                (session.received_bytes as f64 / session.total_bytes as f64 * 100.0)
                    .clamp(0.0, 100.0) as u64
            };
            let detail = session
                .error
                .clone()
                .or_else(|| session.current_file.clone())
                .unwrap_or_default();
            Row::new(vec![
                ratatui::widgets::Cell::from(util::truncate(&session.sender, 18))
                    .style(Style::new().fg(VALUE)),
                ratatui::widgets::Cell::from(session.status.as_str().to_uppercase())
                    .style(Style::new().fg(status_color).add_modifier(Modifier::BOLD)),
                ratatui::widgets::Cell::from(format!(
                    "{}/{}",
                    session.files_done, session.files_total
                ))
                .style(Style::new().fg(MUTED)),
                ratatui::widgets::Cell::from(format!(
                    "{percent:>3}% {}",
                    util::format_bytes(session.total_bytes)
                ))
                .style(Style::new().fg(VALUE)),
                ratatui::widgets::Cell::from(util::truncate(&detail, 34))
                    .style(Style::new().fg(DIM)),
            ])
        })
        .collect();

    let actionable = sessions.iter().filter(|s| !s.status.is_terminal()).count();
    let table = Table::new(
        rows,
        [
            Constraint::Length(18),
            Constraint::Length(14),
            Constraint::Length(6),
            Constraint::Length(20),
            Constraint::Min(10),
        ],
    )
    .header(
        Row::new(vec!["Sender", "Status", "Files", "Progress", "Detail"])
            .style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(widgets::section(
        if sessions.is_empty() {
            "Transfers — share the pairing code to begin".to_string()
        } else {
            format!("Transfers ({} awaiting action)", actionable)
        },
        ACCENT,
    ))
    .row_highlight_style(
        Style::new()
            .bg(Color::Rgb(30, 50, 60))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▸");
    let mut stateful = if actionable == 0 {
        TableState::default()
    } else {
        TableState::default()
            .with_selected(Some(app.receive_selected.min(actionable.saturating_sub(1))))
    };
    frame.render_stateful_widget(table, area, &mut stateful);
}
