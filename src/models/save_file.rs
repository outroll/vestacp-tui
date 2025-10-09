//! Save file structure for persisting application data.

use serde::{Deserialize, Serialize};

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
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the file cannot be read or parsed.
    pub(crate) async fn load() -> Result<Self, crate::models::PersistencyError> {
        const SAVE_PATH: &str = "vestacp_lite.json";
        let file_content = tokio::fs::read_to_string(SAVE_PATH).await?;
        let save_file: Self = serde_json::from_str(&file_content)?;
        Ok(save_file)
    }

    /// Saves the save file to disk.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the data cannot be serialized or the file cannot be written.
    pub(crate) async fn save(&self) -> Result<(), crate::models::PersistencyError> {
        const SAVE_PATH: &str = "vestacp_lite.json";
        let json = serde_json::to_string_pretty(self)?;
        tokio::fs::write(SAVE_PATH, json).await?;
        Ok(())
    }
}
