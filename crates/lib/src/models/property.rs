use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::{Arc, RwLock};

use futures::future::join_all;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::incus::{InstanceOperationError, delete_instance};

use crate::models::instance::Instance;
use crate::models::{InstanceTemplateError, PersistencyError, Template, status::InstanceStatus};

/// Errors that can occur during property creation.
#[derive(Debug, Error)]
pub enum PropertyCreationError {
    /// Property name was empty
    #[error("Name cannot be empty")]
    NameCannotBeEmpty,
    /// Property name contains invalid characters
    #[error("Name can only contains a-zA-Z0-9 and hyphen/dash '-'")]
    NameOnlyAlphanumericAndDash,
    /// No template was selected
    #[error("Template not selected")]
    TemplateIsNone,
    /// HTTP request error
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    /// Template processing error
    #[error(transparent)]
    InstanceTemplate(#[from] InstanceTemplateError),
    /// Port is already in use by another property
    #[error(
        "Port conflict: Port {port} is already used by property '{property}' in instance '{instance}' (variable '{variable}')"
    )]
    PortConflict {
        /// The conflicting port number
        port: u16,
        /// Name of the property using this port
        property: String,
        /// Name of the instance using this port
        instance: String,
        /// Name of the variable defining this port
        variable: String,
    },
    /// Error persisting data
    #[error(transparent)]
    Persistency(#[from] PersistencyError),
    /// Error during instance operation
    #[error(transparent)]
    InstanceOperation(#[from] InstanceOperationError),
}

/// A property represents a deployable service consisting of one or more instances.
/// The main unit of management in vestacp-lite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property {
    /// The unique name of the property
    pub name: String,
    /// The unique domain associated with this property
    pub domain: String,
    /// The template that defines the instances for this property
    #[serde(with = "serde_template_by_name")]
    pub template: Arc<RwLock<Template>>,
    /// The instances that belong to this property
    pub instances: Vec<Instance>,
    /// Alternative domain names for this property
    pub aliases: HashSet<String>,
    /// Custom parameters for deployment
    pub custom_params: String,
    /// Optional deployment key for CI/CD integration
    pub deployment_key: Option<String>,
}

impl PartialEq for Property {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for Property {}

mod serde_template_by_name {
    use std::sync::{Arc, RwLock};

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
            .expect("No other thread that writes should have run")
            .name
            .serialize(ser)
    }

    pub(super) fn deserialize<'de, D>(de: D) -> Result<Arc<RwLock<Template>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let template_name = String::deserialize(de)?;

        // Determine the appropriate error message based on TEMPLATES cache state
        let description = match TEMPLATES.get() {
            None => {
                // Template cache not initialized - likely offline or initialization failed
                error!(
                    %template_name,
                    "Template not found: cache not initialized. \
                     Template server may be unreachable."
                );
                format!("You're offline - '{template_name}' unavailable")
            }
            Some(templates) if templates.is_empty() => {
                // Template cache initialized but empty - offline or server error
                error!(
                    %template_name,
                    "Template not found: cache is empty. \
                     Template server may be unreachable or returned no templates."
                );
                format!("You're offline - '{template_name}' unavailable")
            }
            Some(templates) => {
                // Template cache initialized and populated
                if let Some(template) = templates.get(&template_name) {
                    return Ok(template.clone());
                }
                // Template genuinely doesn't exist
                error!(
                    %template_name,
                    "Template not found: '{}' does not exist in the template catalog.",
                    template_name
                );
                format!("Template '{template_name}' not found")
            }
        };

        // Create a placeholder template
        // This allows the app to start even when templates are missing
        let placeholder = Template {
            name: template_name.clone(),
            description,
            instances: Vec::new(),
        };

        Ok(Arc::new(RwLock::new(placeholder)))
    }
}

impl Property {
    /// Separator character used between aliases in configuration strings.
    pub const ALIASES_SEPARATOR: &str = ";";
    const SAVE_PATH: &str = "vestacp_lite.json";

    /// Parses a semicolon-separated string into a set of trimmed, non-empty strings.
    ///
    /// # Examples
    ///
    /// ```
    /// # use vestacp_lite_lib::models::Property;
    /// let aliases: Vec<String> = Property::parse_semi_separated("www.example.com; api.example.com; ").collect();
    /// assert_eq!(aliases, vec!["www.example.com", "api.example.com"]);
    /// ```
    pub fn parse_semi_separated(string: &str) -> impl Iterator<Item = String> {
        string
            .split_terminator(Self::ALIASES_SEPARATOR)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    }

    /// Gets the current status of all instances belonging to this property.
    ///
    /// Returns a vector where each entry contains the instance name and either the
    /// instance status or an error if the status couldn't be retrieved.
    pub async fn get_instance_status(
        &self,
    ) -> Vec<(&String, Result<InstanceStatus, InstanceOperationError>)> {
        let futures = self
            .instances
            .iter()
            .map(|instance| async move { (&instance.name, instance.get_status().await) });
        join_all(futures).await
    }

    /// Saves properties and settings to the JSON file.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the properties cannot be serialized,
    /// the file cannot be locked, or the file cannot be written.
    pub async fn save_properties<'a>(
        properties: impl IntoIterator<Item = &'a Self>,
        settings: &crate::models::Settings,
    ) -> Result<(), PersistencyError> {
        // Serialize the data
        let mut obj = serde_json::Map::new();
        obj.insert("version".to_string(), env!("CARGO_PKG_VERSION").into());
        obj.insert(
            "properties".to_string(),
            serde_json::to_value(properties.into_iter().collect::<Vec<_>>())?,
        );
        obj.insert("settings".to_string(), serde_json::to_value(settings)?);
        let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;

        tokio::fs::write(Self::SAVE_PATH, json).await?;
        Ok(())
    }

    /// Finalizes the creation of a property by validating port conflicts and creating instances.
    ///
    /// This method performs the following steps:
    /// 1. Checks for port conflicts with existing properties
    /// 2. Updates variables from the template
    /// 3. Creates the instances
    /// 4. Adds the property to the list and saves to disk
    ///
    /// # Errors
    ///
    /// Returns a `PropertyCreationError` if port conflicts are detected or instance
    /// creation fails.
    pub async fn finish_create_property(
        mut self,
        properties: &mut Vec<Property>,
        settings: &crate::models::Settings,
    ) -> Result<(), PropertyCreationError> {
        // Check for port conflicts before creating the property
        if let Err(err) = self.check_port_conflicts(properties.iter()) {
            tracing::error!(?err, "Port conflict detected while creating property.");
            return Err(err);
        }

        self.create_instances().await?;

        properties.push(self);
        Ok(Property::save_properties(properties.iter(), settings).await?)
    }

    /// Checks for port conflicts between this property and existing properties.
    ///
    /// This method scans all variables ending with "_port" (case-insensitive) across
    /// all instances in all properties to detect conflicts.
    ///
    /// # Errors
    ///
    /// Returns a `PropertyCreationError::PortConflict` if a port is already in use
    /// by another property.
    ///
    /// # Examples
    ///
    /// Port conflicts are detected when two properties try to use the same port:
    /// - Property A: instance "web" has variable `listen_port` = "80"
    /// - Property B: instance "server" has variable `http_port` = "80"
    ///
    /// This would result in a port conflict error.
    fn check_port_conflicts<'a>(
        &'a self,
        existing_properties: impl IntoIterator<Item = &'a Property>,
    ) -> Result<(), PropertyCreationError> {
        // Collect all properties to check (existing + current)
        let all_props = std::iter::once(self).chain(existing_properties);

        let mut port_set = HashSet::with_capacity(all_props.size_hint().0);

        for property in all_props {
            for instance in &property.instances {
                for (var_name, port) in instance.ports_used() {
                    if !port_set.insert(port) {
                        // A port conflict was found
                        return Err(PropertyCreationError::PortConflict {
                            port,
                            property: property.name.clone(),
                            instance: instance.name.clone(),
                            variable: var_name.to_string(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// Gets the origin IP address for the first instance of this property.
    ///
    /// Returns the first non-loopback IPv4 address found in the instance's network interfaces,
    /// formatted as an HTTP URL (e.g., `<http://172.236.35.46>`).
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The property has no instances
    /// - The instance status cannot be retrieved
    /// - No suitable IPv4 address is found
    pub async fn get_origin_url(&self) -> Result<String, InstanceOperationError> {
        let instance = self.instances.first().ok_or_else(|| {
            InstanceOperationError::InstanceNotFound(format!(
                "Property '{}' has no instances",
                self.name
            ))
        })?;

        let status = instance.get_status().await?;

        // Find first non-loopback IPv4 address
        let Some(network) = status.network else {
            return Err(InstanceOperationError::InstanceNotFound(format!(
                "No network information available for instance '{}'",
                instance.name
            )));
        };
        let ip = network
            .values()
            .flat_map(|iface| &iface.addresses)
            .find(|addr| addr.family == "inet" && addr.address != "127.0.0.1")
            .map(|addr| &addr.address)
            .ok_or_else(|| {
                InstanceOperationError::InstanceNotFound(format!(
                    "No suitable IPv4 address found for instance '{}'",
                    instance.name
                ))
            })?;

        Ok(format!("http://{ip}"))
    }

    /// Updates or creates the Belljar configuration for this property.
    ///
    /// This method will:
    /// 1. Load the existing Belljar config (or create a new one with the provided email)
    /// 2. Get the origin IP from the first instance
    /// 3. Update the property configuration with the origin and aliases
    /// 4. Save the config back to disk
    ///
    /// # Errors
    ///
    /// Returns a `BelljarError` if the config cannot be loaded, saved, or if the origin IP cannot be retrieved.
    pub async fn upsert_belljar_config(
        &self,
        email: &str,
    ) -> Result<(), crate::models::BelljarError> {
        use crate::models::{BelljarConfig, BelljarConfigAccess, BelljarProperty};

        // Load or create config
        let mut config = match BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await {
            Ok(config) => config,
            Err(crate::models::BelljarError::IO(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                // Config doesn't exist, create a new one
                BelljarConfig::new(email)
            }
            Err(e) => return Err(e),
        };

        // Get origin IP from the first instance
        let origin = self
            .get_origin_url()
            .await
            .map_err(|e| crate::models::BelljarError::IO(std::io::Error::other(e.to_string())))?;

        // Create property config with aliases
        let mut belljar_property = BelljarProperty::new(origin);
        if !self.aliases.is_empty() {
            belljar_property =
                belljar_property.with_aliases(self.aliases.iter().cloned().collect());
        }

        // Upsert the property
        config.upsert_property(self.domain.clone(), belljar_property);

        // Save config
        config.save_to_file(BelljarConfig::CONFIG_PATH).await?;

        Ok(())
    }

    /// Removes this property from the Belljar configuration.
    ///
    /// # Errors
    ///
    /// Returns a `BelljarError` if the config cannot be loaded or saved.
    pub async fn remove_from_belljar_config(&self) -> Result<(), crate::models::BelljarError> {
        use crate::models::{BelljarConfig, BelljarConfigAccess};

        // Try to load config
        let mut config = match BelljarConfig::load_from_file(BelljarConfig::CONFIG_PATH).await {
            Ok(config) => config,
            Err(crate::models::BelljarError::IO(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                // Config doesn't exist, nothing to remove
                return Ok(());
            }
            Err(e) => return Err(e),
        };

        // Remove the property
        config.remove_property(&self.domain);

        // Save config
        config.save_to_file(BelljarConfig::CONFIG_PATH).await?;

        Ok(())
    }

    /// Starts snapshots for all instances in this property.
    ///
    /// # Errors
    ///
    /// Returns a map of instance names to errors for any instances that failed to snapshot.
    pub async fn snapshot_all_instances(
        &self,
    ) -> Result<(), HashMap<&str, InstanceOperationError>> {
        let mut errs = HashMap::<&str, _>::new();
        for instance in &self.instances {
            if let Err(err) = instance.snapshot().await {
                errs.insert(&instance.name, err);
            }
        }
        if !errs.is_empty() {
            return Err(errs);
        }
        Ok(())
    }

    /// Deletes all instances belonging to this property.
    ///
    /// This method forcefully stops and removes all Incus instances
    /// associated with this property.
    ///
    /// # Errors
    ///
    /// Returns a map of instance names to errors for any instances that failed to delete.
    /// If all instances delete successfully, returns Ok(()).
    pub async fn delete_instances(&self) -> Result<(), HashMap<&str, InstanceOperationError>> {
        let mut errs = HashMap::<&str, _>::new();
        for instance in &self.instances {
            if let Err(err) = delete_instance(&instance.name).await {
                errs.insert(&instance.name, InstanceOperationError::Incus(err));
            }
        }
        if !errs.is_empty() {
            return Err(errs);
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
    use crate::models::{Template, template::InstanceTemplate};
    use std::sync::{Arc, RwLock};

    fn create_test_property(name: &str, instances: Vec<Instance>) -> Property {
        let template = Arc::new(RwLock::new(Template::default()));
        Property {
            name: name.to_string(),
            domain: format!("{name}.com"),
            template,
            aliases: HashSet::new(),
            custom_params: String::new(),
            deployment_key: None,
            instances,
        }
    }

    fn create_instances(
        entries: impl IntoIterator<
            Item = (
                (impl AsRef<str>, impl AsRef<str>),
                impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
            ),
        >,
    ) -> Vec<Instance> {
        entries
            .into_iter()
            .map(|((instance_name, property_name), vars)| {
                let var_map = vars.into_iter().map(|(k, v)| (k.into(), v.into()));
                Instance::new(
                    instance_name,
                    property_name,
                    InstanceTemplate::default(),
                    var_map,
                )
            })
            .collect()
    }

    #[test]
    fn test_port_conflict_detection() {
        // Create existing property with port 80
        let existing_instances = create_instances([(("web", "test"), [("listen_port", "80")])]);
        let existing_property = create_test_property("existing", existing_instances);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port 80
        let new_instances = create_instances([(("server", "test"), [("http_port", "80")])]);
        let new_property = create_test_property("new_property", new_instances);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
        let Err(PropertyCreationError::PortConflict {
            port,
            property: existing_property,
            instance: existing_instance,
            variable,
        }) = result
        else {
            panic!("Expected PortConflict error");
        };

        assert_eq!(port, 80);
        assert_eq!(existing_property, "existing");
        assert_eq!(existing_instance, "test-web");
        assert_eq!(variable, "listen_port");
    }

    #[test]
    fn test_no_port_conflict() {
        // Create existing property with port 80
        let existing_instances = create_instances([(("web", "test"), [("listen_port", "80")])]);
        let existing_property = create_test_property("existing", existing_instances);
        let existing_properties = vec![existing_property];

        // Try to create new property with different port 8080
        let new_instances = create_instances([(("server", "test"), [("http_port", "8080")])]);
        let new_property = create_test_property("new_property", new_instances);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_ok());
    }

    #[test]
    fn test_case_insensitive_port_detection() {
        // Create existing property with port 80 using uppercase PORT
        let existing_instances = create_instances([(("web", "test"), [("HTTP_PORT", "80")])]);
        let existing_property = create_test_property("existing", existing_instances);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using lowercase port
        let new_instances = create_instances([(("server", "test"), [("listen_port", "80")])]);
        let new_property = create_test_property("new_property", new_instances);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_case_insensitive_mixed_case_port_detection() {
        // Create existing property with port 80 using mixed case PORT
        let existing_instances = create_instances([(("web", "test"), [("HTTP_PorT", "80")])]);
        let existing_property = create_test_property("existing", existing_instances);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using different mixed case
        let new_instances = create_instances([(("server", "test"), [("listen_poRt", "80")])]);
        let new_property = create_test_property("new_property", new_instances);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_secret_variable_serialization() {
        // Create a property with both regular and secret variables
        let instances = create_instances([(
            ("web", "test"),
            [
                ("regular_var", "regular_value"),
                ("secret_password", "very_secret"),
                ("SECRET_TOKEN", "another_secret"),
                ("Secret_Key", "mixed_case_secret"),
                ("not_secret_port", "8080"),
            ],
        )]);

        let property = create_test_property("test_secrets", instances);

        // Serialize the property
        let serialized = serde_json::to_string(&property).expect("Failed to serialize property");

        // Check that secret variables are replaced with [redacted]
        assert!(serialized.contains("\"regular_var\":\"regular_value\""));
        assert!(serialized.contains("\"not_secret_port\":\"8080\""));
        assert!(serialized.contains("\"secret_password\":\"[redacted]\""));
        assert!(serialized.contains("\"SECRET_TOKEN\":\"[redacted]\""));
        assert!(serialized.contains("\"Secret_Key\":\"[redacted]\""));

        // Ensure actual secret values are not in the serialized output
        assert!(!serialized.contains("very_secret"));
        assert!(!serialized.contains("another_secret"));
        assert!(!serialized.contains("mixed_case_secret"));
    }

    #[test]
    fn test_deserialize_with_missing_template() {
        // Test that deserializing a property when TEMPLATES cache is not initialized
        // (offline scenario) creates an appropriate placeholder instead of failing
        let json = r#"{
            "name": "test-property",
            "domain": "example.com",
            "template": "nonexistent-template",
            "instances": [],
            "aliases": [],
            "custom_params": "",
            "deployment_key": null
        }"#;

        // This should not panic even though TEMPLATES is not initialized
        let property: Result<Property, _> = serde_json::from_str(json);
        assert!(
            property.is_ok(),
            "Should deserialize successfully with placeholder template"
        );

        let property = property.unwrap();
        assert_eq!(property.name, "test-property");
        assert_eq!(property.domain, "example.com");

        // The template should be a placeholder indicating offline state
        let template = property.template.read().unwrap();
        assert_eq!(template.name, "nonexistent-template");
        assert_eq!(
            template.description,
            "You're offline - 'nonexistent-template' unavailable"
        );
        assert!(template.instances.is_empty());
    }

    #[test]
    fn test_deserialize_with_nonexistent_template_when_online() {
        // Test that deserializing a property with a template that doesn't exist
        // in an initialized TEMPLATES cache shows the correct error message.
        // Note: This test assumes TEMPLATES might be initialized by other tests
        // (e.g., async template initialization tests). If TEMPLATES is not initialized,
        // this test will see the "offline" message instead, which is also acceptable.
        let json = r#"{
            "name": "test-property-2",
            "domain": "example.org",
            "template": "this-template-definitely-does-not-exist-12345",
            "instances": [],
            "aliases": [],
            "custom_params": "",
            "deployment_key": null
        }"#;

        let property: Result<Property, _> = serde_json::from_str(json);
        assert!(
            property.is_ok(),
            "Should deserialize successfully with placeholder template"
        );

        let property = property.unwrap();
        assert_eq!(property.name, "test-property-2");
        assert_eq!(property.domain, "example.org");

        // The template should be a placeholder
        let template = property.template.read().unwrap();
        assert_eq!(
            template.name,
            "this-template-definitely-does-not-exist-12345"
        );

        // Check that we get one of the two expected messages based on TEMPLATES state
        let description = &template.description;
        let is_offline_message = description.contains("You're offline");
        let is_not_found_message = description.contains("not found");

        assert!(
            is_offline_message || is_not_found_message,
            "Expected either offline or not-found message, got: {description}"
        );

        // If TEMPLATES was initialized, we should see "not found" instead of "offline"
        if let Some(templates) = crate::models::template::TEMPLATES.get() {
            if !templates.is_empty() {
                assert_eq!(
                    template.description,
                    "Template 'this-template-definitely-does-not-exist-12345' not found",
                    "When TEMPLATES is initialized and populated, should show 'not found' message"
                );
            }
        }

        assert!(template.instances.is_empty());
    }
}
