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

    /// Client to communicate with the scheduler daemon
    pub scheduler_client: SchedulerClient,
}

impl State {
    pub(crate) fn new(properties: impl IntoIterator<Item = Property>) -> Self {
        Self {
            properties: PropertyList::new(properties),
            ..Default::default()
        }
    }

    pub(crate) fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let mut frame_counter: u8 = 0;
        while !self.exit {
            terminal.draw(|frame| self.draw(frame))?;
            self.handle_events(Duration::from_millis(1000))?;

            // Check snapshot completion status periodically.
            // Every 10 frames is a good interval to avoid performance issues.
            if frame_counter == 0 {
                self.check_snapshot_completion();
                // Update ContainerList property if it's currently focused
                if let Focus::Containers(containerlist) = &mut self.focus
                    && let Some(property) = self.properties.selected()
                {
                    containerlist.update_property(Some(property.clone()));
                }
            }
            frame_counter = frame_counter.wrapping_add(1) % 10;
        }

        Ok(())
    }

    /// Checks snapshot completion for all properties.
    /// This should be called periodically to update snapshot status.
    fn check_snapshot_completion(&mut self) {
        for property in &mut self.properties.list {
            property.check_snapshot_completion();
            property.check_restore_completion();
        }
    }
}
