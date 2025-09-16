use serde::{Deserialize, Serialize};

/// Represents a snapshot operation for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct InstanceSnapshot {
    /// When the snapshot was created
    pub created_at: String,
    /// When the snapshot expires (gets auto-deleted)
    pub expires_at: Option<String>,
    /// Snapshot name
    pub name: String,
    /// Size of the snapshot in bytes
    pub size: i128,
}

/// Request structure for creating a new snapshot.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct CreateSnapshotRequest {
    /// Snapshot name
    pub name: String,
    /// What compression algorithm to use
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compression_algorithm: Option<String>,
    /// When the snapshot expires (gets auto-deleted)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Whether to ignore snapshots
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_only: Option<bool>,
    /// Whether to use a pool-optimized binary format
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimized_storage: Option<bool>,
}

impl CreateSnapshotRequest {
    /// Creates a simple snapshot request with just a name.
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            compression_algorithm: Some("gzip".to_string()),
            expires_at: None,
            instance_only: Some(true), // Only snapshot the instance, not snapshots
            optimized_storage: Some(true),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CreateSnapshotResponse {
    pub id: String,
    pub status: String,
    pub status_code: u8,
}

/// Status of a restore operation for a single instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum RestoreStatus {
    /// No restore operation is currently running
    Idle,
    /// Restore operation is in progress
    InProgress {
        /// Name of the snapshot being restored
        snapshot_name: String,
    },
    /// Restore operation completed successfully (will linger for a few frames)
    Completed {
        /// Name of the snapshot that was restored
        snapshot_name: String,
        /// Timestamp when the restore completed (for lingering)
        completed_at: u64,
    },
    /// Restore operation failed
    Failed {
        /// Error message
        error: String,
        /// Name of the snapshot that failed to restore
        snapshot_name: String,
    },
}

impl Default for RestoreStatus {
    fn default() -> Self {
        Self::Idle
    }
}

impl RestoreStatus {
    /// Returns true if a restore operation is currently in progress.
    pub(crate) fn is_in_progress(&self) -> bool {
        matches!(self, Self::InProgress { .. })
    }

    /// Returns true if the last restore operation failed.
    pub(crate) fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    /// Returns true if the restore operation completed recently.
    pub(crate) fn is_completed(&self) -> bool {
        matches!(self, Self::Completed { .. })
    }

    /// Returns the snapshot name being restored, completed, or that failed to restore.
    pub(crate) fn snapshot_name(&self) -> Option<&str> {
        match self {
            Self::InProgress { snapshot_name }
            | Self::Completed { snapshot_name, .. }
            | Self::Failed { snapshot_name, .. } => Some(snapshot_name),
            Self::Idle => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_instance_snapshot_deserialization() {
        // Test with basic snapshot data from incus API
        let json = r#"{
            "architecture": "x86_64",
            "config": {},
            "created_at": "2025-09-04T07:44:46.71966266Z",
            "devices": {},
            "ephemeral": false,
            "expires_at": "0001-01-01T00:00:00Z",
            "last_used_at": "0001-01-01T00:00:00Z",
            "name": "a-mariadb",
            "profiles": ["default"],
            "size": -1,
            "stateful": false
        }"#;

        let snapshot: InstanceSnapshot =
            serde_json::from_str(json).expect("Could not parse snapshot JSON from incus API");

        assert_eq!(snapshot.name, "a-mariadb");
        assert_eq!(snapshot.created_at, "2025-09-04T07:44:46.71966266Z");
        assert_eq!(
            snapshot.expires_at,
            Some("0001-01-01T00:00:00Z".to_string())
        );
        assert_eq!(snapshot.size, -1);
    }

    #[test]
    fn test_instance_snapshot_with_no_expires_at() {
        // Test snapshot with null expires_at
        let json = r#"{
            "architecture": "x86_64",
            "config": {},
            "created_at": "2025-09-16T06:42:09.10269869Z",
            "devices": {},
            "ephemeral": false,
            "expires_at": null,
            "last_used_at": "0001-01-01T00:00:00Z",
            "name": "test-snapshot",
            "profiles": ["default"],
            "size": 1234567890,
            "stateful": false
        }"#;

        let snapshot: InstanceSnapshot =
            serde_json::from_str(json).expect("Could not parse snapshot JSON with null expires_at");

        assert_eq!(snapshot.name, "test-snapshot");
        assert_eq!(snapshot.created_at, "2025-09-16T06:42:09.10269869Z");
        assert_eq!(snapshot.expires_at, None);
        assert_eq!(snapshot.size, 1_234_567_890);
    }

    #[test]
    fn test_instance_snapshot_list_deserialization() {
        // Test parsing a list of snapshots like from incus API
        let json = r#"[
            {
                "architecture": "x86_64",
                "config": {},
                "created_at": "2025-09-04T07:44:46.71966266Z",
                "devices": {},
                "ephemeral": false,
                "expires_at": "0001-01-01T00:00:00Z",
                "last_used_at": "0001-01-01T00:00:00Z",
                "name": "a-mariadb",
                "profiles": ["default"],
                "size": -1,
                "stateful": false
            },
            {
                "architecture": "x86_64",
                "config": {},
                "created_at": "2025-09-04T08:17:29.741155793Z",
                "devices": {},
                "ephemeral": false,
                "expires_at": "0001-01-01T00:00:00Z",
                "last_used_at": "0001-01-01T00:00:00Z",
                "name": "2025-09-04081729732318013UTC",
                "profiles": ["default"],
                "size": -1,
                "stateful": false
            },
            {
                "architecture": "x86_64",
                "config": {},
                "created_at": "2025-09-16T06:42:09.10269869Z",
                "devices": {},
                "ephemeral": false,
                "expires_at": "0001-01-01T00:00:00Z",
                "last_used_at": "0001-01-01T00:00:00Z",
                "name": "2025-09-16064209092481571UTC",
                "profiles": ["default"],
                "size": -1,
                "stateful": false
            }
        ]"#;

        let snapshots: Vec<InstanceSnapshot> =
            serde_json::from_str(json).expect("Could not parse snapshot list JSON");

        assert_eq!(snapshots.len(), 3);
        assert_eq!(snapshots[0].name, "a-mariadb");
        assert_eq!(snapshots[1].name, "2025-09-04081729732318013UTC");
        assert_eq!(snapshots[2].name, "2025-09-16064209092481571UTC");
    }

    #[test]
    fn test_create_snapshot_request_new() {
        let request = CreateSnapshotRequest::new("test-snapshot");

        assert_eq!(request.name, "test-snapshot");
        assert_eq!(request.compression_algorithm, Some("gzip".to_string()));
        assert_eq!(request.expires_at, None);
        assert_eq!(request.instance_only, Some(true));
        assert_eq!(request.optimized_storage, Some(true));
    }

    #[test]
    fn test_create_snapshot_request_serialization() {
        let request = CreateSnapshotRequest {
            name: "my-snapshot".to_string(),
            compression_algorithm: Some("gzip".to_string()),
            expires_at: Some("2025-12-31T23:59:59Z".to_string()),
            instance_only: Some(true),
            optimized_storage: Some(false),
        };

        let json =
            serde_json::to_string(&request).expect("Could not serialize CreateSnapshotRequest");

        // Parse it back to verify structure
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("Could not parse serialized JSON");

        assert_eq!(parsed["name"], "my-snapshot");
        assert_eq!(parsed["compression_algorithm"], "gzip");
        assert_eq!(parsed["expires_at"], "2025-12-31T23:59:59Z");
        assert_eq!(parsed["instance_only"], true);
        assert_eq!(parsed["optimized_storage"], false);
    }

    #[test]
    fn test_create_snapshot_request_serialization_with_skipped_fields() {
        let request = CreateSnapshotRequest {
            name: "simple-snapshot".to_string(),
            compression_algorithm: None,
            expires_at: None,
            instance_only: None,
            optimized_storage: None,
        };

        let json = serde_json::to_string(&request)
            .expect("Could not serialize CreateSnapshotRequest with None values");

        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("Could not parse serialized JSON");

        // Only name should be present, other fields should be skipped
        assert_eq!(parsed["name"], "simple-snapshot");
        assert!(parsed.get("compression_algorithm").is_none());
        assert!(parsed.get("expires_at").is_none());
        assert!(parsed.get("instance_only").is_none());
        assert!(parsed.get("optimized_storage").is_none());
    }

    #[test]
    fn test_create_snapshot_response_deserialization() {
        let json = r#"{
            "id": "operation-id-123",
            "status": "Running",
            "status_code": 103
        }"#;

        let response: CreateSnapshotResponse =
            serde_json::from_str(json).expect("Could not parse CreateSnapshotResponse JSON");

        assert_eq!(response.id, "operation-id-123");
        assert_eq!(response.status, "Running");
        assert_eq!(response.status_code, 103);
    }

    #[test]
    fn test_restore_status_default() {
        let status = RestoreStatus::default();
        assert!(matches!(status, RestoreStatus::Idle));
        assert!(!status.is_in_progress());
        assert!(!status.is_failed());
        assert!(!status.is_completed());
        assert!(status.snapshot_name().is_none());
    }

    #[test]
    fn test_restore_status_in_progress() {
        let status = RestoreStatus::InProgress {
            snapshot_name: "test-snapshot".to_string(),
        };

        assert!(status.is_in_progress());
        assert!(!status.is_failed());
        assert!(!status.is_completed());
        assert_eq!(status.snapshot_name(), Some("test-snapshot"));
    }

    #[test]
    fn test_restore_status_completed() {
        let status = RestoreStatus::Completed {
            snapshot_name: "completed-snapshot".to_string(),
            completed_at: 1_234_567_890,
        };

        assert!(!status.is_in_progress());
        assert!(!status.is_failed());
        assert!(status.is_completed());
        assert_eq!(status.snapshot_name(), Some("completed-snapshot"));
    }

    #[test]
    fn test_restore_status_failed() {
        let status = RestoreStatus::Failed {
            snapshot_name: "failed-snapshot".to_string(),
            error: "Network timeout".to_string(),
        };

        assert!(!status.is_in_progress());
        assert!(status.is_failed());
        assert!(!status.is_completed());
        assert_eq!(status.snapshot_name(), Some("failed-snapshot"));
    }

    #[test]
    fn test_restore_status_serialization() {
        let statuses = [
            RestoreStatus::Idle,
            RestoreStatus::InProgress {
                snapshot_name: "test".to_string(),
            },
            RestoreStatus::Completed {
                snapshot_name: "done".to_string(),
                completed_at: 1_234_567_890,
            },
            RestoreStatus::Failed {
                snapshot_name: "error".to_string(),
                error: "Failed to restore".to_string(),
            },
        ];

        for status in statuses {
            let json = serde_json::to_string(&status).expect("Could not serialize RestoreStatus");
            let parsed: RestoreStatus =
                serde_json::from_str(&json).expect("Could not deserialize RestoreStatus");

            // Verify the status round-trips correctly
            match (&status, &parsed) {
                (RestoreStatus::Idle, RestoreStatus::Idle) => {}
                (
                    RestoreStatus::InProgress { snapshot_name: s1 },
                    RestoreStatus::InProgress { snapshot_name: s2 },
                ) => assert_eq!(s1, s2),
                (
                    RestoreStatus::Completed {
                        snapshot_name: s1,
                        completed_at: c1,
                    },
                    RestoreStatus::Completed {
                        snapshot_name: s2,
                        completed_at: c2,
                    },
                ) => {
                    assert_eq!(s1, s2);
                    assert_eq!(c1, c2);
                }
                (
                    RestoreStatus::Failed {
                        snapshot_name: s1,
                        error: e1,
                    },
                    RestoreStatus::Failed {
                        snapshot_name: s2,
                        error: e2,
                    },
                ) => {
                    assert_eq!(s1, s2);
                    assert_eq!(e1, e2);
                }
                _ => panic!("RestoreStatus variants don't match after serialization"),
            }
        }
    }

    #[test]
    fn test_real_incus_snapshot_data() {
        // Test with real data collected from incus instances
        let json_empty_list = "[]";
        let snapshots: Vec<InstanceSnapshot> =
            serde_json::from_str(json_empty_list).expect("Could not parse empty snapshot list");
        assert_eq!(snapshots.len(), 0);

        // Test with actual collected data from a-mariadb (simplified)
        let json_mariadb_snapshots = r#"[
            {
                "architecture": "x86_64",
                "config": {},
                "created_at": "2025-09-04T07:44:46.71966266Z",
                "devices": {},
                "ephemeral": false,
                "expires_at": "0001-01-01T00:00:00Z",
                "last_used_at": "0001-01-01T00:00:00Z",
                "name": "a-mariadb",
                "profiles": ["default"],
                "size": -1,
                "stateful": false
            }
        ]"#;

        let snapshots: Vec<InstanceSnapshot> = serde_json::from_str(json_mariadb_snapshots)
            .expect("Could not parse real mariadb snapshot data");

        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].name, "a-mariadb");
        assert_eq!(snapshots[0].created_at, "2025-09-04T07:44:46.71966266Z");
        assert_eq!(
            snapshots[0].expires_at,
            Some("0001-01-01T00:00:00Z".to_string())
        );
        assert_eq!(snapshots[0].size, -1);
    }

    #[allow(clippy::too_many_lines)]
    #[test]
    fn test_comprehensive_real_incus_data() {
        // Test parsing all actual instances found in the real system
        let test_cases = [
            // a-mariadb snapshots
            (
                r#"[
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-04T07:44:46.71966266Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "a-mariadb",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                },
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-04T08:17:29.741155793Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "2025-09-04081729732318013UTC",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                },
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-16T06:42:09.10269869Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "2025-09-16064209092481571UTC",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                }
            ]"#,
                3,
                "a-mariadb",
            ),
            // a-php83-nginx snapshots
            (
                r#"[
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-04T07:51:48.703705256Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "a-php83-nginx",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                },
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-16T06:42:09.093111352Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "2025-09-16064209073067915UTC",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                }
            ]"#,
                2,
                "a-php83-nginx",
            ),
            // b-mariadb snapshots (empty)
            ("[]", 0, ""),
            // b-php83-nginx snapshots
            (
                r#"[
                {
                    "architecture": "x86_64",
                    "config": {},
                    "created_at": "2025-09-16T06:49:19.241387233Z",
                    "devices": {},
                    "ephemeral": false,
                    "expires_at": "0001-01-01T00:00:00Z",
                    "last_used_at": "0001-01-01T00:00:00Z",
                    "name": "2025-09-16064919230639555UTC",
                    "profiles": ["default"],
                    "size": -1,
                    "stateful": false
                }
            ]"#,
                1,
                "2025-09-16064919230639555UTC",
            ),
        ];

        for (json, expected_count, expected_first_name) in test_cases {
            let snapshots: Vec<InstanceSnapshot> =
                serde_json::from_str(json).expect("Could not parse snapshot data");

            assert_eq!(snapshots.len(), expected_count);
            if expected_count > 0 {
                assert_eq!(snapshots[0].name, expected_first_name);
                // Verify all snapshots have required fields
                for snapshot in &snapshots {
                    assert!(!snapshot.name.is_empty());
                    assert!(!snapshot.created_at.is_empty());
                    // Size is -1 for all real snapshots in our dataset
                    assert_eq!(snapshot.size, -1);
                    // All real snapshots in our dataset have this expires_at value
                    assert_eq!(
                        snapshot.expires_at,
                        Some("0001-01-01T00:00:00Z".to_string())
                    );
                }
            }
        }
    }
}
