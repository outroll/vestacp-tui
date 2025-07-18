use ratatui::prelude::*;
use ratatui::text::ToSpan;
use ratatui::widgets::{Block, Clear};

#[derive(Debug)]
#[non_exhaustive]
pub enum Modal {
    Help(Help),
    CreateProperty(CreateProperty),
}

pub type ShouldQuit = bool;
pub type ShouldCreate = bool;

/// Renders a modal block with a clear background.
fn modal_block(area: Rect, block: Block, buf: &mut Buffer) -> Rect {
    Clear.render(area, buf);
    let inner_area = block.inner(area);
    block.render(area, buf);
    inner_area
}

mod help;
pub use help::Help;

mod create_property;
pub use create_property::CreateProperty;
