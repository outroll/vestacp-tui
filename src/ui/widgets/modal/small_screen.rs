use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::{ToLine, ToSpan};
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

#[derive(Debug)]
pub struct SmallScreen;
/// Tracks if the small screen message has ever been shown
static mut WAS_DISMISSED: bool = false;

impl SmallScreen {
    #[must_use]
    pub fn dismissed() -> bool {
        unsafe {
            // Thread safety is not an issue here because this is a single-threaded application
            WAS_DISMISSED
        }
    }

    pub fn should_render(f: &Frame) -> bool {
        const MIN_WIDTH: u16 = 100;
        const MIN_HEIGHT: u16 = 30;
        let area = f.area();
        (area.width < MIN_WIDTH || area.height < MIN_HEIGHT) && !SmallScreen::dismissed()
    }

    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub async fn handle_event(event: &Event) {
        if let Event::Key(KeyEvent {
            code: KeyCode::Char('q' | 'Q') | KeyCode::Esc | KeyCode::Enter,
            ..
        }) = event
        {
            unsafe {
                // Thread safety is not an issue here because this is a single-threaded application
                WAS_DISMISSED = true;
            }
        }
    }
}

impl Widget for &SmallScreen {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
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
#[async_trait]
impl Modal for SmallScreen {
    async fn handle_event(
        &mut self,
        event: &Event,
        _state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        Self::handle_event(event);
        Ok(ModalAction::None)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        if Self::should_render(f) {
            let area = modal_block(
                self.popup_area(f.area()),
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Double),
                f.buffer_mut(),
            );
            self.render(area, f.buffer_mut());
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        Rect {
            x: area.width / 6,
            y: area.height / 3,
            width: area.width * 2 / 3,
            height: 9,
        }
    }
}
