//! Handles self-updating logic for the application.

use tokio::io::AsyncWriteExt;
use tracing::{error, info, warn};

/// Information about an available release from the update server.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct CustomRelease {
    /// The version string of the release.
    pub version: String,
    /// URL to download the release binary.
    pub download_url: String,
}

/// Check if an update is available
///
/// Returns `Some(CustomRelease)` if a newer version is available, `None` otherwise.
///
/// # Errors
///
/// Returns an error if the network request fails or the response cannot be parsed.
pub async fn check_for_update() -> Result<Option<CustomRelease>, Box<dyn std::error::Error>> {
    const PKG_NAME: &str = env!("CARGO_PKG_NAME");
    const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
    info!("Checking for updates...");

    // Build HTTP client with timeout
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;

    let release_url = "http://localhost:3000/releases/latest"; // TODO Replace with actual release URL

    let response = client
        .get(release_url)
        .header("User-Agent", format!("{PKG_NAME}/{CURRENT_VERSION}"))
        .send()
        .await?;

    if !response.status().is_success() {
        warn!("Failed to fetch release info: HTTP {}", response.status());
        return Ok(None); // Don't fail if update check fails
    }

    let release: CustomRelease = response.json().await?;

    info!(
        "Current version: {}, Latest version: {}",
        CURRENT_VERSION, release.version
    );

    // Compare with current version
    if release.version == CURRENT_VERSION {
        info!("Already running the latest version");
        Ok(None)
    } else {
        info!("New version available: {}", release.version);
        Ok(Some(release))
    }
}

/// Download and apply an update
///
/// # Errors
///
/// Returns an error if the download fails, the binary cannot be replaced, or the new process cannot be started.
pub async fn download_and_apply_update(
    release: CustomRelease,
) -> Result<(), Box<dyn std::error::Error>> {
    const PKG_NAME: &str = env!("CARGO_PKG_NAME");
    const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

    let print = format!("Downloading update to version {}...", release.version);
    info!(print);
    println!("{print}");

    // Build HTTP client with timeout
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()?;
    // Download new binary
    let bin_response = client.get(&release.download_url).send().await?;
    if !bin_response.status().is_success() {
        let print = format!(
            "Failed to download new binary: HTTP {}",
            bin_response.status()
        );
        warn!(print);
        println!("{print}");
        return Ok(());
    }
    let bin_bytes = bin_response.bytes().await?;
    // Write to a temp file
    let mut tmp_path = std::env::temp_dir();
    tmp_path.push(format!("{PKG_NAME}_{CURRENT_VERSION}_update"));
    let mut tmp_file = tokio::fs::File::create(&tmp_path).await?;
    tmp_file.write_all(&bin_bytes).await?;
    tmp_file.sync_all().await?;
    // Replace current executable and restart
    let print = format!(
        "Update to version {} downloaded. Updating...",
        release.version
    );
    info!(print);
    println!("{print}");

    let exe_path = std::env::current_exe()?;
    self_replace::self_replace(tmp_path).inspect_err(|err| {
        let print = format!("Failed to replace binary: {err}");
        println!("{print}");
        error!(?err, print);
    })?;

    info!("Binary replaced. Restarting application...");

    // Execute the new binary with the same arguments

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        use tracing::debug;

        debug!(?exe_path, "Restarting with executable path");
        let err = std::process::Command::new(&exe_path)
            // Skip the first arg (program name)
            .args(std::env::args().skip(1))
            .exec(); // exec replaces the current process

        error!("Failed to restart application: {}", err);

        // If exec returns, it failed
        Err(Box::new(err))
    }

    #[cfg(not(unix))]
    {
        println!("Please restart the application to complete the update.");
        std::process::exit(0);
    }
}
