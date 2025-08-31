//! IPC (Inter-Process Communication) protocol for the scheduler daemon-client communication

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::SystemTime;

/// Commands that can be sent to the scheduler daemon
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum SchedulerCommand {
    GetStatus,
    Shutdown,
}

/// Response from the scheduler daemon
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum SchedulerResponse {
    Status {
        version: (u8, u8, u8),
        running: bool,
        schedule_count: usize,
        next_run: Option<SystemTime>,
    },
    Success,
    Error {
        message: String,
    },
}

// Common functionality for daemon communication
pub(crate) fn get_daemon_address() -> (&'static str, u16) {
    ("127.0.0.1", 34567) // Local TCP port for daemon singularity check
}

// Helper function to serialize and send a command
pub(crate) fn send_command(
    stream: &mut TcpStream,
    command: &SchedulerCommand,
) -> std::io::Result<()> {
    let command_data = bincode::serialize(command)
        .map_err(|e| std::io::Error::other(format!("Serialization error: {e}")))?;
    stream.write_all(&command_data)?;
    stream.flush()?;
    Ok(())
}

// Helper function to receive and deserialize a response
pub(crate) fn receive_response(stream: &mut TcpStream) -> std::io::Result<SchedulerResponse> {
    let mut buffer = Vec::new();
    stream.read_to_end(&mut buffer)?;

    bincode::deserialize(&buffer)
        .map_err(|e| std::io::Error::other(format!("Deserialization error: {e}")))
}
