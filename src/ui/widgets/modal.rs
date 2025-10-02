use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
use tokio::task::JoinHandle;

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
}

/// A subset of State that modals can mutate
#[derive(Debug)]
pub(crate) struct ModalStateAccess<'a> {
    pub properties: &'a mut PropertyList,
    pub scheduler_client: &'a mut SchedulerClient,
    pub background_activity_count: Arc<AtomicUsize>,
}

/// RAII guard that automatically decrements the background activity counter when dropped.
/// This ensures that background activities are properly tracked even if the task panics
/// or is cancelled.
struct ActivityGuard(Arc<AtomicUsize>);

impl ActivityGuard {
    /// Create a new `ActivityGuard` and increment the counter
    #[must_use = "The returned ActivityGuard must be kept until the activity is done"]
    pub(crate) fn new(counter: Arc<AtomicUsize>) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl ModalStateAccess<'_> {
    /// Spawn a task that is automatically tracked in the background activity counter.
    /// Returns a `JoinHandle` that can be used to await or cancel the task.
    pub(crate) fn spawn_guarded_task<F, T>(&self, future: F) -> JoinHandle<T>
    where
        F: Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let counter = self.background_activity_count.clone();
        tokio::spawn(async move {
            let _guard = ActivityGuard::new(counter);
            future.await
        })
    }
}

/// A special kind of widget that can be rendered on top of the main UI. It,
/// however, does not implement [`Widget`] or [`StatefulWidget`], because
/// it can't know which one to implement, as it depends on the Modal's state
/// handling characteristic. Instead, a function is used to call the respective
/// render methods.
pub(crate) trait Modal: std::fmt::Debug {
    /// Handles an event for the modal widget.
    /// The event may modify the modal state, the app state or trigger some
    ///other action. Returns an action to be handled by the caller.
    #[must_use = "The returned ModalAction must be handled by the caller"]
    fn handle_event(
        &mut self,
        event: &Event,
        state: &mut ModalStateAccess,
    ) -> Result<ModalAction, Box<dyn std::error::Error>>;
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
