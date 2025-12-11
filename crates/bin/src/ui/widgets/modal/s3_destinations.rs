//! Modal for managing S3 backup destinations.

#![allow(clippy::unused_async)]

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use vestacp_lite_lib::models::{S3Authentication, S3Destination};
use vestacp_lite_lib::s3::test_s3_connection;

use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess};

/// Modal for managing S3 destination configurations.
pub(crate) struct S3DestinationsModal {
    /// List of destination IDs
    destination_ids: Vec<String>,
    /// Currently selected destination in the list
    list_state: ListState,
    /// Form for creating/editing a destination
    form: DestinationForm,
    /// Current view
    view: S3ModalView,
    /// Error message to display
    error_message: Option<String>,
    /// Test connection status
    test_status: Option<TestStatus>,
}

#[derive(Debug, PartialEq)]
enum S3ModalView {
    /// Viewing the list of destinations
    List,
    /// Creating a new destination
    Create,
    /// Editing an existing destination
    Edit { id: String },
}

#[derive(Debug)]
enum TestStatus {
    Testing,
    Success,
    Failed(String),
}

#[derive(Debug)]
struct DestinationForm {
    name: Input,
    bucket: Input,
    region: Input,
    endpoint: Input,
    auth_type: S3Authentication,
    access_key: Input,
    secret_key: Input,
    focused_field: FormField,
}

#[derive(Debug, PartialEq)]
enum FormField {
    Name,
    Bucket,
    Region,
    Endpoint,
    AuthType,
    AccessKey,
    SecretKey,
}

impl DestinationForm {
    fn new() -> Self {
        Self {
            name: Input::default(),
            bucket: Input::default(),
            region: Input::default().with_value("us-east-1".to_string()),
            endpoint: Input::default(),
            auth_type: S3Authentication::Environment,
            access_key: Input::default(),
            secret_key: Input::default(),
            focused_field: FormField::Name,
        }
    }

    fn load_from(&mut self, dest: &S3Destination) {
        self.name = Input::default().with_value(dest.name.clone());
        self.bucket = Input::default().with_value(dest.bucket.clone());
        self.region = Input::default().with_value(dest.region.clone());
        self.endpoint = Input::default().with_value(dest.endpoint.clone().unwrap_or_default());
        self.auth_type = dest.auth.clone();

        if let S3Authentication::AccessKey {
            access_key,
            secret_key,
        } = &dest.auth
        {
            self.access_key = Input::default().with_value(access_key.clone());
            self.secret_key = Input::default().with_value(secret_key.clone());
        }
    }

    fn clear(&mut self) {
        *self = Self::new();
    }

    fn to_destination(&self, id: String) -> S3Destination {
        let mut dest = match &self.auth_type {
            S3Authentication::Environment => S3Destination::new(
                id,
                self.name.value().to_string(),
                self.bucket.value().to_string(),
                self.region.value().to_string(),
            ),
            S3Authentication::AccessKey { .. } => S3Destination::new_with_keys(
                id.clone(),
                self.name.value().to_string(),
                self.bucket.value().to_string(),
                self.region.value().to_string(),
                self.access_key.value().to_string(),
                self.secret_key.value().to_string(),
            ),
        };

        if !self.endpoint.value().is_empty() {
            dest.endpoint = Some(self.endpoint.value().to_string());
        }

        dest
    }
}

#[allow(
    dead_code,
    clippy::elidable_lifetime_names,
    clippy::needless_pass_by_value
)]
impl S3DestinationsModal {
    /// Creates a new S3 destinations modal.
    pub(crate) fn new(settings: &vestacp_lite_lib::models::Settings) -> Self {
        let destination_ids: Vec<String> = settings
            .s3_destinations
            .iter()
            .map(|d| d.id.clone())
            .collect();

        Self {
            destination_ids,
            list_state: ListState::default(),
            form: DestinationForm::new(),
            view: S3ModalView::List,
            error_message: None,
            test_status: None,
        }
    }

    fn handle_list_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                if !self.destination_ids.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current == 0 {
                        self.destination_ids.len() - 1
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
                if !self.destination_ids.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current >= self.destination_ids.len() - 1 {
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

    fn handle_form_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                self.form.focused_field = match self.form.focused_field {
                    FormField::Name => FormField::SecretKey,
                    FormField::Bucket => FormField::Name,
                    FormField::Region => FormField::Bucket,
                    FormField::Endpoint => FormField::Region,
                    FormField::AuthType => FormField::Endpoint,
                    FormField::AccessKey => FormField::AuthType,
                    FormField::SecretKey => FormField::AccessKey,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                self.form.focused_field = match self.form.focused_field {
                    FormField::Name => FormField::Bucket,
                    FormField::Bucket => FormField::Region,
                    FormField::Region => FormField::Endpoint,
                    FormField::Endpoint => FormField::AuthType,
                    FormField::AuthType => FormField::AccessKey,
                    FormField::AccessKey => FormField::SecretKey,
                    FormField::SecretKey => FormField::Name,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Char(' '),
                ..
            }) if self.form.focused_field == FormField::AuthType => {
                self.form.auth_type = match &self.form.auth_type {
                    S3Authentication::Environment => S3Authentication::AccessKey {
                        access_key: String::new(),
                        secret_key: String::new(),
                    },
                    S3Authentication::AccessKey { .. } => S3Authentication::Environment,
                };
            }
            _ => {
                // Handle text input
                match self.form.focused_field {
                    FormField::Name => {
                        self.form.name.handle_event(event);
                    }
                    FormField::Bucket => {
                        self.form.bucket.handle_event(event);
                    }
                    FormField::Region => {
                        self.form.region.handle_event(event);
                    }
                    FormField::Endpoint => {
                        self.form.endpoint.handle_event(event);
                    }
                    FormField::AccessKey
                        if matches!(self.form.auth_type, S3Authentication::AccessKey { .. }) =>
                    {
                        self.form.access_key.handle_event(event);
                    }
                    FormField::SecretKey
                        if matches!(self.form.auth_type, S3Authentication::AccessKey { .. }) =>
                    {
                        self.form.secret_key.handle_event(event);
                    }
                    _ => {}
                }
            }
        }
    }

    async fn save_destination<'a>(
        &mut self,
        state: &mut ModalStateAccess<'a>,
    ) -> Result<(), String> {
        // Validate form
        if self.form.name.value().trim().is_empty() {
            return Err("Name cannot be empty".to_string());
        }
        if self.form.bucket.value().trim().is_empty() {
            return Err("Bucket cannot be empty".to_string());
        }
        if self.form.region.value().trim().is_empty() {
            return Err("Region cannot be empty".to_string());
        }

        let id = match &self.view {
            S3ModalView::Create => {
                // Generate new ID
                let timestamp = chrono::Utc::now().timestamp();
                format!("s3_{timestamp}")
            }
            S3ModalView::Edit { id } => id.clone(),
            S3ModalView::List => return Err("Cannot save from list view".to_string()),
        };

        let destination = self.form.to_destination(id.clone());

        // Validate destination
        destination.validate()?;

        // Save to settings
        if matches!(self.view, S3ModalView::Create) {
            state.settings.s3_destinations.push(destination);
        } else {
            // Update existing
            if let Some(dest) = state
                .settings
                .s3_destinations
                .iter_mut()
                .find(|d| d.id == id)
            {
                *dest = destination;
            }
        }

        // Refresh destination list
        self.destination_ids = state
            .settings
            .s3_destinations
            .iter()
            .map(|d| d.id.clone())
            .collect();

        Ok(())
    }

    async fn test_connection<'a>(&mut self, _state: &ModalStateAccess<'a>) {
        self.test_status = Some(TestStatus::Testing);

        let id = chrono::Utc::now().timestamp().to_string();
        let destination = self.form.to_destination(id);

        match test_s3_connection(&destination).await {
            Ok(()) => {
                self.test_status = Some(TestStatus::Success);
            }
            Err(e) => {
                self.test_status = Some(TestStatus::Failed(e.to_string()));
            }
        }
    }

    fn delete_selected(&mut self, state: &mut ModalStateAccess<'_>) {
        if let Some(selected) = self.list_state.selected()
            && let Some(id) = self.destination_ids.get(selected)
        {
            state.settings.s3_destinations.retain(|d| &d.id != id);
            self.destination_ids.remove(selected);

            // Adjust selection
            if selected >= self.destination_ids.len() && !self.destination_ids.is_empty() {
                self.list_state.select(Some(self.destination_ids.len() - 1));
            } else if self.destination_ids.is_empty() {
                self.list_state.select(None);
            }
        }
    }

    fn render_list(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        settings: &vestacp_lite_lib::models::Settings,
    ) {
        Clear.render(area, buf);

        if settings.s3_destinations.is_empty() {
            Paragraph::new("No S3 destinations configured.\nPress 'n' to create one.")
                .style(Style::default().fg(Color::Gray))
                .centered()
                .render(area, buf);
            return;
        }

        let items: Vec<ListItem> = settings
            .s3_destinations
            .iter()
            .map(|dest| {
                let auth_str = match &dest.auth {
                    S3Authentication::Environment => "Env/IAM",
                    S3Authentication::AccessKey { .. } => "Access Key",
                };
                ListItem::new(format!("{} - {} ({})", dest.name, dest.bucket, auth_str))
            })
            .collect();

        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("S3 Destinations"),
            )
            .highlight_style(Style::default().black().on_yellow().bold())
            .highlight_symbol("> ");

        StatefulWidget::render(list, area, buf, &mut self.list_state);
    }

    fn render_form(&mut self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        let _title = match &self.view {
            S3ModalView::Create => "Create S3 Destination",
            S3ModalView::Edit { .. } => "Edit S3 Destination",
            S3ModalView::List => "S3 Destinations",
        };

        // Split into form fields
        let chunks = Layout::vertical([
            Constraint::Length(3), // name
            Constraint::Length(3), // bucket
            Constraint::Length(3), // region
            Constraint::Length(3), // endpoint
            Constraint::Length(3), // auth type
            Constraint::Length(3), // access key
            Constraint::Length(3), // secret key
            Constraint::Length(3), // help/status
        ])
        .split(area);

        // Render form fields with focus highlighting
        self.render_input_field(chunks[0], buf, "Name", &self.form.name, FormField::Name);
        self.render_input_field(
            chunks[1],
            buf,
            "Bucket",
            &self.form.bucket,
            FormField::Bucket,
        );
        self.render_input_field(
            chunks[2],
            buf,
            "Region",
            &self.form.region,
            FormField::Region,
        );
        self.render_input_field(
            chunks[3],
            buf,
            "Endpoint (optional)",
            &self.form.endpoint,
            FormField::Endpoint,
        );

        // Auth type
        let auth_text = match &self.form.auth_type {
            S3Authentication::Environment => "[X] Environment/IAM  [ ] Access Key",
            S3Authentication::AccessKey { .. } => "[ ] Environment/IAM  [X] Access Key",
        };
        Block::default()
            .borders(Borders::ALL)
            .title("Authentication")
            .border_style(if self.form.focused_field == FormField::AuthType {
                Style::default().yellow()
            } else {
                Style::default()
            })
            .render(chunks[4], buf);
        Paragraph::new(auth_text).render(
            chunks[4].inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            buf,
        );

        // Conditional access key fields
        if matches!(self.form.auth_type, S3Authentication::AccessKey { .. }) {
            self.render_input_field(
                chunks[5],
                buf,
                "Access Key",
                &self.form.access_key,
                FormField::AccessKey,
            );
            self.render_input_field(
                chunks[6],
                buf,
                "Secret Key",
                &self.form.secret_key,
                FormField::SecretKey,
            );
        }

        // Help/status text
        let help_text = if let Some(test_status) = &self.test_status {
            match test_status {
                TestStatus::Testing => "Testing connection...",
                TestStatus::Success => "✓ Connection successful!",
                TestStatus::Failed(err) => {
                    return Paragraph::new(format!("✗ Test failed: {err}"))
                        .style(Style::default().fg(Color::Red))
                        .render(chunks[7], buf);
                }
            }
        } else {
            "[↑↓] Navigate  [Enter] Save  [t] Test Connection  [Esc] Cancel"
        };

        Paragraph::new(help_text).centered().render(chunks[7], buf);
    }

    fn render_input_field(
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
impl Modal for S3DestinationsModal {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        // Clear error message on any event
        if matches!(event, Event::Key(_)) {
            self.error_message = None;
            self.test_status = None;
        }

        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => {
                if matches!(self.view, S3ModalView::List) {
                    return Ok(ModalAction::Close);
                }
                // Cancel form and return to list
                self.form.clear();
                self.view = S3ModalView::List;
                return Ok(ModalAction::None);
            }
            Event::Key(KeyEvent {
                code: KeyCode::Char('n'),
                ..
            }) if matches!(self.view, S3ModalView::List) => {
                self.form.clear();
                self.view = S3ModalView::Create;
            }
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => match &self.view {
                S3ModalView::List => {
                    // Edit selected destination
                    if let Some(selected) = self.list_state.selected()
                        && let Some(id) = self.destination_ids.get(selected)
                        && let Some(dest) =
                            state.settings.s3_destinations.iter().find(|d| &d.id == id)
                    {
                        self.form.load_from(dest);
                        self.view = S3ModalView::Edit { id: id.clone() };
                    }
                }
                S3ModalView::Create | S3ModalView::Edit { .. } => {
                    // Save destination
                    match self.save_destination(state).await {
                        Ok(()) => {
                            self.form.clear();
                            self.view = S3ModalView::List;
                        }
                        Err(err) => {
                            self.error_message = Some(err);
                        }
                    }
                }
            },
            Event::Key(KeyEvent {
                code: KeyCode::Char('t'),
                ..
            }) if !matches!(self.view, S3ModalView::List) => {
                self.test_connection(state).await;
            }
            Event::Key(KeyEvent {
                code: KeyCode::Delete,
                ..
            }) if matches!(self.view, S3ModalView::List) => {
                self.delete_selected(state);
            }
            _ => match &self.view {
                S3ModalView::List => self.handle_list_events(event),
                S3ModalView::Create | S3ModalView::Edit { .. } => self.handle_form_events(event),
            },
        }

        Ok(ModalAction::None)
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());

        match &self.view {
            S3ModalView::List => {
                let [list_area, help_area] =
                    Layout::vertical([Constraint::Fill(1), Constraint::Length(2)]).areas(area);

                // Render empty list - actual settings will be passed via a different mechanism
                Clear.render(list_area, f.buffer_mut());

                if self.destination_ids.is_empty() {
                    Paragraph::new("No S3 destinations configured.\nPress 'n' to create one.")
                        .style(Style::default().fg(Color::Gray))
                        .centered()
                        .render(list_area, f.buffer_mut());
                } else {
                    let items: Vec<ListItem> = self
                        .destination_ids
                        .iter()
                        .map(|id| ListItem::new(id.as_str()))
                        .collect();

                    let list = List::new(items)
                        .block(
                            Block::default()
                                .borders(Borders::ALL)
                                .title("S3 Destinations"),
                        )
                        .highlight_style(Style::default().black().on_yellow().bold())
                        .highlight_symbol("> ");

                    StatefulWidget::render(list, list_area, f.buffer_mut(), &mut self.list_state);
                }

                Paragraph::new("[↑↓] Navigate  [Enter] Edit  [n] New  [Del] Delete  [Esc] Close")
                    .centered()
                    .render(help_area, f.buffer_mut());
            }
            S3ModalView::Create | S3ModalView::Edit { .. } => {
                self.render_form(area, f.buffer_mut());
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
            Constraint::Percentage(10),
            Constraint::Percentage(80),
            Constraint::Percentage(10),
        ])
        .split(area);

        let horizontal = Layout::horizontal([
            Constraint::Percentage(10),
            Constraint::Percentage(80),
            Constraint::Percentage(10),
        ])
        .split(vertical[1]);

        horizontal[1]
    }
}

impl std::fmt::Debug for S3DestinationsModal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3DestinationsModal")
            .field("view", &self.view)
            .field("destination_ids", &self.destination_ids)
            .finish_non_exhaustive()
    }
}
