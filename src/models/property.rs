use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::fs::OpenOptions;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::incus::{IncusError, InstanceOperationError, clean_identifier};
use crate::models::snapshot::{
    CreateSnapshotRequest, InstanceSnapshot, PropertySnapshotStatus, RestoreStatus,
};

use crate::models::{PersistencyError, Template, status::InstanceStatus};
use crate::scheduler::SnapshotSchedule;
use crate::ui::widgets::PropertyList;
use crate::ui::widgets::modal::PropertyCreationError;
use crate::util::current_timestamp;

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
    /// Snapshot schedules for containers in this property
    #[serde(default)]
    pub schedules: std::collections::HashMap<String, SnapshotSchedule>,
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
    /// Timeout for snapshot and restore operations in seconds (10 minutes)
    const OPERATION_TIMEOUT_SECONDS: u64 = 600;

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
    ) -> Vec<(String, Result<InstanceStatus, InstanceOperationError>)> {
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
    ///
    /// Returns names sorted alphabetically to ensure consistent ordering.
    pub fn get_instance_names(&self) -> Vec<String> {
        let clean_name = clean_identifier(&self.name);
        let mut instance_names: Vec<String> = self
            .instance_variables
            .keys()
            .map(|instance_id| format!("{clean_name}-{}", clean_identifier(instance_id)))
            .collect();

        // Sort to ensure consistent ordering
        instance_names.sort_unstable();
        instance_names
    }

    /// Saves a list of properties to the JSON file.
    ///
    /// # Errors
    ///
    /// Returns a `PersistencyError` if the properties cannot be serialized,
    /// the file cannot be locked, or the file cannot be written.
    pub fn save_properties(properties: &[Self]) -> Result<(), PersistencyError> {
        let temp_path = format!("{}.tmp.{}", Self::SAVE_PATH, std::process::id());
        let lock_path = format!("{}.lock", Self::SAVE_PATH);

        // Retry for up to 5 seconds
        let start_time = Instant::now();
        let timeout = Duration::from_secs(5);

        loop {
            // Try to create a lock file atomically
            match OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&lock_path)
            {
                Ok(_lock_file) => {
                    // We got the lock, perform the save operation
                    let save_result = Self::perform_atomic_save(properties, &temp_path);

                    // Always clean up the lock file
                    let _ = std::fs::remove_file(&lock_path);

                    return save_result;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Lock file exists, check if we should timeout
                    if start_time.elapsed() > timeout {
                        return Err(PersistencyError::IO(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "Timed out waiting for file lock",
                        )));
                    }

                    // Wait a bit before retrying
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => {
                    // Other error creating lock file
                    return Err(PersistencyError::IO(e));
                }
            }
        }
    }

    /// Performs the actual atomic save operation
    fn perform_atomic_save(properties: &[Self], temp_path: &str) -> Result<(), PersistencyError> {
        // Serialize the data
        let mut obj = serde_json::Map::new();
        obj.insert("properties".to_string(), serde_json::to_value(properties)?);
        let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))?;

        // Write to temporary file first
        std::fs::write(temp_path, &json)?;

        // Atomically replace the original file
        std::fs::rename(temp_path, Self::SAVE_PATH)?;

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

    /// Helper method to track a pending snapshot operation for an instance
    fn track_pending_snapshot(&mut self, instance_name: &str, timestamp: u64) -> String {
        let snapshot_name = format!("snapshot-{instance_name}-{timestamp}");

        // Track the expected snapshot name for completion checking
        self.snapshot_status
            .pending_snapshots
            .insert(instance_name.to_string(), snapshot_name.clone());

        // Track creation timestamp for verification
        self.snapshot_status
            .snapshot_timestamps
            .insert(instance_name.to_string(), timestamp);

        snapshot_name
    }

    /// Helper method to start an async snapshot operation for a single instance
    fn start_single_snapshot_async(
        &mut self,
        instance_name: &str,
        timestamp: u64,
    ) -> Result<(), InstanceOperationError> {
        let snapshot_name = self.track_pending_snapshot(instance_name, timestamp);
        let snapshot_request = CreateSnapshotRequest::new(snapshot_name);
        InstanceSnapshot::create_snapshot_async(instance_name, &snapshot_request)
    }

    /// Helper method to track a pending restore operation for an instance
    fn track_pending_restore(&mut self, instance_name: &str, snapshot_name: &str) {
        let timestamp = current_timestamp();

        // Set restore status to in progress
        self.snapshot_status.instance_restores.insert(
            instance_name.to_string(),
            RestoreStatus::InProgress {
                snapshot_name: snapshot_name.to_string(),
            },
        );

        // Track restore timestamp for timeout checking
        self.snapshot_status
            .restore_timestamps
            .insert(instance_name.to_string(), timestamp);
    }

    /// Helper method to get snapshot name from restore status
    fn get_snapshot_name_from_restore(&self, instance_name: &str) -> String {
        self.snapshot_status
            .instance_restores
            .get(instance_name)
            .and_then(|status| status.snapshot_name())
            .unwrap_or("unknown")
            .to_string()
    }

    /// Helper method to check if operation has timed out
    fn is_operation_timed_out(creation_timestamp: u64, timeout_seconds: u64) -> bool {
        current_timestamp().saturating_sub(creation_timestamp) > timeout_seconds
    }

    /// Starts snapshot operations for all instances of this property.
    #[tracing::instrument(err)]
    pub fn start_snapshot(&mut self) -> Result<(), InstanceOperationError> {
        let instance_names = self.get_instance_names();
        let timestamp = current_timestamp();

        // Start async snapshot operations for all instances
        for instance_name in instance_names {
            self.start_single_snapshot_async(&instance_name, timestamp)?;
        }

        Ok(())
    }

    /// Starts a snapshot operation for a single specific instance of this property.
    #[tracing::instrument(err)]
    pub fn start_snapshot_for_instance(
        &mut self,
        instance_name: &str,
    ) -> Result<(), InstanceOperationError> {
        // Verify the instance belongs to this property
        let instance_names = self.get_instance_names();
        if !instance_names.contains(&instance_name.to_string()) {
            return Err(InstanceOperationError::Incus(
                IncusError::NoAvailableSnapshot(format!(
                    "Instance '{instance_name}' does not belong to this property"
                )),
            ));
        }

        let timestamp = current_timestamp();
        self.start_single_snapshot_async(instance_name, timestamp)?;

        tracing::info!(%instance_name, "Started single instance snapshot operation");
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
                    Ok(Some(_snapshot)) => {
                        // Snapshot found! Remove from pending tracking
                        self.snapshot_status
                            .pending_snapshots
                            .remove(&instance_name);
                        self.snapshot_status
                            .snapshot_timestamps
                            .remove(&instance_name);

                        tracing::info!(%instance_name, snapshot_name = %expected_snapshot_name, "Snapshot completed successfully");
                    }
                    Ok(None) => {
                        // Snapshot not found yet, check if too much time has passed
                        if Self::is_operation_timed_out(
                            creation_timestamp,
                            Self::OPERATION_TIMEOUT_SECONDS,
                        ) {
                            // Timeout - remove from pending tracking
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
                        // Error checking snapshot - remove from pending tracking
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

    /// Starts a restore operation for a specific instance using a specific snapshot name.
    #[tracing::instrument(skip(self), err)]
    pub fn start_restore_with_snapshot(
        &mut self,
        instance_name: &str,
        snapshot_name: &str,
    ) -> Result<(), InstanceOperationError> {
        self.track_pending_restore(instance_name, snapshot_name);

        // Start the restore operation
        InstanceSnapshot::restore_snapshot_async(instance_name, snapshot_name)?;

        tracing::info!(%instance_name, %snapshot_name, "Started restore operation with specific snapshot");
        Ok(())
    }

    /// Checks and updates the status of pending restore operations.
    /// This should be called periodically to update the UI with restore completion status.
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
                            let snapshot_name = self.get_snapshot_name_from_restore(&instance_name);
                            let current_time = current_timestamp();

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
                            // Check for timeout
                            if Self::is_operation_timed_out(
                                creation_timestamp,
                                Self::OPERATION_TIMEOUT_SECONDS,
                            ) {
                                let snapshot_name =
                                    self.get_snapshot_name_from_restore(&instance_name);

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
                        let snapshot_name = self.get_snapshot_name_from_restore(&instance_name);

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
                // Linger for 5 seconds (approximately 50 frames at 10 FPS check rate)
                if Self::is_operation_timed_out(*completed_at, 5) {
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

    /// Checks if a snapshot operation is currently in progress for a specific instance.
    pub fn is_snapshot_in_progress(&self, instance_name: &str) -> bool {
        self.snapshot_status
            .pending_snapshots
            .contains_key(instance_name)
    }

    /// Refreshes the snapshot status by loading existing snapshots from Incus.
    /// This should be called when loading properties to populate the `last_snapshot` field.
    pub fn refresh_snapshot_status(&mut self) {
        let instance_names = self.get_instance_names();

        for instance_name in instance_names {
            // Initialize restore status to idle if not present
            self.snapshot_status
                .instance_restores
                .entry(instance_name.clone())
                .or_insert(RestoreStatus::Idle);

            tracing::debug!(%instance_name, "Initialized snapshot status");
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
            schedules: std::collections::HashMap::new(),
        }
    }

    fn create_instance_vars(
        entries: &[(&str, &[(&str, &str)])],
    ) -> HashMap<String, HashMap<String, String>> {
        let mut instance_vars = HashMap::new();
        for (instance_name, vars) in entries {
            let mut var_map = HashMap::new();
            for (var_name, var_value) in *vars {
                var_map.insert((*var_name).to_owned(), (*var_value).to_owned());
            }
            instance_vars.insert((*instance_name).to_owned(), var_map);
        }
        instance_vars
    }

    #[test]
    fn test_port_conflict_detection() {
        // Create existing property with port 80
        let existing_instance_vars = create_instance_vars(&[("web", &[("listen_port", "80")])]);
        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port 80
        let new_instance_vars = create_instance_vars(&[("server", &[("http_port", "80")])]);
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
        let existing_instance_vars = create_instance_vars(&[("web", &[("listen_port", "80")])]);
        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with different port 8080
        let new_instance_vars = create_instance_vars(&[("server", &[("http_port", "8080")])]);
        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_ok());
    }

    #[test]
    fn test_case_insensitive_port_detection() {
        // Create existing property with port 80 using uppercase PORT
        let existing_instance_vars = create_instance_vars(&[("web", &[("HTTP_PORT", "80")])]);
        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using lowercase port
        let new_instance_vars = create_instance_vars(&[("server", &[("listen_port", "80")])]);
        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_case_insensitive_mixed_case_port_detection() {
        // Create existing property with port 80 using mixed case PORT
        let existing_instance_vars = create_instance_vars(&[("web", &[("HTTP_PorT", "80")])]);
        let existing_property = create_test_property("existing", existing_instance_vars);
        let existing_properties = vec![existing_property];

        // Try to create new property with same port using different mixed case
        let new_instance_vars = create_instance_vars(&[("server", &[("listen_poRt", "80")])]);
        let new_property = create_test_property("new_property", new_instance_vars);
        let result = new_property.check_port_conflicts(&existing_properties);

        assert!(result.is_err());
    }

    #[test]
    fn test_secret_variable_serialization() {
        // Create a property with both regular and secret variables
        let instance_vars = create_instance_vars(&[(
            "web",
            &[
                ("regular_var", "regular_value"),
                ("secret_password", "very_secret"),
                ("SECRET_TOKEN", "another_secret"),
                ("Secret_Key", "mixed_case_secret"),
                ("not_secret_port", "8080"),
            ],
        )]);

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
