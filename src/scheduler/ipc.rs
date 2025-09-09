//! Core IPC protocol for the scheduler daemon-client communication

use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::time::SystemTime;

#[derive(Debug, thiserror::Error)]
pub(crate) enum IpcError {
    #[error("Failed to encode IPC message: {0}")]
    Encode(Box<bincode::ErrorKind>),
    #[error("Failed to decode IPC message: {0}")]
    Decode(Box<bincode::ErrorKind>),
    #[error(transparent)]
    IO(#[from] std::io::Error),
    #[error("Unexpected response type: {0:?}")]
    UnexpectedResponseType(ServerResponse),
}

pub(crate) const DAEMON_ADDRESS: SocketAddr =
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 34567));

// ===== COMMAND DEFINITIONS =====

/// Core trait establishing compile-time relationship between commands and responses
pub(crate) trait Command: Serialize + for<'de> Deserialize<'de> + Clone {
    /// The response type for this command
    type Response: Serialize + for<'de> Deserialize<'de>;
}

// Status command and response
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct GetStatus;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct StatusInfo {
    pub(crate) version: String,
    pub(crate) running: bool,
    pub(crate) schedule_count: usize,
    pub(crate) next_run: Option<SystemTime>,
}

impl Command for GetStatus {
    type Response = StatusInfo;
}

// Recheck command
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct TriggerRecheck;

impl Command for TriggerRecheck {
    type Response = bool;
}

// Shutdown command
#[derive(Debug, Serialize, Deserialize, Clone)]
pub(crate) struct Shutdown;

impl Command for Shutdown {
    type Response = ();
}

// ===== WIRE PROTOCOL =====

/// Wire format for client commands
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum ClientCommand {
    GetStatus(GetStatus),
    TriggerRecheck(TriggerRecheck),
    Shutdown(Shutdown),
}

/// Wire format for server responses
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum ServerResponse {
    StatusInfo(StatusInfo),
    RecheckResult(bool),
    ShutdownAck(()),
}

// Conversion traits between commands and wire format
impl From<GetStatus> for ClientCommand {
    fn from(cmd: GetStatus) -> Self {
        ClientCommand::GetStatus(cmd)
    }
}

impl From<TriggerRecheck> for ClientCommand {
    fn from(cmd: TriggerRecheck) -> Self {
        ClientCommand::TriggerRecheck(cmd)
    }
}

impl From<Shutdown> for ClientCommand {
    fn from(cmd: Shutdown) -> Self {
        ClientCommand::Shutdown(cmd)
    }
}
