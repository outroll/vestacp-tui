use ratatui::{
    prelude::*,
    widgets::{Block, Paragraph},
};

#[derive(Debug, Default)]
pub struct Logo {
    status: u8,
}

impl Widget for &mut Logo {
    #[cfg(debug_assertions)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        let update_indicator = match self.status {
            0 => '⠈',
            1 => '⠐',
            2 => '⠠',
            3 => '⢀',
            4 => '⡀',
            5 => '⠄',
            6 => '⠂',
            7 => '⠁',

            _ => unreachable!(),
        };
        self.status = (self.status + 1) % 8;
        Paragraph::new(
            Span::raw(format!("VestaCP Debug{update_indicator}"))
                .bold()
                .magenta(),
        )
        .centered()
        .block(Block::bordered())
        .render(area, buf);
    }

    #[cfg(not(debug_assertions))]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        Paragraph::new(Span::raw(format!("VestaCP Lite")).bold().magenta())
            .centered()
            .block(Block::bordered())
            .render(area, buf);
    }
}
