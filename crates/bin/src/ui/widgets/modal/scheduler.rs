//! Redesigned scheduler modal with list/edit view architecture.

#![allow(clippy::unused_async)]

use std::str::FromStr as _;

use async_trait::async_trait;
use chrono::Utc;
use crossterm::event::{Event, KeyCode, KeyEvent};
use itertools::Itertools;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use tracing::error;
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use vestacp_lite_lib::models::{BackupDestination, Property};
use vestacp_lite_lib::scheduler::InstanceSchedule;
use vestacp_lite_lib::scheduler::schedule::Schedule;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess};

/// Redesigned scheduler modal with cleaner list/edit views.
pub(crate) struct SchedulerModal {
    /// Current view mode
    view: SchedulerView,
    /// List of schedules for this instance
    schedules: Vec<InstanceSchedule>,
    /// List selection state
    list_state: ListState,
    /// Form for creating/editing schedules
    form: ScheduleForm,
    /// Property domain
    property_domain: String,
    /// Instance name
    instance_name: String,
    /// Error message
    error_message: Option<String>,
}

#[derive(Debug, PartialEq)]
enum SchedulerView {
    /// Viewing list of schedules
    List,
    /// Creating new schedule
    Create,
    /// Editing existing schedule
    Edit { schedule_id: String },
}

#[derive(Debug)]
struct ScheduleForm {
    /// Schedule name
    name: Input,
    /// Backup type selection
    backup_type: BackupDestination,
    /// S3 destination list state (if S3 backup)
    s3_destination_list: ListState,
    /// Period selection
    period_selection: ListState,
    /// Custom cron expression
    custom_cron: Input,
    /// Custom expire days
    custom_expire_days: Input,
    /// Currently focused field
    focused_field: FormField,
}

#[derive(Debug, PartialEq)]
enum FormField {
    Name,
    BackupType,
    S3Destination,
    Period,
    CustomCron,
    CustomExpire,
}

impl ScheduleForm {
    fn new() -> Self {
        let mut period_selection = ListState::default();
        period_selection.select(Some(0));

        Self {
            name: Input::default(),
            backup_type: BackupDestination::LocalSnapshot,
            s3_destination_list: ListState::default(),
            period_selection,
            custom_cron: Input::default(),
            custom_expire_days: Input::default().with_value("7".to_string()),
            focused_field: FormField::Name,
        }
    }

    fn clear(&mut self) {
        self.name = Input::default();
        self.backup_type = BackupDestination::LocalSnapshot;
        self.s3_destination_list = ListState::default();
        self.period_selection.select(Some(0));
        self.custom_cron = Input::default();
        self.custom_expire_days = Input::default().with_value("7".to_string());
        self.focused_field = FormField::Name;
    }

    fn load_from(
        &mut self,
        schedule: &InstanceSchedule,
        settings: &vestacp_lite_lib::models::Settings,
    ) {
        self.name = Input::default().with_value(schedule.name.clone());
        self.backup_type = schedule.destination.clone();

        // If S3, try to select the destination
        if let BackupDestination::S3 { destination_id } = &schedule.destination
            && let Some(idx) = settings
                .s3_destinations
                .iter()
                .position(|d| &d.id == destination_id)
        {
            self.s3_destination_list.select(Some(idx));
        }

        // Try to match the schedule to a predefined period
        let periods = Self::get_predefined_periods();
        if let Some(idx) = periods
            .iter()
            .position(|p| p.cron.to_string() == schedule.schedule.cron.to_string())
        {
            self.period_selection.select(Some(idx));
        } else {
            // Custom period
            self.period_selection.select(Some(3));
            self.custom_cron = Input::default().with_value(schedule.schedule.cron.to_string());
            self.custom_expire_days =
                Input::default().with_value(schedule.schedule.expire_days.to_string());
        }
    }

    fn get_predefined_periods() -> [Schedule; 4] {
        [
            Schedule::monthly(),
            Schedule::weekly(),
            Schedule::daily(),
            Schedule::custom(
                vestacp_lite_lib::cron::Schedule::from_str("0 0 2 * * * *")
                    .expect("Hardcoded schedule cron failed to parse"),
                7,
            ),
        ]
    }
}

#[allow(clippy::too_many_lines, clippy::needless_pass_by_value)]
impl SchedulerModal {
    /// Creates a new scheduler modal for the given instance.
    pub(crate) fn new(property: &Property, instance_name: String) -> Self {
        let schedules: Vec<InstanceSchedule> = property
            .instances
            .iter()
            .flat_map(|i| i.schedules.iter())
            .filter(|s| s.instance_name == instance_name)
            .sorted_by_key(|s| s.created_at)
            .cloned()
            .collect();

        let mut list_state = ListState::default();
        if !schedules.is_empty() {
            list_state.select(Some(0));
        }

        Self {
            view: SchedulerView::List,
            schedules,
            list_state,
            form: ScheduleForm::new(),
            property_domain: property.domain.clone(),
            instance_name,
            error_message: None,
        }
    }

    fn handle_list_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                if !self.schedules.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current == 0 {
                        self.schedules.len() - 1
                    } else {
                        current - 1
                    };
                    self.list_state.select(Some(new_idx));
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                if !self.schedules.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current >= self.schedules.len() - 1 {
                        0
                    } else {
                        current + 1
                    };
                    self.list_state.select(Some(new_idx));
                }
            }
            _ => {}
        }
    }

    fn handle_form_events(&mut self, event: &Event, settings: &vestacp_lite_lib::models::Settings) {
        let is_custom_period = self.form.period_selection.selected() == Some(3);
        let is_s3_backup = matches!(self.form.backup_type, BackupDestination::S3 { .. });

        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                self.form.focused_field = match self.form.focused_field {
                    FormField::Name => FormField::CustomExpire,
                    FormField::BackupType => FormField::Name,
                    FormField::S3Destination => FormField::BackupType,
                    FormField::Period => {
                        if is_s3_backup && !settings.s3_destinations.is_empty() {
                            FormField::S3Destination
                        } else {
                            FormField::BackupType
                        }
                    }
                    FormField::CustomCron => FormField::Period,
                    FormField::CustomExpire => FormField::CustomCron,
                };

                // Navigate within period list
                if self.form.focused_field == FormField::Period {
                    let current = self.form.period_selection.selected().unwrap_or(0);
                    let periods = ScheduleForm::get_predefined_periods();
                    let new_idx = if current == 0 {
                        periods.len() - 1
                    } else {
                        current - 1
                    };
                    self.form.period_selection.select(Some(new_idx));
                }

                // Navigate within S3 destination list
                if self.form.focused_field == FormField::S3Destination
                    && !settings.s3_destinations.is_empty()
                {
                    let current = self.form.s3_destination_list.selected().unwrap_or(0);
                    let new_idx = if current == 0 {
                        settings.s3_destinations.len() - 1
                    } else {
                        current - 1
                    };
                    self.form.s3_destination_list.select(Some(new_idx));
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                self.form.focused_field = match self.form.focused_field {
                    FormField::Name => FormField::BackupType,
                    FormField::BackupType => {
                        if is_s3_backup && !settings.s3_destinations.is_empty() {
                            FormField::S3Destination
                        } else {
                            FormField::Period
                        }
                    }
                    FormField::S3Destination => FormField::Period,
                    FormField::Period => {
                        if is_custom_period {
                            FormField::CustomCron
                        } else {
                            FormField::Name
                        }
                    }
                    FormField::CustomCron => FormField::CustomExpire,
                    FormField::CustomExpire => FormField::Name,
                };

                // Navigate within period list
                if self.form.focused_field == FormField::Period {
                    let current = self.form.period_selection.selected().unwrap_or(0);
                    let periods = ScheduleForm::get_predefined_periods();
                    let new_idx = if current >= periods.len() - 1 {
                        0
                    } else {
                        current + 1
                    };
                    self.form.period_selection.select(Some(new_idx));
                }

                // Navigate within S3 destination list
                if self.form.focused_field == FormField::S3Destination
                    && !settings.s3_destinations.is_empty()
                {
                    let current = self.form.s3_destination_list.selected().unwrap_or(0);
                    let new_idx = if current >= settings.s3_destinations.len() - 1 {
                        0
                    } else {
                        current + 1
                    };
                    self.form.s3_destination_list.select(Some(new_idx));
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Char(' '),
                ..
            }) if self.form.focused_field == FormField::BackupType => {
                // Toggle between LocalSnapshot and S3
                self.form.backup_type = match &self.form.backup_type {
                    BackupDestination::LocalSnapshot => {
                        // Select first S3 destination if available
                        if let Some(first_dest) = settings.s3_destinations.first() {
                            self.form.s3_destination_list.select(Some(0));
                            BackupDestination::S3 {
                                destination_id: first_dest.id.clone(),
                            }
                        } else {
                            BackupDestination::LocalSnapshot
                        }
                    }
                    BackupDestination::S3 { .. } => BackupDestination::LocalSnapshot,
                };
            }
            _ => {
                // Handle text input
                match self.form.focused_field {
                    FormField::Name => {
                        self.form.name.handle_event(event);
                    }
                    FormField::CustomCron if is_custom_period => {
                        self.form.custom_cron.handle_event(event);
                    }
                    FormField::CustomExpire if is_custom_period => {
                        self.form.custom_expire_days.handle_event(event);
                    }
                    _ => {}
                }
            }
        }
    }

    async fn save_schedule(
        &mut self,
        state: &mut ModalStateAccess<'_>,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        // Validate form
        let name = self.form.name.value().trim();
        if name.is_empty() {
            self.error_message = Some("Schedule name cannot be empty".to_string());
            return Ok(ModalAction::None);
        }

        // Get selected period
        let Some(selected_idx) = self.form.period_selection.selected() else {
            self.error_message = Some("No schedule period selected".to_string());
            return Ok(ModalAction::None);
        };

        let periods = ScheduleForm::get_predefined_periods();
        let period = match periods.get(selected_idx) {
            Some(Schedule {
                is_custom: true, ..
            }) => {
                // Custom period
                let cron_str = self.form.custom_cron.value().trim();
                if cron_str.is_empty() {
                    self.error_message = Some("Custom cron expression cannot be empty".to_string());
                    return Ok(ModalAction::None);
                }

                let cron = match vestacp_lite_lib::cron::Schedule::from_str(cron_str) {
                    Ok(cron) => cron,
                    Err(e) => {
                        self.error_message = Some(format!("Invalid cron expression: {e}"));
                        return Ok(ModalAction::None);
                    }
                };

                let expire_days: u64 = self
                    .form
                    .custom_expire_days
                    .value()
                    .trim()
                    .parse()
                    .map_err(|_| {
                        self.error_message = Some("Invalid expire days value".to_string());
                        Box::new(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "Invalid expire days",
                        )) as Box<dyn std::error::Error + Send>
                    })?;

                Schedule::custom(cron, expire_days)
            }
            Some(period) => period.clone(),
            None => {
                self.error_message = Some("Invalid period selection".to_string());
                return Ok(ModalAction::None);
            }
        };

        // Determine destination
        let destination = match &self.form.backup_type {
            BackupDestination::LocalSnapshot => BackupDestination::LocalSnapshot,
            BackupDestination::S3 { .. } => {
                // Get selected S3 destination
                if state.settings.s3_destinations.is_empty() {
                    self.error_message = Some("No S3 destinations configured".to_string());
                    return Ok(ModalAction::None);
                }

                let selected_idx = self.form.s3_destination_list.selected().unwrap_or(0);
                let dest = &state.settings.s3_destinations[selected_idx];
                BackupDestination::S3 {
                    destination_id: dest.id.clone(),
                }
            }
        };

        // Create or update schedule
        match &self.view {
            SchedulerView::Create => {
                let schedule = InstanceSchedule::new(
                    name.to_string(),
                    &self.property_domain,
                    self.instance_name.clone(),
                    period,
                    destination,
                );

                if let Some(property) = state.properties.selected_mut()
                    && let Some(instance) = property
                        .instances
                        .iter_mut()
                        .find(|i| i.name == self.instance_name)
                {
                    instance.schedules.insert(schedule);
                }
            }
            SchedulerView::Edit { schedule_id } => {
                if let Some(property) = state.properties.selected_mut()
                    && let Some(instance) = property
                        .instances
                        .iter_mut()
                        .find(|i| i.name == self.instance_name)
                {
                    // Find and update the schedule
                    if let Some(schedule) = instance
                        .schedules
                        .iter()
                        .find(|s| &s.id == schedule_id)
                        .cloned()
                    {
                        let mut updated = schedule;
                        updated.name = name.to_string();
                        updated.schedule = period;
                        updated.destination = destination;
                        instance.schedules.replace(updated);
                    }
                }
            }
            SchedulerView::List => {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Cannot save from list view",
                )) as Box<dyn std::error::Error + Send>);
            }
        }

        // Save properties asynchronously
        let props = state.properties.properties().cloned().collect::<Vec<_>>();
        let settings = state.settings.clone();
        state.background_task_tracker.spawn(async move {
            if let Err(e) = vestacp_lite_lib::persistence::save(&props, &settings).await {
                error!("Failed to save property after scheduler update: {}", e);
            }
        });

        // Refresh schedules list
        self.refresh_schedules(state);

        // Return to list view
        self.form.clear();
        self.view = SchedulerView::List;

        Ok(ModalAction::None)
    }

    fn toggle_schedule(&mut self, state: &mut ModalStateAccess<'_>) {
        if let Some(selected_idx) = self.list_state.selected()
            && let Some(schedule) = self.schedules.get_mut(selected_idx)
        {
            schedule.enabled = !schedule.enabled;

            if let Some(property) = state.properties.selected_mut()
                && let Some(instance) = property
                    .instances
                    .iter_mut()
                    .find(|i| i.name == self.instance_name)
            {
                instance.schedules.replace(schedule.clone());

                // Spawn async save
                let properties: Vec<_> = state.properties.properties().cloned().collect();
                let settings = state.settings.clone();
                state.background_task_tracker.spawn(async move {
                    if let Err(e) = Property::save_properties(properties.iter(), &settings).await {
                        error!("Failed to save properties: {}", e);
                    }
                });
            }
        }
    }

    fn delete_schedule(&mut self, state: &mut ModalStateAccess<'_>) {
        if let Some(selected_idx) = self.list_state.selected()
            && let Some(schedule) = self.schedules.get(selected_idx)
        {
            if let Some(property) = state.properties.selected_mut()
                && let Some(instance) = property
                    .instances
                    .iter_mut()
                    .find(|i| i.name == self.instance_name)
            {
                instance.schedules.remove(schedule);

                // Spawn async save
                let properties: Vec<_> = state.properties.properties().cloned().collect();
                let settings = state.settings.clone();
                state.background_task_tracker.spawn(async move {
                    if let Err(e) = Property::save_properties(properties.iter(), &settings).await {
                        error!("Failed to save properties: {}", e);
                    }
                });
            }

            // Refresh schedules list
            self.refresh_schedules(state);

            // Adjust selection
            if self.schedules.is_empty() {
                self.list_state.select(None);
            } else if selected_idx >= self.schedules.len() {
                self.list_state.select(Some(self.schedules.len() - 1));
            }
        }
    }

    fn refresh_schedules(&mut self, state: &ModalStateAccess<'_>) {
        if let Some(property) = state.properties.selected() {
            self.schedules = property
                .instances
                .iter()
                .flat_map(|i| i.schedules.iter())
                .filter(|s| s.instance_name == self.instance_name)
                .sorted_by_key(|s| s.created_at)
                .cloned()
                .collect();
        }
    }

    fn render_list(&mut self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        if self.schedules.is_empty() {
            Paragraph::new("No schedules configured.\nPress 'n' to create one.")
                .style(Style::default().fg(Color::Gray))
                .centered()
                .render(area, buf);
            return;
        }

        let items: Vec<ListItem> = self
            .schedules
            .iter()
            .map(|schedule| {
                let status = if schedule.enabled { "✓" } else { "✗" };
                let dest_str = match &schedule.destination {
                    BackupDestination::LocalSnapshot => "Local",
                    BackupDestination::S3 { destination_id } => destination_id.as_str(),
                };
                let next_run = schedule.next_upcoming_time(&Utc::now()).map_or_else(
                    || "Invalid cron".to_string(),
                    |t| t.format("%Y-%m-%d %H:%M").to_string(),
                );

                ListItem::new(format!(
                    "{} {} - {} ({}) - Next: {}",
                    status, schedule.name, schedule.schedule.description, dest_str, next_run
                ))
            })
            .collect();

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!("Schedules - {}", self.instance_name)),
            )
            .highlight_style(Style::default().black().on_yellow().bold())
            .highlight_symbol("> ");

        StatefulWidget::render(list, area, buf, &mut self.list_state);
    }

    fn render_form(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        settings: &vestacp_lite_lib::models::Settings,
    ) {
        Clear.render(area, buf);

        let _title = match &self.view {
            SchedulerView::Create => "Create Schedule",
            SchedulerView::Edit { .. } => "Edit Schedule",
            SchedulerView::List => "Schedules",
        };

        let is_custom = self.form.period_selection.selected() == Some(3);
        let is_s3 = matches!(self.form.backup_type, BackupDestination::S3 { .. });

        // Dynamic layout based on selections
        let mut constraints = vec![
            Constraint::Length(3), // name
            Constraint::Length(3), // backup type
        ];

        if is_s3 && !settings.s3_destinations.is_empty() {
            constraints.push(Constraint::Length(6)); // S3 destination list
        }

        constraints.push(Constraint::Length(6)); // period selection

        if is_custom {
            constraints.push(Constraint::Length(3)); // custom cron
            constraints.push(Constraint::Length(3)); // custom expire
        }

        constraints.push(Constraint::Length(3)); // help text

        let chunks = Layout::vertical(constraints).split(area);
        let mut chunk_idx = 0;

        // Name
        self.render_input(
            chunks[chunk_idx],
            buf,
            "Schedule Name",
            &self.form.name,
            FormField::Name,
        );
        chunk_idx += 1;

        // Backup type
        let type_text = match &self.form.backup_type {
            BackupDestination::LocalSnapshot => "[X] Local Snapshot  [ ] S3 Backup",
            BackupDestination::S3 { .. } => "[ ] Local Snapshot  [X] S3 Backup",
        };
        Block::default()
            .borders(Borders::ALL)
            .title("Destination Type")
            .border_style(if self.form.focused_field == FormField::BackupType {
                Style::default().yellow()
            } else {
                Style::default()
            })
            .render(chunks[chunk_idx], buf);
        Paragraph::new(type_text).render(
            chunks[chunk_idx].inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            buf,
        );
        chunk_idx += 1;

        // S3 destination (conditional)
        if is_s3 && !settings.s3_destinations.is_empty() {
            let items: Vec<ListItem> = settings
                .s3_destinations
                .iter()
                .map(|dest| ListItem::new(dest.display_name()))
                .collect();

            let list = List::new(items)
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title("S3 Destination")
                        .border_style(if self.form.focused_field == FormField::S3Destination {
                            Style::default().yellow()
                        } else {
                            Style::default()
                        }),
                )
                .highlight_style(Style::default().black().on_yellow().bold())
                .highlight_symbol("> ");

            StatefulWidget::render(
                list,
                chunks[chunk_idx],
                buf,
                &mut self.form.s3_destination_list,
            );
            chunk_idx += 1;
        }

        // Period selection
        let periods = ScheduleForm::get_predefined_periods();
        let period_items: Vec<ListItem> = periods
            .iter()
            .map(|p| ListItem::new(&*p.description))
            .collect();

        let period_list = List::new(period_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Schedule Period")
                    .border_style(if self.form.focused_field == FormField::Period {
                        Style::default().yellow()
                    } else {
                        Style::default()
                    }),
            )
            .highlight_style(Style::default().black().on_yellow().bold())
            .highlight_symbol("> ");

        StatefulWidget::render(
            period_list,
            chunks[chunk_idx],
            buf,
            &mut self.form.period_selection,
        );
        chunk_idx += 1;

        // Custom cron (conditional)
        if is_custom {
            self.render_input(
                chunks[chunk_idx],
                buf,
                "Cron Expression (sec min hr day mon wday yr)",
                &self.form.custom_cron,
                FormField::CustomCron,
            );
            chunk_idx += 1;

            self.render_input(
                chunks[chunk_idx],
                buf,
                "Expire After (days)",
                &self.form.custom_expire_days,
                FormField::CustomExpire,
            );
            chunk_idx += 1;
        }

        // Help text
        Paragraph::new("[↑↓] Navigate  [Space] Toggle  [Enter] Save  [Esc] Cancel")
            .centered()
            .render(chunks[chunk_idx], buf);
    }

    fn render_input(
        &self,
        area: Rect,
        buf: &mut Buffer,
        title: &str,
        input: &Input,
        field: FormField,
    ) {
        let block = Block::default()
            .borders(Borders::ALL)
            .title(title)
            .border_style(if self.form.focused_field == field {
                Style::default().yellow()
            } else {
                Style::default()
            });

        block.render(area, buf);
        Paragraph::new(input.value()).render(
            area.inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            buf,
        );
    }
}

#[async_trait]
impl Modal for SchedulerModal {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        if matches!(event, Event::Key(_)) {
            self.error_message = None;
        }

        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => {
                if matches!(self.view, SchedulerView::List) {
                    return Ok(ModalAction::Close);
                }
                // Cancel form and return to list
                self.form.clear();
                self.view = SchedulerView::List;
                Ok(ModalAction::None)
            }
            Event::Key(KeyEvent {
                code: KeyCode::Char('n'),
                ..
            }) if matches!(self.view, SchedulerView::List) => {
                self.form.clear();
                self.view = SchedulerView::Create;
                Ok(ModalAction::None)
            }
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => match &self.view {
                SchedulerView::List => {
                    // Edit selected schedule
                    if let Some(selected_idx) = self.list_state.selected()
                        && let Some(schedule) = self.schedules.get(selected_idx)
                    {
                        self.form.load_from(schedule, state.settings);
                        self.view = SchedulerView::Edit {
                            schedule_id: schedule.id.clone(),
                        };
                    }
                    Ok(ModalAction::None)
                }
                SchedulerView::Create | SchedulerView::Edit { .. } => {
                    self.save_schedule(state).await
                }
            },
            Event::Key(KeyEvent {
                code: KeyCode::Char(' '),
                ..
            }) if matches!(self.view, SchedulerView::List) => {
                self.toggle_schedule(state);
                Ok(ModalAction::None)
            }
            Event::Key(KeyEvent {
                code: KeyCode::Delete,
                ..
            }) if matches!(self.view, SchedulerView::List) => {
                self.delete_schedule(state);
                Ok(ModalAction::None)
            }
            _ => {
                match &self.view {
                    SchedulerView::List => self.handle_list_events(event),
                    SchedulerView::Create | SchedulerView::Edit { .. } => {
                        self.handle_form_events(event, state.settings);
                    }
                }
                Ok(ModalAction::None)
            }
        }
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());

        match &self.view {
            SchedulerView::List => {
                let [list_area, help_area] =
                    Layout::vertical([Constraint::Fill(1), Constraint::Length(2)]).areas(area);

                self.render_list(list_area, f.buffer_mut());
                Paragraph::new("[↑↓] Navigate  [Enter] Edit  [n] New  [Space] Toggle  [Del] Delete  [Esc] Close")
                    .centered()
                    .render(help_area, f.buffer_mut());
            }
            SchedulerView::Create | SchedulerView::Edit { .. } => {
                // Need settings reference - will use default for now
                self.render_form(
                    area,
                    f.buffer_mut(),
                    &vestacp_lite_lib::models::Settings::default(),
                );
            }
        }

        // Show error if any
        if let Some(error) = &self.error_message {
            let error_area = Rect {
                x: area.x,
                y: area.y + area.height - 4,
                width: area.width,
                height: 3,
            };
            Clear.render(error_area, f.buffer_mut());
            Paragraph::new(error.as_str())
                .style(Style::default().fg(Color::Red))
                .block(Block::default().borders(Borders::ALL).title("Error"))
                .render(error_area, f.buffer_mut());
        }
    }

    fn popup_area(&self, area: Rect) -> Rect {
        let vertical = Layout::vertical([
            Constraint::Percentage(5),
            Constraint::Percentage(90),
            Constraint::Percentage(5),
        ])
        .split(area);

        let horizontal = Layout::horizontal([
            Constraint::Percentage(5),
            Constraint::Percentage(90),
            Constraint::Percentage(5),
        ])
        .split(vertical[1]);

        horizontal[1]
    }
}

impl std::fmt::Debug for SchedulerModal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SchedulerModal")
            .field("view", &self.view)
            .field("instance_name", &self.instance_name)
            .finish_non_exhaustive()
    }
}
