use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};

use crate::state::{Focus, State};
use crate::ui::widgets::modal::{Modal as _, SmallScreen};
use crate::ui::widgets::{MenuItem, PaginatedMenu, PropertyDetails};

/// Helper to create a `KeyEvent` with no modifiers
const fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// Helper to create a `KeyEvent` with Shift modifier
const fn shift_key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

/// Keys for navigation (up/down arrows)
static NAVIGATE_KEYS: &[KeyEvent] = &[key(KeyCode::Up), key(KeyCode::Down)];

/// Keys for scrolling details panel (left/right arrows)
static SCROLL_KEYS: &[KeyEvent] = &[
    key(KeyCode::Left),
    key(KeyCode::Right),
];

/// Menu actions for instances view
static INSTANCES_ACTIONS_MENU: &[MenuItem] = &[
    MenuItem::Single(key(KeyCode::Tab), "Back"),
    MenuItem::Multiple(NAVIGATE_KEYS, "Navigate"),
    MenuItem::Multiple(SCROLL_KEYS, "Scroll"),
    MenuItem::Single(key(KeyCode::Char('b')), "Snapshot"),
    MenuItem::Single(shift_key(KeyCode::Char('s')), "Schedules"),
    MenuItem::Single(shift_key(KeyCode::Char('r')), "Restore"),
    MenuItem::Single(shift_key(KeyCode::Char('u')), "Auto-Update"),
    MenuItem::Single(key(KeyCode::Char('q')), "Quit"),
];

/// Menu actions for instances view (legacy format for compatibility)
static INSTANCES_ACTIONS: &[(KeyEvent, &str)] = &[
    (key(KeyCode::Tab), "Back"),
    (key(KeyCode::Up), "Navigate"),
    (key(KeyCode::Char('b')), "Snapshot"),
    (shift_key(KeyCode::Char('s')), "Schedules"),
    (shift_key(KeyCode::Char('r')), "Restore"),
    (shift_key(KeyCode::Char('u')), "Auto-Update"),
    (key(KeyCode::Char('q')), "Quit"),
];

/// Menu actions for modal view
static MODAL_ACTIONS: &[(KeyEvent, &str)] = &[
    (key(KeyCode::Esc), "Close"),
    (key(KeyCode::Enter), "Confirm"),
];

/// Menu actions for properties view
static PROPERTIES_ACTIONS_MENU: &[MenuItem] = &[
    MenuItem::Multiple(NAVIGATE_KEYS, "Navigate"),
    MenuItem::Single(key(KeyCode::Char('h')), "Help"),
    MenuItem::Single(key(KeyCode::Char('a')), "Add"),
    MenuItem::Single(key(KeyCode::Char('d')), "Delete"),
    MenuItem::Single(key(KeyCode::Char('e')), "Edit"),
    MenuItem::Single(key(KeyCode::Enter), "Select"),
    MenuItem::Single(key(KeyCode::Char('b')), "Snapshot"),
    MenuItem::Single(shift_key(KeyCode::Char('u')), "Auto-Update"),
    MenuItem::Single(key(KeyCode::Char('q')), "Quit"),
];

/// Menu actions for properties view (legacy format for compatibility)
static PROPERTIES_ACTIONS: &[(KeyEvent, &str)] = &[
    (key(KeyCode::Up), "Navigate"),
    (key(KeyCode::Char('h')), "Help"),
    (key(KeyCode::Char('a')), "Add"),
    (key(KeyCode::Char('d')), "Delete"),
    (key(KeyCode::Char('e')), "Edit"),
    (key(KeyCode::Enter), "Select"),
    (key(KeyCode::Char('b')), "Snapshot"),
    (shift_key(KeyCode::Char('u')), "Auto-Update"),
    (key(KeyCode::Char('q')), "Quit"),
];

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
    let [header_area, content_area] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(f.area());

    render_header(f, state, header_area);
    render_content(f, state, content_area);
}

fn render_header(f: &mut Frame, state: &mut State, area: Rect) {
    // Place the throbber, logo, and menu in the header
    // Throbber (2 chars) | Logo (18 chars) | Menu (rest)

    // Define context-aware actions based on current focus
    // For Instances view, use the new MenuItem-based menu with multiple keys
    let menu = match &state.focus {
        Focus::Instances => {
            state
                .menu
                .get_or_insert_with(|| PaginatedMenu::from_items(INSTANCES_ACTIONS_MENU, "Actions"));
            let menu = state.menu.as_mut().unwrap();
            menu.content_items = Some(INSTANCES_ACTIONS_MENU);
            menu.content = &[];
            menu.title = "Actions";
            menu
        }
        Focus::Modal(_) => {
            state
                .menu
                .get_or_insert_with(|| PaginatedMenu::new(MODAL_ACTIONS, "Actions"));
            let menu = state.menu.as_mut().unwrap();
            menu.content = MODAL_ACTIONS;
            menu.content_items = None;
            menu.title = "Actions";
            menu
        }
        Focus::Properties => {
            state
                .menu
                .get_or_insert_with(|| PaginatedMenu::from_items(PROPERTIES_ACTIONS_MENU, "Actions"));
            let menu = state.menu.as_mut().unwrap();
            menu.content_items = Some(PROPERTIES_ACTIONS_MENU);
            menu.content = &[];
            menu.title = "Actions";
            menu
        }
    };

    let [throbber_area, logo_area, menu_area] = Layout::horizontal([
        Constraint::Length(2),  // Throbber width
        Constraint::Length(18), // Logo box width (reduced from 20)
        Constraint::Fill(1),    // Menu takes the rest
    ])
    .areas(area);

    f.render_widget(&mut state.throbber, throbber_area);
    f.render_widget(&mut state.logo, logo_area);
    f.render_widget(menu, menu_area);
}

fn render_content(f: &mut Frame, state: &mut State, area: Rect) {
    use ratatui::symbols::border;

    // Split vertically into upper section (properties + property details) and instances section
    let [upper_area, instances_row_area] = Layout::vertical([
        Constraint::Fill(1), // Properties section
        Constraint::Fill(1), // Instances section (table + details)
    ])
    .areas(area);

    // Split upper area into properties list and property details
    let [properties_area, property_details_area] =
        Layout::horizontal([Constraint::Percentage(60), Constraint::Fill(1)]).areas(upper_area);

    // Split instances row into instance list and instance details
    let [instances_list_area, instance_details_area] =
        Layout::horizontal([Constraint::Percentage(70), Constraint::Fill(1)])
            .areas(instances_row_area);

    // Render properties list with rounded borders
    let properties_block = Block::bordered()
        .border_set(border::ROUNDED)
        .title("Properties")
        .border_style(
            if matches!(state.focus, Focus::Properties) {
                Style::default().yellow()
            } else {
                Style::default()
            },
        );
    let properties_inner_area = properties_block.inner(properties_area);
    f.render_widget(&properties_block, properties_area);

    // Add scroll indicators
    let buf = f.buffer_mut();
    if state.properties.can_scroll_up(properties_inner_area.height)
        && let Some(cell) = buf.cell_mut((
            properties_area.right().saturating_sub(1),
            properties_area.top(),
        ))
    {
        cell.set_symbol("↑");
    }
    if state
        .properties
        .can_scroll_down(properties_inner_area.height)
        && let Some(cell) = buf.cell_mut((
            properties_area.right().saturating_sub(1),
            properties_area.bottom().saturating_sub(1),
        ))
    {
        cell.set_symbol("↓");
    }

    f.render_widget(&mut state.properties, properties_inner_area);

    // Render property details with rounded borders (full height of upper area)
    let property_details_block = Block::bordered()
        .border_set(border::ROUNDED)
        .border_style(Style::default().dim())
        .title("Property Details");
    f.render_widget(&property_details_block, property_details_area);
    let property_details_inner = property_details_block.inner(property_details_area);
    f.render_widget(
        &PropertyDetails(state.properties.selected()),
        property_details_inner,
    );

    // Render instances list with rounded borders
    let temp_block = Block::new()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED);
    let instances_inner_area = temp_block.inner(instances_list_area);

    let instances_block = Block::new()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED)
        .title("Instances")
        .border_style(
            if matches!(state.focus, Focus::Instances) {
                Style::default().yellow()
            } else {
                Style::default()
            },
        );
    f.render_widget(&instances_block, instances_list_area);

    // Add scroll indicators
    let buf = f.buffer_mut();
    if state.instances.can_scroll_up(instances_inner_area.height)
        && let Some(cell) = buf.cell_mut((
            instances_list_area.right().saturating_sub(1),
            instances_list_area.top(),
        ))
    {
        cell.set_symbol("↑");
    }
    if state.instances.can_scroll_down(instances_inner_area.height)
        && let Some(cell) = buf.cell_mut((
            instances_list_area.right().saturating_sub(1),
            instances_list_area.bottom().saturating_sub(1),
        ))
    {
        cell.set_symbol("↓");
    }

    f.render_widget(&mut state.instances, instances_inner_area);

    // Render instance details with rounded borders
    let instance_details_block = Block::new()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED)
        .border_style(Style::default().dim())
        .title("Instance Details");
    f.render_widget(&instance_details_block, instance_details_area);
    let instance_details_inner = instance_details_block.inner(instance_details_area);

    // Render selected instance details
    render_instance_details(f, state, instance_details_inner, instance_details_area);
}

fn render_instance_details(f: &mut Frame, state: &mut State, area: Rect, border_area: Rect) {
    // Store the area for mouse event detection
    state.instance_details_area = border_area;
    let text = match state.instances.selected_instance() {
        None => Text::raw("Select an instance to view details.").dim(),
        Some(instance) => {
            let instance_name = &instance.name;

            // Get cached status and snapshots
            let status_info = state.instances.instance_status.get(instance_name);

            let mut lines = vec![
                format!("Name: {}", instance.name),
                format!("Template: {}", instance.template.name),
            ];

            if let Some((Ok(status), Ok(snapshots))) = status_info {
                lines.push(format!("Status: {}", status.status));
                lines.push(format!("PID: {}", status.pid));
                lines.push(format!("Processes: {}", status.processes));
                lines.push(format!("Started: {}", status.started_at));

                // Memory info
                let mem_used_mb = status.memory.usage / 1024 / 1024;
                let mem_total_mb = status.memory.total / 1024 / 1024;
                lines.push(format!("Memory: {mem_used_mb} MB / {mem_total_mb} MB"));

                // CPU info - display cumulative CPU time used (in seconds)
                let cpu_time_seconds = status.cpu.usage as f64 / 1_000_000_000.0;
                lines.push(format!("CPU Time: {cpu_time_seconds:.2}s"));

                // All disk mounts
                if !status.disk.is_empty() {
                    lines.push(String::new());
                    lines.push("Disk Mounts:".to_string());
                    for (mount, disk) in &status.disk {
                        let disk_used_gb = disk.usage / 1024 / 1024 / 1024;
                        let disk_total_gb = disk.total / 1024 / 1024 / 1024;
                        let percent = (disk.usage as f64 / disk.total as f64) * 100.0;
                        lines.push(format!(
                            "  {mount}: {disk_used_gb} GB / {disk_total_gb} GB ({percent:.1}%)"
                        ));
                    }
                }

                // Network interfaces table
                if let Some(network) = &status.network {
                    let non_loopback: Vec<_> =
                        network.iter().filter(|(name, _)| *name != "lo").collect();
                    if !non_loopback.is_empty() {
                        lines.push(String::new());
                        lines.push("Network Interfaces:".to_string());
                        for (iface_name, iface) in non_loopback {
                            let ip = iface
                                .addresses
                                .iter()
                                .find(|a| a.family == "inet")
                                .map(|a| a.address.as_str())
                                .unwrap_or("N/A");
                            let state = &iface.state;
                            let rx_mb = iface.counters.bytes_received / 1024 / 1024;
                            let tx_mb = iface.counters.bytes_sent / 1024 / 1024;
                            let rx_errors = iface.counters.errors_received;
                            let tx_errors = iface.counters.errors_sent;
                            lines.push(format!("  {iface_name}: {state} | IP: {ip}"));
                            lines.push(format!(
                                "    RX: {rx_mb}MB ({rx_errors} errs) TX: {tx_mb}MB ({tx_errors} errs)"
                            ));
                        }
                    }
                }

                // Snapshots list with metadata
                if !snapshots.is_empty() {
                    lines.push(String::new());
                    lines.push(format!("Snapshots ({}):", snapshots.len()));
                    for snapshot in snapshots {
                        let size_mb = snapshot.size / 1024 / 1024;
                        lines.push(format!(
                            "  - {}: {} | {} MB",
                            snapshot.name, snapshot.created_at, size_mb
                        ));
                        if let Some(expires) = &snapshot.expires_at {
                            lines.push(format!("    Expires: {expires}"));
                        }
                    }
                }
            } else if let Some((Err(err), _)) = status_info {
                lines.push(format!("Error: {err}"));
            }

            // Schedules
            if !instance.schedules.is_empty() {
                lines.push(String::new());
                lines.push(format!("Schedules ({}):", instance.schedules.len()));
                for schedule in &instance.schedules {
                    let status = if schedule.enabled { "✓" } else { "✗" };
                    lines.push(format!(
                        "  [{status}] {}: {}",
                        schedule.name, schedule.schedule.description
                    ));
                    lines.push(format!(
                        "      Created: {}",
                        schedule.created_at.format("%Y-%m-%d %H:%M")
                    ));
                }
            }

            // Variables
            if !instance.variables.is_empty() {
                lines.push(String::new());
                lines.push("Variables:".to_string());
                for (key, value) in &instance.variables {
                    lines.push(format!("  {key}: {value}"));
                }
            }

            Text::raw(lines.join("\n"))
        }
    };

    // Calculate total lines before rendering
    let total_lines = text.lines.len() as u16;
    let visible_lines = area.height;

    f.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .scroll((state.instance_details_scroll, 0)),
        area,
    );

    // Add scroll indicators
    let buf = f.buffer_mut();
    if state.instance_details_scroll > 0
        && let Some(cell) = buf.cell_mut((
            border_area.right().saturating_sub(1),
            border_area.top(),
        ))
    {
        cell.set_symbol("↑");
    }
    if total_lines > visible_lines
        && state.instance_details_scroll + visible_lines < total_lines
        && let Some(cell) = buf.cell_mut((
            border_area.right().saturating_sub(1),
            border_area.bottom().saturating_sub(1),
        ))
    {
        cell.set_symbol("↓");
    }
}
