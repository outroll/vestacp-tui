use ratatui::{
    prelude::*,
    widgets::{Block, Paragraph},
};

#[derive(Debug, Default)]
pub struct Logo {
    /// Frame for the spinner (activity indicator)
    frame: u8,
    /// Frame for the update indicator (ticks every render)
    update_frame: u8,
    pub spinning: bool,
}

impl Widget for &mut Logo {
    #[cfg(debug_assertions)]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // Spinner frames: - \ | /
        const SPINNER_FRAMES: [char; 4] = ['-', '\\', '|', '/'];
        // Update indicator frames (tick every render)
        const UPDATE_FRAMES: [char; 8] = ['⠈', '⠐', '⠠', '⢀', '⡀', '⠄', '⠂', '⠁'];

        // Always tick update indicator
        let update_indicator = UPDATE_FRAMES[self.update_frame as usize % UPDATE_FRAMES.len()];
        self.update_frame = (self.update_frame + 1) % (UPDATE_FRAMES.len() as u8);

        // Only animate spinner if spinning is true, but always advance spinner frame
        let spinner = SPINNER_FRAMES[self.frame as usize % SPINNER_FRAMES.len()];
        if self.spinning {
            self.frame = (self.frame + 1) % (SPINNER_FRAMES.len() as u8);
        }

        let text = format!("{spinner}{update_indicator}VestaCP Debug");
        Paragraph::new(Span::raw(text).bold().magenta())
            .centered()
            .block(Block::bordered())
            .render(area, buf);
    }

    #[cfg(not(debug_assertions))]
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        const SPINNER_FRAMES: [char; 4] = ['-', '\\', '|', '/'];

        let spinner = SPINNER_FRAMES[self.frame as usize % SPINNER_FRAMES.len()];
        if self.spinning {
            self.frame = (self.frame + 1) % (SPINNER_FRAMES.len() as u8);
        }

        let text = format!("{}VestaCP Lite", spinner);
        Paragraph::new(Span::raw(text).bold().magenta())
            .centered()
            .block(Block::bordered())
            .render(area, buf);
    }
}
