use std::time::Duration;

use ratatui::DefaultTerminal;

use crate::event_handler::{EventHandler, EventKind};
use crate::models::Property;
use crate::scheduler::SchedulerClient;
use crate::ui::widgets::modal::{ErrorMessage, Modal, ModalStateAccess};
use crate::ui::widgets::{InstanceList, Logo, PropertyList};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Default)]
pub(crate) enum Focus {
    #[default]
    Properties,
    Instances,
    Modal(Box<dyn Modal>),
}

/// Application state.
#[derive(Debug)]
pub(crate) struct State {
    /// Which part of the UI is currently focused.
    pub(crate) focus: Focus,
    /// List of properties (containers) managed by the app.
    pub properties: PropertyList,
    /// List of instances (containers) managed by the app.
    pub instances: InstanceList,
    /// An active error message
    pub error_message: Option<ErrorMessage>,

    /// Flag informing that the user's screen may be too small.
    pub small_screen: bool,
    /// Indicates whether the application should exit.
    /// This is set to true when the user wants to exit the application.
    pub exit: bool,

    /// Logo to be displayed at the top of the UI
    /// It has state to indicate internal status to the user
    pub logo: Logo,

    /// Tracks the number of background activities (for spinner)
    pub background_activity_count: Arc<AtomicUsize>,

    /// Client to communicate with the scheduler daemon
    pub scheduler_client: SchedulerClient,
}

impl State {
    pub(crate) fn new(
        properties: impl IntoIterator<Item = Property>,
        client: SchedulerClient,
    ) -> Self {
        let properties = PropertyList::new(properties);
        Self {
            instances: InstanceList::new(properties.selected().cloned()),
            properties,
            scheduler_client: client,
            focus: Focus::default(),
            error_message: None,
            small_screen: false,
            logo: Logo::default(),
            exit: false,
            background_activity_count: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub(crate) async fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let tick_rate = Duration::from_millis(100);

        let mut event_handler = EventHandler::new(tick_rate);

        while !self.exit {
            let event = event_handler.next().await?;

            match event {
                EventKind::Interaction(event) => {
                    self.handle_event(&event).await;
                }
                EventKind::Tick => {}
                EventKind::Error(err) => {
                    self.error_message = Some(ErrorMessage(Box::new(std::io::Error::other(err))));
                    self.exit = true;
                }
            }

            self.update().await;
            // Redraw the UI
            terminal.draw(|frame| {
                self.draw(frame);
            })?;
        }

        Ok(())
    }

    /// Update the application state.
    async fn update(&mut self) {
        if self.instances.property.as_ref() != self.properties.selected() {
            self.instances = InstanceList::new(self.properties.selected().cloned());
        }
        // Update the instance status cache
        self.instances.update().await;
    }

    /// Check if any background activity is ongoing
    pub(crate) fn is_background_activity(&self) -> bool {
        self.background_activity_count.load(Ordering::SeqCst) > 0
    }

    pub(crate) fn make_state_access(&mut self) -> ModalStateAccess {
        ModalStateAccess {
            properties: &mut self.properties,
            scheduler_client: &mut self.scheduler_client,
            background_activity_count: self.background_activity_count.clone(),
        }
    }
}
