use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, BorderType, Paragraph, Wrap};
use thiserror::Error;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

#[derive(Error, Debug)]
pub struct ErrorMessage(pub Box<dyn std::error::Error + Send>);

impl std::fmt::Display for ErrorMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Widget for &ErrorMessage {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [paragraph_area, buttons_area] =
            Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(area);
        Paragraph::new(self.to_string())
            // To make sure we don't miss a stray line of text in the error message
            .wrap(Wrap { trim: false })
            .render(paragraph_area, buf);
        Line::from_iter([
            "[".to_span().magenta(),
            "Enter/q/Esc".to_span().reset().bold(),
            "]".to_span().magenta(),
            " to close.".to_span().reset_style(),
        ])
        .render(buttons_area, buf);
    }
}

#[allow(clippy::cast_possible_truncation)]
#[async_trait]
impl Modal for ErrorMessage {
    async fn handle_event(
        &mut self,
        event: &Event,
        _: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        Ok(match event {
            Event::Key(KeyEvent {
                code: KeyCode::Char('q' | 'Q') | KeyCode::Esc | KeyCode::Enter,
                ..
            }) => ModalAction::Close,
            _ => ModalAction::None,
        })
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered()
                .border_type(BorderType::Double)
                .title("Error")
                .bold()
                .red(),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());
    }

    fn popup_area(&self, area: Rect) -> Rect {
        const WIDTH_RATIO: u16 = 2;
        let width = area.width / WIDTH_RATIO;
        Rect {
            x: area.width / (2 * WIDTH_RATIO),
            y: area.height / (2 * WIDTH_RATIO),
            width,
            height: (
                self.to_string().len() as u16 /
                             (width - 2 /*borders*/)
                          + 1 // Minimum
                          + 2 // Vertical Borders
                          + 1
                // Footer buttons
            )
            .min(area.height),
        }
    }
}
