use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, MouseEvent, MouseEventKind, poll};

use crate::models::Property;
use crate::scheduler::SchedulerClient;
use crate::ui::widgets::modal::{ErrorMessage, Modal};
use crate::ui::widgets::{InstanceList, Logo, PropertyList};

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
        }
    }

    pub(crate) fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let mut last_rerender = Instant::now();
        let poll_interval = Duration::from_millis(1000);
        while !self.exit {
            if poll(poll_interval)? {
                let event = event::read()?;
                // Exit early for spammy move events we don't care about
                if matches!(
                    event,
                    Event::Mouse(MouseEvent {
                        kind: MouseEventKind::Moved | MouseEventKind::Drag(..),
                        ..
                    })
                ) && last_rerender.elapsed() < poll_interval
                {
                    continue;
                }
                last_rerender = Instant::now();
                self.handle_events(&event);
            }
            terminal.draw(|frame| {
                self.draw(frame);
            })?;
        }

        Ok(())
    }
}
