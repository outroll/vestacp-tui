//! Application settings and configuration.

use serde::{Deserialize, Serialize};

use crate::models::{BackupType, S3Destination};

/// Auto-update behavior settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum AutoUpdateSetting {
    /// Automatically update without prompting
    Always,
    /// Prompt the user before updating (default)
    #[default]
    Prompt,
    /// Never check for updates
    Never,
}


impl std::fmt::Display for AutoUpdateSetting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Always => write!(f, "Always"),
            Self::Prompt => write!(f, "Prompt"),
            Self::Never => write!(f, "Never"),
        }
    }
}

impl AutoUpdateSetting {
    /// Cycle to the next setting: Prompt → Always → Never → Prompt
    #[must_use]
    pub fn cycle(self) -> Self {
        match self {
            Self::Prompt => Self::Always,
            Self::Always => Self::Never,
            Self::Never => Self::Prompt,
        }
    }
}

/// Application settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Auto-update behavior
    #[serde(default)]
    pub autoupdate: AutoUpdateSetting,

    /// Configured S3 destinations for backups
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub s3_destinations: Vec<S3Destination>,

    /// Last used backup type (for UI convenience)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_backup_type: Option<BackupType>,

    /// Last used S3 destination ID (for UI convenience)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_s3_destination_id: Option<String>,
}
