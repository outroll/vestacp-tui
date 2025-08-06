use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::ui::widgets::PropertyList;
use crate::{
    container_ctrl::ContainerOperationError,
    models::{PersistencyError, Template, status::ContainerStatus},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property {
    pub name: String,
    pub domain: String,
    #[serde(with = "serde_template_by_name")]
    pub template: Arc<RwLock<Template>>,
    pub aliases: HashSet<String>,
    pub custom_params: String,
    pub containers: Vec<String>, // Only container names
    pub deployment_key: Option<String>,
}

mod serde_template_by_name {
    use std::sync::{Arc, RwLock};

    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use tracing::error;

    use crate::models::TEMPLATES;

    use super::Template;

    pub(super) fn serialize<S>(template: &Arc<RwLock<Template>>, ser: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        template
            .read()
            .expect("No other thread should have run")
            .name
            .serialize(ser)
    }

    pub(super) fn deserialize<'de, D>(de: D) -> Result<Arc<RwLock<Template>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let template_name = String::deserialize(de)?;
        TEMPLATES
            .get(&template_name)
            .ok_or_else(|| {
                error!(%template_name, "Error deserializing property: Template not found.");
                D::Error::custom(format!("Template '{template_name}' not found"))
            })
            .cloned()
    }
}

impl Property {
    pub const ALIASES_SEPARATOR: &str = ";";
    const SAVE_PATH: &str = "vestacp_properties.json";

    pub fn parse_semi_separated(string: &str) -> HashSet<String> {
        string
            .split_terminator(Self::ALIASES_SEPARATOR)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    }

    pub fn load_properties() -> Result<Vec<Self>, PersistencyError> {
        let file_content = std::fs::read_to_string(Self::SAVE_PATH)?;
        let mut json: serde_json::Value = serde_json::from_str(&file_content)?;
        let Some(props) = json.get_mut("properties") else {
            return Err(PersistencyError::Format(
                "the saved JSON does not contain a 'properties' key".to_string(),
            ));
        };
        Ok(serde_json::from_value(props.take())?)
    }

    pub fn get_container_status(
        &self,
    ) -> HashMap<String, Result<ContainerStatus, ContainerOperationError>> {
        self.containers
            .iter()
            .map(|c| (c.to_string(), ContainerStatus::get(c)))
            .collect()
    }

    pub fn save_properties(properties: &[Self]) -> Result<(), PersistencyError> {
        let mut obj = serde_json::Map::new();
        obj.insert("properties".to_string(), serde_json::to_value(properties)?);
        let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;
        std::fs::write(Self::SAVE_PATH, json)?;
        Ok(())
    }

    pub fn finish_create_property(
        mut self,
        list: &mut PropertyList,
        vars: &HashMap<String, HashMap<String, String>>,
    ) -> Result<(), ContainerOperationError> {
        // Create container and capture output
        self.create_containers(vars)?;

        list.push(self);
        // Save property to projects.json
        Property::save_properties(list)?;
        Ok(())
    }
}

impl Display for Property {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} ({}, {})",
            self.name,
            self.domain,
            self.template
                .read()
                .expect("No other thread should run")
                .name
        )
    }
}
