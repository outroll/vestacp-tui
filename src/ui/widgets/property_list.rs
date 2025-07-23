use std::ops::Deref;

use ratatui::{
    crossterm::event::{Event, KeyCode},
    prelude::*,
    widgets::{Block, HighlightSpacing, List, ListState},
};

use crate::{models::Property, ui::widgets::modal::ShouldQuit};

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
    pub fn new(properties: Vec<Property>) -> Self {
        let mut state = ListState::default();
        state.select_first();
        Self {
            list: properties,
            state,
        }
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

    #[must_use]
    #[tracing::instrument(level = tracing::Level::TRACE)]
    pub fn handle_event(&mut self, event: &Event) -> ShouldQuit {
        if let Event::Key(key) = event {
            match key.code {
                KeyCode::Up | KeyCode::BackTab => self.state.select_previous(),
                KeyCode::Down | KeyCode::Tab => self.state.select_next(),
                KeyCode::Char('q' | 'Q') | KeyCode::Esc => {
                    return true;
                }
                _ => {}
            }
        }
        false
    }
}

impl Widget for &mut PropertyList {
    fn render(self, area: Rect, buf: &mut Buffer) {
        StatefulWidget::render(
            List::from_iter(self.list.iter().map(ToString::to_string))
                .block(Block::bordered().title_top("Properties"))
                .highlight_symbol(">")
                .highlight_spacing(HighlightSpacing::Always)
                .highlight_style(Style::default().yellow().bold()),
            area,
            buf,
            &mut self.state,
        );
    }
}
