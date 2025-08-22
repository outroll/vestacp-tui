use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Represents a snapshot operation for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct InstanceSnapshot {
    /// When the snapshot was created
    pub created_at: String,
    /// When the snapshot expires (gets auto-deleted)
    pub expires_at: Option<String>,
    /// Snapshot name
    pub name: String,
    /// Size of the snapshot in bytes
    pub size: i128,
}

/// Request structure for creating a new snapshot.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CreateSnapshotRequest {
    /// Snapshot name
    pub name: String,
    /// What compression algorithm to use
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compression_algorithm: Option<String>,
    /// When the snapshot expires (gets auto-deleted)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Whether to ignore snapshots
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_only: Option<bool>,
    /// Whether to use a pool-optimized binary format
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimized_storage: Option<bool>,
}

impl CreateSnapshotRequest {
    /// Creates a simple snapshot request with just a name.
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            compression_algorithm: Some("gzip".to_string()),
            expires_at: None,
            instance_only: Some(true), // Only snapshot the instance, not snapshots
            optimized_storage: Some(true),
        }
    }
}

/// Status of snapshot operations for a property.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertySnapshotStatus {
    /// Map of instance name to expected snapshot name (for tracking completion)
    #[serde(skip)]
    pub pending_snapshots: HashMap<String, String>,
    /// Map of instance name to snapshot creation timestamp (for completion checking)
    #[serde(skip)]
    pub snapshot_timestamps: HashMap<String, u64>,
    /// Map of instance name to restore status
    #[serde(default)]
    pub instance_restores: HashMap<String, RestoreStatus>,
    /// Map of instance name to restore timestamp (for completion checking)
    #[serde(skip)]
    pub restore_timestamps: HashMap<String, u64>,
}

/// Status of a restore operation for a single instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RestoreStatus {
    /// No restore operation is currently running
    Idle,
    /// Restore operation is in progress
    InProgress {
        /// Name of the snapshot being restored
        snapshot_name: String,
    },
    /// Restore operation completed successfully (will linger for a few frames)
    Completed {
        /// Name of the snapshot that was restored
        snapshot_name: String,
        /// Timestamp when the restore completed (for lingering)
        completed_at: u64,
    },
    /// Restore operation failed
    Failed {
        /// Error message
        error: String,
        /// Name of the snapshot that failed to restore
        snapshot_name: String,
    },
}

impl Default for RestoreStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl RestoreStatus {
    /// Returns true if a restore operation is currently in progress.
    pub fn is_in_progress(&self) -> bool {
        matches!(self, Self::InProgress { .. })
    }

    /// Returns true if the last restore operation failed.
    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    /// Returns true if the restore operation completed recently.
    pub fn is_completed(&self) -> bool {
        matches!(self, Self::Completed { .. })
    }

    /// Returns the snapshot name being restored, completed, or that failed to restore.
    pub fn snapshot_name(&self) -> Option<&str> {
        match self {
            Self::InProgress { snapshot_name } 
            | Self::Completed { snapshot_name, .. }
            | Self::Failed { snapshot_name, .. } => {
                Some(snapshot_name)
            }
            Self::Idle => None,
        }
    }
}
