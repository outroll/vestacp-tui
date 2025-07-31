use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::Block;

pub struct Menu<'a, 'b, 's, 'k> {
    pub content: &'s [(&'k [KeyCode], &'a str)],
    pub title: &'b str,
}

impl Widget for &Menu<'_, '_, '_, '_> {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // First, render the block with the title
        let block = Block::bordered().title_top(self.title);
        let inner_area = block.inner(area);
        block.render(area, buf);

        // Render all the content in the area inside the block
        let lines = self.content.iter().map(|(keys, action)| {
            let keys_merged = keys
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/");

            Line::from_iter([
                "[".to_span().magenta(),
                Span::raw(keys_merged),
                "]".to_span().magenta(),
                action.to_span(),
            ])
            .bold()
        });

        let layout_iter = Layout::horizontal(Constraint::from_lengths(
            #[allow(clippy::cast_possible_truncation)]
            lines.clone().map(|l| l.width() as u16),
        ))
        .flex(Flex::SpaceBetween)
        .split(inner_area);

        for (span, area) in lines.zip(&*layout_iter) {
            span.render(*area, buf);
        }
    }
}
