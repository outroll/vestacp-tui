#![allow(clippy::cast_possible_truncation)]

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Paragraph};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

/// Modal for prompting the user to enter their email address for Belljar configuration.
#[derive(Debug)]
pub struct EmailPrompt {
    input: Input,
}

impl EmailPrompt {
    pub fn new() -> Self {
        Self {
            input: Input::default(),
        }
    }

    /// Get the entered email value.
    pub fn email(&self) -> &str {
        self.input.value()
    }

    fn validate_email(&self) -> bool {
        let email = self.email();
        // Basic email validation: contains @ and at least one character before and after
        email.contains('@')
            && email.split('@').count() == 2
            && email.split('@').all(|part| !part.is_empty())
    }
}

impl Default for EmailPrompt {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for &mut EmailPrompt {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [info_area, input_area, buttons_area] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .flex(Flex::Center)
        .areas(area);

        Paragraph::new(vec![
            Line::from("Belljar Configuration Required").yellow().bold(),
            Line::from(""),
            Line::from("Enter your email for Let's Encrypt certificate registration:"),
        ])
        .render(info_area, buf);

        let input_block = Block::bordered()
            .title("Email")
            .border_style(if self.validate_email() {
                Style::default().green()
            } else {
                Style::default().yellow()
            });

        Paragraph::new(self.input.value())
            .block(input_block)
            .render(input_area, buf);

        let buttons_area: [_; 2] = Layout::horizontal(Constraint::from_fills([1; 2]))
            .flex(Flex::SpaceBetween)
            .areas(buttons_area);

        let buttons = [
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Enter.to_span().gray(),
                "]".to_span().magenta(),
                if self.validate_email() {
                    "Confirm".to_span().gray()
                } else {
                    "Confirm (email invalid)".to_span().dark_gray()
                },
            ]),
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                "Cancel".to_span().gray(),
            ]),
        ];

        for (button, button_area) in buttons.iter().zip(buttons_area) {
            button.clone().centered().render(button_area, buf);
        }
    }
}

#[async_trait]
impl Modal for EmailPrompt {
    async fn handle_event(
        &mut self,
        event: &Event,
        _state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        let Event::Key(KeyEvent { code, .. }) = event else {
            // Pass other events to the input
            self.input.handle_event(event);
            return Ok(ModalAction::None);
        };

        match code {
            KeyCode::Enter => {
                if self.validate_email() {
                    // Email is valid, close the modal
                    // The calling code will retrieve the email via self.email()
                    Ok(ModalAction::Close)
                } else {
                    // Email is invalid, stay in the modal
                    Ok(ModalAction::None)
                }
            }
            KeyCode::Esc => {
                // Cancel - this will be handled by the calling code
                Ok(ModalAction::Close)
            }
            _ => {
                // Pass the event to the input
                self.input.handle_event(event);
                Ok(ModalAction::None)
            }
        }
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title("Email Required"),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());

        // Set cursor position in the input field
        if let Some(pos) = self.get_cursor_position(area) {
            f.set_cursor_position(pos);
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        Rect {
            x: area.width / 4,
            y: area.height / 3,
            width: area.width / 2,
            height: 10,
        }
    }

    fn get_cursor_position(&self, area: Rect) -> Option<Position> {
        // Input is on the second section (after info_area)
        let input_y = area.y + 3 // info area
        +1 // border
        +1; // input border
        let input_x = area.x + 1 + self.input.visual_cursor() as u16; // border (1) + cursor pos

        Some(Position {
            x: input_x,
            y: input_y,
        })
    }
}
