use std::time::Duration;

use ratatui::DefaultTerminal;

use crate::models::Property;
use crate::scheduler::SchedulerClient;
use crate::ui::widgets::modal::{ErrorMessage, Modal};
use crate::ui::widgets::{ContainerList, PropertyList};

#[derive(Debug, Default)]
pub(crate) enum Focus {
    #[default]
    Properties,
    Containers(Box<ContainerList>),
    Modal(Box<dyn Modal>),
}

/// Application state.
#[derive(Debug)]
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

    /// Client to communicate with the scheduler daemon
    pub scheduler_client: SchedulerClient,
}

impl State {
    pub(crate) fn new(
        properties: impl IntoIterator<Item = Property>,
        client: SchedulerClient,
    ) -> Result<Self, std::io::Error> {
        Ok(Self {
            properties: PropertyList::new(properties),
            scheduler_client: client,
            focus: Default::default(),
            error_message: Default::default(),
            small_screen: Default::default(),
            exit: Default::default(),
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
