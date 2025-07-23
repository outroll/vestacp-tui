use rand::distr::Alphanumeric;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use sha2::{Digest, Sha512};
use tracing::error;

use crate::config::save_properties;
use crate::container_ctrl::{
    exec_bash_in_container, restart_container, start_container, stop_container,
};
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::widgets::modal::{
    CreateProperty, DeleteProperty, EditProperty, Help, Modal, SmallScreen,
};

pub fn handle_events(app: &mut App, key: KeyEvent) {
    if app.show_container_status_modal {
        handle_container_status_modal_events(app, key)
    } else if let Focus::Properties = app.focus {
        if app.properties.handle_event(&Event::Key(key)) {
            app.exit = true;
        }
    } else if let Focus::Modal(modal) = &mut app.focus {
        let should_close = match &mut **modal {
            Modal::Help(_) => Help::handle_event(&Event::Key(key)),
            Modal::SmallScreen(_) => SmallScreen::handle_event(&Event::Key(key)),
            Modal::CreateProperty(create_property) => {
                let (should_quit, created_property) =
                    create_property.handle_event(&Event::Key(key));
                if let Some(property) = created_property {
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
        };
        should_close.then(|| app.focus = Focus::Properties);
        return;
    }
    if app.show_deployment_key_modal {
        handle_deployment_key_modal_events(app, key)
    } else if app.show_edit_modal && !app.properties.is_empty() {
        handle_edit_modal_events(app, key)
    } else if app.show_bash_modal {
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

fn handle_deployment_key_modal_events(app: &mut App, key: KeyEvent) {
    match (
        key.code,
        app.properties.selected_mut(),
        app.selected_container,
    ) {
        (KeyCode::Enter, Some(property), _) => {
            // Save the hash of the key to the property
            let mut hasher = Sha512::new();
            hasher.update(app.deployment_key_value.as_bytes());
            let hash = hasher.finalize();
            let hash_hex = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
            property.deployment_key = Some(hash_hex);
            save_properties(&app.properties);
            app.show_deployment_key_modal = false;
            app.deployment_key_value.clear();
        }
        (KeyCode::Esc, _, _) => {
            // Cancel: do not save the key
            app.show_deployment_key_modal = false;
            app.deployment_key_value.clear();
        }
        _ => {}
    }
}

fn handle_edit_modal_events(app: &mut App, key: KeyEvent) {
    match (
        key.code,
        app.properties.selected_mut(),
        app.selected_container,
    ) {
        (KeyCode::Esc, _, _) => {
            app.show_edit_modal = false;
            app.edit_name_input.clear();
        }
        (KeyCode::Char(c), _, _) => {
            app.edit_name_input.push(c);
        }
        (KeyCode::Backspace, _, _) => {
            app.edit_name_input.pop();
        }
        (KeyCode::Enter, Some(property), _) => {
            // Save the new name to the property
            property.name = app.edit_name_input.clone();
            save_properties(&app.properties);
            app.show_edit_modal = false;
            app.edit_name_input.clear();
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
            handle_deployment_key(app);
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

fn handle_deployment_key(app: &mut App) {
    // Get deployment key
    if let Some(property) = app.properties.selected() {
        app.deployment_key_value = property
            .deployment_key
            .clone()
            .unwrap_or_else(generate_deployment_key);
        app.show_deployment_key_modal = true;
    }

    /// Generates a new deployment key consisting of 64 random alphanumeric characters.
    fn generate_deployment_key() -> String {
        use rand::{Rng as _, rng};

        rng()
            .sample_iter(&Alphanumeric)
            .take(64)
            .map(char::from)
            .collect()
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
