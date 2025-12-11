use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{Row, Table, TableState, Widget};

use vestacp_lite_lib::models::Deployment;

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
    #[allow(clippy::cast_precision_loss)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let table = Table::new(
            self.deployments.iter().map(|d| {
                let commit_hash = if d.commit_hash.len() >= 8 {
                    let mut hash_bytes = [0u8; 8];
                    hash_bytes.copy_from_slice(&d.commit_hash[..8]);
                    Span::raw(format!("{:x}", u64::from_ne_bytes(hash_bytes)))
                } else {
                    "No digest".to_span().dim()
                };

                Row::new([
                    Line::from_iter(["Commit ".to_span(), commit_hash]),
                    Line::from_iter(["Timestamp ".to_span(), d.timestamp.to_span()]),
                    Line::from_iter([
                        "Size ".to_span(),
                        Span::raw(format!("{:>5.2}MB", d.size_bytes as f64 / 1024.0 / 1024.0)),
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
