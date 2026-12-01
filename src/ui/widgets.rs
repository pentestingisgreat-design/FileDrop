//! Shared header, footer and layout helpers.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::app::{App, Screen, StatusKind};
use crate::screens::SendStep;
use crate::util;

/// mvFile brand blue, used for the header badge and every emphasized label.
pub const ACCENT: Color = Color::Rgb(94, 160, 255);
pub const DIM: Color = Color::DarkGray;
pub const GOOD: Color = Color::Green;
pub const BAD: Color = Color::Red;
pub const WARN: Color = Color::Yellow;
pub const VALUE: Color = Color::White;
pub const MUTED: Color = Color::Gray;

pub fn header(frame: &mut Frame, app: &App, area: Rect) {
    let mut spans = vec![
        Span::styled(
            " mvFile ",
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" v{} ", env!("CARGO_PKG_VERSION")),
            Style::new().fg(DIM),
        ),
        Span::styled(app.device_name.clone(), Style::new().fg(VALUE)),
    ];
    let primary = app.primary_ip();
    match (&app.receiver, primary) {
        (Some(state), Some(ip)) => {
            spans.push(Span::styled("  ● ", Style::new().fg(GOOD)));
            spans.push(Span::styled(
                format!("receiving on {ip}:{}", state.listen_addr.port()),
                Style::new().fg(GOOD),
            ));
            let pending = state.pending_count();
            if pending > 0 {
                spans.push(Span::styled(
                    format!("  {pending} awaiting approval"),
                    Style::new().fg(WARN).add_modifier(Modifier::BOLD),
                ));
            }
        }
        (Some(state), None) => {
            spans.push(Span::styled("  ● ", Style::new().fg(GOOD)));
            spans.push(Span::styled(
                format!("receiving on {}", state.listen_addr),
                Style::new().fg(GOOD),
            ));
            let pending = state.pending_count();
            if pending > 0 {
                spans.push(Span::styled(
                    format!("  {pending} awaiting approval"),
                    Style::new().fg(WARN).add_modifier(Modifier::BOLD),
                ));
            }
        }
        (None, Some(ref ip)) => {
            spans.push(Span::styled("  ● ", Style::new().fg(BAD)));
            spans.push(Span::styled(
                format!("receiver offline ({ip} selected)"),
                Style::new().fg(BAD),
            ));
        }
        (None, None) => {
            spans.push(Span::styled("  ● ", Style::new().fg(BAD)));
            spans.push(Span::styled("receiver offline", Style::new().fg(BAD)));
        }
    }
    spans.push(Span::styled("   ? help", Style::new().fg(DIM)));
    let paragraph = Paragraph::new(Line::from(spans)).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::new().fg(DIM)),
    );
    frame.render_widget(paragraph, area);
}

pub fn footer(frame: &mut Frame, app: &App, area: Rect) {
    let (symbol, color) = if app.status.is_empty() {
        ("i", ACCENT)
    } else {
        match app.status_kind {
            StatusKind::Info => ("i", ACCENT),
            StatusKind::Success => ("✓", GOOD),
            StatusKind::Error => ("!", BAD),
        }
    };
    let status_text = if app.status.is_empty() {
        "Ready.".to_string()
    } else {
        app.status.clone()
    };
    let help = context_help(app);
    let lines = vec![
        Line::from(vec![
            Span::styled(
                format!(" {symbol} "),
                Style::new().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(status_text, Style::new().fg(color)),
        ]),
        Line::from(Span::styled(format!(" {help}"), Style::new().fg(MUTED))),
    ];
    let paragraph = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::TOP)
            .border_style(Style::new().fg(DIM)),
    );
    frame.render_widget(paragraph, area);
}

fn context_help(app: &App) -> String {
    match app.screen {
        Screen::Menu => "↑/↓ move • Enter open • 1-6 jump • Q quit • ? help".into(),
        Screen::Send => match app.send.step {
            SendStep::Devices => "↑/↓ select device • Enter pair • Esc menu".into(),
            SendStep::Pairing => {
                "Type the 6-character receiver code • Enter pair • Backspace • Esc back".into()
            }
            SendStep::Files => {
                "↑/↓ move • Enter open/toggle • Space mark • A folder • C continue • H hidden • U clear • Esc back".into()
            }
            SendStep::Confirm => "Enter send • Esc back".into(),
            SendStep::Transfer => "C cancel • Esc menu (transfer continues in background)".into(),
            SendStep::Done => "Enter new transfer • Esc menu".into(),
        },
        Screen::Receive => {
            "↑/↓ select • A approve • X reject • C cancel • N new pairing code • Esc menu".into()
        }
        Screen::Organizer => {
            "S scan • P preview • 1/2/3 sort • [ ] scroll plan • X move • U undo • Esc menu".into()
        }
        Screen::History => "↑/↓ scroll • Esc menu".into(),
        Screen::Settings => "↑/↓ select • Space toggle • S save • Esc menu".into(),
        Screen::About => "Esc menu".into(),
    }
}

pub fn inset(area: Rect, horizontal: u16, vertical: u16) -> Rect {
    Rect {
        x: area.x.saturating_add(horizontal),
        y: area.y.saturating_add(vertical),
        width: area.width.saturating_sub(horizontal.saturating_mul(2)),
        height: area.height.saturating_sub(vertical.saturating_mul(2)),
    }
}

pub fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let [_, middle, _] = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .areas(area);
    let [_, center, _] = Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .areas(middle);
    center
}

pub fn label_value(label: &str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<22}"), Style::new().fg(MUTED)),
        Span::styled(value.into(), Style::new().fg(VALUE)),
    ])
}

pub fn section(title: impl Into<String>, color: Color) -> Block<'static> {
    Block::bordered()
        .title(Span::styled(
            format!(" {} ", title.into()),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        ))
        .border_style(Style::new().fg(DIM))
}

pub fn progress_line(received: u64, total: u64) -> String {
    if total == 0 {
        format!("{} / --", util::format_bytes(received))
    } else {
        format!(
            "{} / {} ({}%)",
            util::format_bytes(received),
            util::format_bytes(total),
            (received as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as u64
        )
    }
}
