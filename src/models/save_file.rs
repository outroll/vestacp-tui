//! Save file structure for persisting application data.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::models::{Property, Settings};

/// The save file format containing properties and settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SaveFile {
    /// Application version that saved this file
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,

    /// List of properties (containers) managed by the app
    pub properties: Vec<Property>,

    /// Application settings
    #[serde(default)]
    pub settings: Settings,
}

impl SaveFile {
    /// Create a new `SaveFile` with the given properties and settings
    pub(crate) fn new(properties: Vec<Property>, settings: Settings) -> Self {
        Self {
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            properties,
            settings,
        }
    }

    /// Create a `SaveFile` with empty properties and default settings
    pub(crate) fn default() -> Self {
        Self {
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            properties: Vec::new(),
            settings: Settings::default(),
        }
    }

    /// Loads the save file from disk.
    ///
    /// If the file doesn't exist, creates an empty one with default properties and settings.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the file cannot be parsed or written.
    pub(crate) async fn load() -> Result<Self, crate::models::PersistencyError> {
        Self::load_from("vestacp_lite.json").await
    }

    /// Loads the save file from a specific path.
    ///
    /// If the file doesn't exist, creates an empty one with default properties and settings.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the file cannot be parsed or written.
    pub(crate) async fn load_from<P: AsRef<Path>>(
        path: P,
    ) -> Result<Self, crate::models::PersistencyError> {
        let path = path.as_ref();

        match tokio::fs::read_to_string(path).await {
            Ok(file_content) => {
                let save_file: Self = serde_json::from_str(&file_content)?;
                Ok(save_file)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // File doesn't exist, create an empty one
                let default_save_file = Self::default();
                default_save_file.save_to(path).await?;
                Ok(default_save_file)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Saves the save file to disk.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the data cannot be serialized or the file cannot be written.
    pub(crate) async fn save(&self) -> Result<(), crate::models::PersistencyError> {
        self.save_to("vestacp_lite.json").await
    }

    /// Saves the save file to a specific path.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the data cannot be serialized or the file cannot be written.
    pub(crate) async fn save_to<P: AsRef<Path>>(
        &self,
        path: P,
    ) -> Result<(), crate::models::PersistencyError> {
        let json = serde_json::to_string_pretty(self)?;
        tokio::fs::write(path, json).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_save_file() {
        let save_file = SaveFile::default();
        assert!(save_file.properties.is_empty());
        assert!(save_file.version.is_some());
        assert_eq!(
            save_file.version,
            Some(env!("CARGO_PKG_VERSION").to_string())
        );
    }

    #[test]
    fn test_new_save_file() {
        let properties = vec![];
        let settings = Settings::default();
        let save_file = SaveFile::new(properties.clone(), settings.clone());

        assert_eq!(save_file.properties, properties);
        assert_eq!(save_file.settings, settings);
        assert_eq!(
            save_file.version,
            Some(env!("CARGO_PKG_VERSION").to_string())
        );
    }

    #[test]
    fn test_serialization_roundtrip() {
        let original = SaveFile::default();
        let json = serde_json::to_string_pretty(&original).unwrap();
        let deserialized: SaveFile = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.version, original.version);
        assert_eq!(deserialized.properties.len(), original.properties.len());
        assert_eq!(deserialized.settings, original.settings);
    }

    #[test]
    fn test_backward_compatibility_missing_version() {
        // Test loading a file without version field (older format)
        let json = r#"{
            "properties": [],
            "settings": {}
        }"#;

        let save_file: SaveFile = serde_json::from_str(json).unwrap();
        assert!(save_file.version.is_none());
        assert!(save_file.properties.is_empty());
    }

    #[test]
    fn test_backward_compatibility_missing_settings() {
        // Test loading a file without settings field (older format)
        // Should use default settings due to #[serde(default)]
        let json = r#"{
            "version": "0.1.0",
            "properties": []
        }"#;

        let save_file: SaveFile = serde_json::from_str(json).unwrap();
        assert_eq!(save_file.version, Some("0.1.0".to_string()));
        assert_eq!(save_file.settings, Settings::default());
    }

    #[tokio::test]
    async fn test_save_and_load_from_path() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("test_save.json");

        // Create and save a file
        let original = SaveFile::default();
        original.save_to(&file_path).await.unwrap();

        // Verify file was created
        assert!(file_path.exists());

        // Load the file back
        let loaded = SaveFile::load_from(&file_path).await.unwrap();

        assert_eq!(loaded.version, original.version);
        assert_eq!(loaded.properties.len(), original.properties.len());
        assert_eq!(loaded.settings, original.settings);
    }

    #[tokio::test]
    async fn test_load_creates_default_when_missing() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("nonexistent.json");

        // File doesn't exist yet
        assert!(!file_path.exists());

        // Load should create the default file
        let loaded = SaveFile::load_from(&file_path).await.unwrap();

        // File should now exist
        assert!(file_path.exists());

        // Should have default content
        assert!(loaded.properties.is_empty());
        assert_eq!(loaded.settings, Settings::default());

        // Verify the file content is valid JSON
        let file_content = tokio::fs::read_to_string(&file_path).await.unwrap();
        let _: SaveFile = serde_json::from_str(&file_content).unwrap();
    }

    #[tokio::test]
    async fn test_load_from_invalid_json() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("invalid.json");

        // Write invalid JSON
        tokio::fs::write(&file_path, "{invalid json}")
            .await
            .unwrap();

        // Load should return an error
        let result = SaveFile::load_from(&file_path).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_load_idempotent() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file_path = temp_dir.path().join("idempotent.json");

        // First load - should create file
        let first_load = SaveFile::load_from(&file_path).await.unwrap();

        // Second load - should load the same file
        let second_load = SaveFile::load_from(&file_path).await.unwrap();

        assert_eq!(first_load.version, second_load.version);
        assert_eq!(first_load.properties.len(), second_load.properties.len());
        assert_eq!(first_load.settings, second_load.settings);
    }
}
