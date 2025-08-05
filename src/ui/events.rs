use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, poll};
use tracing::{debug_span, error, info, warn};

use crate::models::{Property, TEMPLATES};
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::widgets::modal::{
    CreateProperty, DeleteProperty, DeploymentKey, EditProperty, Help, Modal,
    PropertyCreationStatus, SmallScreen,
};

impl App {
    #[tracing::instrument(skip(self), level = tracing::Level::TRACE)]
    pub(crate) fn handle_events(&mut self, poll_timeout: Duration) -> std::io::Result<()> {
        let event = if poll(poll_timeout)? {
            event::read()?
        } else {
            return Ok(());
        };

        if self.show_screen_too_small_modal && !SmallScreen::dismissed() {
            let dismiss = SmallScreen::handle_event(&event);
            if dismiss {
                self.show_screen_too_small_modal = false;
            }

            return Ok(());
        }

        match &mut self.focus {
            Focus::Modal(modal) => {
                let span = debug_span!("handle_events", %modal);
                let _enter = span.enter();
                let should_close = match &mut **modal {
                    Modal::Help(_) => Help::handle_event(&event),
                    Modal::SmallScreen(_) => {
                        // This isn't really ever matched, because SmallScreen modal is rendered separately
                        // in a "super priority" kind of way. But I'll leave this here for completeness
                        SmallScreen::handle_event(&event)
                    }
                    Modal::CreateProperty(create_property) => {
                        let (should_close, built_property) = create_property.handle_event(&event);
                        let has_errored = if let Some(property) = built_property {
                            info!(?property, "Creating new property");

                            let property = match property {
                                PropertyCreationStatus::FillVariables(fill_variables) => {
                                    self.focus = Focus::Modal(Box::new(Modal::FillVariables(
                                        fill_variables,
                                    )));
                                    return Ok(());
                                }
                                PropertyCreationStatus::Done(property) => property,
                            };

                            if let Err(err) = self.finish_create_property(property) {
                                tracing::error!(
                                    ?err,
                                    "Failed to finish creating property. This is a bug, please report it on https://github.com/outroll/vestacp-lite."
                                );
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        should_close && !has_errored
                    }
                    Modal::FillVariables(fill_variables) => {
                        fill_variables.handle_event(&event);
                        false
                    }
                    Modal::EditProperty(edit_property) => {
                        let (should_close, edited_property) = edit_property.handle_event(&event);
                        match (edited_property, self.properties.selected_mut()) {
                            (Some(edited), Some(selected)) => {
                                *selected = edited.clone();
                                let r = Property::save_properties(&self.properties);
                                if let Err(err) = r {
                                    error!(?err, "Error saving properties");
                                }
                            }
                            (Some(_), None) => {
                                error!("Edited property but didn't have any property selected!!");
                            }
                            _ => {}
                        }
                        should_close
                    }
                    Modal::DeleteProperty(delete_property) => {
                        let (should_close, should_delete) = delete_property.handle_event(&event);
                        if should_delete {
                            self.properties.remove_selected();
                            let r = Property::save_properties(&self.properties);
                            if let Err(err) = r {
                                error!(?err, "Error saving properties");
                            }
                        }
                        should_close
                    }
                    Modal::DeploymentKey(deployment_key) => {
                        let (should_close, new_key) = deployment_key.handle_event(&event);
                        if let (Some(new_key), Some(prop)) =
                            (new_key, self.properties.selected_mut())
                        {
                            if prop.deployment_key.is_some() {
                                warn!(prop.name, "Old deployment key being overriden");
                            }
                            prop.deployment_key = Some(new_key);
                            let r = Property::save_properties(&self.properties);
                            if let Err(err) = r {
                                error!(?err, "Error saving properties");
                            }
                        }
                        should_close
                    }
                };
                should_close.then(|| self.focus = Focus::Properties);
                return Ok(());
            }
            // No modal is open.
            Focus::Properties | Focus::Containers => {
                if self.properties.handle_event(&event) {
                    self.exit = true;
                }
            }
        }

        handle_global_events(self, &event);

        Ok(())
    }
}

fn handle_global_events(app: &mut App, event: &Event) {
    if let Event::Key(key) = event {
        match key.code {
            KeyCode::Char('q') => {
                // Quit application
                app.exit = true;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                match (&app.focus, app.properties.selected().is_some()) {
                    (Focus::Properties, true) => app.focus = Focus::Containers,
                    (Focus::Containers, _) => app.focus = Focus::Properties,
                    _ => {}
                }
            }
            KeyCode::Enter => app.focus = Focus::Containers,
            KeyCode::Char('a') => {
                app.focus = Focus::Modal(Box::new(Modal::CreateProperty(CreateProperty::new(
                    // Arcs are cheap clone
                    TEMPLATES.values().cloned(),
                ))));
            }
            KeyCode::Char('d') => {
                if let Some(property) = app.properties.selected() {
                    app.focus = Focus::Modal(Box::new(Modal::DeleteProperty(DeleteProperty::new(
                        property.domain.clone(),
                    ))));
                }
            }
            KeyCode::Char('e') => {
                if let Some(property) = app.properties.selected() {
                    app.focus = Focus::Modal(Box::new(Modal::EditProperty(EditProperty::new(
                        property.clone(),
                    ))));
                }
            }
            KeyCode::Char('h') => {
                app.focus = Focus::Modal(Box::new(Modal::Help(Help)));
            }
            KeyCode::Char('k') => {
                if let Some(property) = app.properties.selected() {
                    app.focus = Focus::Modal(Box::new(Modal::DeploymentKey(DeploymentKey::new(
                        property.deployment_key.clone(),
                    ))));
                }
            }
            _ => {}
        }
    }
}
