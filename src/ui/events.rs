use crossterm::event::{KeyCode, KeyEvent};
use sha2::{Digest, Sha512};

use crate::config::save_properties;
use crate::containers::{
    create_container_with_output, exec_bash_in_container, restart_container, start_container,
    stop_container,
};
use crate::models::{ContainerConfig, Property};
use crate::ui::AppState;

pub fn handle_events(app: &mut AppState, key: KeyEvent) -> bool {
    if app.show_container_status_modal {
        handle_container_status_modal_events(app, key)
    } else if app.show_help_modal {
        handle_help_modal_events(app, key)
    } else if app.show_create_modal {
        handle_create_modal_events(app, key)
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

fn handle_container_status_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Enter | KeyCode::Esc => {
            app.show_container_status_modal = false;
            app.container_status_output.clear();
        }
        _ => {}
    }
    false
}

fn handle_help_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('h') | KeyCode::Esc => app.show_help_modal = false,
        _ => {}
    }
    false
}

fn handle_create_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc => app.show_create_modal = false,
        KeyCode::Tab => {
            let max_field = if app.templates[app.template_idx] == "custom" {
                6
            } else {
                5
            };
            app.focus_field = (app.focus_field + 1) % max_field;
        }
        KeyCode::BackTab => {
            let max_field = if app.templates[app.template_idx] == "custom" {
                6
            } else {
                5
            };
            app.focus_field = (app.focus_field + max_field - 1) % max_field;
        }
        KeyCode::Up => {
            if app.focus_field == 2 && app.template_idx > 0 {
                app.template_idx -= 1;
            }
        }
        KeyCode::Down => {
            if app.focus_field == 2 && app.template_idx + 1 < app.templates.len() {
                app.template_idx += 1;
            }
        }
        KeyCode::Char(c) => {
            match app.focus_field {
                0 => app.container_name.push(c),
                1 => app.domain_name.push(c),
                2 => {} // Template is changed with Up/Down
                3 => {
                    app.custom_params.push(c);
                    // If any text is added, set template to custom
                    if !app.custom_params.is_empty() {
                        let custom_idx = app
                            .templates
                            .iter()
                            .position(|t| t == "custom")
                            .unwrap_or(app.templates.len() - 1);
                        app.template_idx = custom_idx;
                    }
                }
                _ => {}
            }
        }
        KeyCode::Backspace => {
            match app.focus_field {
                0 => {
                    app.container_name.pop();
                }
                1 => {
                    app.domain_name.pop();
                }
                2 => {}
                3 => {
                    app.custom_params.pop();
                    // If text is removed and now empty, optionally reset template (not required by user)
                }
                _ => {}
            }
        }
        KeyCode::Enter => {
            if app.focus_field == 4 {
                handle_create_property(app);
            } else if app.focus_field == 5 {
                // Cancel button
                app.show_create_modal = false;
                app.reset_create_modal_fields();
            }
        }
        _ => {}
    }
    false
}

fn handle_create_property(app: &mut AppState) {
    // Save property to projects.json
    let property = Property {
        name: app.container_name.clone(),
        domain: app.domain_name.clone(),
        template: app.templates[app.template_idx].clone(),
        custom_params: app.custom_params.clone(),
        containers: vec![],
        deployment_key: None,
    };

    // Create container and capture output
    let cfg = ContainerConfig {
        name: app.container_name.clone(),
        image: app.templates[app.template_idx].clone(),
        project: None,
    };

    let (out, err) = create_container_with_output(&cfg, "incus");
    app.container_status_output = if err.trim().is_empty() {
        out
    } else {
        format!("{out}\n{err}")
    };
    app.show_container_status_modal = true;
    app.properties.push(property);
    save_properties(&app.properties);

    // Reset modal fields
    app.reset_create_modal_fields();
    app.show_create_modal = false;
}

fn handle_delete_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc => {
            app.show_delete_modal = false;
            app.delete_input.clear();
        }
        KeyCode::Char(c) => {
            app.delete_input.push(c);
        }
        KeyCode::Backspace => {
            app.delete_input.pop();
        }
        KeyCode::Enter => {
            let domain = &app.properties[app.selected_property].domain;
            if app.delete_input == *domain {
                app.properties.remove(app.selected_property);
                if app.selected_property > 0 && app.selected_property >= app.properties.len() {
                    app.selected_property -= 1;
                }
                save_properties(&app.properties);
                app.show_delete_modal = false;
                app.delete_input.clear();
            }
        }
        _ => {}
    }
    false
}

fn handle_deployment_key_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Enter => {
            // Save the hash of the key to the property
            if !app.properties.is_empty() {
                if let Some(proj) = app.properties.get_mut(app.selected_property) {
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
        KeyCode::Esc => {
            // Cancel: do not save the key
            app.show_deployment_key_modal = false;
            app.deployment_key_value.clear();
        }
        _ => {}
    }
    false
}

fn handle_edit_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc => {
            app.show_edit_modal = false;
            app.edit_name_input.clear();
        }
        KeyCode::Char(c) => {
            app.edit_name_input.push(c);
        }
        KeyCode::Backspace => {
            app.edit_name_input.pop();
        }
        KeyCode::Enter => {
            // Save the new name to the property
            if !app.properties.is_empty() {
                if let Some(proj) = app.properties.get_mut(app.selected_property) {
                    proj.name = app.edit_name_input.clone();
                    save_properties(&app.properties);
                }
            }
            app.show_edit_modal = false;
            app.edit_name_input.clear();
        }
        _ => {}
    }
    false
}

fn handle_bash_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    if key.code == KeyCode::Esc {
        app.show_bash_modal = false;
        app.bash_output.clear();
    }
    false
}

fn handle_screen_too_small_modal_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Enter | KeyCode::Esc => {
            app.show_screen_too_small_modal = false;
        }
        _ => {}
    }
    false
}

fn handle_main_events(app: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('q') => {
            // Quit application
            return true;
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
            // Add property (open create modal)
            app.show_create_modal = true;
        }
        KeyCode::Char('d') => {
            // Delete property (open delete modal)
            if !app.properties.is_empty() {
                app.show_delete_modal = true;
                app.delete_input.clear();
            }
        }
        KeyCode::Char('e') => {
            // Edit property name (open edit modal)
            if !app.properties.is_empty() {
                app.show_edit_modal = true;
                app.edit_name_input = app.properties[app.selected_property].name.clone();
            }
        }
        KeyCode::Char('h') => {
            // Toggle help modal
            app.show_help_modal = !app.show_help_modal;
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
    false
}

fn handle_tab_navigation(app: &mut AppState) {
    if !app.properties.is_empty() {
        if app.container_list_focused {
            app.container_list_focused = false;
        } else if !app.properties[app.selected_property].containers.is_empty() {
            app.container_list_focused = true;
            app.selected_container = 0;
        }
    }
}

fn handle_up_navigation(app: &mut AppState) {
    if app.container_list_focused {
        if app.selected_container > 0 {
            app.selected_container -= 1;
        }
    } else if app.selected_property > 0 {
        app.selected_property -= 1;
    }
}

fn handle_down_navigation(app: &mut AppState) {
    if app.container_list_focused {
        let p = &app.properties[app.selected_property];
        if app.selected_container + 1 < p.containers.len() {
            app.selected_container += 1;
        }
    } else if app.selected_property + 1 < app.properties.len() {
        app.selected_property += 1;
    }
}

fn handle_enter_key(app: &AppState) {
    if app.container_list_focused {
        // Placeholder: could show container details or actions
    } else if !app.properties.is_empty() {
        // Normally, Enter selects the property
        let _ = &app.properties[app.selected_property];
    }
}

fn handle_deployment_key(app: &mut AppState) {
    // Get deployment key
    if !app.properties.is_empty() {
        if let Some(proj) = app.properties.get(app.selected_property) {
            if proj.deployment_key.is_some() {
                app.deployment_key_value = proj.deployment_key.clone().unwrap();
                app.show_deployment_key_modal = true;
            } else {
                // Generate new deployment key
                use rand::Rng;
                let mut rng = rand::rng();
                let key: String = (0..64)
                    .map(|_| {
                        let chars =
                            b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
                        chars[rng.random_range(0..chars.len())] as char
                    })
                    .collect();
                app.deployment_key_value = key;
                app.show_deployment_key_modal = true;
            }
        }
    }
}

fn handle_bash_command(app: &mut AppState) {
    if app.container_list_focused && !app.properties.is_empty() {
        let p = &app.properties[app.selected_property];
        if !p.containers.is_empty() && app.selected_container < p.containers.len() {
            let container_name = &p.containers[app.selected_container];
            app.bash_output = exec_bash_in_container(container_name, "incus");
            app.show_bash_modal = true;
        }
    }
}

fn handle_restart_container(app: &mut AppState) {
    if app.container_list_focused && !app.properties.is_empty() {
        let p = &app.properties[app.selected_property];
        if !p.containers.is_empty() && app.selected_container < p.containers.len() {
            let container_name = &p.containers[app.selected_container];
            let (_success, msg) = restart_container(container_name, "incus");
            app.container_status_output = msg;
            app.show_container_status_modal = true;
        }
    }
}

fn handle_stop_container(app: &mut AppState) {
    if app.container_list_focused && !app.properties.is_empty() {
        let p = &app.properties[app.selected_property];
        if !p.containers.is_empty() && app.selected_container < p.containers.len() {
            let container_name = &p.containers[app.selected_container];
            let (_success, msg) = stop_container(container_name, "incus");
            app.container_status_output = msg;
            app.show_container_status_modal = true;
        }
    }
}

fn handle_start_container(app: &mut AppState) {
    if app.container_list_focused && !app.properties.is_empty() {
        let p = &app.properties[app.selected_property];
        if !p.containers.is_empty() && app.selected_container < p.containers.len() {
            let container_name = &p.containers[app.selected_container];
            let (_success, msg) = start_container(container_name, "incus");
            app.container_status_output = msg;
            app.show_container_status_modal = true;
        }
    }
}
