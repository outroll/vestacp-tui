use std::time::Duration;

use itertools::Itertools as _;
use ratatui::crossterm::event::{self, Event, KeyCode, poll};
use tracing::warn;

use crate::models::TEMPLATES;
use crate::ui::state::{Focus, State};
use crate::ui::widgets::ContainerList;
use crate::ui::widgets::modal::{
    ActionConfirmation, CreateProperty, DeploymentKey, EditProperty, ErrorMessage, Help, Modal,
    ModalAction, ModalStateAccess, SmallScreen, SnapshotSelection,
};

impl State {
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    pub(crate) fn handle_events(&mut self, poll_timeout: Duration) -> std::io::Result<()> {
        if !poll(poll_timeout)? {
            return Ok(());
        }
        let event = event::read()?;

        if self.small_screen {
            SmallScreen::handle_event(&event);
            return Ok(());
        }
        {
            let mut modal_state = ModalStateAccess {
                properties: &mut self.properties,
            };

            // An error message is basically the same as any other modal, but with higher priority.
            if let Some(modal) = &mut self.error_message {
                let action = match modal.handle_event(&event, &mut modal_state) {
                    Ok(action) => action,
                    Err(err) => {
                        self.error_message = Some(ErrorMessage(err));
                        return Ok(());
                    }
                };
                match action {
                    ModalAction::None => {}
                    ModalAction::Close => self.error_message = None,
                    ModalAction::TransitionTo(new_focus) => {
                        self.focus = new_focus;
                    }
                }
                // A modal is open, so any other event is ignored.
                return Ok(());
            }

            match &mut self.focus {
                Focus::Modal(modal) => {
                    let action = match modal.handle_event(&event, &mut modal_state) {
                        Ok(action) => action,
                        Err(err) => {
                            self.error_message = Some(ErrorMessage(err));
                            return Ok(());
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
                    }
                    return Ok(());
                }
                Focus::Properties => {
                    self.properties.handle_event(&event);
                }
                Focus::Containers(containerlist) => {
                    containerlist.handle_event(&event);
                }
            }

            self.handle_global_events(&event);

            Ok(())
        }
    }

    fn handle_global_events(&mut self, event: &Event) {
        if let Event::Key(key) = event {
            match key.code {
                KeyCode::Char('q' | 'Q') | KeyCode::Esc => {
                    self.exit = true;
                }
                KeyCode::Tab | KeyCode::BackTab => {
                    match (&self.focus, self.properties.selected()) {
                        (Focus::Properties, property) => {
                            self.focus = Focus::Containers(Box::new(
                                ContainerList::new(property.cloned()).with_first_selected(),
                            ));
                        }
                        (Focus::Containers(_containerlist), _) => self.focus = Focus::Properties,
                        _ => {}
                    }
                }
                KeyCode::Enter => {
                    if let (Focus::Properties, property) = (&self.focus, self.properties.selected())
                    {
                        self.focus = Focus::Containers(Box::new(
                            ContainerList::new(property.cloned()).with_first_selected(),
                        ));
                    }
                }
                KeyCode::Char('a') => {
                    self.focus = Focus::Modal(Box::new(CreateProperty::new(
                        // Iters and Arcs are cheap clone. Use the key only to
                        // sort without accessing Arcs and locking the RwLock
                        TEMPLATES
                            .iter()
                            .sorted_by(|(a, _), (b, _)| a.cmp(b))
                            .map(|(_, val)| val)
                            .cloned(),
                    )));
                }
                KeyCode::Char('d') => {
                    if let Some(property) = self.properties.selected() {
                        self.focus = Focus::Modal(Box::new(ActionConfirmation::delete_property(
                            &property.name,
                            &property.domain,
                        )));
                    }
                }
                KeyCode::Char('e') => {
                    if let Some(property) = self.properties.selected() {
                        self.focus = Focus::Modal(Box::new(EditProperty::new(property.clone())));
                    }
                }
                KeyCode::Char('h') => {
                    self.focus = Focus::Modal(Box::new(Help));
                }
                KeyCode::Char('k') => {
                    if let Some(property) = self.properties.selected() {
                        self.focus = Focus::Modal(Box::new(DeploymentKey::new(
                            property.deployment_key.clone(),
                        )));
                    }
                }
                KeyCode::Char('b') => {
                    // Backup single container - only works when a container is selected
                    if let Focus::Containers(containerlist) = &mut self.focus
                        && let Some(container_name) = containerlist.selected_container_name()
                        && let Some(property) = self.properties.selected()
                    {
                        tracing::info!(
                            %container_name,
                            property_domain = %property.domain,
                            "Opening confirmation dialog for single container snapshot"
                        );
                        self.focus = Focus::Modal(Box::new(ActionConfirmation::create_snapshot_single_container(
                            container_name,
                            property.domain.clone(),
                        )));
                        return;
                    }
                    if let Focus::Properties = &mut self.focus
                        && let Some(property) = self.properties.selected()
                    {
                        tracing::info!(
                            property_domain = %property.domain,
                            "Opening confirmation dialog for all containers snapshot"
                        );
                        self.focus = Focus::Modal(Box::new(ActionConfirmation::create_snapshot_all_containers(
                            property.domain.clone(),
                        )));
                    }
                }
                KeyCode::Char('R') => {
                    // Restore snapshot - only works when a container is selected
                    if let Focus::Containers(containerlist) = &mut self.focus
                        && let Some(container_name) = containerlist.selected_container_name()
                        && let Some(property) = self.properties.selected()
                    {
                        tracing::info!(
                            %container_name,
                            property_domain = %property.domain,
                            "Opening snapshot selection modal for restore"
                        );
                        self.focus = Focus::Modal(Box::new(SnapshotSelection::new(
                            container_name,
                            property.domain.clone(),
                        )));
                    }
                }
                _ => {}
            }
        }
    }
}
