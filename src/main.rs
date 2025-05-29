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
struct Project {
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
    projects: Vec<Project>,
    selected_project: usize, // index of selected project
    show_deployment_key_modal: bool, // New modal state
    deployment_key_value: String,     // Holds the generated key for modal
    show_help_modal: bool,            // Help modal state
}

impl Default for AppState {
    fn default() -> Self {
        let mut projects = load_projects();
        update_all_projects_container_names(&mut projects);
        Self {
            show_create_modal: false,
            show_delete_modal: false,
            delete_input: String::new(),
            container_name: String::new(),
            domain_name: String::new(),
            template_idx: 0,
            templates: vec!["ubuntu:22.04".to_string(), "alpine:3.18".to_string(), "debian:12".to_string()],
            custom_params: String::new(),
            focus_field: 0,
            projects,
            selected_project: 0,
            show_deployment_key_modal: false,
            deployment_key_value: String::new(),
            show_help_modal: false,
        }
    }
}

fn load_projects() -> Vec<Project> {
    let path = "projects.json";
    if let Ok(data) = fs::read_to_string(path) {
        serde_json::from_str(&data).unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn save_projects(projects: &[Project]) {
    let path = "projects.json";
    if let Ok(json) = serde_json::to_string_pretty(projects) {
        let _ = fs::write(path, json);
    }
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

fn run_tui() -> Result<(), io::Error> {
    let mut stdout = io::stdout();
    crossterm::execute!(stdout, crossterm::terminal::Clear(crossterm::terminal::ClearType::All))?;
    crossterm::terminal::enable_raw_mode()?;
    let backend = CrosstermBackend::new(&mut stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = AppState::default();

    loop {
        terminal.draw(|f| {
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
            let menu = Paragraph::new("[h] Help   [c] Create Project   [d] Delete Project   [q] Quit")
                .block(Block::default().borders(Borders::ALL).title("Menu"));
            let menu_logo_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Length(20), // Logo box width
                    Constraint::Min(0),     // Menu takes the rest
                ])
                .split(top_chunks[0]);
            f.render_widget(logo, menu_logo_chunks[0]);
            f.render_widget(menu, menu_logo_chunks[1]);

            // Main content (projects/containers/details)
            let chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(30),
                    Constraint::Percentage(70),
                ])
                .split(top_chunks[1]);

            // Show projects from app.projects, highlight selected
            let project_items: Vec<ListItem> = if app.projects.is_empty() {
                vec![ListItem::new("No projects").style(tui::style::Style::default().fg(tui::style::Color::DarkGray))]
            } else {
                app.projects.iter().enumerate().map(|(i, p)| {
                    let mut item = ListItem::new(format!("{} ({}, {})", p.name, p.domain, p.template));
                    if i == app.selected_project {
                        item = item.style(tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD));
                    }
                    item
                }).collect()
            };
            let projects = List::new(project_items)
                .block(Block::default().borders(Borders::ALL).title("Projects"));
            f.render_widget(projects, chunks[0]);

            // Show details of selected project on the right
            // Split right column into: details, containers, deployments, guide
            let right_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(7), // Project details
                    Constraint::Min(7),   // Containers list
                    Constraint::Length(5), // Deployments
                    Constraint::Length(3), // Guide
                ])
                .split(chunks[1]);

            // Project details
            let details = if app.projects.is_empty() {
                Paragraph::new("No project selected.")
                    .block(Block::default().borders(Borders::ALL).title("Project Details"))
            } else {
                let p = &app.projects[app.selected_project];
                let text = format!(
                    "Name: {}\nDomain: {}\nTemplate: {}\nCustom Params: {}",
                    p.name, p.domain, p.template, p.custom_params
                );
                Paragraph::new(text)
                    .block(Block::default().borders(Borders::ALL).title("Project Details"))
            };
            f.render_widget(details, right_chunks[0]);

            // Containers sub-screen
            let containers = if app.projects.is_empty() {
                Paragraph::new("No project selected.")
                    .block(Block::default().borders(Borders::ALL).title("Active Containers"))
            } else {
                let p = &app.projects[app.selected_project];
                if p.containers.is_empty() {
                    Paragraph::new("No active containers for this project.")
                        .block(Block::default().borders(Borders::ALL).title("Active Containers"))
                } else {
                    let output = Command::new("incus")
                        .arg("list")
                        .arg("--format")
                        .arg("json")
                        .output();
                    let mut lines = vec![];
                    if let Ok(output) = output {
                        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                            if let Some(arr) = json.as_array() {
                                for c in arr {
                                    let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("");
                                    if p.containers.contains(&name.to_string()) {
                                        let status = c.get("status").and_then(|v| v.as_str()).unwrap_or("");
                                        let ips = c.get("state").and_then(|s| s.get("network")).and_then(|n| n.as_object()).map(|net| {
                                            net.values().flat_map(|iface| iface.get("addresses").and_then(|a| a.as_array()).map(|addrs| {
                                                addrs.iter().filter_map(|addr| addr.get("address").and_then(|ip| ip.as_str())).collect::<Vec<_>>()
                                            })).flatten().collect::<Vec<_>>()
                                        }).unwrap_or_default();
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
                                        lines.push(format!("{} [{}] {}\n    {}", name, status, ips.join(", "), stats.trim()));
                                    }
                                }
                            }
                        }
                    }
                    if lines.is_empty() {
                        Paragraph::new("No active containers for this project.")
                            .block(Block::default().borders(Borders::ALL).title("Active Containers"))
                    } else {
                        Paragraph::new(lines.join("\n\n"))
                            .block(Block::default().borders(Borders::ALL).title("Active Containers"))
                    }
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

            let guide_text = if app.projects.is_empty() {
                "[Up/Down] Navigate | [Enter] Select".to_string()
            } else {
                "[Up/Down] Navigate | [Enter] Select | [k] Create Deployment Key".to_string()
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
                    height: 15,
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Create Container");
                f.render_widget(modal, area);

                // Improved field labels and clickable/selectable highlighting
                let fields = vec![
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
                    Spans::from(vec![
                        Span::styled(
                            if app.focus_field == 3 {"▶ Custom Params:"} else {"  Custom Params:"},
                            if app.focus_field == 3 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                        ),
                    ]),
                    Spans::from(vec![
                        Span::styled(&app.custom_params, tui::style::Style::default().fg(tui::style::Color::White)),
                    ]),
                ];
                let mut y = area.y + 2;
                for line in fields.iter() {
                    f.render_widget(Paragraph::new(line.clone()), tui::layout::Rect { x: area.x + 2, y, width: area.width - 4, height: 1 });
                    y += 2;
                }
                // Create button
                let create_btn = Paragraph::new(Spans::from(vec![
                    Span::styled(
                        if app.focus_field == 4 {"▶ [Create]"} else {"  [Create]"},
                        if app.focus_field == 4 { tui::style::Style::default().fg(tui::style::Color::Yellow).add_modifier(tui::style::Modifier::BOLD) } else { tui::style::Style::default().fg(tui::style::Color::Gray) }
                    )
                ]))
                .block(Block::default());
                f.render_widget(create_btn, tui::layout::Rect { x: area.x + 2, y, width: 16, height: 1 });
            }

            // Modal for deleting project
            if app.show_delete_modal && !app.projects.is_empty() {
                let area = tui::layout::Rect {
                    x: f.size().width / 4,
                    y: f.size().height / 3,
                    width: f.size().width / 2,
                    height: 10, // Increased height for better visibility
                };
                f.render_widget(Clear, area);
                let modal = Block::default().borders(Borders::ALL).title("Delete Project");
                f.render_widget(modal, area);
                let p = &app.projects[app.selected_project];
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

            // Render help modal if needed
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
                    Spans::from("[c] Create Project"),
                    Spans::from("[d] Delete Project"),
                    Spans::from("[k] Create Deployment Key"),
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
        })?;

        if event::poll(std::time::Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if app.show_help_modal {
                    match key.code {
                        KeyCode::Char('h') | KeyCode::Esc => app.show_help_modal = false,
                        _ => {}
                    }
                } else if app.show_create_modal {
                    match key.code {
                        KeyCode::Esc => app.show_create_modal = false,
                        KeyCode::Tab => app.focus_field = (app.focus_field + 1) % 5,
                        KeyCode::BackTab => app.focus_field = (app.focus_field + 4) % 5,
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
                                3 => app.custom_params.push(c),
                                _ => {}
                            }
                        }
                        KeyCode::Backspace => {
                            match app.focus_field {
                                0 => { app.container_name.pop(); },
                                1 => { app.domain_name.pop(); },
                                3 => { app.custom_params.pop(); },
                                _ => {}
                            }
                        }
                        KeyCode::Enter => {
                            if app.focus_field == 4 {
                                // Save project to projects.json
                                let project = Project {
                                    name: app.container_name.clone(),
                                    domain: app.domain_name.clone(),
                                    template: app.templates[app.template_idx].clone(),
                                    custom_params: app.custom_params.clone(),
                                    containers: vec![], // Initialize with empty containers
                                    deployment_key: None, // Initialize with no deployment key
                                };
                                app.projects.push(project.clone());
                                save_projects(&app.projects);
                                // Reset modal fields
                                app.container_name.clear();
                                app.domain_name.clear();
                                app.template_idx = 0;
                                app.custom_params.clear();
                                app.focus_field = 0;
                                app.show_create_modal = false;
                            }
                        }
                        _ => {}
                    }
                } else if app.show_delete_modal && !app.projects.is_empty() {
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
                            let domain = &app.projects[app.selected_project].domain;
                            if app.delete_input == *domain {
                                app.projects.remove(app.selected_project);
                                if app.selected_project > 0 && app.selected_project >= app.projects.len() {
                                    app.selected_project -= 1;
                                }
                                save_projects(&app.projects);
                                app.show_delete_modal = false;
                                app.delete_input.clear();
                            }
                        },
                        _ => {}
                    }
                } else if app.show_deployment_key_modal {
                    match key.code {
                        KeyCode::Enter => {
                            // Save the hash of the key to the project
                            if !app.projects.is_empty() {
                                if let Some(proj) = app.projects.get_mut(app.selected_project) {
                                    use sha2::{Sha512, Digest};
                                    let mut hasher = Sha512::new();
                                    hasher.update(app.deployment_key_value.as_bytes());
                                    let hash = hasher.finalize();
                                    let hash_hex = hash.iter().map(|b| format!("{:02x}", b)).collect::<String>();
                                    proj.deployment_key = Some(hash_hex);
                                    save_projects(&app.projects);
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
                } else {
                    match key.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Char('c') => app.show_create_modal = true,
                        KeyCode::Char('d') => {
                            if !app.projects.is_empty() {
                                app.show_delete_modal = true;
                                app.delete_input.clear();
                            }
                        },
                        KeyCode::Char('k') => {
                            if !app.projects.is_empty() {
                                // Generate 32-byte hex key and show in modal, but do not save yet
                                let mut bytes = [0u8; 32];
                                rand::rng().fill_bytes(&mut bytes);
                                let key = bytes.iter().map(|b| format!("{:02x}", b)).collect::<String>();
                                app.deployment_key_value = key;
                                app.show_deployment_key_modal = true;
                            }
                        },
                        KeyCode::Char('h') => app.show_help_modal = true,
                        KeyCode::Up => {
                            if app.selected_project > 0 {
                                app.selected_project -= 1;
                            }
                        }
                        KeyCode::Down => {
                            if app.selected_project + 1 < app.projects.len() {
                                app.selected_project += 1;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    crossterm::terminal::disable_raw_mode()?;
    Ok(())
}

fn update_all_projects_container_names(projects: &mut [Project]) {
    let output = Command::new("incus")
        .arg("list")
        .arg("--format")
        .arg("json")
        .output();
    let containers_json = if let Ok(output) = output {
        serde_json::from_slice::<serde_json::Value>(&output.stdout).ok()
    } else {
        None
    };
    for project in projects.iter_mut() {
        let mut names = vec![];
        if let Some(json) = &containers_json {
            if let Some(arr) = json.as_array() {
                for c in arr {
                    let name = c.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if name.contains(&project.name) || name.contains(&project.domain) {
                        names.push(name.to_string());
                    }
                }
            }
        }
        project.containers = names;
    }
    save_projects(projects);
}
