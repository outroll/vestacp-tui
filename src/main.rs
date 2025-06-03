use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::process::Command;
use tui::{backend::CrosstermBackend, Terminal};
use tui::widgets::{Block, Borders, List, ListItem, Paragraph, Clear};
use tui::text::{Span, Spans};
use tui::layout::{Layout, Constraint, Direction};
use crossterm::event::{self, Event, KeyCode};
use rand::RngCore;
use sha2::{Sha512, Digest};

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct ContainerConfig {
    name: String,
    image: String,
    project: Option<String>,
    // Add more fields as needed
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct Property {
    name: String,
    domain: String,
    template: String,
    custom_params: String,
    containers: Vec<String>, // Only container names
    deployment_key: Option<String>, // New field for deployment key
}

// Add UI state for modal
struct AppState {
    show_create_modal: bool,
    show_delete_modal: bool,
    delete_input: String,
    container_name: String,
    domain_name: String,
    template_idx: usize,
    templates: Vec<String>,
    custom_params: String,
    focus_field: usize, // 0: name, 1: domain, 2: template, 3: params, 4: create btn
    properties: Vec<Property>,
    selected_property: usize, // index of selected property
    show_deployment_key_modal: bool, // New modal state
    deployment_key_value: String,     // Holds the generated key for modal
    show_help_modal: bool,            // Help modal state
    show_edit_modal: bool,            // Edit modal state
    edit_name_input: String,          // Input for editing name
    show_container_status_modal: bool, // Modal for container creation status
    container_status_output: String,  // Output of container creation
    container_list_focused: bool,     // true if containers list is focused
    selected_container: usize,        // index of selected container when focused
    show_bash_modal: bool,            // Modal for bash prompt
    bash_output: String,              // Output of incus exec
    show_screen_too_small_modal: bool, // New state for screen size modal
    shown_screen_too_small_modal: bool, // Track if modal was already shown
}

impl Default for AppState {
    fn default() -> Self {
        let mut properties = load_properties();
        update_all_properties_container_names(&mut properties);
        Self {
            show_create_modal: false,
            show_delete_modal: false,
            delete_input: String::new(),
            container_name: String::new(),
            domain_name: String::new(),
            template_idx: 0,
            templates: load_templates(),
            custom_params: String::new(),
            focus_field: 0,
            properties,
            selected_property: 0,
            show_deployment_key_modal: false,
            deployment_key_value: String::new(),
            show_help_modal: false,
            show_edit_modal: false,
            edit_name_input: String::new(),
            show_container_status_modal: false,
            container_status_output: String::new(),
            container_list_focused: false,
            selected_container: 0,
            show_bash_modal: false,
            bash_output: String::new(),
            show_screen_too_small_modal: false,
            shown_screen_too_small_modal: false,
        }
    }
}

fn load_properties() -> Vec<Property> {
    let path = "config.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&data) {
            if let Some(props) = json.get("properties") {
                serde_json::from_value(props.clone()).unwrap_or_default()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    }
}

fn save_properties(properties: &[Property]) {
    let path = "config.json";
    let mut obj = serde_json::Map::new();
    obj.insert("properties".to_string(), serde_json::to_value(properties).unwrap_or_default());
    let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap();
    let _ = fs::write(path, json);
}

#[derive(Debug, Deserialize)]
struct TemplateEntry {
    name: String,
    description: String,
    containers: Vec<String>,
    ports: Vec<u16>,
    download_url: String,
}

fn load_templates() -> Vec<String> {
    let path = "templates.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(entries) = serde_json::from_str::<Vec<TemplateEntry>>(&data) {
            return entries.into_iter().map(|t| t.name).collect();
        }
    }
    vec!["ubuntu:22.04".to_string(), "alpine:3.18".to_string(), "debian:12".to_string(), "custom".to_string()]
}

fn main() {
    run_tui().unwrap();
}

#[allow(dead_code)]
fn create_container(cfg: &ContainerConfig, backend: &str) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
            .expect("Failed to execute incus")
    } else {
        Command::new("lxc")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
            .expect("Failed to execute lxc")
    };
    println!("{}", String::from_utf8_lossy(&output.stdout));
}

#[allow(dead_code)]
fn list_containers(backend: &str) {
    let output = if backend == "incus" {
        Command::new("incus").arg("list").output().expect("Failed to execute incus")
    } else {
        Command::new("lxc").arg("list").output().expect("Failed to execute lxc")
    };
    println!("{}", String::from_utf8_lossy(&output.stdout));
}

// Returns (output, error)
fn create_container_with_output(cfg: &ContainerConfig, backend: &str) -> (String, String) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
    } else {
        Command::new("lxc")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
    };
    match output {
        Ok(output) => (
            String::from_utf8_lossy(&output.stdout).to_string(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        ),
        Err(e) => (
            String::new(),
            format!("Failed to execute {}: {}", backend, e),
        ),
    }
}

fn run_tui() -> Result<(), io::Error> {
    let mut stdout = io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::Clear(crossterm::terminal::ClearType::All))?;
    crossterm::terminal::enable_raw_mode()?;
    let backend = CrosstermBackend::new(&mut stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = AppState::default();

    loop {
        terminal.draw(|f| {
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
            // Top menu bar and logo
            let top_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3), // Menu bar and logo
                    Constraint::Min(0),    // Main content
                ])
                .split(f.size());

            // Place the logo on the left in its own box, and the menu to the right spanning the rest of the width
            // Make the logo bold and centered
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
                .split(top_chunks[0]);
            f.render_widget(logo, menu_logo_chunks[0]);
            f.render_widget(menu, menu_logo_chunks[1]);

            // Main content (properties/containers/details)
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(30),
                    Constraint::Percentage(70),
                ])
                .split(top_chunks[1]);

            // Show properties from app.properties, highlight selected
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
            f.render_widget(properties, chunks[0]);

            // Show details of selected property on the right
            // Split right column into: details, containers, deployments, guide
            let right_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(7), // Property details
                    Constraint::Min(7),   // Containers list
                    Constraint::Length(5), // Deployments
                    Constraint::Length(3), // Guide
                ])
                .split(chunks[1]);

            // Property details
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
            f.render_widget(details, right_chunks[0]);

            // Containers sub-screen
            let containers = if app.properties.is_empty() {
                List::new(vec![ListItem::new("No property selected.").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))])
                    .block(Block::default().borders(Borders::ALL).title("Containers"))
            } else {
                let p = &app.properties[app.selected_property];
                if p.containers.is_empty() {
                    List::new(vec![ListItem::new("No active containers for this property.").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))])
                        .block(Block::default().borders(Borders::ALL).title("Containers"))
                } else {
                    let output = Command::new("incus")
                        .arg("list")
                        .arg("--format")
                        .arg("json")
                        .output();
                    let mut container_items = vec![];
                    let mut incus_names = std::collections::HashSet::new();
                    let mut incus_map = std::collections::HashMap::new();
                    if let Ok(output) = output {
                        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                            if let Some(arr) = json.as_array() {
                                for c in arr {
                                    if let Some(name) = c.get("name").and_then(|v| v.as_str()) {
                                        incus_names.insert(name.to_string());
                                        incus_map.insert(name.to_string(), c.clone());
                                    }
                                }
                            }
                        }
                    }
                    for name in &p.containers {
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
                                        stats += &format!("CPU: {:.2}s ", usage_sec);
                                    }
                                }
                                if let Some(memory) = state.get("memory") {
                                    if let Some(usage) = memory.get("usage") {
                                        let usage_mb = usage.as_u64().unwrap_or(0) as f64 / 1024.0 / 1024.0;
                                        stats += &format!("RAM: {:.1}MB ", usage_mb);
                                    }
                                }
                                if let Some(disk) = state.get("disk") {
                                    if let Some(root) = disk.get("root") {
                                        if let Some(usage) = root.get("usage") {
                                            let usage_gb = usage.as_u64().unwrap_or(0) as f64 / 1024.0 / 1024.0 / 1024.0;
                                            stats += &format!("Disk: {:.2}GB", usage_gb);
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
                            let mut item = ListItem::new(format!("{} [NOT FOUND]", name))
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
            };
            f.render_widget(containers, right_chunks[1]);

            // Deployments section (mockup)
            let deployments_mock = vec![
                ("a1b2c3d", "2025-05-28 14:32", "12.4MB"),
                ("d4e5f6a", "2025-05-27 09:10", "11.8MB"),
                ("b7c8d9e", "2025-05-25 18:45", "13.1MB"),
            ];
            let deployments_lines: Vec<String> = deployments_mock.iter()
                .map(|(hash, time, size)| format!("Commit: {} | Time: {} | Size: {}", hash, time, size))
                .collect();
            let deployments = Paragraph::new(deployments_lines.join("\n"))
                .block(Block::default().borders(Borders::ALL).title("Deployments"));
            f.render_widget(deployments, right_chunks[2]);

            let guide_text = if app.properties.is_empty() {
                "[Up/Down] Navigate | [Enter] Select".to_string()
            } else {
                "[Up/Down] Navigate | [Enter] Select | [k] Get Deployment Key".to_string()
            };
            let guide = Paragraph::new(guide_text)
                .block(Block::default().borders(Borders::ALL).title("Guide"));
            f.render_widget(guide, right_chunks[3]);

            // Modal for creating container
            if app.show_create_modal {
                let area = tui::layout::Rect {
                    x: f.size().width / 4,
                    y: f.size().height / 4,
                    width: f.size().width / 2,
                    height: 17, // Increased height to fit all fields and description
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Add Propety");
                f.render_widget(modal, area);

                // Improved field labels and clickable/selectable highlighting
                let mut fields = vec![
                    Spans::from(vec![
                        Span::styled(
                            if app.focus_field == 0 {"▶ Name:"} else {"  Name:"},
                            if app.focus_field == 0 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                        ),
                        Span::raw(" "),
                        Span::styled(&app.container_name, tui::style::Style::default().fg(tui::style::Color::White)),
                    ]),
                    Spans::from(vec![
                        Span::styled(
                            if app.focus_field == 1 {"▶ Domain:"} else {"  Domain:"},
                            if app.focus_field == 1 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                        ),
                        Span::raw(" "),
                        Span::styled(&app.domain_name, tui::style::Style::default().fg(tui::style::Color::White)),
                    ]),
                    Spans::from(vec![
                        Span::styled(
                            if app.focus_field == 2 {"▶ Template:"} else {"  Template:"},
                            if app.focus_field == 2 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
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
                        if app.focus_field == 3 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                    ),
                ]));
                fields.push(Spans::from(vec![
                    Span::styled(&app.custom_params, tui::style::Style::default().fg(tui::style::Color::White)),
                ]));
                let mut y = area.y + 2;
                for line in fields.iter() {
                    f.render_widget(Paragraph::new(line.clone()), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                    y += 2;
                }
                // Create and Cancel buttons
                let create_btn = Paragraph::new(Spans::from(vec![
                    Span::styled(
                        if app.focus_field == 4 {"▶ [Create]"} else {"  [Create]"},
                        if app.focus_field == 4 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                    )
                ]))
                .block(Block::default());
                let cancel_btn = Paragraph::new(Spans::from(vec![
                    Span::styled(
                        if app.focus_field == 5 {"▶ [Cancel]"} else {"  [Cancel]"},
                        if app.focus_field == 5 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                    )
                ]))
                .block(Block::default());
                f.render_widget(create_btn, tui::layout::Rect { x: area.x + 2, y, width: 16, height: 1 });
                f.render_widget(cancel_btn, tui::layout::Rect { x: area.x + 20, y, width: 16, height: 1 });
            }

            // Modal for deleting property
            if app.show_delete_modal && !app.properties.is_empty() {
                let area = tui::layout::Rect {
                    x: f.size().width / 4,
                    y: f.size().height / 3,
                    width: f.size().width / 2,
                    height: 10, // Increased height for better visibility
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Delete Property");
                f.render_widget(modal, area);
                let p = &app.properties[app.selected_property];
                let msg = format!(
                    "Type the domain '{}' to confirm deletion:",
                    p.domain
                );
                f.render_widget(Paragraph::new(msg), tui::layout::Rect { x: area.x + 2, y: area.y + 1, width: area.width - 4, height: 2 });
                // Use a single-line input with padding for visibility
                let input_box = Block::default()
                    .borders(Borders::ALL)
                    .border_style(tui::style::Style::default().fg(tui::style::Color::Yellow));
                let input_y = area.y + 4;
                let input_x = area.x + 2;
                let input_w = area.width - 4;
                let input_h = 1;
                f.render_widget(input_box, tui::layout::Rect { x: input_x, y: input_y, width: input_w, height: input_h });
                // Render the text inside the box with left padding
                let input_text = format!(" {}", app.delete_input);
                f.render_widget(Paragraph::new(input_text).style(tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD)), tui::layout::Rect { x: input_x, y: input_y, width: input_w, height: input_h });
                let btn = Paragraph::new(Spans::from(vec![Span::styled("[Enter] Confirm | [Esc] Cancel", tui::style::Style::default().fg(tui::style::Color::Gray))]));
                f.render_widget(btn, tui::layout::Rect { x: area.x + 2, y: area.y + 7, width: area.width - 4, height: 1 });
            }

            // Modal for deployment key
            if app.show_deployment_key_modal {
                let area = tui::layout::Rect {
                    x: f.size().width / 12, // narrower margin
                    y: f.size().height / 3,
                    width: f.size().width * 5 / 6, // wider modal
                    height: 11,
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Deployment Key");
                f.render_widget(modal, area);
                let msg = "Deployment key generated. Save this key securely.";
                f.render_widget(Paragraph::new(msg), tui::layout::Rect { x: area.x + 2, y: area.y + 1, width: area.width - 4, height: 1 });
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
                use tui::widgets::Wrap;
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
                f.render_widget(Paragraph::new(btns), tui::layout::Rect { x: area.x + 2, y: area.y + 8, width: area.width - 4, height: 1 });
            }

            // Modal for editing property name
            if app.show_edit_modal && !app.properties.is_empty() {
                // Clamp modal height and position to fit terminal
                let modal_height = 13.min(f.size().height as u16); // Increased height to fit all fields and description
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
                f.render_widget(Paragraph::new(name_field), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                y += 2;
                // Domain (read only)
                let domain_field = Spans::from(vec![
                    Span::styled("Domain:", tui::style::Style::default().fg(tui::style::Color::Gray)),
                    Span::raw(" "),
                    Span::styled(&p.domain, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
                ]);
                f.render_widget(Paragraph::new(domain_field), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                y += 2;
                // Template (read only)
                let template_field = Spans::from(vec![
                    Span::styled("Template:", tui::style::Style::default().fg(tui::style::Color::Gray)),
                    Span::raw(" "),
                    Span::styled(&p.template, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
                ]);
                f.render_widget(Paragraph::new(template_field), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                y += 1;
                // Template Description (read only)
                let template_desc = get_template_description(&p.template);
                let template_desc_field = Spans::from(vec![
                    Span::styled("Description:", tui::style::Style::default().fg(tui::style::Color::Gray)),
                    Span::raw(" "),
                    Span::styled(&template_desc, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
                ]);
                f.render_widget(Paragraph::new(template_desc_field), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                y += 1;
                // Custom Params (read only)
                let params_field = Spans::from(vec![
                    Span::styled("Custom Params:", tui::style::Style::default().fg(tui::style::Color::Gray)),
                    Span::raw(" "),
                    Span::styled(&p.custom_params, tui::style::Style::default().fg(tui::style::Color::DarkGray)),
                ]);
                f.render_widget(Paragraph::new(params_field), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                y += 1;
                // Save/Cancel buttons (only if fits)
                if y + 1 < area.y + area.height {
                    let btns = Spans::from(vec![
                        Span::styled("[Enter] Save", tui::style::Style::default().fg(tui::style::Color::Green).add_modifier(tui::style::Modifier::BOLD)),
                        Span::raw("  "),
                        Span::styled("[Esc] Cancel", tui::style::Style::default().fg(tui::style::Color::Red)),
                    ]);
                    f.render_widget(Paragraph::new(btns), tui::layout::Rect { x: area.x + 2, y: y + 1, width: area.width - 4, height: 1 });
                }
            }

            // Help modal
            if app.show_help_modal {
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
                    Spans::from("[c] Add Property"),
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

            // Modal for container creation status
            if app.show_container_status_modal {
                let area = tui::layout::Rect {
                    x: f.size().width / 6,
                    y: f.size().height / 4,
                    width: f.size().width * 2 / 3,
                    height: f.size().height / 2,
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Container Creation Status");
                f.render_widget(modal, area);
                use tui::widgets::Wrap;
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
                f.render_widget(Paragraph::new(btns), tui::layout::Rect { x: area.x + 2, y: area.y + area.height - 2, width: area.width - 4, height: 1 });
            }

            // Modal for bash prompt
            if app.show_bash_modal {
                let area = tui::layout::Rect {
                    x: f.size().width / 8,
                    y: f.size().height / 8,
                    width: f.size().width * 3 / 4,
                    height: f.size().height * 3 / 4,
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Bash into Container");
                f.render_widget(modal, area);
                use tui::widgets::Wrap;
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
                f.render_widget(Paragraph::new(btns), tui::layout::Rect { x: area.x + 2, y: area.y + area.height - 3, width: area.width - 4, height: 1 });
            }

            // Show screen too small modal if needed
            if app.show_screen_too_small_modal {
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
                use tui::widgets::Wrap;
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
                return; // Prevent drawing rest of UI
            }
        })?;

        if event::poll(std::time::Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if app.show_container_status_modal {
                    match key.code {
                        KeyCode::Enter | KeyCode::Esc => {
                            app.show_container_status_modal = false;
                            app.container_status_output.clear();
                        },
                        _ => {}
                    }
                } else if app.show_help_modal {
                    match key.code {
                        KeyCode::Char('h') | KeyCode::Esc => app.show_help_modal = false,
                        _ => {}
                    }
                } else if app.show_create_modal {
                    match key.code {
                        KeyCode::Esc => app.show_create_modal = false,
                        KeyCode::Tab => {
                            let max_field = if app.templates[app.template_idx] == "custom" { 6 } else { 5 };
                            app.focus_field = (app.focus_field + 1) % max_field;
                        }
                        KeyCode::BackTab => {
                            let max_field = if app.templates[app.template_idx] == "custom" { 6 } else { 5 };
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
                                2 => {}, // template is changed with Up/Down
                                3 => {
                                    app.custom_params.push(c);
                                    // If any text is added, set template to custom
                                    if !app.custom_params.is_empty() {
                                        let custom_idx = app.templates.iter().position(|t| t == "custom").unwrap_or(app.templates.len() - 1);
                                        app.template_idx = custom_idx;
                                    }
                                },
                                _ => {}
                            }
                        }
                        KeyCode::Backspace => {
                            match app.focus_field {
                                0 => { app.container_name.pop(); },
                                1 => { app.domain_name.pop(); },
                                2 => {},
                                3 => {
                                    app.custom_params.pop();
                                    // If text is removed and now empty, optionally reset template (not required by user)
                                },
                                _ => {}
                            }
                        }
                        KeyCode::Enter => {
                            if app.focus_field == 4 {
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
                                    format!("{}\n{}", out, err)
                                };
                                app.show_container_status_modal = true;
                                app.properties.push(property.clone());
                                save_properties(&app.properties);
                                // Reset modal fields
                                app.container_name.clear();
                                app.domain_name.clear();
                                app.template_idx = 0;
                                app.custom_params.clear();
                                app.focus_field = 0;
                                app.show_create_modal = false;
                            } else if app.focus_field == 5 {
                                // Cancel button
                                app.show_create_modal = false;
                                app.container_name.clear();
                                app.domain_name.clear();
                                app.template_idx = 0;
                                app.custom_params.clear();
                                app.focus_field = 0;
                            }
                        }
                        _ => {}
                    }
                } else if app.show_delete_modal && !app.properties.is_empty() {
                    match key.code {
                        KeyCode::Esc => {
                            app.show_delete_modal = false;
                            app.delete_input.clear();
                        },
                        KeyCode::Char(c) => {
                            app.delete_input.push(c);
                        },
                        KeyCode::Backspace => {
                            app.delete_input.pop();
                        },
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
                        },
                        _ => {}
                    }
                } else if app.show_deployment_key_modal {
                    match key.code {
                        KeyCode::Enter => {
                            // Save the hash of the key to the property
                            if !app.properties.is_empty() {
                                if let Some(proj) = app.properties.get_mut(app.selected_property) {
                                    use sha2::{Sha512, Digest};
                                    let mut hasher = Sha512::new();
                                    hasher.update(app.deployment_key_value.as_bytes());
                                    let hash = hasher.finalize();
                                    let hash_hex = hash.iter().map(|b| format!("{:02x}", b)).collect::<String>();
                                    proj.deployment_key = Some(hash_hex);
                                    save_properties(&app.properties);
                                }
                            }
                            app.show_deployment_key_modal = false;
                            app.deployment_key_value.clear();
                        },
                        KeyCode::Esc => {
                            // Cancel: do not save the key
                            app.show_deployment_key_modal = false;
                            app.deployment_key_value.clear();
                        },
                        _ => {}
                    }
                } else if app.show_edit_modal && !app.properties.is_empty() {
                    match key.code {
                        KeyCode::Esc => {
                            app.show_edit_modal = false;
                            app.edit_name_input.clear();
                        },
                        KeyCode::Char(c) => {
                            app.edit_name_input.push(c);
                        },
                        KeyCode::Backspace => {
                            app.edit_name_input.pop();
                        },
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
                        },
                        _ => {}
                    }
                } else if app.show_bash_modal {
                    match key.code {
                        KeyCode::Esc => {
                            app.show_bash_modal = false;
                            app.bash_output.clear();
                        },
                        _ => {}
                    }
                } else {
                    match key.code {
                        KeyCode::Char('q') => {
                            // Quit application
                            break;
                        }
                        KeyCode::Tab => {
                            if !app.properties.is_empty() {
                                if app.container_list_focused {
                                    app.container_list_focused = false;
                                } else if !app.properties[app.selected_property].containers.is_empty() {
                                    app.container_list_focused = true;
                                    app.selected_container = 0;
                                }
                            }
                        }
                        KeyCode::BackTab => {
                            if app.container_list_focused {
                                app.container_list_focused = false;
                            }
                        }
                        KeyCode::Up => {
                            if app.container_list_focused {
                                if app.selected_container > 0 {
                                    app.selected_container -= 1;
                                }
                            } else if app.selected_property > 0 {
                                app.selected_property -= 1;
                            }
                        }
                        KeyCode::Down => {
                            if app.container_list_focused {
                                let p = &app.properties[app.selected_property];
                                if app.selected_container + 1 < p.containers.len() {
                                    app.selected_container += 1;
                                }
                            } else if app.selected_property + 1 < app.properties.len() {
                                app.selected_property += 1;
                            }
                        }
                        KeyCode::Enter => {
                            if app.container_list_focused {
                                // Placeholder: could show container details or actions
                            } else {
                                // Select property or open modals
                                if app.properties.is_empty() {
                                    // No properties, do nothing
                                } else if app.show_deployment_key_modal {
                                    // In deployment key modal, Enter saves the key
                                    // (handled above in deployment key modal section)
                                } else if app.show_edit_modal {
                                    // In edit modal, Enter saves the name
                                    // (handled above in edit modal section)
                                } else {
                                    // Normally, Enter selects the property
                                    let _ = &app.properties[app.selected_property];
                                }
                            }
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
                                // Do not pre-fill with domain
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
                            // Get deployment key
                            if !app.properties.is_empty() {
                                if let Some(proj) = app.properties.get(app.selected_property) {
                                    if proj.deployment_key.is_some() {
                                        app.deployment_key_value = proj.deployment_key.clone().unwrap();
                                        app.show_deployment_key_modal = true;
                                    } else {
                                        app.deployment_key_value.clear();
                                        app.show_deployment_key_modal = false;
                                    }
                                }
                            }
                        }
                        KeyCode::Char('b') => {
                            if app.container_list_focused && !app.properties.is_empty() {
                                let p = &app.properties[app.selected_property];
                                if !p.containers.is_empty() && app.selected_container < p.containers.len() {
                                    let container_name = &p.containers[app.selected_container];
                                    // Run incus exec <container> /bin/sh -c 'echo BASH PROMPT; exec /bin/sh -i -c exit'
                                    let output = Command::new("incus")
                                        .arg("exec")
                                        .arg(container_name)
                                        .arg("--")
                                        .arg("/bin/sh")
                                        .arg("-c")
                                        .arg("echo BASH PROMPT; exec /bin/sh -i -c exit")
                                        .output();
                                    app.bash_output = match output {
                                        Ok(out) => String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr),
                                        Err(e) => format!("Failed to exec bash: {}", e),
                                    };
                                    app.show_bash_modal = true;
                                }
                            }
                        },
                        KeyCode::Char('r') => {
                            if app.container_list_focused && !app.properties.is_empty() {
                                let p = &app.properties[app.selected_property];
                                if !p.containers.is_empty() && app.selected_container < p.containers.len() {
                                    let container_name = &p.containers[app.selected_container];
                                    let output = Command::new("incus")
                                        .arg("restart")
                                        .arg(container_name)
                                        .output();
                                    let (success, msg) = match output {
                                        Ok(out) => {
                                            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                                            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                                            if out.status.success() {
                                                (true, format!("Container '{}' restarted successfully.\n{}{}", container_name, stdout, stderr))
                                            } else {
                                                (false, format!("Failed to restart container '{}':\n{}{}", container_name, stdout, stderr))
                                            }
                                        },
                                        Err(e) => (false, format!("Failed to restart container '{}': {}", container_name, e)),
                                    };
                                    app.container_status_output = msg;
                                    app.show_container_status_modal = true;
                                }
                            }
                        },
                        KeyCode::Char('s') => {
                            if app.container_list_focused && !app.properties.is_empty() {
                                let p = &app.properties[app.selected_property];
                                if !p.containers.is_empty() && app.selected_container < p.containers.len() {
                                    let container_name = &p.containers[app.selected_container];
                                    let output = Command::new("incus")
                                        .arg("stop")
                                        .arg(container_name)
                                        .output();
                                    let (success, msg) = match output {
                                        Ok(out) => {
                                            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                                            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                                            if out.status.success() {
                                                (true, format!("Container '{}' stopped successfully.\n{}{}", container_name, stdout, stderr))
                                            } else {
                                                (false, format!("Failed to stop container '{}':\n{}{}", container_name, stdout, stderr))
                                            }
                                        },
                                        Err(e) => (false, format!("Failed to stop container '{}': {}", container_name, e)),
                                    };
                                    app.container_status_output = msg;
                                    app.show_container_status_modal = true;
                                }
                            }
                        },
                        KeyCode::Char('t') => {
                            // Start container
                            if app.container_list_focused && !app.properties.is_empty() {
                                let p = &app.properties[app.selected_property];
                                if !p.containers.is_empty() && app.selected_container < p.containers.len() {
                                    let container_name = &p.containers[app.selected_container];
                                    let output = Command::new("incus")
                                        .arg("start")
                                        .arg(container_name)
                                        .output();
                                    let (success, msg) = match output {
                                        Ok(out) => {
                                            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                                            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
                                            if out.status.success() {
                                                (true, format!("Container '{}' started successfully.\n{}{}", container_name, stdout, stderr))
                                            } else {
                                                (false, format!("Failed to start container '{}':\n{}{}", container_name, stdout, stderr))
                                            }
                                        },
                                        Err(e) => (false, format!("Failed to start container '{}': {}", container_name, e)),
                                    };
                                    app.container_status_output = msg;
                                    app.show_container_status_modal = true;
                                }
                            }
                        },
                        _ => {}
                    }
                }
            }
        }

        if app.show_screen_too_small_modal {
            if event::poll(std::time::Duration::from_millis(200))? {
                if let Event::Key(key) = event::read()? {
                    match key.code {
                        KeyCode::Enter | KeyCode::Esc => {
                            app.show_screen_too_small_modal = false;
                        },
                        _ => {}
                    }
                }
            }
            continue; // Skip all other input handling while modal is shown
        }
    }

    crossterm::terminal::disable_raw_mode()?;
    Ok(())
}

// Update all properties with their corresponding container names
fn update_all_properties_container_names(properties: &mut Vec<Property>) {
    // No filtering: keep all containers from config.json
    // We'll handle missing containers in the UI rendering
}

// Helper function to get template description
fn get_template_description(template: &str) -> String {
    let path = "templates.json";
    if let Ok(data) = fs::read_to_string(path) {
        if let Ok(entries) = serde_json::from_str::<Vec<TemplateEntry>>(&data) {
            for entry in entries {
                if entry.name == template {
                    return entry.description;
                }
            }
        }
    }
    "No description available".to_string()
}
