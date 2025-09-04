use crate::models::Property;
use crate::scheduler::SchedulerError;
use crate::scheduler::ipc::{SchedulerCommand, SchedulerResponse, get_daemon_address};
use crate::scheduler::scheduler::SchedulerRuntime;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;
use tracing::{debug, error, info, trace};

/// Server component to manage scheduler daemon communication
pub(crate) struct SchedulerServer {
    daemon_address: (String, u16),
    exit: bool,
}

impl SchedulerServer {
    const POLL_INTERVAL: Duration = Duration::from_millis(100);

    pub(crate) fn new() -> Self {
        let (host, port) = get_daemon_address();
        Self {
            daemon_address: (host.to_string(), port),
            exit: false,
        }
    }

    /// Start the server
    pub(crate) fn start(&mut self) -> Result<(), SchedulerError> {
        // Create TCP listener and bind to local address
        let listener = TcpListener::bind(&self.daemon_address).map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to bind to TCP address: {e}"))
        })?;

        info!(
            "Scheduler daemon listening on {}:{}",
            self.daemon_address.0, self.daemon_address.1
        );

        // Set socket to non-blocking
        listener
            .set_nonblocking(true)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to set nonblocking: {e}")))?;

        // Start server loop in the current thread
        self.run_server(&listener)?;

        Ok(())
    }

    /// Run the server loop
    fn run_server(&mut self, listener: &TcpListener) -> Result<(), SchedulerError> {
        while !self.exit {
            // Check for connections with timeout
            match listener.accept() {
                Ok((stream, addr)) => {
                    debug!("Accepted new client connection from {}", addr);
                    if let Err(e) = self.handle_client(stream) {
                        error!("Error handling client: {}", e);
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                    let executed_count = SchedulerRuntime::process_due_schedules(
                        Property::load_from_file()?,
                        Self::POLL_INTERVAL,
                    );
                    match executed_count {
                        Ok(count) => {
                            trace!("Executed {} schedules", count);
                        }
                        Err(e) => {
                            error!("Error processing due schedules: {}", e);
                        }
                    }
                }
                Err(e) => {
                    error!("Error accepting connection: {}", e);
                }
            }
            std::thread::sleep(Self::POLL_INTERVAL);
        }

        info!("Scheduler daemon shutting down");
        Ok(())
    }

    /// Handle a client connection
    #[tracing::instrument(skip(self, stream), err)]
    fn handle_client(&mut self, mut stream: TcpStream) -> Result<(), SchedulerError> {
        if let Err(err) = stream.set_read_timeout(Some(Duration::from_secs(5))) {
            return Err(SchedulerError::DaemonError(format!(
                "Failed to set timeout: {err}"
            )));
        }

        let mut buffer = Vec::new();
        if let Err(err) = stream.read_to_end(&mut buffer) {
            return Err(SchedulerError::DaemonError(format!(
                "Failed to read command: {err}"
            )));
        }

        if buffer.is_empty() {
            return Err(SchedulerError::DaemonError(
                "Empty command received. Checking if port is taken?".to_string(),
            ));
        }

        // Deserialize command
        let command: SchedulerCommand = bincode::deserialize(&buffer).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to deserialize command: {err}"))
        })?;

        debug!(?command, "Received command");

        let response = self.process_command(&command)?;

        // Serialize response
        let response_data = bincode::serialize(&response).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to serialize response: {err}"))
        })?;

        // Send response
        stream.write_all(&response_data).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to send response: {err}"))
        })?;

        debug!(?response, "Sent response");

        Ok(())
    }

    /// Process a command and generate a response
    fn process_command(
        &mut self,
        command: &SchedulerCommand,
    ) -> Result<SchedulerResponse, SchedulerError> {
        match command {
            SchedulerCommand::GetStatus => self.handle_get_status(),
            SchedulerCommand::Shutdown => self.handle_shutdown(),
        }
    }

    /// Handle `GetStatus` command
    fn handle_get_status(&self) -> Result<SchedulerResponse, SchedulerError> {
        let properties = Property::load_from_file()
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to load properties: {e}")))?;
        let schedules = properties.iter().flat_map(|p| {
            p.instances
                .iter()
                .flat_map(|i| i.schedules.iter().filter(|s| s.enabled))
        });

        let schedule_count = schedules.clone().count();

        // Get next run time
        let next_run = schedules
            .map(super::schedule::SnapshotSchedule::next_run_time)
            .min()
            .flatten();

        Ok(SchedulerResponse::Status {
            version: (0, 0, 0),
            running: true,
            schedule_count,
            next_run,
        })
    }

    /// Handle Shutdown command
    #[allow(clippy::unnecessary_wraps)]
    fn handle_shutdown(&mut self) -> Result<SchedulerResponse, SchedulerError> {
        self.exit = true;
        Ok(SchedulerResponse::Success)
    }
}
