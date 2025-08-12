use std::io::Write as _;
use std::process::{Command, Output, Stdio};

use thiserror::Error;
use tracing::{debug, error, trace};

use crate::models::status::ContainerStatus;
use crate::models::{ContainerTemplateError, PersistencyError, Property};
use crate::util::command_to_vec;

#[derive(Debug, Error)]
pub enum ContainerOperationError {
    #[error(transparent)]
    Incus(#[from] IncusError),
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    #[error(transparent)]
    PersistencyError(#[from] PersistencyError),
    #[error(transparent)]
    ContainerTemplate(#[from] ContainerTemplateError),
}

#[derive(Debug, Error)]
pub enum IncusError {
    #[error("Error in cloud-settings: {0}")]
    CloudInit(String),
    #[error(transparent)]
    Serde(serde_json::Error),
    #[error(transparent)]
    SerdeIncusOutput(serde_json::Error),
    #[error(transparent)]
    CommandIO(#[from] std::io::Error),
    #[error("Command exited with failure: {command:?}, {output:#?}")]
    UnsuccessfulCommand {
        command: Vec<String>,
        output: Output,
    },
}

/// Creates a new Incus command
#[inline]
fn command() -> Command {
    Command::new("incus")
}

/// Cleans up a String to an Incus-valid Identifier String (i.e., alphanumeric and dash only).
pub(crate) fn clean_identifier(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

/// Launch a container with the given configuration
pub(crate) fn launch_container(
    image: &str,
    instance_name: &str,
    yaml_config: &str,
) -> Result<(), IncusError> {
    let mut command = command();
    command
        .arg("launch")
        // Image to launch
        .arg(format!("images:{image}"))
        // Instance name
        .arg(instance_name)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped());

    let mut child = command.spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .expect("Stdin was manually set to piped.");

    debug!(?command, "Spawning container launch command");
    let yaml_config = yaml_config.to_string();
    std::thread::spawn(move || stdin.write_all(yaml_config.as_bytes()));

    let output = child.wait_with_output()?;
    if output.status.success() {
        debug!(%instance_name, "Container launched successfully");
        Ok(())
    } else {
        error!(
            ?output,
            %instance_name,
            "Container creation was not successful"
        );
        Err(IncusError::UnsuccessfulCommand {
            command: command_to_vec(&command),
            output,
        })
    }
}

impl Property {
    #[tracing::instrument(skip(self), level = tracing::Level::DEBUG, err)]
    pub fn create_containers(&mut self) -> Result<(), ContainerOperationError> {
        for container in &mut self
            .template
            .write()
            .expect("Only one thread should run for now")
            .containers
        {
            let yaml_config = container
                .get_ready_template(self.variables.get(&container.name).ok_or_else(|| {
                    ContainerOperationError::ContainerTemplate(
                        ContainerTemplateError::VariableReplacement(
                            "Container is not set for property".to_string(),
                        ),
                    )
                })?)
                .map_err(ContainerOperationError::ContainerTemplate)?;
            debug!(%yaml_config, "Replaced variables");

            let instance_name = format!(
                "{}-{}",
                clean_identifier(&self.name),
                clean_identifier(&container.name)
            );

            launch_container(&container.image, &instance_name, &yaml_config)
                .map_err(ContainerOperationError::Incus)?;
        }
        Ok(())
    }
}

impl ContainerStatus {
    #[tracing::instrument]
    pub fn get(
        instance_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<Self, ContainerOperationError> {
        let mut command = command();
        command
            .arg("query")
            .arg(format!("/1.0/instances/{instance_name}/state"));
        debug!(?command, "Getting container state");

        let output = command
            .output()
            .map_err(|e| ContainerOperationError::Incus(IncusError::CommandIO(e)))?;
        trace!(?output);

        if !output.status.success() {
            return Err(ContainerOperationError::Incus(
                IncusError::UnsuccessfulCommand {
                    command: command_to_vec(&command),
                    output,
                },
            ));
        }

        serde_json::from_slice(&output.stdout)
            .map_err(|e| ContainerOperationError::Incus(IncusError::SerdeIncusOutput(e)))
    }
}
