use std::io::ErrorKind;
use std::net::TcpStream;
use std::time::{Duration, SystemTime};

use nix::unistd::{ForkResult, fork, setsid};
use tracing::{debug, error, info, warn};

use crate::scheduler::SchedulerError;
use crate::scheduler::daemon_server::SchedulerServer;
use crate::scheduler::ipc::{
    SchedulerCommand, SchedulerResponse, get_daemon_address, receive_response, send_command,
};

/// Client to communicate with the scheduler daemon
#[derive(Debug)]
pub(crate) struct SchedulerClient {
    daemon_address: (String, u16),
}

impl SchedulerClient {
    /// Check if the daemon is running
    pub(crate) fn is_daemon_running(&self) -> bool {
        TcpStream::connect(&self.daemon_address).is_ok()
    }

    /// Send a command to the daemon and get response
    fn send_command(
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
    pub(crate) fn get_status(&self) -> Result<(bool, usize, Option<SystemTime>), SchedulerError> {
        match self.send_command(&SchedulerCommand::GetStatus)? {
            SchedulerResponse::Status {
                version: _,
                running,
                schedule_count,
                next_run,
            } => Ok((running, schedule_count, next_run)),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            SchedulerResponse::Success => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Shutdown daemon
    pub(crate) fn shutdown(&self) -> Result<(), SchedulerError> {
        match self.send_command(&SchedulerCommand::Shutdown)? {
            SchedulerResponse::Success => Ok(()),
            SchedulerResponse::Error { message } => Err(SchedulerError::DaemonError(message)),
            SchedulerResponse::Status { .. } => Err(SchedulerError::DaemonError(
                "Unexpected response".to_string(),
            )),
        }
    }

    /// Start daemon process if not running
    #[tracing::instrument(skip(self), err)]
    pub(crate) fn ensure_daemon_running(&self) -> Result<bool, SchedulerError> {
        // Check if daemon is already running
        if self.is_daemon_running() {
            debug!("Scheduler daemon already running");
            return Ok(false);
        }

        info!("Starting scheduler daemon process");

        // Fork a new process
        let fork_result = unsafe { fork() }?;
        match fork_result {
            ForkResult::Parent { child } => {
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
            ForkResult::Child => {
                // In child process, become the daemon

                // Detach from terminal
                if let Err(err) = setsid() {
                    error!(?err, "Failed to create new session: {}", err);
                }

                // Run daemon function
                if let Err(err) = SchedulerServer::new().start() {
                    error!(?err, "Error during daemon operation");
                    std::process::exit(1);
                }

                // Exit the child process (should only be reached when daemon is shutdown gracefully)
                std::process::exit(0);
            }
        }
    }

    pub(crate) fn new() -> Self {
        let (ip, port) = get_daemon_address();
        Self {
            daemon_address: (ip.to_string(), port),
        }
    }
}

impl Default for SchedulerClient {
    fn default() -> Self {
        Self::new()
    }
}
