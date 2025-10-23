use std::collections::BTreeMap;

use crossterm::event::{Event, KeyCode};
use futures::future::join_all;
use itertools::Itertools;
use ratatui::prelude::*;
use ratatui::text::{Line, Span, ToSpan as _};
use ratatui::widgets::{
    HighlightSpacing, List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap,
};
use tokio::join;
use tracing::trace;

use crate::models::snapshot::InstanceSnapshot;
use crate::models::status::InstanceStatus;
use crate::models::{Instance, Property};
use crate::state::Focus;
use crate::ui::clickable::{Clickable, ClickableItem, ClickableStateAccess};

#[derive(Debug, Default, Clone)]
pub struct InstanceList {
    pub property: Option<Property>,
    state: ListState,
    // Clickable areas tracking
    pub panel_area: Rect,
    pub clickable_items: Vec<ClickableItem<String>>, // Store instance names
    // Cache for instance statuses to avoid async calls in render
    pub instance_status: BTreeMap<
        String,
        (
            Result<InstanceStatus, String>,
            Result<Vec<InstanceSnapshot>, String>,
        ),
    >,
}

impl InstanceList {
    pub fn new(property: Option<Property>) -> Self {
        let clickable_items = property
            .iter()
            .flat_map(|property| property.instances.iter().map(|i| i.name.clone()))
            .map(|name| ClickableItem {
                item: name,
                area: Rect::default(),
            })
            .collect();
        Self {
            property,
            state: ListState::default(),
            panel_area: Rect::default(),
            clickable_items,
            instance_status: BTreeMap::new(),
        }
    }

    pub fn with_first_selected(mut self) -> Self {
        if let Some(prop) = &self.property
            && !prop.instances.is_empty()
        {
            self.state.select_first();
        }
        self
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.state.selected()
    }

    /// Select the first instance if none is currently selected and instances exist
    pub fn select_first_if_none(&mut self) {
        if self.state.selected().is_none()
            && let Some(property) = &self.property
            && !property.instances.is_empty()
        {
            self.state.select_first();
            trace!("Auto-selected first instance on focus");
        }
    }

    pub fn selected_instance(&self) -> Option<&Instance> {
        let (Some(property), Some(index)) = (&self.property, self.state.selected()) else {
            return None;
        };

        // Get the instance name from the instance_status BTreeMap at the selected index
        // since that's what's being displayed (in sorted order)
        let instance_name = self.instance_status.keys().nth(index)?;
        
        // Find the actual Instance object by name from the property
        let instance = property.instances.iter().find(|i| &i.name == instance_name);
        
        trace!(
            ?index,
            instance_name = %instance_name,
            ?instance,
            property_name = %property.name,
            "Instance selection from sorted display"
        );
        instance
    }

    pub fn handle_event(&mut self, event: &Event) {
        if let Event::Key(key) = event {
            // Use instance_status length since that's what's displayed
            let instance_count = self.instance_status.len();
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(_)) => self.state.select_previous(),
                (KeyCode::Down, Some(current)) if current < instance_count.saturating_sub(1) => {
                    self.state.select_next();
                }
                _ => {}
            }
        }
    }

    /// Returns whether the selected container has snapshots available for restore
    pub async fn can_restore(&self) -> bool {
        let Some(instance) = self.selected_instance() else {
            return false;
        };

        InstanceSnapshot::list_snapshots(&instance.name)
            .await
            .map(|snapshots| !snapshots.is_empty())
            .unwrap_or(false)
    }

    /// Select a container by index (for mouse clicks)
    pub fn select(&mut self, index: usize) {
        if index < self.clickable_items.len() {
            self.state.select(Some(index));
        }
    }

    /// Update clickable areas for all items based on the current layout
    pub fn update_areas(&mut self, area: Rect) {
        self.panel_area = area;

        #[allow(clippy::cast_possible_truncation)]
        for (idx, clickable) in self.clickable_items.iter_mut().enumerate() {
            clickable.area = Rect {
                x: area.x,
                y: area.y + idx as u16,
                width: area.width,
                height: 1,
            };
        }
    }

    pub async fn update(&mut self) {
        let futures = self.clickable_items.iter().map(|item| async move {
            join!(
                InstanceStatus::get(&item.item),
                InstanceSnapshot::list_snapshots(&item.item),
            )
        });
        // Execute all futures concurrently
        let results = join_all(futures).await;
        tracing::trace!(?results, "Fetched instance statuses");
        // Update the status cache
        for (item, (status, snapshot)) in self.clickable_items.iter().zip(results) {
            let status = status.map_err(|e| e.to_string());
            let snapshot = snapshot.map_err(|e| e.to_string());
            self.instance_status
                .insert(item.item.clone(), (status, snapshot));
        }
        
        // Update clickable_items to match BTreeMap order (alphabetically sorted)
        // This ensures consistency between what's displayed and what's selected
        self.clickable_items = self.instance_status
            .keys()
            .map(|name| ClickableItem {
                item: name.clone(),
                area: Rect::default(),
            })
            .collect();
    }

    /// Check if there are items above the currently visible area
    pub fn can_scroll_up(&self, _visible_height: u16) -> bool {
        let offset = self.state.offset();
        offset > 0
    }

    /// Check if there are items below the currently visible area
    pub fn can_scroll_down(&self, visible_height: u16) -> bool {
        let offset = self.state.offset();
        let total_items = self.instance_status.len();
        let visible_items = visible_height as usize;

        // Can scroll down if there are items beyond the visible area
        offset + visible_items < total_items
    }

    // Precision is not needed since we are only human-friendly values.
    #[allow(clippy::cast_precision_loss)]
    fn display_parts<'a>(
        &self,
        instance_name: &str,
        info: &'a InstanceStatus,
    ) -> impl Iterator<Item = Span<'a>> {
        let first_ipv4 = if let Some(network) = &info.network {
            network
                .iter()
                .flat_map(|(_name, iface)| &iface.addresses)
                .find(|addr| addr.family == "inet" && addr.address != "127.0.0.1")
                .map(|addr| &addr.address)
        } else {
            None
        };

        let mut status = Span::raw(format!("[{}]", info.status));
        if info.status == "Running" {
            status = status.green();
        } else if info.status == "Stopped" {
            status = status.red();
        } else {
            status = status.yellow();
        }

        let ipv4 = match first_ipv4 {
            Some(ip) => Span::raw(ip),
            None => "no ipv4 addr found".to_span().dim(),
        };

        let cpu = Span::raw(format!("{:.2}s", info.cpu.usage as f64 / 1_000_000_000.0));
        let ram = Span::raw(format!(
            "{:.1}MB",
            info.memory.usage as f64 / 1024.0 / 1024.0
        ));

        let root = info.disk.get("root");

        let disk = if let Some(root) = root {
            Span::raw(format!(
                "{:.2}GB",
                root.usage as f64 / 1024.0 / 1024.0 / 1024.0
            ))
        } else {
            "no 'root' disk found".to_span().dim()
        };

        // Add snapshot and restore status indicators
        let status_indicator = self.instance_status.get(instance_name).map_or_else(
            || "".to_span(),
            |(_status, snapshot)| match snapshot {
                Err(e) => Span::raw(format!(" [Snapshot error: {e}]")).red(),
                Ok(snapshots) if snapshots.is_empty() => " [NO SNAPSHOT]".to_span().dim(),
                Ok(_) => " [BACKED UP]".to_span().green(),
            },
        );

        [status, ipv4, cpu, ram, disk, status_indicator].into_iter()
    }
}

impl Clickable for InstanceList {
    fn area(&self) -> Rect {
        self.panel_area
    }

    fn handle_mouse_click(&mut self, state: &mut ClickableStateAccess, pos: Position) {
        if self.area().contains(pos) {
            let clicked_index = (pos.y as usize)
                .checked_sub(self.area().y as usize)
                .filter(|&index| index < self.clickable_items.len());
            self.state.select(clicked_index);
            *state.focus = Focus::Instances;
        }
    }
}

#[allow(clippy::from_iter_instead_of_collect)]
impl Widget for &mut InstanceList {
    // Precision loss occurs when converting from u64 to f64 due to f64's mantissa only being 52 wide.
    // This is acceptable since we are only showing rough estimates, and precision is not paramount.
    #[allow(clippy::cast_precision_loss)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // Update clickable areas
        self.update_areas(area);

        let Some(_property) = &self.property else {
            Line::from("Select a property to view its instances.")
                .dim()
                .render(area, buf);
            return;
        };

        tracing::trace!(?self.instance_status, "Rendering instance list");

        if self.instance_status.is_empty() {
            Paragraph::new("No instances found on property.")
                .dim()
                .wrap(Wrap { trim: true })
                .render(area, buf);
        } else {
            let list_items =
                self.instance_status
                    .iter()
                    .map(|(instance_name, (status, _snapshot))| {
                        ListItem::new(match status {
                            Err(e) => Line::raw(format!("{instance_name}: {e}")).red(),
                            Ok(info) => Line::from_iter(Itertools::intersperse(
                                std::iter::once(Span::raw(instance_name).bold()).chain(
                                    InstanceList::display_parts(self, instance_name.as_str(), info),
                                ),
                                " ".to_span(),
                            )),
                        })
                    });

            StatefulWidget::render(
                List::new(list_items)
                    .highlight_symbol(">")
                    .highlight_spacing(HighlightSpacing::Always)
                    .highlight_style(Style::default().black().on_yellow().bold()),
                area,
                buf,
                &mut self.state,
            );
        }
    }
}
