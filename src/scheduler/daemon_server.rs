use crate::models::Property;
use crate::scheduler::SchedulerError;
use crate::scheduler::ipc::{ClientCommand, ServerResponse, StatusInfo};
use crate::scheduler::scheduler::SchedulerRuntime;
use chrono::Utc;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;
use tracing::{debug, error, info};

/// Server component to manage scheduler daemon communication
pub(crate) struct SchedulerServer {
    listener: TcpListener,
    exit: bool,
}

impl SchedulerServer {
    const POLL_INTERVAL: Duration = Duration::from_millis(1000);

    pub(crate) fn new(socket: &SocketAddr) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind(socket)?;
        let server = Self {
            listener,
            exit: false,
        };
        info!(%socket, "Scheduler server initialized");
        Ok(server)
    }

    /// Start the server
    pub(crate) fn start(&mut self) -> Result<(), SchedulerError> {
        info!(addr = ?self.listener.local_addr(), "Scheduler daemon listening");
        // Set socket to non-blocking
        self.listener
            .set_nonblocking(true)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to set nonblocking: {e}")))?;

        // Start server loop in the current thread
        self.run_server()?;

        Ok(())
    }

    /// Run the server loop
    #[tracing::instrument(skip(self), err)]
    fn run_server(&mut self) -> Result<(), SchedulerError> {
        while !self.exit {
            // Check for connections with timeout
            match self.listener.accept() {
                Ok((stream, addr)) => {
                    debug!("Accepted new client connection from {}", addr);
                    if let Err(e) = self.handle_client(stream) {
                        error!("Error handling client: {}", e);
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                    Self::recheck()?;
                    std::thread::sleep(Self::POLL_INTERVAL);
                }
                Err(e) => {
                    error!("Error accepting connection: {}", e);
                    std::thread::sleep(Self::POLL_INTERVAL);
                }
            }
        }

        info!("Scheduler daemon shutting down");
        Ok(())
    }

    /// Handle a client connection
    #[tracing::instrument(skip(self, stream), err)]
    fn handle_client(&mut self, mut stream: TcpStream) -> Result<(), SchedulerError> {
        let _peer_addr = stream
            .peer_addr()
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to get peer address: {e}")))?;

        // Deserialize the command
        let command: ClientCommand = bincode::deserialize_from(&stream).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to deserialize command: {err}"))
        })?;

        debug!(?command, "Received command");

        // Process command and generate response
        let response = self.process_command(&command)?;

        // Serialize response
        bincode::serialize_into(&mut stream, &response).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to serialize response: {err}"))
        })?;

        debug!(?response, "Sent response");

        Ok(())
    }

    /// Process a client command and produce a response
    fn process_command(
        &mut self,
        command: &ClientCommand,
    ) -> Result<ServerResponse, SchedulerError> {
        match command {
            ClientCommand::GetStatus(_) => {
                let result = Self::handle_get_status()?;
                Ok(ServerResponse::StatusInfo(result))
            }
            ClientCommand::TriggerRecheck(_) => {
                let result = Self::recheck()?;
                Ok(ServerResponse::RecheckResult(result))
            }
            ClientCommand::Shutdown(_) => {
                self.exit = true;
                Ok(ServerResponse::ShutdownAck(()))
            }
        }
    }

    /// Handle a status request
    fn handle_get_status() -> Result<StatusInfo, SchedulerError> {
        let properties = Property::load_from_file()
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to load properties: {e}")))?;

        let schedules = properties.iter().flat_map(|p| {
            p.instances
                .iter()
                .flat_map(|i| i.schedules.iter().filter(|s| s.enabled))
        });

        let schedule_count = schedules.clone().count();

        Ok(StatusInfo {
            version: env!("CARGO_PKG_VERSION").into(),
            running: true,
            schedule_count,
        })
    }

    /// Handle a recheck request
    fn recheck() -> Result<bool, SchedulerError> {
        let properties = Property::load_from_file()?;
        let executed = SchedulerRuntime::run_due_schedules(properties.iter(), Utc::now());

        let (oks, errs) = executed.partition::<Vec<_>, _>(|(_, r)| r.is_ok());

        if !oks.is_empty() {
            let schedules_ids = oks
                .iter()
                .map(|(i, _)| i.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            info!(%schedules_ids, "Schedules run successfully");
        }
        if !errs.is_empty() {
            for (i, err) in errs {
                error!(schedule_id = %i.id, error = ?err, "Error running schedule");
            }
            return Ok(false);
        }
        Ok(true)
    }
}
