//! A scheduler module for managing snapshot schedules.
//!
//! The scheduler should be able to schedule tasks (prominently snapshot creation and deletion)
//! even when the application is closed or across reboots. This means it will
//! configure system schedulers like systemd timers or cron jobs to do the work
//! (mostly Incus commands).
//!
//! Systemd timers are currently the primary method
//! of scheduling tasks in this module due to being easier to debug and being
//! clearer in meaning, although cron-like syntax is so ubiquitous that it may be
//! worth supporting in the future.

pub(crate) mod sched;
pub(crate) mod systemd;

use serde::{Deserialize, Serialize};
use tracing::error;

// Re-export schedule types for convenience
pub(crate) use sched::SnapshotSchedule;

/// Platform-specific scheduler types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum SchedulerPlatform {
    Systemd,
}

/// Errors that can occur during scheduler operations
#[derive(Debug, thiserror::Error)]
pub(crate) enum SchedulerError {
    #[error("Systemd is not available on this system")]
    SystemdNotAvailable,

    #[error("Failed to create systemd service file: {0}")]
    SystemdServiceCreation(#[from] std::io::Error),

    #[error("Systemd command failed: {0}")]
    SystemdCommand(String),

    #[error("Invalid cron expression: {0}")]
    InvalidCronExpression(String),

    #[error("Schedule not found: {0}")]
    ScheduleNotFound(String),

    #[error("Configuration error: {0}")]
    Config(#[from] crate::models::PersistencyError),

    #[error("Unsupported platform: {0:?}")]
    UnsupportedPlatform(SchedulerPlatform),
}

/// Trait for different scheduler backend implementations
pub(crate) trait SchedulerBackend {
    /// Create a new snapshot schedule
    fn create_schedule(&self, schedule: &SnapshotSchedule) -> Result<(), SchedulerError>;

    /// Update an existing schedule
    fn update_schedule(&self, schedule: &SnapshotSchedule) -> Result<(), SchedulerError>;

    /// Delete a schedule by ID
    fn delete_schedule(&self, schedule_id: &str) -> Result<(), SchedulerError>;

    /// List all schedule IDs managed by this backend
    fn list_schedules(&self) -> Result<Vec<String>, SchedulerError>;

    /// Get detailed information about a specific schedule
    fn get_schedule(&self, schedule_id: &str) -> Result<Option<SnapshotSchedule>, SchedulerError>;

    /// List schedules for a specific container
    fn list_schedules_for_container(
        &self,
        property_domain: &str,
        container_name: &str,
    ) -> Result<Vec<SnapshotSchedule>, SchedulerError>;

    /// Check if this scheduler backend is available on the current system
    fn is_available(&self) -> bool;
}

/// Detect which scheduler platform is available
fn detect_platform() -> SchedulerPlatform {
    if systemd::SystemdScheduler::is_available() {
        SchedulerPlatform::Systemd
    } else {
        // For now, only systemd is supported
        // TODO: check for other platforms
        error!("Unsupported scheduler platform. Defaulting to Systemd.");
        SchedulerPlatform::Systemd
    }
}

/// Create a new scheduler backend, auto-detecting the platform
pub(crate) fn new_scheduler() -> Result<Box<dyn SchedulerBackend>, SchedulerError> {
    let platform = detect_platform();
    match platform {
        SchedulerPlatform::Systemd => Ok(Box::new(systemd::SystemdScheduler::new()?)),
    }
}
