use std::time::Duration;

use ratatui::DefaultTerminal;

use crate::container_ctrl::ContainerOperationError;
use crate::models::{PersistencyError, Property};
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::Modal;

#[derive(Debug, Default)]
pub(crate) enum Focus {
    #[default]
    Properties,
    Containers,
    Modal(Box<Modal>),
}

#[derive(Debug, Default)]
pub(crate) struct App {
    /// Which part of the UI is currently focused.
    pub focus: Focus,
    /// List of properties (containers) managed by the app.
    pub properties: PropertyList,

    /// Modal for screen size too small warning
    /// This is managed separately from the Focus to avoid losing the state,
    /// as this modal can pop over any other modal at any time
    pub show_screen_too_small_modal: bool,
    /// Indicates whether the application should exit.
    /// This is set to true when the user wants to exit the application.
    pub exit: bool,
}

impl App {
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

    pub(crate) fn finish_create_property(
        &mut self,
        mut property: Property,
    ) -> Result<(), ContainerOperationError> {
        // Create container and capture output
        property.create_containers()?;

        self.properties.push(property);
        // Save property to projects.json
        Property::save_properties(&self.properties)?;
        Ok(())
    }
}
