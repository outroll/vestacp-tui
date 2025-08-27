//! Schedule data structures and period configurations.
//!
//! This module contains the core data types for representing snapshot schedules
//! and their timing configurations, separate from the actual scheduler implementations.

use std::str::FromStr;
use std::time::{Duration, SystemTime};

use cron::Schedule;
use serde::{Deserialize, Serialize};
use tracing::warn;

/// Schedule period configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulePeriod {
    /// Cron expression for when to run
    pub cron_expression: String,
    /// How many days after creation the snapshot should expire
    pub expire_days: u32,
    /// Human-readable description of the schedule
    pub description: String,
}

impl SchedulePeriod {
    /// Monthly schedule - runs on 1st of each month at 2 AM, expires after 3 months (90 days)
    pub(crate) fn monthly() -> Self {
        Self {
            cron_expression: "0 2 1 * *".to_string(),
            expire_days: 90,
            description: "Monthly (1st at 2 AM, expires in 3 months)".to_string(),
        }
    }

    /// Weekly schedule - runs every Sunday at 2 AM, expires after 3 weeks (21 days)
    pub(crate) fn weekly() -> Self {
        Self {
            cron_expression: "0 2 * * 0".to_string(),
            expire_days: 21,
            description: "Weekly (Sunday at 2 AM, expires in 3 weeks)".to_string(),
        }
    }

    /// Daily schedule - runs every day at 2 AM, expires after 7 days
    pub(crate) fn daily() -> Self {
        Self {
            cron_expression: "0 2 * * *".to_string(),
            expire_days: 7,
            description: "Daily (2 AM, expires in 7 days)".to_string(),
        }
    }

    /// Custom schedule with user-defined cron expression and expiry
    pub(crate) fn custom(cron_expression: String, expire_days: u32) -> Self {
        // Validate the cron expression
        if let Err(e) = Self::validate_cron_expression(&cron_expression) {
            warn!(
                "Invalid cron expression '{}': {}. Using as-is for testing.",
                cron_expression, e
            );
        }

        Self {
            cron_expression,
            expire_days,
            description: format!("Custom (expires in {expire_days} days)"),
        }
    }

    /// Validate a cron expression format
    pub(crate) fn validate_cron_expression(expr: &str) -> Result<(), String> {
        if expr.trim().is_empty() {
            return Err("Cron expression cannot be empty".to_string());
        }

        let parts: Vec<&str> = expr.split_whitespace().collect();
        if parts.len() != 5 {
            return Err(format!(
                "Cron expression must have exactly 5 fields (minute hour day month weekday), got {}",
                parts.len()
            ));
        }

        // Try to parse using the cron crate
        match Schedule::from_str(expr) {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("Invalid cron syntax: {e}")),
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

/// A configured snapshot schedule
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub created_at: SystemTime,
    /// Last time this schedule ran (if ever)
    pub last_run: Option<SystemTime>,
    /// Next scheduled run time (required)
    pub next_run: SystemTime,
}

impl SnapshotSchedule {
    /// Create a new snapshot schedule
    pub(crate) fn new(
        name: String,
        property_domain: String,
        container_name: String,
        period: SchedulePeriod,
    ) -> Self {
        let timestamp = chrono::Utc::now().timestamp();
        let id = format!(
            "{}_{}_{}_{}",
            property_domain.replace('.', "_"),
            container_name.replace('-', "_"),
            period.description.replace(' ', "_").to_lowercase(),
            timestamp
        );

        // Calculate initial next_run time based on cron expression
        let schedule = cron::Schedule::from_str(&period.cron_expression)
            .expect("Invalid cron expression for schedule");
        let next = schedule
            .upcoming(chrono::Utc)
            .next()
            .expect("Could not calculate next run time");
        let next_run = std::time::SystemTime::from(next);

        Self {
            id,
            name,
            property_domain,
            container_name,
            period,
            enabled: true,
            created_at: SystemTime::now(),
            last_run: None,
            next_run,
        }
    }

    /// Check if this schedule is due to run
    pub(crate) fn is_due(&self) -> bool {
        self.enabled && self.next_run <= SystemTime::now()
    }

    /// Create a new snapshot schedule with a specified ID
    pub(crate) fn new_with_id(
        name: String,
        property_domain: String,
        container_name: String,
        period: SchedulePeriod,
        id: String,
    ) -> Self {
        // Calculate initial next_run time based on cron expression
        let schedule = cron::Schedule::from_str(&period.cron_expression)
            .expect("Invalid cron expression for schedule");
        let next = schedule
            .upcoming(chrono::Utc)
            .next()
            .expect("Could not calculate next run time");
        let next_run = std::time::SystemTime::from(next);

        Self {
            id,
            name,
            property_domain,
            container_name,
            period,
            enabled: true,
            created_at: SystemTime::now(),
            last_run: None,
            next_run,
        }
    }

    /// Update the next run time after execution
    pub(crate) fn update_next_run(&mut self) {
        if let Ok(schedule) = cron::Schedule::from_str(&self.period.cron_expression) {
            if let Some(next) = schedule.upcoming(chrono::Utc).next() {
                self.next_run = SystemTime::from(next);
            } else {
                // If we can't calculate next run, disable the schedule
                self.enabled = false;
            }
        } else {
            // If cron expression is invalid, disable the schedule
            self.enabled = false;
        }

        // Update last run time
        self.last_run = Some(SystemTime::now());
    }
}
