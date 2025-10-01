//! Utility functions and types for the application.

/// Utility function to get current timestamp in seconds since UNIX epoch
pub(crate) fn current_timestamp() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Converts a Command to a vector of strings for logging/debugging.
///
/// This helper function extracts the program name and arguments from a Command
/// for use in error messages and logging.
///
/// # Examples
///
/// ```
/// # use std::process::Command;
/// # use vestacp_lite::util::command_to_vec;
/// let mut cmd = Command::new("incus");
/// cmd.arg("list").arg("--format=json");
///
/// let cmd_vec = command_to_vec(&cmd);
/// assert_eq!(cmd_vec, vec!["incus", "list", "--format=json"]);
/// ```
pub(crate) fn command_to_vec<T: CommandLike>(cmd: &T) -> Vec<String> {
    std::iter::once(cmd.get_program().to_string_lossy())
        .chain(cmd.get_args().map(|arg| arg.to_string_lossy()))
        .map(|s| s.to_string())
        .collect()
}

/// Trait for command-like types that can provide program and args info
pub(crate) trait CommandLike {
    fn get_program(&self) -> &std::ffi::OsStr;
    fn get_args(&self) -> Box<dyn Iterator<Item = &std::ffi::OsStr> + '_>;
}

impl CommandLike for std::process::Command {
    fn get_program(&self) -> &std::ffi::OsStr {
        self.get_program()
    }

    fn get_args(&self) -> Box<dyn Iterator<Item = &std::ffi::OsStr> + '_> {
        Box::new(self.get_args())
    }
}

impl CommandLike for tokio::process::Command {
    fn get_program(&self) -> &std::ffi::OsStr {
        self.as_std().get_program()
    }

    fn get_args(&self) -> Box<dyn Iterator<Item = &std::ffi::OsStr> + '_> {
        Box::new(self.as_std().get_args())
    }
}

/// A cursor for navigating through a list of items.
///
/// This utility provides a simple way to navigate forward and backward through
/// a list while keeping track of the current position. It's commonly used in
/// TUI applications for list selection.
///
/// # Examples
///
/// ```
/// # use vestacp_lite::util::Cursor;
/// let items = vec!["apple", "banana", "cherry"];
/// let mut cursor = Cursor::new(items);
///
/// assert_eq!(cursor.current(), Some(&"apple"));
/// assert_eq!(cursor.next(), Some(&"banana"));
/// assert_eq!(cursor.previous(), Some(&"apple"));
/// ```
#[derive(Debug, Clone)]
pub struct Cursor<T>
where
    T: std::fmt::Debug,
{
    /// The items to navigate through.
    items: Vec<T>,
    /// Current position in the list (0-indexed)
    current_position: usize,
}

impl<T> Cursor<T>
where
    T: std::fmt::Debug,
{
    /// Creates a new cursor with the given items.
    ///
    /// The cursor starts at position 0 (the first item).
    ///
    /// # Examples
    ///
    /// ```
    /// # use vestacp_lite::util::Cursor;
    /// let cursor = Cursor::new(vec![1, 2, 3]);
    /// assert_eq!(cursor.current(), Some(&1));
    /// ```
    pub fn new<I>(items: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self {
            items: items.into_iter().collect(),
            current_position: 0,
        }
    }

    /// Returns a reference to the items.
    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Returns a mutable reference to the items.
    #[must_use]
    pub fn items_mut(&mut self) -> &mut [T] {
        &mut self.items
    }

    /// Returns the current item, or None if the list is empty.
    #[must_use]
    pub fn current(&self) -> Option<&T> {
        self.items.get(self.current_position)
    }

    /// Moves to the next item and returns it, or None if at the end.
    #[allow(clippy::should_implement_trait)]
    pub fn move_next(&mut self) -> Option<&T> {
        if self.current_position < self.items.len().saturating_sub(1) {
            self.current_position += 1;
        }
        self.current()
    }

    /// Moves to the previous item and returns it, or None if at the beginning.
    pub fn move_previous(&mut self) -> Option<&T> {
        if self.current_position > 0 {
            self.current_position = self.current_position.saturating_sub(1);
        }
        self.current()
    }

    /// Returns the next item without moving the cursor, or None if at the end.
    #[must_use]
    pub fn peek_next(&self) -> Option<&T> {
        self.items.get(self.current_position + 1)
    }

    /// Returns the previous item without moving the cursor, or None if at the beginning.
    #[must_use]
    pub fn peek_previous(&self) -> Option<&T> {
        if self.current_position == 0 {
            None
        } else {
            self.items.get(self.current_position - 1)
        }
    }
}
