use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{
    Block, Borders, HighlightSpacing, Paragraph, Row, Table, TableState, Widget, Wrap,
};
use thiserror::Error;
use tracing::error;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::incus::InstanceOperationError;
use crate::models::{Instance, InstanceTemplateError, PersistencyError, Property, Template};
use crate::state::Focus;
use crate::ui::widgets::modal::{FillVariables, Modal, ModalAction, ModalStateAccess, modal_block};
use crate::util::Cursor;

#[derive(Debug, Error)]
pub enum PropertyCreationError {
    #[error("Name cannot be empty")]
    NameCannotBeEmpty,
    #[error("Name can only contains a-zA-Z0-9 and hyphen/dash '-'")]
    NameOnlyAlphanumericAndDash,
    #[error("Template not selected")]
    TemplateIsNone,
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    #[error(transparent)]
    InstanceTemplate(#[from] InstanceTemplateError),
    #[error(
        "Port conflict: Port {port} is already used by property '{property}' in instance '{instance}' (variable '{variable}')"
    )]
    PortConflict {
        port: u16,
        property: String,
        instance: String,
        variable: String,
    },
    #[error(transparent)]
    Persistency(#[from] PersistencyError),
    #[error(transparent)]
    InstanceOperation(#[from] InstanceOperationError),
}

#[derive(Debug, Clone)]
pub(crate) enum PropertyCreationStatus {
    Done(Property),
    FillVariables(FillVariables),
    NeedEmail(Property),
}

#[derive(Debug)]
pub struct CreateProperty {
    pub available_templates: Cursor<Arc<RwLock<Template>>>,
    state: TableState,
    input_name: Input,
    input_domain: Input,
    input_aliases: Input,
    input_custom_params: Input,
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
        }
    }

    fn validate_inputs(&self) -> Result<(), PropertyCreationError> {
        let name = self.input_name.value();
        if name.is_empty() {
            return Err(PropertyCreationError::NameCannotBeEmpty);
        }
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(PropertyCreationError::NameOnlyAlphanumericAndDash);
        }
        Ok(())
    }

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

    /// Which field is currently focused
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

    /// The fields are now completely edited, and the Property instance can begin building.
    fn handle_create_property(&mut self) -> Result<PropertyCreationStatus, PropertyCreationError> {
        if let Err(err) = self.validate_inputs() {
            error!(?err, "Failed to create property due to validation error.");
            return Err(err);
        }

        let Some(template) = self.available_templates.current() else {
            tracing::error!(
                "Failed to place selected template into the building property: template is none."
            );
            return Err(PropertyCreationError::TemplateIsNone);
        };

        // Check if any template defines any variables.
        let mut template_read = template
            .write()
            .expect("Only one thread should run for now");
        let mut property_vars = HashMap::new();
        let mut instances = vec![];
        for instance in &mut template_read.instances {
            let instance_vars = instance.get_vars_blocking()?;
            property_vars.insert(instance.name.as_str(), instance_vars);
            instances.push(Instance::new(
                &instance.name,
                self.input_name.value(),
                instance.clone(),
                [], // no vars set yet
            ));
        }
        let property = Property {
            name: self.input_name.value().to_string(),
            domain: self.input_domain.value().to_string(),
            template: template.clone(),
            aliases: Property::parse_semi_separated(self.input_aliases.value()).collect(),
            custom_params: self.input_custom_params.value().to_string(),
            deployment_key: None,
            instances,
        };
        if property_vars.values().any(|v| !v.is_empty()) {
            // App's focus need to change to FillVariables modal to fill in the variables.
            return Ok(PropertyCreationStatus::FillVariables(FillVariables::new(
                property_vars,
                property,
            )));
        }

        Ok(PropertyCreationStatus::Done(property))
    }
}

const TEMPLATES_ROW: usize = 2;
/// The number of rows that are input fields
const BUTTONS_ROW: usize = 5;
const CREATE_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 0);
const CANCEL_BUTTON_CELL: (usize, usize) = (BUTTONS_ROW, 1);
const FIRST_COL_SIZE: usize = "Custom params:".len();

impl Widget for &mut CreateProperty {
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

        let table = Table::default()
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

        StatefulWidget::render(table, inputs, buf, &mut self.state);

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

#[allow(clippy::cast_possible_truncation)]
impl Modal for CreateProperty {
    #[tracing::instrument(level = tracing::Level::TRACE)]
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
            (KeyCode::Enter, Some(CREATE_BUTTON_CELL)) => {
                let property_status = match self.handle_create_property() {
                    Ok(property) => property,
                    Err(err) => return Err(Box::new(err)),
                };
                
                match property_status {
                    PropertyCreationStatus::FillVariables(fill_variables) => {
                        // There are still variables needing to be filled.
                        // The process will continue in the next modal
                        return Ok(ModalAction::TransitionTo(Focus::Modal(Box::new(
                            fill_variables,
                        ))));
                    }
                    PropertyCreationStatus::NeedEmail(property) => {
                        // Store property for later and show email prompt
                        // For now we'll just skip email and create property anyway
                        // This will be properly implemented when we wire up the email prompt
                        let mut props = state.properties.properties().cloned().collect::<Vec<_>>();
                        let settings = state.settings.clone();
                        let mut property = property;
                        
                        // Spawn async property finalization
                        tokio::spawn(async move {
                            // Check if Belljar config exists to get email
                            use crate::models::{BelljarConfig, BelljarConfigAccess};
                            let email_result = BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await
                                .map(|config| config.email)
                                .or_else(|e| {
                                    if matches!(e, crate::models::BelljarError::IO(ref io_e) if io_e.kind() == std::io::ErrorKind::NotFound) {
                                        // Config doesn't exist - we need email from user
                                        // For now, skip Belljar config creation
                                        tracing::warn!("Belljar config not found, skipping Belljar integration");
                                        Err(e)
                                    } else {
                                        Err(e)
                                    }
                                });
                            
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
                            
                            // Update Belljar config if we have email
                            if let Ok(email) = email_result {
                                if let Err(e) = property.upsert_belljar_config(&email).await {
                                    tracing::error!(?e, "Failed to update Belljar config");
                                }
                            }
                            
                            tracing::info!("Property '{}' created successfully", property.name);
                        });
                        
                        ModalAction::Close
                    }
                    PropertyCreationStatus::Done(property) => {
                        // No variables to fill, directly finalize
                        let mut props = state.properties.properties().cloned().collect::<Vec<_>>();
                        let settings = state.settings.clone();
                        let mut property = property;
                        
                        // Spawn async property finalization
                        tokio::spawn(async move {
                            // Check if Belljar config exists to get email
                            use crate::models::{BelljarConfig, BelljarConfigAccess};
                            let email_result = BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await
                                .map(|config| config.email)
                                .or_else(|e| {
                                    if matches!(e, crate::models::BelljarError::IO(ref io_e) if io_e.kind() == std::io::ErrorKind::NotFound) {
                                        // Config doesn't exist - we need email from user
                                        // For now, skip Belljar config creation
                                        tracing::warn!("Belljar config not found, skipping Belljar integration");
                                        Err(e)
                                    } else {
                                        Err(e)
                                    }
                                });
                            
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
                            
                            // Update Belljar config if we have email
                            if let Ok(email) = email_result {
                                if let Err(e) = property.upsert_belljar_config(&email).await {
                                    tracing::error!(?e, "Failed to update Belljar config");
                                }
                            }
                            
                            tracing::info!("Property '{}' created successfully", property.name);
                        });
                        
                        ModalAction::Close
                    }
                }
            }
            (KeyCode::Up | KeyCode::BackTab, Some(CANCEL_BUTTON_CELL)) => {
                self.state.select_previous_column();
                ModalAction::None
            }
            (KeyCode::Up | KeyCode::BackTab, _) => {
                self.state.select_previous();
                ModalAction::None
            }
            (KeyCode::Down | KeyCode::Tab, Some(CREATE_BUTTON_CELL)) => {
                self.state.select_next_column();
                ModalAction::None
            }
            (KeyCode::Right, Some((TEMPLATES_ROW, _))) => {
                self.available_templates.move_next();
                ModalAction::None
            }
            (KeyCode::Left, Some((TEMPLATES_ROW, _))) => {
                self.available_templates.move_previous();
                ModalAction::None
            }
            (KeyCode::Right, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CANCEL_BUTTON_CELL));
                ModalAction::None
            }
            (KeyCode::Left, Some((BUTTONS_ROW, _))) => {
                self.state.select_cell(Some(CREATE_BUTTON_CELL));
                ModalAction::None
            }
            (KeyCode::Esc, _)
            | (KeyCode::Enter | KeyCode::Char(' '), Some(CANCEL_BUTTON_CELL))
            | (KeyCode::Char('q' | 'Q'), Some((BUTTONS_ROW.., _)) | None) => ModalAction::Close,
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
