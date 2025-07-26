use ratatui::style::Stylize as _;
use ratatui::text::{Line, Span, ToLine as _, ToSpan as _};
use ratatui::widgets::{Block, Paragraph, Widget, Wrap};
use tracing::error;

use crate::models::status::ContainerStatus;
use crate::models::{IncusInvocationError, Property};

pub struct ContainerList {
    property: Option<Property>,
}

impl ContainerList {
    pub fn new(property: Option<Property>) -> Self {
        Self { property }
    }

    fn get_status(&self) -> Option<Result<ContainerStatus, IncusInvocationError>> {
        // There's a guaranteed container with the property name
        self.property
            .as_ref()
            .map(|p| ContainerStatus::get(&p.name))
    }
}

impl Widget for &mut ContainerList {
    fn render(self, area: ratatui::prelude::Rect, buf: &mut ratatui::prelude::Buffer)
    where
        Self: Sized,
    {
        Paragraph::new(match (self.get_status(), &self.property) {
            (None, _) => "Select a property to view containers.".to_line().dim(),
            (Some(Err(e)), _) => Line::raw(e.to_string()).red(),

            (Some(Ok(_info)), None) => {
                error!("Somehow got info for None Property");
                "Got information for unknown container".to_line()
            }
            (Some(Ok(info)), Some(p)) => {
                let first_ipv4 = info
                    .network
                    .into_iter()
                    .flat_map(|(_name, iface)| iface.addresses)
                    .find(|addr| addr.family == "inet" && addr.address != "127.0.0.1")
                    .map(|addr| addr.address);

                let name = p.name.to_span();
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
                    name,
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
            }
        })
        .wrap(Wrap { trim: false })
        .block(Block::bordered().title_top("Containers"))
        .render(area, buf)
    }
}
