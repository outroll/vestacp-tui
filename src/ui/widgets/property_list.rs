use std::ops::Deref;

use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::prelude::*;
use ratatui::text::ToSpan as _;
use ratatui::widgets::{HighlightSpacing, List, ListState, Paragraph, Wrap};

use crate::models::Property;

#[derive(Debug, Default)]
pub struct PropertyList {
    pub list: Vec<Property>,
    state: ListState,
}

impl Deref for PropertyList {
    type Target = Vec<Property>;

    fn deref(&self) -> &Self::Target {
        &self.list
    }
}

impl PropertyList {
    pub fn new(properties: impl IntoIterator<Item = Property>) -> Self {
        let mut state = ListState::default();
        let list: Vec<Property> = properties.into_iter().collect();
        if !list.is_empty() {
            state.select_first();
        }
        Self { list, state }
    }

    pub fn push(&mut self, property: Property) {
        self.list.push(property);
    }

    pub fn remove_selected(&mut self) {
        if let Some(index) = self.state.selected() {
            self.list.remove(index);
            self.state.select_previous();
        }
    }

    pub fn selected(&self) -> Option<&Property> {
        self.state.selected().map(|i| &self.list[i])
    }

    pub fn selected_mut(&mut self) -> Option<&mut Property> {
        self.state.selected().map(|i| &mut self.list[i])
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.state.selected()
    }

    pub fn get(&self, index: usize) -> Option<&Property> {
        self.list.get(index)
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
}

impl Widget for &mut PropertyList {
    #[allow(clippy::from_iter_instead_of_collect)]
    fn render(self, area: Rect, buf: &mut Buffer) {
        if !self.list.is_empty() && self.state.selected().is_none() {
            self.state.select_first();
        }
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
                List::from_iter(self.list.iter().map(ToString::to_string))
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
