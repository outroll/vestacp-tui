use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{
    Block, Borders, HighlightSpacing, Paragraph, Row, Table, TableState, Widget,
};

use crate::dbg;
use crate::models::{Property, TemplateEntry};
use crate::ui::app::modal::{ShouldCreate, ShouldQuit, modal_block};

#[derive(Debug)]
pub struct CreateProperty {
    pub property: Property,
    pub state: TableState,
    pub available_templates: Cursor<TemplateEntry>,
}

impl Default for CreateProperty {
    fn default() -> Self {
        let mut state = TableState::default();
        state.select_first();
        state.select_first_column();
        Self {
            property: Property::default(),
            state,
            available_templates: Cursor::new(vec![]),
        }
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
        if self.pos < self.items.len() - 1 {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.pos > 0 {
            self.pos -= 1;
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
const BUTTONS_ROW: usize = 4;
const CREATE_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 0);
const CANCEL_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 1);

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
        match dbg!((key.code, self.state.selected_cell())) {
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
            (KeyCode::Char('q'), _) if self.focused_field().is_none() => {
                return (true, false);
            }
            (KeyCode::Char(c), _) => {
                if let Some(field) = self.focused_field() {
                    field.push(c);
                }
            }
            (KeyCode::Backspace, _) => {
                if let Some(field) = self.focused_field() {
                    field.pop();
                }
            }
            (KeyCode::Enter, Some(CREATE_BUTTON_CELL)) => {
                // Place the selected template into the property
                if let Some(template) = self.available_templates.current() {
                    self.property.template = template.name.clone();
                } else {
                    tracing::error!(
                        "Failed to place selected template into the building property: template is none."
                    );
                    return (true, false);
                }
                return (true, true);
            }
            (KeyCode::Enter, Some(CANCEL_BUTTON_CELL)) => {
                return (true, false);
            }
            (KeyCode::Enter, _) => self.state.select_next(),
            _ => {}
        }
        (false, false)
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

        let [inputs, template_description] = Layout::vertical([
            Constraint::Length(BUTTONS_ROW as u16 + 1),
            Constraint::Fill(1),
        ])
        .areas(area);

        let list = Table::default()
            .rows([
                Row::new(["Name:", &self.property.name]),
                Row::new(["Domain:", &self.property.domain]),
                Row::new([
                    "Template:",
                    self.available_templates
                        .current()
                        .map(|t| t.name.as_str())
                        .unwrap_or_default(),
                ]),
                Row::new(["Custom params:", &self.property.custom_params]),
                Row::new([
                    "[Create]".to_span().magenta(),
                    "[Cancel]".to_span().magenta(),
                ]),
            ])
            .widths([
                Constraint::Length("Custom params:".len() as u16),
                Constraint::Min(10),
            ])
            .highlight_spacing(HighlightSpacing::Always)
            .cell_highlight_style(
                Style::default()
                    .bg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            );

        StatefulWidget::render(list, inputs, buf, &mut self.state);

        Paragraph::new(
            self.available_templates
                .current()
                .map(|c| c.description.to_span())
                .unwrap_or_else(|| "No description for selected template.".to_span().dim()),
        )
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
