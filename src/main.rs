//! A TUI application for managing properties running in Incus.

use std::fs::File;

use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::prelude::*;
use tracing::{debug, error, info, warn};

use crate::models::PersistencyError;
use crate::scheduler::SchedulerClient;
use crate::scheduler::ipc::DAEMON_ADDRESS;
use crate::state::State;
mod self_update;

mod background_task_tracker;
mod event_handler;
mod incus;
mod models;
mod persistence;
mod s3;
mod scheduler;
mod state;
mod ui;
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
                .with_thread_ids(true)
                .log_internal_errors(true)
                .with_writer(log_file)
                .with_target(false)
                .with_ansi(true)
                .with_filter(env_filter),
        )
        .init();
    Ok(())
}

/// Version information from Cargo.toml
const VERSION: &str = env!("BUILD_VERSION");

/// Git commit hash (if available at build time)
const COMMIT_HASH: &str = env!("BUILD_COMMIT");

/// Whether the working tree was dirty at build time
const BUILD_DIRTY: &str = env!("BUILD_DIRTY");

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_logging()?;

    // Parse command line arguments
    let args: Vec<String> = std::env::args().collect();
    debug!(?args);

    // Check for --version flag first
    if args.contains(&"--version".to_string()) {
        println!("Version: {VERSION}");
        if !COMMIT_HASH.is_empty() {
            let dirty_marker = if BUILD_DIRTY == "true" { "-dirty" } else { "" };
            println!("Commit: {COMMIT_HASH}{dirty_marker}");
        }
        return Ok(());
    }

    // Initialize templates
    if let Err(err) = crate::models::Template::initialize_templates().await {
        warn!(
            ?err,
            "Failed to initialize templates, continuing with empty collection"
        );
    }

    // Check for flags
    let daemon_mode = args.contains(&"--daemon".to_string());

    if daemon_mode {
        // Run as daemon
        info!("Starting scheduler daemon");
        SchedulerClient::ensure_daemon_running_connect(&DAEMON_ADDRESS).await?;
        Ok(())
    } else {
        // Run TUI mode with potential auto-daemon start
        run_tui().await
    }
}

async fn run_tui() -> Result<(), Box<dyn std::error::Error>> {
    let (properties, settings) = match persistence::load().await {
        Err(PersistencyError::IO(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            warn!("No save file found. Starting with no properties and default settings.");
            (vec![], models::Settings::default())
        }
        Err(err) => {
            return Err(Box::new(err));
        }
        Ok(result) => result,
    };

    // Create client to communicate with daemon
    let client = SchedulerClient::ensure_daemon_running_connect(&DAEMON_ADDRESS).await?;

    // Custom terminal setup with mouse support
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = ratatui::Terminal::new(backend)?;

    // Run TUI with integrated scheduler client
    let mut state = State::new(properties, settings, client);
    let result = state.run(&mut terminal).await;

    // Cleanup terminal before applying update (if any)
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;

    // Check if an update should be applied
    if let Some(release) = state.pending_update {
        info!("Applying pending update to version {}", release.version);
        if let Err(err) = self_update::download_and_apply_update(release).await {
            error!(?err, "Failed to apply update");
            return Err(err);
        }
    }

    Ok(result?)
}
