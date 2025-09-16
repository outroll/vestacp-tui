use itertools::Itertools;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::prelude::*;
use ratatui::text::{Line, Span, ToLine as _, ToSpan as _};
use ratatui::widgets::{
    HighlightSpacing, List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap,
};
use tracing::trace;

use crate::models::Property;
use crate::models::snapshot::InstanceSnapshot;
use crate::models::status::InstanceStatus;
use crate::ui::clickable::{Clickable, ClickableItem, ClickableStateAccess};
use crate::ui::state::Focus;

#[derive(Debug, Default, Clone)]
pub struct InstanceList {
    pub property: Option<Property>,
    state: ListState,
    // Clickable areas tracking
    pub panel_area: Rect,
    pub clickable_items: Vec<ClickableItem<String>>, // Store instance names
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

    pub fn selected_instance_name(&self) -> Option<String> {
        if let (Some(property), Some(index)) = (&self.property, self.state.selected()) {
            let instance_name = property.instances.get(index).map(|i| &i.name);
            trace!(
                ?index,
                ?instance_name,
                property_name = %property.name,
                "Instance selection"
            );
            instance_name.cloned()
        } else {
            None
        }
    }

    pub fn handle_event(&mut self, event: &Event) {
        if let Event::Key(key) = event
            && let Some(ref property) = self.property
        {
            let instance_count = property.instances.len();
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(_)) => self.state.select_previous(),
                (KeyCode::Down, Some(current)) if current < instance_count - 1 => {
                    self.state.select_next();
                }
                _ => {}
            }
        }
    }

    /// Returns whether the selected container has snapshots available for restore
    pub fn can_restore(&self) -> bool {
        if let Some(instance_name) = self.selected_instance_name() {
            InstanceSnapshot::list_snapshots(instance_name)
                .is_ok_and(|snapshots| !snapshots.is_empty())
        } else {
            false
        }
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

        for (idx, clickable) in self.clickable_items.iter_mut().enumerate() {
            clickable.area = Rect {
                x: area.x,
                y: area.y + idx as u16,
                width: area.width,
                height: 1,
            };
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
        let status_indicator = if property.is_some() {
            if InstanceSnapshot::list_snapshots(instance_name).is_ok_and(|s| !s.is_empty()) {
                " [BACKED UP]".to_span().green()
            } else {
                " [NO SNAPSHOT]".to_span().dim()
            }
        } else {
            "".to_span()
        };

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

        let Some(property) = &self.property else {
            "Select a property to view instances."
                .to_line()
                .dim()
                .render(area, buf);
            return;
        };

        let result_to_list_item =
            |(instance_name, result): (&String, Result<InstanceStatus, _>)| match result {
                Err(e) => ListItem::new(Line::raw(format!("{instance_name}: {e}")).red()),
                Ok(info) => {
                    let line = Line::from_iter(Itertools::intersperse(
                        std::iter::once(Span::raw(instance_name.to_string()).bold()).chain(
                            InstanceList::display_parts(
                                self.property.as_ref(),
                                instance_name,
                                info,
                            ),
                        ),
                        " ".to_span(),
                    ));

                    ListItem::new(line)
                }
            };

        let statuses = property.get_instance_status();
        let statuses_vec: Vec<_> = statuses.collect();

        if statuses_vec.is_empty() {
            Paragraph::new("No instances found on property.")
                .dim()
                .wrap(Wrap { trim: true })
                .render(area, buf);
        } else {
            let list_items: Vec<ListItem> =
                statuses_vec.into_iter().map(result_to_list_item).collect();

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
