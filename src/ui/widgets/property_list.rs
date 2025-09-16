use std::ops::Deref;

use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{HighlightSpacing, List, ListState, Paragraph, Wrap};

use crate::models::Property;
use crate::ui::clickable::{Clickable, ClickableItem, ClickableStateAccess};
use crate::ui::state::Focus;

#[derive(Debug, Default)]
pub struct PropertyList {
    pub list: Vec<ClickableItem<Property>>,
    state: ListState,
    // Clickable areas tracking
    pub panel_area: Rect,
}

impl Deref for PropertyList {
    type Target = Vec<ClickableItem<Property>>;

    fn deref(&self) -> &Self::Target {
        &self.list
    }
}

impl PropertyList {
    pub fn new(properties: impl IntoIterator<Item = Property>) -> Self {
        let mut state = ListState::default();
        let list: Vec<ClickableItem<Property>> = properties
            .into_iter()
            .map(|prop| ClickableItem::new(prop, Rect::default()))
            .collect();
        if !list.is_empty() {
            state.select_first();
        }
        Self {
            list,
            state,
            panel_area: Rect::default(),
        }
    }

    pub fn push(&mut self, property: Property) {
        self.list
            .push(ClickableItem::new(property, Rect::default()));
    }

    pub fn remove_selected(&mut self) {
        if let Some(index) = self.state.selected() {
            self.list.remove(index);
            self.state.select_previous();
        }
    }

    pub fn selected(&self) -> Option<&Property> {
        let index = self.state.selected()?;
        self.list.get(index).map(|item| &**item)
    }

    pub fn selected_mut(&mut self) -> Option<&mut Property> {
        let index = self.state.selected()?;
        self.list.get_mut(index).map(|item| &mut **item)
    }

    pub fn get(&self, index: usize) -> Option<&Property> {
        self.list.get(index).map(|item| &**item)
    }

    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) {
        if let Event::Key(key) = event {
            match (key.code, self.state.selected()) {
                (KeyCode::Up, Some(_)) => self.state.select_previous(),
                (KeyCode::Down, Some(upper)) if upper < self.list.len() - 1 => {
                    self.state.select_next();
                }
                _ => {}
            }
        }
    }

    /// Update clickable areas for all items based on the current layout
    pub fn update_areas(&mut self, area: Rect) {
        self.panel_area = area;
        #[allow(clippy::cast_possible_truncation)]
        for (idx, item) in self.list.iter_mut().enumerate() {
            let item_area = Rect::new(
                area.x,
                area.y + idx as u16,
                area.width,
                1, // height of one list item
            );
            item.set_area(item_area);
        }
    }

    pub fn properties(&self) -> impl Iterator<Item = &Property> {
        self.list.iter().map(|item| &item.item)
    }
}

impl Clickable for PropertyList {
    fn area(&self) -> Rect {
        self.panel_area
    }

    fn handle_mouse_click(&mut self, state_access: &mut ClickableStateAccess, pos: Position) {
        if self.area().contains(pos) {
            let clicked_index = (pos.y as usize)
                .checked_sub(self.area().y as usize)
                .filter(|&index| index < self.list.len());
            self.state.select(clicked_index);
            *state_access.focus = Focus::Properties;
        }
    }
}

impl Widget for &mut PropertyList {
    #[allow(clippy::from_iter_instead_of_collect)]
    #[allow(clippy::cast_possible_truncation)]
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Update clickable areas
        self.update_areas(area);

        // if !self.list.is_empty() && self.state.selected().is_none() {
        //     self.state.select_first();
        // }
        if self.list.is_empty() {
            self.state.select(None);
            Paragraph::new(
                "No properties found. Press 'a' to add properties or 'q/Esc' to exit."
                    .to_span()
                    .dim(),
            )
            .wrap(Wrap { trim: true })
            .render(area, buf);
        } else {
            StatefulWidget::render(
                List::from_iter(self.list.iter().map(|item| item.item.to_string()))
                    .highlight_symbol(">")
                    .highlight_spacing(HighlightSpacing::Always)
                    .highlight_style(Style::default().black().on_yellow().bold()),
                area,
                buf,
                &mut self.state,
            );
        }
    }
}
