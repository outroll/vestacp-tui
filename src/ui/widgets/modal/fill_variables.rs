use std::collections::HashMap;
use std::iter::once;

use crossterm::event::{Event, KeyCode, KeyEvent};
use itertools::Itertools as _;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Block, Row, Table, TableState};
use tracing::error;
use tui_input::{Input, backend::crossterm::EventHandler as _};

use crate::incus::clean_identifier;
use crate::models::Instance;
use crate::state::Focus;
use crate::{
    models::Property,
    ui::widgets::modal::{BelljarConfigPrompt, Modal, ModalAction, ModalStateAccess, modal_block},
    util::Cursor,
};

#[derive(Debug, Clone)]
pub struct FillVariables {
    property: Property,
    inputs: Cursor<(String, Cursor<(String, Input)>)>,
    state: TableState,
}

impl FillVariables {
    pub fn new<T, U, InstanceName, VarName, VarValue>(
        vars_with_defaults: T,
        property: Property,
    ) -> Self
    where
        T: IntoIterator<Item = (InstanceName, U)>,
        U: IntoIterator<Item = (VarName, Option<VarValue>)>,
        InstanceName: Into<String>,
        VarName: Into<String>,
        VarValue: Into<String>,
    {
        let inputs = vars_with_defaults
            .into_iter()
            .map(|(instance_name, vars)| {
                (
                    instance_name.into(),
                    Cursor::new(
                        vars.into_iter()
                            .map(|(var_name, var_value)| {
                                (
                                    var_name.into(),
                                    Input::new(var_value.map(Into::into).unwrap_or_default()),
                                )
                            })
                            .sorted_by(|(a, _), (b, _)| a.cmp(b)),
                    ),
                )
            })
            .sorted_by(|(a, _), (b, _)| a.cmp(b));
        let mut state = TableState::default();
        state.select_first();
        state.select_last_column();
        Self {
            inputs: Cursor::new(inputs),
            property,
            state,
        }
    }

    fn inputs_flat_mut(&mut self) -> impl Iterator<Item = &mut Input> {
        self.inputs
            .items_mut()
            .iter_mut()
            .flat_map(|(_, instance)| instance.items_mut().iter_mut().map(|(_, input)| input))
    }

    fn inputs_flat(&self) -> impl Iterator<Item = &Input> {
        self.inputs
            .items()
            .iter()
            .flat_map(|(_, instance)| instance.items().iter().map(|(_, input)| input))
    }

    /// Which field is currently focused
    pub fn focused_input_mut(&mut self) -> Option<&mut Input> {
        self.state
            .selected()
            .and_then(|selection_idx| self.inputs_flat_mut().nth(selection_idx))
    }

    /// Which field is currently focused
    pub fn focused_input(&self) -> Option<&Input> {
        self.state
            .selected()
            .and_then(|selection_idx| self.inputs_flat().nth(selection_idx))
    }

    fn table(&self) -> impl Iterator<Item = (&String, &String, &Input)> {
        self.inputs
            .items()
            .iter()
            .flat_map(|(c1, i)| i.items().iter().map(move |(c2, c3)| (c1, c2, c3)))
    }

    fn first_col_width(&self) -> usize {
        self.table()
            .map(|(col, _, _)| col.len())
            .max()
            .unwrap_or_default()
    }

    fn second_col_width(&self) -> usize {
        self.table()
            .map(|(_, col, _)| col.len())
            .max()
            .unwrap_or_default()
    }

    fn buttons_row(&self) -> usize {
        self.table().count()
    }

    fn create_button_cell(&self) -> (usize, usize) {
        (self.buttons_row(), 0)
    }

    fn cancel_button_cell(&self) -> (usize, usize) {
        (self.buttons_row(), 1)
    }
}

#[allow(clippy::cast_possible_truncation)]
impl Widget for &mut FillVariables {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let in_buttons_row = self
            .state
            .selected()
            .is_some_and(|s| s == self.buttons_row());
        let highlight_style = Style::default().bg(Color::Yellow).bold();
        let table = Table::default()
            .rows(
                self.inputs
                    .items()
                    .iter()
                    .flat_map(|(instance_name, vars)| {
                        vars.items().iter().map(|(var_name, var_value)| {
                            Row::new([
                                Line::raw(&**instance_name).centered(),
                                Line::raw(var_name).right_aligned(),
                                Line::raw(var_value.value()),
                            ])
                        })
                    })
                    .chain(once(Row::new([
                        "[Create]".to_span().magenta(),
                        "[Cancel]".to_span().magenta(),
                    ]))),
            )
            .widths([
                Constraint::Length(self.first_col_width() as u16),
                Constraint::Length(self.second_col_width() as u16),
                Constraint::Min(10),
            ])
            .row_highlight_style(if in_buttons_row {
                Style::default()
            } else {
                highlight_style
            })
            .cell_highlight_style(if in_buttons_row {
                highlight_style
            } else {
                Style::default().reset()
            });

        StatefulWidget::render(table, area, buf, &mut self.state);
    }
}

#[allow(clippy::cast_possible_truncation)]
impl Modal for FillVariables {
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error>> {
        let Event::Key(KeyEvent { code, .. }) = event else {
            // We only handle navigation with a keycode
            // Other codes will only be sent to the input
            if let Some(input) = self.focused_input_mut() {
                input.handle_event(event);
            }
            return Ok(ModalAction::None);
        };
        let res = match (code, self.state.selected_cell()) {
            (KeyCode::Enter | KeyCode::Char(' '), Some(cell))
                if cell == self.create_button_cell() =>
            {
                // All variables are treated as filled
                // TODO ask for confirmation if one of the fields is empty.
                // For now, empty string is assumed for these cases.

                let mut vars = HashMap::new();
                for (instance_name, instance_vars) in self.inputs.items() {
                    let mut instance_map = HashMap::new();
                    for (var_name, var_value) in instance_vars.items() {
                        instance_map.insert(var_name.to_string(), var_value.value().to_string());
                    }
                    vars.insert(
                        Instance::format_instance_name(instance_name, &self.property.name),
                        instance_map,
                    );
                }

                for instance in &mut self.property.instances {
                    if let Some(instance_vars) = vars.get_mut(&instance.name) {
                        instance.variables.extend(instance_vars.drain());
                    }
                }

                error!(?self.property.instances);

                // Check if Belljar config exists
                use crate::models::BelljarConfig;
                let needs_email = !self.property.domain.is_empty() 
                    && !std::path::Path::new(BelljarConfig::CONFIG_PATH).exists();
                
                if needs_email {
                    // Need to prompt for Belljar config
                    let property_for_prompt = self.property.clone();
                    
                    // Spawn async property creation
                    let mut props = state.properties.properties().cloned().collect::<Vec<_>>();
                    let settings = state.settings.clone();
                    let property = self.property.clone();
                    
                    tokio::spawn(async move {
                        let mut property = property;
                        
                        // Create instances
                        if let Err(e) = property.create_instances().await {
                            tracing::error!(?e, "Failed to create instances for property");
                            return;
                        }
                        
                        // Add to list and save
                        props.push(property.clone());
                        if let Err(e) = crate::models::Property::save_properties(&props, &settings).await {
                            tracing::error!(?e, "Failed to save properties");
                            return;
                        }
                        
                        tracing::info!("Property '{}' created successfully", property.name);
                    });
                    
                    // Transition to Belljar config prompt
                    return Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                        BelljarConfigPrompt::new(property_for_prompt)
                    ))));
                } else {
                    // No email needed, proceed normally
                    let mut props = state.properties.properties().cloned().collect::<Vec<_>>();
                    let settings = state.settings.clone();
                    let property = self.property.clone();
                    
                    tokio::spawn(async move {
                        use crate::models::{BelljarConfig, BelljarConfigAccess};
                        let mut property = property;
                        
                        // Create instances
                        if let Err(e) = property.create_instances().await {
                            tracing::error!(?e, "Failed to create instances for property");
                            return;
                        }
                        
                        // Add to list and save
                        props.push(property.clone());
                        if let Err(e) = crate::models::Property::save_properties(&props, &settings).await {
                            tracing::error!(?e, "Failed to save properties");
                            return;
                        }
                        
                        // Update Belljar config if it exists and property has a domain
                        if !property.domain.is_empty() {
                            if let Ok(config) = BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await {
                                if let Err(e) = property.upsert_belljar_config(&config.email).await {
                                    tracing::error!(?e, "Failed to update Belljar config");
                                }
                            }
                        }
                        
                        tracing::info!("Property '{}' created successfully", property.name);
                    });
                    
                    ModalAction::Close
                }
            }
            (KeyCode::Up | KeyCode::BackTab, Some(cell)) if cell == self.cancel_button_cell() => {
                self.state.select_previous_column();
                ModalAction::None
            }
            (KeyCode::Up | KeyCode::BackTab, Some(cell)) if cell == self.create_button_cell() => {
                self.state.select_last_column();
                self.state.select_previous();
                ModalAction::None
            }
            (KeyCode::Down | KeyCode::Tab, Some(cell))
                if cell.0 + 1 == self.create_button_cell().0 =>
            {
                self.state.select_cell(Some(self.create_button_cell()));
                ModalAction::None
            }
            (KeyCode::Down | KeyCode::Tab, Some(cell)) if cell == self.cancel_button_cell() => {
                ModalAction::None
            }
            (KeyCode::Up | KeyCode::BackTab, _) => {
                self.state.select_previous();
                ModalAction::None
            }
            (KeyCode::Down | KeyCode::Tab, Some(cell)) if cell == self.create_button_cell() => {
                self.state.select_next_column();
                ModalAction::None
            }
            (KeyCode::Right, Some((row, _))) if row == self.buttons_row() => {
                self.state.select_cell(Some(self.cancel_button_cell()));
                ModalAction::None
            }
            (KeyCode::Left, Some((row, _))) if row == self.buttons_row() => {
                self.state.select_cell(Some(self.create_button_cell()));
                ModalAction::None
            }
            (KeyCode::Esc, _) | (KeyCode::Char('q' | 'Q'), None) => ModalAction::Close,
            (KeyCode::Enter | KeyCode::Char(' '), Some(cell))
                if cell == self.cancel_button_cell() =>
            {
                ModalAction::Close
            }
            (KeyCode::Char('q' | 'Q'), Some((row, _))) if row == self.buttons_row() => {
                ModalAction::Close
            }
            (KeyCode::Enter | KeyCode::Down | KeyCode::Tab, _) => {
                self.state.select_next();
                ModalAction::None
            }
            _ => {
                // All navigation is done, any remaining match is sent to the input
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
            Block::bordered().title(format!(
                "Variables for {prop}-{cont}",
                prop = clean_identifier(&self.property.name),
                cont = clean_identifier(
                    &self
                        .property
                        .template
                        .read()
                        .expect("There should only be one thread running")
                        .name
                )
            )),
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
        if let Some(selected_row) = self.state.selected()
            && selected_row != self.buttons_row()
        {
            self.focused_input().map(|input| Position {
                x: area.x
                    + self.first_col_width() as u16
                    + 1
                    + self.second_col_width() as u16
                    + 1
                    + input.cursor() as u16, // Use `input` instead of `i`
                y: area.y + selected_row as u16,
            })
        } else {
            None
        }
    }
}
