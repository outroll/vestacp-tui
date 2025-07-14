use ratatui::layout::Flex;
use ratatui::widgets::canvas::{Canvas, Circle, Line};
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
        Paragraph::new(Span::raw("VestaCP Lite").bold().magenta())
            .centered()
            .block(Block::bordered())
            .render(area, buf)
    }
}
