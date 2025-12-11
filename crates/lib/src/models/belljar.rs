//! Belljar configuration management.
//!
//! This module provides types and functions for managing Belljar reverse proxy
//! configuration. All interactions with Belljar config files must go through
//! these DTOs to ensure type safety and consistency.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

/// Marker trait for types that can interact with Belljar configuration files.
///
/// This trait enforces that all file operations go through the proper DTO types,
/// preventing direct file manipulation and ensuring type safety.
#[allow(async_fn_in_trait)] // This trait is only used internally
pub trait BelljarConfigAccess: Sized {
    /// Load configuration from the Belljar config file.
    ///
    /// # Errors
    ///
    /// Returns a `BelljarError` if the file cannot be read or parsed.
    async fn load_from_file(path: impl AsRef<Path>) -> Result<Self, BelljarError>;

    /// Save configuration to the Belljar config file.
    ///
    /// # Errors
    ///
    /// Returns a `BelljarError` if the file cannot be written.
    async fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), BelljarError>;
}

/// Errors that can occur during Belljar configuration operations.
#[derive(Debug, Error)]
pub enum BelljarError {
    /// File system I/O error
    #[error(transparent)]
    IO(#[from] std::io::Error),
    /// JSON serialization/deserialization error
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
    /// Email is required but not provided
    #[error("Email is required for Belljar configuration")]
    EmailRequired,
    /// Property not found in configuration
    #[error("Property '{0}' not found in Belljar configuration")]
    PropertyNotFound(String),
}

/// Complete Belljar configuration.
///
/// This represents the entire `belljar/config.json` file structure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BelljarConfig {
    /// Email address for Let's Encrypt certificate registration
    pub email: String,

    /// Optional cache directory for certificates (default: "./certs")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache_dir: Option<String>,

    /// Optional HTTP port (default: ":80")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_port: Option<String>,

    /// Optional HTTPS port (default: ":443")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub https_port: Option<String>,

    /// Optional listen IP (default: "0.0.0.0")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listen_ip: Option<String>,

    /// Optional configuration update interval in seconds (default: "60")
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration_update_interval: Option<String>,

    /// Map of domain names to their proxy configurations
    pub properties: HashMap<String, BelljarProperty>,
}

impl BelljarConfig {
    /// Path to the Belljar configuration file
    pub const CONFIG_PATH: &'static str = "./belljar/config.json";

    /// Create a new Belljar configuration with the given email.
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            cache_dir: None,
            http_port: None,
            https_port: None,
            listen_ip: None,
            configuration_update_interval: None,
            properties: HashMap::new(),
        }
    }

    /// Add or update a property in the configuration.
    ///
    /// If the property already exists, it will be merged with the new configuration,
    /// preserving any fields not provided in the new config.
    pub fn upsert_property(&mut self, domain: String, property: BelljarProperty) {
        self.properties
            .entry(domain)
            .and_modify(|existing| {
                // Merge: update origin and aliases, but preserve other fields
                existing.origin.clone_from(&property.origin);
                existing.aliases.clone_from(&property.aliases);
                // Rules are preserved if they exist
            })
            .or_insert(property);
    }

    /// Remove a property from the configuration.
    pub fn remove_property(&mut self, domain: &str) -> Option<BelljarProperty> {
        self.properties.remove(domain)
    }

    /// Get a reference to a property in the configuration.
    #[cfg(test)]
    #[must_use]
    pub fn get_property(&self, domain: &str) -> Option<&BelljarProperty> {
        self.properties.get(domain)
    }
}

impl BelljarConfigAccess for BelljarConfig {
    async fn load_from_file(path: impl AsRef<Path>) -> Result<Self, BelljarError> {
        let content = tokio::fs::read_to_string(path).await?;
        let config: Self = serde_json::from_str(&content)?;
        Ok(config)
    }

    async fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), BelljarError> {
        // Ensure the directory exists
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let json = serde_json::to_string_pretty(self)?;
        tokio::fs::write(path, json).await?;
        Ok(())
    }
}

/// Property-specific proxy configuration for Belljar.
///
/// This represents a single domain's configuration within the Belljar config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BelljarProperty {
    /// Origin server URL (e.g., "<http://172.236.35.46>")
    pub origin: String,

    /// Optional domain aliases
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,

    /// Optional routing and security rules
    ///
    /// Note: This is preserved during merges but not automatically generated
    /// by vestacp-lite. Users can manually edit this in the config file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<serde_json::Value>,
}

impl BelljarProperty {
    /// Create a new Belljar property configuration with the given origin.
    pub fn new(origin: impl Into<String>) -> Self {
        Self {
            origin: origin.into(),
            aliases: None,
            rules: None,
        }
    }

    /// Set aliases for this property.
    #[must_use]
    pub fn with_aliases(mut self, aliases: Vec<String>) -> Self {
        self.aliases = Some(aliases);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_belljar_config_creation() {
        let config = BelljarConfig::new("test@example.com");
        assert_eq!(config.email, "test@example.com");
        assert!(config.properties.is_empty());
    }

    #[test]
    fn test_property_upsert() {
        let mut config = BelljarConfig::new("test@example.com");

        // Add new property
        let property = BelljarProperty::new("http://192.168.1.100")
            .with_aliases(vec!["www.example.com".to_string()]);
        config.upsert_property("example.com".to_string(), property);

        assert_eq!(config.properties.len(), 1);
        assert_eq!(
            config.get_property("example.com").unwrap().origin,
            "http://192.168.1.100"
        );

        // Update existing property
        let updated_property = BelljarProperty::new("http://192.168.1.101").with_aliases(vec![
            "www.example.com".to_string(),
            "api.example.com".to_string(),
        ]);
        config.upsert_property("example.com".to_string(), updated_property);

        assert_eq!(config.properties.len(), 1);
        assert_eq!(
            config.get_property("example.com").unwrap().origin,
            "http://192.168.1.101"
        );
        assert_eq!(
            config
                .get_property("example.com")
                .unwrap()
                .aliases
                .as_ref()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn test_property_removal() {
        let mut config = BelljarConfig::new("test@example.com");
        let property = BelljarProperty::new("http://192.168.1.100");
        config.upsert_property("example.com".to_string(), property);

        assert_eq!(config.properties.len(), 1);

        let removed = config.remove_property("example.com");
        assert!(removed.is_some());
        assert_eq!(config.properties.len(), 0);
    }

    #[tokio::test]
    async fn test_serialization() {
        let mut config = BelljarConfig::new("test@example.com");
        let property = BelljarProperty::new("http://192.168.1.100")
            .with_aliases(vec!["www.example.com".to_string()]);
        config.upsert_property("example.com".to_string(), property);

        let json = serde_json::to_string_pretty(&config).unwrap();
        let deserialized: BelljarConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.email, config.email);
        assert_eq!(deserialized.properties.len(), config.properties.len());
    }
}
