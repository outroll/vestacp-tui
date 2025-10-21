use std::net::SocketAddr;
use std::time::{Duration, SystemTime};

use nix::unistd::{ForkResult, fork, setsid};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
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
    #[error(
        "Timeout waiting for scheduler daemon to start.\n\
             The daemon process was forked but did not become responsive within 5 seconds.\n\
             \n\
             Possible causes:\n\
             - The daemon encountered an error during startup\n\
             - Port 127.0.0.1:34567 may already be in use\n\
             - File system permissions issues\n\
             \n\
             Troubleshooting:\n\
             - Check 'vestacp-lite.log' for error messages\n\
             - Try running with '--daemon' flag separately to see startup messages\n\
             - Ensure no other instance is running on port 127.0.0.1:34567"
    )]
    Timeout,
}

// Client-side extension trait for sending commands
pub(crate) trait ClientRequestExt: Command + Into<ClientCommand> {
    /// Send this command to the daemon and wait for a response
    #[tracing::instrument(skip(self, stream), err)]
    async fn send_recv<T: AsyncReadExt + AsyncWriteExt + Unpin>(
        self,
        stream: &mut T,
    ) -> Result<Self::Response, IpcError>
    where
        Self: Sized,
    {
        let cmd = self.into();
        tracing::debug!(?cmd, "Sending command");

        let data = bincode::serialize(&cmd).map_err(IpcError::Encode)?;

        // Write length and payload
        let len = (data.len() as u32).to_be_bytes();
        stream.write_all(&len).await.map_err(IpcError::IO)?;
        stream.write_all(&data).await.map_err(IpcError::IO)?;

        // Read response length
        let mut len_buf = [0u8; 4];
        stream
            .read_exact(&mut len_buf)
            .await
            .map_err(IpcError::IO)?;
        let len = u32::from_be_bytes(len_buf) as usize;

        // Read response data
        let mut data = vec![0u8; len];
        stream.read_exact(&mut data).await.map_err(IpcError::IO)?;

        let response: ServerResponse = bincode::deserialize(&data).map_err(IpcError::Decode)?;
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
    pub(crate) async fn new(addr: SocketAddr) -> Result<Self, std::io::Error> {
        Ok(Self {
            stream: TcpStream::connect(addr).await?,
        })
    }

    /// Get daemon status
    pub(crate) async fn get_status(&mut self) -> Result<StatusInfo, IpcError> {
        GetStatus.send_recv(&mut self.stream).await
    }

    pub(crate) async fn recheck(&mut self) -> Result<bool, IpcError> {
        TriggerRecheck.send_recv(&mut self.stream).await
    }

    pub(crate) async fn shutdown(&mut self) -> Result<(), IpcError> {
        Shutdown.send_recv(&mut self.stream).await
    }

    /// Check if the daemon is running and reachable
    pub(crate) async fn connect_if_running(socket: &SocketAddr) -> Option<Self> {
        match TcpStream::connect(socket).await {
            Ok(mut stream) => GetStatus
                .send_recv(&mut stream)
                .await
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
    pub(crate) async fn ensure_daemon_running_connect(
        socket: &SocketAddr,
    ) -> std::result::Result<Self, ClientError> {
        if let Some(client) = Self::connect_if_running(socket).await {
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
                    if let Some(client) = Self::connect_if_running(socket).await {
                        info!("Daemon started successfully");
                        return Ok(client);
                    }
                    tokio::time::sleep(Duration::from_millis(100)).await;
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

                // Exit any existing async context before creating new runtime
                std::thread::spawn(|| {
                    // Run daemon function - create a new tokio runtime for the child process
                    let rt = tokio::runtime::Runtime::new().unwrap();
                    rt.block_on(async {
                        match SchedulerServer::new(&DAEMON_ADDRESS).await {
                            Ok(mut server) => {
                                if let Err(err) = server.start().await {
                                    error!(?err, "Error during daemon operation");
                                    std::process::exit(1);
                                }
                            }
                            Err(err) => {
                                error!(?err, "Failed to create daemon server");
                                std::process::exit(1);
                            }
                        }
                    });
                })
                .join()
                .unwrap();

                // Exit the child process (should only be reached when daemon is shutdown gracefully)
                std::process::exit(0);
            }
        }
    }
}
