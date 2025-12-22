use std::collections::BTreeMap;

use crossterm::event::{Event, KeyCode};
use futures::future::join_all;
use ratatui::prelude::*;
use ratatui::text::{Line, Span, ToSpan as _};
use ratatui::widgets::{Paragraph, Row, StatefulWidget, Table, TableState, Widget, Wrap};
use tokio::join;
use tracing::trace;

use crate::state::Focus;
use crate::ui::clickable::{Clickable, ClickableItem, ClickableStateAccess};
use vestacp_tui_lib::models::snapshot::InstanceSnapshot;
use vestacp_tui_lib::models::status::InstanceStatus;
use vestacp_tui_lib::models::{Instance, Property};

#[derive(Debug, Default, Clone)]
pub struct InstanceTable {
    pub property: Option<Property>,
    state: TableState,
    // Clickable areas tracking
    pub panel_area: Rect,
    pub clickable_items: Vec<ClickableItem<String>>, // Store instance names
    // Cache for instance statuses to avoid async calls in render
    pub instance_status: BTreeMap<String, InstanceStatusCache>,
}

type InstanceStatusCache = (
    Result<InstanceStatus, String>,
    Result<Vec<InstanceSnapshot>, String>,
);

#[allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
impl InstanceTable {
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
            state: TableState::default(),
            panel_area: Rect::default(),
            clickable_items,
            instance_status: BTreeMap::new(),
        }
    }

    pub fn with_first_selected(mut self) -> Self {
        if let Some(prop) = &self.property
            && !prop.instances.is_empty()
        {
            self.state.select(Some(0));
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
            self.state.select(Some(0));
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

    /// Handle keyboard events for the instance table.
    ///
    /// Returns `true` if the selection changed, `false` otherwise.
    pub fn handle_event(&mut self, event: &Event) -> bool {
        if let Event::Key(key) = event {
            // Use instance_status length since that's what's displayed
            let instance_count = self.instance_status.len();
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(row)) if row > 0 => {
                    self.state.select(Some(row - 1));
                    return true;
                }
                (KeyCode::Down, Some(row)) if row < instance_count.saturating_sub(1) => {
                    self.state.select(Some(row + 1));
                    return true;
                }
                _ => {}
            }
        }
        false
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
        self.clickable_items = self
            .instance_status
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

    /// Format bytes as human-readable size (B, KB, MB, GB)
    fn format_bytes(bytes: u64) -> String {
        const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
        let mut size = bytes as f64;
        let mut unit_idx = 0;

        while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
            size /= 1024.0;
            unit_idx += 1;
        }

        format!("{:.1}{}", size, UNITS[unit_idx])
    }

    /// Create a visual percentage bar (e.g., "█████░░░░░ 50%")
    fn percentage_bar(used: u64, total: u64, width: usize) -> String {
        if total == 0 {
            return format!("{:width$} 0%", "", width = width);
        }

        let percentage = (used as f64 / total as f64) * 100.0;
        let filled = ((percentage / 100.0) * width as f64) as usize;
        let empty = width.saturating_sub(filled);

        format!(
            "{}{} {:.0}%",
            "█".repeat(filled),
            "░".repeat(empty),
            percentage
        )
    }

    /// Get network RX/TX bytes from the first non-loopback interface
    fn get_network_traffic(&self, instance_name: &str) -> (u64, u64) {
        self.instance_status
            .get(instance_name)
            .and_then(|(status, _)| {
                status.as_ref().ok().and_then(|info| {
                    info.network.as_ref().and_then(|networks| {
                        networks
                            .iter()
                            .find(|(name, _)| *name != "lo")
                            .map(|(_, iface)| {
                                (iface.counters.bytes_received, iface.counters.bytes_sent)
                            })
                    })
                })
            })
            .unwrap_or((0, 0))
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

impl Clickable for InstanceTable {
    fn area(&self) -> Rect {
        self.panel_area
    }

    fn handle_mouse_click(&mut self, state: &mut ClickableStateAccess, pos: Position) {
        if self.area().contains(pos) {
            let row_offset = (pos.y as usize).saturating_sub(self.area().y as usize);
            let clicked_index = row_offset.min(self.clickable_items.len()).checked_sub(1);
            self.state.select(clicked_index);
            *state.focus = Focus::Instances;
        }
    }
}

#[allow(clippy::from_iter_instead_of_collect)]
impl Widget for &mut InstanceTable {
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

        // tracing::trace!(?self.instance_status, "Rendering instance list");

        if self.instance_status.is_empty() {
            Paragraph::new("No instances found on property.")
                .dim()
                .wrap(Wrap { trim: true })
                .render(area, buf);
        } else {
            // Define table headers
            let headers = vec![
                "Name", "Status", "IP", "CPU", "RAM %", "RAM", "Disk %", "Disk", "RX", "TX",
                "Snaps",
            ];
            let header_row = Row::new(headers).style(Style::default().bold().underlined());

            // Build table rows
            let rows =
                self.instance_status
                    .iter()
                    .map(|(instance_name, (status, _))| match status {
                        Err(e) => Row::new(vec![format!("{instance_name}: {e}")]).red(),
                        Ok(info) => {
                            let status_text = match info.status.as_str() {
                                "Running" => Span::raw("Running").green(),
                                "Stopped" => Span::raw("Stopped").red(),
                                other => Span::raw(other).yellow(),
                            };

                            let ipv4 = if let Some(network) = &info.network {
                                network
                                    .iter()
                                    .flat_map(|(_name, iface)| &iface.addresses)
                                    .find(|addr| {
                                        addr.family == "inet" && addr.address != "127.0.0.1"
                                    })
                                    .map(|addr| addr.address.as_str())
                            } else {
                                None
                            };

                            let cpu_seconds = info.cpu.usage as f64 / 1_000_000_000.0;
                            let mem_percent =
                                (info.memory.usage as f64 / info.memory.total as f64) * 100.0;
                            let mem_mb = info.memory.usage / 1024 / 1024;
                            let disk_root = info.disk.get("root");
                            let (disk_percent, disk_gb) = disk_root.map_or((0.0, 0), |d| {
                                let pct = (d.usage as f64 / d.total as f64) * 100.0;
                                let gb = d.usage / 1024 / 1024 / 1024;
                                (pct, gb)
                            });

                            let (rx_bytes, tx_bytes) = self.get_network_traffic(instance_name);
                            let rx_fmt = InstanceTable::format_bytes(rx_bytes);
                            let tx_fmt = InstanceTable::format_bytes(tx_bytes);

                            let snapshot_count = self
                                .instance_status
                                .get(instance_name)
                                .and_then(|(_, snaps)| snaps.as_ref().ok())
                                .map_or_else(|| "?".to_string(), |s| s.len().to_string());

                            Row::new(vec![
                                instance_name.clone(),
                                format!("{}", status_text),
                                ipv4.unwrap_or("N/A").to_string(),
                                format!("{cpu_seconds:.2}s"),
                                format!("{mem_percent:.0}%"),
                                format!("{mem_mb}MB"),
                                format!("{disk_percent:.0}%"),
                                format!("{disk_gb}GB"),
                                rx_fmt,
                                tx_fmt,
                                snapshot_count,
                            ])
                        }
                    });

            StatefulWidget::render(
                Table::new(
                    rows,
                    [
                        Constraint::Length(12),
                        Constraint::Length(10),
                        Constraint::Length(12),
                        Constraint::Length(8),
                        Constraint::Length(7),
                        Constraint::Length(8),
                        Constraint::Length(7),
                        Constraint::Length(8),
                        Constraint::Length(8),
                        Constraint::Length(8),
                        Constraint::Length(6),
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
