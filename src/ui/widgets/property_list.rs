use std::collections::BTreeMap;
use std::ops::Deref;

use crossterm::event::{Event, KeyCode};
use futures::future::join_all;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Paragraph, Row, StatefulWidget, Table, TableState, Wrap};

use crate::models::Property;
use crate::models::status::InstanceStatus;
use crate::state::Focus;
use crate::ui::clickable::{Clickable, ClickableItem, ClickableStateAccess};

#[derive(Debug, Default, Clone)]
pub struct PropertyList {
    pub list: Vec<ClickableItem<Property>>,
    state: TableState,
    // Clickable areas tracking
    pub panel_area: Rect,
    // Cache for instance statuses to show instance count with status breakdown
    pub property_status: BTreeMap<String, PropertyStatusCache>,
}

type PropertyStatusCache = (usize, usize); // (running_count, stopped_count)

impl Deref for PropertyList {
    type Target = Vec<ClickableItem<Property>>;

    fn deref(&self) -> &Self::Target {
        &self.list
    }
}

impl PropertyList {
    pub fn new(properties: impl IntoIterator<Item = Property>) -> Self {
        let mut state = TableState::default();
        let list: Vec<ClickableItem<Property>> = properties
            .into_iter()
            .map(|prop| ClickableItem::new(prop, Rect::default()))
            .collect();
        if !list.is_empty() {
            state.select(Some(0));
        }
        Self {
            list,
            state,
            panel_area: Rect::default(),
            property_status: BTreeMap::new(),
        }
    }

    pub fn push(&mut self, property: Property) {
        self.list
            .push(ClickableItem::new(property, Rect::default()));
    }

    pub fn remove_selected(&mut self) {
        if let Some(index) = self.state.selected() {
            self.list.remove(index);
            // Move selection up if not at the first item, otherwise keep at 0 if list is not empty
            let new_selection = if index > 0 {
                Some(index - 1)
            } else if !self.list.is_empty() {
                Some(0)
            } else {
                None
            };
            self.state.select(new_selection);
        }
    }

    pub fn selected(&self) -> Option<&Property> {
        let index = self.state.selected()?;
        self.list.get(index).map(|item| &**item)
    }

    pub fn selected_mut(&mut self) -> Option<&mut Property> {
        let index = self.state.selected()?;
        self.list.get_mut(index).map(|item| &mut **item)
    }

    pub fn get(&self, index: usize) -> Option<&Property> {
        self.list.get(index).map(|item| &**item)
    }

    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) {
        if let Event::Key(key) = event {
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(row)) if row > 0 => {
                    self.state.select(Some(row - 1));
                }
                (KeyCode::Down, Some(row)) if row < self.list.len().saturating_sub(1) => {
                    self.state.select(Some(row + 1));
                }
                _ => {}
            }
        }
    }

    /// Update clickable areas for all items based on the current layout
    pub fn update_areas(&mut self, area: Rect) {
        self.panel_area = area;
        let offset = self.state.offset();

        #[allow(clippy::cast_possible_truncation)]
        for (idx, item) in self.list.iter_mut().enumerate() {
            // Calculate position relative to the visible area, accounting for scroll offset
            let visible_idx = idx.saturating_sub(offset);
            let item_y = area.y.saturating_add(visible_idx as u16);

            // Only set area if the item is within the visible bounds
            let item_area = if item_y < area.y + area.height {
                Rect::new(
                    area.x, item_y, area.width, 1, // height of one list item
                )
            } else {
                // Item is outside visible area
                Rect::default()
            };
            item.set_area(item_area);
        }
    }

    pub fn properties(&self) -> impl Iterator<Item = &Property> {
        self.list.iter().map(|item| &item.item)
    }

    /// Update instance status cache for all properties
    pub async fn update(&mut self) {
        // For each property, fetch statuses of all instances and count running/stopped
        let futures = self.list.iter().map(|item| {
            let property = &item.item;
            let instances = property.instances.clone();
            async move {
                let property_name = property.name.clone();
                let status_futures = instances
                    .iter()
                    .map(|instance| InstanceStatus::get(&instance.name));
                let results = join_all(status_futures).await;

                let mut running = 0;
                let mut stopped = 0;
                for result in results {
                    if let Ok(status) = result {
                        match status.status.as_str() {
                            "Running" => running += 1,
                            "Stopped" => stopped += 1,
                            _ => {}
                        }
                    }
                }
                (property_name, (running, stopped))
            }
        });

        let results = join_all(futures).await;
        for (property_name, status) in results {
            self.property_status.insert(property_name, status);
        }
    }

    /// Reload the property list with new properties while preserving selection.
    ///
    /// Attempts to maintain the currently selected property by matching domain.
    /// If the previously selected property no longer exists, selects the first property.
    pub fn reload(&mut self, properties: impl IntoIterator<Item = Property>) {
        // Replace the list with new properties
        self.list = properties
            .into_iter()
            .map(|prop| ClickableItem::new(prop, Rect::default()))
            .collect();

        // Reset the state to ensure it's aware of the new list size
        // This is crucial for navigation to work correctly with the new list

        let new_selection = self.selected().and_then(|p| {
            let name = &p.name;
            // Try to find the same property by name
            self.list.iter().position(|item| item.item.name == *name)
        });

        // Always reset and reselect to ensure TableState internal state is correct
        if let Some(index) = new_selection
            && !self.list.is_empty()
        {
            self.state = TableState::default().with_selected(Some(index));
        } else if !self.list.is_empty() {
            // No previous selection or not found, select first
            self.state = TableState::default().with_selected(Some(0));
        } else {
            self.state = TableState::default();
        }
    }

    /// Check if there are items above the currently visible area
    pub fn can_scroll_up(&self, _visible_height: u16) -> bool {
        self.state.offset() > 0
    }

    /// Check if there are items below the currently visible area
    pub fn can_scroll_down(&self, visible_height: u16) -> bool {
        self.state.offset() + (visible_height as usize) < self.list.len()
    }
}

impl Clickable for PropertyList {
    fn area(&self) -> Rect {
        self.panel_area
    }

    fn handle_mouse_click(&mut self, state_access: &mut ClickableStateAccess, pos: Position) {
        if self.area().contains(pos) {
            let clicked_index = (pos.y as usize)
                .checked_sub(self.area().y as usize)
                .filter(|&index| index < self.list.len());
            self.state.select(clicked_index);
            *state_access.focus = Focus::Properties;
        }
    }
}

impl Widget for &mut PropertyList {
    #[allow(clippy::from_iter_instead_of_collect)]
    #[allow(clippy::cast_possible_truncation)]
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Update clickable areas
        self.update_areas(area);

        if self.list.is_empty() {
            self.state.select(None);
            Paragraph::new(
                "No properties found. Press 'a' to add properties or 'q/Esc' to exit."
                    .to_span()
                    .dim(),
            )
            .wrap(Wrap { trim: true })
            .render(area, buf);
        } else {
            // Define table headers
            let headers = vec!["Name", "Domain", "Template", "Instances", "Aliases"];
            let header_row = Row::new(headers).style(Style::default().bold().underlined());

            // Build table rows
            let rows = self.list.iter().map(|item| {
                let property = &item.item;

                // Get instance count with status breakdown
                let instances_text =
                    if let Some((running, stopped)) = self.property_status.get(&property.name) {
                        let total = running + stopped;
                        if total == 0 {
                            "0".to_string()
                        } else if *stopped == 0 {
                            format!("{total}↑")
                        } else if *running == 0 {
                            format!("{total}↓")
                        } else {
                            format!("{running}↑ {stopped}↓")
                        }
                    } else {
                        property.instances.len().to_string()
                    };

                // Format aliases with truncation
                let aliases_text = if property.aliases.is_empty() {
                    "-".to_string()
                } else {
                    let max_display = 2;
                    let aliases_vec: Vec<_> = property.aliases.iter().collect();
                    if aliases_vec.len() <= max_display {
                        aliases_vec
                            .iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    } else {
                        let shown: Vec<_> = aliases_vec.iter().take(max_display).collect();
                        let remaining = aliases_vec.len() - max_display;
                        format!(
                            "{} (+{} more)",
                            shown
                                .iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join(", "),
                            remaining
                        )
                    }
                };

                Row::new(vec![
                    property.name.clone(),
                    property.domain.clone(),
                    property.template.read().unwrap().name.clone(),
                    instances_text,
                    aliases_text,
                ])
            });

            StatefulWidget::render(
                Table::new(
                    rows,
                    [
                        Constraint::Length(15), // Name
                        Constraint::Length(20), // Domain
                        Constraint::Length(12), // Template
                        Constraint::Length(10), // Instances
                        Constraint::Fill(1),    // Aliases (remaining space)
                    ],
                )
                .header(header_row)
                .row_highlight_style(Style::default().black().on_yellow().bold())
                .highlight_symbol("> "),
                area,
                buf,
                &mut self.state,
            );
        }
    }
}
