use crate::models::PersistencyError;
use crate::models::Property;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use tracing::{error, info};

pub(crate) mod client;
pub(crate) mod ipc;
pub(crate) mod sched;
pub(crate) mod server;

pub(crate) use client::SchedulerClient;
pub(crate) use sched::SnapshotSchedule;
pub(crate) use server::SchedulerServer;

#[derive(Debug, thiserror::Error)]
#[allow(dead_code)] // Some variants are currently unused but kept for future use
pub(crate) enum SchedulerError {
    #[error("Invalid cron expression: {0}")]
    InvalidCronExpression(String),
    #[error("Schedule not found: {0}")]
    ScheduleNotFound(String),
    #[error("Configuration error: {0}")]
    Config(#[from] PersistencyError),
    #[error("Daemon is not running")]
    DaemonNotRunning,
    #[error("Daemon error: {0}")]
    DaemonError(String),
    #[error("Execution error: {0}")]
    ExecutionError(String),
    #[error("Property not found: {0}")]
    PropertyNotFound(String),
    #[error("Schedule {0} is not due to run yet")]
    NotDueYet(String),
    #[error("I/O error: {0}")]
    IoError(#[from] io::Error),
}

/// Manages all schedules in all properties, runs as a daemon if requested
pub(crate) struct SchedulerRuntime {
    pub exit: Arc<AtomicBool>,
    pub properties: Vec<Property>,
}

impl SchedulerRuntime {
    pub(crate) fn new(properties: Vec<Property>) -> Self {
        Self {
            exit: Arc::new(AtomicBool::new(false)),
            properties,
        }
    }

    /// Run the scheduler as a daemon with IPC server
    pub(crate) fn run_as_daemon(properties: Vec<Property>) -> Result<(), SchedulerError> {
        // Create runtime
        let runtime = Arc::new(RwLock::new(Self::new(properties)));

        // Create and start server
        let server = SchedulerServer::new(Arc::clone(&runtime));

        // Start the server first so we can accept connections
        server.start()?;

        // Run the daemon loop
        {
            let mut runtime = runtime.write().map_err(|_| {
                SchedulerError::DaemonError("Failed to acquire write lock on runtime".to_string())
            })?;

            runtime.run_daemon();
        }

        Ok(())
    }

    /// Main daemon loop: periodically checks and runs due schedules
    pub(crate) fn run_daemon(&mut self) {
        // Setup signal handlers for graceful shutdown
        self.setup_signal_handlers();

        info!("Scheduler daemon started");

        // Improved daemon loop with adaptive sleep
        while !self.exit.load(Ordering::SeqCst) {
            // Process schedules
            match self.process_due_schedules() {
                Ok(()) => {
                    // Calculate time until next schedule
                    let sleep_duration = self
                        .time_until_next_schedule()
                        .unwrap_or(Duration::from_secs(60)); // Default 1 minute

                    // Cap at 5 minutes to ensure we don't miss anything
                    let sleep_time = sleep_duration.min(Duration::from_secs(300));
                    std::thread::sleep(sleep_time);
                }
                Err(e) => {
                    error!("Error processing schedules: {}", e);
                    // Sleep for a minute before retrying on error
                    std::thread::sleep(Duration::from_secs(60));
                }
            }
        }

        info!("Scheduler daemon stopped");
    }

    /// Calculate time until the next schedule is due
    fn time_until_next_schedule(&self) -> Option<Duration> {
        let mut earliest: Option<SystemTime> = None;

        for property in &self.properties {
            for schedule in property.schedules.values() {
                if schedule.enabled {
                    // If a schedule is already due, return 0
                    if schedule.is_due() {
                        return Some(Duration::from_secs(0));
                    }

                    // Find the earliest next_run time
                    if let Some(current_earliest) = earliest {
                        if schedule.next_run < current_earliest {
                            earliest = Some(schedule.next_run);
                        }
                    } else {
                        earliest = Some(schedule.next_run);
                    }
                }
            }
        }

        // Calculate duration from now to earliest next_run
        earliest.and_then(|time| {
            let now = SystemTime::now();
            if time > now {
                time.duration_since(now).ok()
            } else {
                Some(Duration::from_secs(0))
            }
        })
    }

    /// Setup signal handlers for graceful shutdown
    fn setup_signal_handlers(&self) {
        let exit = Arc::clone(&self.exit);
        ctrlc::set_handler(move || {
            info!("Received shutdown signal, stopping scheduler daemon...");
            exit.store(true, Ordering::SeqCst);
        })
        .expect("Failed to set Ctrl-C handler");
    }

    /// Check and run due schedules for all properties
    pub(crate) fn process_due_schedules(&mut self) -> Result<(), SchedulerError> {
        let mut updated = false;
        for property in &mut self.properties {
            for schedule in property.schedules.values_mut() {
                if schedule.enabled && schedule.is_due() {
                    info!(
                        "Executing schedule: {} for {}",
                        schedule.name, schedule.container_name
                    );
                    match Self::create_snapshot(schedule) {
                        Ok(()) => {
                            schedule.update_next_run();
                            updated = true;
                            info!("Schedule executed successfully: {}", schedule.name);
                        }
                        Err(e) => {
                            error!("Failed to execute schedule {}: {}", schedule.name, e);
                        }
                    }
                }
            }
        }
        if updated {
            Property::save_properties(&self.properties)?;
        }
        Ok(())
    }

    /// Actually run the incus snapshot command for a schedule
    pub(crate) fn create_snapshot(
        schedule: &crate::scheduler::sched::SnapshotSchedule,
    ) -> Result<(), SchedulerError> {
        if !schedule.is_due() {
            return Err(SchedulerError::NotDueYet(schedule.id.clone()));
        }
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
