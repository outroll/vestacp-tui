//! A TUI application for managing properties running in Incus.

use std::fs::File;

use vestacp_lite::ui::State;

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
    let mut terminal = ratatui::init();
    let app_result = State::load().unwrap_or_default().run(&mut terminal);
    ratatui::restore();

    app_result
}
