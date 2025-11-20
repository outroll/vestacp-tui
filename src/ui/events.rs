use std::sync::{Arc, RwLock};

use crossterm::event::{Event, KeyCode, KeyModifiers, MouseEvent, MouseEventKind};
use itertools::Itertools as _;
use ratatui::layout::Position;
use tracing::{debug, info};

use crate::models::{TEMPLATES, Template};
use crate::state::{Focus, State};
use crate::ui::clickable::{Clickable, ClickableStateAccess};
use crate::ui::widgets::modal::{
    ActionConfirmation, BackupChoiceModal, CreateProperty, DeploymentKey, EditProperty,
    ErrorMessage, Help, Modal, ModalAction, ModalStateAccess, S3DestinationsModal, SchedulerModal,
    SmallScreen, SnapshotSelection,
};

impl State {
    /// Handle input events and update the UI state accordingly.
    ///
    /// `&Frame` is taken to allow for dynamic layout adjustments based on the current frame size, for example.
    /// It is not meant to make render calls
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    pub(crate) async fn handle_event(&mut self, event: &Event) {
        {
            let mut modal_state = ModalStateAccess {
                properties: &mut self.properties,
                scheduler_client: &mut self.scheduler_client,
                settings: &mut self.settings,
                background_task_tracker: &self.background_task_tracker,
            };
            if self.small_screen {
                let mut small_screen_modal = SmallScreen;
                let action = match small_screen_modal
                    .handle_event(event, &mut modal_state)
                    .await
                {
                    Ok(action) => action,
                    Err(err) => {
                        self.error_message = Some(ErrorMessage(err));
                        return;
                    }
                };
                if let ModalAction::Close = action {
                    self.small_screen = false;
                }
                return;
            }

            // An error message is basically the same as any other modal, but with higher priority.
            if let Some(modal) = &mut self.error_message {
                let action = match modal.handle_event(event, &mut modal_state).await {
                    Ok(action) => action,
                    Err(err) => {
                        self.error_message = Some(ErrorMessage(err));
                        return;
                    }
                };
                match action {
                    ModalAction::None => {}
                    ModalAction::Close => self.error_message = None,
                    ModalAction::TransitionTo(new_focus) => {
                        self.focus = new_focus;
                    }
                    ModalAction::ApplyUpdate(release) => {
                        self.pending_update = Some(release);
                        self.exit = true;
                    }
                }
                // A modal is open, so any other event is ignored.
                return;
            }

            match &mut self.focus {
                Focus::Modal(modal) => {
                    let action = match modal.handle_event(event, &mut modal_state).await {
                        Ok(action) => action,
                        Err(err) => {
                            self.error_message = Some(ErrorMessage(err));
                            return;
                        }
                    };
                    match action {
                        ModalAction::None => {}
                        ModalAction::Close => {
                            self.focus = Focus::default();
                        }
                        ModalAction::TransitionTo(new_focus) => {
                            self.focus = new_focus;
                        }
                        ModalAction::ApplyUpdate(release) => {
                            self.pending_update = Some(release);
                            self.exit = true;
                        }
                    }
                    return;
                }
                Focus::Properties => {
                    self.properties.handle_event(event);
                }
                Focus::Instances => {
                    let selection_changed = self.instances.handle_event(event);
                    if selection_changed {
                        self.instance_details_scroll = 0;
                    }
                    self.handle_instance_details_scroll(event);
                }
            }
        }
        // Handle mouse events for clickable UI
        if let Event::Mouse(mouse) = event {
            self.handle_mouse_event(*mouse);
        }

        self.handle_global_events(event).await;
    }

    fn handle_mouse_event(&mut self, mouse: MouseEvent) {
        match mouse.kind {
            MouseEventKind::Down(_) => {
                let pos = Position {
                    x: mouse.column,
                    y: mouse.row,
                };
                let state_access = &mut ClickableStateAccess {
                    focus: &mut self.focus,
                };

                self.properties.handle_mouse_click(state_access, pos);
                self.instances.handle_mouse_click(state_access, pos);
            }
            MouseEventKind::ScrollUp => {
                // Check if mouse is over instance details panel
                if self.instance_details_area.contains(Position {
                    x: mouse.column,
                    y: mouse.row,
                }) {
                    self.instance_details_scroll = self.instance_details_scroll.saturating_sub(3);
                }
            }
            MouseEventKind::ScrollDown => {
                // Check if mouse is over instance details panel
                if self.instance_details_area.contains(Position {
                    x: mouse.column,
                    y: mouse.row,
                }) {
                    self.instance_details_scroll = self.instance_details_scroll.saturating_add(3);
                }
            }
            _ => {}
        }
    }

    async fn handle_global_events(&mut self, event: &Event) {
        let Event::Key(key) = event else { return };

        // Handle CTRL+C to exit
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            tracing::info!("CTRL+C pressed, exiting gracefully");
            self.exit = true;
            return;
        }

        match key.code {
            KeyCode::Char('q' | 'Q') | KeyCode::Esc => {
                self.exit = true;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                self.handle_tab_navigation();
            }
            KeyCode::Enter => {
                self.handle_enter_key();
            }
            KeyCode::Char('.') => {
                // Cycle to next menu page
                if let Some(menu) = &mut self.menu {
                    menu.cycle_page();
                }
            }
            KeyCode::Char('a') => {
                self.handle_add_property();
            }
            KeyCode::Char('d') => {
                self.handle_delete_property().await;
            }
            KeyCode::Char('e') => {
                self.handle_edit_property();
            }
            KeyCode::Char('h') => {
                self.focus = Focus::Modal(Box::new(Help));
            }
            // KeyCode::Char('k') => {
            // self.handle_deployment_key();
            // }
            KeyCode::Char('b') => {
                self.handle_create_snapshot();
            }
            KeyCode::Char('r' | 'R') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.handle_restore_snapshot().await;
            }
            KeyCode::Char('s' | 'S') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.handle_schedule_snapshots();
            }
            KeyCode::Char('3') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                // Shift+3 = '#' key for S3 destinations management
                self.handle_manage_s3_destinations();
            }
            KeyCode::Char('u' | 'U') if key.modifiers.contains(KeyModifiers::SHIFT) => {
                self.handle_toggle_autoupdate();
            }
            _ => {}
        }
    }

    fn handle_tab_navigation(&mut self) {
        match (&self.focus, self.properties.selected()) {
            (Focus::Properties, _property) => {
                self.focus = Focus::Instances;
                // Auto-select first instance if none is selected
                self.instances.select_first_if_none();
            }
            (Focus::Instances, _) => {
                self.focus = Focus::Properties;
            }
            (Focus::Modal(_), _) => {}
        }
    }

    fn handle_enter_key(&mut self) {
        match &self.focus {
            Focus::Properties => {
                self.focus = Focus::Instances;
                // Auto-select first instance if none is selected
                self.instances.select_first_if_none();
            }
            Focus::Instances | Focus::Modal(_) => {}
        }
    }

    fn handle_add_property(&mut self) {
        let templates: Vec<Arc<RwLock<Template>>> = TEMPLATES
            .get()
            .map(|templates| {
                templates
                    .iter()
                    .sorted_by(|(a, _), (b, _)| a.cmp(b))
                    .map(|(_, val)| val.clone())
                    .collect()
            })
            .unwrap_or_default();

        self.focus = Focus::Modal(Box::new(CreateProperty::new(templates)));
    }

    async fn handle_delete_property(&mut self) {
        if let Some(property) = self.properties.selected() {
            self.focus = Focus::Modal(Box::new(
                ActionConfirmation::delete_property(&property.name, &property.domain).await,
            ));
        }
    }

    fn handle_edit_property(&mut self) {
        if let Some(property) = self.properties.selected() {
            self.focus = Focus::Modal(Box::new(EditProperty::new(property.clone())));
        }
    }

    fn handle_deployment_key(&mut self) {
        if let Some(property) = self.properties.selected() {
            self.focus = Focus::Modal(Box::new(DeploymentKey::new(
                property.deployment_key.clone(),
            )));
        }
    }

    fn handle_create_snapshot(&mut self) {
        // Open choice modal when an instance is selected
        if let Focus::Instances = &mut self.focus
            && let Some(instance) = self.instances.selected_instance()
            && let Some(property) = self.properties.selected()
        {
            info!(
                ?instance,
                "Opening snapshot/backup choice modal for instance"
            );
            self.focus = Focus::Modal(Box::new(BackupChoiceModal::new(
                instance.name.clone(),
                property.domain.clone(),
            )));
            return;
        }

        // Create snapshot for all containers when in properties view
        if let Focus::Properties = &mut self.focus
            && let Some(property) = self.properties.selected()
        {
            info!(
                property_domain = %property.domain,
                "Opening confirmation dialog for all instance snapshot"
            );
            self.focus = Focus::Modal(Box::new(ActionConfirmation::create_snapshot_all_instances(
                property.domain.clone(),
            )));
        }
    }

    async fn handle_restore_snapshot(&mut self) {
        // Restore snapshot - only works when a container is selected
        if let Focus::Instances = &mut self.focus
            && let Some(instance) = self.instances.selected_instance()
            && let Some(property) = self.properties.selected()
        {
            info!(
                ?instance,
                property_domain = %property.domain,
                "Opening snapshot selection modal for restore"
            );
            self.focus = Focus::Modal(Box::new(
                SnapshotSelection::new(instance.clone(), property.domain.clone()).await,
            ));
        }
    }

    fn handle_schedule_snapshots(&mut self) {
        // Schedule snapshots - only works when a container is selected
        if let Focus::Instances = &mut self.focus
            && let Some(instance) = self.instances.selected_instance()
            && let Some(property) = self.properties.selected()
        {
            debug!(
                ?instance,
                property_domain = %property.domain,
                "Opening scheduler modal for instance"
            );
            self.focus = Focus::Modal(Box::new(SchedulerModal::new(
                property,
                instance.name.clone(),
            )));
        }
    }

    fn handle_manage_s3_destinations(&mut self) {
        // Open S3 destinations management modal
        info!("Opening S3 destinations management modal");
        self.focus = Focus::Modal(Box::new(S3DestinationsModal::new(&self.settings)));
    }

    fn handle_toggle_autoupdate(&mut self) {
        use crate::ui::widgets::modal::SettingsChanged;

        // Cycle to the next autoupdate setting
        self.settings.autoupdate = self.settings.autoupdate.cycle();

        info!(
            new_setting = %self.settings.autoupdate,
            "Auto-update setting changed"
        );

        // Show modal with the new setting
        self.focus = Focus::Modal(Box::new(SettingsChanged::new(self.settings.autoupdate)));

        // Save settings to disk
        let properties: Vec<_> = self.properties.properties().cloned().collect();
        let settings = self.settings.clone();
        self.spawn_tracked(async move {
            if let Err(e) = crate::models::Property::save_properties(&properties, &settings).await {
                tracing::error!(error = %e, "Failed to save settings after autoupdate toggle");
            }
        });
    }

    fn handle_instance_details_scroll(&mut self, event: &Event) {
        let Event::Key(key) = event else { return };

        match key.code {
            KeyCode::Left => {
                self.instance_details_scroll = self.instance_details_scroll.saturating_sub(1);
            }
            KeyCode::Right => {
                self.instance_details_scroll = self.instance_details_scroll.saturating_add(1);
            }
            KeyCode::PageUp => {
                self.instance_details_scroll = self.instance_details_scroll.saturating_sub(10);
            }
            KeyCode::PageDown => {
                self.instance_details_scroll = self.instance_details_scroll.saturating_add(10);
            }
            _ => {}
        }
    }
}
