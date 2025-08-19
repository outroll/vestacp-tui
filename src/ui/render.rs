use itertools::Itertools as _;
use ratatui::crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders};

use crate::models::Deployment;
use crate::ui::State;
use crate::ui::state::Focus;
use crate::ui::widgets::modal::{Modal as _, SmallScreen};
use crate::ui::widgets::{ContainerList, Deployments, Logo, Menu, PropertyDetails};

impl State {
    pub(crate) fn draw(&mut self, f: &mut Frame) {
        render_main_layout(f, self);

        if let Focus::Modal(modal) = &mut self.focus {
            modal.render_modal(f);
        }

        if let Some(modal) = &mut self.error_message {
            modal.render_modal(f);
        }

        // Check terminal size and show modal if too small
        SmallScreen {}.render_modal(f);
        self.small_screen = SmallScreen::should_render(f);
    }
}

fn render_main_layout(f: &mut Frame, state: &mut State) {
    // Top menu bar and logo
    let [header_area, content_area, footer_area] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .areas(f.area());

    render_header(f, state, header_area);
    render_content(f, state, content_area);
    render_footer(f, state, footer_area);
}

fn render_header(f: &mut Frame, state: &State, area: Rect) {
    // Place the logo on the left in its own box, and the menu to the right
    // spanning the rest of the width

    let menu = if !state.properties.is_empty()
        && state
            .properties
            .selected()
            .is_some_and(|p| !p.instance_variables.is_empty())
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

fn render_content(f: &mut Frame, state: &mut State, area: Rect) {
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

    f.render_widget(&mut state.properties, properties_area);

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
    f.render_widget(&PropertyDetails(state.properties.selected()), details_area);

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
    let backup_status = state
        .properties
        .selected()
        .map(|property| &property.backup_status);
    f.render_widget(
        &mut ContainerList::new(state.properties.selected().cloned())
            .with_backup_status(backup_status.cloned()),
        containers_area,
    );

    render_deployments(f, deployments_area);
}

/// (Mockup)
fn render_deployments(f: &mut Frame<'_>, deployments_area: Rect) {
    use rand::{Rng, rng};
    use ratatui::symbols::{border, line};

    let gen_random_deployment = || {
        let mut rng = rng();
        let commit_hash: Vec<u8> = (0..20).map(|_| rng.random_range(b'0'..=b'f')).collect();
        let (year, month, day) = (
            2020 + rng.random_range(0..5),
            rng.random_range(1..=12),
            rng.random_range(1..=28),
        );
        let (hour, minute) = (rng.random_range(0..24), rng.random_range(0..60));
        let timestamp = format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}");

        Deployment {
            commit_hash,
            timestamp,
            size_bytes: u128::from(rng.random::<u16>()),
        }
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

fn render_footer(f: &mut Frame, state: &State, area: Rect) {
    let guide = Menu {
        title: "Guide",
        content: if state.properties.is_empty() {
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
