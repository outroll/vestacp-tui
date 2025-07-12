use std::process::Command;
use tui::layout::{Constraint, Direction, Layout};
use tui::text::{Span, Spans};
use tui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use tui::{Frame, backend::Backend};

use crate::ui::AppState;
use crate::templates::get_template_description;

pub fn render_ui<B: Backend>(f: &mut Frame<B>, app: &mut AppState) {
    // Check terminal size and show modal if too small (only once per execution)
    let min_width = 100;
    let min_height = 30;
    if (f.size().width < min_width || f.size().height < min_height) && !app.shown_screen_too_small_modal {
        app.show_screen_too_small_modal = true;
        app.shown_screen_too_small_modal = true;
    }

    // Set the whole app background color to rgb(14, 0, 11)
    let bg_block = Block::default().style(tui::style::Style::default().bg(tui::style::Color::Rgb(14, 0, 11)));
    f.render_widget(bg_block, f.size());

    render_main_layout(f, app);
    render_modals(f, app);
}

fn render_main_layout<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    // Top menu bar and logo
    let top_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Menu bar and logo
            Constraint::Min(0),    // Main content
        ])
        .split(f.size());

    render_header(f, app, top_chunks[0]);
    render_content(f, app, top_chunks[1]);
}

fn render_header<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    // Place the logo on the left in its own box, and the menu to the right spanning the rest of the width
    let logo = Paragraph::new(Spans::from(vec![
        Span::styled("VestaCP Lite", tui::style::Style::default().add_modifier(tui::style::Modifier::BOLD)),
    ]))
    .block(Block::default().borders(Borders::ALL).title(""))
    .alignment(tui::layout::Alignment::Center);

    let menu_text = if app.container_list_focused && !app.properties.is_empty() && !app.properties[app.selected_property].containers.is_empty() {
        let mut text = String::from("[r] Restart   [s] Stop   [t] Start   [Tab] Back to Properties   [q] Quit");
        text.push_str("   [b] Run Command");
        text
    } else {
        "[h] Help   [a] Add Property   [d] Delete Property   [e] Edit Property   [q] Quit".to_string()
    };

    let menu_title = if app.container_list_focused && !app.properties.is_empty() && !app.properties[app.selected_property].containers.is_empty() {
        "Container Menu"
    } else {
        "Menu"
    };

    let menu = Paragraph::new(menu_text)
        .block(Block::default().borders(Borders::ALL).title(menu_title));

    let menu_logo_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(20), // Logo box width
            Constraint::Min(0),     // Menu takes the rest
        ])
        .split(area);

    f.render_widget(logo, menu_logo_chunks[0]);
    f.render_widget(menu, menu_logo_chunks[1]);
}

fn render_content<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    // Main content (properties/containers/details)
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(30),
            Constraint::Percentage(70),
        ])
        .split(area);

    render_properties_list(f, app, chunks[0]);
    render_details_panel(f, app, chunks[1]);
}

fn render_properties_list<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    let property_items: Vec<ListItem> = if app.properties.is_empty() {
        vec![ListItem::new("No properties").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))]
    } else {
        app.properties.iter().enumerate().map(|(i, p)| {
            let mut item = ListItem::new(format!("{} ({}, {})", p.name, p.domain, p.template));
            if i == app.selected_property && !app.container_list_focused {
                item = item.style(tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD));
            }
            item
        }).collect()
    };

    let properties = List::new(property_items)
        .block(Block::default().borders(Borders::ALL).title("Properties"));
    f.render_widget(properties, area);
}

fn render_details_panel<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    // Split right column into: details, containers, deployments, guide
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7), // Property details
            Constraint::Min(7),   // Containers list
            Constraint::Length(5), // Deployments
            Constraint::Length(3), // Guide
        ])
        .split(area);

    render_property_details(f, app, right_chunks[0]);
    render_containers_list(f, app, right_chunks[1]);
    render_deployments(f, app, right_chunks[2]);
    render_guide(f, app, right_chunks[3]);
}

fn render_property_details<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    let details = if app.properties.is_empty() {
        Paragraph::new("No property selected.")
            .block(Block::default().borders(Borders::ALL).title("Property Details"))
    } else {
        let p = &app.properties[app.selected_property];
        let text = format!(
            "Name: {}\nDomain: {}\nTemplate: {}\nCustom Params: {}",
            p.name, p.domain, p.template, p.custom_params
        );
        Paragraph::new(text)
            .block(Block::default().borders(Borders::ALL).title("Property Details"))
    };
    f.render_widget(details, area);
}

fn render_containers_list<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    let containers = if app.properties.is_empty() {
        List::new(vec![ListItem::new("No property selected.").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))])
            .block(Block::default().borders(Borders::ALL).title("Containers"))
    } else {
        let p = &app.properties[app.selected_property];
        if p.containers.is_empty() {
            List::new(vec![ListItem::new("No active containers for this property.").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))])
                .block(Block::default().borders(Borders::ALL).title("Containers"))
        } else {
            render_active_containers(app, p)
        }
    };
    f.render_widget(containers, area);
}

fn render_active_containers(app: &AppState, property: &crate::models::Property) -> List<'static> {
    let output = Command::new("incus")
        .arg("list")
        .arg("--format")
        .arg("json")
        .output();

    let mut container_items = vec![];
    let mut incus_map = std::collections::HashMap::new();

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
            let first_ipv4 = c.get("state")
                .and_then(|s| s.get("network"))
                .and_then(|n| n.as_object())
                .and_then(|net| {
                    net.values().flat_map(|iface| iface.get("addresses").and_then(|a| a.as_array()).map(|addrs| {
                        addrs.iter().filter_map(|addr| {
                            let family = addr.get("family").and_then(|f| f.as_str());
                            let ip = addr.get("address").and_then(|ip| ip.as_str());
                            if family == Some("inet") && ip != Some("127.0.0.1") {
                                ip
                            } else {
                                None
                            }
                        }).next()
                    })).find(|ip| ip.is_some()).flatten()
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
                            let usage_gb = usage.as_u64().unwrap_or(0) as f64 / 1024.0 / 1024.0 / 1024.0;
                            stats += &format!("Disk: {usage_gb:.2}GB");
                        }
                    }
                }
            }

            let mut item = ListItem::new(format!("{} [{}] {}\n    {}", name, status, first_ipv4, stats.trim()));
            if app.container_list_focused && app.selected_container == container_items.len() {
                item = item.style(tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD));
            }
            container_items.push(item);
        } else {
            // Not found in incus, show error
            let mut item = ListItem::new(format!("{name} [NOT FOUND]"))
                .style(tui::style::Style::default().fg(tui::style::Color::Red).add_modifier(tui::style::Modifier::BOLD));
            if app.container_list_focused && app.selected_container == container_items.len() {
                item = item.style(tui::style::Style::default().bg(tui::style::Color::Yellow));
            }
            container_items.push(item);
        }
    }

    if container_items.is_empty() {
        container_items.push(ListItem::new("No containers for this property.").style(tui::style::Style::default().fg(tui::style::Color::DarkGray)));
    }

    List::new(container_items)
        .block(Block::default().borders(Borders::ALL).title("Containers"))
}

fn render_deployments<B: Backend>(f: &mut Frame<B>, _app: &AppState, area: tui::layout::Rect) {
    // Deployments section (mockup)
    let deployments_mock = [
        ("a1b2c3d", "2025-05-28 14:32", "12.4MB"),
        ("d4e5f6a", "2025-05-27 09:10", "11.8MB"),
        ("b7c8d9e", "2025-05-25 18:45", "13.1MB")
    ];
    let deployments_lines: Vec<String> = deployments_mock.iter()
        .map(|(hash, time, size)| format!("Commit: {hash} | Time: {time} | Size: {size}"))
        .collect();
    let deployments = Paragraph::new(deployments_lines.join("\n"))
        .block(Block::default().borders(Borders::ALL).title("Deployments"));
    f.render_widget(deployments, area);
}

fn render_guide<B: Backend>(f: &mut Frame<B>, app: &AppState, area: tui::layout::Rect) {
    let guide_text = if app.properties.is_empty() {
        "[Up/Down] Navigate | [Enter] Select".to_string()
    } else {
        "[Up/Down] Navigate | [Enter] Select | [k] Get Deployment Key".to_string()
    };
    let guide = Paragraph::new(guide_text)
        .block(Block::default().borders(Borders::ALL).title("Guide"));
    f.render_widget(guide, area);
}

fn render_modals<B: Backend>(f: &mut Frame<B>, app: &AppState) {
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

fn render_create_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 4,
        y: f.size().height / 4,
        width: f.size().width / 2,
        height: 17,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Add Property");
    f.render_widget(modal, area);

    let mut fields = vec![
        Spans::from(vec![
            Span::styled(
                if app.focus_field == 0 {"▶ Name:"} else {"  Name:"},
                if app.focus_field == 0 { 
                    tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
                } else { 
                    tui::style::Style::default().fg(tui::style::Color::Gray) 
                }
            ),
            Span::raw(" "),
            Span::styled(&app.container_name, tui::style::Style::default().fg(tui::style::Color::White)),
        ]),
        Spans::from(vec![
            Span::styled(
                if app.focus_field == 1 {"▶ Domain:"} else {"  Domain:"},
                if app.focus_field == 1 { 
                    tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
                } else { 
                    tui::style::Style::default().fg(tui::style::Color::Gray) 
                }
            ),
            Span::raw(" "),
            Span::styled(&app.domain_name, tui::style::Style::default().fg(tui::style::Color::White)),
        ]),
        Spans::from(vec![
            Span::styled(
                if app.focus_field == 2 {"▶ Template:"} else {"  Template:"},
                if app.focus_field == 2 { 
                    tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
                } else { 
                    tui::style::Style::default().fg(tui::style::Color::Gray) 
                }
            ),
            Span::raw(" "),
            Span::styled(&app.templates[app.template_idx], tui::style::Style::default().fg(tui::style::Color::White)),
        ]),
    ];

    // Template Description (read only)
    let template_desc = get_template_description(&app.templates[app.template_idx]);
    fields.push(Spans::from(vec![
        Span::raw("  "),
        Span::styled(&template_desc, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
    ]));

    // Always show custom params field
    fields.push(Spans::from(vec![
        Span::styled(
            if app.focus_field == 3 {"▶ Custom Template:"} else {"  Custom Template:"},
            if app.focus_field == 3 { 
                tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
            } else { 
                tui::style::Style::default().fg(tui::style::Color::Gray) 
            }
        ),
    ]));
    fields.push(Spans::from(vec![
        Span::styled(&app.custom_params, tui::style::Style::default().fg(tui::style::Color::White)),
    ]));

    let mut y = area.y + 2;
    for line in fields.iter() {
        f.render_widget(Paragraph::new(line.clone()), tui::layout::Rect { 
            x: area.x + 2, 
            y, 
            width: area.width - 4, 
            height: 1 
        });
        y += 2;
    }

    // Create and Cancel buttons
    let create_btn = Paragraph::new(Spans::from(vec![
        Span::styled(
            if app.focus_field == 4 {"▶ [Create]"} else {"  [Create]"},
            if app.focus_field == 4 { 
                tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
            } else { 
                tui::style::Style::default().fg(tui::style::Color::Gray) 
            }
        )
    ]));
    let cancel_btn = Paragraph::new(Spans::from(vec![
        Span::styled(
            if app.focus_field == 5 {"▶ [Cancel]"} else {"  [Cancel]"},
            if app.focus_field == 5 { 
                tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) 
            } else { 
                tui::style::Style::default().fg(tui::style::Color::Gray) 
            }
        )
    ]));
    f.render_widget(create_btn, tui::layout::Rect { x: area.x + 2, y, width: 16, height: 1 });
    f.render_widget(cancel_btn, tui::layout::Rect { x: area.x + 20, y, width: 16, height: 1 });
}

fn render_delete_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 4,
        y: f.size().height / 3,
        width: f.size().width / 2,
        height: 10,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Delete Property");
    f.render_widget(modal, area);
    
    let p = &app.properties[app.selected_property];
    let msg = format!("Type the domain '{}' to confirm deletion:", p.domain);
    f.render_widget(Paragraph::new(msg), tui::layout::Rect { 
        x: area.x + 2, 
        y: area.y + 1, 
        width: area.width - 4, 
        height: 2 
    });

    // Input box
    let input_box = Block::default()
        .borders(Borders::ALL)
        .border_style(tui::style::Style::default().fg(tui::style::Color::Yellow));
    let input_y = area.y + 4;
    let input_x = area.x + 2;
    let input_w = area.width - 4;
    let input_h = 1;
    f.render_widget(input_box, tui::layout::Rect { x: input_x, y: input_y, width: input_w, height: input_h });
    
    let input_text = format!(" {}", app.delete_input);
    f.render_widget(
        Paragraph::new(input_text).style(
            tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD)
        ), 
        tui::layout::Rect { x: input_x, y: input_y, width: input_w, height: input_h }
    );
    
    let btn = Paragraph::new(Spans::from(vec![
        Span::styled("[Enter] Confirm | [Esc] Cancel", tui::style::Style::default().fg(tui::style::Color::Gray))
    ]));
    f.render_widget(btn, tui::layout::Rect { x: area.x + 2, y: area.y + 7, width: area.width - 4, height: 1 });
}

fn render_deployment_key_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 12,
        y: f.size().height / 3,
        width: f.size().width * 5 / 6,
        height: 11,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Deployment Key");
    f.render_widget(modal, area);
    
    let msg = "Deployment key generated. Save this key securely.";
    f.render_widget(Paragraph::new(msg), tui::layout::Rect { 
        x: area.x + 2, 
        y: area.y + 1, 
        width: area.width - 4, 
        height: 1 
    });

    // Key in a multi-line bordered box
    let key_box = Block::default()
        .borders(Borders::ALL)
        .border_style(tui::style::Style::default().fg(tui::style::Color::Yellow))
        .title("Key (Ctrl+C to copy)");
    let key_y = area.y + 3;
    let key_x = area.x + 2;
    let key_w = area.width - 4;
    let key_h = 3;
    f.render_widget(key_box, tui::layout::Rect { x: key_x, y: key_y, width: key_w, height: key_h });
    
    f.render_widget(
        Paragraph::new(app.deployment_key_value.as_str())
            .style(tui::style::Style::default().fg(tui::style::Color::Yellow))
            .wrap(Wrap { trim: false }),
        tui::layout::Rect { x: key_x + 1, y: key_y + 1, width: key_w - 2, height: key_h - 2 }
    );

    // Save/Cancel buttons
    let btns = Spans::from(vec![
        Span::styled("[Enter] Save", tui::style::Style::default().fg(tui::style::Color::Green).add_modifier(tui::style::Modifier::BOLD)),
        Span::raw("  "),
        Span::styled("[Esc] Cancel", tui::style::Style::default().fg(tui::style::Color::Red)),
        Span::raw("  "),
        Span::styled("[Ctrl+C] Copy", tui::style::Style::default().fg(tui::style::Color::Gray)),
    ]);
    f.render_widget(Paragraph::new(btns), tui::layout::Rect { 
        x: area.x + 2, 
        y: area.y + 8, 
        width: area.width - 4, 
        height: 1 
    });
}

fn render_edit_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let modal_height = 13.min(f.size().height);
    let modal_y = if f.size().height > modal_height {
        f.size().height / 4
    } else {
        0
    };
    let area = tui::layout::Rect {
        x: f.size().width / 4,
        y: modal_y,
        width: f.size().width / 2,
        height: modal_height,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Edit Property Name");
    f.render_widget(modal, area);
    
    let p = &app.properties[app.selected_property];
    
    // Name (editable)
    let name_field = Spans::from(vec![
        Span::styled("▶ Name:", tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD)),
        Span::raw(" "),
        Span::styled(&app.edit_name_input, tui::style::Style::default().fg(tui::style::Color::White)),
    ]);
    let mut y = area.y + 2;
    f.render_widget(Paragraph::new(name_field), tui::layout::Rect { 
        x: area.x + 2, 
        y, 
        width: area.width - 4, 
        height: 1 
    });
    y += 2;

    // Domain (read only)
    let domain_field = Spans::from(vec![
        Span::styled("Domain:", tui::style::Style::default().fg(tui::style::Color::Gray)),
        Span::raw(" "),
        Span::styled(&p.domain, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(domain_field), tui::layout::Rect { 
        x: area.x + 2, 
        y, 
        width: area.width - 4, 
        height: 1 
    });
    y += 2;

    // Template (read only)
    let template_field = Spans::from(vec![
        Span::styled("Template:", tui::style::Style::default().fg(tui::style::Color::Gray)),
        Span::raw(" "),
        Span::styled(&p.template, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(template_field), tui::layout::Rect { 
        x: area.x + 2, 
        y, 
        width: area.width - 4, 
        height: 1 
    });
    y += 1;

    // Template Description (read only)
    let template_desc = get_template_description(&p.template);
    let template_desc_field = Spans::from(vec![
        Span::styled("Description:", tui::style::Style::default().fg(tui::style::Color::Gray)),
        Span::raw(" "),
        Span::styled(&template_desc, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(template_desc_field), tui::layout::Rect { 
        x: area.x + 2, 
        y, 
        width: area.width - 4, 
        height: 1 
    });
    y += 1;

    // Custom Params (read only)
    let params_field = Spans::from(vec![
        Span::styled("Custom Params:", tui::style::Style::default().fg(tui::style::Color::Gray)),
        Span::raw(" "),
        Span::styled(&p.custom_params, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
    ]);
    f.render_widget(Paragraph::new(params_field), tui::layout::Rect { 
        x: area.x + 2, 
        y, 
        width: area.width - 4, 
        height: 1 
    });
    y += 1;

    // Save/Cancel buttons (only if fits)
    if y + 1 < area.y + area.height {
        let btns = Spans::from(vec![
            Span::styled("[Enter] Save", tui::style::Style::default().fg(tui::style::Color::Green).add_modifier(tui::style::Modifier::BOLD)),
            Span::raw("  "),
            Span::styled("[Esc] Cancel", tui::style::Style::default().fg(tui::style::Color::Red)),
        ]);
        f.render_widget(Paragraph::new(btns), tui::layout::Rect { 
            x: area.x + 2, 
            y: y + 1, 
            width: area.width - 4, 
            height: 1 
        });
    }
}

fn render_help_modal<B: Backend>(f: &mut Frame<B>, _app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 6,
        y: f.size().height / 6,
        width: f.size().width * 2 / 3,
        height: f.size().height * 2 / 3,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Help");
    f.render_widget(modal, area);
    
    let help_lines = vec![
        Spans::from("VestaCP Lite Help Menu"),
        Spans::from(""),
        Spans::from("[h] Show/Hide this help"),
        Spans::from("[a] Add Property"),
        Spans::from("[d] Delete Property"),
        Spans::from("[e] Edit Property Name"),
        Spans::from("[k] Get Deployment Key"),
        Spans::from("[q] Quit"),
        Spans::from("[Up/Down] Navigate"),
        Spans::from("[Enter] Select/Confirm"),
        Spans::from("[Esc] Cancel/Close Modal"),
    ];
    let help = Paragraph::new(help_lines)
        .block(Block::default())
        .alignment(tui::layout::Alignment::Left);
    f.render_widget(help, tui::layout::Rect {
        x: area.x + 2,
        y: area.y + 2,
        width: area.width - 4,
        height: area.height - 4,
    });
}

fn render_container_status_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 6,
        y: f.size().height / 4,
        width: f.size().width * 2 / 3,
        height: f.size().height / 2,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Container Creation Status");
    f.render_widget(modal, area);
    
    f.render_widget(
        Paragraph::new(app.container_status_output.as_str())
            .style(tui::style::Style::default().fg(tui::style::Color::Yellow))
            .wrap(Wrap { trim: false }),
        tui::layout::Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 4,
        },
    );
    let btns = Spans::from(vec![
        Span::styled("[Enter/Esc] Close", tui::style::Style::default().fg(tui::style::Color::Green)),
    ]);
    f.render_widget(Paragraph::new(btns), tui::layout::Rect { 
        x: area.x + 2, 
        y: area.y + area.height - 2, 
        width: area.width - 4, 
        height: 1 
    });
}

fn render_bash_modal<B: Backend>(f: &mut Frame<B>, app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 8,
        y: f.size().height / 8,
        width: f.size().width * 3 / 4,
        height: f.size().height * 3 / 4,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Bash into Container");
    f.render_widget(modal, area);
    
    f.render_widget(
        Paragraph::new(app.bash_output.as_str())
            .style(tui::style::Style::default().fg(tui::style::Color::Yellow))
            .wrap(Wrap { trim: false }),
        tui::layout::Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 6,
        },
    );
    let btns = Spans::from(vec![
        Span::styled("[Esc] Exit Bash", tui::style::Style::default().fg(tui::style::Color::Green)),
    ]);
    f.render_widget(Paragraph::new(btns), tui::layout::Rect { 
        x: area.x + 2, 
        y: area.y + area.height - 3, 
        width: area.width - 4, 
        height: 1 
    });
}

fn render_screen_too_small_modal<B: Backend>(f: &mut Frame<B>, _app: &AppState) {
    let area = tui::layout::Rect {
        x: f.size().width / 6,
        y: f.size().height / 3,
        width: f.size().width * 2 / 3,
        height: 9,
    };
    f.render_widget(Clear, area);
    let modal = Block::default().borders(Borders::ALL).title("Screen Too Small");
    f.render_widget(modal, area);
    
    let msg = "Your terminal is too small to display all features.\n\nPlease resize to at least 100x30.\n\n[Enter/Esc] to continue.";
    f.render_widget(
        Paragraph::new(msg)
            .style(tui::style::Style::default().fg(tui::style::Color::Red))
            .wrap(Wrap { trim: false }),
        tui::layout::Rect {
            x: area.x + 2,
            y: area.y + 2,
            width: area.width - 4,
            height: area.height - 4,
        },
    );
}
