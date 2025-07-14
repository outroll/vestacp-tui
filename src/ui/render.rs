use std::collections::HashMap;
use std::process::Command;

use ratatui::crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};

use crate::models::Property;
use crate::templates::get_template_description;
use crate::ui::App;
use crate::ui::widgets::logo::Logo;
use crate::ui::widgets::menu::Menu;
use crate::ui::widgets::property_list::PropertyList;

impl App {
    pub fn draw(&mut self, f: &mut Frame) {
        // Check terminal size and show modal if too small (only once per execution)
        let min_width = 100;
        let min_height = 30;
        if (f.area().width < min_width || f.area().height < min_height)
            && !self.shown_screen_too_small_modal
        {
            self.show_screen_too_small_modal = true;
            self.shown_screen_too_small_modal = true;
        }

        // Set the whole app background color to rgb(14, 0, 11)
        let bg_block = Block::default().style(Style::default().bg(Color::Rgb(14, 0, 11)));
        f.render_widget(bg_block, f.area());

        render_main_layout(f, self);
        render_modals(f, self);
    }
}

fn render_main_layout(f: &mut Frame, app: &App) {
    // Top menu bar and logo
    let top_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Menu bar and logo
            Constraint::Min(0),    // Main content
        ])
        .split(f.area());

    render_header(f, app, top_chunks[0]);

    render_content(f, app, top_chunks[1]);
}

fn render_header(f: &mut Frame, app: &App, area: Rect) {
    // Place the logo on the left in its own box, and the menu to the right spanning the rest of the width

    let menu = if app.container_list_focused
        && !app.properties.is_empty()
        && app.selected_property.is_some_and(|selected_property| {
            !app.properties[selected_property].containers.is_empty()
        }) {
        Menu {
            title: "Container Menu",
            content: &[
                (KeyCode::Char('r'), "Restart"),
                (KeyCode::Char('s'), "Stop"),
                (KeyCode::Char('t'), "Start"),
                (KeyCode::Tab, "Back to Properties"),
                (KeyCode::Char('q'), "Quit"),
                (KeyCode::Char('b'), "Run Command"),
            ],
        }
    } else {
        Menu {
            title: "Menu",
            content: &[
                (KeyCode::Char('h'), "Help"),
                (KeyCode::Char('a'), "Add Property"),
                (KeyCode::Char('d'), "Delete Property"),
                (KeyCode::Char('e'), "Edit Property"),
                (KeyCode::Char('q'), "Quit"),
            ],
        }
    };

    let [logo_area, menu_area] = Layout::horizontal([
        Constraint::Length(20), // Logo box width
        Constraint::Fill(1),    // Menu takes the rest
    ])
    .areas(area);

    f.render_widget(&Logo, logo_area);
    f.render_widget(&menu, menu_area);
}

fn render_content(f: &mut Frame, app: &App, area: Rect) {
    // Main content (properties/containers/details)
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    render_properties_list(f, app, chunks[0]);
    render_details_panel(f, app, chunks[1]);
}

fn render_properties_list(f: &mut Frame, app: &App, area: Rect) {
    f.render_widget(
        &PropertyList {
            list: app.properties.as_slice(),
            selected: app.selected_property.map(|i| &app.properties.as_slice()[i]),
        },
        area,
    );
}

fn render_details_panel(f: &mut Frame, app: &App, area: Rect) {
    // Split right column into: details, containers, deployments, guide
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7), // Property details
            Constraint::Min(7),    // Containers list
            Constraint::Length(5), // Deployments
            Constraint::Length(3), // Guide
        ])
        .split(area);

    render_property_details(f, app, right_chunks[0]);
    render_containers_list(f, app, right_chunks[1]);
    render_deployments(f, app, right_chunks[2]);
    render_guide(f, app, right_chunks[3]);
}

fn render_property_details(f: &mut Frame, app: &App, area: Rect) {
    let details = match (app.properties.is_empty(), app.selected_property) {
        (true, _) | (false, None) => Paragraph::new("Select a property to view details.").dim(),
        (false, Some(selected)) if selected >= app.properties.len() => {
            Paragraph::new("Invalid property selection.").red()
        }
        (false, Some(selected_property)) => {
            let p = &app.properties[selected_property];
            let text = format!(
                "Name: {}\nDomain: {}\nTemplate: {}\nCustom Params: {}",
                p.name, p.domain, p.template, p.custom_params
            );
            Paragraph::new(text).block(
                Block::default()
                    .borders(Borders::ALL)
                    .title("Property Details"),
            )
        }
    }
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title("Property Details"),
    );
    f.render_widget(details, area);
}

fn render_containers_list(f: &mut Frame, app: &App, area: Rect) {
    let containers = match (
        app.properties.is_empty(),
        app.selected_property,
        app.selected_container,
    ) {
        (true, _, _) | (false, None, _) => {
            List::new(["Select a property to view containers."]).dim()
        }
        (false, Some(selected), _) if selected >= app.properties.len() => {
            List::new(["Invalid property selection."]).red()
        }
        (false, Some(selected_property), selected_container)
            if selected_container > app.properties[selected_property].containers.len() =>
        {
            List::new(["Invalid container selection."]).red()
        }
        (false, Some(selected_property), _) => {
            let property = &app.properties[selected_property];
            render_active_containers(app, property)
        }
    }
    .block(Block::bordered().title_top("Containers"));

    f.render_widget(containers, area);
}

fn render_active_containers(app: &App, property: &Property) -> List<'static> {
    let output = Command::new("incus")
        .arg("list")
        .arg("--format")
        .arg("json")
        .output();

    let mut container_items = vec![];
    let mut incus_map = HashMap::new();

    if let Ok(output) = output {
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
            if let Some(arr) = json.as_array() {
                for c in arr {
                    if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                        incus_map.insert(name.to_string(), c.clone());
                    }
                }
            }
        }
    }

    for name in &property.containers {
        if let Some(c) = incus_map.get(name) {
            let status = c.get("status").and_then(|v| v.as_str()).unwrap_or("");

            // Only show the first IPv4 address
            let first_ipv4 = c
                .get("state")
                .and_then(|s| s.get("network"))
                .and_then(|n| n.as_object())
                .and_then(|net| {
                    net.values()
                        .flat_map(|iface| {
                            iface
                                .get("addresses")
                                .and_then(|a| a.as_array())
                                .map(|addrs| {
                                    addrs
                                        .iter()
                                        .filter_map(|addr| {
                                            let family =
                                                addr.get("family").and_then(|f| f.as_str());
                                            let ip = addr.get("address").and_then(|ip| ip.as_str());
                                            if family == Some("inet") && ip != Some("127.0.0.1") {
                                                ip
                                            } else {
                                                None
                                            }
                                        })
                                        .next()
                                })
                        })
                        .find(|ip| ip.is_some())
                        .flatten()
                })
                .unwrap_or("");

            let mut stats = String::new();
            if let Some(state) = c.get("state") {
                if let Some(cpu) = state.get("cpu") {
                    if let Some(usage) = cpu.get("usage") {
                        let usage_sec = usage.as_u64().unwrap_or(0) as f64 / 1_000_000_000.0;
                        stats += &format!("CPU: {usage_sec:.2}s ");
                    }
                }
                if let Some(memory) = state.get("memory") {
                    if let Some(usage) = memory.get("usage") {
                        let usage_mb = usage.as_u64().unwrap_or(0) as f64 / 1024.0 / 1024.0;
                        stats += &format!("RAM: {usage_mb:.1}MB ");
                    }
                }
                if let Some(disk) = state.get("disk") {
                    if let Some(root) = disk.get("root") {
                        if let Some(usage) = root.get("usage") {
                            let usage_gb =
                                usage.as_u64().unwrap_or(0) as f64 / 1024.0 / 1024.0 / 1024.0;
                            stats += &format!("Disk: {usage_gb:.2}GB");
                        }
                    }
                }
            }

            let mut item = ListItem::new(format!(
                "{} [{}] {}\n    {}",
                name,
                status,
                first_ipv4,
                stats.trim()
            ));
            if app.container_list_focused && app.selected_container == container_items.len() {
                item = item.style(
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                );
            }
            container_items.push(item);
        } else {
            // Not found in incus, show error
            let mut item = ListItem::new(format!("{name} [NOT FOUND]"))
                .style(Style::default().fg(Color::Red).add_modifier(Modifier::BOLD));
            if app.container_list_focused && app.selected_container == container_items.len() {
                item = item.style(Style::default().bg(Color::Yellow));
            }
            container_items.push(item);
        }
    }

    if container_items.is_empty() {
        container_items.push(
            ListItem::new("No containers for this property.")
                .style(Style::default().fg(Color::DarkGray)),
        );
    }

    List::new(container_items).block(Block::default().borders(Borders::ALL).title("Containers"))
}

fn render_deployments(f: &mut Frame, _app: &App, area: Rect) {
    // Deployments section (mockup)
    let deployments_mock = [
        ("a1b2c3d", "2025-05-28 14:32", "12.4MB"),
        ("d4e5f6a", "2025-05-27 09:10", "11.8MB"),
        ("b7c8d9e", "2025-05-25 18:45", "13.1MB"),
    ];
    let deployments_lines: Vec<String> = deployments_mock
        .iter()
        .map(|(hash, time, size)| format!("Commit: {hash} | Time: {time} | Size: {size}"))
        .collect();
    let deployments = Paragraph::new(deployments_lines.join("\n"))
        .block(Block::default().borders(Borders::ALL).title("Deployments"));
    f.render_widget(deployments, area);
}

fn render_guide(f: &mut Frame, app: &App, area: Rect) {
    let guide_text = if app.properties.is_empty() {
        "[Up/Down] Navigate | [Enter] Select".to_string()
    } else {
        "[Up/Down] Navigate | [Enter] Select | [k] Get Deployment Key".to_string()
    };
    let guide =
        Paragraph::new(guide_text).block(Block::default().borders(Borders::ALL).title("Guide"));
    f.render_widget(guide, area);
}

fn render_modals(f: &mut Frame, app: &mut App) {
    if app.show_create_modal {
        render_create_modal(f, app);
    }
    if app.show_delete_modal && !app.properties.is_empty() {
        render_delete_modal(f, app);
    }
    if app.show_deployment_key_modal {
        render_deployment_key_modal(f, app);
    }
    if app.show_edit_modal && !app.properties.is_empty() {
        render_edit_modal(f, app);
    }
    if app.show_help_modal {
        render_help_modal(f, app);
    }
    if app.show_container_status_modal {
        render_container_status_modal(f, app);
    }
    if app.show_bash_modal {
        render_bash_modal(f, app);
    }
    if app.show_screen_too_small_modal {
        render_screen_too_small_modal(f, app);
    }
}

fn render_create_modal(f: &mut Frame, app: &App) {
    let area = Rect {
        x: f.area().width / 4,
        y: f.area().height / 4,
        width: f.area().width / 2,
        height: 17,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Add Property");
    f.render_widget(modal, area);

    let mut fields: Vec<Vec<Line>> = vec![
        vec![
            Line::styled(
                if app.focus_field == 0 {
                    "▶ Name:"
                } else {
                    "  Name:"
                },
                if app.focus_field == 0 {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                },
            ),
            Line::raw(" "),
            Line::styled(
                app.container_name.clone(),
                Style::default().fg(Color::White),
            ),
        ],
        vec![
            Line::styled(
                if app.focus_field == 1 {
                    "▶ Domain:"
                } else {
                    "  Domain:"
                },
                if app.focus_field == 1 {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                },
            ),
            Line::raw(" "),
            Line::styled(&app.domain_name, Style::default().fg(Color::White)),
        ],
        vec![
            Line::styled(
                if app.focus_field == 2 {
                    "▶ Template:"
                } else {
                    "  Template:"
                },
                if app.focus_field == 2 {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::Gray)
                },
            ),
            Line::raw(" "),
            Line::styled(
                &app.templates[app.template_idx],
                Style::default().fg(Color::White),
            ),
        ],
    ];

    // Template Description (read only)
    let template_desc = get_template_description(&app.templates[app.template_idx]);
    fields.push(vec![
        Line::raw("  "),
        Line::styled(&template_desc, Style::default().fg(Color::DarkGray)),
    ]);

    // Always show custom params field
    fields.push(vec![Line::styled(
        if app.focus_field == 3 {
            "▶ Custom Template:"
        } else {
            "  Custom Template:"
        },
        if app.focus_field == 3 {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        },
    )]);
    fields.push(vec![Line::styled(
        &app.custom_params,
        Style::default().fg(Color::White),
    )]);

    let mut y = area.y + 2;
    for line in fields.into_iter() {
        f.render_widget(
            Paragraph::new(line),
            Rect {
                x: area.x + 2,
                y,
                width: area.width - 4,
                height: 1,
            },
        );
        y += 2;
    }

    // Create and Cancel buttons
    let create_btn = Paragraph::new(Line::styled(
        if app.focus_field == 4 {
            "▶ [Create]"
        } else {
            "  [Create]"
        },
        if app.focus_field == 4 {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        },
    ));
    let cancel_btn = Paragraph::new(Line::styled(
        if app.focus_field == 5 {
            "▶ [Cancel]"
        } else {
            "  [Cancel]"
        },
        if app.focus_field == 5 {
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Gray)
        },
    ));
    f.render_widget(
        create_btn,
        Rect {
            x: area.x + 2,
            y,
            width: 16,
            height: 1,
        },
    );
    f.render_widget(
        cancel_btn,
        Rect {
            x: area.x + 20,
            y,
            width: 16,
            height: 1,
        },
    );
}

fn render_delete_modal(f: &mut Frame, app: &mut App) {
    let Some(selected_property) = app.selected_property else {
        // No property selected, do not show modal
        app.show_delete_modal = false;
        return;
    };
    if app.properties.is_empty() {
        app.show_delete_modal = false;
        return;
    }
    let area = Rect {
        x: f.area().width / 4,
        y: f.area().height / 3,
        width: f.area().width / 2,
        height: 10,
    };
    f.render_widget(Clear, area);
    let modal = Block::bordered().title("Delete Property");
    f.render_widget(modal, area);

    let p = &app.properties[selected_property];
    let msg = format!("Type the domain '{}' to confirm deletion:", p.domain);
    f.render_widget(
        Paragraph::new(msg),
        Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width - 4,
            height: 2,
        },
    );

    // Input box
    let input_box = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow));
    let input_y = area.y + 4;
    let input_x = area.x + 2;
    let input_w = area.width - 4;
    let input_h = 1;
    f.render_widget(
        input_box,
        Rect {
            x: input_x,
            y: input_y,
            width: input_w,
            height: input_h,
        },
    );

    let input_text = format!(" {}", app.delete_input);
    f.render_widget(
        Paragraph::new(input_text).style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Rect {
            x: input_x,
            y: input_y,
            width: input_w,
            height: input_h,
        },
    );

    let btn = Paragraph::new(Line::styled(
        "[Enter] Confirm | [Esc] Cancel",
        Style::default().fg(Color::Gray),
    ));
    f.render_widget(
        btn,
        Rect {
            x: area.x + 2,
            y: area.y + 7,
            width: area.width - 4,
            height: 1,
        },
    );
}

fn render_deployment_key_modal(f: &mut Frame, app: &App) {
    let area = Rect {
        x: f.area().width / 12,
        y: f.area().height / 3,
        width: f.area().width * 5 / 6,
        height: 11,
    };
    f.render_widget(Clear, area);
    let modal = Block::default()
        .borders(Borders::ALL)
        .title("Deployment Key");
    f.render_widget(modal, area);

    let msg = "Deployment key generated. Save this key securely.";
    f.render_widget(
        Paragraph::new(msg),
        Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width - 4,
            height: 1,
        },
    );

    // Key in a multi-line bordered box
    let key_box = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow))
        .title("Key (Ctrl+C to copy)");
    let key_y = area.y + 3;
    let key_x = area.x + 2;
    let key_w = area.width - 4;
    let key_h = 3;
    f.render_widget(
        key_box,
        Rect {
            x: key_x,
            y: key_y,
            width: key_w,
            height: key_h,
        },
    );

    f.render_widget(
        Paragraph::new(app.deployment_key_value.as_str())
            .style(Style::default().fg(Color::Yellow))
            .wrap(Wrap { trim: false }),
        Rect {
            x: key_x + 1,
            y: key_y + 1,
            width: key_w - 2,
            height: key_h - 2,
        },
    );

    // Save/Cancel buttons
    f.render_widget(
        Paragraph::new(vec![
            Line::styled(
                "[Enter] Save",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Line::raw("  "),
            Line::styled("[Esc] Cancel", Style::default().fg(Color::Red)),
            Line::raw("  "),
            Line::styled("[Ctrl+C] Copy", Style::default().fg(Color::Gray)),
        ]),
        Rect {
            x: area.x + 2,
            y: area.y + 8,
            width: area.width - 4,
            height: 1,
        },
    );
}

fn render_edit_modal(f: &mut Frame, app: &mut App) {
    let Some(selected_property) = app.selected_property else {
        // No property selected, do not show modal
        app.show_edit_modal = false;
        return;
    };
    if app.properties.is_empty() {
        app.show_edit_modal = false;
        return;
    }

    let modal_height = 13.min(f.area().height);
    let modal_y = if f.area().height > modal_height {
        f.area().height / 4
    } else {
        0
    };
    let area = Rect {
        x: f.area().width / 4,
        y: modal_y,
        width: f.area().width / 2,
        height: modal_height,
    };
    f.render_widget(Clear, area);
    let modal = Block::default()
        .borders(Borders::ALL)
        .title("Edit Property Name");
    f.render_widget(modal, area);

    let p = &app.properties[selected_property];

    // Name (editable)
    let name_field = vec![
        Line::styled(
            "▶ Name:",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Line::raw(" "),
        Line::styled(&app.edit_name_input, Style::default().fg(Color::White)),
    ];
    let mut y = area.y + 2;
    f.render_widget(
        Paragraph::new(name_field),
        Rect {
            x: area.x + 2,
            y,
            width: area.width - 4,
            height: 1,
        },
    );
    y += 2;

    // Domain (read only)
    let domain_field = vec![
        Line::styled("Domain:", Style::default().fg(Color::Gray)),
        Line::raw(" "),
        Line::styled(&p.domain, Style::default().fg(Color::DarkGray)),
    ];
    f.render_widget(
        Paragraph::new(domain_field),
        Rect {
            x: area.x + 2,
            y,
            width: area.width - 4,
            height: 1,
        },
    );
    y += 2;

    // Template (read only)
    f.render_widget(
        Paragraph::new(vec![
            Line::styled("Template:", Style::default().fg(Color::Gray)),
            Line::raw(" "),
            Line::styled(&p.template, Style::default().fg(Color::DarkGray)),
        ]),
        Rect {
            x: area.x + 2,
            y,
            width: area.width - 4,
            height: 1,
        },
    );
    y += 1;

    // Template Description (read only)
    let template_desc = get_template_description(&p.template);
    f.render_widget(
        Paragraph::new(vec![
            Line::styled("Description:", Style::default().fg(Color::Gray)),
            Line::raw(" "),
            Line::styled(&template_desc, Style::default().fg(Color::DarkGray)),
        ]),
        Rect {
            x: area.x + 2,
            y,
            width: area.width - 4,
            height: 1,
        },
    );
    y += 1;

    // Custom Params (read only)
    f.render_widget(
        Paragraph::new(vec![
            Line::styled("Custom Params:", Style::default().fg(Color::Gray)),
            Line::raw(" "),
            Line::styled(&p.custom_params, Style::default().fg(Color::DarkGray)),
        ]),
        Rect {
            x: area.x + 2,
            y,
            width: area.width - 4,
            height: 1,
        },
    );
    y += 1;

    // Save/Cancel buttons (only if fits)
    if y + 1 < area.y + area.height {
        f.render_widget(
            Paragraph::new(vec![
                Line::styled(
                    "[Enter] Save",
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::raw("  "),
                Line::styled("[Esc] Cancel", Style::default().fg(Color::Red)),
            ]),
            Rect {
                x: area.x + 2,
                y: y + 1,
                width: area.width - 4,
                height: 1,
            },
        );
    }
}

fn render_help_modal(f: &mut Frame, _app: &App) {
    let area = Rect {
        x: f.area().width / 6,
        y: f.area().height / 6,
        width: f.area().width * 2 / 3,
        height: f.area().height * 2 / 3,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Help");
    f.render_widget(modal, area);

    let help_lines = vec![
        Line::raw("VestaCP Lite Help Menu"),
        Line::raw(""),
        Line::raw("[h] Show/Hide this help"),
        Line::raw("[a] Add Property"),
        Line::raw("[d] Delete Property"),
        Line::raw("[e] Edit Property Name"),
        Line::raw("[k] Get Deployment Key"),
        Line::raw("[q] Quit"),
        Line::raw("[Up/Down] Navigate"),
        Line::raw("[Enter] Select/Confirm"),
        Line::raw("[Esc] Cancel/Close Modal"),
    ];
    let help = Paragraph::new(help_lines)
        .block(Block::default())
        .alignment(Alignment::Left);
    f.render_widget(
        help,
        Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 4,
        },
    );
}

fn render_container_status_modal(f: &mut Frame, app: &App) {
    let area = Rect {
        x: f.area().width / 6,
        y: f.area().height / 4,
        width: f.area().width * 2 / 3,
        height: f.area().height / 2,
    };
    f.render_widget(Clear, area);
    let modal = Block::default()
        .borders(Borders::ALL)
        .title("Container Creation Status");
    f.render_widget(modal, area);

    f.render_widget(
        Paragraph::new(app.container_status_output.as_str())
            .style(Style::default().fg(Color::Yellow))
            .wrap(Wrap { trim: false }),
        Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 4,
        },
    );
    f.render_widget(
        Paragraph::new(Line::styled(
            "[Enter/Esc] Close",
            Style::default().fg(Color::Green),
        )),
        Rect {
            x: area.x + 2,
            y: area.y + area.height - 2,
            width: area.width - 4,
            height: 1,
        },
    );
}

fn render_bash_modal(f: &mut Frame, app: &App) {
    let area = Rect {
        x: f.area().width / 8,
        y: f.area().height / 8,
        width: f.area().width * 3 / 4,
        height: f.area().height * 3 / 4,
    };
    f.render_widget(Clear, area);
    let modal = Block::default()
        .borders(Borders::ALL)
        .title("Bash into Container");
    f.render_widget(modal, area);

    f.render_widget(
        Paragraph::new(app.bash_output.as_str())
            .style(Style::default().fg(Color::Yellow))
            .wrap(Wrap { trim: false }),
        Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 6,
        },
    );
    f.render_widget(
        Paragraph::new(Line::styled(
            "[Esc] Exit Bash",
            Style::default().fg(Color::Green),
        )),
        Rect {
            x: area.x + 2,
            y: area.y + area.height - 3,
            width: area.width - 4,
            height: 1,
        },
    );
}

fn render_screen_too_small_modal(f: &mut Frame, _app: &App) {
    let area = Rect {
        x: f.area().width / 6,
        y: f.area().height / 3,
        width: f.area().width * 2 / 3,
        height: 9,
    };
    f.render_widget(Clear, area);
    let modal = Block::default()
        .borders(Borders::ALL)
        .title("Screen Too Small");
    f.render_widget(modal, area);

    let msg = "Your terminal is too small to display all features.\n\nPlease resize to at least 100x30.\n\n[Enter/Esc] to continue.";
    f.render_widget(
        Paragraph::new(msg)
            .style(Style::default().fg(Color::Red))
            .wrap(Wrap { trim: false }),
        Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 4,
        },
    );
}
