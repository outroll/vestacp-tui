//! Build script to capture version information and git metadata at compile time.

use std::process::Command;

fn main() {
    // Get the version from Cargo.toml
    let version = env!("CARGO_PKG_VERSION");
    println!("cargo:rustc-env=BUILD_VERSION={version}");

    // Try to get git commit hash (8 characters)
    // If git is not available or this isn't a git repo, we'll set an empty string
    let git_hash = Command::new("git")
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                String::from_utf8(output.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    println!("cargo:rustc-env=BUILD_COMMIT={git_hash}");

    // Check if the working tree is dirty (has uncommitted changes)
    // We check both staged and unstaged changes
    let is_dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                String::from_utf8(output.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    println!("cargo:rustc-env=BUILD_DIRTY={is_dirty}");

    // Re-run if HEAD changes (for git hash updates)
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs");
}
