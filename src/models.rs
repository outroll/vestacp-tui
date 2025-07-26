use std::collections::HashSet;
use std::fmt::Display;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod list_container;
pub mod status;

#[derive(Debug, Error)]
pub enum IncusInvocationError {
    #[error(transparent)]
    Deserialization(#[from] serde_json::Error),
    #[error(transparent)]
    CommandInvocation(#[from] std::io::Error),
    #[error("Incus/LXC command returned error:\n{0}")]
    IncusError(String),
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct ContainerConfig {
    pub name: String,
    pub image: String,
    pub project: Option<String>,
    // Add more fields as needed
}

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct Property {
    pub name: String,
    pub domain: String,
    pub template: String,
    pub aliases: HashSet<String>,
    pub custom_params: String,
    pub containers: Vec<String>,        // Only container names
    pub deployment_key: Option<String>, // New field for deployment key
}

impl Property {
    pub const ALIASES_SEPARATOR: &str = ";";

    pub fn parse_aliases(string: &str) -> HashSet<String> {
        string
            .split_terminator(Self::ALIASES_SEPARATOR)
            .filter_map(|s| {
                let s = s.trim();
                if s.is_empty() {
                    None
                } else {
                    Some(s.to_string())
                }
            })
            .collect()
    }
}

impl Display for Property {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}, {})", self.name, self.domain, self.template)
    }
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

#[derive(Debug, Clone, Deserialize)]
pub struct Template {
    pub name: String,
    pub description: String,
    pub containers: Vec<String>,
    pub ports: Vec<u16>,
    pub download_url: String,
}
