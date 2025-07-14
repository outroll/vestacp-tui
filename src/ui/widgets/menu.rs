use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Flex;
use ratatui::prelude::*;
use ratatui::widgets::Block;

pub struct Menu<'a, 'b, 's> {
    pub content: &'s [(KeyCode, &'a str)],
    pub title: &'b str,
}

impl<'a, 'b, 's> Widget for &Menu<'a, 'b, 's> {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // First, render the block with the title
        let block = Block::bordered().title_top(self.title);
        let inner_area = block.inner(area);
        block.render(area, buf);

        // Render all the content in the area inside the block
        let spans_with_sizes = self.content.iter().map(|(key, action)| {
            let key_text = Text::from(Line::from_iter([
                Span::raw("[").magenta(),
                Span::raw(key.to_string()),
                Span::raw("]").magenta(),
                Span::raw(*action),
            ]))
            .bold();

            let content_size = key_text.to_string().len();

            (key_text, content_size)
        });

        let content_sizes = spans_with_sizes.clone().map(|(_, sizes)| sizes as u16);
        let combined_texts = spans_with_sizes.map(|(texts, _)| texts);

        let layout_iter = Layout::horizontal(Constraint::from_lengths(content_sizes))
            .flex(Flex::SpaceBetween)
            .split(inner_area);

        for (span, area) in combined_texts.zip(&*layout_iter) {
            span.render(*area, buf);
        }
    }
}
