use ratatui::prelude::*;
use ratatui::widgets::{Block, Clear};

mod help;
pub use help::Help;

mod create_property;
pub use create_property::CreateProperty;

mod small_screen;
pub use small_screen::SmallScreen;

#[derive(Debug)]
#[non_exhaustive]
pub enum Modal {
    Help(Help),
    CreateProperty(CreateProperty),
    SmallScreen(SmallScreen),
}

pub type ShouldQuit = bool;

/// Renders a modal block with a cleared background.
pub fn modal_block(area: Rect, block: Block, buf: &mut Buffer) -> Rect {
    Clear.render(area, buf);
    let inner_area = block.inner(area);
    block.render(area, buf);
    inner_area
}

pub trait TextInputModal {
    fn get_current_cursor_pos(&self, area: &Rect) -> Option<Position>;
}

impl Widget for &mut Modal {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        match self {
            Modal::Help(help) => help.render(area, buf),
            Modal::CreateProperty(create_property) => create_property.render(area, buf),
            Modal::SmallScreen(small_screen) => small_screen.render(area, buf),
        }
    }
}
