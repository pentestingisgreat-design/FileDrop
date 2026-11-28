//! Settings screen: inspect configuration and save confirmation preferences.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::ui::widgets::{self, ACCENT, DIM, GOOD, MUTED, VALUE, WARN};

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 2, 1);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(inner);

    let config = &app.config;
    let lines = vec![
        widgets::label_value("Configuration file", app.config_path.display().to_string()),
        widgets::label_value(
            "Downloads directory",
            config.downloads_dir.display().to_string(),
        ),
        widgets::label_value(
            "Receive directory",
            config.receive_dir.display().to_string(),
        ),
        widgets::label_value(
            "Network interface",
            config
                .network_interface
                .clone()
                .unwrap_or_else(|| "auto".into()),
        ),
        widgets::label_value("HTTPS port", config.listen_port.to_string()),
        widgets::label_value("Discovery port", config.discovery_port.to_string()),
        widgets::label_value(
            "Max file size",
            if config.max_file_size_mb == 0 {
                "unlimited".into()
            } else {
                format!("{} MiB", config.max_file_size_mb)
            },
        ),
        widgets::label_value(
            "Max session size",
            if config.max_session_size_mb == 0 {
                "unlimited".into()
            } else {
                format!("{} MiB", config.max_session_size_mb)
            },
        ),
        widgets::label_value("Max incoming", config.max_concurrent_incoming.to_string()),
        widgets::label_value(
            "Auth attempts/min",
            config.auth_attempts_per_minute.to_string(),
        ),
        widgets::label_value(
            "Pair code lifetime",
            format!("{}s", config.pair_code_ttl_secs),
        ),
        widgets::label_value("Log level", config.log_level.clone()),
        widgets::label_value(
            "Log to file",
            if config.log_to_file {
                format!("yes ({})", crate::storage::log_path().display())
            } else {
                "no".into()
            },
        ),
        widgets::label_value(
            "Large file threshold",
            format!("{} MiB", config.organizer.large_file_threshold_mb),
        ),
        widgets::label_value(
            "Recursive scan",
            if config.organizer.scan_subdirectories {
                "yes".to_string()
            } else {
                "no".to_string()
            },
        ),
        widgets::label_value("Categories", config.organizer.categories.len().to_string()),
        widgets::label_value(
            "Data directory",
            crate::storage::data_dir().display().to_string(),
        ),
        widgets::label_value(
            "This device",
            format!("{} ({})", app.device_name, app.device_id),
        ),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Configuration", ACCENT))
            .wrap(Wrap { trim: true }),
        left,
    );

    let mut toggle_lines = vec![
        Line::from(Span::styled(
            "Preferences",
            Style::new().fg(GOOD).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    let rows = [(
        "Confirm before organizer moves",
        app.config.require_confirmation,
        true,
    )];
    for (index, (label, enabled, editable)) in rows.iter().enumerate() {
        let marker = if *enabled { "[x]" } else { "[ ]" };
        let selected = app.settings_selected == index;
        let style = if selected {
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(VALUE)
        };
        let suffix = if *editable {
            "  (space toggles)"
        } else {
            "  (restart to change)"
        };
        toggle_lines.push(Line::from(vec![
            Span::styled(if selected { "▸ " } else { "  " }, style),
            Span::styled(format!("{marker} {label}"), style),
            Span::styled(suffix, Style::new().fg(DIM)),
        ]));
    }
    toggle_lines.push(Line::from(vec![
        Span::styled("  [x] Require receiver approval", Style::new().fg(VALUE)),
        Span::styled("  (mandatory for every transfer)", Style::new().fg(DIM)),
    ]));
    toggle_lines.push(Line::from(""));
    toggle_lines.push(Line::from(Span::styled(
        "Press s to save preferences. Network, path and limit changes require a restart of FileDrop.",
        Style::new().fg(MUTED),
    )));
    toggle_lines.push(Line::from(""));
    toggle_lines.push(Line::from(Span::styled(
        "Security posture",
        Style::new().fg(WARN).add_modifier(Modifier::BOLD),
    )));
    for bullet in [
        "Transfers bind to a private local interface only.",
        "TLS certificates are pinned to a SHA-256 fingerprint.",
        "Pairing codes expire and failed attempts are rate limited.",
        "Incoming files are temporary until SHA-256 verification.",
        "Transferred files are never executed.",
    ] {
        toggle_lines.push(Line::from(Span::styled(
            format!("• {bullet}"),
            Style::new().fg(MUTED),
        )));
    }
    toggle_lines.push(Line::from(""));
    toggle_lines.push(Line::from(Span::styled(
        format!(
            "Config validation: {}. Saving rewrites the canonical TOML file.",
            if app.config.validate().is_ok() {
                "valid"
            } else {
                "invalid"
            }
        ),
        Style::new().fg(DIM),
    )));
    frame.render_widget(
        Paragraph::new(toggle_lines)
            .block(widgets::section("Preferences & Security", GOOD))
            .wrap(Wrap { trim: true }),
        right,
    );
}
