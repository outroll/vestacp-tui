use std::future::Future;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::layout::Rect;

use vestacp_tui_lib::background_task_tracker::BackgroundTaskTracker;
use vestacp_tui_lib::models::{AutoUpdateSetting, Property, Settings};

use crate::event_handler::{EventHandler, EventKind};
use crate::ui::widgets::modal::{Modal, PopupMessage};
use crate::ui::widgets::{InstanceTable, Logo, PaginatedMenu, PropertyList, Throbber};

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
    pub instances: InstanceTable,
    /// An active popup message (error or success)
    pub popup_message: Option<PopupMessage>,

    /// Flag informing that the user's screen may be too small.
    pub small_screen: bool,
    /// Indicates whether the application should exit.
    /// This is set to true when the user wants to exit the application.
    pub exit: bool,

    /// Logo to be displayed at the top of the UI
    /// It has state to indicate internal status to the user
    pub logo: Logo,

    /// Throbber widget to indicate background task activity
    pub(crate) throbber: Throbber,

    /// Paginated menu widget displayed in the header
    pub(crate) menu: Option<PaginatedMenu<'static>>,

    /// Application settings
    pub settings: Settings,

    /// Pending update to apply (will exit and update if Some)
    pub(crate) pending_update: Option<vestacp_tui_lib::self_update::CustomRelease>,

    /// Tracks active background tasks for UI feedback
    pub(crate) background_task_tracker: BackgroundTaskTracker,

    /// Scroll offset for the instance details panel
    pub(crate) instance_details_scroll: u16,

    /// Area of the instance details panel for mouse event detection
    pub(crate) instance_details_area: Rect,
}

impl State {
    pub(crate) fn new(properties: impl IntoIterator<Item = Property>, settings: Settings) -> Self {
        let properties = PropertyList::new(properties);
        let background_task_tracker = BackgroundTaskTracker::new();
        Self {
            instances: InstanceTable::new(properties.selected().cloned()),
            properties,
            settings,
            focus: Focus::default(),
            popup_message: None,
            small_screen: false,
            logo: Logo::default(),
            throbber: Throbber::new(background_task_tracker.clone()),
            menu: None,
            exit: false,
            pending_update: None,
            background_task_tracker,
            instance_details_scroll: 0,
            instance_details_area: Rect::default(),
        }
    }

    /// Spawns a tracked background task that automatically updates the throbber.
    ///
    /// The task will be tracked until the returned future completes, providing
    /// visual feedback to the user via the throbber widget.
    pub(crate) fn spawn_tracked<F>(&self, future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.background_task_tracker.spawn(future)
    }

    pub(crate) async fn run(&mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        let tick_rate = Duration::from_millis(100);

        let mut event_handler = EventHandler::new(tick_rate);
        let event_sender = event_handler.sender();

        // Check for updates in the background based on settings
        if self.settings.autoupdate != AutoUpdateSetting::Never {
            let sender = event_sender.clone();
            self.spawn_tracked(async move {
                if let Ok(Some(release)) = vestacp_tui_lib::self_update::check_for_update().await {
                    let _ = sender.send(EventKind::UpdateAvailable(release));
                }
            });
        }

        while !self.exit {
            let event = event_handler.next().await?;

            match event {
                EventKind::Interaction(event) => {
                    self.handle_event(&event, event_sender.clone()).await;
                }
                EventKind::Tick => {
                    // Tick events trigger state updates (reload from disk, query Incus)
                }
                EventKind::Error(err) => {
                    self.popup_message = Some(PopupMessage::error(err));
                    self.exit = true;
                }
                EventKind::UpdateAvailable(release) => {
                    match self.settings.autoupdate {
                        AutoUpdateSetting::Always => {
                            // Immediately apply update without prompting
                            tracing::info!(
                                "Auto-update set to Always, applying update immediately"
                            );
                            self.pending_update = Some(release);
                            self.exit = true;
                        }
                        AutoUpdateSetting::Prompt => {
                            // Show modal to ask user
                            self.focus = Focus::Modal(Box::new(
                                crate::ui::widgets::modal::UpdateAvailable::new(release),
                            ));
                        }
                        AutoUpdateSetting::Never => {
                            // Should never reach here, but handle it anyway
                            tracing::warn!("Update available but autoupdate is set to Never");
                        }
                    }
                }
                EventKind::S3TestResult(result) => match result {
                    Ok(()) => {
                        tracing::info!("S3 connection test successful");
                        self.popup_message =
                            Some(PopupMessage::success("S3 connection test successful!"));
                    }
                    Err(err) => {
                        tracing::error!(error = %err, "S3 connection test failed");
                        self.popup_message = Some(PopupMessage::error(err));
                    }
                },
                EventKind::BackupResult(result) => match result {
                    Ok(msg) => {
                        tracing::info!("Backup operation completed: {}", msg);
                        self.popup_message = Some(PopupMessage::success(msg));
                    }
                    Err(err) => {
                        tracing::error!(error = %err, "Backup operation failed");
                        self.popup_message = Some(PopupMessage::error(err));
                    }
                },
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
    ///
    /// Reloads properties and settings from disk, and updates instance status from Incus.
    async fn update(&mut self) {
        // Reload properties and settings from disk
        match vestacp_tui_lib::persistence::load().await {
            Ok((properties, settings)) => {
                self.properties.reload(properties);
                self.settings = settings;
            }
            Err(err) => {
                tracing::error!(error = %err, "Failed to reload properties and settings");
                self.popup_message = Some(PopupMessage::error(err.to_string()));
            }
        }

        // Update instance list if the selected property changed
        if self.instances.property.as_ref() != self.properties.selected() {
            self.instances = InstanceTable::new(self.properties.selected().cloned());
        }
        // Update the property status cache from Incus
        self.properties.update().await;
        // Update the instance status cache from Incus
        self.instances.update().await;
    }
}
