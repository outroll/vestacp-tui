use ratatui::prelude::*;

#[derive(Debug)]
#[non_exhaustive]
pub enum Modal {
    Help,
}

impl Widget for &Modal {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        match self {
            Modal::Help => help::Help {}.render(area, buf),
        }
    }
}

mod help;
pub use help::Help;
