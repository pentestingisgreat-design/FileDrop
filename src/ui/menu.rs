//! Main menu screen.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::App;
use crate::ui::widgets::{self, ACCENT, DIM, GOOD, MUTED, VALUE, WARN};

const ITEMS: [(&str, &str); 7] = [
    ("Send Files", "Pair with another FileDrop device and send files or folders over an encrypted local connection."),
    ("Receive Files", "Share a one-time pairing code, approve incoming transfers and watch progress live."),
    ("Downloads Organizer", "Scan Downloads read-only, preview a category plan, then move files with undo support."),
    ("Transfer History", "Review completed, failed, rejected and cancelled transfers."),
    ("Settings", "Inspect paths, limits, privacy options and save confirmation preferences."),
    ("About", "Version, security model and the full keyboard reference."),
    ("Quit", "Leave FileDrop. In-progress transfers are cancelled."),
];

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    let inner = widgets::inset(area, 2, 1);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(52), Constraint::Percentage(48)]).areas(inner);

    let items: Vec<ListItem> = ITEMS
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let number = if index == 6 {
                "Q".to_string()
            } else {
                (index + 1).to_string()
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {number}  "), Style::new().fg(DIM)),
                Span::styled(
                    format!("{name:<24}"),
                    Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    if index == 6 {
                        "leave FileDrop"
                    } else {
                        "enter"
                    },
                    Style::new().fg(DIM),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(widgets::section("Main Menu", ACCENT))
        .highlight_style(
            Style::new()
                .bg(Color::Rgb(30, 50, 60))
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸");
    let mut state = ListState::default().with_selected(Some(app.menu_index));
    frame.render_stateful_widget(list, left, &mut state);

    let (_, description) = ITEMS[app.menu_index.min(ITEMS.len() - 1)];
    let mut lines = vec![
        Line::from(Span::styled(
            description,
            Style::new().fg(VALUE).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        widgets::label_value(
            "Receiver",
            match (&app.receiver, app.primary_ip()) {
                (Some(state), Some(ip)) => {
                    format!("online at https://{ip}:{}", state.listen_addr.port())
                }
                (Some(state), None) => format!("online at https://{}", state.listen_addr),
                (None, _) => "offline (see Receive Files)".to_string(),
            },
        ),
        widgets::label_value("Tailscale", app.tailscale.summary()),
    ];
    if let Some(extra) = app
        .server
        .as_ref()
        .map(|server| {
            server
                .addrs()
                .iter()
                .skip(1)
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
        })
        .filter(|addrs| !addrs.is_empty())
    {
        lines.push(widgets::label_value("Also listening", extra.join(", ")));
    }
    if let Some(fingerprint) = &app.fingerprint {
        lines.push(Line::from(vec![
            Span::styled("Certificate pin       ", Style::new().fg(MUTED)),
            Span::styled(
                format!("{}…{}", &fingerprint[..12], &fingerprint[52..]),
                Style::new().fg(DIM),
            ),
        ]));
    }
    lines.push(widgets::label_value("Device name", app.device_name.clone()));
    lines.push(widgets::label_value(
        "Discovered peers",
        app.board.snapshot().len().to_string(),
    ));
    if let Some(error) = &app.server_error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Receiver unavailable: {error}"),
            Style::new().fg(WARN),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Transfers run over your LAN or your Tailscale tailnet, never a FileDrop server. Traffic is encrypted with TLS and pinned to the receiver's certificate fingerprint.",
        Style::new().fg(MUTED),
    )));
    let paragraph = Paragraph::new(lines)
        .block(widgets::section("Overview", GOOD))
        .wrap(Wrap { trim: true });
    frame.render_widget(paragraph, right);
}
