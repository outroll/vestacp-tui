use rand::distr::Alphanumeric;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use sha2::{Digest, Sha512};

use crate::config::save_properties;
use crate::container_ctrl::{
    exec_bash_in_container, restart_container, start_container, stop_container,
};
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::app::modal::{CreateProperty, Cursor, Help, Modal};

pub fn handle_events(app: &mut App, key: KeyEvent) {
    if app.show_container_status_modal {
        handle_container_status_modal_events(app, key)
    } else if let Focus::Modal(Modal::Help(_)) = app.focus {
        handle_help_modal_events(app, key)
    } else if let Focus::Modal(Modal::CreateProperty(modal)) = &mut app.focus {
        // Handle create modal events
        let (should_quit, should_create) = modal.handle_event(key);
        if should_create {
            app.finish_create_property();
        }
        if should_quit {
            app.focus = Focus::Properties;
        }
    } else if app.show_delete_modal && !app.properties.is_empty() {
        handle_delete_modal_events(app, key)
    } else if app.show_deployment_key_modal {
        handle_deployment_key_modal_events(app, key)
    } else if app.show_edit_modal && !app.properties.is_empty() {
        handle_edit_modal_events(app, key)
    } else if app.show_bash_modal {
        handle_bash_modal_events(app, key)
    } else if app.show_screen_too_small_modal {
        handle_screen_too_small_modal_events(app, key)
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

fn handle_help_modal_events(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char('h' | 'q') | KeyCode::Esc => app.focus = Focus::Properties,
        _ => {}
    }
}

fn handle_delete_modal_events(app: &mut App, key: KeyEvent) {
    match (
        key.code,
        app.property_list_state.selected(),
        app.selected_container,
    ) {
        (KeyCode::Esc, _, _) => {
            app.show_delete_modal = false;
            app.delete_input.clear();
        }
        (KeyCode::Char(c), _, _) => {
            app.delete_input.push(c);
        }
        (KeyCode::Backspace, _, _) => {
            app.delete_input.pop();
        }
        (KeyCode::Enter, Some(selected_property), _) => {
            let domain = &app.properties[selected_property].domain;
            if app.delete_input == *domain {
                app.properties.remove(selected_property);
                if selected_property > 0 && selected_property >= app.properties.len() {
                    app.property_list_state.select(Some(selected_property - 1));
                }
                save_properties(&app.properties);
                app.show_delete_modal = false;
                app.delete_input.clear();
            }
        }
        _ => {}
    }
}

fn handle_deployment_key_modal_events(app: &mut App, key: KeyEvent) {
    match (
        key.code,
        app.property_list_state.selected(),
        app.selected_container,
    ) {
        (KeyCode::Enter, Some(selected_property), _) => {
            // Save the hash of the key to the property
            if !app.properties.is_empty() {
                if let Some(proj) = app.properties.get_mut(selected_property) {
                    let mut hasher = Sha512::new();
                    hasher.update(app.deployment_key_value.as_bytes());
                    let hash = hasher.finalize();
                    let hash_hex = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
                    proj.deployment_key = Some(hash_hex);
                    save_properties(&app.properties);
                }
            }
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
        app.property_list_state.selected(),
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
        (KeyCode::Enter, Some(selected_property), _) => {
            // Save the new name to the property
            if !app.properties.is_empty() {
                if let Some(proj) = app.properties.get_mut(selected_property) {
                    proj.name = app.edit_name_input.clone();
                    save_properties(&app.properties);
                }
            }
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

fn handle_screen_too_small_modal_events(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Esc => {
            app.show_screen_too_small_modal = false;
        }
        _ => {}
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
            app.focus = Focus::Modal(Modal::CreateProperty(CreateProperty {
                available_templates: Cursor::new(app.templates.clone()),
                ..Default::default()
            }));
        }
        KeyCode::Char('d') => {
            // Delete property (open delete modal)
            if !app.properties.is_empty() {
                app.show_delete_modal = true;
                app.delete_input.clear();
            }
        }
        KeyCode::Char('e') => {
            handle_e_key(app);
        }
        KeyCode::Char('h') => {
            app.focus = Focus::Modal(Modal::Help(Help));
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

fn handle_e_key(app: &mut App) {
    // Edit property name (open edit modal)
    if let Some(selected_property) = app.property_list_state.selected() {
        if !app.properties.is_empty() {
            app.show_edit_modal = true;
            app.edit_name_input = app.properties[selected_property].name.clone();
        }
    }
}

fn handle_tab_navigation(app: &mut App) {
    if !app.properties.is_empty() {
        if app.container_list_focused {
            app.container_list_focused = false;
        } else if let Some(selected) = app.property_list_state.selected() {
            if !app.properties[selected].containers.is_empty() {
                app.container_list_focused = true;
                app.selected_container = 0;
            }
        }
    }
}

fn handle_up_navigation(app: &mut App) {
    if app.container_list_focused {
        app.selected_container = app.selected_container.saturating_sub(1);
    } else if let Some(selected) = app.property_list_state.selected() {
        // This can be done on sub because 0 is the numeric bound
        app.property_list_state
            .select(Some(selected.saturating_sub(1)));
    }
}

fn handle_down_navigation(app: &mut App) {
    if app.container_list_focused {
        app.selected_container = app.selected_container.saturating_add(1);
    } else if let Some(selected) = app.property_list_state.selected() {
        let next_index = (selected + 1).min(app.properties.len() - 1);
        app.property_list_state.select(Some(next_index));
    }
}

fn handle_enter_key(app: &App) {
    if app.container_list_focused {
        // Placeholder: could show container details or actions
    } else if let Some(selected) = app.property_list_state.selected() {
        // Normally, Enter selects the property
        let _ = &app.properties[selected];
    }
}

fn handle_deployment_key(app: &mut App) {
    // Get deployment key
    if let Some(selected) = app.property_list_state.selected() {
        if let Some(proj) = app.properties.get(selected) {
            app.deployment_key_value = proj
                .deployment_key
                .clone()
                .unwrap_or_else(generate_deployment_key);
            app.show_deployment_key_modal = true;
        }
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
        if let (Some(selected_property), selected_container) =
            (app.property_list_state.selected(), app.selected_container)
        {
            if let Some(property) = app.properties.get(selected_property) {
                if let Some(container_name) = property.containers.get(selected_container) {
                    app.bash_output = exec_bash_in_container(container_name, "incus");
                    app.show_bash_modal = true;
                }
            }
        }
    }
}

fn handle_restart_container(app: &mut App) {
    if !app.container_list_focused || app.properties.is_empty() {
        return;
    }
    if let (Some(selected_property), selected_container) =
        (app.property_list_state.selected(), app.selected_container)
    {
        let p = &app.properties[selected_property];
        if !p.containers.is_empty() && selected_container < p.containers.len() {
            let container_name = &p.containers[selected_container];
            let (_success, msg) = restart_container(container_name, "incus");
            app.container_status_output = msg;
            app.show_container_status_modal = true;
        }
    }
}

fn handle_stop_container(app: &mut App) {
    if app.container_list_focused && !app.properties.is_empty() {
        if let (Some(selected_property), selected_container) =
            (app.property_list_state.selected(), app.selected_container)
        {
            let p = &app.properties[selected_property];
            if !p.containers.is_empty() && selected_container < p.containers.len() {
                let container_name = &p.containers[selected_container];
                let (_success, msg) = stop_container(container_name, "incus");
                app.container_status_output = msg;
                app.show_container_status_modal = true;
            }
        }
    }
}

fn handle_start_container(app: &mut App) {
    if app.container_list_focused && !app.properties.is_empty() {
        if let (Some(selected_property), selected_container) =
            (app.property_list_state.selected(), app.selected_container)
        {
            let p = &app.properties[selected_property];
            if !p.containers.is_empty() && selected_container < p.containers.len() {
                let container_name = &p.containers[selected_container];
                let (_success, msg) = start_container(container_name, "incus");
                app.container_status_output = msg;
                app.show_container_status_modal = true;
            }
        }
    }
}
