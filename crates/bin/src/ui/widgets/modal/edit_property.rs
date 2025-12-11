#![allow(clippy::items_after_statements)]

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use itertools::Itertools as _;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{
    Block, Borders, HighlightSpacing, Paragraph, Row, Table, TableState, Widget, Wrap,
};
use thiserror::Error;
use tracing::error;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use vestacp_lite_lib::models::Property;

use crate::dbg;
use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

#[derive(Debug, Error)]
enum EditPropertyError {
    #[error("Property edition requested, but no property is selected")]
    NoPropertySelected,
}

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
}

impl Widget for &mut EditProperty {
    #[allow(clippy::cast_possible_truncation)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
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

#[allow(clippy::cast_possible_truncation)]
#[async_trait]
impl Modal for EditProperty {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        let Event::Key(KeyEvent { code: key, .. }) = event else {
            // We only handle navigation with a keycode
            // Other codes will only be sent to the input
            if let Some(input) = self.focused_input_mut() {
                input.handle_event(event);
            }
            return Ok(ModalAction::None);
        };
        let res = match dbg!((key, self.state.selected_cell())) {
            (KeyCode::Up | KeyCode::BackTab, Some(CANCEL_BUTTON_CELL)) => {
                self.state.select_previous_column();
                ModalAction::None
            }
            (KeyCode::Up | KeyCode::BackTab, _) => {
                self.state.select_previous();
                ModalAction::None
            }
            (KeyCode::Down | KeyCode::Tab, Some(EDIT_BUTTON_CELL)) => {
                self.state.select_next_column();
                ModalAction::None
            }
            (KeyCode::Right, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CANCEL_BUTTON_CELL));
                ModalAction::None
            }
            (KeyCode::Left, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(EDIT_BUTTON_CELL));
                ModalAction::None
            }
            (KeyCode::Esc, _)
            | (KeyCode::Enter | KeyCode::Char(' '), Some(CANCEL_BUTTON_CELL))
            | (KeyCode::Char('q' | 'Q'), Some((BUTTONS_ROW.., _)) | None) => ModalAction::Close,
            (KeyCode::Enter, Some(EDIT_BUTTON_CELL)) => {
                self.property.name = self.input_name.value().to_string();
                self.property.domain = self.input_domain.value().to_string();
                self.property.aliases =
                    Property::parse_semi_separated(self.input_aliases.value()).collect();
                let Some(selected) = state.properties.selected_mut() else {
                    error!(
                        "No property selected for editing. State got corrupted. This is a bug, please report it on https://github.com/outroll/vestacp-lite."
                    );
                    return Err(Box::new(EditPropertyError::NoPropertySelected));
                };
                *selected = self.property.clone();
                // Spawn async save operation without blocking
                let props = state.properties.properties().cloned().collect::<Vec<_>>();
                let settings = state.settings.clone();
                let property = self.property.clone();
                state.background_task_tracker.spawn(async move {
                    // Save properties
                    if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await {
                        tracing::error!("Failed to save edited property: {}", e);
                        return;
                    }

                    // Update Belljar config if it exists
                    use vestacp_lite_lib::models::{BelljarConfig, BelljarConfigAccess};
                    if let Ok(config) =
                        BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await
                        && let Err(e) = property.upsert_belljar_config(&config.email).await
                    {
                        tracing::error!("Failed to update Belljar config: {}", e);
                    }
                });
                ModalAction::Close
            }
            (KeyCode::Enter | KeyCode::Down | KeyCode::Tab, _) => {
                self.state.select_next();
                ModalAction::None
            }
            _ => {
                if let Some(input) = self.focused_input_mut() {
                    input.handle_event(event);
                }
                ModalAction::None
            }
        };
        Ok(res)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered().title("Add Property"),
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
            y: area.height / 4,
            width: area.width / 2,
            height: 17,
        }
    }

    fn get_cursor_position(&self, area: Rect) -> Option<Position> {
        self.focused_input().map(|i| Position {
            x: area.x + FIRST_COL_SIZE as u16 + 1 + i.cursor() as u16,
            y: area.y + self.state.selected().unwrap_or_default() as u16,
        })
    }
}
