//! Application settings and configuration.

use serde::{Deserialize, Serialize};

/// Auto-update behavior settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoUpdateSetting {
    /// Automatically update without prompting
    Always,
    /// Prompt the user before updating (default)
    Prompt,
    /// Never check for updates
    Never,
}

impl Default for AutoUpdateSetting {
    fn default() -> Self {
        Self::Prompt
    }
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
}
