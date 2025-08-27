//! IPC (Inter-Process Communication) protocol for the scheduler daemon-client communication

use crate::models::Property;
use crate::scheduler::sched::SnapshotSchedule;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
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

// Common functionality for socket paths
pub(crate) fn get_socket_path() -> PathBuf {
    PathBuf::from("/tmp/vestacp-scheduler.sock")
}

// Helper function to serialize and send a command
pub(crate) fn send_command(
    stream: &mut UnixStream,
    command: &SchedulerCommand,
) -> std::io::Result<()> {
    let command_data = bincode::serialize(command)
        .map_err(|e| std::io::Error::other(format!("Serialization error: {e}")))?;
    stream.write_all(&command_data)?;
    stream.flush()?;
    Ok(())
}

// Helper function to receive and deserialize a response
pub(crate) fn receive_response(stream: &mut UnixStream) -> std::io::Result<SchedulerResponse> {
    let mut buffer = Vec::new();
    stream.read_to_end(&mut buffer)?;

    bincode::deserialize(&buffer)
        .map_err(|e| std::io::Error::other(format!("Deserialization error: {e}")))
}
