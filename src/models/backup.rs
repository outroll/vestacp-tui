//! Backup-related data models and types.
//!
//! This module defines the types for managing instance backups, including
//! backup destinations (local snapshots vs S3), backup operations, and metadata.

use serde::{Deserialize, Serialize};

/// Where a backup should be stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[derive(Default)]
pub enum BackupDestination {
    /// Local Incus snapshot (stored on the host)
    #[default]
    LocalSnapshot,
    /// Backup exported and uploaded to S3
    S3 {
        /// ID of the S3 destination configuration to use
        destination_id: String,
    },
}

impl BackupDestination {
    /// Returns true if this is a local snapshot destination.
    pub(crate) fn is_local(&self) -> bool {
        matches!(self, Self::LocalSnapshot)
    }

    /// Returns true if this is an S3 backup destination.
    pub(crate) fn is_s3(&self) -> bool {
        matches!(self, Self::S3 { .. })
    }

    /// Returns the S3 destination ID if this is an S3 backup.
    pub(crate) fn s3_destination_id(&self) -> Option<&str> {
        match self {
            Self::S3 { destination_id } => Some(destination_id),
            Self::LocalSnapshot => None,
        }
    }
}

impl std::fmt::Display for BackupDestination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LocalSnapshot => write!(f, "Local Snapshot"),
            Self::S3 { destination_id } => write!(f, "S3 ({destination_id})"),
        }
    }
}

/// Type of backup operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupType {
    /// Local snapshot only
    Snapshot,
    /// Full backup (exported and uploadable)
    Backup,
}

impl std::fmt::Display for BackupType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Snapshot => write!(f, "Snapshot"),
            Self::Backup => write!(f, "Backup"),
        }
    }
}

/// Metadata about a created backup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct BackupMetadata {
    /// Backup name
    pub name: String,
    /// When the backup was created
    pub created_at: String,
    /// Size in bytes (if known)
    pub size: Option<i64>,
    /// Where the backup is stored
    pub destination: BackupDestination,
}

/// Tracks an ongoing backup operation.
#[derive(Debug, Clone)]
pub(crate) struct BackupOperation {
    /// Instance being backed up
    pub instance_name: String,
    /// Backup name
    pub backup_name: String,
    /// Destination for this backup
    pub destination: BackupDestination,
    /// Operation ID (from Incus API)
    pub operation_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backup_destination_is_local() {
        assert!(BackupDestination::LocalSnapshot.is_local());
        assert!(
            !BackupDestination::S3 {
                destination_id: "test".to_string()
            }
            .is_local()
        );
    }

    #[test]
    fn test_backup_destination_is_s3() {
        assert!(!BackupDestination::LocalSnapshot.is_s3());
        assert!(
            BackupDestination::S3 {
                destination_id: "test".to_string()
            }
            .is_s3()
        );
    }

    #[test]
    fn test_backup_destination_s3_id() {
        assert_eq!(BackupDestination::LocalSnapshot.s3_destination_id(), None);
        assert_eq!(
            BackupDestination::S3 {
                destination_id: "my-s3".to_string()
            }
            .s3_destination_id(),
            Some("my-s3")
        );
    }

    #[test]
    fn test_backup_destination_default() {
        assert_eq!(
            BackupDestination::default(),
            BackupDestination::LocalSnapshot
        );
    }

    #[test]
    fn test_backup_destination_serialization() {
        let local = BackupDestination::LocalSnapshot;
        let json = serde_json::to_string(&local).expect("Failed to serialize");
        assert_eq!(json, r#"{"type":"local_snapshot"}"#);

        let s3 = BackupDestination::S3 {
            destination_id: "prod-backup".to_string(),
        };
        let json = serde_json::to_string(&s3).expect("Failed to serialize");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("Failed to parse JSON");
        assert_eq!(parsed["type"], "s3");
        assert_eq!(parsed["destination_id"], "prod-backup");
    }

    #[test]
    fn test_backup_destination_deserialization() {
        let json = r#"{"type":"local_snapshot"}"#;
        let dest: BackupDestination = serde_json::from_str(json).expect("Failed to deserialize");
        assert_eq!(dest, BackupDestination::LocalSnapshot);

        let json = r#"{"type":"s3","destination_id":"my-backup"}"#;
        let dest: BackupDestination = serde_json::from_str(json).expect("Failed to deserialize");
        assert_eq!(
            dest,
            BackupDestination::S3 {
                destination_id: "my-backup".to_string()
            }
        );
    }

    #[test]
    fn test_backup_type_display() {
        assert_eq!(BackupType::Snapshot.to_string(), "Snapshot");
        assert_eq!(BackupType::Backup.to_string(), "Backup");
    }

    #[test]
    fn test_backup_type_serialization() {
        let snapshot = BackupType::Snapshot;
        let json = serde_json::to_string(&snapshot).expect("Failed to serialize");
        assert_eq!(json, r#""snapshot""#);

        let backup = BackupType::Backup;
        let json = serde_json::to_string(&backup).expect("Failed to serialize");
        assert_eq!(json, r#""backup""#);
    }

    #[test]
    fn test_backup_metadata_serialization() {
        let metadata = BackupMetadata {
            name: "test-backup".to_string(),
            created_at: "2025-01-01T00:00:00Z".to_string(),
            size: Some(1024),
            destination: BackupDestination::LocalSnapshot,
        };

        let json = serde_json::to_string(&metadata).expect("Failed to serialize");
        let parsed: BackupMetadata = serde_json::from_str(&json).expect("Failed to deserialize");

        assert_eq!(parsed.name, metadata.name);
        assert_eq!(parsed.created_at, metadata.created_at);
        assert_eq!(parsed.size, metadata.size);
        assert_eq!(parsed.destination, metadata.destination);
    }
}
