use std::fmt;
use std::str::FromStr as _;

use async_trait::async_trait;
use chrono::Utc;
use crossterm::event::{Event, KeyCode, KeyEvent};
use itertools::Itertools;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs};
use tracing::{debug, error};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use vestacp_lite_lib::models::{Property, SaveFile};
use vestacp_lite_lib::scheduler::InstanceSchedule;
use vestacp_lite_lib::scheduler::schedule::Schedule;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess};

/// Modal for creating and managing snapshot schedules
pub(crate) struct SchedulerModal {
    // Tab management
    current_tab: SchedulerTab,

    // Create schedule form state
    form_state: CreateScheduleForm,

    // Schedule list state
    schedules: Vec<InstanceSchedule>,
    schedule_list_state: ListState,

    // General state
    property_domain: String,
    instance_id: String,
    error_message: Option<String>,
}

#[derive(Debug, PartialEq)]
enum SchedulerTab {
    CreateSchedule,
    ManageSchedules,
}

#[derive(Debug)]
struct CreateScheduleForm {
    // Form fields
    schedule_name: Input,
    period_selection: ListState,
    custom_cron: Input,
    custom_expire_days: Input,

    // Form navigation
    focused_field: CreateFormField,
}

#[derive(Debug, PartialEq)]
enum CreateFormField {
    Name,
    Period,
    CustomCron,
    CustomExpire,
}

impl SchedulerModal {
    /// Create a new scheduler modal for the given property and container
    pub(crate) fn new(property: &Property, instance_name: String) -> Self {
        let schedules: Vec<InstanceSchedule> = property
            .instances
            .iter()
            .flat_map(|i| i.schedules.iter())
            .filter(|s| s.instance_name == instance_name)
            .sorted_by_key(|s| s.created_at)
            .cloned()
            .collect();

        let mut form_state = CreateScheduleForm {
            schedule_name: Input::default(),
            period_selection: ListState::default(),
            custom_cron: Input::default(),
            custom_expire_days: Input::default().with_value("7".to_string()),
            focused_field: CreateFormField::Name,
        };
        form_state.period_selection.select(Some(0));

        Self {
            current_tab: SchedulerTab::CreateSchedule,
            form_state,
            schedules,
            schedule_list_state: ListState::default(),
            property_domain: property.domain.clone(),
            instance_id: instance_name,
            error_message: None,
        }
    }

    /// Get the list of predefined schedule periods, and the custom option last
    fn get_predefined_periods() -> [Schedule; 4] {
        [
            Schedule::monthly(),
            Schedule::weekly(),
            Schedule::daily(),
            Schedule::custom(
                cron::Schedule::from_str("7 11 0 2 * * *")
                    .expect("Hardcoded schedule cron failed to parse"),
                7,
            ),
        ]
    }

    /// Handle events specific to the create schedule tab
    fn handle_create_schedule_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => match self.form_state.focused_field {
                CreateFormField::Period => {
                    let current = self.form_state.period_selection.selected().unwrap_or(0);
                    let periods = Self::get_predefined_periods();
                    let new_index = if current == 0 {
                        periods.len() - 1
                    } else {
                        current - 1
                    };
                    self.form_state.period_selection.select(Some(new_index));
                }
                CreateFormField::Name => {
                    self.form_state.focused_field = CreateFormField::CustomExpire;
                }
                CreateFormField::CustomCron => {
                    self.form_state.focused_field = CreateFormField::Period;
                }
                CreateFormField::CustomExpire => {
                    self.form_state.focused_field = CreateFormField::CustomCron;
                }
            },
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                match self.form_state.focused_field {
                    CreateFormField::Name => {
                        self.form_state.focused_field = CreateFormField::Period;
                    }
                    CreateFormField::Period => {
                        // Navigate within period list
                        let current = self.form_state.period_selection.selected().unwrap_or(0);
                        let periods = Self::get_predefined_periods();
                        let new_index = if current >= periods.len() - 1 {
                            0
                        } else {
                            current + 1
                        };
                        self.form_state.period_selection.select(Some(new_index));

                        // If navigating away from period selection with Down, go to custom fields if custom is selected
                        if self.form_state.period_selection.selected() == Some(3) {
                            self.form_state.focused_field = CreateFormField::CustomCron;
                        }
                    }
                    CreateFormField::CustomCron => {
                        self.form_state.focused_field = CreateFormField::CustomExpire;
                    }
                    CreateFormField::CustomExpire => {
                        self.form_state.focused_field = CreateFormField::Name;
                    }
                }
            }
            _ => {
                // Handle text input for focused fields
                match self.form_state.focused_field {
                    CreateFormField::Name => {
                        self.form_state.schedule_name.handle_event(event);
                    }
                    CreateFormField::CustomCron => {
                        if self.form_state.period_selection.selected() == Some(3) {
                            self.form_state.custom_cron.handle_event(event);
                        }
                    }
                    CreateFormField::CustomExpire => {
                        if self.form_state.period_selection.selected() == Some(3) {
                            self.form_state.custom_expire_days.handle_event(event);
                        }
                    }
                    CreateFormField::Period => {
                        // Period selection doesn't handle text input
                    }
                }
            }
        }
    }

    /// Handle events specific to the manage schedules tab
    fn handle_manage_schedules_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                if !self.schedules.is_empty() {
                    let current = self.schedule_list_state.selected().unwrap_or(0);
                    let new_index = if current == 0 {
                        self.schedules.len() - 1
                    } else {
                        current - 1
                    };
                    self.schedule_list_state.select(Some(new_index));
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                if !self.schedules.is_empty() {
                    let current = self.schedule_list_state.selected().unwrap_or(0);
                    let new_index = if current >= self.schedules.len() - 1 {
                        0
                    } else {
                        current + 1
                    };
                    self.schedule_list_state.select(Some(new_index));
                }
            }
            _ => {}
        }
    }

    /// Create a new schedule from the form data
    async fn create_schedule<'a, 'b>(
        &mut self,
        state: &'a mut ModalStateAccess<'b>,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        let name = self.form_state.schedule_name.value().trim();
        if name.is_empty() {
            self.error_message = Some("Schedule name cannot be empty".to_string());
            return Ok(ModalAction::None);
        }

        // Get the selected period
        let Some(selected_idx) = self.form_state.period_selection.selected() else {
            self.error_message = Some("No schedule period selected".to_string());
            return Ok(ModalAction::None);
        };
        let periods = Self::get_predefined_periods();
        let period = match periods.get(selected_idx) {
            Some(Schedule {
                is_custom: true, ..
            }) => {
                debug!("Creating schedule with custom period");
                // Custom period
                let cron = self.form_state.custom_cron.value().trim();
                let expire_days_str = self.form_state.custom_expire_days.value().trim();

                if cron.is_empty() {
                    self.error_message = Some("Custom cron expression cannot be empty".to_string());
                    return Ok(ModalAction::None);
                }

                // Validate cron expression
                let cron = match cron::Schedule::from_str(cron) {
                    Err(validation_error) => {
                        self.error_message =
                            Some(format!("Invalid cron expression: {validation_error}"));
                        return Ok(ModalAction::None);
                    }
                    Ok(cron) => cron,
                };

                let expire_days: u64 = expire_days_str.parse().map_err(|_| {
                    let error_msg = format!(
                        "Invalid expire days value: '{expire_days_str}'. Must be a positive integer."
                    );
                    self.error_message = Some(error_msg.clone());
                    Box::new(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        error_msg,
                    )) as Box<dyn std::error::Error + Send>
                })?;

                Schedule::custom(cron, expire_days)
            }
            Some(
                period @ Schedule {
                    is_custom: false, ..
                },
            ) => {
                debug!("Creating schedule with predefined period");
                period.clone()
            }
            None => {
                debug!("Selected index {selected_idx} is out of bounds for periods");
                self.error_message = Some("Invalid period selection".to_string());
                return Ok(ModalAction::None);
            }
        };

        let schedule = InstanceSchedule::new(
            name.to_string(),
            &self.property_domain,
            self.instance_id.clone(),
            period,
            vestacp_lite_lib::models::BackupDestination::LocalSnapshot, // Default to local snapshots for now
        );

        if let Some(property) = state.properties.selected_mut()
            && let Some(instance) = property
                .instances
                .iter_mut()
                .find(|i| i.name == self.instance_id)
        {
            instance.schedules.insert(schedule);
        }

        // Save properties asynchronously without blocking
        let props = state.properties.properties().cloned().collect::<Vec<_>>();
        let settings = state.settings.clone();
        state.background_task_tracker.spawn(async move {
            if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await {
                error!("Failed to save property after scheduler update: {}", e);
            }
        });

        self.clear_form();

        // Switch to manage tab to show the new schedule
        self.current_tab = SchedulerTab::ManageSchedules;

        Ok(ModalAction::None)
    }

    fn clear_form(&mut self) {
        // Clear form
        self.form_state.schedule_name = Input::default();
        self.form_state.custom_cron = Input::default();
        self.form_state.custom_expire_days = Input::default().with_value("7".to_string());
        self.form_state.period_selection.select(Some(0));
        self.form_state.focused_field = CreateFormField::Name;
    }

    /// Toggle the enabled state of the selected schedule
    fn toggle_schedule(&mut self, modal_state: &mut ModalStateAccess) -> ModalAction {
        if let Some(selected_idx) = self.schedule_list_state.selected()
            && let Some(schedule) = self.schedules.get_mut(selected_idx)
        {
            schedule.enabled = !schedule.enabled;
            if let Some(property) = modal_state.properties.selected_mut()
                && let Some(instance) = property
                    .instances
                    .iter_mut()
                    .find(|i| i.name == self.instance_id)
            {
                instance.schedules.replace(schedule.clone());
                // Spawn async save operation without blocking
                let properties: Vec<_> = modal_state.properties.properties().cloned().collect();
                let settings = modal_state.settings.clone();
                modal_state.background_task_tracker.spawn(async move {
                    if let Err(err) = Property::save_properties(properties.iter(), &settings).await
                    {
                        eprintln!("Failed to save properties: {err}");
                    }
                });
            }
        }

        ModalAction::None
    }

    /// Delete the selected schedule
    fn delete_schedule(
        &mut self,
        modal_state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        if let Some(selected_idx) = self.schedule_list_state.selected()
            && let Some(schedule) = self.schedules.get(selected_idx)
        {
            if let Some(property) = modal_state.properties.selected_mut()
                && let Some(instance) = property
                    .instances
                    .iter_mut()
                    .find(|i| i.name == self.instance_id)
            {
                instance.schedules.remove(schedule);
                // Spawn async save operation without blocking
                let properties: Vec<_> = modal_state.properties.properties().cloned().collect();
                let settings = modal_state.settings.clone();
                modal_state.background_task_tracker.spawn(async move {
                    if let Err(err) = Property::save_properties(properties.iter(), &settings).await
                    {
                        eprintln!("Failed to save properties: {err}");
                    }
                });
            }

            // Adjust selection
            if self.schedules.is_empty() {
                self.schedule_list_state.select(None);
            } else if selected_idx >= self.schedules.len() {
                self.schedule_list_state
                    .select(Some(self.schedules.len() - 1));
            }
        }

        Ok(ModalAction::None)
    }

    /// Refresh schedules from the save file to reflect external changes
    async fn refresh_schedules_from_file(&mut self) {
        match SaveFile::load().await {
            Ok(save_file) => {
                // Find the property matching our domain
                if let Some(property) = save_file
                    .properties
                    .iter()
                    .find(|p| p.domain == self.property_domain)
                {
                    // Find the instance matching our instance_id
                    if let Some(instance) = property
                        .instances
                        .iter()
                        .find(|i| i.name == self.instance_id)
                    {
                        // Extract and sort schedules
                        let fresh_schedules: Vec<InstanceSchedule> = instance
                            .schedules
                            .iter()
                            .sorted_by_key(|s| s.created_at)
                            .cloned()
                            .collect();

                        // Preserve selection intelligently
                        let old_count = self.schedules.len();
                        let new_count = fresh_schedules.len();

                        if let Some(selected_idx) = self.schedule_list_state.selected() {
                            if new_count == 0 {
                                // No schedules left, deselect
                                self.schedule_list_state.select(None);
                            } else if selected_idx >= new_count {
                                // Selection out of bounds, select last item
                                self.schedule_list_state.select(Some(new_count - 1));
                            }
                            // Otherwise keep the same index
                        } else if new_count > 0 && old_count == 0 {
                            // New schedules appeared, select first one
                            self.schedule_list_state.select(Some(0));
                        }

                        self.schedules = fresh_schedules;
                        debug!(
                            "Refreshed schedules from file: {} schedules found",
                            self.schedules.len()
                        );
                    } else {
                        error!(
                            "Instance '{}' not found in property '{}' during schedule refresh",
                            self.instance_id, self.property_domain
                        );
                    }
                } else {
                    error!(
                        "Property '{}' not found in save file during schedule refresh",
                        self.property_domain
                    );
                }
            }
            Err(e) => {
                error!("Failed to refresh schedules from file: {}", e);
                // Keep existing schedules on error - don't disrupt the user experience
            }
        }
    }

    /// Render the tab selector
    fn render_tabs(&self, area: Rect, buf: &mut Buffer) {
        let title = format!("Schedule Snapshots - {}", self.instance_id);
        let tabs = Tabs::new(vec!["Create Schedule", "Manage Schedules"])
            .block(Block::default().borders(Borders::ALL).title(title))
            .select(match self.current_tab {
                SchedulerTab::CreateSchedule => 0,
                SchedulerTab::ManageSchedules => 1,
            })
            .style(Style::default().white())
            .highlight_style(Style::default().yellow().bold());

        tabs.render(area, buf);
    }

    /// Render the create schedule form
    fn render_create_schedule(&mut self, area: Rect, buf: &mut Buffer) {
        // Determine if custom options are being shown
        let show_custom = self.form_state.period_selection.selected() == Some(3);

        // Calculate layout areas
        let (form_area, help_area) = Self::calculate_schedule_layout(area, show_custom);
        let areas = Self::split_form_areas(form_area, show_custom);

        // Render form components
        self.render_schedule_name_input(areas[0], buf);
        self.render_period_selection(areas[1], buf);

        if show_custom && areas.len() > 2 {
            self.render_custom_options(areas[2], buf);
        }

        // Render help text
        self.render_schedule_help_text(help_area, show_custom, buf);
    }

    fn calculate_schedule_layout(area: Rect, show_custom: bool) -> (Rect, Rect) {
        let form_height = if show_custom {
            3 + 8 + 6 // name + period + custom = 17 lines
        } else {
            3 + 8 // name + period = 11 lines
        };

        let [form_area, help_area] = Layout::vertical([
            Constraint::Length(form_height),
            Constraint::Length(3), // help area
        ])
        .areas(area);

        (form_area, help_area)
    }

    fn split_form_areas(form_area: Rect, show_custom: bool) -> Vec<Rect> {
        let constraints = if show_custom {
            vec![
                Constraint::Length(3), // name
                Constraint::Length(8), // period selection
                Constraint::Length(6), // custom options
            ]
        } else {
            vec![
                Constraint::Length(3), // name
                Constraint::Length(8), // period selection
            ]
        };

        Layout::vertical(constraints).split(form_area).to_vec()
    }

    fn render_schedule_name_input(&self, area: Rect, buf: &mut Buffer) {
        let name_block = Block::default()
            .borders(Borders::ALL)
            .title("Schedule Name")
            .border_style(
                if matches!(self.form_state.focused_field, CreateFormField::Name) {
                    Style::default().yellow()
                } else {
                    Style::default()
                },
            );
        Clear.render(area, buf);
        name_block.render(area, buf);

        let inner = area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        Paragraph::new(self.form_state.schedule_name.value()).render(inner, buf);
    }

    fn render_period_selection(&mut self, area: Rect, buf: &mut Buffer) {
        let periods = Self::get_predefined_periods();
        let items: Vec<ListItem> = periods
            .iter()
            .map(|period| ListItem::new(&*period.description))
            .collect();

        let list_block = Block::default()
            .borders(Borders::ALL)
            .title("Schedule Period")
            .border_style(
                if matches!(self.form_state.focused_field, CreateFormField::Period) {
                    Style::default().yellow()
                } else {
                    Style::default()
                },
            );

        let list = List::new(items)
            .block(list_block)
            .highlight_style(Style::default().black().on_yellow().bold())
            .highlight_symbol("> ");

        Clear.render(area, buf);

        StatefulWidget::render(list, area, buf, &mut self.form_state.period_selection);
    }

    fn render_custom_options(&self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let [cron_area, expire_area] =
            Layout::vertical([Constraint::Length(3), Constraint::Length(3)]).areas(area);

        // Custom cron expression
        let cron_block = Block::default()
            .borders(Borders::ALL)
            .title("Cron Expression (sec min hour day month weekday year)")
            .border_style(
                if matches!(self.form_state.focused_field, CreateFormField::CustomCron) {
                    Style::default().yellow()
                } else {
                    Style::default()
                },
            );
        cron_block.render(cron_area, buf);

        let inner = cron_area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        Paragraph::new(self.form_state.custom_cron.value()).render(inner, buf);

        // Custom expire days
        let expire_block = Block::default()
            .borders(Borders::ALL)
            .title("Expire After (days)")
            .border_style(
                if matches!(self.form_state.focused_field, CreateFormField::CustomExpire) {
                    Style::default().yellow()
                } else {
                    Style::default()
                },
            );
        expire_block.render(expire_area, buf);

        let inner = expire_area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });
        Paragraph::new(self.form_state.custom_expire_days.value()).render(inner, buf);
    }

    fn render_schedule_help_text(&self, area: Rect, show_custom: bool, buf: &mut Buffer) {
        let help_text = if show_custom
            && matches!(self.form_state.focused_field, CreateFormField::CustomCron)
        {
            "[Tab] Switch tabs  [↑↓] Navigate  [Enter] Create  [Esc] Cancel\nCron format: second minute hour day month weekday year (e.g., '0 0 2 * * FRI *' = fridays at 2AM)"
        } else {
            "[Tab] Switch tabs  [↑↓] Navigate  [Enter] Create  [Esc] Cancel"
        };

        Paragraph::new(help_text).centered().render(area, buf);
    }

    /// Render the manage schedules list
    fn render_manage_schedules(&mut self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        // Calculate space needed based on content
        let content_height = if self.schedules.is_empty() {
            5 // Space for empty message (a few lines)
        } else {
            // Space for list: header (3) + items + some padding
            let items_height = self.schedules.len().min(10); // Cap at 10 visible items
            3 + items_height.max(3) // At least 3 lines for the list, max based on items
        };

        let [list_area, help_area] = Layout::vertical([
            Constraint::Length(u16::try_from(content_height).unwrap_or(10)),
            Constraint::Length(3),
        ])
        .areas(area);

        if self.schedules.is_empty() {
            Paragraph::new("No schedules configured for this property.\nSwitch to 'Create Schedule' tab to add one.")
                .style(Style::default().fg(Color::Gray))
                .centered()
                .render(list_area, buf);
        } else {
            let items: Vec<ListItem> = self
                .schedules
                .iter()
                .map(|schedule| {
                    let status = if schedule.enabled {
                        "✓ Enabled"
                    } else {
                        "✗ Disabled"
                    };
                    let next_run_text =
                        if let Some(next_run) = schedule.next_upcoming_time(&Utc::now()) {
                            next_run.format("%Y-%m-%d %H:%M:%S").to_string()
                        } else {
                            "Invalid cron".to_string()
                        };
                    ListItem::new(format!(
                        "{} - {} - {} (Next run: {})",
                        schedule.name, schedule.schedule.description, status, next_run_text
                    ))
                })
                .collect();

            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title("Configured Schedules"),
                )
                .highlight_style(Style::default().black().on_yellow().bold())
                .highlight_symbol("> ");

            StatefulWidget::render(list, list_area, buf, &mut self.schedule_list_state);
        }

        // Help text
        let help = if self.schedules.is_empty() {
            vec!["[Tab] Switch tabs  [Esc] Cancel"]
        } else {
            vec!["[Tab] Switch tabs  [↑↓] Navigate  [Space] Toggle  [Del] Delete  [Esc] Cancel"]
        };

        Paragraph::new(help.join("  "))
            .centered()
            .render(help_area, buf);
    }
}

#[async_trait]
impl Modal for SchedulerModal {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        // Clear error message on any new input
        if matches!(event, Event::Key(_)) {
            self.error_message = None;
        }

        // Refresh schedules from file when viewing the Manage Schedules tab
        if self.current_tab == SchedulerTab::ManageSchedules {
            self.refresh_schedules_from_file().await;
        }

        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => {
                return Ok(ModalAction::Close);
            }
            Event::Key(KeyEvent {
                code: KeyCode::Tab, ..
            }) => {
                self.current_tab = match self.current_tab {
                    SchedulerTab::CreateSchedule => SchedulerTab::ManageSchedules,
                    SchedulerTab::ManageSchedules => SchedulerTab::CreateSchedule,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => match self.current_tab {
                SchedulerTab::CreateSchedule => {
                    return self.create_schedule(state).await;
                }
                SchedulerTab::ManageSchedules => {
                    return Ok(self.toggle_schedule(state));
                }
            },
            Event::Key(KeyEvent {
                code: KeyCode::Char(' '),
                ..
            }) => match self.current_tab {
                SchedulerTab::ManageSchedules => return Ok(self.toggle_schedule(state)),
                SchedulerTab::CreateSchedule => {
                    self.handle_create_schedule_events(event);
                }
            },
            Event::Key(KeyEvent {
                code: KeyCode::Delete,
                ..
            }) => {
                if self.current_tab == SchedulerTab::ManageSchedules {
                    return self.delete_schedule(state);
                }
            }
            _ => {
                // Handle tab-specific events
                match self.current_tab {
                    SchedulerTab::CreateSchedule => {
                        self.handle_create_schedule_events(event);
                    }
                    SchedulerTab::ManageSchedules => {
                        self.handle_manage_schedules_events(event);
                    }
                }
            }
        }

        Ok(ModalAction::None)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());

        let [tabs_area, content_area, error_area] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Fill(1),
            Constraint::Length(if self.error_message.is_some() { 3 } else { 0 }),
        ])
        .areas(area);

        f.render_widget(Clear, tabs_area);
        // Content and error area will be cleared dynamically

        // Render tabs
        self.render_tabs(tabs_area, f.buffer_mut());

        // Render tab content
        match self.current_tab {
            SchedulerTab::CreateSchedule => {
                self.render_create_schedule(content_area, f.buffer_mut());
            }
            SchedulerTab::ManageSchedules => {
                self.render_manage_schedules(content_area, f.buffer_mut());
            }
        }

        // Show error message if any
        if let Some(error) = &self.error_message {
            Clear.render(error_area, f.buffer_mut());
            Paragraph::new(error.as_str())
                .style(Style::default().fg(Color::Red))
                .block(Block::default().borders(Borders::ALL).title("Error"))
                .render(error_area, f.buffer_mut());
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        let popup_layout = Layout::vertical([
            Constraint::Percentage(5),
            Constraint::Percentage(90),
            Constraint::Percentage(5),
        ]);
        let vertical = popup_layout.split(area);

        let popup_layout = Layout::horizontal([
            Constraint::Percentage(5),
            Constraint::Percentage(90),
            Constraint::Percentage(5),
        ]);
        let horizontal = popup_layout.split(vertical[1]);

        horizontal[1]
    }
}

// Custom Debug implementation to avoid issues with the scheduler manager
impl fmt::Debug for SchedulerModal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SchedulerModal")
            .field("current_tab", &self.current_tab)
            .field("property_domain", &self.property_domain)
            .field("schedules", &self.schedules)
            .field("error_message", &self.error_message)
            .finish_non_exhaustive()
    }
}
