use std::ops::{Deref, DerefMut};
use std::process::Command;

use serde::Deserialize;
use tracing::info;

use crate::models::IncusInvocationError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ListContainers(pub Vec<String>);

impl Deref for ListContainers {
    type Target = Vec<String>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ListContainers {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl ListContainers {
    /// Executes the `incus query /1.0/instances` command and parses the output into `Self`.
    #[tracing::instrument(err)]
    pub fn get() -> Result<Self, IncusInvocationError> {
        let output = Command::new("incus")
            .args(["query", "/1.0/instances"])
            .output()?;

        info!(?output, "Executed incus command");

        if !output.status.success() {
            let error_message = String::from_utf8_lossy(if !output.stderr.is_empty() {
                &output.stderr
            } else {
                &output.stdout
            })
            .to_string();
            return Err(IncusInvocationError::IncusError(error_message));
        }

        Ok(serde_json::from_slice(&output.stdout)?)
    }
}
