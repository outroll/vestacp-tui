//! S3 destination configuration for backup storage.
//!
//! This module defines types for configuring S3-compatible object storage
//! destinations where backups can be uploaded.

use serde::{Deserialize, Serialize};

/// Authentication method for S3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[derive(Default)]
pub enum S3Authentication {
    /// Use environment variables, credentials file, or IAM role (AWS SDK default chain)
    #[default]
    Environment,
    /// Explicit access key and secret key
    AccessKey {
        /// AWS access key ID
        access_key: String,
        /// AWS secret access key (stored in plaintext - consider file permissions)
        secret_key: String,
    },
}

/// Configuration for an S3-compatible backup destination.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct S3Destination {
    /// Unique identifier for this destination
    pub id: String,
    /// Human-readable name
    pub name: String,
    /// S3 bucket name
    pub bucket: String,
    /// AWS region (e.g., "us-east-1")
    pub region: String,
    /// Optional custom endpoint for S3-compatible services (`MinIO`, `DigitalOcean` Spaces, etc.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Authentication method
    #[serde(default)]
    pub auth: S3Authentication,
    /// Optional path prefix within the bucket
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_prefix: Option<String>,
}

impl S3Destination {
    /// Creates a new S3 destination with environment-based authentication.
    #[must_use]
    pub fn new(id: String, name: String, bucket: String, region: String) -> Self {
        Self {
            id,
            name,
            bucket,
            region,
            endpoint: None,
            auth: S3Authentication::Environment,
            path_prefix: None,
        }
    }

    /// Creates a new S3 destination with access key authentication.
    #[must_use]
    pub fn new_with_keys(
        id: String,
        name: String,
        bucket: String,
        region: String,
        access_key: String,
        secret_key: String,
    ) -> Self {
        Self {
            id,
            name,
            bucket,
            region,
            endpoint: None,
            auth: S3Authentication::AccessKey {
                access_key,
                secret_key,
            },
            path_prefix: None,
        }
    }

    /// Sets a custom endpoint for S3-compatible services.
    #[must_use]
    pub fn with_endpoint(mut self, endpoint: String) -> Self {
        self.endpoint = Some(endpoint);
        self
    }

    /// Sets a path prefix within the bucket.
    #[must_use]
    pub fn with_path_prefix(mut self, prefix: String) -> Self {
        self.path_prefix = Some(prefix);
        self
    }

    /// Returns a display name for UI purposes.
    #[must_use]
    pub fn display_name(&self) -> String {
        format!("{} ({})", self.name, self.bucket)
    }

    /// Validates the configuration.
    ///
    /// # Errors
    ///
    /// Returns an error message if the configuration is invalid.
    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() {
            return Err("ID cannot be empty".to_string());
        }
        if self.name.is_empty() {
            return Err("Name cannot be empty".to_string());
        }
        if self.bucket.is_empty() {
            return Err("Bucket cannot be empty".to_string());
        }
        if self.region.is_empty() {
            return Err("Region cannot be empty".to_string());
        }

        // Validate access keys if using AccessKey auth
        if let S3Authentication::AccessKey {
            access_key,
            secret_key,
        } = &self.auth
        {
            if access_key.is_empty() {
                return Err("Access key cannot be empty".to_string());
            }
            if secret_key.is_empty() {
                return Err("Secret key cannot be empty".to_string());
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_s3_destination_new() {
        let dest = S3Destination::new(
            "id1".to_string(),
            "Production Backups".to_string(),
            "my-bucket".to_string(),
            "us-east-1".to_string(),
        );

        assert_eq!(dest.id, "id1");
        assert_eq!(dest.name, "Production Backups");
        assert_eq!(dest.bucket, "my-bucket");
        assert_eq!(dest.region, "us-east-1");
        assert_eq!(dest.auth, S3Authentication::Environment);
        assert!(dest.endpoint.is_none());
    }

    #[test]
    fn test_s3_destination_with_keys() {
        let dest = S3Destination::new_with_keys(
            "id1".to_string(),
            "Test".to_string(),
            "bucket".to_string(),
            "us-west-2".to_string(),
            "AKIAIOSFODNN7EXAMPLE".to_string(),
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_string(),
        );

        match dest.auth {
            S3Authentication::AccessKey {
                access_key,
                secret_key,
            } => {
                assert_eq!(access_key, "AKIAIOSFODNN7EXAMPLE");
                assert_eq!(secret_key, "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY");
            }
            S3Authentication::Environment => panic!("Expected AccessKey auth"),
        }
    }

    #[test]
    fn test_s3_destination_with_endpoint() {
        let dest = S3Destination::new(
            "id1".to_string(),
            "MinIO".to_string(),
            "backups".to_string(),
            "us-east-1".to_string(),
        )
        .with_endpoint("https://minio.example.com".to_string());

        assert_eq!(dest.endpoint, Some("https://minio.example.com".to_string()));
    }

    #[test]
    fn test_s3_destination_with_path_prefix() {
        let dest = S3Destination::new(
            "id1".to_string(),
            "Shared Bucket".to_string(),
            "company-backups".to_string(),
            "eu-west-1".to_string(),
        )
        .with_path_prefix("vestacp/".to_string());

        assert_eq!(dest.path_prefix, Some("vestacp/".to_string()));
    }

    #[test]
    fn test_s3_destination_display_name() {
        let dest = S3Destination::new(
            "id1".to_string(),
            "Production".to_string(),
            "prod-backups".to_string(),
            "us-east-1".to_string(),
        );

        assert_eq!(dest.display_name(), "Production (prod-backups)");
    }

    #[test]
    fn test_s3_destination_validate_success() {
        let dest = S3Destination::new(
            "id1".to_string(),
            "Valid".to_string(),
            "bucket".to_string(),
            "region".to_string(),
        );

        assert!(dest.validate().is_ok());
    }

    #[test]
    fn test_s3_destination_validate_empty_fields() {
        let tests = vec![
            (
                S3Destination::new(
                    String::new(),
                    "name".to_string(),
                    "bucket".to_string(),
                    "region".to_string(),
                ),
                "ID cannot be empty",
            ),
            (
                S3Destination::new(
                    "id".to_string(),
                    String::new(),
                    "bucket".to_string(),
                    "region".to_string(),
                ),
                "Name cannot be empty",
            ),
            (
                S3Destination::new(
                    "id".to_string(),
                    "name".to_string(),
                    String::new(),
                    "region".to_string(),
                ),
                "Bucket cannot be empty",
            ),
            (
                S3Destination::new(
                    "id".to_string(),
                    "name".to_string(),
                    "bucket".to_string(),
                    String::new(),
                ),
                "Region cannot be empty",
            ),
        ];

        for (dest, expected_error) in tests {
            let result = dest.validate();
            assert!(result.is_err());
            assert_eq!(result.unwrap_err(), expected_error);
        }
    }

    #[test]
    fn test_s3_destination_validate_empty_access_keys() {
        let mut dest = S3Destination::new_with_keys(
            "id".to_string(),
            "name".to_string(),
            "bucket".to_string(),
            "region".to_string(),
            String::new(),
            "secret".to_string(),
        );

        assert_eq!(dest.validate().unwrap_err(), "Access key cannot be empty");

        dest.auth = S3Authentication::AccessKey {
            access_key: "key".to_string(),
            secret_key: String::new(),
        };

        assert_eq!(dest.validate().unwrap_err(), "Secret key cannot be empty");
    }

    #[test]
    fn test_s3_authentication_serialization() {
        let env = S3Authentication::Environment;
        let json = serde_json::to_string(&env).expect("Failed to serialize");
        assert_eq!(json, r#"{"type":"environment"}"#);

        let keys = S3Authentication::AccessKey {
            access_key: "key123".to_string(),
            secret_key: "secret456".to_string(),
        };
        let json = serde_json::to_string(&keys).expect("Failed to serialize");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("Failed to parse");
        assert_eq!(parsed["type"], "access_key");
        assert_eq!(parsed["access_key"], "key123");
        assert_eq!(parsed["secret_key"], "secret456");
    }

    #[test]
    fn test_s3_destination_serialization_roundtrip() {
        let dest = S3Destination::new(
            "test-id".to_string(),
            "Test Destination".to_string(),
            "test-bucket".to_string(),
            "us-west-2".to_string(),
        )
        .with_endpoint("https://s3.example.com".to_string())
        .with_path_prefix("backups/".to_string());

        let json = serde_json::to_string(&dest).expect("Failed to serialize");
        let parsed: S3Destination = serde_json::from_str(&json).expect("Failed to deserialize");

        assert_eq!(parsed.id, dest.id);
        assert_eq!(parsed.name, dest.name);
        assert_eq!(parsed.bucket, dest.bucket);
        assert_eq!(parsed.region, dest.region);
        assert_eq!(parsed.endpoint, dest.endpoint);
        assert_eq!(parsed.auth, dest.auth);
        assert_eq!(parsed.path_prefix, dest.path_prefix);
    }
}
