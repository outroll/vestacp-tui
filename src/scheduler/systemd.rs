use std::fs;
use std::path::PathBuf;
use std::process::Command;

use tracing::info;

use crate::scheduler::{SchedulerError, sched::SnapshotSchedule};

use super::SchedulerBackend;

/// Systemd user service scheduler implementation
pub(crate) struct SystemdScheduler {
    /// Directory where user service files are stored
    service_dir: PathBuf,
}

impl SystemdScheduler {
    /// Create a new systemd scheduler instance
    pub(crate) fn new() -> Result<Self, SchedulerError> {
        if !Self::is_available() {
            return Err(SchedulerError::SystemdNotAvailable);
        }

        let home = std::env::var("HOME").map_err(|_| SchedulerError::SystemdNotAvailable)?;
        let service_dir = PathBuf::from(format!("{home}/.config/systemd/user"));

        // Create directories if they don't exist
        fs::create_dir_all(&service_dir)?;

        Ok(Self { service_dir })
    }

    /// Generate systemd service file content for a snapshot schedule
    fn generate_service_content(&self, schedule: &SnapshotSchedule) -> String {
        format!(
            r#"[Unit]
Description=VestaCP Lite Snapshot: {schedule_name} ({container_name})
Documentation=https://github.com/outroll/vestacp-lite

[Service]
Type=oneshot
# Create snapshot for the specific container
ExecStart=/usr/bin/incus query --request POST "/1.0/instances/{container_name}/snapshots" --data '{{"name": "scheduled-$(date +%%Y%%m%%d-%%H%%M%%S)", "expires_at": "{expires_at}", "compression_algorithm": "gzip", "instance_only": true, "optimized_storage": true}}'
# Cleanup old scheduled snapshots (keep last 5)
ExecStartPost=/usr/bin/bash -c 'incus query --request GET "/1.0/instances/{container_name}/snapshots" | jq -r ".[]" | grep "scheduled-" | sort | head -n -5 | while read snapshot; do incus query --request DELETE "/1.0$snapshot" || true; done'

# Don't restart on failure
Restart=no

# Log output
StandardOutput=journal
StandardError=journal
SyslogIdentifier=vestacp-snapshot-{schedule_id}
"#,
            schedule_name = schedule.name,
            container_name = schedule.container_name,
            schedule_id = schedule.id,
            expires_at = schedule.period.expiration_timestamp(),
        )
    }

    /// Generate systemd timer file content for a snapshot schedule
    fn generate_timer_content(&self, schedule: &SnapshotSchedule) -> String {
        format!(
            r"[Unit]
Description=Timer for VestaCP Lite Snapshot: {schedule_name} ({container_name})
Documentation=https://github.com/outroll/vestacp-lite
Requires=vestacp-snapshot-{schedule_id}.service

[Timer]
# When to run the snapshot
OnCalendar={on_calendar}
# Add random delay to avoid server rush
RandomizedDelaySec=30min
# Persist timer state across reboots
Persistent=true
# Ensure timer accuracy
AccuracySec=1min

[Install]
WantedBy=timers.target
",
            schedule_name = schedule.name,
            container_name = schedule.container_name,
            schedule_id = schedule.id,
            on_calendar = schedule.period.to_systemd_calendar(),
        )
    }

    /// Get the service file name for a schedule
    fn service_file_name(&self, schedule_id: &str) -> String {
        format!("vestacp-snapshot-{schedule_id}.service")
    }

    /// Get the timer file name for a schedule
    fn timer_file_name(&self, schedule_id: &str) -> String {
        format!("vestacp-snapshot-{schedule_id}.timer")
    }

    /// Run a systemctl command with error handling
    fn run_systemctl(&self, args: &[&str]) -> Result<(), SchedulerError> {
        let output = Command::new("systemctl")
            .args(["--user"])
            .args(args)
            .output()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(SchedulerError::SystemdCommand(format!(
                "systemctl {} failed: {}",
                args.join(" "),
                stderr
            )));
        }

        Ok(())
    }
}

impl SchedulerBackend for SystemdScheduler {
    fn create_schedule(&self, schedule: &SnapshotSchedule) -> Result<(), SchedulerError> {
        let service_name = self.service_file_name(&schedule.id);
        let timer_name = self.timer_file_name(&schedule.id);

        // Write service file
        let service_path = self.service_dir.join(&service_name);
        fs::write(&service_path, self.generate_service_content(schedule))?;

        // Write timer file
        let timer_path = self.service_dir.join(&timer_name);
        fs::write(&timer_path, self.generate_timer_content(schedule))?;

        // Reload systemd daemon to pick up new files
        self.run_systemctl(&["daemon-reload"])?;

        // Enable the timer (so it starts on boot)
        self.run_systemctl(&["enable", &timer_name])?;

        // Start the timer if the schedule is enabled
        if schedule.enabled {
            self.run_systemctl(&["start", &timer_name])?;
        }

        info!(
            %schedule.id,
            %schedule.name,
            %schedule.property_domain,
            %schedule.container_name,
            "Created systemd schedule"
        );

        Ok(())
    }

    fn update_schedule(&self, schedule: &SnapshotSchedule) -> Result<(), SchedulerError> {
        // For systemd, updating is the same as creating (overwrites files)
        // But we need to restart the timer if it was running
        let timer_name = self.timer_file_name(&schedule.id);

        // Check if timer was active before update
        let was_active = Command::new("systemctl")
            .args(["--user", "is-active", &timer_name])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);

        // Stop timer if it was running
        if was_active {
            let _ = self.run_systemctl(&["stop", &timer_name]);
        }

        // Create/update the files
        self.create_schedule(schedule)?;

        // Restart timer if it was active and schedule is still enabled
        if was_active && schedule.enabled {
            self.run_systemctl(&["start", &timer_name])?;
        } else if !schedule.enabled {
            // Stop timer if schedule was disabled
            let _ = self.run_systemctl(&["stop", &timer_name]);
        }

        info!(
            %schedule.id,
            %schedule.name,
            %schedule.container_name,
            schedule.enabled,
            "Updated systemd schedule"
        );

        Ok(())
    }

    fn delete_schedule(&self, schedule_id: &str) -> Result<(), SchedulerError> {
        let service_name = self.service_file_name(schedule_id);
        let timer_name = self.timer_file_name(schedule_id);

        // Stop timer (ignore errors if it wasn't running)
        let _ = self.run_systemctl(&["stop", &timer_name]);

        // Disable timer (ignore errors if it wasn't enabled)
        let _ = self.run_systemctl(&["disable", &timer_name]);

        // Remove service and timer files
        let service_path = self.service_dir.join(&service_name);
        let timer_path = self.service_dir.join(&timer_name);

        let _ = fs::remove_file(&service_path);
        let _ = fs::remove_file(&timer_path);

        // Reload daemon to remove the units from systemd
        self.run_systemctl(&["daemon-reload"])?;

        tracing::info!(
            schedule_id = %schedule_id,
            "Deleted systemd schedule"
        );

        Ok(())
    }

    fn list_schedules(&self) -> Result<Vec<String>, SchedulerError> {
        let mut schedules = Vec::new();

        // List all vestacp-snapshot-*.timer files
        if let Ok(entries) = fs::read_dir(&self.service_dir) {
            for entry in entries.flatten() {
                if let Some(file_name) = entry.file_name().to_str()
                    && file_name.starts_with("vestacp-snapshot-")
                    && file_name.ends_with(".timer")
                {
                    // Extract schedule ID from filename
                    if let Some(id_part) = file_name
                        .strip_prefix("vestacp-snapshot-")
                        .and_then(|s| s.strip_suffix(".timer"))
                    {
                        schedules.push(id_part.to_string());
                    }
                }
            }
        }

        Ok(schedules)
    }

    fn is_available(&self) -> bool {
        Self::is_available()
    }

    fn get_schedule(&self, schedule_id: &str) -> Result<Option<SnapshotSchedule>, SchedulerError> {
        self.parse_schedule_from_service(schedule_id)
    }

    fn list_schedules_for_container(
        &self,
        property_domain: &str,
        container_name: &str,
    ) -> Result<Vec<SnapshotSchedule>, SchedulerError> {
        let schedule_ids = self.list_schedules()?;
        let mut matching_schedules = Vec::new();

        for id in schedule_ids {
            if let Some(schedule) = self.parse_schedule_from_service(&id)?
                && schedule.property_domain == property_domain
                && schedule.container_name == container_name
            {
                matching_schedules.push(schedule);
            }
        }

        Ok(matching_schedules)
    }
}

impl SystemdScheduler {
    /// Check if systemd is available on this system
    pub(crate) fn is_available() -> bool {
        Command::new("systemctl")
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    /// Parse schedule information from systemd service file
    fn parse_schedule_from_service(
        &self,
        schedule_id: &str,
    ) -> Result<Option<SnapshotSchedule>, SchedulerError> {
        let service_path = self.service_dir.join(self.service_file_name(schedule_id));
        let timer_path = self.service_dir.join(self.timer_file_name(schedule_id));

        // Check if both files exist
        if !service_path.exists() || !timer_path.exists() {
            return Ok(None);
        }

        // Read service file content
        let service_content = fs::read_to_string(&service_path)?;
        let timer_content = fs::read_to_string(&timer_path)?;

        // Parse basic information from the service file
        let mut name = String::new();
        let mut container_name = String::new();
        let mut property_domain = String::new();

        // Extract from Description line: "VestaCP Lite Snapshot: {name} ({container})"
        for line in service_content.lines() {
            if let Some(desc) = line.strip_prefix("Description=VestaCP Lite Snapshot: ") {
                if let Some((schedule_name, container_part)) = desc.rsplit_once(" (") {
                    name = schedule_name.to_string();
                    container_name = container_part.trim_end_matches(')').to_string();

                    // Extract property domain from container name (assume format: domain-*)
                    if let Some((domain, _)) = container_name.split_once('-') {
                        property_domain = domain.to_string();
                    }
                }
                break;
            }
        }

        // Extract OnCalendar from timer file to reconstruct the period
        let mut cron_expression = String::new();
        for line in timer_content.lines() {
            if let Some(calendar) = line.strip_prefix("OnCalendar=") {
                // Convert systemd calendar back to cron (basic conversion)
                cron_expression = match calendar.trim() {
                    "*-*-* 02:00:00" => "0 2 * * *".to_string(),     // Daily
                    "Sun *-*-* 02:00:00" => "0 2 * * 0".to_string(), // Weekly
                    "*-*-01 02:00:00" => "0 2 1 * *".to_string(),    // Monthly
                    _ => "0 2 * * *".to_string(),                    // Default to daily
                };
                break;
            }
        }

        // Check if timer is enabled/active
        let enabled = Command::new("systemctl")
            .args(["--user", "is-enabled", &self.timer_file_name(schedule_id)])
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);

        // Create SchedulePeriod based on cron expression
        let period = match cron_expression.as_str() {
            "0 2 1 * *" => crate::scheduler::sched::SchedulePeriod::monthly(),
            "0 2 * * 0" => crate::scheduler::sched::SchedulePeriod::weekly(),
            "0 2 * * *" => crate::scheduler::sched::SchedulePeriod::daily(),
            _ => crate::scheduler::sched::SchedulePeriod::custom(cron_expression, 7),
        };

        Ok(Some(SnapshotSchedule {
            id: schedule_id.to_string(),
            name,
            property_domain,
            container_name,
            period,
            enabled,
            created_at: std::time::SystemTime::now(), // We can't recover the exact creation time
            last_run: None,                           // Could be enhanced to parse journal logs
            next_run: None, // Could be enhanced to parse systemd timer status
        }))
    }
}
