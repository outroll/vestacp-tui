//! A TUI application for managing properties running in Incus.

use std::fs::File;

mod incus;
mod models;
mod scheduler;
mod ui;
use crate::ui::state::State;
use tracing::{info, warn};
pub mod util;

/// Similar to the `std::dbg!` macro, but generates `tracing` events rather
/// than printing to standard output.
///
/// By default, the verbosity level for the generated events is `DEBUG`, but
/// this can be customized.
#[macro_export]
macro_rules! dbg {
     (target: $target:expr, level: $level:expr, $ex:expr) => {
         match $ex {
             value => {
                 tracing::event!(target: $target, $level, ?value, stringify!($ex));
                 value
             }
         }
     };
     (level: $level:expr, $ex:expr) => {
         dbg!(target: module_path!(), level: $level, $ex)
     };
     (target: $target:expr, $ex:expr) => {
         dbg!(target: $target, level: tracing::Level::DEBUG, $ex)
     };
     ($ex:expr) => {
         dbg!(level: tracing::Level::DEBUG, $ex)
     };
 }

fn init_logging() -> std::io::Result<()> {
    use tracing_subscriber::{EnvFilter, Layer, layer::SubscriberExt, util::SubscriberInitExt};

    let env_filter = EnvFilter::from_default_env();

    // If RUST_LOG is not set or set to "off", don't initialize the subscriber
    if env_filter.max_level_hint().is_none() {
        return Ok(());
    }

    let log_file = File::create(format!("{}.log", env!("CARGO_CRATE_NAME")))?;

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_file(true)
                .with_line_number(true)
                .with_writer(log_file)
                .with_target(false)
                .with_ansi(true)
                .with_filter(env_filter),
        )
        .init();
    Ok(())
}

fn main() -> Result<(), std::io::Error> {
    init_logging()?;

    // Check for daemon flag
    let args: Vec<String> = std::env::args().collect();
    let daemon_mode = args.contains(&"--daemon".to_string());

    if daemon_mode {
        // Run in daemon mode
        run_daemon().map(|_| ())
    } else {
        // Run TUI mode with potential auto-daemon start
        run_tui()
    }
}

/// Runs the application in daemon mode, processing scheduled tasks in the background.
///
/// # Errors
///
/// Returns an error if loading properties fails or if there's an error starting the daemon process.
pub fn run_daemon() -> Result<Vec<crate::models::Property>, std::io::Error> {
    use crate::models::Property;
    use crate::scheduler::SchedulerRuntime;

    tracing::info!("Starting VestaCP scheduler daemon");

    // Load properties
    let properties =
        Property::load_properties().map_err(|e| std::io::Error::other(e.to_string()))?;

    // Run as daemon with IPC server
    SchedulerRuntime::run_as_daemon(properties.clone())
        .map_err(|e| std::io::Error::other(e.to_string()))?;

    Ok(properties)
}

fn run_tui() -> Result<(), std::io::Error> {
    use crate::models::Property;
    use crate::scheduler::SchedulerClient;

    // Load properties
    let properties =
        Property::load_properties().map_err(|e| std::io::Error::other(e.to_string()))?;

    // Create client
    let client = SchedulerClient::default();

    // Ensure daemon is running if needed
    if let Err(e) = client.ensure_daemon_running() {
        warn!(?e, "Failed to start scheduler daemon");
    } else {
        info!("Ensured scheduler daemon is running");

        // Sync properties with daemon to ensure it has latest data
        if let Err(e) = client.sync_properties(&properties) {
            warn!(?e, "Failed to sync properties with daemon");
        }
    }

    // Run TUI with integrated scheduler client
    let mut terminal = ratatui::init();
    State::new(properties).run(&mut terminal)?;
    ratatui::restore();

    Ok(())
}
