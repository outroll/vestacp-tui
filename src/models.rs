use std::fmt::Display;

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

use serde::{Deserialize, Serialize};
use thiserror::Error;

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
    pub custom_params: String,
    pub containers: Vec<String>,        // Only container names
    pub deployment_key: Option<String>, // New field for deployment key
}

impl Display for Property {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}, {})", self.name, self.domain, self.template)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TemplateEntry {
    pub name: String,
    pub description: String,
    pub containers: Vec<String>,
    pub ports: Vec<u16>,
    pub download_url: String,
}
