use ratatui::crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::models::Deployment;
use crate::templates::get_template_description;
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::app::modal::{Help, Modal};
use crate::ui::widgets::container_list::ContainerList;
use crate::ui::widgets::deployments::Deployments;
use crate::ui::widgets::logo::Logo;
use crate::ui::widgets::menu::Menu;
use crate::ui::widgets::property_details::PropertyDetails;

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

        render_main_layout(f, self);
        render_modals(f, self);
    }
}

fn render_main_layout(f: &mut Frame, app: &mut App) {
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
        && app
            .properties
            .selected()
            .is_some_and(|p| !p.containers.is_empty())
    {
        Menu {
            title: "Container Menu",
            content: &[
                (&[KeyCode::Char('r')], "Restart"),
                (&[KeyCode::Char('s')], "Stop"),
                (&[KeyCode::Char('t')], "Start"),
                (&[KeyCode::Tab], "Back to Properties"),
                (&[KeyCode::Char('q')], "Quit"),
                (&[KeyCode::Char('b')], "Run Command"),
            ],
        }
    } else {
        Menu {
            title: "Menu",
            content: &[
                (&[KeyCode::Char('h')], "Help"),
                (&[KeyCode::Char('a')], "Add Property"),
                (&[KeyCode::Char('d')], "Delete Property"),
                (&[KeyCode::Char('e')], "Edit Property"),
                (&[KeyCode::Char('q')], "Quit"),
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

fn render_content(f: &mut Frame, app: &mut App, area: Rect) {
    // Main content (properties/containers/details)
    let [properties_area, details_area] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .areas(area);

    f.render_widget(&mut app.properties, properties_area);
    render_details_panel(f, app, details_area);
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

    f.render_widget(&PropertyDetails(app.properties.selected()), right_chunks[0]);
    f.render_widget(&ContainerList(app.properties.selected()), right_chunks[1]);
    render_deployments(f, app, right_chunks[2]);
    render_guide(f, app, right_chunks[3]);
}

fn render_deployments(f: &mut Frame, _app: &App, area: Rect) {
    use rand::{Rng, rng};
    // Deployments section (mockup)
    let gen_commit_hash =
        || -> Vec<u8> { (0..20).map(|_| rng().random_range(b'0'..=b'f')).collect() };
    let gen_timestamp = || -> String {
        let mut rng = rng();
        let year = 2020 + rng.random_range(0..5);
        let month = rng.random_range(1..=12);
        let day = rng.random_range(1..=28); // Avoid invalid dates
        let hour = rng.random_range(0..24);
        let minute = rng.random_range(0..60);
        format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
    };

    let gen_byte_count = || -> u128 { rng().random::<u16>() as u128 };

    let gen_random_deployment = || Deployment {
        commit_hash: gen_commit_hash(),
        timestamp: gen_timestamp(),
        size_bytes: gen_byte_count(),
    };

    let deployments = (0..10).map(|_| gen_random_deployment()).collect::<Vec<_>>();

    f.render_widget(&mut Deployments::new(&deployments), area);
}

fn render_guide(f: &mut Frame, app: &App, area: Rect) {
    let guide = Menu {
        title: "Guide",
        content: if app.properties.is_empty() {
            &[
                (&[KeyCode::Up, KeyCode::Down], "Navigate"),
                (&[KeyCode::Enter], "Select Property"),
            ]
        } else {
            &[
                (&[KeyCode::Up, KeyCode::Down], "Navigate"),
                (&[KeyCode::Enter], "Select Property"),
                (&[KeyCode::Char('k')], "Get Deployment Key"),
            ]
        },
    };
    f.render_widget(&guide, area);
}

fn render_modals(f: &mut Frame, app: &mut App) {
    if let Focus::Modal(Modal::CreateProperty(cp)) = &mut app.focus {
        f.render_widget(cp, f.area());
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
    if let Focus::Modal(Modal::Help(_)) = app.focus {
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

fn render_delete_modal(f: &mut Frame, app: &mut App) {
    let Some(property) = app.properties.selected() else {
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

    let msg = format!("Type the domain '{}' to confirm deletion:", property.domain);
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
        .border_style(Style::default().yellow());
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
        Paragraph::new(input_text).style(Style::default().yellow().bold()),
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
        .border_style(Style::default().yellow())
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
            .style(Style::default().yellow())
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
                    .bold(),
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
    let Some(property) = app.properties.selected() else {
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

    // Name (editable)
    let name_field = vec![
        Line::styled(
            "▶ Name:",
            Style::default()
                .yellow()
                .bold(),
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
        Line::styled(&property.domain, Style::default().fg(Color::DarkGray)),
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
            Line::styled(&property.template, Style::default().fg(Color::DarkGray)),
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
    let template_desc = get_template_description(&property.template);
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
            Line::styled(
                &property.custom_params,
                Style::default().fg(Color::DarkGray),
            ),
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
                        .bold(),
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
    f.render_widget(&Help {}, f.area());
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
            .style(Style::default().yellow())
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
            .style(Style::default().yellow())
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
