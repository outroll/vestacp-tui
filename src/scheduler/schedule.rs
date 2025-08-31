//! Schedule data structures and period configurations.
//!
//! This module contains the core data types for representing snapshot schedules
//! and their timing configurations, separate from the actual scheduler implementations.

use std::str::FromStr as _;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use cron::Schedule;
use serde::{Deserialize, Serialize};
use tracing::error;

/// Schedule period configuration
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SchedulePeriod {
    /// Cron expression for when to run
    pub schedule: Schedule,
    /// How many days after creation the snapshot should expire
    pub expire_days: u32,
    /// Human-readable description of the schedule
    pub description: String,
    /// Whether this is a custom schedule (true) or a predefined one (false)
    pub is_custom: bool,
}

impl SchedulePeriod {
    /// Monthly schedule - runs on 1st of each month at 2 AM, expires after 3 months (90 days)
    pub(crate) fn monthly() -> Self {
        Self {
            schedule: Schedule::from_str("0 0 2 1 * * *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 90,
            description: "Monthly (1st at 2 AM, expires in 3 months)".to_string(),
            is_custom: false,
        }
    }

    /// Weekly schedule - runs every Sunday at 2 AM, expires after 3 weeks (21 days)
    pub(crate) fn weekly() -> Self {
        Self {
            schedule: Schedule::from_str("0 0 2 * * THU *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 21,
            description: "Weekly (Sunday at 2 AM, expires in 3 weeks)".to_string(),
            is_custom: false,
        }
    }

    /// Daily schedule - runs every day at 2 AM, expires after 7 days
    pub(crate) fn daily() -> Self {
        Self {
            schedule: Schedule::from_str("0 0 2 * * * *")
                .expect("Invalid hardcoded cron expression"),
            expire_days: 7,
            description: "Daily (2 AM, expires in 7 days)".to_string(),
            is_custom: false,
        }
    }

    /// Custom schedule with user-defined cron expression and expiry
    pub(crate) fn custom(
        cron_expression: &str,
        expire_days: u32,
    ) -> Result<Self, impl std::error::Error + use<>> {
        match Schedule::from_str(cron_expression) {
            Ok(schedule) => Ok(Self {
                schedule,
                expire_days,
                description: format!("Custom (expires in {expire_days} days)"),
                is_custom: true,
            }),
            Err(err) => {
                error!(?err, "Invalid cron expression '{}'", cron_expression);
                Err(err)
            }
        }
    }

    /// Get expiration timestamp for a snapshot created now
    pub(crate) fn expiration_timestamp(&self) -> String {
        let now = SystemTime::now();
        let expire_duration = Duration::from_secs(u64::from(self.expire_days) * 24 * 3600);
        let expire_time = now + expire_duration;

        // Convert to ISO 8601 format that incus expects
        let epoch_secs = expire_time
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        // Format as ISO 8601 timestamp using chrono
        let timestamp = i64::try_from(epoch_secs).unwrap_or(i64::MAX);
        chrono::DateTime::from_timestamp(timestamp, 0)
            .unwrap_or_default()
            .format("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
    }
}

/// A configured snapshot schedule.
/// Contains metadata about the schedule and the schedule period itself
#[derive(Debug, Clone, Serialize, Deserialize, Eq)]
pub struct SnapshotSchedule {
    /// Unique identifier for this schedule
    pub id: String,
    /// Human-readable name for the schedule
    pub name: String,
    /// Domain of the property this schedule applies to
    pub property_domain: String,
    /// Name of the specific container to snapshot
    pub container_name: String,
    /// When and how often to run snapshots
    pub period: SchedulePeriod,
    /// Whether this schedule is currently active
    pub enabled: bool,
    /// When this schedule was created
    pub created_at: DateTime<Utc>,
}

impl PartialEq for SnapshotSchedule {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::hash::Hash for SnapshotSchedule {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl SnapshotSchedule {
    /// Create a new snapshot schedule with a specified ID
    pub(crate) fn new_with_id(
        name: String,
        property_domain: String,
        container_name: String,
        period: SchedulePeriod,
        id: String,
    ) -> Self {
        Self {
            id,
            name,
            property_domain,
            container_name,
            period,
            enabled: true,
            created_at: SystemTime::now().into(),
        }
    }

    /// Create a new snapshot schedule
    pub(crate) fn new(
        name: String,
        property_domain: String,
        container_name: String,
        period: SchedulePeriod,
    ) -> Self {
        let timestamp = Utc::now().timestamp();
        let id = format!(
            "{}_{}_{}_{}",
            property_domain.replace('.', "_"),
            container_name.replace('-', "_"),
            period.description.replace(' ', "_").to_lowercase(),
            timestamp
        );
        Self::new_with_id(name, property_domain, container_name, period, id)
    }

    /// Check if this schedule is due to run
    pub(crate) fn is_due(&self) -> bool {
        self.is_due_in(SystemTime::now())
    }

    pub(crate) fn is_due_in(&self, time: SystemTime) -> bool {
        if !self.enabled {
            return false;
        }

        let Some(next) = self.next_run_time() else {
            return false;
        };
        // Check if the next run time is in the past (meaning it's due now)
        next <= time
    }

    /// Get the next run time calculated from the cron expression
    pub(crate) fn next_run_time(&self) -> Option<SystemTime> {
        self.period
            .schedule
            .upcoming(chrono::Utc)
            .next()
            .map(SystemTime::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that the hardcoded cron expressions are valid and program won't
    /// panic when evaluating
    #[test]
    fn test_hardcoded_cron() {
        SchedulePeriod::weekly();
        SchedulePeriod::monthly();
        SchedulePeriod::daily();
    }
}
