use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, SystemTime};

use nix::unistd::{ForkResult, fork, setsid};
use tracing::{debug, error, info, warn};

use crate::models::Property;
use crate::scheduler::ipc::{
    SchedulerCommand, SchedulerResponse, get_daemon_address, receive_response, send_command,
};
use crate::scheduler::sched::SchedulePeriod;
use crate::scheduler::{SchedulerError, SnapshotSchedule};

/// Client to communicate with the scheduler daemon
#[derive(Debug)]
pub(crate) struct SchedulerClient {
    daemon_address: (String, u16),
}

impl Default for SchedulerClient {
    fn default() -> Self {
        let (host, port) = get_daemon_address();
        Self {
            daemon_address: (host.to_string(), port),
        }
    }
}

impl SchedulerClient {
    /// Check if the daemon is running
    pub(crate) fn is_daemon_running(&self) -> bool {
        TcpStream::connect(&self.daemon_address).is_ok()
    }

    /// Send a command to the daemon and get response
    pub(crate) fn send_command(
        &self,
        command: &SchedulerCommand,
    ) -> Result<SchedulerResponse, SchedulerError> {
        // Connect to daemon
        let mut stream = TcpStream::connect(&self.daemon_address).map_err(|e| {
            if e.kind() == ErrorKind::NotFound || e.kind() == ErrorKind::ConnectionRefused {
                SchedulerError::DaemonNotRunning
            } else {
                SchedulerError::DaemonError(format!("Failed to connect to daemon: {e}"))
            }
        })?;

        // Send command
        send_command(&mut stream, command)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to send command: {e}")))?;

        // Shutdown write side to signal end of command
        stream
            .shutdown(std::net::Shutdown::Write)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to shutdown write: {e}")))?;

        // Read response
        receive_response(&mut stream)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to receive response: {e}")))
    }

    /// Get daemon status
    #[allow(dead_code)]
    pub(crate) fn get_status(&self) -> Result<(bool, usize, Option<SystemTime>), SchedulerError> {
        match self.send_command(&SchedulerCommand::GetStatus)? {
            SchedulerResponse::Status {
                running,
                schedule_count,
                next_run,
            } => Ok((running, schedule_count, next_run)),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Get schedules for a container (or all schedules for a property if `container_name` is None)
    #[allow(dead_code)]
    pub(crate) fn get_schedules(
        &self,
        property_domain: &str,
        container_name: Option<&str>,
    ) -> Result<Vec<SnapshotSchedule>, SchedulerError> {
        match self.send_command(&SchedulerCommand::GetSchedules {
            property_domain: property_domain.to_string(),
            container_name: container_name.map(String::from),
        })? {
            SchedulerResponse::Schedules { schedules } => Ok(schedules),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Add a schedule
    pub(crate) fn add_schedule(&self, schedule: SnapshotSchedule) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::AddSchedule { schedule })? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Create and add a new schedule with the given parameters
    pub(crate) fn create_schedule(
        &self,
        property_domain: impl Into<String>,
        container_name: impl Into<String>,
        name: impl Into<String>,
        period: SchedulePeriod,
    ) -> Result<String, SchedulerError> {
        // Create the schedule
        let schedule = SnapshotSchedule::new(
            name.into(),
            property_domain.into(),
            container_name.into(),
            period,
        );

        // Store the ID to return
        let id = schedule.id.clone();

        // Add the schedule
        self.add_schedule(schedule)?;

        // Return the ID of the created schedule
        Ok(id)
    }

    /// Delete a schedule
    pub(crate) fn delete_schedule(
        &self,
        property_domain: &str,
        id: &str,
    ) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::DeleteSchedule {
            property_domain: property_domain.to_string(),
            id: id.to_string(),
        })? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Enable/disable a schedule
    pub(crate) fn toggle_schedule(
        &self,
        property_domain: &str,
        id: &str,
        enabled: bool,
    ) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::EnableSchedule {
            property_domain: property_domain.to_string(),
            id: id.to_string(),
            enabled,
        })? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Force run a schedule now
    #[allow(dead_code)]
    pub(crate) fn force_run_schedule(
        &self,
        property_domain: &str,
        id: &str,
    ) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::ForceRunSchedule {
            property_domain: property_domain.to_string(),
            id: id.to_string(),
        })? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Sync properties to daemon
    pub(crate) fn sync_properties(&self, properties: &[Property]) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::SyncProperties {
            properties: properties.to_vec(),
        })? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Shutdown daemon
    #[allow(dead_code)]
    pub(crate) fn shutdown(&self) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::Shutdown)? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            _ => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Start daemon process if not running
    pub(crate) fn ensure_daemon_running(&self) -> Result<bool, SchedulerError> {
        // Check if daemon is already running
        if self.is_daemon_running() {
            debug!("Scheduler daemon already running");
            return Ok(false);
        }

        info!("Starting scheduler daemon process");

        // Fork a new process
        match unsafe { fork() } {
            Ok(ForkResult::Parent { child }) => {
                info!("Forked daemon process with PID {}", child);

                // Wait for daemon to become responsive
                let start_time = SystemTime::now();
                let timeout = Duration::from_secs(5);

                while start_time.elapsed().unwrap_or_default() < timeout {
                    if self.is_daemon_running() {
                        info!("Daemon started successfully");
                        return Ok(true);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }

                warn!("Timeout waiting for daemon to start");
                Err(SchedulerError::DaemonError(
                    "Timeout waiting for daemon to start".to_string(),
                ))
            }
            Ok(ForkResult::Child) => {
                // In child process, become the daemon

                // Detach from terminal
                if let Err(e) = setsid() {
                    error!("Failed to create new session: {}", e);
                }

                // Run daemon function
                if let Err(e) = crate::run_daemon() {
                    error!("Daemon error: {}", e);
                    std::process::exit(1);
                }

                // Exit the child process (should never reach here as run_daemon should loop forever)
                std::process::exit(0);
            }
            Err(e) => Err(SchedulerError::DaemonError(format!(
                "Failed to fork daemon process: {e}"
            ))),
        }
    }
}
