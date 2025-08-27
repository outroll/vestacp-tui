use crate::models::Property;
use crate::scheduler::ipc::{SchedulerCommand, SchedulerResponse, get_socket_path};
use crate::scheduler::{SchedulerError, SchedulerRuntime};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};
use tracing::{debug, error, info};

/// Server component to manage scheduler daemon communication
pub(crate) struct SchedulerServer {
    socket_path: PathBuf,
    runtime: Arc<RwLock<SchedulerRuntime>>,
    poll_interval: Duration,
}

impl SchedulerServer {
    pub(crate) fn new(runtime: Arc<RwLock<SchedulerRuntime>>) -> Self {
        let socket_path = get_socket_path();
        Self {
            socket_path,
            runtime,
            poll_interval: Duration::from_millis(100),
        }
    }

    /// Start the server
    pub(crate) fn start(&self) -> Result<(), SchedulerError> {
        // Remove socket if it exists
        if self.socket_path.exists() {
            std::fs::remove_file(&self.socket_path).map_err(|e| {
                SchedulerError::DaemonError(format!("Failed to remove existing socket: {e}"))
            })?;
        }

        // Ensure parent directory exists
        if let Some(parent) = self.socket_path.parent()
            && !parent.exists()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                SchedulerError::DaemonError(format!("Failed to create socket directory: {e}"))
            })?;
        }

        // Create socket and listen
        let listener = UnixListener::bind(&self.socket_path)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to create socket: {e}")))?;

        info!("Scheduler daemon listening on {:?}", self.socket_path);

        // Set socket to non-blocking
        listener
            .set_nonblocking(true)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to set nonblocking: {e}")))?;

        // Start server loop in the current thread
        self.run_server(&listener)?;

        Ok(())
    }

    /// Run the server loop
    fn run_server(&self, listener: &UnixListener) -> Result<(), SchedulerError> {
        // Get a reference to the exit flag
        let should_exit = {
            let runtime = self.runtime.read().map_err(|_| {
                SchedulerError::DaemonError("Failed to acquire read lock on runtime".to_string())
            })?;
            Arc::clone(&runtime.exit)
        };

        while !should_exit.load(Ordering::SeqCst) {
            // Check for connections with timeout
            match listener.accept() {
                Ok((stream, _)) => {
                    debug!("Accepted new client connection");
                    // Handle client connection
                    if let Err(e) = self.handle_client(stream) {
                        error!("Error handling client: {}", e);
                    }
                }
                Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                    // No connections, sleep and try again
                    std::thread::sleep(self.poll_interval);
                }
                Err(e) => {
                    error!("Error accepting connection: {}", e);
                    return Err(SchedulerError::DaemonError(format!("Socket error: {e}")));
                }
            }
        }

        // Clean up socket file
        if let Err(e) = std::fs::remove_file(&self.socket_path) {
            error!("Error removing socket file: {}", e);
        }

        Ok(())
    }

    /// Handle a client connection
    fn handle_client(&self, mut stream: UnixStream) -> Result<(), SchedulerError> {
        // Set a read timeout
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to set timeout: {e}")))?;

        // Read command
        let mut buffer = Vec::new();
        match stream.read_to_end(&mut buffer) {
            Ok(_) => {}
            Err(e) => {
                return Err(SchedulerError::DaemonError(format!(
                    "Failed to read command: {e}"
                )));
            }
        }

        if buffer.is_empty() {
            return Err(SchedulerError::DaemonError(
                "Empty command received".to_string(),
            ));
        }

        // Deserialize command
        let command: SchedulerCommand = bincode::deserialize(&buffer).map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to deserialize command: {e}"))
        })?;

        debug!("Received command: {:?}", command);

        // Process command
        let response = self.process_command(command)?;

        // Serialize response
        let response_data = bincode::serialize(&response).map_err(|e| {
            SchedulerError::DaemonError(format!("Failed to serialize response: {e}"))
        })?;

        // Send response
        stream
            .write_all(&response_data)
            .map_err(|e| SchedulerError::DaemonError(format!("Failed to send response: {e}")))?;

        debug!("Sent response: {:?}", response);

        Ok(())
    }

    /// Process a command and generate a response
    fn process_command(
        &self,
        command: SchedulerCommand,
    ) -> Result<SchedulerResponse, SchedulerError> {
        match command {
            SchedulerCommand::GetStatus => {
                let runtime = self.runtime.read().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire read lock on runtime".to_string(),
                    )
                })?;

                // Count schedules
                let schedule_count = runtime.properties.iter().map(|p| p.schedules.len()).sum();

                // Get next run time
                let next_run = runtime
                    .properties
                    .iter()
                    .flat_map(|p| p.schedules.values())
                    .filter_map(|s| if s.enabled { Some(s.next_run) } else { None })
                    .min();

                Ok(SchedulerResponse::Status {
                    running: true,
                    schedule_count,
                    next_run,
                })
            }

            SchedulerCommand::GetSchedules {
                property_domain,
                container_name,
            } => {
                let runtime = self.runtime.read().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire read lock on runtime".to_string(),
                    )
                })?;

                // Find property
                let property = runtime
                    .properties
                    .iter()
                    .find(|p| p.domain == property_domain);

                match property {
                    Some(property) => {
                        // Filter schedules by container name if specified
                        let schedules = property
                            .schedules
                            .values()
                            .filter(|s| {
                                container_name
                                    .as_ref()
                                    .is_none_or(|name| s.container_name == *name)
                            })
                            .cloned()
                            .collect::<Vec<_>>();

                        Ok(SchedulerResponse::Schedules { schedules })
                    }
                    None => Ok(SchedulerResponse::Error {
                        message: format!("Property not found: {property_domain}"),
                    }),
                }
            }

            SchedulerCommand::AddSchedule { schedule } => {
                let mut runtime = self.runtime.write().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire write lock on runtime".to_string(),
                    )
                })?;

                // Find property
                let property = runtime
                    .properties
                    .iter_mut()
                    .find(|p| p.domain == schedule.property_domain);

                match property {
                    Some(property) => {
                        // Add schedule
                        property.schedules.insert(schedule.id.clone(), schedule);

                        // Save properties
                        match Property::save_properties(&runtime.properties) {
                            Ok(()) => Ok(SchedulerResponse::Success),
                            Err(e) => Ok(SchedulerResponse::Error {
                                message: format!("Failed to save properties: {e}"),
                            }),
                        }
                    }
                    None => Ok(SchedulerResponse::Error {
                        message: format!("Property not found: {}", schedule.property_domain),
                    }),
                }
            }

            SchedulerCommand::DeleteSchedule {
                property_domain,
                id,
            } => {
                let mut runtime = self.runtime.write().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire write lock on runtime".to_string(),
                    )
                })?;

                // Find property
                let property = runtime
                    .properties
                    .iter_mut()
                    .find(|p| p.domain == property_domain);

                match property {
                    Some(property) => {
                        // Remove schedule
                        if property.schedules.remove(&id).is_none() {
                            return Ok(SchedulerResponse::Error {
                                message: format!("Schedule not found: {id}"),
                            });
                        }

                        // Save properties
                        match Property::save_properties(&runtime.properties) {
                            Ok(()) => Ok(SchedulerResponse::Success),
                            Err(e) => Ok(SchedulerResponse::Error {
                                message: format!("Failed to save properties: {e}"),
                            }),
                        }
                    }
                    None => Ok(SchedulerResponse::Error {
                        message: format!("Property not found: {property_domain}"),
                    }),
                }
            }

            SchedulerCommand::EnableSchedule {
                property_domain,
                id,
                enabled,
            } => {
                let mut runtime = self.runtime.write().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire write lock on runtime".to_string(),
                    )
                })?;

                // Find property
                let property = runtime
                    .properties
                    .iter_mut()
                    .find(|p| p.domain == property_domain);

                match property {
                    Some(property) => {
                        // Find schedule
                        let schedule = property.schedules.get_mut(&id);

                        match schedule {
                            Some(schedule) => {
                                // Update enabled status
                                schedule.enabled = enabled;

                                // Save properties
                                match Property::save_properties(&runtime.properties) {
                                    Ok(()) => Ok(SchedulerResponse::Success),
                                    Err(e) => Ok(SchedulerResponse::Error {
                                        message: format!("Failed to save properties: {e}"),
                                    }),
                                }
                            }
                            None => Ok(SchedulerResponse::Error {
                                message: format!("Schedule not found: {id}"),
                            }),
                        }
                    }
                    None => Ok(SchedulerResponse::Error {
                        message: format!("Property not found: {property_domain}"),
                    }),
                }
            }

            SchedulerCommand::ForceRunSchedule {
                property_domain,
                id,
            } => {
                // Find property and schedule (read lock)
                let schedule = {
                    let runtime = self.runtime.read().map_err(|_| {
                        SchedulerError::DaemonError(
                            "Failed to acquire read lock on runtime".to_string(),
                        )
                    })?;

                    // Find property
                    let property = runtime
                        .properties
                        .iter()
                        .find(|p| p.domain == property_domain);

                    match property {
                        Some(property) => {
                            // Find schedule
                            match property.schedules.get(&id) {
                                Some(schedule) => Ok(schedule.clone()),
                                None => Err(SchedulerResponse::Error {
                                    message: format!("Schedule not found: {id}"),
                                }),
                            }
                        }
                        None => Err(SchedulerResponse::Error {
                            message: format!("Property not found: {property_domain}"),
                        }),
                    }
                };

                // Handle errors from above block
                let schedule = match schedule {
                    Ok(schedule) => schedule,
                    Err(response) => return Ok(response),
                };

                // Execute snapshot
                // No need to lock the runtime for this operation
                if let Err(e) = SchedulerRuntime::create_snapshot(&schedule) {
                    return Ok(SchedulerResponse::Error {
                        message: format!("Failed to execute schedule: {e}"),
                    });
                }

                // Update schedule's next run time
                {
                    let mut runtime = self.runtime.write().map_err(|_| {
                        SchedulerError::DaemonError(
                            "Failed to acquire write lock on runtime".to_string(),
                        )
                    })?;

                    // Find property again with write lock
                    if let Some(property) = runtime
                        .properties
                        .iter_mut()
                        .find(|p| p.domain == property_domain)
                    {
                        // Find schedule again with write lock
                        if let Some(schedule) = property.schedules.get_mut(&id) {
                            // Update next run time
                            schedule.update_next_run();
                            schedule.last_run = Some(SystemTime::now());

                            // Save properties
                            if let Err(e) = Property::save_properties(&runtime.properties) {
                                return Ok(SchedulerResponse::Error {
                                    message: format!("Failed to save properties: {e}"),
                                });
                            }
                        }
                    }
                }

                Ok(SchedulerResponse::Success)
            }

            SchedulerCommand::SyncProperties { properties } => {
                let mut runtime = self.runtime.write().map_err(|_| {
                    SchedulerError::DaemonError(
                        "Failed to acquire write lock on runtime".to_string(),
                    )
                })?;

                // Replace properties
                runtime.properties = properties;

                // Save properties
                match Property::save_properties(&runtime.properties) {
                    Ok(()) => Ok(SchedulerResponse::Success),
                    Err(e) => Ok(SchedulerResponse::Error {
                        message: format!("Failed to save properties: {e}"),
                    }),
                }
            }

            SchedulerCommand::Shutdown => {
                // Set exit flag
                {
                    let runtime = self.runtime.read().map_err(|_| {
                        SchedulerError::DaemonError(
                            "Failed to acquire read lock on runtime".to_string(),
                        )
                    })?;
                    runtime.exit.store(true, Ordering::SeqCst);
                }
                Ok(SchedulerResponse::Success)
            }
        }
    }
}
