use ratatui::{
    prelude::*,
    widgets::{Block, Paragraph},
};

pub struct Logo;

impl Widget for &Logo {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        Paragraph::new("VestaCP Lite")
            .bold()
            .centered()
            .block(Block::bordered())
            .render(area, buf)
    }
}
