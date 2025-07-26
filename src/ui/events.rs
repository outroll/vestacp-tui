use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent};
use tracing::{debug_span, error, info, warn};

use crate::config::save_properties;
use crate::container_ctrl::{restart_container, start_container, stop_container};
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::widgets::modal::{
    CreateProperty, DeleteProperty, DeploymentKey, EditProperty, Help, Modal, SmallScreen,
};

impl App {
    #[tracing::instrument(skip(self), level = tracing::Level::DEBUG)]
    pub fn handle_events(&mut self) -> std::io::Result<()> {
        let event = event::read()?;
        if self.show_screen_too_small_modal && !SmallScreen::dismissed() {
            let dismiss = SmallScreen::handle_event(&event);
            if dismiss {
                self.show_screen_too_small_modal = false;
            }

            return Ok(());
        }

        if self.show_container_status_modal {
            handle_container_status_modal_events(self, &event);
            return Ok(());
        } else if let Focus::Modal(modal) = &mut self.focus {
            let span = debug_span!("handle_events", ?modal);
            let _enter = span.enter();
            let should_close = match &mut **modal {
                Modal::Help(_) => Help::handle_event(&event),
                Modal::SmallScreen(_) => {
                    // This isn't really ever matched, because SmallScreen modal is rendered separately
                    // in a "super priority" kind of way. But I'll leave this here for completeness
                    SmallScreen::handle_event(&event)
                }
                Modal::CreateProperty(create_property) => {
                    let (should_quit, created_property) = create_property.handle_event(&event);
                    if let Some(property) = created_property {
                        info!(?property, "New property created");
                        self.finish_create_property(property);
                    }
                    should_quit
                }
                Modal::EditProperty(edit_property) => {
                    let (should_quit, edited_property) = edit_property.handle_event(&event);
                    match (edited_property, self.properties.selected_mut()) {
                        (Some(edited), Some(selected)) => {
                            *selected = edited.clone();
                            save_properties(&self.properties);
                        }
                        (Some(_), None) => {
                            error!("Edited property but didn't have any property selected!!");
                        }
                        _ => {}
                    };
                    should_quit
                }
                Modal::DeleteProperty(delete_property) => {
                    let (should_quit, should_delete) = delete_property.handle_event(&event);
                    if should_delete {
                        self.properties.remove_selected();
                    }
                    save_properties(&self.properties);
                    should_quit
                }
                Modal::DeploymentKey(deployment_key) => {
                    let (should_quit, new_key) = deployment_key.handle_event(&event);
                    if let (Some(new_key), Some(prop)) = (new_key, self.properties.selected_mut()) {
                        if prop.deployment_key.is_some() {
                            warn!(prop.name, "Old deployment key being overriden");
                        }
                        prop.deployment_key = Some(new_key);
                        save_properties(&self.properties);
                    }
                    should_quit
                }
            };
            should_close.then(|| self.focus = Focus::Properties);
            return Ok(());
        }
        // No modal is open.
        if let Focus::Properties = self.focus {
            if self.properties.handle_event(&event) {
                self.exit = true;
            }
        }

        handle_global_events(self, &event);

        Ok(())
    }
}

fn handle_container_status_modal_events(app: &mut App, event: &Event) {
    if let Event::Key(KeyEvent {
        code: KeyCode::Enter | KeyCode::Esc,
        ..
    }) = event
    {
        app.show_container_status_modal = false;
        app.container_status_output.clear();
    }
}

fn handle_global_events(app: &mut App, event: &Event) {
    if let Event::Key(key) = event {
        match key.code {
            KeyCode::Char('q') => {
                // Quit application
                app.exit = true;
            }
            KeyCode::Tab => {
                handle_tab_navigation(app);
            }
            KeyCode::BackTab => {
                if app.container_list_focused {
                    app.container_list_focused = false;
                }
            }
            KeyCode::Up => {
                handle_up_navigation(app);
            }
            KeyCode::Down => {
                handle_down_navigation(app);
            }
            KeyCode::Enter => {
                handle_enter_key(app);
            }
            KeyCode::Char('a') => {
                app.focus = Focus::Modal(Box::new(Modal::CreateProperty(CreateProperty::new(
                    app.templates.clone(),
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
            KeyCode::Char('r') => {
                handle_restart_container(app);
            }
            KeyCode::Char('s') => {
                handle_stop_container(app);
            }
            KeyCode::Char('t') => {
                handle_start_container(app);
            }
            _ => {}
        }
    }
}

fn handle_tab_navigation(app: &mut App) {
    if !app.properties.is_empty() {
        if app.container_list_focused {
            app.container_list_focused = false;
        } else if let Some(property) = app.properties.selected() {
            if !property.containers.is_empty() {
                app.container_list_focused = true;
                app.selected_container = 0;
            }
        }
    }
}

fn handle_up_navigation(app: &mut App) {
    if app.container_list_focused {
        app.selected_container = app.selected_container.saturating_sub(1);
    }
}

fn handle_down_navigation(app: &mut App) {
    if app.container_list_focused {
        app.selected_container = app.selected_container.saturating_add(1);
    }
}

fn handle_enter_key(app: &App) {
    if app.container_list_focused {
        // Placeholder: could show container details or actions
    }
}

fn handle_restart_container(app: &mut App) {
    if !app.container_list_focused || app.properties.is_empty() {
        return;
    }
    if let (Some(property), selected_container) =
        (app.properties.selected(), app.selected_container)
    {
        if !property.containers.is_empty() && selected_container < property.containers.len() {
            let container_name = &property.containers[selected_container];
            let (_success, msg) = restart_container(container_name, "incus");
            app.container_status_output = msg;
            app.show_container_status_modal = true;
        }
    }
}

fn handle_stop_container(app: &mut App) {
    if app.container_list_focused && !app.properties.is_empty() {
        if let (Some(property), selected_container) =
            (app.properties.selected(), app.selected_container)
        {
            if !property.containers.is_empty() && selected_container < property.containers.len() {
                let container_name = &property.containers[selected_container];
                let (_success, msg) = stop_container(container_name, "incus");
                app.container_status_output = msg;
                app.show_container_status_modal = true;
            }
        }
    }
}

fn handle_start_container(app: &mut App) {
    if app.container_list_focused && !app.properties.is_empty() {
        if let (Some(property), selected_container) =
            (app.properties.selected(), app.selected_container)
        {
            if !property.containers.is_empty() && selected_container < property.containers.len() {
                let container_name = &property.containers[selected_container];
                let (_success, msg) = start_container(container_name, "incus");
                app.container_status_output = msg;
                app.show_container_status_modal = true;
            }
        }
    }
}
