use std::process::{Output, Stdio};

use chrono::Utc;
use thiserror::Error;
use tokio::process::Command;
use tracing::{debug, error, trace};

use crate::models::snapshot::{CreateSnapshotRequest, CreateSnapshotResponse, InstanceSnapshot};
use crate::models::{
    BackupMetadata, InstanceTemplateError, PersistencyError, Property, status::InstanceStatus,
};
use crate::scheduler::InstanceSchedule;
use crate::util::command_to_vec;

#[derive(Debug, Clone)]
pub enum InstanceOperation {
    Snapshot { id: String },
    Backup { id: String, name: String },
}

/// Errors that can occur during container operations.
///
/// This enum wraps various error types that can happen when working with
/// containers, including Incus/LXC command errors, HTTP errors, and template errors.
#[derive(Debug, Error)]
pub enum InstanceOperationError {
    /// Error from Incus/LXC command execution
    #[error(transparent)]
    Incus(#[from] IncusError),
    /// Error Serializing or Deserializing JSON, for communication with Incus
    #[error(transparent)]
    Serde(#[from] serde_json::Error),
    /// HTTP request error (e.g., when downloading templates)
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    /// Error saving or loading persistent data
    #[error(transparent)]
    PersistencyError(#[from] PersistencyError),
    /// Error processing instance templates
    #[error(transparent)]
    InstanceTemplate(#[from] InstanceTemplateError),
    #[error("Instance not found: {0}")]
    InstanceNotFound(String),
}

/// Specific errors from Incus/LXC operations.
///
/// These errors represent failures at the container runtime level.
#[derive(Debug, Error)]
pub enum IncusError {
    /// No available snapshot
    #[error("No available snapshot for instance: {0}")]
    NoAvailableSnapshot(String),
    /// Cloud-init configuration error
    #[error("Error in cloud-settings: {0}")]
    CloudInit(String),
    /// JSON parsing error (internal data)
    #[error(transparent)]
    Serde(serde_json::Error),
    /// JSON parsing error from Incus command output
    #[error(transparent)]
    SerdeIncusOutput(serde_json::Error),
    /// I/O error when running commands
    #[error(transparent)]
    CommandIO(#[from] std::io::Error),
    /// Command executed but returned failure status
    #[error("Command exited with failure: {command:?}, {output:#?}")]
    UnsuccessfulCommand {
        /// The command that was executed
        command: Vec<String>,
        /// The output from the failed command
        output: Output,
    },
}

/// Creates a new Incus command with proper configuration.
#[inline]
fn command() -> Command {
    let mut cmd = Command::new("incus");
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// Cleans a string to create a valid Incus identifier.
///
/// Incus identifiers can only contain alphanumeric characters and hyphens.
/// This function filters out all other characters.
///
/// # Examples
///
/// ```
/// # use vestacp_lite::incus::clean_identifier;
/// assert_eq!(clean_identifier("My Web App!"), "My-Web-App");
/// assert_eq!(clean_identifier("test_123"), "test123");
/// ```
pub(crate) fn clean_identifier(input_string: &str) -> String {
    input_string
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

/// Deletes an instance and all its data.
///
/// This function forcefully stops and removes an instance using the Incus REST API.
/// The instance is stopped before deletion if it's running, and the operation waits
/// for completion.
///
/// # Errors
///
/// Returns an `IncusError` if the instance cannot be deleted.
///
/// # Examples
///
/// ```no_run
/// # use vestacp_lite::incus::delete_instance;
/// delete_instance("my-instance").await?;
/// # Ok::<(), vestacp_lite::incus::IncusError>(())
/// ```
#[tracing::instrument(err)]
pub(crate) async fn delete_instance(instance_name: &str) -> Result<(), IncusError> {
    // Step 1: Stop the instance forcefully if it's running
    let mut stop_command = command();
    stop_command
        .args(["query", "--request", "PUT"])
        .arg(format!("/1.0/instances/{instance_name}/state"))
        .arg("--wait")
        .arg("--data")
        .arg(r#"{"action":"stop","force":true}"#);

    debug!(?stop_command, "Stopping instance before deletion");

    let stop_output = stop_command.output().await?;
    if stop_output.status.success() {
        debug!(%instance_name, "Instance stopped successfully");
    } else {
        // Log the error but continue - instance might already be stopped
        let stderr = String::from_utf8_lossy(&stop_output.stderr);
        debug!(%instance_name, %stderr, "Failed to stop instance (might already be stopped)");
    }

    // Step 2: Delete the instance
    let mut delete_command = command();
    delete_command
        .args(["query", "--request", "DELETE"])
        .arg(format!("/1.0/instances/{instance_name}"))
        .arg("--wait");

    debug!(?delete_command, "Deleting instance via REST API");

    let delete_output = delete_command.output().await?;
    if delete_output.status.success() {
        debug!(%instance_name, "Instance deleted successfully");
        Ok(())
    } else {
        Err(IncusError::UnsuccessfulCommand {
            command: command_to_vec(&delete_command),
            output: delete_output,
        })
    }
}

/// Launches a new instance with the specified configuration.
///
/// This function creates and starts a new instance using the Incus runtime.
/// The provided YAML configuration is passed via stdin to configure the instance
/// environment.
///
/// # Errors
///
/// Returns an `IncusError` if the instance cannot be created or started.
///
/// # Examples
///
/// ```no_run
/// # use vestacp_lite::incus::launch_instance;
/// let yaml_config = "cpu: 2\nmemory: 4GB";
/// launch_instance("ubuntu:22.04", "my-instance", yaml_config)?;
/// # Ok::<(), vestacp_lite::incus::IncusError>(())
/// ```
#[tracing::instrument(skip(yaml_config), err)]
pub(crate) async fn launch_instance(
    instance_image: &str,
    instance_name: &str,
    yaml_config: &str,
) -> Result<(), IncusError> {
    let mut command = command()
        .arg("launch")
        .arg(format!("images:{instance_image}"))
        .arg(instance_name)
        .spawn()?;

    debug!(?command, "Spawning instance launch command");

    // Write config to stdin
    if let Some(mut stdin) = command.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin.write_all(yaml_config.as_bytes()).await?;
        stdin.shutdown().await?;
    }

    let output = command.wait_with_output().await?;
    if output.status.success() {
        debug!(%instance_name, "Instance launched successfully");
        Ok(())
    } else {
        let output_str = String::from_utf8_lossy(&output.stderr);
        Err(IncusError::CloudInit(format!(
            "Instance creation was not successful: {output_str}"
        )))
    }
}

impl Property {
    /// Creates all containers defined in this property's template.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - Instance variables are not properly configured
    /// - Template variable replacement fails
    /// - Instance creation fails
    #[tracing::instrument(skip(self), level = tracing::Level::DEBUG, err)]
    pub async fn create_instances(&mut self) -> Result<(), InstanceOperationError> {
        for instance in &mut self.instances {
            let yaml_config = instance
                .template
                .get_ready_template(&instance.variables)
                .await
                .map_err(InstanceOperationError::InstanceTemplate)?;
            debug!(%yaml_config, "Replaced variables");

            launch_instance(&instance.template.image, &instance.name, &yaml_config)
                .await
                .map_err(InstanceOperationError::Incus)?;
        }
        Ok(())
    }
}

impl InstanceStatus {
    /// Retrieves the current status of an instance by name.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The JSON response cannot be parsed
    #[tracing::instrument(err)]
    pub async fn get(
        instance_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<Self, InstanceOperationError> {
        let mut command = command();
        command
            .arg("query")
            .arg(format!("/1.0/instances/{instance_name}/state"));
        trace!(?command, "Getting instance state");

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;
        trace!(?output);

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        serde_json::from_slice(&output.stdout)
            .map_err(|e| InstanceOperationError::Incus(IncusError::SerdeIncusOutput(e)))
    }
}

/// Snapshot-related operations for instances.
impl InstanceSnapshot {
    /// Retrieves all snapshots for a specific instance.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The JSON response cannot be parsed
    #[tracing::instrument(err)]
    pub(crate) async fn list_snapshots(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
    ) -> Result<Vec<InstanceSnapshot>, InstanceOperationError> {
        let mut command = command();
        command.arg("query").arg(format!(
            "/1.0/instances/{instance_name}/snapshots?recursion=1"
        ));

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;
        trace!(?output);

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        let mut response: Vec<InstanceSnapshot> = serde_json::from_slice(&output.stdout)
            .map_err(|e| InstanceOperationError::Incus(IncusError::SerdeIncusOutput(e)))?;

        response.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(response)
    }

    /// Finds a snapshot by name for a specific instance.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The JSON response cannot be parsed
    #[tracing::instrument(err)]
    pub(crate) async fn find_snapshot_by_name(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        snapshot_name: &str,
    ) -> Result<Option<InstanceSnapshot>, InstanceOperationError> {
        let snapshots = Self::list_snapshots(instance_name).await?;
        Ok(snapshots.into_iter().find(|s| s.name == snapshot_name))
    }

    /// Creates a new snapshot for the specified instance asynchronously.
    ///
    /// This method starts the snapshot operation and returns immediately.
    /// The snapshot creation happens in the background and can be checked
    /// later using `find_snapshot_by_name`.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The snapshot request cannot be serialized
    #[tracing::instrument(err)]
    pub(crate) async fn create_instant_snapshot_async(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        snapshot_request: &CreateSnapshotRequest,
    ) -> Result<CreateSnapshotResponse, InstanceOperationError> {
        let mut command = command();
        command
            .args(["query", "--request", "POST"])
            .arg(format!("/1.0/instances/{instance_name}/snapshots"))
            .arg("--data")
            .arg(serde_json::to_string(snapshot_request)?);

        debug!(
            ?command,
            ?snapshot_request,
            "Starting async instance snapshot"
        );

        let output = command
            .output()
            .await
            .map_err(|err| InstanceOperationError::Incus(IncusError::CommandIO(err)))?;

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }
        debug!(%instance_name, snapshot_name = %snapshot_request.name, "Snapshot operation started successfully");
        let response = serde_json::from_slice(&output.stdout)?;
        debug!(?response);
        Ok(response)
    }

    /// Restores an instance from a snapshot asynchronously.
    ///
    /// This method starts the restore operation and returns immediately.
    /// The restore happens in the background and can be monitored by checking
    /// the instance status.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - The snapshot doesn't exist
    /// - Incus command execution fails
    #[tracing::instrument(err)]
    pub(crate) async fn restore_snapshot_async(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        snapshot_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<(), InstanceOperationError> {
        let mut command = command();
        command
            .args(["query", "--request", "POST"])
            .arg(format!("/1.0/instances/{instance_name}"))
            .arg("--wait")
            .arg("--data")
            .arg(format!(r#"{{"restore": "{snapshot_name}"}}"#));

        debug!(
            ?command,
            %instance_name,
            %snapshot_name,
            "Starting async instance restore"
        );

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;

        if output.status.success() {
            debug!(%instance_name, %snapshot_name, "Restore operation started successfully");
            Ok(())
        } else {
            Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ))
        }
    }
}

/// Backup-related operations for instances.
impl BackupMetadata {
    /// Creates a new backup for the specified instance.
    ///
    /// This creates an Incus backup (exportable tarball) that can be uploaded to S3
    /// or stored locally. Unlike snapshots, backups are portable and can be restored
    /// on different Incus hosts.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The JSON response cannot be parsed
    #[tracing::instrument(err)]
    pub(crate) async fn create_backup(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        backup_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<CreateSnapshotResponse, InstanceOperationError> {
        let mut command = command();
        command
            .args(["query", "--request", "POST"])
            .arg(format!("/1.0/instances/{instance_name}/backups"))
            .arg("--data")
            .arg(format!(
                r#"{{"name": "{backup_name}", "compression_algorithm": "gzip", "instance_only": true}}"#
            ));

        debug!(?command, "Creating instance backup");

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        let response = serde_json::from_slice(&output.stdout)?;
        debug!(%instance_name, %backup_name, "Backup creation started");
        Ok(response)
    }

    /// Exports a backup and saves it to a local file.
    ///
    /// This downloads the backup tarball from Incus and saves it to the specified path.
    /// The backup must already exist (created via `create_backup`).
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The backup doesn't exist
    /// - Incus command execution fails
    /// - File I/O fails
    #[tracing::instrument(err)]
    pub(crate) async fn export_backup(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        backup_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        output_path: impl AsRef<std::path::Path> + std::fmt::Debug,
    ) -> Result<(), InstanceOperationError> {
        let mut command = command();
        command
            .arg("query")
            .arg(format!(
                "/1.0/instances/{instance_name}/backups/{backup_name}/export"
            ))
            .arg("--raw");

        debug!(?command, "Exporting instance backup");

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        // Write the backup data to file
        tokio::fs::write(&output_path, &output.stdout)
            .await
            .map_err(|e| InstanceOperationError::PersistencyError(PersistencyError::IO(e)))?;

        debug!(
            %instance_name,
            %backup_name,
            path = ?output_path,
            "Backup exported successfully"
        );
        Ok(())
    }

    /// Lists all backups for a specific instance.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    /// - The JSON response cannot be parsed
    #[tracing::instrument(err)]
    pub(crate) async fn list_backups(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
    ) -> Result<Vec<BackupMetadata>, InstanceOperationError> {
        let mut command = command();
        command.arg("query").arg(format!(
            "/1.0/instances/{instance_name}/backups?recursion=1"
        ));

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;
        trace!(?output);

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        let response: Vec<BackupMetadata> = serde_json::from_slice(&output.stdout)
            .map_err(|e| InstanceOperationError::Incus(IncusError::SerdeIncusOutput(e)))?;

        Ok(response)
    }

    /// Deletes a backup from Incus.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if:
    /// - The backup doesn't exist
    /// - Incus command execution fails
    #[tracing::instrument(err)]
    pub(crate) async fn delete_backup(
        instance_name: impl std::fmt::Display + std::fmt::Debug + Clone,
        backup_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<(), InstanceOperationError> {
        let mut command = command();
        command
            .args(["query", "--request", "DELETE"])
            .arg(format!(
                "/1.0/instances/{instance_name}/backups/{backup_name}"
            ))
            .arg("--wait");

        debug!(?command, "Deleting instance backup");

        let output = command
            .output()
            .await
            .map_err(|e| InstanceOperationError::Incus(IncusError::CommandIO(e)))?;

        if output.status.success() {
            debug!(%instance_name, %backup_name, "Backup deleted successfully");
            Ok(())
        } else {
            Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ))
        }
    }
}

impl InstanceSchedule {
    /// Runs the scheduled backup/snapshot based on the destination configuration.
    ///
    /// This method checks the destination type and either creates a local snapshot
    /// or creates a backup and uploads it to S3.
    ///
    /// # Errors
    ///
    /// Returns an `InstanceOperationError` if the operation fails.
    #[tracing::instrument(err)]
    pub(crate) async fn run_scheduled_backup(
        &self,
        settings: &crate::models::Settings,
    ) -> Result<(), InstanceOperationError> {
        use crate::models::BackupDestination;

        match &self.destination {
            BackupDestination::LocalSnapshot => {
                // Create local snapshot
                self.run_scheduled_snapshot().await
            }
            BackupDestination::S3 { destination_id } => {
                // Create backup and upload to S3
                self.run_scheduled_s3_backup(destination_id, settings).await
            }
        }
    }

    /// Creates a scheduled S3 backup and uploads it.
    async fn run_scheduled_s3_backup(
        &self,
        destination_id: &str,
        settings: &crate::models::Settings,
    ) -> Result<(), InstanceOperationError> {
        use crate::models::BackupMetadata;
        use crate::s3;

        // Find S3 destination
        let s3_dest = settings
            .s3_destinations
            .iter()
            .find(|d| d.id == destination_id)
            .ok_or_else(|| {
                InstanceOperationError::Incus(IncusError::CloudInit(format!(
                    "S3 destination not found: {destination_id}"
                )))
            })?;

        // Generate backup name
        let timestamp = Utc::now().format("%Y%m%d-%H%M%S");
        let backup_name = format!("scheduled-{}-{}", self.id, timestamp);

        debug!(
            instance_name = %self.instance_name,
            %backup_name,
            destination_id = %destination_id,
            "Creating scheduled S3 backup"
        );

        // Create backup via Incus API
        BackupMetadata::create_backup(&self.instance_name, &backup_name).await?;

        // Export backup to temporary file
        let temp_path = std::env::temp_dir().join(format!("{backup_name}.tar"));
        BackupMetadata::export_backup(&self.instance_name, &backup_name, &temp_path).await?;

        // Upload to S3 with compression
        let s3_key = format!("backups/{}/{}.tar.gz", self.instance_name, backup_name);
        s3::compress_and_upload(&temp_path, s3_dest, &s3_key)
            .await
            .map_err(|e| {
                InstanceOperationError::Incus(IncusError::CloudInit(format!(
                    "Failed to upload to S3: {e}"
                )))
            })?;

        // Clean up temporary file
        if let Err(e) = tokio::fs::remove_file(&temp_path).await {
            error!("Failed to remove temporary backup file: {}", e);
        }

        // Delete backup from Incus (we have it in S3 now)
        if let Err(e) = BackupMetadata::delete_backup(&self.instance_name, &backup_name).await {
            error!("Failed to delete local backup after S3 upload: {}", e);
        }

        debug!(
            instance_name = %self.instance_name,
            %backup_name,
            "Scheduled S3 backup completed successfully"
        );

        Ok(())
    }

    /// Creates a scheduled snapshot for the specified instance.
    ///
    /// This method runs a snapshot operation based on the provided schedule.
    /// The snapshot is created with a name that includes the current timestamp
    /// and an expiration date as defined in the schedule.
    ///
    /// # Errors
    ///
    /// Returns a `SchedulerError` if:
    /// - The instance doesn't exist
    /// - Incus command execution fails
    #[tracing::instrument(err)]
    async fn run_scheduled_snapshot(&self) -> Result<(), InstanceOperationError> {
        let instance_name = &self.instance_name;
        let mut command = command();
        command.args([
                "query",
                "--request", "POST",
                &format!("/1.0/instances/{instance_name}/snapshots"),
                "--data", &format!(
                    r#"{{\"name\": \"scheduled-{id}-{timestamp}\",\"expires_at\": \"{expiry}\",\"compression_algorithm\": \"gzip\",\"instance_only\": true,\"optimized_storage\": true}}"#,
                    id = self.id,
                    timestamp=Utc::now().format("%Y%m%d-%H%M%S"),
                    expiry=self.schedule.expiration_timestamp())
            ]);

        debug!(?command, "Running scheduled instance snapshot");

        let output = command
            .output()
            .await
            .map_err(|err| InstanceOperationError::Incus(IncusError::CommandIO(err)))?;

        if !output.status.success() {
            return Err(InstanceOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }
        debug!("Snapshot operation startedc");
        #[allow(clippy::let_unit_value)] // False-positive
        let response = serde_json::from_slice(&output.stdout)?;
        debug!(?response);
        Ok(response)
    }
}
