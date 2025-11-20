use async_trait::async_trait;
use crossterm::event::Event;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Clear};

mod help;
pub(crate) use help::Help;

mod create_property;
pub(crate) use create_property::{CreateProperty, PropertyCreationError};

mod edit_property;
pub(crate) use edit_property::EditProperty;

mod action_confirmation;
pub(crate) use action_confirmation::ActionConfirmation;

mod small_screen;
pub(crate) use small_screen::SmallScreen;

mod deployment_key;
pub(crate) use deployment_key::DeploymentKey;

mod fill_variables;
pub(crate) use fill_variables::FillVariables;

mod error_message;
pub(crate) use error_message::ErrorMessage;

mod snapshot_selection;
pub(crate) use snapshot_selection::SnapshotSelection;

mod scheduler;
pub(crate) use scheduler::SchedulerModal;

mod update_available;
pub(crate) use update_available::UpdateAvailable;

mod settings_changed;
pub(crate) use settings_changed::SettingsChanged;

mod email_prompt;

mod belljar_config_prompt;
pub(crate) use belljar_config_prompt::BelljarConfigPrompt;

mod s3_destinations;
pub(crate) use s3_destinations::S3DestinationsModal;

mod backup_manual;
pub(crate) use backup_manual::BackupManualModal;

mod backup_choice;
pub(crate) use backup_choice::BackupChoiceModal;

use crate::background_task_tracker::BackgroundTaskTracker;
use crate::scheduler::SchedulerClient;
use crate::state::Focus;
use crate::ui::widgets::PropertyList;

/// Actions that can be taken by a modal
#[derive(Debug)]
pub(crate) enum ModalAction {
    /// Keep the modal open, no action
    None,
    /// Close the modal and return to the default focus
    Close,
    /// Close this modal and focus on another element
    TransitionTo(Focus),
    /// Exit the application to apply an update
    ApplyUpdate(crate::self_update::CustomRelease),
}

/// A subset of State that modals can mutate
#[derive(Debug)]
pub(crate) struct ModalStateAccess<'a> {
    pub properties: &'a mut PropertyList,
    pub scheduler_client: &'a mut SchedulerClient,
    pub settings: &'a mut crate::models::Settings,
    pub background_task_tracker: &'a BackgroundTaskTracker,
}

/// A special kind of widget that can be rendered on top of the main UI. It,
/// however, does not implement [`Widget`] or [`StatefulWidget`], because
/// it can't know which one to implement, as it depends on the Modal's state
/// handling characteristic. Instead, a function is used to call the respective
/// render methods.
#[async_trait]
pub(crate) trait Modal: std::fmt::Debug {
    /// Handles an event for the modal widget.
    /// The event may modify the modal state, the app state or trigger some
    ///other action. Returns an action to be handled by the caller.
    #[must_use = "The returned ModalAction must be handled by the caller"]
    async fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error + Send>>;
    /// Renders the modal widget.
    ///
    /// This is not modeled as any kind of supertrait due to there being several
    /// Widget-related trait, which can be implemented on &Self and &mut Self.
    /// This dependency injection is a simple solution to the problem
    fn render_modal(&mut self, f: &mut Frame);

    /// Returns the area of the modal widget, based on the given area.
    fn popup_area(&self, area: Rect) -> Rect;

    fn get_cursor_position(&self, _area: Rect) -> Option<Position> {
        None
    }
}

/// Renders a modal block with a cleared background. Returns the area inside
/// the block
fn modal_block(area: Rect, block: Block, buf: &mut Buffer) -> Rect {
    Clear.render(area, buf);
    let inner_area = block.inner(area);
    block.render(area, buf);
    inner_area
}
