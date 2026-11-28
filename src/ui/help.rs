//! Context-sensitive help overlay (scrollable).

use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};
use ratatui::Frame;

use crate::ui::widgets::{self, ACCENT, DIM, GOOD, MUTED, WARN};

pub fn render(frame: &mut Frame, area: Rect, scroll: usize) {
    let popup = widgets::centered_rect(80, 84, area);
    frame.render_widget(Clear, popup);
    let lines = lines();
    let visible = popup.height.saturating_sub(2) as usize;
    let max_scroll = lines.len().saturating_sub(visible);
    let offset = scroll.min(max_scroll);
    let paragraph = Paragraph::new(lines)
        .block(widgets::section(
            "Help — ↑/↓ scroll, ? or Esc to close",
            GOOD,
        ))
        .wrap(Wrap { trim: true })
        .scroll((offset as u16, 0));
    frame.render_widget(paragraph, popup);
}

fn lines() -> Vec<Line<'static>> {
    vec![
        Line::from(Span::styled(
            "Keyboard reference",
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        header("Global"),
        row("?", "toggle this help"),
        row("F1", "toggle this help"),
        row("Ctrl+C", "quit immediately"),
        row("Esc", "go back / cancel the current step"),
        Line::from(""),
        header("Main menu"),
        row("↑ / ↓", "move selection"),
        row("Enter", "open the selected screen"),
        row("1 – 6", "jump directly to a screen"),
        row("Q", "quit"),
        Line::from(""),
        header("Send Files"),
        row("Enter", "pair / open folder / confirm"),
        row("Space", "mark or unmark a file or folder"),
        row("A", "add the current folder recursively"),
        row("a", "mark every file in the current folder"),
        row("u", "clear the selection"),
        row("h", "show or hide dotfiles"),
        row("Backspace", "go to the parent folder"),
        row("C", "continue to the confirmation screen"),
        row("C (transfer)", "cancel the active transfer"),
        Line::from(""),
        header("Receive Files"),
        row("A", "approve the selected pending transfer"),
        row("X", "reject the selected pending transfer"),
        row("C", "cancel the selected active transfer"),
        row("N", "rotate the pairing code immediately"),
        Line::from(""),
        header("Downloads Organizer"),
        row("S", "scan Downloads again (read-only)"),
        row("P", "preview an organization plan"),
        row("1 / 2 / 3", "sort by name / size / modification date"),
        row("[ / ]", "scroll the plan preview"),
        row("X", "confirm and move files according to the preview"),
        row("U", "undo the most recent move batch"),
        Line::from(""),
        header("Safety"),
        Line::from(Span::styled(
            "• The organizer never deletes files and never reorganizes automatically.",
            Style::new().fg(MUTED),
        )),
        Line::from(Span::styled(
            "• Incoming transfers require receiver approval and SHA-256 verification.",
            Style::new().fg(MUTED),
        )),
        Line::from(Span::styled(
            "• Transferred files are not executed.",
            Style::new().fg(MUTED),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Press ? or Esc to close",
            Style::new().fg(DIM),
        )),
    ]
}

fn header(text: &str) -> Line<'static> {
    Line::from(Span::styled(
        text.to_string(),
        Style::new().fg(WARN).add_modifier(Modifier::BOLD),
    ))
}

fn row(key: &str, description: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("  {key:<18}"), Style::new().fg(ACCENT)),
        Span::styled(description.to_string(), Style::new().fg(Color::White)),
    ])
}
