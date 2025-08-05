use std::io::Write as _;
use std::process::{Command, Output, Stdio};

use thiserror::Error;
use tracing::{debug, error};

use crate::models::{ContainerTemplate, PersistencyError, Property};

#[derive(Debug, Error)]
pub enum ContainerOperationError {
    #[error("Error in cloud-settings: {0}")]
    CloudInit(String),
    #[error(transparent)]
    Serde(serde_json::Error),
    #[error(transparent)]
    SerdeIncusOutput(serde_json::Error),
    #[error(transparent)]
    CommandIO(#[from] std::io::Error),
    #[error("Command exited with failure: {0:?}")]
    UnsuccessfulCommand(Output),
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    #[error(transparent)]
    PersistencyError(#[from] PersistencyError),
}

type ContainerResult<T> = std::result::Result<T, ContainerOperationError>;

impl Property {
    #[inline]
    fn command() -> Command {
        Command::new("incus")
    }

    /// Cleans up a string to an Incus-valid String (alphanumeric and dash only).
    fn clean_idenfifier(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect()
    }

    #[tracing::instrument(skip(self), level = tracing::Level::DEBUG, err)]
    pub(crate) fn create_containers(&mut self) -> ContainerResult<()> {
        for container in &mut self
            .template
            .write()
            .expect("Only one thread should run for now")
            .containers
        {
            let yaml_config = container.get_yaml()?;
            let yaml_config = ContainerTemplate::replace_vars(
                yaml_config,
                &[("cpu".to_string(), "2".to_string())].into_iter().collect(),
            )
            .expect("Placeholder for now");
            debug!(%yaml_config, "Replaced variables");

            let instance_name = format!(
                "{}-{}",
                Self::clean_idenfifier(&self.name),
                Self::clean_idenfifier(&container.name)
            );

            let mut command = Self::command();
            command
                .arg("launch")
                // Image to launch
                .arg(format!("images:{}", container.image))
                // Instance name
                .arg(&instance_name)
                .stdin(Stdio::piped())
                .stderr(Stdio::piped())
                .stdout(Stdio::piped());
            let mut child = command.spawn()?;
            let mut stdin = child
                .stdin
                .take()
                .expect("Stdin was manually set to piped.");
            debug!(?command, "Spawning command");
            std::thread::spawn(move || stdin.write_all(yaml_config.as_bytes()));
            let response = child.wait_with_output()?;
            if response.status.success() {
                self.containers.push(instance_name);
            } else {
                error!(
                    ?response,
                    %instance_name,
                    "At least one container creation was not successful. Halting"
                );
                return Err(ContainerOperationError::UnsuccessfulCommand(response));
            }
        }
        Ok(())
    }
}
