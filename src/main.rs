//! A TUI application for managing properties running in Incus.

use std::fs::File;

use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::prelude::*;
use tracing::{debug, info, warn};

use crate::models::{PersistencyError, Property};
use crate::scheduler::SchedulerClient;
use crate::scheduler::ipc::DAEMON_ADDRESS;
use crate::state::State;

mod event_handler;
mod incus;
mod models;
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

// 1. Add a struct for your custom release endpoint response
#[derive(serde::Deserialize)]
struct CustomRelease {
    version: String,
    download_url: String,
}

// 2. Implement the auto-update logic
async fn poll_and_update() -> Result<(), Box<dyn std::error::Error>> {
    // Query your custom endpoint for the latest release info
    let release: CustomRelease = reqwest::get("https://your-api/releases/latest")
        .await?
        .json()
        .await?;

    // Compare with current version
    if release.version != env!("CARGO_PKG_VERSION") {
        let status = self_update::Update::configure()
            .target(&env!("CARGO_PKG_NAME"))
            .bin_name(&env!("CARGO_PKG_NAME"))
            .current_version(env!("CARGO_PKG_VERSION"))
            .url(&release.download_url)
            .show_download_progress(true)
            .no_confirm(true)
            .build()?
            .update()?;

        if let self_update::Status::Updated(version) = status {
            println!("Updated to version {}", version);
            // Optionally, restart the app or notify the user
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_logging()?;

    // Initialize templates
    if let Err(err) = crate::models::Template::initialize_templates().await {
        warn!(
            ?err,
            "Failed to initialize templates, continuing with empty collection"
        );
    }

    // Check for daemon flag
    let args: Vec<String> = std::env::args().collect();
    debug!(?args);

    // 3. Parse the --disable-autoupdate flag
    let autoupdate_enabled = !args.contains(&"--disable-autoupdate".to_string());

    if args.contains(&"--daemon".to_string()) {
        // Run as daemon
        info!("Starting scheduler daemon");
        SchedulerClient::ensure_daemon_running_connect(&DAEMON_ADDRESS).await?;
        Ok(())
    } else {
        // 4. Trigger auto-update before running the TUI
        if autoupdate_enabled {
            poll_and_update().await?;
        }
        // Run TUI mode with potential auto-daemon start
        run_tui().await
    }
}

async fn run_tui() -> Result<(), Box<dyn std::error::Error>> {
    let properties = match Property::load_from_file().await {
        Err(PersistencyError::IO(err)) if err.kind() == std::io::ErrorKind::NotFound => {
            warn!("No properties file found. Starting with no properties.");
            vec![]
        }
        Err(err) => {
            return Err(Box::new(err));
        }
        Ok(properties) => properties,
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
    let result = State::new(properties, client).run(&mut terminal).await;

    // Cleanup
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;

    Ok(result?)
}
