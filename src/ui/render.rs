use itertools::Itertools as _;
use ratatui::crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::models::Deployment;
use crate::ui::App;
use crate::ui::app::Focus;
use crate::ui::widgets::modal::{Modal, SmallScreen, TextInputModal as _};
use crate::ui::widgets::{ContainerList, Deployments, Logo, Menu, PropertyDetails};

impl App {
    pub fn draw(&mut self, f: &mut Frame) {
        // Check terminal size and show modal if too small (only once per execution)
        let min_width = 100;
        let min_height = 30;
        if f.area().width < min_width || f.area().height < min_height {
            self.show_screen_too_small_modal = true;
        }

        render_main_layout(f, self);
        render_modals(f, self);

        if self.show_screen_too_small_modal {
            SmallScreen.render(f.area(), f.buffer_mut())
        }
    }
}

fn render_main_layout(f: &mut Frame, app: &mut App) {
    // Top menu bar and logo
    let [header_area, content_area, footer_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .areas(f.area());

    render_header(f, app, header_area);
    render_content(f, app, content_area);
    render_footer(f, app, footer_area);
}

fn render_header(f: &mut Frame, app: &App, area: Rect) {
    // Place the logo on the left in its own box, and the menu to the right spanning the rest of the width

    let menu = if !app.properties.is_empty()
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
    use ratatui::symbols::{border, line};

    // Main content (properties/containers/details)
    let [properties_area, details_area] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .areas(area);

    let properties_block = Block::new()
        .borders(Borders::BOTTOM | Borders::LEFT | Borders::TOP)
        .title("Properties");
    f.render_widget(&properties_block, properties_area);
    let properties_area = properties_block.inner(properties_area);

    f.render_widget(&mut app.properties, properties_area);

    // Split right column into: details, containers, deployments, guide
    let [details_area, containers_area, deployments_area] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6), // Property details
            Constraint::Min(7),    // Containers list
            Constraint::Length(5), // Deployments
        ])
        .areas(details_area);

    let details_set = border::Set {
        top_left: line::HORIZONTAL_DOWN,
        ..Default::default()
    };
    let details_block = Block::new()
        .borders(Borders::LEFT | Borders::RIGHT | Borders::TOP)
        .border_set(details_set)
        .title("Property Details");
    f.render_widget(&details_block, details_area);
    let details_area = details_block.inner(details_area);
    f.render_widget(&PropertyDetails(app.properties.selected()), details_area);

    let containers_set = border::Set {
        top_left: line::VERTICAL_RIGHT,
        top_right: line::VERTICAL_LEFT,
        ..Default::default()
    };
    let containers_block = Block::new()
        .borders(Borders::LEFT | Borders::RIGHT | Borders::TOP)
        .border_set(containers_set)
        .title("Containers");
    f.render_widget(&containers_block, containers_area);
    let containers_area = containers_block.inner(containers_area);
    f.render_widget(
        &mut ContainerList::new(app.properties.selected().cloned()),
        containers_area,
    );

    {
        // Deployments section (mockup)
        use rand::{Rng, rng};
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

        let deployments_set = border::Set {
            top_left: line::VERTICAL_RIGHT,
            top_right: line::VERTICAL_LEFT,
            bottom_left: line::HORIZONTAL_UP,
            ..Default::default()
        };
        let deployments_block = Block::bordered()
            .border_set(deployments_set)
            .title("Deployments");
        f.render_widget(&deployments_block, deployments_area);
        let deployments_area = deployments_block.inner(deployments_area);

        let deployments = (0..10).map(|_| gen_random_deployment()).collect_vec();
        f.render_widget(&mut Deployments::new(&deployments), deployments_area);
    }
}

fn render_footer(f: &mut Frame, app: &App, area: Rect) {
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
    if let Focus::Modal(modal) = &mut app.focus {
        modal.render(f.area(), f.buffer_mut());
        if let Some(pos) = match &**modal {
            Modal::CreateProperty(cp) => cp.get_cursor_pos(&f.area()),
            Modal::EditProperty(ep) => ep.get_cursor_pos(&f.area()),
            _ => None,
        } {
            f.set_cursor_position(pos);
        }
    }
}

#[allow(dead_code)]
fn render_container_status_modal(f: &mut Frame, _app: &App) {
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

    // f.render_widget(
    //     Paragraph::new(app.container_status_output.as_str())
    //         .style(Style::default().yellow())
    //         .wrap(Wrap { trim: false }),
    //     Rect {
    //         x: area.x + 2,
    //         y: area.y + 2,
    //         width: area.width - 4,
    //         height: area.height - 4,
    //     },
    // );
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
