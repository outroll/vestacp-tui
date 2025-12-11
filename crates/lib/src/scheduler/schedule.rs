//! Schedule data structures and period configurations.
//!
//! This module contains the core data types for representing snapshot schedules
//! and their timing configurations, separate from the actual scheduler implementations.

use std::str::FromStr as _;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::models::BackupDestination;

/// Schedule period configuration
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Schedule {
    /// Cron expression for when to run
    pub cron: cron::Schedule,
    /// How many days after creation the snapshot should expire
    pub expire_days: u64,
    /// Human-readable description of the schedule
    pub description: String,
    /// Whether this is a custom schedule (true) or a predefined one (false)
    pub is_custom: bool,
}

impl Schedule {
    /// Monthly schedule - runs on 1st of each month at 2 AM, expires after 3 months (90 days).
    ///
    /// # Panics
    ///
    /// Panics if the hardcoded cron expression is invalid (should never happen).
    #[must_use]
    pub fn monthly() -> Self {
        Self {
            cron: cron::Schedule::from_str("0 0 2 1 * * *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 90,
            description: "Monthly (1st at 2 AM, expires in 3 months)".to_string(),
            is_custom: false,
        }
    }

    /// Weekly schedule - runs every Thursday at 2 AM, expires after 3 weeks (21 days).
    ///
    /// # Panics
    ///
    /// Panics if the hardcoded cron expression is invalid (should never happen).
    #[must_use]
    pub fn weekly() -> Self {
        Self {
            cron: cron::Schedule::from_str("0 0 2 * * THU *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 21,
            description: "Weekly (Sunday at 2 AM, expires in 3 weeks)".to_string(),
            is_custom: false,
        }
    }

    /// Daily schedule - runs every day at 2 AM, expires after 7 days.
    ///
    /// # Panics
    ///
    /// Panics if the hardcoded cron expression is invalid (should never happen).
    #[must_use]
    pub fn daily() -> Self {
        Self {
            cron: cron::Schedule::from_str("0 0 2 * * * *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 7,
            description: "Daily (2 AM, expires in 7 days)".to_string(),
            is_custom: false,
        }
    }

    /// Custom schedule with user-defined cron expression and expiry
    #[must_use]
    pub fn custom(cron: cron::Schedule, expire_days: u64) -> Self {
        Self {
            cron,
            expire_days,
            description: format!("Custom (expires in {expire_days} days)"),
            is_custom: true,
        }
    }

    /// Get expiration timestamp for a snapshot created now
    #[must_use]
    pub fn expiration_timestamp(&self) -> String {
        let now = SystemTime::now();
        let expire_duration = Duration::from_secs(self.expire_days * 24 * 3600);
        let expire_time = now + expire_duration;

        // Convert to ISO 8601 format that incus expects
        let datetime = DateTime::<Utc>::from(expire_time);
        datetime.to_rfc3339()
    }
}

/// A configured snapshot schedule.
/// Contains metadata about the schedule and the schedule period itself
#[derive(Debug, Clone, Serialize, Deserialize, Eq)]
pub struct InstanceSchedule {
    /// Unique identifier for this schedule
    pub id: String,
    /// Human-readable name for the schedule
    pub name: String,
    /// Name of the specific container to snapshot
    pub instance_name: String,
    /// When and how often to run snapshots
    pub schedule: Schedule,
    /// Whether this schedule is currently active
    pub enabled: bool,
    /// When this schedule was created
    pub created_at: DateTime<Utc>,
    /// Where to store the backup/snapshot (defaults to `LocalSnapshot` for backwards compatibility)
    #[serde(default)]
    pub destination: BackupDestination,
}

impl PartialEq for InstanceSchedule {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::hash::Hash for InstanceSchedule {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl InstanceSchedule {
    /// Create a new snapshot schedule with a specified ID
    #[must_use]
    pub fn new_with_id(
        name: String,
        instance_name: String,
        period: Schedule,
        destination: BackupDestination,
        id: String,
    ) -> Self {
        Self {
            id,
            name,
            instance_name,
            schedule: period,
            enabled: true,
            created_at: SystemTime::now().into(),
            destination,
        }
    }

    /// Create a new snapshot schedule
    #[must_use]
    pub fn new(
        name: String,
        property_domain: &str,
        instance_name: String,
        period: Schedule,
        destination: BackupDestination,
    ) -> Self {
        let timestamp = Utc::now().timestamp();
        let id = format!(
            "{}_{}_{}_{}",
            property_domain.replace('.', "_"),
            instance_name.replace('-', "_"),
            period.description.replace(' ', "_").to_lowercase(),
            timestamp
        );
        Self::new_with_id(name, instance_name, period, destination, id)
    }

    /// Returns the next scheduled time after the given time.
    #[must_use]
    pub fn next_upcoming_time(&self, time: &DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.schedule.cron.after(time).next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that the hardcoded cron expressions are valid and program won't
    /// panic when evaluating
    #[test]
    fn test_hardcoded_cron() {
        let _ = Schedule::weekly();
        let _ = Schedule::monthly();
        let _ = Schedule::daily();
    }
}
