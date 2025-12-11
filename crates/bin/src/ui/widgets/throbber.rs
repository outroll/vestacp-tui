use ratatui::{
    buffer::Buffer,
    layout::Rect,
    prelude::*,
    widgets::{Paragraph, Widget},
};

use vestacp_lite_lib::background_task_tracker::BackgroundTaskTracker;

/// A throbber widget that displays a spinner when background tasks are active.
///
/// The throbber cycles through ASCII spinner characters (|/-\) on each render,
/// but only displays when there are active background tasks being tracked.
#[derive(Debug)]
pub(crate) struct Throbber {
    /// Animation state for the spinner, cycles 0-3
    frame: u8,
    /// Reference to the background task tracker
    tracker: BackgroundTaskTracker,
}

impl Throbber {
    /// Creates a new throbber widget with the given task tracker.
    pub(crate) fn new(tracker: BackgroundTaskTracker) -> Self {
        Self { frame: 0, tracker }
    }

    /// Gets the current spinner character based on the animation frame.
    fn spinner_char(&self) -> char {
        match self.frame {
            0 => '|',
            1 => '/',
            2 => '─',
            3.. => '\\',
        }
    }
}

impl Widget for &mut Throbber {
    fn render(self, area: Rect, buf: &mut Buffer)
    where
        Self: Sized,
    {
        // Advance animation frame
        self.frame = (self.frame + 1) % 4;

        // Only show spinner if there are active background tasks
        let content = if self.tracker.has_active_tasks() {
            format!("{} ", self.spinner_char())
        } else {
            "  ".to_string()
        };

        Paragraph::new(Span::raw(content).dim()).render(area, buf);
    }
}
