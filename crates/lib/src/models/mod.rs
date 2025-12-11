//! Data models for the vestacp-lite application.

use thiserror::Error;

/// Backup metadata and destination types.
pub mod backup;
/// S3 destination configuration for remote backups.
pub mod s3_destination;
/// Snapshot data structures and operations.
pub mod snapshot;
/// Instance status information from Incus.
pub mod status;

pub use backup::{BackupDestination, BackupMetadata, BackupType};
pub use s3_destination::{S3Authentication, S3Destination};

mod template;
pub use template::{InstanceTemplate, InstanceTemplateError, TEMPLATES, Template};
mod property;
pub use property::{Property, PropertyCreationError};
mod instance;
pub use instance::Instance;
mod settings;
pub use settings::{AutoUpdateSetting, Settings};
mod save_file;
pub use save_file::SaveFile;
pub mod belljar;
pub use belljar::{BelljarConfig, BelljarConfigAccess, BelljarError, BelljarProperty};

/// Error types for persistence operations.
///
/// This enum covers all the ways that saving or loading data can fail,
/// including I/O errors, serialization errors, and format validation errors.
#[derive(Debug, Error)]
pub enum PersistencyError {
    /// File system I/O error (file not found, permissions, etc.)
    #[error(transparent)]
    IO(#[from] std::io::Error),
    /// JSON serialization/deserialization error
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
    /// Save file format validation error
    #[error("Error with save file format: {0}")]
    Format(String),
    /// HTTP request error when downloading templates
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
}

/// Information about a deployment/release.
///
/// Deployments represent specific versions of a property that have been
/// released or deployed. This tracks metadata like the commit hash and size.
pub struct Deployment {
    /// Git commit hash for this deployment.
    ///
    /// Git historically uses SHA-1 hashes (20 bytes) for commit IDs, but newer
    /// versions support SHA-256 (32 bytes). Using `Vec<u8>` allows support for both
    /// without UTF-8 encoding overhead.
    pub commit_hash: Vec<u8>,
    /// ISO 8601 timestamp of when this deployment was created
    pub timestamp: String, // TODO: Replace with chrono::DateTime
    /// Size of the deployment artifacts in bytes
    pub size_bytes: u128,
}
