use std::time::Duration;

use ratatui::DefaultTerminal;

use crate::models::{PersistencyError, Property};
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::{ErrorMessage, Modal};

#[derive(Debug, Default)]
pub(crate) enum Focus {
    #[default]
    Properties,
    Containers,
    Modal(Box<dyn Modal>),
}

/// Application state.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// Which part of the UI is currently focused.
    pub(crate) focus: Focus,
    /// List of properties (containers) managed by the app.
    pub properties: PropertyList,
    /// An active error message
    pub error_message: Option<ErrorMessage>,

    /// Flag informing that the user's screen may be too small.
    pub small_screen: bool,
    /// Indicates whether the application should exit.
    /// This is set to true when the user wants to exit the application.
    pub exit: bool,
}

impl State {
    pub(crate) fn load() -> Result<Self, PersistencyError> {
        let properties = Property::load_properties()?;
        Ok(Self {
            properties: PropertyList::new(properties),
            ..Default::default()
        })
    }

    pub(crate) fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.exit {
            terminal.draw(|frame| self.draw(frame))?;
            self.handle_events(Duration::from_millis(1000))?;
        }

        Ok(())
    }
}
