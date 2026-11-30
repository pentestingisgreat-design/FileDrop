//! Send Files screen and its sub-steps.

use chrono::{DateTime, Local};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::screens::SendStep;
use crate::ui::widgets::{self, ACCENT, BAD, DIM, GOOD, MUTED, VALUE, WARN};
use crate::util;

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    match app.send.step {
        SendStep::Devices => render_devices(frame, app, area),
        SendStep::Pairing => render_pairing(frame, app, area),
        SendStep::Files => render_files(frame, app, area),
        SendStep::Confirm => render_confirm(frame, app, area),
        SendStep::Transfer => render_transfer(frame, app, area, true),
        SendStep::Done => render_done(frame, app, area),
    }
}

fn render_devices(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 2, 1);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).areas(inner);
    let items: Vec<ListItem> = if app.send.devices.is_empty() {
        vec![ListItem::new(Line::from(Span::styled(
            "Searching the local network…",
            Style::new().fg(WARN),
        )))]
    } else {
        app.send
            .devices
            .iter()
            .map(|device| {
                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled("● ", Style::new().fg(GOOD)),
                        Span::styled(
                            device.name.clone(),
                            Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("   ", Style::new()),
                        Span::styled(
                            format!(
                                "{}  ·  {}  ·  pin {}…",
                                device.addr,
                                device.transport.label(),
                                &device.fingerprint[..12]
                            ),
                            Style::new().fg(
                                if device.transport == crate::network::Transport::Tailscale {
                                    GOOD
                                } else {
                                    DIM
                                },
                            ),
                        ),
                    ]),
                ])
            })
            .collect()
    };
    let list = List::new(items)
        .block(widgets::section("Available FileDrop devices", ACCENT))
        .highlight_style(
            Style::new()
                .bg(Color::Rgb(30, 50, 60))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");
    let mut state = ListState::default().with_selected(if app.send.devices.is_empty() {
        None
    } else {
        Some(app.send.device_index)
    });
    frame.render_stateful_widget(list, left, &mut state);

    let lines = vec![
        Line::from(Span::styled(
            "Step 1 — Choose a receiver",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from("FileDrop discovers devices over your local network, and over your Tailscale tailnet when it is active. Public internet addresses are never accepted."),
        Line::from(""),
        widgets::label_value("Tailscale", app.tailscale.summary()),
        Line::from(""),
        widgets::label_value(
            "This device",
            format!(
                "{} ({})",
                app.device_name,
                app.primary_ip()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| "offline".to_string())
            ),
        ),
        widgets::label_value("Devices found", app.send.devices.len().to_string()),
        Line::from(""),
        Line::from(Span::styled(
            "Start FileDrop on the other machine, open Receive Files, then select it here and enter the 6-character pairing code.",
            Style::new().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "No devices? Make sure both machines share the same LAN or tailnet and no firewall blocks UDP 45999 / TCP 45998. Add a peer to tailnet_peers in the config if the tailnet cannot broadcast.",
            Style::new().fg(DIM),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("How sending works", GOOD))
            .wrap(Wrap { trim: true }),
        right,
    );
}

fn render_pairing(frame: &mut Frame, app: &App, area: Rect) {
    let popup = widgets::centered_rect(62, 66, area);
    let device = app.send.selected_device.as_ref();
    let mut lines = vec![
        Line::from(Span::styled(
            "Step 2 — Secure pairing",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    if let Some(device) = device {
        lines.push(widgets::label_value("Receiver", device.display_name()));
        lines.push(widgets::label_value("Address", device.addr.to_string()));
        lines.push(Line::from(vec![
            Span::styled("Certificate pin       ", Style::new().fg(MUTED)),
            Span::styled(
                format!("{}…", &device.fingerprint[..16]),
                Style::new().fg(DIM),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(
        "Enter the code shown under Receive Files on the receiver:",
    ));
    lines.push(Line::from(""));
    let spaced = app
        .send
        .code_input
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    lines.push(Line::from(Span::styled(
        format!("   {spaced:<11}"),
        Style::new().fg(GOOD).add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(""));
    if let Some(error) = &app.send.pair_error {
        lines.push(Line::from(Span::styled(
            format!("✗ {error}"),
            Style::new().fg(BAD),
        )));
    } else if app.send.pairing_busy {
        lines.push(Line::from(Span::styled(
            "Pairing over pinned TLS…",
            Style::new().fg(WARN),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            "The code expires quickly. Failed attempts are rate limited by the receiver.",
            Style::new().fg(DIM),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Pairing", GOOD))
            .wrap(Wrap { trim: true }),
        popup,
    );
}

fn render_files(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 1, 1);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(64), Constraint::Percentage(36)]).areas(inner);

    let rows: Vec<Row> = app
        .send
        .browser
        .entries
        .iter()
        .map(|entry| {
            let mark = if app.send.browser.marked.contains(&entry.path) {
                "●"
            } else {
                " "
            };
            let mut name = entry.name.clone();
            if entry.is_dir {
                name.push('/');
            }
            if entry.is_symlink {
                name.push_str("  (link, skipped)");
            }
            let style = if entry.is_dir {
                Style::new().fg(ACCENT)
            } else if entry.is_symlink {
                Style::new().fg(DIM)
            } else {
                Style::new().fg(VALUE)
            };
            let modified = entry
                .modified
                .map(|t| {
                    DateTime::<Local>::from(t)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|| "-".to_string());
            Row::new(vec![
                ratatui::widgets::Cell::from(mark).style(if mark == "●" {
                    Style::new().fg(GOOD)
                } else {
                    Style::new().fg(DIM)
                }),
                ratatui::widgets::Cell::from(name).style(style),
                ratatui::widgets::Cell::from(if entry.is_dir {
                    "-".to_string()
                } else {
                    util::format_bytes(entry.size)
                })
                .style(Style::new().fg(MUTED)),
                ratatui::widgets::Cell::from(modified).style(Style::new().fg(DIM)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Min(12),
            Constraint::Length(10),
            Constraint::Length(16),
        ],
    )
    .header(
        Row::new(vec!["", "Name", "Size", "Modified"])
            .style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
    )
    .block(widgets::section(
        format!("Files — {}", app.send.browser.cwd.display()),
        ACCENT,
    ))
    .row_highlight_style(
        Style::new()
            .bg(Color::Rgb(30, 50, 60))
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▸");
    let mut state = if app.send.browser.entries.is_empty() {
        TableState::default()
    } else {
        TableState::default().with_selected(Some(app.send.browser.selected))
    };
    frame.render_stateful_widget(table, left, &mut state);

    let mut lines = Vec::new();
    if let Some((device, _)) = &app.send.paired {
        lines.push(Line::from(vec![
            Span::styled("Sending to ", Style::new().fg(MUTED)),
            Span::styled(
                device.display_name(),
                Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Selected: ", Style::new().fg(MUTED)),
        Span::styled(
            format!("{} file(s)", app.send.browser.marked_count),
            Style::new().fg(GOOD).add_modifier(Modifier::BOLD),
        ),
    ]));
    lines.push(Line::from(vec![
        Span::styled("Total size: ", Style::new().fg(MUTED)),
        Span::styled(
            util::format_bytes(app.send.browser.marked_bytes),
            Style::new().fg(VALUE),
        ),
    ]));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Code to press:",
        Style::new().fg(ACCENT),
    )));
    for hint in [
        "Space   mark / unmark",
        "Enter   open folder or mark file",
        "A       add current folder",
        "a       mark all files here",
        "u       clear selection",
        "h       show hidden files",
        "Backspc go to parent",
        "C       continue",
    ] {
        lines.push(Line::from(Span::styled(
            format!("  {hint}"),
            Style::new().fg(MUTED),
        )));
    }
    if let Some(error) = &app.send.browser.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            error.clone(),
            Style::new().fg(BAD),
        )));
    }
    lines.push(Line::from(""));
    for (shown, path) in app.send.browser.marked.iter().enumerate() {
        if shown >= 6 {
            lines.push(Line::from(Span::styled(
                format!("…and {} more", app.send.browser.marked.len() - shown),
                Style::new().fg(DIM),
            )));
            break;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let suffix = if path.is_dir() { "/" } else { "" };
        lines.push(Line::from(Span::styled(
            format!("● {name}{suffix}"),
            Style::new().fg(DIM),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Selection", GOOD))
            .wrap(Wrap { trim: true }),
        right,
    );
}

fn render_confirm(frame: &mut Frame, app: &App, area: Rect) {
    let popup = widgets::centered_rect(68, 72, area);
    let mut lines = vec![
        Line::from(Span::styled(
            "Ready to send",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    if let Some((device, _)) = &app.send.paired {
        lines.push(widgets::label_value("Receiver", device.display_name()));
        lines.push(widgets::label_value("Address", device.addr.to_string()));
    }
    lines.push(widgets::label_value(
        "Files",
        app.send.browser.marked_count.to_string(),
    ));
    lines.push(widgets::label_value(
        "Total size",
        util::format_bytes(app.send.browser.marked_bytes),
    ));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "The receiver must explicitly approve this transfer before any data is uploaded.",
        Style::new().fg(WARN),
    )));
    lines.push(Line::from(""));
    let paths = app.send.browser.marked_paths();
    for path in paths.iter().take(10) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let suffix = if path.is_dir() { "/" } else { "" };
        lines.push(Line::from(Span::styled(
            format!("  • {name}{suffix}"),
            Style::new().fg(MUTED),
        )));
    }
    if paths.len() > 10 {
        lines.push(Line::from(Span::styled(
            format!("  …and {} more", paths.len() - 10),
            Style::new().fg(DIM),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter to send • Esc to go back",
        Style::new().fg(GOOD),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Confirm transfer", GOOD))
            .wrap(Wrap { trim: true }),
        popup,
    );
}

pub fn render_transfer(frame: &mut Frame, app: &App, area: Rect, with_title: bool) {
    let popup = widgets::centered_rect(76, 62, area);
    let Some(progress) = &app.send.progress else {
        frame.render_widget(
            Paragraph::new("Starting transfer…").block(widgets::section("Transfer", ACCENT)),
            popup,
        );
        return;
    };
    let p = progress
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let ratio = p.fraction();
    let mut lines = vec![
        Line::from(Span::styled(
            if with_title {
                "Transferring"
            } else {
                "Progress"
            },
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("Peer     ", Style::new().fg(MUTED)),
            Span::styled(p.peer.clone(), Style::new().fg(VALUE)),
        ]),
        Line::from(vec![
            Span::styled("Phase    ", Style::new().fg(MUTED)),
            Span::styled(p.phase.clone(), Style::new().fg(GOOD)),
        ]),
        Line::from(vec![
            Span::styled("File     ", Style::new().fg(MUTED)),
            Span::styled(
                if p.current_file.is_empty() {
                    "-".to_string()
                } else {
                    p.current_file.clone()
                },
                Style::new().fg(VALUE),
            ),
        ]),
        Line::from(vec![
            Span::styled("Files    ", Style::new().fg(MUTED)),
            Span::styled(
                format!("{} / {}", p.files_done, p.files_total),
                Style::new().fg(VALUE),
            ),
        ]),
        Line::from(vec![
            Span::styled("Data     ", Style::new().fg(MUTED)),
            Span::styled(
                widgets::progress_line(p.bytes, p.total_bytes),
                Style::new().fg(VALUE),
            ),
        ]),
        Line::from(vec![
            Span::styled("Speed    ", Style::new().fg(MUTED)),
            Span::styled(util::format_speed(p.speed_bps), Style::new().fg(GOOD)),
            Span::styled("    ETA ", Style::new().fg(MUTED)),
            Span::styled(util::format_eta(p.eta_secs), Style::new().fg(VALUE)),
        ]),
    ];
    if let Some(error) = &p.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("✗ {error}"),
            Style::new().fg(BAD).add_modifier(Modifier::BOLD),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if p.finished {
            "Finished — Esc to return to the menu"
        } else {
            "C cancels the transfer • Esc returns to menu"
        },
        Style::new().fg(DIM),
    )));
    drop(p);

    let block = widgets::section("Transfer progress", ACCENT);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let [gauge_area, text_area] =
        Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).areas(inner);
    let label = format!("{:.0}%", ratio * 100.0);
    let gauge = ratatui::widgets::Gauge::default()
        .gauge_style(Style::new().fg(GOOD).bg(Color::Rgb(25, 35, 40)))
        .ratio(ratio)
        .label(label);
    frame.render_widget(gauge, gauge_area);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), text_area);
}

fn render_done(frame: &mut Frame, app: &App, area: Rect) {
    let popup = widgets::centered_rect(64, 58, area);
    let (title, color, message) = match &app.send.outcome {
        Some(outcome) => (
            match outcome.status {
                crate::transfer::SendStatus::Completed => "Transfer complete",
                crate::transfer::SendStatus::Cancelled => "Transfer cancelled",
                crate::transfer::SendStatus::Rejected => "Transfer rejected",
                crate::transfer::SendStatus::Failed => "Transfer failed",
            },
            match outcome.status {
                crate::transfer::SendStatus::Completed => GOOD,
                crate::transfer::SendStatus::Cancelled => WARN,
                _ => BAD,
            },
            outcome.message.clone(),
        ),
        None => (
            "Transfer finished",
            MUTED,
            "No details available".to_string(),
        ),
    };
    let mut lines = vec![
        Line::from(Span::styled(
            title,
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(message, Style::new().fg(VALUE))),
    ];
    if let Some(progress) = &app.send.progress {
        let p = progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        lines.push(Line::from(""));
        lines.push(widgets::label_value(
            "Files",
            format!("{} / {}", p.files_done, p.files_total),
        ));
        lines.push(widgets::label_value(
            "Data",
            format!(
                "{} of {}",
                util::format_bytes(p.bytes),
                util::format_bytes(p.total_bytes)
            ),
        ));
        lines.push(widgets::label_value(
            "Average speed",
            util::format_speed(p.speed_bps),
        ));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter starts a new transfer • Esc returns to the menu",
        Style::new().fg(DIM),
    )));
    frame.render_widget(
        Paragraph::new(lines)
            .block(widgets::section("Result", color))
            .wrap(Wrap { trim: true }),
        popup,
    );
}
