use itertools::Itertools as _;
use ratatui::style::Stylize as _;
use ratatui::text::{Line, Span, ToLine as _, ToSpan as _};
use ratatui::widgets::{List, ListItem, Paragraph, Widget, Wrap};

use crate::models::Property;
use crate::models::status::ContainerStatus;

pub struct ContainerList {
    property: Option<Property>,
}

impl ContainerList {
    pub fn new(property: Option<Property>) -> Self {
        Self { property }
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
            |(container_name, result): (String, Result<ContainerStatus, _>)| match result {
                Err(e) => ListItem::new(Line::raw(format!("{container_name}: {e}")).red()),
                Ok(info) => {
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

                    Line::from_iter([
                        Span::raw(container_name).bold(),
                        " ".to_span(),
                        status,
                        " ".to_span(),
                        ipv4,
                        " ".to_span(),
                        cpu,
                        " ".to_span(),
                        ram,
                        " ".to_span(),
                        disk,
                    ])
                    .into()
                }
            };

        let statuses = property.get_container_status();

        if statuses.is_empty() {
            Paragraph::new("No instances found on property.")
                .dim()
                .wrap(Wrap { trim: true })
                .render(area, buf);
        } else {
            List::from_iter(
                statuses
                    .into_iter()
                    .sorted_unstable_by(|a, b| a.0.cmp(&b.0))
                    .map(result_to_list_item),
            )
            .render(area, buf);
        }
    }
}
