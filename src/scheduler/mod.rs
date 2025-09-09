pub(crate) mod client;
pub(crate) mod daemon_server;
pub(crate) mod ipc;
pub(crate) mod schedule;
pub(crate) mod scheduler;

pub(crate) use client::SchedulerClient;
pub(crate) use schedule::SnapshotSchedule;

use crate::models::PersistencyError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum SchedulerError {
    #[error(transparent)]
    Config(#[from] PersistencyError),
    #[error("Daemon is not running")]
    DaemonNotRunning,
    #[error("Daemon error: {0}")]
    DaemonError(String),
    #[error("Execution error: {0}")]
    ExecutionError(String),
    #[error("Unexpected response from daemon")]
    UnexpectedResponse,
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    #[error(transparent)]
    ForkError(#[from] nix::errno::Errno),
    #[error(transparent)]
    IPC(#[from] ipc::IpcError),
}
