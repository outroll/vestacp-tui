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
            let action_text = Text::from(Span::raw(*action).into_left_aligned_line());
            let key_text = Text::from(
                Span::raw(format!("[{key}]"))
                    .bold()
                    .into_right_aligned_line(),
            );

            let content_sizes = [key_text.to_string().len(), action_text.to_string().len()];
            let combined_texts = [key_text, action_text];

            (combined_texts, content_sizes)
        });

        let content_sizes = spans_with_sizes
            .clone()
            .flat_map(|(_, sizes)| sizes.into_iter().map(|size| size as u16));
        let combined_texts = spans_with_sizes.flat_map(|(texts, _)| texts);

        let layout_iter = Layout::horizontal(Constraint::from_mins(content_sizes))
            .flex(Flex::SpaceBetween)
            .split(inner_area);

        for (span, area) in combined_texts.zip(&*layout_iter) {
            span.render(*area, buf);
        }
    }
}
