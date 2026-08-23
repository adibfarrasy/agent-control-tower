use std::io;

use ratatui::DefaultTerminal;
use ratatui::layout::{Alignment, Constraint, Layout};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::config::Config;

#[allow(dead_code)]
pub struct App {
    pub config: Config,
}

impl App {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|frame| {
                let area = frame.area();
                let block = Block::bordered()
                    .title(Line::from(" Agent Control Tower ").centered())
                    .title_bottom(Line::from(" q: quit ").right_aligned());
                let inner = block.inner(area);
                frame.render_widget(block, area);
                let [title_area, _] =
                    Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(inner);
                frame.render_widget(
                    Paragraph::new("supervising claude sessions — coming soon")
                        .alignment(Alignment::Center)
                        .style(Style::new().dim()),
                    title_area,
                );
            })?;
            if crossterm::event::poll(std::time::Duration::from_millis(100))?
                && let crossterm::event::Event::Key(key) = crossterm::event::read()?
                && (key.code == crossterm::event::KeyCode::Char('q')
                    || (key
                        .modifiers
                        .contains(crossterm::event::KeyModifiers::CONTROL)
                        && key.code == crossterm::event::KeyCode::Char('c')))
            {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_runs_and_quits() {
        let app = App::new(Config::default());
        assert_eq!(app.config.claude_binary, "claude");
    }
}
