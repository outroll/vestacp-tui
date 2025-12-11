//! A library for managing Incus containers.
//!
//! This crate provides the core functionality for interacting with Incus/LXC containers,
//! including container lifecycle management, backup operations, S3 integration, and scheduling.

pub mod background_task_tracker;
pub mod incus;
pub mod models;
pub mod persistence;
pub mod s3;
pub mod scheduler;
pub mod self_update;
pub mod util;
