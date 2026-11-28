//! Ratatui rendering for every FileDrop screen.

mod about;
mod help;
mod history;
mod menu;
mod organizer;
mod receive;
mod send;
mod settings;
mod widgets;

use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use crate::app::{App, Screen};

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < 54 || area.height < 16 {
        let message = Paragraph::new(vec![
            ratatui::text::Line::from("Terminal too small"),
            ratatui::text::Line::from(format!(
                "FileDrop needs at least 54x16; current size is {}x{}.",
                area.width, area.height
            )),
            ratatui::text::Line::from("Resize the terminal or press Ctrl+C to quit."),
        ])
        .block(Block::bordered().title(" FileDrop "))
        .style(Style::new().fg(Color::Yellow));
        frame.render_widget(message, area);
        return;
    }
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(5),
        Constraint::Length(3),
    ])
    .areas(area);

    widgets::header(frame, app, header);
    match app.screen {
        Screen::Menu => menu::render(frame, app, body),
        Screen::Send => send::render(frame, app, body),
        Screen::Receive => receive::render(frame, app, body),
        Screen::Organizer => organizer::render(frame, app, body),
        Screen::History => history::render(frame, app, body),
        Screen::Settings => settings::render(frame, app, body),
        Screen::About => about::render(frame, app, body),
    }
    widgets::footer(frame, app, footer);
    if app.help_open {
        help::render(frame, area, app.help_scroll);
    }
}
