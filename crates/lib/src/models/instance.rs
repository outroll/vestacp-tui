use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::incus::{InstanceOperation, InstanceOperationError, clean_identifier};
use crate::models::snapshot::{CreateSnapshotRequest, CreateSnapshotResponse, InstanceSnapshot};
use crate::models::status::InstanceStatus;
use crate::models::template::InstanceTemplate;
use crate::scheduler::InstanceSchedule;

/// An Incus container instance managed by the application.
///
/// Instances are created from templates and belong to a property.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    /// The unique name of this instance in Incus.
    pub name: String,
    /// The template this instance was created from.
    pub template: InstanceTemplate,
    /// Configuration variables for this instance.
    #[serde(serialize_with = "serialize_variables_with_secrets")]
    pub variables: HashMap<String, String>,
    /// Scheduled backup/snapshot operations for this instance.
    pub schedules: HashSet<InstanceSchedule>,
    /// Operations currently in progress on this instance.
    #[serde(skip)]
    pub pending_operations: HashSet<InstanceOperation>,
    #[serde(skip)]
    _priv: PhantomData<()>,
}

/// Sanitizes variables by replacing secret values with a placeholder for serialization.
///
/// Variables whose names start with "secret_" or ends with "_password" (case-insensitive) will have their
/// values replaced with "[private]" to prevent secrets from being exposed in saved configurations.
pub(super) fn serialize_variables_with_secrets<S>(
    instance_variables: &HashMap<String, String>,
    ser: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    const PRIVATE_PLACEHOLDER: &str = "[redacted]";
    const SECRET_PREFIX: &str = "secret_";
    const PASSWORD_SUFFIX: &str = "_password";
    use serde::ser::SerializeMap;
    let mut map = ser.serialize_map(Some(instance_variables.len()))?;

    for (var_name, var_value) in instance_variables {
        let is_secret = var_name
            .get(..SECRET_PREFIX.len()) // Check only the prefix "secret_"
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(SECRET_PREFIX));
        let is_password = var_name
            .get(var_name.len().saturating_sub(PASSWORD_SUFFIX.len())..) // Check only the suffix "_password"
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(PASSWORD_SUFFIX));
        let is_secret = is_secret || is_password;
        let value = if is_secret {
            PRIVATE_PLACEHOLDER
        } else {
            var_value
        };
        map.serialize_entry(var_name, value)?;
    }
    map.end()
}

impl Instance {
    /// Creates a new instance with the given name, property, template, and variables.
    ///
    /// The instance name is formatted as `{property_name}-{name}` with invalid characters removed.
    pub fn new(
        name: impl AsRef<str>,
        property_name: impl AsRef<str>,
        template: InstanceTemplate,
        variables: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        Self {
            name: Self::format_instance_name(name, property_name),
            template,
            variables: variables.into_iter().collect(),
            schedules: HashSet::new(),
            pending_operations: HashSet::new(),
            _priv: PhantomData,
        }
    }

    /// Formats an instance name from component parts.
    ///
    /// Returns `{property_name}-{name}` with invalid Incus characters removed.
    pub fn format_instance_name(
        name: impl AsRef<str>,
        property_name: impl AsRef<str>,
    ) -> std::string::String {
        format!(
            "{}-{}",
            clean_identifier(property_name.as_ref()),
            clean_identifier(name.as_ref())
        )
    }

    #[inline]
    pub(crate) async fn get_status(&self) -> Result<InstanceStatus, InstanceOperationError> {
        InstanceStatus::get(&self.name).await
    }

    pub(crate) fn ports_used(&self) -> impl Iterator<Item = (&str, u16)> {
        const PORT_SUFFIX: &str = "_port";
        self.variables.iter().filter_map(|(k, v)| {
            // take last 5 chars to check if it's a port
            let comp = k
                .get(k.len().saturating_sub(PORT_SUFFIX.len())..)
                .unwrap_or_default();
            if comp.to_lowercase().eq_ignore_ascii_case(PORT_SUFFIX) {
                v.parse::<u16>().ok().map(|port| (k.as_str(), port))
            } else {
                None
            }
        })
    }

    /// Starts a snapshot for this instance
    ///
    /// # Errors
    /// Returns an `InstanceOperationError` if the snapshot operation fails.
    pub async fn snapshot(&self) -> Result<CreateSnapshotResponse, InstanceOperationError> {
        let request = CreateSnapshotRequest::new(clean_identifier(&Utc::now().to_string()));
        InstanceSnapshot::create_instant_snapshot_async(&self.name, &request).await
    }

    /// Restores this instance from a snapshot
    ///
    /// # Errors
    /// Returns an `InstanceOperationError` if the restore operation fails.
    #[inline]
    pub async fn restore(&self, snapshot_name: &str) -> Result<(), InstanceOperationError> {
        InstanceSnapshot::restore_snapshot_async(&self.name, snapshot_name).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_instance(variables: impl IntoIterator<Item = (String, String)>) -> Instance {
        Instance::new(
            "instance",
            "test",
            InstanceTemplate {
                name: "test-template".to_string(),
                url: "http://example.com/template.json".to_string(),
                image: "ubuntu:20.04".to_string(),
                ..Default::default()
            },
            variables,
        )
    }

    #[test]
    fn test_serialize_with_secrets() {
        let mut variables = HashMap::new();
        variables.insert("secret_password".to_string(), "mysecret".to_string());
        variables.insert("SECRET_API_KEY".to_string(), "supersecretkey".to_string());
        variables.insert("SECret_API_KEY".to_string(), "supersecretkey".to_string());
        variables.insert("username".to_string(), "myuser".to_string());
        variables.insert(
            "another_secret_var".to_string(),
            "shouldnotbehidden".to_string(),
        );

        let instance = create_test_instance(variables);

        let serialized = serde_json::to_string(&instance).unwrap();
        let output: serde_json::Value = serde_json::from_str(&serialized).unwrap();

        let vars = output.get("variables").unwrap();
        assert_eq!(vars.get("secret_password").unwrap(), "[redacted]");
        assert_eq!(vars.get("SECRET_API_KEY").unwrap(), "[redacted]");
        assert_eq!(vars.get("SECret_API_KEY").unwrap(), "[redacted]");
        assert_eq!(vars.get("username").unwrap(), "myuser");
        assert_eq!(vars.get("another_secret_var").unwrap(), "shouldnotbehidden");
    }

    #[test]
    fn test_serialize_no_secrets() {
        let mut variables = HashMap::new();
        variables.insert("username".to_string(), "myuser".to_string());
        variables.insert("port".to_string(), "8080".to_string());

        let instance = create_test_instance(variables);

        let serialized = serde_json::to_string(&instance).unwrap();
        let output: serde_json::Value = serde_json::from_str(&serialized).unwrap();

        let vars = output.get("variables").unwrap();
        assert_eq!(vars.get("username").unwrap(), "myuser");
        assert_eq!(vars.get("port").unwrap(), "8080");
    }

    #[test]
    fn test_serialize_empty_variables() {
        let variables = HashMap::new();
        let instance = create_test_instance(variables);

        let serialized = serde_json::to_string(&instance).unwrap();
        let output: serde_json::Value = serde_json::from_str(&serialized).unwrap();

        let vars = output.get("variables").unwrap();
        assert!(vars.as_object().unwrap().is_empty());
    }
}
