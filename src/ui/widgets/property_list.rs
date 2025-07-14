use ratatui::{
    prelude::*,
    widgets::{Block, List},
};

use crate::models::Property;

pub struct PropertyList<'s> {
    pub list: &'s [Property],
    pub selected: Option<&'s Property>,
}

impl<'s> Widget for &PropertyList<'s> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let iter: Box<dyn Iterator<Item = _>> = if self.list.is_empty() {
            Box::new([Span::raw("No properties").dim()].into_iter())
        } else {
            Box::new(self.list.iter().map(|i| {
                let style = if let Some(selected) = self.selected
                    && std::ptr::eq(selected, i)
                {
                    Style::default().fg(Color::Yellow).bold()
                } else {
                    Style::default()
                };
                Span::styled(i.to_string(), style)
            }))
        };

        Widget::render(
            List::from_iter(iter).block(Block::bordered().title_top("Properties")),
            area,
            buf,
        );
    }
}
