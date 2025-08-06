use thiserror::Error;

pub(crate) mod status;

mod template;
pub(crate) use template::{ContainerTemplateError, TEMPLATES, Template};
mod property;
pub(crate) use property::Property;

#[derive(Debug, Error)]
pub enum PersistencyError {
    #[error(transparent)]
    IO(#[from] std::io::Error),
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
    #[error("Error with save file format: {0}")]
    Format(String),
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
}

pub struct Deployment {
    // Git historically uses SHA-1 hashes for commit IDs and object naming,
    // which are 20 bytes in length. However, starting in recent years,
    // Git has introduced optional support for SHA-256, which produces
    // hashes of 32 bytes (256 bits). This transition is ongoing and
    // not yet the default in most environments. Also, not storing String
    // allows us to bypass UTF-8 encoding and decoding.
    pub commit_hash: Vec<u8>,
    pub timestamp: String, // TODO chrono
    pub size_bytes: u128,
}
