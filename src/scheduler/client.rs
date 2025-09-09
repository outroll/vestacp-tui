use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, SystemTime};

use nix::unistd::{ForkResult, fork, setsid};
use tracing::{error, info, warn};

use crate::scheduler::daemon_server::SchedulerServer;
use crate::scheduler::ipc::{
    ClientCommand, Command, DAEMON_ADDRESS, GetStatus, IpcError, ServerResponse, Shutdown,
    StatusInfo, TriggerRecheck,
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum ClientError {
    #[error(transparent)]
    Ipc(#[from] IpcError),
    #[error(transparent)]
    Nix(#[from] nix::errno::Errno),
    #[error("Timeout waiting for daemon to start")]
    Timeout,
}

// Client-side extension trait for sending commands
pub(crate) trait ClientRequestExt: Command + Into<ClientCommand> {
    /// Send this command to the daemon and wait for a response
    #[tracing::instrument(skip(self, stream), err)]
    fn send_recv(self, stream: &mut TcpStream) -> Result<Self::Response, IpcError>
    where
        Self: Sized,
    {
        let cmd = self.into();
        tracing::debug!(?cmd, "Sending command");

        bincode::serialize_into(&mut *stream, &cmd).map_err(IpcError::Encode)?;

        let response: ServerResponse =
            bincode::deserialize_from(&mut *stream).map_err(IpcError::Decode)?;
        tracing::debug!(?response, "Received response");

        Self::extract_response(response)
    }

    /// Extract the correct response type from a `ServerResponse`
    fn extract_response(response: ServerResponse) -> Result<Self::Response, IpcError>;
}

// Implement the extension trait for each command type
impl ClientRequestExt for GetStatus {
    fn extract_response(response: ServerResponse) -> Result<Self::Response, IpcError> {
        match response {
            ServerResponse::StatusInfo(info) => Ok(info),
            res => Err(IpcError::UnexpectedResponseType(res)),
        }
    }
}

impl ClientRequestExt for TriggerRecheck {
    fn extract_response(response: ServerResponse) -> Result<Self::Response, IpcError> {
        match response {
            ServerResponse::RecheckResult(result) => Ok(result),
            res => Err(IpcError::UnexpectedResponseType(res)),
        }
    }
}

impl ClientRequestExt for Shutdown {
    fn extract_response(response: ServerResponse) -> Result<(), IpcError> {
        match response {
            ServerResponse::ShutdownAck(()) => Ok(()),
            res => Err(IpcError::UnexpectedResponseType(res)),
        }
    }
}

/// Client to communicate with the scheduler daemon
#[derive(Debug)]
pub(crate) struct SchedulerClient {
    stream: TcpStream,
}

impl SchedulerClient {
    /// Check if the daemon is running
    pub(crate) fn new(addr: SocketAddr) -> Result<Self, std::io::Error> {
        Ok(Self {
            stream: TcpStream::connect(addr)?,
        })
    }

    /// Get daemon status
    pub(crate) fn get_status(&mut self) -> Result<StatusInfo, IpcError> {
        GetStatus.send_recv(&mut self.stream)
    }

    pub(crate) fn recheck(&mut self) -> Result<bool, IpcError> {
        TriggerRecheck.send_recv(&mut self.stream)
    }

    pub(crate) fn shutdown(&mut self) -> Result<(), IpcError> {
        Shutdown.send_recv(&mut self.stream)
    }

    /// Check if the daemon is running and reachable
    pub(crate) fn connect_if_running(socket: &SocketAddr) -> Option<Self> {
        match TcpStream::connect(socket) {
            Ok(mut stream) => GetStatus
                .send_recv(&mut stream)
                .map(|status| {
                    if status.running {
                        info!("Scheduler daemon is already running. Connecting to an already running daemon.");
                        Some(Self { stream })
                    } else {
                        None
                    }
                })
                .unwrap_or(None),
            Err(_) => None,
        }
    }

    /// Start daemon process if not running
    #[tracing::instrument(err)]
    pub(crate) fn ensure_daemon_running_connect(
        socket: &SocketAddr,
    ) -> std::result::Result<Self, ClientError> {
        if let Some(client) = Self::connect_if_running(socket) {
            info!("Scheduler daemon is already running");
            return Ok(client);
        }

        // Fork a new process
        let fork_result = unsafe { fork() }?;
        match fork_result {
            ForkResult::Parent { child } => {
                info!("Forked daemon process with PID {}", child);

                // Wait for daemon to become responsive
                let start_time = SystemTime::now();
                let timeout = Duration::from_secs(5);

                while start_time.elapsed().unwrap_or_default() < timeout {
                    if let Some(client) = Self::connect_if_running(socket) {
                        info!("Daemon started successfully");
                        return Ok(client);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }

                warn!("Timeout waiting for daemon to start");
                Err(ClientError::Timeout)
            }
            ForkResult::Child => {
                // In child process, become the daemon

                // Try to detach from terminal
                if let Err(err) = setsid() {
                    error!(?err, "Failed to create new session: {}", err);
                }

                // Run daemon function
                match SchedulerServer::new(&DAEMON_ADDRESS) {
                    Ok(mut server) => {
                        if let Err(err) = server.start() {
                            error!(?err, "Error during daemon operation");
                            std::process::exit(1);
                        }
                    }
                    Err(err) => {
                        error!(?err, "Failed to create daemon server");
                        std::process::exit(1);
                    }
                }

                // Exit the child process (should only be reached when daemon is shutdown gracefully)
                std::process::exit(0);
            }
        }
    }
}
