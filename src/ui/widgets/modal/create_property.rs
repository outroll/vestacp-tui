use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use itertools::Itertools as _;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{
    Block, Borders, HighlightSpacing, Paragraph, Row, Table, TableState, Widget, Wrap,
};
use thiserror::Error;
use tracing::error;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::models::{Property, Template};
use crate::ui::widgets::modal::{ShouldQuit, TextInputModal, modal_block};

#[derive(Debug, Error)]
enum InputValidationError {
    #[error("Name cannot be empty")]
    NameCannotBeEmpty,
    #[error("Name can only contains a-zA-Z0-9 and hyphen/dash '-'")]
    NameOnlyAlphanumericAndDash,
    #[error("Template not selected")]
    TemplateIsNone,
}

#[derive(Debug)]
pub struct CreateProperty {
    pub available_templates: Cursor<Arc<RwLock<Template>>>,
    state: TableState,
    input_name: Input,
    input_domain: Input,
    input_aliases: Input,
    input_custom_params: Input,
    popup_focus: Option<FillVariables>,
}

impl CreateProperty {
    /// Create a new `CreateProperty` modal with the given available templates.
    pub fn new<I>(templates: I) -> Self
    where
        I: IntoIterator<Item = Arc<RwLock<Template>>>,
    {
        let mut state = TableState::default();
        state.select_first();
        state.select_first_column();
        Self {
            state,
            input_name: Input::default(),
            input_domain: Input::default(),
            input_aliases: Input::default(),
            input_custom_params: Input::default(),
            available_templates: Cursor::new(templates),
            popup_focus: None,
        }
    }

    fn validate_inputs(&self) -> Result<(), InputValidationError> {
        let name = self.input_name.value();
        if name.is_empty() {
            return Err(InputValidationError::NameCannotBeEmpty);
        }
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(InputValidationError::NameOnlyAlphanumericAndDash);
        }
        Ok(())
    }
}

/// A cursor to navigate through a list of items.
#[derive(Debug)]
pub struct Cursor<T>
where
    T: std::fmt::Debug,
{
    items: Vec<T>,
    pos: usize,
}

impl<T> Cursor<T>
where
    T: std::fmt::Debug,
{
    pub fn new<I>(items: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self {
            items: items.into_iter().collect(),
            pos: 0,
        }
    }

    pub fn current(&self) -> Option<&T> {
        self.items.get(self.pos)
    }

    pub fn next(&mut self) -> Option<&T> {
        if self.pos < self.items.len().saturating_sub(1) {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.pos > 0 {
            self.pos = self.pos.saturating_sub(1);
            self.current()
        } else {
            None
        }
    }

    pub fn peek_next(&self) -> Option<&T> {
        self.items.get(self.pos + 1)
    }

    pub fn peek_previous(&self) -> Option<&T> {
        self.items.get(self.pos.wrapping_sub(1))
    }
}

const TEMPLATES_ROW: usize = 2;
/// The number of rows that are input fields
const BUTTONS_ROW: usize = 5;
const CREATE_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 0);
const CANCEL_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 1);
const FIRST_COL_SIZE: usize = "Custom params:".len();

impl CreateProperty {
    /// Which field is currently focused in the Create Property modal.
    pub fn focused_input(&self) -> Option<&Input> {
        match self.state.selected() {
            Some(0) => Some(&self.input_name),
            Some(1) => Some(&self.input_domain),
            Some(TEMPLATES_ROW) => {
                // Template is changed with Left/Right
                None
            }
            Some(3) => Some(&self.input_aliases),
            Some(4) => Some(&self.input_custom_params),
            _ => None,
        }
    }

    /// Which field is currently focused in the Create Property modal.
    pub fn focused_input_mut(&mut self) -> Option<&mut Input> {
        match self.state.selected() {
            Some(0) => Some(&mut self.input_name),
            Some(1) => Some(&mut self.input_domain),
            Some(TEMPLATES_ROW) => {
                // Template is changed with Left/Right
                None
            }
            Some(3) => Some(&mut self.input_aliases),
            Some(4) => Some(&mut self.input_custom_params),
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

    fn handle_create_property(&mut self) -> Result<Property, InputValidationError> {
        if let Err(err) = self.validate_inputs() {
            error!(?err, "Failed to create property due to validation error.");
            return Err(err);
        }

        let Some(template) = self.available_templates.current() else {
            tracing::error!(
                "Failed to place selected template into the building property: template is none."
            );
            return Err(InputValidationError::TemplateIsNone);
        };

        // if let

        Ok(Property {
            name: self.input_name.value().to_string(),
            domain: self.input_domain.value().to_string(),
            template: template.clone(),
            aliases: Property::parse_semi_separated(self.input_aliases.value()),
            custom_params: self.input_custom_params.value().to_string(),
            containers: vec![],
            deployment_key: None,
        })
    }

    /// Handles key events for the Create Property modal.
    #[must_use]
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) -> (ShouldQuit, Option<Property>) {
        if let Some(fill_vars) = &mut self.popup_focus {
            let Some(vars) = fill_vars.handle_event(event) else {
                return (false, None);
            };
        }

        let Event::Key(KeyEvent { code, .. }) = event else {
            if let Some(input) = self.focused_input_mut() {
                input.handle_event(event);
            }
            return (false, None);
        };

        match (code, self.state.selected_cell()) {
            (KeyCode::Enter, Some(CREATE_BUTTON_CELL)) => {
                let Ok(property) = self.handle_create_property() else {
                    return (false, None);
                };
                return (true, Some(property));
            }
            (KeyCode::Up | KeyCode::BackTab, Some(CANCEL_BUTTON_CELL)) => {
                self.state.select_previous_column();
            }
            (KeyCode::Up | KeyCode::BackTab, _) => {
                self.state.select_previous();
            }
            (KeyCode::Down | KeyCode::Tab, Some(CREATE_BUTTON_CELL)) => {
                self.state.select_next_column();
            }
            (KeyCode::Down | KeyCode::Tab, _) => {
                self.state.select_next();
            }
            (KeyCode::Right, Some((TEMPLATES_ROW, _))) => {
                self.available_templates.next();
            }
            (KeyCode::Left, Some((TEMPLATES_ROW, _))) => {
                self.available_templates.previous();
            }
            (KeyCode::Right, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CANCEL_BUTTON_CELL));
            }
            (KeyCode::Left, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CREATE_BUTTON_CELL));
            }
            (KeyCode::Esc, _)
            | (KeyCode::Enter | KeyCode::Char(' '), Some(CANCEL_BUTTON_CELL))
            | (KeyCode::Char('q'), Some((BUTTONS_ROW.., _)) | None) => return (true, None),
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

impl Widget for &mut CreateProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let area = modal_block(
            CreateProperty::popup_area(area),
            Block::bordered().title("Add Property"),
            buf,
        );

        let [inputs, template_description] = Layout::vertical([
            Constraint::Length(BUTTONS_ROW as u16 + 1),
            Constraint::Fill(1),
        ])
        .areas(area);

        let template_text = format!(
            "{left_arrow} {template_name} {right_arrow}",
            template_name = self
                .available_templates
                .current()
                .map(|t| t
                    .read()
                    .expect("Only one thread should run for now")
                    .name
                    .clone())
                .unwrap_or_default(),
            left_arrow = if self.available_templates.peek_previous().is_some() {
                "<-"
            } else {
                "  "
            },
            right_arrow = if self.available_templates.peek_next().is_some() {
                "->"
            } else {
                "  "
            }
        );

        let list = Table::default()
            .rows([
                Row::new(["Name:", self.input_name.value()]),
                Row::new(["Domain:", self.input_domain.value()]),
                Row::new(["Template:", &template_text]),
                Row::new(["Aliases:", self.input_aliases.value()]),
                Row::new(["Custom params:", self.input_custom_params.value()]),
                Row::new([
                    "[Create]".to_span().magenta(),
                    "[Cancel]".to_span().magenta(),
                ]),
            ])
            .widths([
                Constraint::Length(FIRST_COL_SIZE as u16),
                Constraint::Min(10),
            ])
            .highlight_spacing(HighlightSpacing::Always)
            .cell_highlight_style(Style::default().bg(Color::Yellow).bold());

        StatefulWidget::render(list, inputs, buf, &mut self.state);

        Paragraph::new(self.available_templates.current().map_or_else(
            || "No description for selected template.".to_span().dim(),
            |c| {
                Span::raw(
                    c.read()
                        .expect("Only one thread should run for now")
                        .description
                        .clone(),
                )
            },
        ))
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

impl TextInputModal for CreateProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn get_cursor_pos(&self, area: Rect) -> Option<Position> {
        let area = Block::bordered().inner(Self::popup_area(area));

        self.focused_input().map(|i| Position {
            x: area.x + FIRST_COL_SIZE as u16 + 1 + i.cursor() as u16,
            y: area.y + self.state.selected().unwrap_or_default() as u16,
        })
    }
}
