use ratatui::crossterm::event::Event;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Clear};

mod help;
pub use help::Help;

mod create_property;
pub use create_property::CreateProperty;

mod edit_property;
pub use edit_property::EditProperty;

mod delete_property;
pub use delete_property::DeleteProperty;

mod small_screen;
pub use small_screen::SmallScreen;

mod deployment_key;
pub use deployment_key::DeploymentKey;

#[derive(Debug)]
#[non_exhaustive]
pub enum Modal {
    Help(Help),
    CreateProperty(CreateProperty),
    EditProperty(EditProperty),
    DeleteProperty(DeleteProperty),
    DeploymentKey(DeploymentKey),
    SmallScreen(SmallScreen),
}

// TODO: Modal trait and dynamic dispatch?

pub type ShouldQuit = bool;
pub type ShouldDelete = bool;

/// Renders a modal block with a cleared background.
pub fn modal_block(area: Rect, block: Block, buf: &mut Buffer) -> Rect {
    Clear.render(area, buf);
    let inner_area = block.inner(area);
    block.render(area, buf);
    inner_area
}

pub trait TextInputModal {
    fn get_cursor_pos(&self, area: &Rect) -> Option<Position>;
}

impl Widget for &mut Modal {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        match self {
            Modal::Help(help) => help.render(area, buf),
            Modal::CreateProperty(create_property) => create_property.render(area, buf),
            Modal::EditProperty(edit_property) => edit_property.render(area, buf),
            Modal::DeleteProperty(delete_property) => delete_property.render(area, buf),
            Modal::SmallScreen(small_screen) => small_screen.render(area, buf),
            Modal::DeploymentKey(deployment_key) => deployment_key.render(area, buf),
        }
    }
}
