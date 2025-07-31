use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Row, Table, TableState, Widget};

use crate::models::Deployment;

pub struct Deployments<'a> {
    pub deployments: &'a [Deployment],
    state: TableState,
}

impl<'a> Deployments<'a> {
    pub fn new(deployments: &'a [Deployment]) -> Self {
        Self {
            deployments,
            state: TableState::default(),
        }
    }
}

impl Widget for &mut Deployments<'_> {
    // Precision loss occurs when converting from u64 to f64 due to f64's mantissa only being 52 wide.
    // This is acceptable since we are only showing rough estimates, and precision is not paramount.
    #[allow(clippy::cast_precision_loss)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let table = Table::new(
            self.deployments.iter().map(|d| {
                let commit_hash =
                    if let Ok(hash) = d.commit_hash[..8].try_into().map(u64::from_ne_bytes) {
                        Span::raw(format!("{hash:x}"))
                    } else {
                        "No digest".to_span().dim()
                    };

                Row::new([
                    Line::from_iter(["Commit ".to_span(), commit_hash]),
                    Line::from_iter(["Timestamp ".to_span(), d.timestamp.to_span()]),
                    Line::from_iter([
                        "Size ".to_span(),
                        Span::raw(format!("{:>5.2}MB", d.size_bytes as f64 / 1024.0)),
                    ]),
                ])
            }),
            [
                Constraint::Length(6 + 1 + 9),
                Constraint::Length(16 + 1 + 9),
                Constraint::Length(10 + 1 + 4),
            ],
        )
        .flex(Flex::SpaceAround)
        // .header(Row::new(["Commit", "Timestamp", "Size"]))
        .highlight_symbol(">")
        .row_highlight_style(Style::default().on_yellow());

        StatefulWidget::render(table, area, buf, &mut self.state);
    }
}
