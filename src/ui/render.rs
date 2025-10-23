use crossterm::event::KeyCode;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders};

use crate::state::{Focus, State};
use crate::ui::widgets::modal::{Modal as _, SmallScreen};
use crate::ui::widgets::{Menu, PropertyDetails};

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

fn render_header(f: &mut Frame, state: &mut State, area: Rect) {
    // Place the logo on the left in its own box, and the menu to the right
    // spanning the rest of the width

    let menu = match &state.focus {
        Focus::Instances => Menu {
            title: "Instance Menu",
            content: &[
                (&[KeyCode::Tab], "Back to Properties"),
                (&[KeyCode::Char('b')], "Create Snapshot"),
                (&[KeyCode::Char('S')], "Manage Schedules"),
                (&[KeyCode::Char('R')], "Restore Snapshot"),
                (&[KeyCode::Char('U')], "Toggle Auto-Update"),
                (&[KeyCode::Char('q')], "Quit"),
            ],
        },
        _ => Menu {
            title: "Menu",
            content: &[
                (&[KeyCode::Char('h')], "Help"),
                (&[KeyCode::Char('a')], "Add Property"),
                (&[KeyCode::Char('d')], "Delete Property"),
                (&[KeyCode::Char('e')], "Edit Property"),
                (&[KeyCode::Enter], "Focus Instances"),
                (&[KeyCode::Char('b')], "Create Snapshot"),
                (&[KeyCode::Char('U')], "Toggle Auto-Update"),
                (&[KeyCode::Char('q')], "Quit"),
            ],
        },
    };

    let [logo_area, menu_area] = Layout::horizontal([
        Constraint::Length(20), // Logo box width
        Constraint::Fill(1),    // Menu takes the rest
    ])
    .areas(area);

    f.render_widget(&mut state.logo, logo_area);
    f.render_widget(&menu, menu_area);
}

fn render_content(f: &mut Frame, state: &mut State, area: Rect) {
    use ratatui::symbols::{border, line};

    // Main content (properties/containers/details)
    let [properties_area, details_area] = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .areas(area);

    // Calculate inner area first to check scroll indicators
    let temp_block = Block::new()
        .borders(Borders::BOTTOM | Borders::LEFT | Borders::TOP);
    let properties_inner_area = temp_block.inner(properties_area);

    // Render block with title
    let properties_block = Block::new()
        .borders(Borders::BOTTOM | Borders::LEFT | Borders::TOP)
        .title("Properties");
    f.render_widget(&properties_block, properties_area);

    // Add scroll indicators to border corners
    let buf = f.buffer_mut();
    if state.properties.can_scroll_up(properties_inner_area.height) {
        // Place ^ at top-right corner of the border
        if let Some(cell) = buf.cell_mut((properties_area.right().saturating_sub(1), properties_area.top())) {
            cell.set_symbol("^");
        }
    }
    if state.properties.can_scroll_down(properties_inner_area.height) {
        // Place v at bottom-right corner of the border
        if let Some(cell) = buf.cell_mut((properties_area.right().saturating_sub(1), properties_area.bottom().saturating_sub(1))) {
            cell.set_symbol("v");
        }
    }

    f.render_widget(&mut state.properties, properties_inner_area);

    // Split right column into: details, containers, deployments, guide
    let [details_area, instances_area] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6), // Property details
            Constraint::Min(7),    // Containers list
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

    let instances_set = border::Set {
        top_left: line::VERTICAL_RIGHT,
        top_right: line::VERTICAL_LEFT,
        bottom_left: line::HORIZONTAL_UP,
        bottom_right: line::BOTTOM_RIGHT,
        ..Default::default()
    };
    
    // Calculate inner area first to check scroll indicators
    let temp_block = Block::bordered().border_set(instances_set);
    let instances_inner_area = temp_block.inner(instances_area);
    
    // Render block with title
    let instances_block = Block::bordered()
        .border_set(instances_set)
        .title("Instances");
    f.render_widget(&instances_block, instances_area);
    
    // Add scroll indicators to border corners
    let buf = f.buffer_mut();
    if state.instances.can_scroll_up(instances_inner_area.height) {
        // Place ^ at top-right corner of the border
        if let Some(cell) = buf.cell_mut((instances_area.right().saturating_sub(1), instances_area.top())) {
            cell.set_symbol("^");
        }
    }
    if state.instances.can_scroll_down(instances_inner_area.height) {
        // Place v at bottom-right corner of the border
        if let Some(cell) = buf.cell_mut((instances_area.right().saturating_sub(1), instances_area.bottom().saturating_sub(1))) {
            cell.set_symbol("v");
        }
    }
    
    f.render_widget(&mut state.instances, instances_inner_area);
}

fn render_footer(f: &mut Frame, state: &State, area: Rect) {
    let guide = Menu {
        title: "Guide",
        content: &[
            (&[KeyCode::Up, KeyCode::Down], "Navigate"),
            (&[KeyCode::Enter], "Select Property"),
        ],
    };
    f.render_widget(&guide, area);
}
