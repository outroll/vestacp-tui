use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Borders, Paragraph};
use tracing::error;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::models::Property;
use crate::ui::widgets::modal::Modal;
use crate::ui::widgets::modal::{ModalAction, ModalStateAccess, modal_block};

#[derive(Debug)]
pub struct DeleteProperty {
    pub confirmation_text: String,
    input: Input,
}

impl DeleteProperty {
    pub fn new(confirmation_text: impl Into<String>) -> Self {
        Self {
            confirmation_text: confirmation_text.into(),
            input: Input::default(),
        }
    }

    fn layout(area: Rect) -> [Rect; 3] {
        Layout::vertical([
            Constraint::Fill(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(area)
    }
}

impl Widget for &mut DeleteProperty {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let [prompt_area, input_area, buttons_area] = DeleteProperty::layout(area);

        Paragraph::new(format!(
            "Type '{}' to confirm deletion:",
            self.confirmation_text
        ))
        .centered()
        .render(prompt_area, buf);

        Paragraph::new(self.input.value())
            .block(Block::new().borders(Borders::BOTTOM).yellow())
            .centered()
            .render(input_area, buf);

        let buttons_area: [_; 2] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
            .flex(Flex::SpaceBetween)
            .areas(buttons_area);

        let buttons = [
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Enter.to_span().gray(),
                "]".to_span().magenta(),
                "Confirm".to_span(),
            ]),
            Line::from_iter([
                "[".to_span().magenta(),
                KeyCode::Esc.to_span().gray(),
                "]".to_span().magenta(),
                "Cancel".to_span(),
            ]),
        ];

        for (button, area) in buttons.iter().zip(buttons_area) {
            button.render(area, buf);
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
impl Modal for DeleteProperty {
    #[tracing::instrument(level = tracing::Level::TRACE)]
    fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error>> {
        Ok(match event {
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => {
                if self.input.value() == self.confirmation_text {
                    state.properties.remove_selected();
                    // Spawn async save operation without blocking
                    let props = state.properties.properties().cloned().collect::<Vec<_>>();
            let settings = state.settings.clone();
            tokio::spawn(async move {
                if let Err(e) = crate::persistence::save(&props, &settings).await {
                    tracing::error!("Failed to save properties after deletion: {}", e);
                }
            });
                    ModalAction::Close
                } else {
                    ModalAction::None
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => ModalAction::Close,
            event => {
                self.input.handle_event(event);
                ModalAction::None
            }
        })
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title("Delete Property"),
            f.buffer_mut(),
        );
        self.render(area, f.buffer_mut());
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
        let [_, input_area, _] = Self::layout(area);

        Some(Position {
            x: area.x + self.input.cursor() as u16,
            y: input_area.y + 1,
        })
    }
}
