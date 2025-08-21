use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::incus::{IncusError, InstanceOperationError, clean_identifier};
use crate::models::snapshot::{
    CreateSnapshotRequest, InstanceSnapshot, PropertySnapshotStatus, RestoreStatus, SnapshotStatus,
};
use crate::models::{PersistencyError, Template, status::InstanceStatus};
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::PropertyCreationError;

/// A property represents a deployable service consisting of one or more instances. The main unit of management in vestacp-lite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Property {
    /// The unique name of the property
    pub name: String,
    /// The unique domain associated with this property
    pub domain: String,
    /// The template that defines the instances for this property
    #[serde(with = "serde_template_by_name")]
    pub template: Arc<RwLock<Template>>,
    /// Alternative domain names for this property
    pub aliases: HashSet<String>,
    /// Custom parameters for deployment
    pub custom_params: String,
    /// Optional deployment key for CI/CD integration
    pub deployment_key: Option<String>,
    /// Instance variables: Instance ID -> (Variable name -> Variable value)
    #[serde(serialize_with = "serialize_variables_with_secrets")]
    pub instance_variables: HashMap<String, HashMap<String, String>>,
    /// Snapshot status for this property's instances
    pub snapshot_status: PropertySnapshotStatus,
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

/// Sanitizes variables by replacing secret values with a placeholder for serialization.
///
/// Variables whose names start with "secret_" (case-insensitive) will have their
/// values replaced with "[private]" to prevent secrets from being exposed in saved configurations.
pub(super) fn serialize_variables_with_secrets<S>(
    instance_variables: &HashMap<String, HashMap<String, String>>,
    ser: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let sanitized_variables: HashMap<&str, HashMap<&str, &str>> = instance_variables
        .iter()
        .map(|(instance_id, instance_vars)| {
            let sanitized_vars: HashMap<&str, &str> = instance_vars
                .iter()
                .map(|(var_name, var_value)| {
                    let value = if var_name.to_lowercase().starts_with("secret_") {
                        PRIVATE_PLACEHOLDER
                    } else {
                        var_value.as_str()
                    };
                    (var_name.as_str(), value)
                })
                .collect();
            (instance_id.as_str(), sanitized_vars)
        })
        .collect();

    sanitized_variables.serialize(ser)
}

impl Property {
    pub const ALIASES_SEPARATOR: &str = ";";
    const SAVE_PATH: &str = "vestacp_properties.json";

    /// Parses a semicolon-separated string into a set of trimmed, non-empty strings.
    ///
    /// # Examples
    ///
    /// ```
    /// # use vestacp_lite::models::Property;
    /// let aliases = Property::parse_semi_separated("www.example.com; api.example.com; ");
    ///     .iter().map(|s| s.to_string()).collect();
    /// assert_eq!(aliases, ["www.example.com", "api.example.com"].iter());
    /// ```
    pub fn parse_semi_separated(string: &str) -> impl Iterator<Item = String> {
        string
            .split_terminator(Self::ALIASES_SEPARATOR)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    }

    /// Loads properties from the saved JSON file.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the file cannot be read, parsed, or doesn't
    /// contain the expected structure.
    pub fn load_properties() -> Result<Vec<Self>, PersistencyError> {
        let file_content = std::fs::read_to_string(Self::SAVE_PATH)?;
        let mut json: serde_json::Value = serde_json::from_str(&file_content)?;
        let Some(props) = json.get_mut("properties") else {
            return Err(PersistencyError::Format(
                "the saved JSON does not contain a 'properties' key".to_string(),
            ));
        };
        let mut properties: Vec<Self> = serde_json::from_value(props.take())?;

        // Refresh snapshot status for all properties
        for property in &mut properties {
            property.refresh_snapshot_status();
        }

        Ok(properties)
    }

    /// Gets the current status of all instances belonging to this property.
    ///
    /// Returns a map where keys are instance names and values are either the
    /// instance status or an error if the status couldn't be retrieved.
    pub fn get_instance_status(
        &self,
    ) -> HashMap<String, Result<InstanceStatus, InstanceOperationError>> {
        self.get_instance_names()
            .into_iter()
            .map(|c| (c.clone(), InstanceStatus::get(&c)))
            .collect()
    }

    /// Gets the actual instance names (e.g., "property-name-instance-id").
    ///
    /// Instance names are formed by combining the cleaned property name with the
    /// cleaned instance ID from the template.
    ///
    /// # Examples
    ///
    /// For a property named "My Web App" with instance IDs "web" and "db":
    /// - "My-Web-App-web"
    /// - "My-Web-App-db"
    pub fn get_instance_names(&self) -> Vec<String> {
        let clean_name = clean_identifier(&self.name);
        self.instance_variables
            .keys()
            .map(|instance_id| format!("{clean_name}-{}", clean_identifier(instance_id)))
            .collect()
    }

    /// Gets the instance name for a specific container index.
    /// Returns None if the index is out of bounds.
    pub fn get_instance_name_by_index(&self, index: usize) -> Option<String> {
        let clean_name = clean_identifier(&self.name);
        self.instance_variables
            .keys()
            .nth(index)
            .map(|instance_id| format!("{clean_name}-{}", clean_identifier(instance_id)))
    }

    /// Saves a list of properties to the JSON file.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the properties cannot be serialized or
    /// the file cannot be written.
    pub fn save_properties(properties: &[Self]) -> Result<(), PersistencyError> {
        let mut obj = serde_json::Map::new();
        obj.insert("properties".to_string(), serde_json::to_value(properties)?);
        let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;
        std::fs::write(Self::SAVE_PATH, json)?;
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
    pub fn finish_create_property(
        mut self,
        property_list: &mut PropertyList,
    ) -> Result<(), PropertyCreationError> {
        // Check for port conflicts before creating the property
        if let Err(err) = self.check_port_conflicts(property_list) {
            tracing::error!(?err, "Port conflict detected while creating property.");
            return Err(err);
        }

        self.update_instance_variables_from_template();
        self.create_instances()?;

        property_list.push(self);
        Property::save_properties(property_list)
            .map_err(InstanceOperationError::PersistencyError)?;
        Ok(())
    }

    /// Starts snapshot operations for all instances of this property.
    #[tracing::instrument(err)]
    pub fn start_snapshot(&mut self) -> Result<(), InstanceOperationError> {
        use std::time::{SystemTime, UNIX_EPOCH};

        let instance_names = self.get_instance_names();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Initialize snapshot status for all instances and track creation time
        for instance_name in &instance_names {
            let snapshot_name = format!("snapshot-{instance_name}-{timestamp}");

            self.snapshot_status
                .instance_snapshots
                .insert(instance_name.clone(), SnapshotStatus::InProgress);

            // Track the expected snapshot name for completion checking
            self.snapshot_status
                .pending_snapshots
                .insert(instance_name.clone(), snapshot_name.clone());

            // Track creation timestamp for verification
            self.snapshot_status
                .snapshot_timestamps
                .insert(instance_name.clone(), timestamp);
        }

        // Start async snapshot operations for all instances
        for instance_name in instance_names {
            let snapshot_name = format!("snapshot-{instance_name}-{timestamp}");
            let snapshot_request = CreateSnapshotRequest::new(snapshot_name);

            InstanceSnapshot::create_snapshot_async(&instance_name, &snapshot_request)?;
        }

        Ok(())
    }

    /// Checks and updates the status of pending snapshots.
    /// This should be called periodically to update the UI with snapshot completion status.
    // TODO this really isn't optimal. Ideally, this wouldn't be necessary and
    // we'd get the data from the status function
    pub fn check_snapshot_completion(&mut self) {
        let pending_instances: Vec<String> = self
            .snapshot_status
            .pending_snapshots
            .keys()
            .cloned()
            .collect();

        for instance_name in pending_instances {
            let expected_snapshot_name = self
                .snapshot_status
                .pending_snapshots
                .get(&instance_name)
                .cloned();
            let creation_timestamp = self
                .snapshot_status
                .snapshot_timestamps
                .get(&instance_name)
                .copied();

            if let (Some(expected_snapshot_name), Some(creation_timestamp)) =
                (expected_snapshot_name, creation_timestamp)
            {
                // Check if the snapshot exists
                match InstanceSnapshot::find_snapshot_by_name(
                    &instance_name,
                    &expected_snapshot_name,
                ) {
                    Ok(Some(snapshot)) => {
                        // Snapshot found! Update status to completed
                        self.snapshot_status.instance_snapshots.insert(
                            instance_name.clone(),
                            SnapshotStatus::Idle {
                                last_snapshot: Some(snapshot),
                            },
                        );

                        // Remove from pending tracking
                        self.snapshot_status
                            .pending_snapshots
                            .remove(&instance_name);
                        self.snapshot_status
                            .snapshot_timestamps
                            .remove(&instance_name);

                        tracing::info!(%instance_name, snapshot_name = %expected_snapshot_name, "Snapshot completed successfully");
                    }
                    Ok(None) => {
                        // Snapshot not found yet, check if too much time has passed (timeout after 10 minutes)
                        let current_time = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);

                        if current_time - creation_timestamp > 600 {
                            // 10 minutes timeout
                            self.snapshot_status.instance_snapshots.insert(
                                instance_name.clone(),
                                SnapshotStatus::Failed {
                                    error: "Snapshot operation timed out".to_string(),
                                    last_snapshot: None,
                                },
                            );

                            // Remove from pending tracking
                            self.snapshot_status
                                .pending_snapshots
                                .remove(&instance_name);
                            self.snapshot_status
                                .snapshot_timestamps
                                .remove(&instance_name);

                            tracing::warn!(%instance_name, snapshot_name = %expected_snapshot_name, "Snapshot operation timed out");
                        }
                        // Otherwise, keep waiting
                    }
                    Err(e) => {
                        // Error checking snapshot, mark as failed
                        self.snapshot_status.instance_snapshots.insert(
                            instance_name.clone(),
                            SnapshotStatus::Failed {
                                error: format!("Error checking snapshot: {e}"),
                                last_snapshot: None,
                            },
                        );

                        // Remove from pending tracking
                        self.snapshot_status
                            .pending_snapshots
                            .remove(&instance_name);
                        self.snapshot_status
                            .snapshot_timestamps
                            .remove(&instance_name);

                        tracing::error!(%instance_name, error = ?e, "Error checking snapshot completion");
                    }
                }
            }
        }
    }

    /// Starts a restore operation for a specific instance using its most recent snapshot.
    #[tracing::instrument(skip(self), err)]
    pub fn start_restore(&mut self, instance_name: &str) -> Result<(), InstanceOperationError> {
        use std::time::{SystemTime, UNIX_EPOCH};

        // Check if there's a recent snapshot to restore from
        let snapshot = match self.snapshot_status.instance_snapshots.get(instance_name) {
            Some(
                SnapshotStatus::Idle {
                    last_snapshot: Some(snapshot),
                }
                | SnapshotStatus::Failed {
                    last_snapshot: Some(snapshot),
                    ..
                },
            ) => snapshot.clone(),
            _ => {
                return Err(InstanceOperationError::Incus(
                    IncusError::NoAvailableSnapshot(
                        "No recent snapshot found to restore".to_string(),
                    ),
                ));
            }
        };

        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Set restore status to in progress
        self.snapshot_status.instance_restores.insert(
            instance_name.to_string(),
            RestoreStatus::InProgress {
                snapshot_name: snapshot.name.clone(),
            },
        );

        // Track restore timestamp for timeout checking
        self.snapshot_status
            .restore_timestamps
            .insert(instance_name.to_string(), timestamp);

        // Start the restore operation
        InstanceSnapshot::restore_snapshot_async(instance_name, &snapshot.name)?;

        tracing::info!(%instance_name, snapshot_name = %snapshot.name, "Started restore operation");
        Ok(())
    }

    /// Checks and updates the status of pending restore operations.
    /// This should be called periodically to update the UI with restore completion status.
    #[allow(clippy::too_many_lines)]
    pub fn check_restore_completion(&mut self) {
        let restoring_instances: Vec<String> = self
            .snapshot_status
            .instance_restores
            .iter()
            .filter_map(|(name, status)| {
                if status.is_in_progress() {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .collect();

        for instance_name in restoring_instances {
            let creation_timestamp = self
                .snapshot_status
                .restore_timestamps
                .get(&instance_name)
                .copied();

            if let Some(creation_timestamp) = creation_timestamp {
                // Check if the instance is back to a normal state (restore might be complete)
                match InstanceStatus::get(&instance_name) {
                    Ok(status) => {
                        // If the instance is running or stopped (not in some weird state),
                        // consider the restore complete
                        if status.status == "Running" || status.status == "Stopped" {
                            let snapshot_name = self
                                .snapshot_status
                                .instance_restores
                                .get(&instance_name)
                                .and_then(|status| status.snapshot_name())
                                .unwrap_or("unknown")
                                .to_string();

                            let current_time = SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);

                            self.snapshot_status.instance_restores.insert(
                                instance_name.clone(),
                                RestoreStatus::Completed {
                                    snapshot_name: snapshot_name.clone(),
                                    completed_at: current_time,
                                },
                            );

                            // Remove from tracking
                            self.snapshot_status
                                .restore_timestamps
                                .remove(&instance_name);

                            tracing::info!(%instance_name, %snapshot_name, "Restore completed successfully");
                        } else {
                            // Check for timeout (10 minutes)
                            let current_time = SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs())
                                .unwrap_or(0);

                            if current_time - creation_timestamp > 600 {
                                let snapshot_name = self
                                    .snapshot_status
                                    .instance_restores
                                    .get(&instance_name)
                                    .and_then(|status| status.snapshot_name())
                                    .unwrap_or("unknown")
                                    .to_string();

                                self.snapshot_status.instance_restores.insert(
                                    instance_name.clone(),
                                    RestoreStatus::Failed {
                                        error: "Restore operation timed out".to_string(),
                                        snapshot_name,
                                    },
                                );

                                self.snapshot_status
                                    .restore_timestamps
                                    .remove(&instance_name);

                                tracing::warn!(%instance_name, "Restore operation timed out");
                            }
                        }
                    }
                    Err(e) => {
                        // Error checking instance status, mark restore as failed
                        let snapshot_name = self
                            .snapshot_status
                            .instance_restores
                            .get(&instance_name)
                            .and_then(|status| status.snapshot_name())
                            .unwrap_or("unknown")
                            .to_string();

                        self.snapshot_status.instance_restores.insert(
                            instance_name.clone(),
                            RestoreStatus::Failed {
                                error: format!("Error checking restore status: {e}"),
                                snapshot_name,
                            },
                        );

                        self.snapshot_status
                            .restore_timestamps
                            .remove(&instance_name);

                        tracing::error!(%instance_name, error = ?e, "Error checking restore completion");
                    }
                }
            }
        }

        // Handle completed restore statuses that should transition to idle after lingering
        let completed_instances: Vec<String> = self
            .snapshot_status
            .instance_restores
            .iter()
            .filter_map(|(name, status)| {
                if status.is_completed() {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .collect();

        for instance_name in completed_instances {
            if let Some(RestoreStatus::Completed { completed_at, .. }) =
                self.snapshot_status.instance_restores.get(&instance_name)
            {
                let current_time = SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);

                // Linger for 5 seconds (approximately 50 frames at 10 FPS check rate)
                if current_time - completed_at > 5 {
                    self.snapshot_status
                        .instance_restores
                        .insert(instance_name, RestoreStatus::Idle);
                }
            }
        }
    }

    /// Updates instance variables based on the template definition.
    ///
    /// This ensures that all instances defined in the template have corresponding
    /// variable maps in the property, using existing values or creating empty maps.
    fn update_instance_variables_from_template(&mut self) {
        for instance in &mut self
            .template
            .write()
            .expect("Only one thread should run for now")
            .instances
        {
            let instance_vars = self
                .instance_variables
                .get(&instance.name)
                .cloned()
                .unwrap_or_default();
            debug!(%instance.name, ?instance_vars);
            self.instance_variables
                .insert(instance.name.to_string(), instance_vars);
        }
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
    fn check_port_conflicts(
        &self,
        existing_properties: &[Property],
    ) -> Result<(), PropertyCreationError> {
        let mut used_ports = HashMap::new();

        // Collect all properties to check (existing + current)
        let all_properties = existing_properties
            .iter()
            .map(|p| (&p.name, &p.instance_variables))
            .chain(std::iter::once((&self.name, &self.instance_variables)));

        for (property_name, property_instance_vars) in all_properties {
            for (instance_name, instance_vars) in property_instance_vars {
                for (var_name, port_value) in instance_vars
                    .iter()
                    .filter(|(name, _)| name.to_lowercase().ends_with("_port"))
                {
                    if let Some((
                        existing_var_name,
                        existing_instance_name,
                        existing_property_name,
                    )) = used_ports.insert(port_value, (var_name, instance_name, property_name))
                    {
                        // A port conflict was found
                        return Err(PropertyCreationError::PortConflict {
                            port: port_value.clone(),
                            existing_property: existing_property_name.to_string(),
                            existing_instance: existing_instance_name.to_string(),
                            existing_variable: existing_var_name.to_string(),
                        });
                    }
                }
            }
        }

        Ok(())
    }

    /// Refreshes the snapshot status by loading existing snapshots from Incus.
    /// This should be called when loading properties to populate the `last_snapshot` field.
    pub fn refresh_snapshot_status(&mut self) {
        let instance_names = self.get_instance_names();

        for instance_name in instance_names {
            // Try to get the most recent snapshot for this instance
            match InstanceSnapshot::list_snapshots(&instance_name) {
                Ok(mut snapshots) => {
                    // Sort snapshots by creation date and get the most recent one
                    snapshots.sort_by(|a, b| b.created_at.cmp(&a.created_at));
                    let last_snapshot = snapshots.into_iter().next();

                    self.snapshot_status.instance_snapshots.insert(
                        instance_name.clone(),
                        SnapshotStatus::Idle {
                            last_snapshot: last_snapshot.clone(),
                        },
                    );

                    // Initialize restore status to idle if not present
                    self.snapshot_status.instance_restores.entry(instance_name.clone())
                        .or_insert(RestoreStatus::Idle);

                    tracing::debug!(%instance_name, ?last_snapshot, "Refreshed snapshot status");
                }
                Err(e) => {
                    tracing::warn!(%instance_name, error = ?e, "Failed to load existing snapshots");
                    // Set to idle with no snapshot if we can't load them
                    self.snapshot_status.instance_snapshots.insert(
                        instance_name.clone(),
                        SnapshotStatus::Idle {
                            last_snapshot: None,
                        },
                    );

                    // Initialize restore status to idle if not present
                    self.snapshot_status.instance_restores.entry(instance_name)
                        .or_insert(RestoreStatus::Idle);
                }
            }
        }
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
        instance_variables: HashMap<String, HashMap<String, String>>,
    ) -> Property {
        // Create a dummy template for testing
        let template = Arc::new(RwLock::new(Template {
            name: "test".to_string(),
            description: "Test template".to_string(),
            instances: vec![],
        }));

        Property {
            name: name.to_string(),
            domain: "test.com".to_string(),
            template,
            aliases: HashSet::new(),
            custom_params: String::new(),
            deployment_key: None,
            instance_variables,
            snapshot_status: PropertySnapshotStatus::default(),
        }
    }

    #[test]
    fn test_port_conflict_detection() {
        // Create existing property with port 80
        let mut existing_instance_vars = HashMap::new();
        let mut web_instance_vars = HashMap::new();
        web_instance_vars.insert("listen_port".to_string(), "80".to_string());
        existing_instance_vars.insert("web".to_string(), web_instance_vars);

        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port 80
        let mut new_instance_vars = HashMap::new();
        let mut server_instance_vars = HashMap::new();
        server_instance_vars.insert("http_port".to_string(), "80".to_string());
        new_instance_vars.insert("server".to_string(), server_instance_vars);

        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
        if let Err(PropertyCreationError::PortConflict {
            port,
            existing_property,
            existing_instance,
            existing_variable,
        }) = result
        {
            assert_eq!(port, "80");
            assert_eq!(existing_property, "existing");
            assert_eq!(existing_instance, "web");
            assert_eq!(existing_variable, "listen_port");
        } else {
            panic!("Expected PortConflict error");
        }
    }

    #[test]
    fn test_no_port_conflict() {
        // Create existing property with port 80
        let mut existing_instance_vars = HashMap::new();
        let mut web_instance_vars = HashMap::new();
        web_instance_vars.insert("listen_port".to_string(), "80".to_string());
        existing_instance_vars.insert("web".to_string(), web_instance_vars);

        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with different port 8080
        let mut new_instance_vars = HashMap::new();
        let mut server_instance_vars = HashMap::new();
        server_instance_vars.insert("http_port".to_string(), "8080".to_string());
        new_instance_vars.insert("server".to_string(), server_instance_vars);

        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_ok());
    }

    #[test]
    fn test_case_insensitive_port_detection() {
        // Create existing property with port 80 using uppercase PORT
        let mut existing_instance_vars = HashMap::new();
        let mut web_instance_vars = HashMap::new();
        web_instance_vars.insert("HTTP_PORT".to_string(), "80".to_string());
        existing_instance_vars.insert("web".to_string(), web_instance_vars);

        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using lowercase port
        let mut new_instance_vars = HashMap::new();
        let mut server_instance_vars = HashMap::new();
        server_instance_vars.insert("listen_port".to_string(), "80".to_string());
        new_instance_vars.insert("server".to_string(), server_instance_vars);

        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_case_insensitive_mixed_case_port_detection() {
        // Create existing property with port 80 using mixed case PORT
        let mut existing_instance_vars = HashMap::new();
        let mut web_instance_vars = HashMap::new();
        web_instance_vars.insert("HTTP_PorT".to_string(), "80".to_string());
        existing_instance_vars.insert("web".to_string(), web_instance_vars);

        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using different mixed case
        let mut new_instance_vars = HashMap::new();
        let mut server_instance_vars = HashMap::new();
        server_instance_vars.insert("listen_poRt".to_string(), "80".to_string());
        new_instance_vars.insert("server".to_string(), server_instance_vars);

        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_secret_variable_serialization() {
        // Create a property with both regular and secret variables
        let mut instance_vars = HashMap::new();
        let mut web_instance_vars = HashMap::new();
        web_instance_vars.insert("regular_var".to_string(), "regular_value".to_string());
        web_instance_vars.insert("secret_password".to_string(), "very_secret".to_string());
        web_instance_vars.insert("SECRET_TOKEN".to_string(), "another_secret".to_string());
        web_instance_vars.insert("Secret_Key".to_string(), "mixed_case_secret".to_string());
        web_instance_vars.insert("not_secret_port".to_string(), "8080".to_string());
        instance_vars.insert("web".to_string(), web_instance_vars);

        let property = create_test_property("test_secrets", instance_vars);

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
