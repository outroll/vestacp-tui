//! Persistence layer for application data.

use crate::models::{PersistencyError, Property, SaveFile, Settings};

/// Loads properties and settings from the saved JSON file.
///
/// # Errors
///
/// Returns a `PersistencyError` if the file cannot be read, parsed, or doesn't
/// contain the expected structure.
pub(crate) async fn load() -> Result<(Vec<Property>, Settings), PersistencyError> {
    let save_file = SaveFile::load().await?;
    Ok((save_file.properties, save_file.settings))
}

/// Saves properties and settings to the JSON file.
///
/// # Errors
///
/// Returns a `PersistencyError` if the data cannot be serialized or the file cannot be written.
pub(crate) async fn save(
    properties: &[Property],
    settings: &Settings,
) -> Result<(), PersistencyError> {
    let save_file = SaveFile::new(properties.to_vec(), settings.clone());
    save_file.save().await
}
