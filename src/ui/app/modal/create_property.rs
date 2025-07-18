use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{Block, HighlightSpacing, Row, Table, TableState, Widget};

use crate::models::Property;
use crate::ui::app::modal::{ShouldCreate, ShouldQuit, modal_block};

#[derive(Debug)]
pub struct CreateProperty {
    pub property: Property,
    pub state: TableState,
}

impl Default for CreateProperty {
    fn default() -> Self {
        let mut state = TableState::default();
        state.select_first();
        state.select_first_column();
        Self {
            property: Property::default(),
            state,
        }
    }
}

const CREATE_BUTTON_IDX: (usize, usize) = (3, 0);
const CANCEL_BUTTON_IDX: (usize, usize) = (3, 1);

impl CreateProperty {
    /// Which field is currently focused in the Create Property modal.
    pub fn focused_field(&mut self) -> Option<&mut String> {
        match self.state.selected() {
            Some(0) => Some(&mut self.property.name),
            Some(1) => Some(&mut self.property.domain),
            // Some(2) =>  // Template is changed with Left/Right,
            Some(3) => Some(&mut self.property.custom_params),
            _ => None,
        }
    }

    /// Handles key events for the Create Property modal.
    pub fn handle_event(&mut self, key: KeyEvent) -> (ShouldQuit, ShouldCreate) {
        if let KeyCode::Esc = key.code {
            return (true, false);
        };
        match key.code {
            KeyCode::Up | KeyCode::BackTab => {
                if let Some(CANCEL_BUTTON_IDX) = self.state.selected_cell() {
                    self.state.select_previous_column();
                } else {
                    self.state.select_previous();
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                if let Some(CREATE_BUTTON_IDX) = self.state.selected_cell() {
                    self.state.select_next_column();
                } else {
                    self.state.select_next();
                }
            }
            KeyCode::Right
                if self
                    .state
                    .selected()
                    .is_some_and(|i| i == CREATE_BUTTON_IDX.0) =>
            {
                self.state.select_cell(Some(CANCEL_BUTTON_IDX));
            }
            KeyCode::Left
                if self
                    .state
                    .selected()
                    .is_some_and(|i| i == CREATE_BUTTON_IDX.0) =>
            {
                self.state.select_cell(Some(CREATE_BUTTON_IDX));
            }
            KeyCode::Char('q') if self.focused_field().is_none() => {
                return (true, false);
            }
            KeyCode::Char(c) => {
                if let Some(field) = self.focused_field() {
                    field.push(c);
                }
            }
            KeyCode::Backspace => {
                if let Some(field) = self.focused_field() {
                    field.pop();
                }
            }
            KeyCode::Enter => match self.state.selected_cell() {
                Some(CREATE_BUTTON_IDX) => {
                    return (true, true);
                }
                Some(CANCEL_BUTTON_IDX) => {
                    return (true, false);
                }
                _ => self.state.select_next(),
            },
            _ => {}
        }
        return (false, false);
    }
}

impl Widget for &mut CreateProperty {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            Rect {
                x: area.width / 4,
                y: area.height / 4,
                width: area.width / 2,
                height: 17,
            },
            Block::bordered().title("Add Property"),
            buf,
        );

        let [inputs, template_description, buttons] =
            Layout::vertical([Constraint::Min(3), Constraint::Min(1), Constraint::Fill(1)])
                .areas(area);

        let list = Table::default()
            .rows([
                Row::new(["Name:", &self.property.name]),
                Row::new(["Domain:", &self.property.domain]),
                Row::new(["Template:", &self.property.template]),
                Row::new([
                    "[Create]".to_span().magenta(),
                    "[Cancel]".to_span().magenta(),
                ]),
            ])
            .widths([
                Constraint::Length("Template:".len() as u16),
                Constraint::Min(10),
            ])
            // .highlight_symbol("▶")
            .highlight_spacing(HighlightSpacing::Always)
            .cell_highlight_style(
                Style::default()
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            );

        StatefulWidget::render(list, inputs, buf, &mut self.state);
    }
}
