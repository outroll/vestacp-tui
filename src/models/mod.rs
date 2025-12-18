use thiserror::Error;

pub(crate) mod backup;
pub(crate) mod s3_destination;
pub(crate) mod snapshot;
pub(crate) mod status;

pub(crate) use backup::{BackupDestination, BackupMetadata, BackupType};
pub(crate) use s3_destination::{S3Authentication, S3Destination};

mod template;
pub(crate) use template::{InstanceTemplateError, TEMPLATES, Template};
mod property;
pub(crate) use property::Property;
mod instance;
pub(crate) use instance::Instance;
mod settings;
pub(crate) use settings::{AutoUpdateSetting, Settings};
mod save_file;
pub(crate) use save_file::SaveFile;
pub(crate) mod belljar;
pub(crate) use belljar::{BelljarConfig, BelljarConfigAccess, BelljarError, BelljarProperty};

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
