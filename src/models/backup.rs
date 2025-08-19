use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Represents a backup operation for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InstanceBackup {
    /// When the backup was created
    pub created_at: String,
    /// When the backup expires (gets auto-deleted)
    pub expires_at: Option<String>,
    /// Whether the backup only contains the instance (without snapshots)
    pub instance_only: bool,
    /// Backup name
    pub name: String,
    /// Whether the backup uses optimized storage format
    pub optimized_storage: bool,
    /// Size of the backup in bytes
    pub size: u64,
}

/// Request structure for creating a new backup.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CreateBackupRequest {
    /// Backup name
    pub name: String,
    /// What compression algorithm to use
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compression_algorithm: Option<String>,
    /// When the backup expires (gets auto-deleted)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Whether to ignore snapshots
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_only: Option<bool>,
    /// Whether to use a pool-optimized binary format
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimized_storage: Option<bool>,
}

impl CreateBackupRequest {
    /// Creates a simple backup request with just a name.
    pub(crate) fn new(name: String) -> Self {
        Self {
            name,
            compression_algorithm: Some("gzip".to_string()),
            expires_at: None,
            instance_only: Some(true), // Only backup the instance, not snapshots
            optimized_storage: Some(true),
        }
    }
}

/// Status of backup operations for a property.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyBackupStatus {
    /// Map of instance name to backup status
    pub instance_backups: HashMap<String, BackupStatus>,
}

/// Status of a backup operation for a single instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BackupStatus {
    /// No backup operation is currently running
    Idle {
        /// The most recent successful backup, if any
        last_backup: Option<InstanceBackup>,
    },
    /// Backup operation is in progress
    InProgress,
    /// Backup operation failed
    Failed {
        /// Error message
        error: String,
        /// The most recent successful backup, if any (before the failed one)
        last_backup: Option<InstanceBackup>,
    },
}

impl Default for BackupStatus {
    fn default() -> Self {
        Self::Idle { last_backup: None }
    }
}

impl BackupStatus {
    /// Returns the last successful backup, if any.
    pub fn last_backup(&self) -> Option<&InstanceBackup> {
        match self {
            Self::Idle { last_backup } | Self::Failed { last_backup, .. } => last_backup.as_ref(),
            Self::InProgress => None,
        }
    }

    /// Returns true if a backup operation is currently in progress.
    pub fn is_in_progress(&self) -> bool {
        matches!(self, Self::InProgress)
    }

    /// Returns true if the last backup operation failed.
    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}
