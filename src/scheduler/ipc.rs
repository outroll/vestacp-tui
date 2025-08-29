//! IPC (Inter-Process Communication) protocol for the scheduler daemon-client communication

use crate::models::Property;
use crate::scheduler::sched::SnapshotSchedule;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::SystemTime;

/// Commands that can be sent to the scheduler daemon
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum SchedulerCommand {
    // Get status and schedules
    GetStatus,
    GetSchedules {
        property_domain: String,
        container_name: Option<String>,
    },

    // Modify schedules
    AddSchedule {
        schedule: SnapshotSchedule,
    },
    DeleteSchedule {
        property_domain: String,
        id: String,
    },
    EnableSchedule {
        property_domain: String,
        id: String,
        enabled: bool,
    },

    // Force actions
    ForceRunSchedule {
        property_domain: String,
        id: String,
    },

    // Synchronization
    SyncProperties {
        properties: Vec<Property>,
    },

    // Control daemon
    Shutdown,
}

/// Response from the scheduler daemon
#[derive(Debug, Serialize, Deserialize)]
pub(crate) enum SchedulerResponse {
    Status {
        running: bool,
        schedule_count: usize,
        next_run: Option<SystemTime>,
    },
    Schedules {
        schedules: Vec<SnapshotSchedule>,
    },
    Properties {
        properties: Vec<Property>,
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
