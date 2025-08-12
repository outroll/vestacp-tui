//! Utility functions and types for the application.

use std::process::Command;

pub(crate) fn command_to_vec(cmd: &Command) -> Vec<String> {
    let mut result = Vec::new();
    result.push(cmd.get_program().to_string_lossy().to_string());
    result.extend(cmd.get_args().map(|arg| arg.to_string_lossy().to_string()));
    result
}

/// A cursor to navigate through a list of items.
#[derive(Debug, Clone)]
pub struct Cursor<T>
where
    T: std::fmt::Debug,
{
    /// The items to navigate through.
    pub items: Vec<T>,
    pos: usize,
}

impl<T> Cursor<T>
where
    T: std::fmt::Debug,
{
    /// Creates a new cursor with the given items.
    pub fn new<I>(items: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self {
            items: items.into_iter().collect(),
            pos: 0,
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<&T> {
        self.items.get(self.pos)
    }

    pub fn next(&mut self) -> Option<&T> {
        if self.pos < self.items.len().saturating_sub(1) {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<&T> {
        if self.pos > 0 {
            self.pos = self.pos.saturating_sub(1);
            self.current()
        } else {
            None
        }
    }

    #[must_use]
    pub fn peek_next(&self) -> Option<&T> {
        self.items.get(self.pos + 1)
    }

    #[must_use]
    pub fn peek_previous(&self) -> Option<&T> {
        self.items.get(self.pos.wrapping_sub(1))
    }
}
