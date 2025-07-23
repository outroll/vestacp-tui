use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::{ToLine, ToSpan};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::ui::widgets::modal::{ShouldQuit, modal_block};

#[derive(Debug)]
pub struct SmallScreen;

impl SmallScreen {
    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(event: &Event) -> ShouldQuit {
        matches!(
            event,
            Event::Key(KeyEvent {
                code: KeyCode::Char('q') | KeyCode::Esc | KeyCode::Enter,
                ..
            })
        )
    }
}

impl Widget for &SmallScreen {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = Rect {
            x: area.width / 6,
            y: area.height / 3,
            width: area.width * 2 / 3,
            height: 9,
        };
        let area = modal_block(
            area,
            Block::default()
                .borders(Borders::ALL)
                .title("Screen Too Small"),
            buf,
        );

        Paragraph::new(Text::from_iter([
            "Your terminal is too small to display all features.".to_line(),
            "Please resize to at least 100x30.".to_line(),
            Line::from_iter([
                "[".to_span(),
                "Enter/q/Esc".to_span().bold(),
                "] to continue.".to_span(),
            ]),
        ]))
        .red()
        .wrap(Wrap { trim: true })
        .render(area, buf)
    }
}
