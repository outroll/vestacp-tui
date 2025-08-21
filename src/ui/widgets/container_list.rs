use itertools::Itertools;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::prelude::*;
use ratatui::text::{Line, Span, ToLine as _, ToSpan as _};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap};

use crate::models::Property;
use crate::models::snapshot::{RestoreStatus, SnapshotStatus};
use crate::models::status::InstanceStatus;

#[derive(Debug, Default, Clone)]
pub struct ContainerList {
    property: Option<Property>,
    pub state: ListState,
}

impl ContainerList {
    pub fn new(property: Option<Property>) -> Self {
        Self {
            property,
            state: ListState::default(),
        }
    }

    pub fn with_first_selected(mut self) -> Self {
        if let Some(prop) = &self.property
            && !prop.instance_variables.is_empty()
        {
            self.state.select_first();
        }
        self
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.state.selected()
    }

    pub fn selected_container_name(&self) -> Option<String> {
        if let (Some(property), Some(index)) = (&self.property, self.state.selected()) {
            let names = property.get_instance_names();
            let container_name = names.get(index);
            tracing::debug!(
                ?index, 
                ?container_name, 
                property_name = %property.name,
                "Container selection"
            );
            container_name.cloned()
        } else {
            None
        }
    }

    /// Updates the property reference with fresh data
    pub fn update_property(&mut self, property: Option<Property>) {
        self.property = property;
    }

    pub fn handle_event(&mut self, event: &Event) {
        if let Event::Key(key) = event
            && let Some(ref property) = self.property
        {
            let container_count = property.instance_variables.len();
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(_)) => self.state.select_previous(),
                (KeyCode::Down, Some(current)) if current < container_count - 1 => {
                    self.state.select_next();
                }
                _ => {}
            }
        }
    }

    /// Returns the selected container name and whether it has a restore operation available
    #[allow(clippy::match_like_matches_macro)]
    pub fn can_restore(&self) -> bool {
        if let Some(container_name) = self.selected_container_name()
            && let Some(property) = &self.property
        {
            // Check if there's a snapshot available for restore
            matches!(
                property
                    .snapshot_status
                    .instance_snapshots
                    .get(&container_name),
                Some(
                    SnapshotStatus::Idle {
                        last_snapshot: Some(_),
                    } | SnapshotStatus::Failed {
                        last_snapshot: Some(_),
                        ..
                    },
                )
            )
        } else {
            false
        }
    }

    // Precision is not needed since we are only human-friendly values.
    #[allow(clippy::cast_precision_loss)]
    fn display_parts<'a>(
        property: Option<&Property>,
        instance_name: &str,
        info: InstanceStatus,
    ) -> impl Iterator<Item = Span<'a>> {
        let first_ipv4 = info
            .network
            .into_iter()
            .flat_map(|(_name, iface)| iface.addresses)
            .find(|addr| addr.family == "inet" && addr.address != "127.0.0.1")
            .map(|addr| addr.address);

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
        let status_indicator = if let Some(property) = property {
            // Check restore status first (higher priority)
            match property
                .snapshot_status
                .instance_restores
                .get(instance_name)
            {
                Some(RestoreStatus::InProgress { snapshot_name }) => {
                    Span::raw(format!(" [RESTORING {snapshot_name}]")).cyan()
                }
                Some(RestoreStatus::Completed { snapshot_name, .. }) => {
                    Span::raw(format!(" [RESTORED {snapshot_name}]")).green()
                }
                Some(RestoreStatus::Failed {
                    error,
                    snapshot_name,
                }) => Span::raw(format!(" [RESTORE FAILED: {snapshot_name} - {error}]")).red(),
                _ => {
                    // No restore in progress, check snapshot status
                    match property
                        .snapshot_status
                        .instance_snapshots
                        .get(instance_name)
                    {
                        Some(SnapshotStatus::InProgress) => " [BACKING UP]".to_span().yellow(),
                        Some(SnapshotStatus::Failed { .. }) => {
                            " [LAST SNAPSHOT FAILED]".to_span().red()
                        }
                        Some(SnapshotStatus::Idle {
                            last_snapshot: Some(_),
                        }) => " [BACKED UP]".to_span().green(),
                        Some(SnapshotStatus::Idle {
                            last_snapshot: None,
                        })
                        | None => " [NO SNAPSHOT]".to_span().dim(),
                    }
                }
            }
        } else {
            "".to_span()
        };

        [status, ipv4, cpu, ram, disk, status_indicator].into_iter()
    }
}

#[allow(clippy::from_iter_instead_of_collect)]
impl Widget for &mut ContainerList {
    // Precision loss occurs when converting from u64 to f64 due to f64's mantissa only being 52 wide.
    // This is acceptable since we are only showing rough estimates, and precision is not paramount.
    #[allow(clippy::cast_precision_loss)]
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer)
    where
        Self: Sized,
    {
        let Some(property) = &self.property else {
            "Select a property to view containers."
                .to_line()
                .dim()
                .render(area, buf);
            return;
        };

        let result_to_list_item =
            |(instance_name, result): (String, Result<InstanceStatus, _>)| match result {
                Err(e) => ListItem::new(Line::raw(format!("{instance_name}: {e}")).red()),
                Ok(info) => {
                    let line = Line::from_iter(Itertools::intersperse(
                        std::iter::once(Span::raw(instance_name.to_string()).bold()).chain(
                            ContainerList::display_parts(
                                self.property.as_ref(),
                                &instance_name,
                                info,
                            ),
                        ),
                        " ".to_span(),
                    ));

                    ListItem::new(line)
                }
            };

        let statuses = property.get_instance_status();

        if statuses.is_empty() {
            Paragraph::new("No instances found on property.")
                .dim()
                .wrap(Wrap { trim: true })
                .render(area, buf);
        } else {
            let list_items: Vec<ListItem> = statuses
                .into_iter()
                .map(result_to_list_item)
                .collect();

            StatefulWidget::render(
                List::new(list_items)
                    .highlight_symbol(">")
                    .highlight_style(Style::default().black().on_yellow().bold()),
                area,
                buf,
                &mut self.state,
            );
        }
    }
}
