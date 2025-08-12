use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::incus::{ContainerOperationError, clean_identifier};
use crate::models::{PersistencyError, Template, status::ContainerStatus};
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::PropertyCreationError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property {
    pub name: String,
    pub domain: String,
    #[serde(with = "serde_template_by_name")]
    pub template: Arc<RwLock<Template>>,
    pub aliases: HashSet<String>,
    pub custom_params: String,
    pub deployment_key: Option<String>,
    #[serde(serialize_with = "serialize_variables_with_secrets")]
    pub variables: HashMap<String, HashMap<String, String>>, // Container ID -> Variable name -> Variable value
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

const PRIVATE_PLACEHOLDER: &str = "[private]";

pub(super) fn serialize_variables_with_secrets<S>(
    variables: &HashMap<String, HashMap<String, String>>,
    ser: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let sanitized_variables: HashMap<&str, HashMap<&str, &str>> = variables
        .iter()
        .map(|(container_id, container_vars)| {
            let sanitized_vars: HashMap<&str, &str> = container_vars
                .iter()
                .map(|(var_name, var_value)| {
                    if var_name.to_lowercase().starts_with("secret_") {
                        (var_name.as_str(), PRIVATE_PLACEHOLDER)
                    } else {
                        (var_name.as_str(), var_value.as_str())
                    }
                })
                .collect();
            (container_id.as_str(), sanitized_vars)
        })
        .collect();

    sanitized_variables.serialize(ser)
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
        self.get_container_names()
            .into_iter()
            .map(|c| (c.clone(), ContainerStatus::get(&c)))
            .collect()
    }

    /// Get the actual container instance names (e.g., "property-name-container-id")
    pub fn get_container_names(&self) -> Vec<String> {
        let clean_name = clean_identifier(&self.name);
        self.variables
            .keys()
            .map(|container_id| format!("{clean_name}-{}", clean_identifier(container_id)))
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
    ) -> Result<(), PropertyCreationError> {
        // Check for port conflicts before creating the property
        if let Err(err) = self.check_port_conflicts(list) {
            tracing::error!(?err, "Port conflict detected while creating property.");
            return Err(err);
        }

        self.update_variables_from_template();

        // Create container and capture output
        self.create_containers()?;

        list.push(self);
        // Save property to projects.json
        Property::save_properties(list).map_err(ContainerOperationError::PersistencyError)?;
        Ok(())
    }

    fn update_variables_from_template(&mut self) {
        for container in &mut self
            .template
            .write()
            .expect("Only one thread should run for now")
            .containers
        {
            let container_vars = self
                .variables
                .get(&container.name)
                .cloned()
                .unwrap_or_default();
            debug!(%container.name, ?container_vars);
            self.variables
                .insert(container.name.to_string(), container_vars);
        }
    }

    /// Check for port conflicts in the given variables against all existing properties
    fn check_port_conflicts(
        &self,
        existing_properties: &[Property],
    ) -> Result<(), PropertyCreationError> {
        let mut ports = HashMap::new();

        for (property_name, property_vars) in existing_properties
            .iter()
            .map(|p| (&p.name, &p.variables))
            .chain([(&self.name, &self.variables)])
        {
            for (container_name, container_vars) in property_vars {
                for (var_name, var_value) in container_vars
                    .iter()
                    .filter(|(name, _)| name.to_lowercase().ends_with("_port"))
                {
                    if let Some((var_name, container_name, property_name)) =
                        ports.insert(var_value, (var_name, container_name, property_name))
                    {
                        // A port conflict was found
                        return Err(PropertyCreationError::PortConflict {
                            port: var_value.clone(),
                            existing_property: property_name.to_string(),
                            existing_container: container_name.to_string(),
                            existing_variable: var_name.to_string(),
                        });
                    }
                }
            }
        }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Template;
    use std::sync::{Arc, RwLock};

    fn create_test_property(
        name: &str,
        variables: HashMap<String, HashMap<String, String>>,
    ) -> Property {
        // Create a dummy template for testing
        let template = Arc::new(RwLock::new(Template {
            name: "test".to_string(),
            description: "Test template".to_string(),
            containers: vec![],
        }));

        Property {
            name: name.to_string(),
            domain: "test.com".to_string(),
            template,
            aliases: HashSet::new(),
            custom_params: String::new(),
            deployment_key: None,
            variables,
        }
    }

    #[test]
    fn test_port_conflict_detection() {
        // Create existing property with port 80
        let mut existing_vars = HashMap::new();
        let mut container_vars = HashMap::new();
        container_vars.insert("listen_port".to_string(), "80".to_string());
        existing_vars.insert("web".to_string(), container_vars);

        let existing_property = create_test_property("existing", existing_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port 80
        let mut new_vars = HashMap::new();
        let mut new_container_vars = HashMap::new();
        new_container_vars.insert("http_port".to_string(), "80".to_string());
        new_vars.insert("server".to_string(), new_container_vars);

        let new_property = create_test_property("new_property", new_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
        if let Err(PropertyCreationError::PortConflict {
            port,
            existing_property,
            existing_container,
            existing_variable,
        }) = result
        {
            assert_eq!(port, "80");
            assert_eq!(existing_property, "existing");
            assert_eq!(existing_container, "web");
            assert_eq!(existing_variable, "listen_port");
        } else {
            panic!("Expected PortConflict error");
        }
    }

    #[test]
    fn test_no_port_conflict() {
        // Create existing property with port 80
        let mut existing_vars = HashMap::new();
        let mut container_vars = HashMap::new();
        container_vars.insert("listen_port".to_string(), "80".to_string());
        existing_vars.insert("web".to_string(), container_vars);

        let existing_property = create_test_property("existing", existing_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with different port 8080
        let mut new_vars = HashMap::new();
        let mut new_container_vars = HashMap::new();
        new_container_vars.insert("http_port".to_string(), "8080".to_string());
        new_vars.insert("server".to_string(), new_container_vars);

        let new_property = create_test_property("new_property", new_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_ok());
    }

    #[test]
    fn test_case_insensitive_port_detection() {
        // Create existing property with port 80 using uppercase PORT
        let mut existing_vars = HashMap::new();
        let mut container_vars = HashMap::new();
        container_vars.insert("HTTP_PORT".to_string(), "80".to_string());
        existing_vars.insert("web".to_string(), container_vars);

        let existing_property = create_test_property("existing", existing_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using lowercase port
        let mut new_vars = HashMap::new();
        let mut new_container_vars = HashMap::new();
        new_container_vars.insert("listen_port".to_string(), "80".to_string());
        new_vars.insert("server".to_string(), new_container_vars);

        let new_property = create_test_property("new_property", new_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_case_insensitive_inconsistent_port_detection() {
        // Create existing property with port 80 using uppercase PORT
        let mut existing_vars = HashMap::new();
        let mut container_vars = HashMap::new();
        container_vars.insert("HTTP_PorT".to_string(), "80".to_string());
        existing_vars.insert("web".to_string(), container_vars);

        let existing_property = create_test_property("existing", existing_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using lowercase port
        let mut new_vars = HashMap::new();
        let mut new_container_vars = HashMap::new();
        new_container_vars.insert("listen_poRt".to_string(), "80".to_string());
        new_vars.insert("server".to_string(), new_container_vars);

        let new_property = create_test_property("new_property", new_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_secret_variable_serialization() {
        // Create a property with both regular and secret variables
        let mut vars = HashMap::new();
        let mut container_vars = HashMap::new();
        container_vars.insert("regular_var".to_string(), "regular_value".to_string());
        container_vars.insert("secret_password".to_string(), "very_secret".to_string());
        container_vars.insert("SECRET_TOKEN".to_string(), "another_secret".to_string());
        container_vars.insert("Secret_Key".to_string(), "mixed_case_secret".to_string());
        container_vars.insert("not_secret_port".to_string(), "8080".to_string());
        vars.insert("web".to_string(), container_vars);

        let property = create_test_property("test_secrets", vars);

        // Serialize the property
        let serialized = serde_json::to_string(&property).expect("Failed to serialize property");

        // Check that secret variables are replaced with [private]
        assert!(serialized.contains("\"regular_var\":\"regular_value\""));
        assert!(serialized.contains("\"not_secret_port\":\"8080\""));
        assert!(serialized.contains("\"secret_password\":\"[private]\""));
        assert!(serialized.contains("\"SECRET_TOKEN\":\"[private]\""));
        assert!(serialized.contains("\"Secret_Key\":\"[private]\""));

        // Ensure actual secret values are not in the serialized output
        assert!(!serialized.contains("very_secret"));
        assert!(!serialized.contains("another_secret"));
        assert!(!serialized.contains("mixed_case_secret"));
    }
}
