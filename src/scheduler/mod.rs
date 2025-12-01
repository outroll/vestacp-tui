#[allow(dead_code)]
pub(crate) mod client;
#[allow(dead_code)]
pub(crate) mod daemon_server;
#[allow(dead_code)]
pub(crate) mod ipc;
pub(crate) mod schedule;
#[allow(dead_code, clippy::module_inception)]
pub(crate) mod scheduler;

pub(crate) use schedule::InstanceSchedule;

use crate::models::PersistencyError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum SchedulerError {
    #[error(transparent)]
    Config(#[from] PersistencyError),
    #[error("Daemon error: {0}")]
    DaemonError(String),
    #[error(transparent)]
    IoError(#[from] std::io::Error),
    #[error(transparent)]
    ForkError(#[from] nix::errno::Errno),
    #[error(transparent)]
    Ipc(#[from] ipc::IpcError),
}
