//! A library for managing Incus containers.
//!
//! This crate provides the core functionality for interacting with Incus/LXC containers,
//! including container lifecycle management, backup operations, S3 integration, and scheduling.

/// Background task tracking for async operations.
pub mod background_task_tracker;
/// Incus/LXC container operations and error types.
pub mod incus;
/// Data models for properties, instances, templates, and configuration.
pub mod models;
/// Persistence layer for saving/loading application state.
pub mod persistence;
/// AWS S3 integration for backup storage.
pub mod s3;
/// Scheduling system for automated backups and snapshots.
pub mod scheduler;
/// Self-update functionality for the application.
pub mod self_update;
/// Utility functions and types.
pub mod util;

// Re-export cron for use by the binary
pub use cron;
