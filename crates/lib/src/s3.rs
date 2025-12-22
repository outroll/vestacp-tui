//! S3 operations for uploading backups to object storage.
//!
//! This module handles compression and uploading of Incus backups to S3-compatible
//! object storage services.

use std::path::Path;

use aws_config::BehaviorVersion;
use aws_sdk_s3::Client;
use aws_sdk_s3::config::{Credentials, Region, RequestChecksumCalculation};
use aws_sdk_s3::primitives::ByteStream;
use flate2::Compression;
use flate2::write::GzEncoder;
use thiserror::Error;
use tracing::{debug, error, info};

use crate::models::{S3Authentication, S3Destination};

/// Errors that can occur during S3 operations.
#[derive(Debug, Error)]
pub enum S3Error {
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
/// This function configures the client for compatibility with S3-compatible object
/// storage providers (Linode, `DigitalOcean` Spaces, `MinIO`, Backblaze B2, etc.) by:
///
/// - **Path-style access**: Uses `bucket.endpoint/key` URL format instead of
///   `endpoint/bucket/key`. Required by most S3-compatible providers.
/// - **Disabled request checksums**: Prevents `XAmzContentSHA256Mismatch` errors
///   that occur when providers don't correctly handle streaming SHA256 checksums.
///
/// # Errors
///
/// Returns an error if the client cannot be configured or credentials are invalid.
pub async fn create_s3_client(destination: &S3Destination) -> Client {
    let region = Region::new(destination.region.clone());

    let S3Authentication::AccessKey {
        access_key,
        secret_key,
    } = &destination.auth;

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

    let sdk_config = config_loader.load().await;

    // Build S3-specific config with compatibility settings for S3-compatible providers
    let s3_config = aws_sdk_s3::config::Builder::from(&sdk_config)
        // Use path-style URLs (e.g., endpoint/bucket/key) instead of virtual-hosted style.
        // Required for most S3-compatible providers like Linode, MinIO, DigitalOcean Spaces
        .force_path_style(true)
        // Disable automatic request checksum calculation to avoid XAmzContentSHA256Mismatch
        // errors with S3-compatible providers that don't properly handle streaming checksums.
        .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
        .build();

    Client::from_conf(s3_config)
}

/// Tests connection to an S3 destination by attempting to list bucket contents.
///
/// # Errors
///
/// Returns an error if the connection fails or credentials are invalid.
pub async fn test_s3_connection(destination: &S3Destination) -> Result<(), S3Error> {
    debug!(
        "Testing S3 connection to bucket '{}' in region '{}'",
        destination.bucket, destination.region
    );

    let client = create_s3_client(destination).await;

    // Try to list objects (with max 1 result to minimize overhead)
    client
        .list_objects_v2()
        .bucket(&destination.bucket)
        .max_keys(1)
        .send()
        .await
        .map_err(|e| {
            error!(?e);
            S3Error::S3Operation(format!("Failed to list bucket contents: {e}"))
        })?;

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
pub async fn compress_and_upload(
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
    let client = create_s3_client(destination).await;

    let body = ByteStream::from_path(&compressed_path).await.map_err(|e| {
        error!(?e, "Failed to read compressed file for upload");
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
        .map_err(|e| {
            error!(?e, "Failed to upload to S3");
            S3Error::S3Operation(format!("Failed to upload to S3: {e}"))
        })?;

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

#[cfg(test)]
mod tests {
    use super::*;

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

        let S3Authentication::AccessKey {
            access_key,
            secret_key,
        } = &dest.auth;
        assert_eq!(access_key, "access123");
        assert_eq!(secret_key, "secret456");
    }

    // Note: Actual S3 operations require AWS credentials and live service
    // Integration tests should be run separately with proper test buckets
}
