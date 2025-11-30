//! S3 operations for uploading backups to object storage.
//!
//! This module handles compression and uploading of Incus backups to S3-compatible
//! object storage services.

use std::path::Path;

use aws_config::BehaviorVersion;
use aws_sdk_s3::Client;
use aws_sdk_s3::config::{Credentials, Region};
use aws_sdk_s3::primitives::ByteStream;
use flate2::Compression;
use flate2::write::GzEncoder;
use thiserror::Error;
use tracing::{debug, error, info};

use crate::models::{S3Authentication, S3Destination};

/// Errors that can occur during S3 operations.
#[derive(Debug, Error)]
pub(crate) enum S3Error {
    /// Failed to configure AWS SDK
    #[error("AWS SDK configuration error: {0}")]
    Configuration(String),

    /// Failed to interact with S3
    #[error("S3 operation failed: {0}")]
    S3Operation(String),

    /// File I/O error
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// Failed to compress data
    #[error("Compression error: {0}")]
    Compression(String),
}

/// Creates an S3 client from a destination configuration.
///
/// # Errors
///
/// Returns an error if the client cannot be configured or credentials are invalid.
pub(crate) async fn create_s3_client(destination: &S3Destination) -> Result<Client, S3Error> {
    let region = Region::new(destination.region.clone());

    // Build config based on authentication method
    let config = match &destination.auth {
        S3Authentication::Environment => {
            // Use default credential chain (env vars, credentials file, IAM role)
            let mut config_loader = aws_config::defaults(BehaviorVersion::latest()).region(region);

            if let Some(endpoint) = &destination.endpoint {
                config_loader = config_loader.endpoint_url(endpoint);
            }

            config_loader.load().await
        }
        S3Authentication::AccessKey {
            access_key,
            secret_key,
        } => {
            // Use explicit credentials
            let credentials = Credentials::new(
                access_key, secret_key, None, // session token
                None, // expiry
                "explicit",
            );

            let mut config_loader = aws_config::defaults(BehaviorVersion::latest())
                .region(region)
                .credentials_provider(credentials);

            if let Some(endpoint) = &destination.endpoint {
                config_loader = config_loader.endpoint_url(endpoint);
            }

            config_loader.load().await
        }
    };

    Ok(Client::new(&config))
}

/// Tests connection to an S3 destination by attempting to list bucket contents.
///
/// # Errors
///
/// Returns an error if the connection fails or credentials are invalid.
pub(crate) async fn test_s3_connection(destination: &S3Destination) -> Result<(), S3Error> {
    debug!(
        "Testing S3 connection to bucket '{}' in region '{}'",
        destination.bucket, destination.region
    );

    let client = create_s3_client(destination).await?;

    // Try to list objects (with max 1 result to minimize overhead)
    client
        .list_objects_v2()
        .bucket(&destination.bucket)
        .max_keys(1)
        .send()
        .await
        .map_err(|e| S3Error::S3Operation(format!("Failed to list bucket contents: {e}")))?;

    info!(
        "Successfully connected to S3 bucket '{}'",
        destination.bucket
    );
    Ok(())
}

/// Compresses a file with gzip and uploads it to S3.
///
/// # Arguments
///
/// * `source_path` - Path to the file to compress and upload
/// * `destination` - S3 destination configuration
/// * `object_key` - The key (path) to use for the object in S3
///
/// # Errors
///
/// Returns an error if compression or upload fails.
pub(crate) async fn compress_and_upload(
    source_path: &Path,
    destination: &S3Destination,
    object_key: &str,
) -> Result<(), S3Error> {
    info!(
        "Compressing and uploading {} to s3://{}/{}",
        source_path.display(),
        destination.bucket,
        object_key
    );

    // Create temporary compressed file
    let compressed_path = source_path.with_extension("tar.gz");

    // Compress the file
    debug!(
        "Compressing {} to {}",
        source_path.display(),
        compressed_path.display()
    );
    let source_file = std::fs::File::open(source_path)?;
    let compressed_file = std::fs::File::create(&compressed_path)?;

    let mut encoder = GzEncoder::new(compressed_file, Compression::default());
    std::io::copy(&mut std::io::BufReader::new(source_file), &mut encoder)
        .map_err(|e| S3Error::Compression(format!("Failed to compress file: {e}")))?;

    encoder
        .finish()
        .map_err(|e| S3Error::Compression(format!("Failed to finalize compression: {e}")))?;

    debug!("Compression complete, uploading to S3");

    // Upload compressed file to S3
    let client = create_s3_client(destination).await?;

    let body = ByteStream::from_path(&compressed_path).await.map_err(|e| {
        S3Error::Io(std::io::Error::other(format!(
            "Failed to read compressed file: {e}"
        )))
    })?;

    let full_key = if let Some(prefix) = &destination.path_prefix {
        format!("{prefix}{object_key}")
    } else {
        object_key.to_string()
    };

    client
        .put_object()
        .bucket(&destination.bucket)
        .key(&full_key)
        .body(body)
        .content_type("application/gzip")
        .send()
        .await
        .map_err(|e| S3Error::S3Operation(format!("Failed to upload to S3: {e}")))?;

    info!(
        "Successfully uploaded to s3://{}/{}",
        destination.bucket, full_key
    );

    // Clean up temporary compressed file
    if let Err(e) = tokio::fs::remove_file(&compressed_path).await {
        error!("Failed to remove temporary compressed file: {}", e);
    }

    Ok(())
}

/// Lists backups in an S3 bucket (optionally filtered by prefix).
///
/// # Errors
///
/// Returns an error if the S3 operation fails.
pub(crate) async fn list_backups(
    destination: &S3Destination,
    prefix: Option<&str>,
) -> Result<Vec<String>, S3Error> {
    let client = create_s3_client(destination).await?;

    let full_prefix = match (&destination.path_prefix, prefix) {
        (Some(dest_prefix), Some(prefix)) => format!("{dest_prefix}{prefix}"),
        (Some(dest_prefix), None) => dest_prefix.clone(),
        (None, Some(prefix)) => prefix.to_string(),
        (None, None) => String::new(),
    };

    let list_prefix = if full_prefix.is_empty() {
        None
    } else {
        Some(full_prefix.as_str())
    };

    let response = client
        .list_objects_v2()
        .bucket(&destination.bucket)
        .set_prefix(list_prefix.map(String::from))
        .send()
        .await
        .map_err(|e| S3Error::S3Operation(format!("Failed to list objects: {e}")))?;

    let keys = response
        .contents()
        .iter()
        .filter_map(|obj| obj.key())
        .map(String::from)
        .collect();

    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_s3_destination_environment_auth() {
        let dest = S3Destination::new(
            "test-id".to_string(),
            "Test".to_string(),
            "test-bucket".to_string(),
            "us-east-1".to_string(),
        );

        assert!(matches!(dest.auth, S3Authentication::Environment));
    }

    #[test]
    fn test_s3_destination_access_key_auth() {
        let dest = S3Destination::new_with_keys(
            "test-id".to_string(),
            "Test".to_string(),
            "test-bucket".to_string(),
            "us-east-1".to_string(),
            "access123".to_string(),
            "secret456".to_string(),
        );

        match dest.auth {
            S3Authentication::AccessKey {
                access_key,
                secret_key,
            } => {
                assert_eq!(access_key, "access123");
                assert_eq!(secret_key, "secret456");
            }
            _ => panic!("Expected AccessKey authentication"),
        }
    }

    // Note: Actual S3 operations require AWS credentials and live service
    // Integration tests should be run separately with proper test buckets
}
