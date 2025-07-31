use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::{ToLine, ToSpan};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::ui::widgets::modal::{ShouldQuit, modal_block};

#[derive(Debug)]
pub struct SmallScreen;

/// Tracks if the small screen message has ever been shown
static mut WAS_DISMISSED: bool = false;

impl SmallScreen {
    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(event: &Event) -> ShouldQuit {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Char('q') | KeyCode::Esc | KeyCode::Enter,
                ..
            }) => {
                unsafe {
                    // Thread safety is not an issue here because this is a single-threaded application
                    WAS_DISMISSED = true;
                }
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn dismissed() -> bool {
        unsafe {
            // Thread safety is not an issue here because this is a single-threaded application
            WAS_DISMISSED
        }
    }
}

impl Widget for &SmallScreen {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        unsafe {
            // Thread safety is not an issue here because this is a single-threaded application
            if WAS_DISMISSED {
                return;
            }
        }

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
        .render(area, buf);
    }
}
