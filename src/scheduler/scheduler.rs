use std::time::Duration;
/// Manages all schedules in all properties, runs as a daemon if requested
use std::time::SystemTime;

use chrono::DateTime;
use chrono::TimeZone;
use chrono::Utc;
use tracing::{error, info};

use crate::models::Property;
use crate::scheduler::SchedulerError;
use crate::scheduler::SnapshotSchedule;

/// Runtime environment for the scheduler API. Handles scheduling business logic
pub(crate) struct SchedulerRuntime {}

impl SchedulerRuntime {
    /// Check and run due schedules for all properties. Returns the next upcoming schedule if any
    pub(crate) fn process_due_schedules(
        properties: impl IntoIterator<Item = Property>,
        // TODO: We need to check if the schedule is included in the last `interval`
        interval: Duration,
    ) -> Result<usize, Box<dyn std::error::Error>> {
        let now = DateTime::<Utc>::from(SystemTime::now());
        let properties = properties.into_iter();
        let mut executed_count = 0;
        for property in properties {
            for instance in &property.instances {
                for schedule in &instance.schedules {
                    // Check if the schedule went due in the last interval
                    if schedule.period.schedule.includes(now) {
                        info!(
                            "Executing schedule: {} for {}",
                            schedule.name, schedule.container_name
                        );
                        match Self::run_snapshot(schedule) {
                            Ok(()) => {
                                info!("Schedule executed successfully: {}", schedule.name);
                                executed_count += 1;
                            }
                            Err(e) => {
                                error!("Failed to execute schedule {}: {}", schedule.name, e);
                            }
                        }
                    }
                }
            }
        }
        Ok(executed_count)
    }

    fn next_upcoming<Z>(
        time: &DateTime<Z>,
        properties: impl IntoIterator<Item = Property>,
    ) -> Option<SnapshotSchedule>
    where
        Z: TimeZone,
    {
        properties
            .into_iter()
            .flat_map(|p| {
                p.instances
                    .into_iter()
                    .flat_map(|i| i.schedules.into_iter())
            })
            .min_by_key(|s| s.period.schedule.after(time).next())
    }

    /// Actually run the incus snapshot command for a schedule
    pub(crate) fn run_snapshot(
        schedule: &crate::scheduler::schedule::SnapshotSchedule,
    ) -> Result<(), SchedulerError> {
        let container_name = &schedule.container_name;
        let expires_at = schedule.period.expiration_timestamp();
        let output = std::process::Command::new("incus")
            .args([
                "query",
                "--request", "POST",
                &format!("/1.0/instances/{container_name}/snapshots"),
                "--data", &format!(
                    r#"{{\"name\": \"scheduled-{}\",\"expires_at\": \"{}\",\"compression_algorithm\": \"gzip\",\"instance_only\": true,\"optimized_storage\": true}}"#,
                    chrono::Utc::now().format("%Y%m%d-%H%M%S"),
                    expires_at
                )
            ])
            .output()
            .map_err(|e| SchedulerError::ExecutionError(e.to_string()))?;
        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            return Err(SchedulerError::ExecutionError(error.to_string()));
        }
        Ok(())
    }
}
