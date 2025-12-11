use crate::scheduler::SchedulerError;
use crate::scheduler::ipc::{ClientCommand, ServerResponse, StatusInfo};
use crate::scheduler::scheduler::SchedulerRuntime;
use chrono::Utc;
use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::Duration;
use tracing::{debug, error, info};

/// Handles individual client connections
struct ServerConnection {
    stream: TcpStream,
    shutdown_tx: tokio::sync::broadcast::Sender<()>,
}

impl ServerConnection {
    fn new(stream: TcpStream, shutdown_tx: tokio::sync::broadcast::Sender<()>) -> Self {
        Self {
            stream,
            shutdown_tx,
        }
    }

    /// Process a client connection
    #[allow(clippy::cast_possible_truncation)]
    async fn process(&mut self) -> Result<(), SchedulerError> {
        // Read length of incoming command
        let mut len_buf = [0u8; 4];
        self.stream.read_exact(&mut len_buf).await.map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to read command length: {e}"))
        })?;
        let len = u32::from_be_bytes(len_buf) as usize;

        // Read command data
        let mut data = vec![0u8; len];
        self.stream.read_exact(&mut data).await.map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to read command data: {e}"))
        })?;

        // Deserialize the command
        let command: ClientCommand = bincode::deserialize(&data).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to deserialize command: {err}"))
        })?;

        debug!(?command, "Received command");

        // Process command and generate response
        let response = self.process_command(&command).await?;

        // Serialize response
        let response_data = bincode::serialize(&response).map_err(|err| {
            SchedulerError::DaemonError(format!("Failed to serialize response: {err}"))
        })?;

        // Send response length and data
        let len = (response_data.len() as u32).to_be_bytes();
        self.stream.write_all(&len).await.map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to write response length: {e}"))
        })?;
        self.stream.write_all(&response_data).await.map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to write response data: {e}"))
        })?;

        debug!(?response, "Sent response");

        Ok(())
    }

    /// Process a client command and produce a response
    async fn process_command(
        &mut self,
        command: &ClientCommand,
    ) -> Result<ServerResponse, SchedulerError> {
        match command {
            ClientCommand::GetStatus(_) => {
                let result = Self::handle_get_status().await?;
                Ok(ServerResponse::StatusInfo(result))
            }
            ClientCommand::TriggerRecheck(_) => {
                let result = Self::recheck().await?;
                Ok(ServerResponse::RecheckResult(result))
            }
            ClientCommand::Shutdown(_) => {
                // Signal shutdown to the main server loop
                let _ = self.shutdown_tx.send(());
                Ok(ServerResponse::ShutdownAck(()))
            }
        }
    }

    /// Handle a status request
    async fn handle_get_status() -> Result<StatusInfo, SchedulerError> {
        // Load properties, or use empty vec if file doesn't exist (first run)
        let properties = match crate::persistence::load().await {
            Ok((properties, _settings)) => properties,
            Err(crate::models::PersistencyError::IO(e))
                if e.kind() == std::io::ErrorKind::NotFound =>
            {
                tracing::debug!("No save file found, returning empty schedule count");
                vec![]
            }
            Err(e) => {
                return Err(SchedulerError::DaemonError(format!(
                    "Failed to load properties: {e}"
                )));
            }
        };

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
    async fn recheck() -> Result<bool, SchedulerError> {
        // Load properties and settings
        let (properties, settings) = match crate::persistence::load().await {
            Ok((properties, settings)) => (properties, settings),
            Err(crate::models::PersistencyError::IO(e))
                if e.kind() == std::io::ErrorKind::NotFound =>
            {
                tracing::debug!("No save file found, no schedules to run");
                return Ok(true);
            }
            Err(e) => {
                return Err(SchedulerError::DaemonError(format!(
                    "Failed to load properties: {e}"
                )));
            }
        };

        let executed =
            SchedulerRuntime::run_due_schedules(properties.iter(), Utc::now(), &settings).await;

        let (oks, errs) = executed
            .into_iter()
            .partition::<Vec<_>, _>(|(_, r)| r.is_ok());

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

/// Server component to manage scheduler daemon communication
pub(crate) struct SchedulerServer {
    listener: TcpListener,
    shutdown_rx: tokio::sync::broadcast::Receiver<()>,
    shutdown_tx: tokio::sync::broadcast::Sender<()>,
}

impl SchedulerServer {
    const POLL_INTERVAL: Duration = Duration::from_millis(1000);

    pub(crate) async fn new(socket: &SocketAddr) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind(socket).await?;
        let (shutdown_tx, shutdown_rx) = tokio::sync::broadcast::channel(1);
        let server = Self {
            listener,
            shutdown_rx,
            shutdown_tx,
        };
        info!(%socket, "Scheduler server initialized");
        Ok(server)
    }

    /// Start the server
    pub(crate) async fn start(&mut self) -> Result<(), SchedulerError> {
        info!(addr = ?self.listener.local_addr(), "Scheduler daemon listening");

        // Run the server loop
        self.run_server().await?;

        Ok(())
    }

    /// Run the server loop
    #[tracing::instrument(skip(self), err)]
    async fn run_server(&mut self) -> Result<(), SchedulerError> {
        while self.shutdown_rx.try_recv().is_err() {
            tokio::select! {
                // Accept new connections
                result = self.listener.accept() => {
                    match result {
                        Ok((stream, addr)) => {
                            debug!("Accepted new client connection from {}", addr);
                            let mut connection = ServerConnection::new(stream, self.shutdown_tx.clone());

                            // Handle connection in a separate task
                            tokio::spawn(async move {
                                if let Err(e) = connection.process().await {
                                    error!("Error processing client request: {}", e);
                                }
                            });
                        }
                        Err(e) => {
                            error!("Error accepting connection: {}", e);
                        }
                    }
                }

                // Periodic scheduler checks
                () = tokio::time::sleep(Self::POLL_INTERVAL) => {
                    if let Err(e) = ServerConnection::recheck().await {
                        error!("Error during scheduler recheck: {}", e);
                    }
                }

                // Listen for shutdown signal
                _ = self.shutdown_rx.recv() => {
                    break;
                }
            }
        }

        info!("Scheduler daemon shutting down");
        Ok(())
    }
}
