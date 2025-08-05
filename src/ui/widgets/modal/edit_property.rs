use itertools::Itertools as _;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{
    Block, Borders, HighlightSpacing, Paragraph, Row, Table, TableState, Widget, Wrap,
};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::dbg;
use crate::models::Property;
use crate::ui::widgets::modal::{ShouldQuit, TextInputModal, modal_block};

#[derive(Debug)]
pub struct EditProperty {
    property: Property,
    state: TableState,
    input_name: Input,
    input_domain: Input,
    input_aliases: Input,
}

impl EditProperty {
    pub fn new(property: Property) -> Self {
        let mut state = TableState::default();
        state.select_first();
        state.select_first_column();
        Self {
            state,
            input_name: Input::new(property.name.clone()),
            input_domain: Input::new(property.domain.clone()),
            input_aliases: Input::new(property.aliases.iter().join(Property::ALIASES_SEPARATOR)),
            property,
        }
    }
}

/// The number of rows that are input fields
const BUTTONS_ROW: usize = 5;
const EDIT_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 0);
const CANCEL_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 1);
const FIRST_COL_SIZE: usize = "Custom params:".len();

impl EditProperty {
    /// Which field is currently focused in the modal.
    pub fn focused_input(&self) -> Option<&Input> {
        match self.state.selected() {
            Some(0) => Some(&self.input_name),
            Some(1) => Some(&self.input_domain),
            Some(2) => Some(&self.input_aliases),
            _ => None,
        }
    }

    /// Which field is currently focused in the modal.
    pub fn focused_input_mut(&mut self) -> Option<&mut Input> {
        match self.state.selected() {
            Some(0) => Some(&mut self.input_name),
            Some(1) => Some(&mut self.input_domain),
            Some(2) => Some(&mut self.input_aliases),
            _ => None,
        }
    }

    fn popup_area(area: Rect) -> Rect {
        Rect {
            x: area.width / 4,
            y: area.height / 4,
            width: area.width / 2,
            height: 17,
        }
    }

    /// Handles events for the modal.
    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) -> (ShouldQuit, Option<&Property>) {
        let Event::Key(KeyEvent { code: key, .. }) = event else {
            return (false, None);
        };
        match dbg!((key, self.state.selected_cell())) {
            (KeyCode::Up | KeyCode::BackTab, Some(CANCEL_BUTTON_CELL)) => {
                self.state.select_previous_column();
            }
            (KeyCode::Up | KeyCode::BackTab, _) => {
                self.state.select_previous();
            }
            (KeyCode::Down | KeyCode::Tab, Some(EDIT_BUTTON_CELL)) => {
                self.state.select_next_column();
            }
            (KeyCode::Down | KeyCode::Tab, _) => {
                self.state.select_next();
            }
            (KeyCode::Right, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CANCEL_BUTTON_CELL));
            }
            (KeyCode::Left, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(EDIT_BUTTON_CELL));
            }
            (KeyCode::Esc, _)
            | (KeyCode::Enter | KeyCode::Char(' '), Some(CANCEL_BUTTON_CELL))
            | (KeyCode::Char('q'), Some((BUTTONS_ROW.., _)) | None) => {
                return (true, None);
            }
            (KeyCode::Enter, Some(EDIT_BUTTON_CELL)) => {
                self.property.name = self.input_name.value().to_string();
                self.property.domain = self.input_domain.value().to_string();
                self.property.aliases = Property::parse_semi_separated(self.input_aliases.value());
                return (true, Some(&self.property));
            }
            (KeyCode::Enter, _) => self.state.select_next(),
            _ => {
                if let Some(input) = self.focused_input_mut() {
                    input.handle_event(event);
                }
            }
        }
        (false, None)
    }
}

impl Widget for &mut EditProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            EditProperty::popup_area(area),
            Block::bordered().title("Add Property"),
            buf,
        );

        let [inputs, template_description] = Layout::vertical([
            Constraint::Length(BUTTONS_ROW as u16 + 1),
            Constraint::Fill(1),
        ])
        .areas(area);
        let template = self
            .property
            .template
            .read()
            .expect("Only one thread should run for now");

        let list = Table::default()
            .rows([
                Row::new(["Name:", self.input_name.value()]),
                Row::new(["Domain:", self.input_domain.value()]),
                Row::new(["Aliases:", self.input_aliases.value()]),
                Row::new(["Template:", &template.name]),
                Row::new(["Custom params:", &self.property.custom_params]),
                Row::new(["[Edit]".to_span().magenta(), "[Cancel]".to_span().magenta()]),
            ])
            .widths([
                Constraint::Length(FIRST_COL_SIZE as u16),
                Constraint::Min(10),
            ])
            .highlight_spacing(HighlightSpacing::Always)
            .cell_highlight_style(Style::default().bg(Color::Yellow).bold());

        StatefulWidget::render(list, inputs, buf, &mut self.state);

        Paragraph::new(&*template.description)
            .wrap(Wrap { trim: true })
            .block(
                Block::new()
                    .borders(Borders::TOP)
                    .title_top("Template description")
                    .title_alignment(Alignment::Center),
            )
            .dim()
            .render(template_description, buf);
    }
}

impl TextInputModal for EditProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn get_cursor_pos(&self, area: Rect) -> Option<Position> {
        let area = Block::bordered().inner(Self::popup_area(area));

        self.focused_input().map(|i| Position {
            x: area.x + FIRST_COL_SIZE as u16 + 1 + i.cursor() as u16,
            y: area.y + self.state.selected().unwrap_or_default() as u16,
        })
    }
}
