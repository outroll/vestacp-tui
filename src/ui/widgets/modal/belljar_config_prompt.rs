use std::arch::x86_64;

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Paragraph};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::models::{BelljarConfig, BelljarConfigAccess, Property};
use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

/// Modal for prompting the user to configure Belljar settings.
///
/// This modal is shown when a property needs Belljar configuration but the config
/// file doesn't exist yet. It prompts for the email address required for Let's Encrypt
/// certificate registration.
#[derive(Debug)]
pub struct BelljarConfigPrompt {
    input: Input,
    property: Property,
}

impl BelljarConfigPrompt {
    /// Create a new Belljar config prompt for the given property.
    pub fn new(property: Property) -> Self {
        Self {
            input: Input::default(),
            property,
        }
    }

    /// Get the entered email value.
    pub fn email(&self) -> &str {
        self.input.value()
    }

    /// Get the property associated with this prompt.
    pub fn property(&self) -> &Property {
        &self.property
    }

    /// Consume the prompt and return the property.
    pub fn into_property(self) -> Property {
        self.property
    }

    fn validate_email(&self) -> bool {
        let email = self.email();
        // Basic email validation: contains @ and at least one character before and after
        email.contains('@')
            && email.split('@').count() == 2
            && email.split('@').all(|part| !part.is_empty())
    }

    /// Save the Belljar configuration with the entered email.
    async fn save_config(&self) -> Result<(), crate::models::BelljarError> {
        if !self.validate_email() {
            return Err(crate::models::BelljarError::IO(std::io::Error::other(
                "Invalid email address",
            )));
        }

        // Create new config with the email
        let config = BelljarConfig::new(self.email());

        // Save to disk
        config.save_to_file(BelljarConfig::CONFIG_PATH).await?;

        tracing::info!("Created Belljar config with email: {}", self.email());
        Ok(())
    }

    fn layout(area: Rect) -> [Rect; 4] {
        Layout::vertical([
            Constraint::Length(6), // Info area
            Constraint::Length(3), // Input area
            Constraint::Length(2), // Hint area
            Constraint::Length(1), // Buttons area
        ])
        .flex(Flex::Center)
        .areas(area)
    }
}

impl Widget for &mut BelljarConfigPrompt {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [info_area, input_area, hint_area, buttons_area] = BelljarConfigPrompt::layout(area);

        // Info section
        Paragraph::new(vec![
            Line::from("Belljar Configuration Required").yellow().bold(),
            Line::from(""),
            Line::from(vec![
                "Property '".into(),
                self.property.domain.clone().cyan(),
                "' needs Belljar configuration.".into(),
            ]),
            Line::from(""),
            Line::from("Enter your email for Let's Encrypt certificate registration:"),
        ])
        .render(info_area, buf);

        // Input field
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

        // Hint section
        Paragraph::new(vec![
            Line::from("This email will be used for HTTPS certificate management.").dim(),
            Line::from("You can skip this step to create the property without Belljar.").dim(),
        ])
        .render(hint_area, buf);

        // Buttons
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
                "Skip".to_span().gray(),
            ]),
        ];

        for (button, button_area) in buttons.iter().zip(buttons_area) {
            button.clone().centered().render(button_area, buf);
        }
    }
}

#[async_trait]
impl Modal for BelljarConfigPrompt {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        let Event::Key(KeyEvent { code, .. }) = event else {
            // Pass other events to the input
            self.input.handle_event(event);
            return Ok(ModalAction::None);
        };

        match code {
            KeyCode::Enter => {
                if self.validate_email() {
                    // Email is valid, create the config
                    let email = self.email().to_string();
                    let property = self.property.clone();

                    // Spawn async task to save config and update property
                    tokio::spawn(async move {
                        // Save the Belljar config
                        let config = BelljarConfig::new(&email);
                        if let Err(e) = config.save_to_file(BelljarConfig::CONFIG_PATH).await {
                            tracing::error!(?e, "Failed to save Belljar config");
                            return;
                        }

                        // Update Belljar config with property info
                        if let Err(e) = property.upsert_belljar_config(&email).await {
                            tracing::error!(?e, "Failed to update Belljar config for property");
                        } else {
                            tracing::info!(
                                "Belljar config updated for property '{}'",
                                property.name
                            );
                        }
                    });

                    Ok(ModalAction::Close)
                } else {
                    // Email is invalid, stay in the modal
                    Ok(ModalAction::None)
                }
            }
            KeyCode::Esc => {
                // Skip Belljar configuration
                tracing::info!(
                    "User skipped Belljar configuration for property '{}'",
                    self.property.name
                );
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
            Block::bordered().title("Belljar Configuration"),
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
            x: area.width / 6,
            y: area.height / 4,
            width: area.width * 2 / 3,
            height: 15,
        }
    }

    fn get_cursor_position(&self, area: Rect) -> Option<Position> {
        let input = Self::layout(area)[1]; // Input area
        #[allow(clippy::cast_possible_truncation)]
        let x = input.x
            + 1
            + self
                .input
                .visual_cursor()
                .min(input.width.saturating_sub(2) as usize) as u16;
        let y = input.y + 1;

        Some(Position { x, y })
    }
}
