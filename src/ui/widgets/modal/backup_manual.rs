//! Modal for creating manual (one-time) backups or snapshots.

use async_trait::async_trait;
use chrono::Utc;
use crossterm::event::{Event, KeyCode, KeyEvent};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use tracing::{debug, error};
use tui_input::Input;
use tui_input::backend::crossterm::EventHandler;

use crate::models::snapshot::{CreateSnapshotRequest, InstanceSnapshot};
use crate::models::{BackupMetadata, BackupType};
use crate::s3;
use crate::ui::widgets::modal::{Modal, ModalAction, ModalStateAccess};

/// Modal for creating manual backups or snapshots.
pub(crate) struct BackupManualModal {
    /// Instance name to backup
    instance_name: String,
    /// Selected backup type
    backup_type: BackupType,
    /// Selected S3 destination (if backup type is Backup)
    selected_s3_destination: Option<String>,
    /// S3 destination list state
    s3_list_state: ListState,
    /// Optional backup name
    backup_name: Input,
    /// Currently focused field
    focused_field: BackupFormField,
    /// Error message
    error_message: Option<String>,
    /// Operation in progress
    operation_in_progress: bool,
}

#[derive(Debug, PartialEq)]
enum BackupFormField {
    BackupType,
    S3Destination,
    BackupName,
}

impl BackupManualModal {
    /// Creates a new manual backup modal for the given instance.
    pub(crate) fn new(instance_name: String, settings: &crate::models::Settings) -> Self {
        // Pre-select last used backup type and S3 destination
        let backup_type = settings.last_backup_type.unwrap_or(BackupType::Snapshot);
        let selected_s3_destination = if backup_type == BackupType::Backup {
            settings.last_s3_destination_id.clone()
        } else {
            None
        };

        let mut s3_list_state = ListState::default();
        if let Some(dest_id) = &selected_s3_destination {
            // Find index of selected destination
            if let Some(idx) = settings
                .s3_destinations
                .iter()
                .position(|d| &d.id == dest_id)
            {
                s3_list_state.select(Some(idx));
            }
        }

        Self {
            instance_name,
            backup_type,
            selected_s3_destination,
            s3_list_state,
            backup_name: Input::default(),
            focused_field: BackupFormField::BackupType,
            error_message: None,
            operation_in_progress: false,
        }
    }

    fn handle_navigation(&mut self, event: &Event, settings: &crate::models::Settings) {
        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) => {
                self.focused_field = match self.focused_field {
                    BackupFormField::BackupType => BackupFormField::BackupName,
                    BackupFormField::S3Destination => BackupFormField::BackupType,
                    BackupFormField::BackupName => {
                        if self.backup_type == BackupType::Backup
                            && !settings.s3_destinations.is_empty()
                        {
                            BackupFormField::S3Destination
                        } else {
                            BackupFormField::BackupType
                        }
                    }
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) => {
                self.focused_field = match self.focused_field {
                    BackupFormField::BackupType => {
                        if self.backup_type == BackupType::Backup
                            && !settings.s3_destinations.is_empty()
                        {
                            BackupFormField::S3Destination
                        } else {
                            BackupFormField::BackupName
                        }
                    }
                    BackupFormField::S3Destination => BackupFormField::BackupName,
                    BackupFormField::BackupName => BackupFormField::BackupType,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Left,
                ..
            }) if self.focused_field == BackupFormField::BackupType => {
                self.backup_type = match self.backup_type {
                    BackupType::Snapshot => BackupType::Backup,
                    BackupType::Backup => BackupType::Snapshot,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Right,
                ..
            }) if self.focused_field == BackupFormField::BackupType => {
                self.backup_type = match self.backup_type {
                    BackupType::Snapshot => BackupType::Backup,
                    BackupType::Backup => BackupType::Snapshot,
                };
            }
            Event::Key(KeyEvent {
                code: KeyCode::Up, ..
            }) if self.focused_field == BackupFormField::S3Destination => {
                if !settings.s3_destinations.is_empty() {
                    let current = self.s3_list_state.selected().unwrap_or(0);
                    let new_idx = if current == 0 {
                        settings.s3_destinations.len() - 1
                    } else {
                        current - 1
                    };
                    self.s3_list_state.select(Some(new_idx));
                    self.selected_s3_destination =
                        Some(settings.s3_destinations[new_idx].id.clone());
                }
            }
            Event::Key(KeyEvent {
                code: KeyCode::Down,
                ..
            }) if self.focused_field == BackupFormField::S3Destination => {
                if !settings.s3_destinations.is_empty() {
                    let current = self.s3_list_state.selected().unwrap_or(0);
                    let new_idx = if current >= settings.s3_destinations.len() - 1 {
                        0
                    } else {
                        current + 1
                    };
                    self.s3_list_state.select(Some(new_idx));
                    self.selected_s3_destination =
                        Some(settings.s3_destinations[new_idx].id.clone());
                }
            }
            _ => {
                if self.focused_field == BackupFormField::BackupName {
                    self.backup_name.handle_event(event);
                }
            }
        }
    }

    async fn create_backup(
        &mut self,
        state: &mut ModalStateAccess<'_>,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        if self.operation_in_progress {
            return Ok(ModalAction::None);
        }

        // Validate
        if self.backup_type == BackupType::Backup {
            if state.settings.s3_destinations.is_empty() {
                self.error_message =
                    Some("No S3 destinations configured. Create one first.".to_string());
                return Ok(ModalAction::None);
            }

            if self.selected_s3_destination.is_none() {
                self.error_message = Some("Please select an S3 destination".to_string());
                return Ok(ModalAction::None);
            }
        }

        self.operation_in_progress = true;

        // Generate backup name if empty
        let backup_name = if self.backup_name.value().trim().is_empty() {
            let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
            format!("manual-{timestamp}")
        } else {
            self.backup_name.value().trim().to_string()
        };

        // Remember the user's choice
        state.settings.last_backup_type = Some(self.backup_type);
        if self.backup_type == BackupType::Backup {
            state.settings.last_s3_destination_id = self.selected_s3_destination.clone();
        }

        // Spawn background task to perform backup
        let instance_name = self.instance_name.clone();
        let backup_type = self.backup_type;
        let s3_destination_id = self.selected_s3_destination.clone();
        let settings = state.settings.clone();

        state.background_task_tracker.spawn(async move {
            match backup_type {
                BackupType::Snapshot => {
                    // Create local snapshot
                    let request = CreateSnapshotRequest::new(&backup_name);
                    match InstanceSnapshot::create_instant_snapshot_async(&instance_name, &request)
                        .await
                    {
                        Ok(_) => {
                            debug!("Snapshot {} created successfully", backup_name);
                        }
                        Err(e) => {
                            error!("Failed to create snapshot {}: {}", backup_name, e);
                        }
                    }
                }
                BackupType::Backup => {
                    // Create backup and upload to S3
                    match Self::create_and_upload_backup(
                        &instance_name,
                        &backup_name,
                        &s3_destination_id.expect("S3 destination should be set"),
                        &settings,
                    )
                    .await
                    {
                        Ok(()) => {
                            debug!("Backup {} created and uploaded successfully", backup_name);
                        }
                        Err(e) => {
                            error!("Failed to create/upload backup {}: {}", backup_name, e);
                        }
                    }
                }
            }
        });

        // Close modal immediately - operation continues in background
        Ok(ModalAction::Close)
    }

    async fn create_and_upload_backup(
        instance_name: &str,
        backup_name: &str,
        s3_destination_id: &str,
        settings: &crate::models::Settings,
    ) -> Result<(), Box<dyn std::error::Error + Send>> {
        // Find S3 destination
        let s3_dest = settings
            .s3_destinations
            .iter()
            .find(|d| d.id == s3_destination_id)
            .ok_or_else(|| {
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("S3 destination not found: {s3_destination_id}"),
                )) as Box<dyn std::error::Error + Send>
            })?;

        // Create backup via Incus API
        debug!(
            "Creating backup {} for instance {}",
            backup_name, instance_name
        );
        BackupMetadata::create_backup(instance_name, backup_name)
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send>)?;

        // Export backup to temporary file
        let temp_path = std::env::temp_dir().join(format!("{backup_name}.tar"));
        debug!("Exporting backup to {:?}", temp_path);
        BackupMetadata::export_backup(instance_name, backup_name, &temp_path)
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send>)?;

        // Upload to S3 with compression
        let s3_key = format!("backups/{instance_name}/{backup_name}.tar.gz");
        debug!("Uploading backup to S3: {}", s3_key);
        s3::compress_and_upload(&temp_path, s3_dest, &s3_key)
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send>)?;

        // Clean up temporary file
        if let Err(e) = tokio::fs::remove_file(&temp_path).await {
            error!("Failed to remove temporary backup file: {}", e);
        }

        // Delete backup from Incus (we have it in S3 now)
        if let Err(e) = BackupMetadata::delete_backup(instance_name, backup_name)
            .await
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send>)
        {
            error!("Failed to delete local backup after S3 upload: {}", e);
        }

        Ok(())
    }

    fn render_form(&mut self, area: Rect, buf: &mut Buffer, settings: &crate::models::Settings) {
        Clear.render(area, buf);

        let chunks = Layout::vertical([
            Constraint::Length(3), // backup type
            Constraint::Length(6), // S3 destination (conditional)
            Constraint::Length(3), // backup name
            Constraint::Length(3), // help text
        ])
        .split(area);

        // Backup type selector
        let type_text = match self.backup_type {
            BackupType::Snapshot => "[X] Snapshot (local)  [ ] Backup (zip)",
            BackupType::Backup => "[ ] Snapshot (local)  [X] Backup (zip)",
        };
        Block::default()
            .borders(Borders::ALL)
            .title("Backup Type")
            .border_style(if self.focused_field == BackupFormField::BackupType {
                Style::default().yellow()
            } else {
                Style::default()
            })
            .render(chunks[0], buf);
        Paragraph::new(type_text).render(
            chunks[0].inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            buf,
        );

        // S3 destination selector (only if Backup type)
        if self.backup_type == BackupType::Backup {
            if settings.s3_destinations.is_empty() {
                Block::default()
                    .borders(Borders::ALL)
                    .title("S3 Destination")
                    .render(chunks[1], buf);
                Paragraph::new("No S3 destinations configured")
                    .style(Style::default().fg(Color::Red))
                    .render(
                        chunks[1].inner(Margin {
                            horizontal: 1,
                            vertical: 1,
                        }),
                        buf,
                    );
            } else {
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
                            .border_style(
                                if self.focused_field == BackupFormField::S3Destination {
                                    Style::default().yellow()
                                } else {
                                    Style::default()
                                },
                            ),
                    )
                    .highlight_style(Style::default().black().on_yellow().bold())
                    .highlight_symbol("> ");

                StatefulWidget::render(list, chunks[1], buf, &mut self.s3_list_state);
            }
        }

        // Backup name input
        let name_block = Block::default()
            .borders(Borders::ALL)
            .title("Backup Name (optional, auto-generated if empty)")
            .border_style(if self.focused_field == BackupFormField::BackupName {
                Style::default().yellow()
            } else {
                Style::default()
            });
        name_block.render(chunks[2], buf);
        Paragraph::new(self.backup_name.value()).render(
            chunks[2].inner(Margin {
                horizontal: 1,
                vertical: 1,
            }),
            buf,
        );

        // Help text
        let help_text = if self.operation_in_progress {
            "Creating backup in background..."
        } else {
            "[↑↓] Navigate  [←→] Toggle type  [Enter] Create  [Esc] Cancel"
        };
        Paragraph::new(help_text).centered().render(chunks[3], buf);
    }
}

#[async_trait]
impl Modal for BackupManualModal {
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>> {
        if matches!(event, Event::Key(_)) {
            self.error_message = None;
        }

        if self.operation_in_progress {
            // Don't process events while operation is in progress
            return Ok(ModalAction::None);
        }

        match event {
            Event::Key(KeyEvent {
                code: KeyCode::Esc, ..
            }) => Ok(ModalAction::Close),
            Event::Key(KeyEvent {
                code: KeyCode::Enter,
                ..
            }) => self.create_backup(state).await,
            _ => {
                self.handle_navigation(event, state.settings);
                Ok(ModalAction::None)
            }
        }
    }

    fn render_modal(&mut self, f: &mut Frame) {
        let area = self.popup_area(f.area());

        // Title
        let title = format!("Create Backup - {}", self.instance_name);
        let block = Block::default().borders(Borders::ALL).title(title);
        block.render(area, f.buffer_mut());

        let inner = area.inner(Margin {
            horizontal: 1,
            vertical: 1,
        });

        // Clone settings to avoid borrow issues
        // FIXME: Need proper way to access settings
        self.render_form(inner, f.buffer_mut(), &crate::models::Settings::default());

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
            Constraint::Percentage(20),
            Constraint::Percentage(60),
            Constraint::Percentage(20),
        ])
        .split(area);

        let horizontal = Layout::horizontal([
            Constraint::Percentage(15),
            Constraint::Percentage(70),
            Constraint::Percentage(15),
        ])
        .split(vertical[1]);

        horizontal[1]
    }
}

impl std::fmt::Debug for BackupManualModal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackupManualModal")
            .field("instance_name", &self.instance_name)
            .field("backup_type", &self.backup_type)
            .finish_non_exhaustive()
    }
}
