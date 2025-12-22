//! Modal for managing S3 backup destinations.

#![allow(clippy::unused_async)]

use async_trait::async_trait;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use vestacp_tui_lib::models::{S3Authentication, S3Destination};
use vestacp_tui_lib::s3::test_s3_connection;

use crate::event_handler::EventKind;
use crate::ui::widgets::MenuItem;
use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess, modal_block};

/// Helper to create a `KeyEvent` with no modifiers
const fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// Keys for navigation (up/down arrows)
static NAVIGATE_KEYS: &[KeyEvent] = &[key(KeyCode::Up), key(KeyCode::Down)];

/// Menu items for list view
static S3_LIST_MENU: &[MenuItem] = &[
    MenuItem::Multiple(NAVIGATE_KEYS, "Navigate"),
    MenuItem::Single(key(KeyCode::Enter), "Edit"),
    MenuItem::Single(key(KeyCode::Char('n')), "New"),
    MenuItem::Single(key(KeyCode::Delete), "Delete"),
    MenuItem::Single(key(KeyCode::Esc), "Close"),
];

/// Menu items for form view (create/edit)
static S3_FORM_MENU: &[MenuItem] = &[
    MenuItem::Multiple(NAVIGATE_KEYS, "Navigate"),
    MenuItem::Single(key(KeyCode::Enter), "Select/Confirm"),
    MenuItem::Single(key(KeyCode::Esc), "Cancel"),
];

/// Modal for managing S3 destination configurations.
pub(crate) struct S3DestinationsModal {
    /// List of destinations (id, `display_name`)
    destinations: Vec<(String, String)>,
    /// Currently selected destination in the list
    list_state: ListState,
    /// Form for creating/editing a destination
    form: DestinationForm,
    /// Current view
    view: S3ModalView,
    /// Error message to display
    error_message: Option<String>,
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
struct DestinationForm {
    name: Input,
    bucket: Input,
    region: Input,
    endpoint: Input,
    access_key: Input,
    secret_key: Input,
    focused_field: FormField,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum FormField {
    Name,
    Bucket,
    Region,
    Endpoint,
    AccessKey,
    SecretKey,
    TestButton,
    SaveButton,
}

impl DestinationForm {
    fn new() -> Self {
        Self {
            name: Input::default(),
            bucket: Input::default(),
            region: Input::default().with_value("us-east-1".to_string()),
            endpoint: Input::default(),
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

        let S3Authentication::AccessKey {
            access_key,
            secret_key,
        } = &dest.auth;
        self.access_key = Input::default().with_value(access_key.clone());
        self.secret_key = Input::default().with_value(secret_key.clone());
    }

    fn clear(&mut self) {
        *self = Self::new();
    }

    fn to_destination(&self, id: String) -> S3Destination {
        let mut dest = S3Destination::new_with_keys(
            id,
            self.name.value().to_string(),
            self.bucket.value().to_string(),
            self.region.value().to_string(),
            self.access_key.value().to_string(),
            self.secret_key.value().to_string(),
        );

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
    pub(crate) fn new(settings: &vestacp_tui_lib::models::Settings) -> Self {
        let destinations: Vec<(String, String)> = settings
            .s3_destinations
            .iter()
            .map(|d| (d.id.clone(), d.display_name()))
            .collect();

        Self {
            destinations,
            list_state: ListState::default(),
            form: DestinationForm::new(),
            view: S3ModalView::List,
            error_message: None,
        }
    }

    fn handle_list_events(&mut self, event: &Event) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                if !self.destinations.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current == 0 {
                        self.destinations.len() - 1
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
                if !self.destinations.is_empty() {
                    let current = self.list_state.selected().unwrap_or(0);
                    let new_idx = if current >= self.destinations.len() - 1 {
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
                    FormField::Name => FormField::SaveButton,
                    FormField::Bucket => FormField::Name,
                    FormField::Region => FormField::Bucket,
                    FormField::Endpoint => FormField::Region,
                    FormField::AccessKey => FormField::Endpoint,
                    FormField::SecretKey => FormField::AccessKey,
                    FormField::TestButton => FormField::SecretKey,
                    FormField::SaveButton => FormField::TestButton,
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
                    FormField::Endpoint => FormField::AccessKey,
                    FormField::AccessKey => FormField::SecretKey,
                    FormField::SecretKey => FormField::TestButton,
                    FormField::TestButton => FormField::SaveButton,
                    FormField::SaveButton => FormField::Name,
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
                    FormField::AccessKey => {
                        self.form.access_key.handle_event(event);
                    }
                    FormField::SecretKey => {
                        self.form.secret_key.handle_event(event);
                    }
                    FormField::TestButton | FormField::SaveButton => {}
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
        self.destinations = state
            .settings
            .s3_destinations
            .iter()
            .map(|d| (d.id.clone(), d.display_name()))
            .collect();

        // Save to disk
        let settings = state.settings.clone();
        state.background_task_tracker.spawn(async move {
            if let Err(e) = settings.save().await {
                tracing::error!(error = %e, "Failed to save S3 destination");
            }
        });

        Ok(())
    }

    fn test_connection<'a>(&self, state: &ModalStateAccess<'a>) {
        let id = chrono::Utc::now().timestamp().to_string();
        let destination = self.form.to_destination(id);
        let sender = state.event_sender.clone();

        state.background_task_tracker.spawn(async move {
            let result = test_s3_connection(&destination)
                .await
                .map_err(|e| e.to_string());
            let _ = sender.send(EventKind::S3TestResult(result));
        });
    }

    fn delete_selected(&mut self, state: &mut ModalStateAccess<'_>) {
        if let Some(selected) = self.list_state.selected()
            && let Some((id, _)) = self.destinations.get(selected)
        {
            let id = id.clone();
            state.settings.s3_destinations.retain(|d| d.id != id);
            self.destinations.remove(selected);

            // Adjust selection
            if selected >= self.destinations.len() && !self.destinations.is_empty() {
                self.list_state.select(Some(self.destinations.len() - 1));
            } else if self.destinations.is_empty() {
                self.list_state.select(None);
            }

            // Save to disk
            let settings = state.settings.clone();
            state.background_task_tracker.spawn(async move {
                if let Err(e) = settings.save().await {
                    tracing::error!(error = %e, "Failed to save after S3 destination deletion");
                }
            });
        }
    }

    fn render_list(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        settings: &vestacp_tui_lib::models::Settings,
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
            .map(|dest| ListItem::new(format!("{} - {}", dest.name, dest.bucket)))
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

    #[allow(clippy::too_many_lines)]
    fn render_form(&mut self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);

        // Split into form fields
        let chunks = Layout::vertical([
            Constraint::Length(3), // name
            Constraint::Length(3), // bucket
            Constraint::Length(3), // region
            Constraint::Length(3), // endpoint
            Constraint::Length(3), // access key
            Constraint::Length(3), // secret key
            Constraint::Length(3), // buttons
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
        self.render_input_field(
            chunks[4],
            buf,
            "Access Key",
            &self.form.access_key,
            FormField::AccessKey,
        );
        self.render_input_field(
            chunks[5],
            buf,
            "Secret Key",
            &self.form.secret_key,
            FormField::SecretKey,
        );

        // Buttons
        let [test_btn_area, save_btn_area] =
            Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                .areas(chunks[6]);

        self.render_button(test_btn_area, buf, "[ Test ]", FormField::TestButton);
        self.render_button(save_btn_area, buf, "[ Save ]", FormField::SaveButton);
    }

    fn render_button(&self, area: Rect, buf: &mut Buffer, label: &str, field: FormField) {
        let line = if self.form.focused_field == field {
            Line::styled(label, Style::default().black().on_yellow().bold())
        } else {
            Line::raw(label)
        };
        Paragraph::new(line).centered().render(area, buf);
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
                        && let Some((id, _)) = self.destinations.get(selected)
                        && let Some(dest) =
                            state.settings.s3_destinations.iter().find(|d| &d.id == id)
                    {
                        self.form.load_from(dest);
                        self.view = S3ModalView::Edit { id: id.clone() };
                    }
                }
                S3ModalView::Create | S3ModalView::Edit { .. } => {
                    match self.form.focused_field {
                        FormField::SaveButton => {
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
                        FormField::TestButton => {
                            self.test_connection(state);
                        }
                        _ => {
                            // Move to next field on Enter
                            self.handle_form_events(&Event::Key(KeyEvent::new(
                                KeyCode::Down,
                                KeyModifiers::NONE,
                            )));
                        }
                    }
                }
            },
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
        let title = match &self.view {
            S3ModalView::List => "S3 Destinations",
            S3ModalView::Create => "Create S3 Destination",
            S3ModalView::Edit { .. } => "Edit S3 Destination",
        };

        let area = modal_block(
            self.popup_area(f.area()),
            Block::bordered()
                .border_type(BorderType::Rounded)
                .title(title),
            f.buffer_mut(),
        );

        match &self.view {
            S3ModalView::List => {
                if self.destinations.is_empty() {
                    Paragraph::new("No S3 destinations configured.\nPress 'n' to create one.")
                        .style(Style::default().fg(Color::Gray))
                        .centered()
                        .render(area, f.buffer_mut());
                } else {
                    let items: Vec<ListItem> = self
                        .destinations
                        .iter()
                        .map(|(_, display_name)| ListItem::new(display_name.as_str()))
                        .collect();

                    let list = List::new(items)
                        .highlight_style(Style::default().black().on_yellow().bold())
                        .highlight_symbol("> ");

                    StatefulWidget::render(list, area, f.buffer_mut(), &mut self.list_state);
                }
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
        // Calculate height based on view
        let height = match &self.view {
            S3ModalView::List => {
                // List items + border + empty state text
                let items = self.destinations.len().max(2);
                #[allow(clippy::cast_possible_truncation)]
                let h = (items as u16 + 4).min(area.height - 4);
                h
            }
            S3ModalView::Create | S3ModalView::Edit { .. } => {
                // 6 fields * 3 + buttons (3) + border (2) = 23
                23_u16.min(area.height - 2)
            }
        };

        let width = (area.width * 3 / 4).min(60);
        let x = (area.width.saturating_sub(width)) / 2;
        let y = (area.height.saturating_sub(height)) / 2;

        Rect::new(x, y, width, height)
    }

    fn menu_items(&self) -> &'static [MenuItem<'static>] {
        match &self.view {
            S3ModalView::List => S3_LIST_MENU,
            S3ModalView::Create | S3ModalView::Edit { .. } => S3_FORM_MENU,
        }
    }
}

impl std::fmt::Debug for S3DestinationsModal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3DestinationsModal")
            .field("view", &self.view)
            .field("destinations", &self.destinations)
            .finish_non_exhaustive()
    }
}
