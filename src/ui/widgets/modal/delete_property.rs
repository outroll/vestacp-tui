use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Borders, Paragraph};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::ui::widgets::modal::{ShouldDelete, ShouldQuit};
use crate::ui::widgets::modal::{TextInputModal, modal_block};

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

    fn popup_area(area: Rect) -> Rect {
        Rect {
            x: area.width / 4,
            y: area.height / 3,
            width: area.width / 2,
            height: 10,
        }
    }

    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) -> (ShouldQuit, ShouldDelete) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => {
                let should_delete = self.input.value() == self.confirmation_text;
                (true, should_delete)
            }
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => (true, false),
            event => {
                self.input.handle_event(event);
                (false, false)
            }
        }
    }
}

impl Widget for &mut DeleteProperty {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            DeleteProperty::popup_area(area),
            Block::bordered().title("Delete Property"),
            buf,
        );

        let [prompt_area, input_area, buttons_area] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(area);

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

impl TextInputModal for DeleteProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn get_cursor_pos(&self, area: Rect) -> Option<Position> {
        let area = Block::bordered().inner(Self::popup_area(area));
        let [_, input_area, _] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .flex(Flex::Center)
        .areas(area);

        Some(Position {
            x: area.x + self.input.cursor() as u16,
            y: input_area.y + 1,
        })
    }
}
