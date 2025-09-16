//! Clickable UI components for mouse interaction support

use std::ops::{Deref, DerefMut};

use ratatui::layout::{Position, Rect};

use crate::ui::state::Focus;

/// A generic wrapper that associates an item with its clickable area
#[derive(Clone, Debug)]
pub struct ClickableItem<T> {
    pub item: T,
    pub area: Rect,
}

impl<T> ClickableItem<T> {
    pub fn new(item: T, area: Rect) -> Self {
        Self { item, area }
    }

    /// Check if a point (x, y) is within this clickable area
    pub fn contains_point(&self, x: u16, y: u16) -> bool {
        x >= self.area.x
            && x < self.area.x + self.area.width
            && y >= self.area.y
            && y < self.area.y + self.area.height
    }

    /// Update the area for this clickable item
    pub fn set_area(&mut self, area: Rect) {
        self.area = area;
    }
}

impl<T> Deref for ClickableItem<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.item
    }
}

impl<T> DerefMut for ClickableItem<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.item
    }
}

/// Accessor for shared state needed by clickable widgets
pub(crate) struct ClickableStateAccess<'a> {
    pub focus: &'a mut Focus,
}

/// Trait for widgets that support mouse interactions
pub(crate) trait Clickable {
    /// Get the clickable area of the widget
    fn area(&self) -> Rect;

    /// Handle a mouse click and return true if it was handled
    fn handle_mouse_click(&mut self, state: &mut ClickableStateAccess, position: Position);
}
