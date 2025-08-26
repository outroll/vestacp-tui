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
pub(crate) struct SchedulePeriod {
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

    /// Convert cron expression to systemd calendar format
    pub(crate) fn to_systemd_calendar(&self) -> String {
        // Handle known predefined patterns first
        match self.cron_expression.as_str() {
            "0 2 * * *" => return "*-*-* 02:00:00".to_string(), // Daily 2 AM
            "0 2 * * 0" => return "Sun *-*-* 02:00:00".to_string(), // Sunday 2 AM
            "0 2 1 * *" => return "*-*-01 02:00:00".to_string(), // 1st of month 2 AM
            _ => {}                                             // Continue to dynamic parsing
        }

        // Try to parse the cron expression and convert to systemd format
        if Schedule::from_str(&self.cron_expression).is_ok() {
            // For testing, we'll create a basic conversion for common patterns
            if let Some(calendar) = self.convert_cron_to_calendar(&self.cron_expression) {
                return calendar;
            }
        }

        // Fallback to basic time extraction for testing
        warn!(
            "Custom cron expression '{}' using basic conversion for systemd calendar format.",
            self.cron_expression
        );

        if let Some(time) = self.extract_time_from_cron() {
            format!("*-*-* {time}:00")
        } else {
            warn!(
                "Custom cron expression '{}' could not be parsed for time.",
                self.cron_expression
            );
            "*-*-* 00:00:00".to_string() // Fallback to midnight
        }
    }

    /// Convert cron expression to systemd calendar format (enhanced for testing)
    fn convert_cron_to_calendar(&self, cron_expr: &str) -> Option<String> {
        let parts: Vec<&str> = cron_expr.split_whitespace().collect();
        if parts.len() != 5 {
            return None;
        }

        let (minute, hour, day, _month, weekday) =
            (parts[0], parts[1], parts[2], parts[3], parts[4]);

        // Parse time components
        let time_str = match (minute.parse::<u8>(), hour.parse::<u8>()) {
            (Ok(m), Ok(h)) if h <= 23 && m <= 59 => format!("{h:02}:{m:02}:00"),
            _ => return None, // Can't parse time
        };

        // Handle different scheduling patterns
        match (day, weekday) {
            // Specific weekday (0=Sunday, 1=Monday, etc.)
            ("*", weekday) if weekday != "*" => {
                if let Ok(wd) = weekday.parse::<u8>() {
                    let day_name = match wd {
                        0 => "Sun",
                        1 => "Mon",
                        2 => "Tue",
                        3 => "Wed",
                        4 => "Thu",
                        5 => "Fri",
                        6 => "Sat",
                        _ => return None,
                    };
                    Some(format!("{day_name} *-*-* {time_str}"))
                } else {
                    None
                }
            }
            // Specific day of month
            (day, "*") if day != "*" => {
                if let Ok(d) = day.parse::<u8>() {
                    if (1..=31).contains(&d) {
                        Some(format!("*-*-{d:02} {time_str}"))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            // Daily (both day and weekday are *)
            ("*", "*") => Some(format!("*-*-* {time_str}")),
            // Complex patterns not easily convertible
            _ => None,
        }
    }

    /// Extract time from cron expression (basic implementation)
    fn extract_time_from_cron(&self) -> Option<String> {
        let parts: Vec<&str> = self.cron_expression.split_whitespace().collect();
        if parts.len() >= 2 {
            let minute = parts[0];
            let hour = parts[1];
            if let (Ok(m), Ok(h)) = (minute.parse::<u8>(), hour.parse::<u8>())
                && h <= 23
                && m <= 59
            {
                return Some(format!("{h:02}:{m:02}"));
            }
        }
        None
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
pub(crate) struct SnapshotSchedule {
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
    /// Next scheduled run time (calculated)
    pub next_run: Option<SystemTime>,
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

        Self {
            id,
            name,
            property_domain,
            container_name,
            period,
            enabled: true,
            created_at: SystemTime::now(),
            last_run: None,
            next_run: None, // Will be calculated when schedule is created
        }
    }
}
