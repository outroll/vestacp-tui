use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tracing::{debug_span, error, info, warn};

use crate::config::save_properties;
use crate::container_ctrl::{
    exec_bash_in_container, restart_container, start_container, stop_container,
};
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::widgets::modal::{
    CreateProperty, DeleteProperty, DeploymentKey, EditProperty, Help, Modal, SmallScreen,
};

#[tracing::instrument(skip(app), level = tracing::Level::DEBUG)]
pub fn handle_events(app: &mut App, key: KeyEvent) {
    if app.show_container_status_modal {
        handle_container_status_modal_events(app, key)
    } else if let Focus::Properties = app.focus {
        if app.properties.handle_event(&Event::Key(key)) {
            app.exit = true;
        }
    } else if let Focus::Modal(modal) = &mut app.focus {
        let span = debug_span!("handle_events", ?modal);
        let _enter = span.enter();

        let should_close = match &mut **modal {
            Modal::Help(_) => Help::handle_event(&Event::Key(key)),
            Modal::SmallScreen(_) => SmallScreen::handle_event(&Event::Key(key)),
            Modal::CreateProperty(create_property) => {
                let (should_quit, created_property) =
                    create_property.handle_event(&Event::Key(key));
                if let Some(property) = created_property {
                    info!(?property, "New property created");
                    app.finish_create_property(property);
                }
                should_quit
            }
            Modal::EditProperty(edit_property) => {
                let (should_quit, edited_property) = edit_property.handle_event(&Event::Key(key));
                match (edited_property, app.properties.selected_mut()) {
                    (Some(edited), Some(selected)) => {
                        *selected = edited.clone();
                        save_properties(&app.properties);
                    }
                    (Some(_), None) => {
                        error!("Edited property but didn't have any property selected!!");
                    }
                    _ => {}
                };
                should_quit
            }
            Modal::DeleteProperty(delete_property) => {
                let (should_quit, should_delete) = delete_property.handle_event(&Event::Key(key));
                if should_delete {
                    app.properties.remove_selected();
                }
                save_properties(&app.properties);
                should_quit
            }
            Modal::DeploymentKey(deployment_key) => {
                let (should_quit, new_key) = deployment_key.handle_event(&Event::Key(key));
                if let (Some(new_key), Some(prop)) = (new_key, app.properties.selected_mut()) {
                    if prop.deployment_key.is_some() {
                        warn!(prop.name, "Old deployment key being overriden");
                    }
                    prop.deployment_key = Some(new_key);
                    save_properties(&app.properties);
                }
                should_quit
            }
        };
        should_close.then(|| app.focus = Focus::Properties);
        return;
    }
    if app.show_bash_modal {
        handle_bash_modal_events(app, key)
    } else {
        handle_main_events(app, key)
    }
}

fn handle_container_status_modal_events(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Esc => {
            app.show_container_status_modal = false;
            app.container_status_output.clear();
        }
        _ => {}
    }
}

fn handle_bash_modal_events(app: &mut App, key: KeyEvent) {
    if key.code == KeyCode::Esc {
        app.show_bash_modal = false;
        app.bash_output.clear();
    }
}

fn handle_main_events(app: &mut App, key: KeyEvent) {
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
        KeyCode::Char('b') => {
            handle_bash_command(app);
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

fn handle_bash_command(app: &mut App) {
    if app.container_list_focused && !app.properties.is_empty() {
        if let (Some(property), selected_container) =
            (app.properties.selected(), app.selected_container)
        {
            if let Some(container_name) = property.containers.get(selected_container) {
                app.bash_output = exec_bash_in_container(container_name, "incus");
                app.show_bash_modal = true;
            }
        }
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
