use ratatui::{
    prelude::*,
    widgets::{Block, HighlightSpacing, List, ListState},
};

use crate::models::Property;

pub struct PropertyList<'s> {
    pub list: &'s [Property],
}

impl<'s> StatefulWidget for &PropertyList<'s> {
    type State = ListState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        StatefulWidget::render(
            List::from_iter(self.list.iter().map(ToString::to_string))
                .block(Block::bordered().title_top("Properties"))
                .highlight_symbol(">")
                .highlight_spacing(HighlightSpacing::Always)
                .highlight_style(Style::default().fg(Color::Yellow).bold()),
            area,
            buf,
            state,
        );
    }
}
