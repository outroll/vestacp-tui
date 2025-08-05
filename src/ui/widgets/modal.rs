use std::fmt::Display;

use ratatui::prelude::*;
use ratatui::widgets::{Block, Clear};

mod help;
pub(crate) use help::Help;

mod create_property;
pub(crate) use create_property::{CreateProperty, PropertyCreationStatus};

mod edit_property;
pub(crate) use edit_property::EditProperty;

mod delete_property;
pub(crate) use delete_property::DeleteProperty;

mod small_screen;
pub(crate) use small_screen::SmallScreen;

mod deployment_key;
pub(crate) use deployment_key::DeploymentKey;

mod fill_variables;
pub(crate) use fill_variables::FillVariables;

#[derive(Debug)]
#[non_exhaustive]
pub enum Modal {
    Help(Help),
    CreateProperty(CreateProperty),
    EditProperty(EditProperty),
    DeleteProperty(DeleteProperty),
    DeploymentKey(DeploymentKey),
    SmallScreen(SmallScreen),
    FillVariables(FillVariables),
}

// TODO: Modal trait and dynamic dispatch?

pub(crate) type ShouldQuit = bool;
pub(crate) type ShouldDelete = bool;

/// Renders a modal block with a cleared background.
pub(crate) fn modal_block(area: Rect, block: Block, buf: &mut Buffer) -> Rect {
    Clear.render(area, buf);
    let inner_area = block.inner(area);
    block.render(area, buf);
    inner_area
}

pub(crate) trait TextInputModal {
    fn get_cursor_pos(&self, area: Rect) -> Option<Position>;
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
            Modal::FillVariables(fill_variables) => fill_variables.render(area, buf),
        }
    }
}

impl Display for Modal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Modal::Help(_) => write!(f, "Help",),
            Modal::CreateProperty(_) => write!(f, "CreateProperty"),
            Modal::EditProperty(_) => write!(f, "EditProperty"),
            Modal::DeleteProperty(_) => {
                write!(f, "DeleteProperty")
            }
            Modal::DeploymentKey(_) => {
                write!(f, "DeploymentKey")
            }
            Modal::SmallScreen(_) => {
                write!(f, "SmallScreen")
            }
            Modal::FillVariables(_) => {
                write!(f, "FillVariables")
            }
        }
    }
}

/// A cursor to navigate through a list of items.
#[derive(Debug)]
pub struct Cursor<T>
where
    T: std::fmt::Debug,
{
    items: Vec<T>,
    pos: usize,
}

impl<T> Cursor<T>
where
    T: std::fmt::Debug,
{
    pub fn new<I>(items: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self {
            items: items.into_iter().collect(),
            pos: 0,
        }
    }

    pub fn current(&self) -> Option<&T> {
        self.items.get(self.pos)
    }

    pub fn next(&mut self) -> Option<&T> {
        if self.pos < self.items.len().saturating_sub(1) {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.pos > 0 {
            self.pos = self.pos.saturating_sub(1);
            self.current()
        } else {
            None
        }
    }

    pub fn peek_next(&self) -> Option<&T> {
        self.items.get(self.pos + 1)
    }

    pub fn peek_previous(&self) -> Option<&T> {
        self.items.get(self.pos.wrapping_sub(1))
    }
}
