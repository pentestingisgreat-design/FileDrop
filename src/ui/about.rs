//! About screen.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::ui::widgets::{self, ACCENT, DIM, GOOD, MUTED, VALUE, WARN};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 3, 1);
    let lines = vec![
        Line::from(Span::styled(
            format!("mvFile {}", env!("CARGO_PKG_VERSION")),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Cross-platform file transfer for Windows, Linux and Android, with a Downloads organizer.",
            Style::new().fg(VALUE),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Security model",
            Style::new().fg(WARN).add_modifier(Modifier::BOLD),
        )),
        Line::from("• Discovery and transfers are restricted to private/local network addresses."),
        Line::from("• Connections use TLS with a self-signed certificate pinned by SHA-256 fingerprint."),
        Line::from("• Pairing uses a short-lived, rate-limited six-character code."),
        Line::from("• The receiver must explicitly approve every incoming transfer."),
        Line::from("• Incoming files are written to a temporary directory, verified, then placed without overwriting."),
        Line::from("• Transferred files are never executed by mvFile."),
        Line::from(""),
        Line::from(Span::styled(
            "Keyboard reference",
            Style::new().fg(WARN).add_modifier(Modifier::BOLD),
        )),
        Line::from("Global     ? / F1 help   Ctrl+C quit   Esc back"),
        Line::from("Menu       ↑/↓ move      Enter open    1-6 jump   Q quit"),
        Line::from("Send       Enter pair    Space mark    A add folder   C continue"),
        Line::from("Receive    A approve     X reject      C cancel       N new code"),
        Line::from("Organizer  S scan        P preview     1/2/3 sort     X move   U undo"),
        Line::from("Settings   Space toggle  S save"),
        Line::from(""),
        widgets::label_value("Device", app.device_name.clone()),
        widgets::label_value("Device ID", app.device_id.clone()),
        widgets::label_value("Configuration", app.config_path.display().to_string()),
        widgets::label_value("Data", crate::storage::data_dir().display().to_string()),
        Line::from(""),
        Line::from(Span::styled(
            "License: MIT. Built with Rust, Ratatui, Tokio, Axum and Rustls.",
            Style::new().fg(DIM),
        )),
        Line::from(Span::styled(
            "mvFile is a local utility: it is not a cloud service and does not expose your transfers to the public internet.",
            Style::new().fg(MUTED),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("About mvFile", GOOD))
            .wrap(Wrap { trim: true }),
        inner,
    );
}
