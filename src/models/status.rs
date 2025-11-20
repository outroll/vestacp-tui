use std::collections::HashMap;

use serde::Deserialize;

/// Instance status information retrieved from Incus/LXC.
///
/// This struct represents the current state and resource usage of an instance
/// as reported by the runtime.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct InstanceStatus {
    /// CPU usage information
    pub cpu: Cpu,
    /// Disk usage by mount point
    pub disk: HashMap<String, Disk>,
    /// Memory usage information
    pub memory: Memory,
    /// Network interface information
    pub network: Option<HashMap<String, Iface>>,
    /// Process ID of the instance's init process
    pub pid: u64,
    /// Number of processes running in the instance
    pub processes: u64,
    /// Timestamp when the instance was started
    pub started_at: String,
    /// Current instance status (e.g., "Running", "Stopped")
    pub status: String,
    /// Numeric status code
    pub status_code: u64,
}

/// CPU usage statistics for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Cpu {
    /// Total CPU time allocated to the instance (in nanoseconds)
    pub allocated_time: Option<u64>,
    /// CPU time actually used by the instance (in nanoseconds)
    pub usage: u64,
}

/// Disk usage statistics for a mount point.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Disk {
    /// Total disk space available (in bytes)
    pub total: u64,
    /// Disk space currently used (in bytes)
    pub usage: u64,
}

/// Memory usage statistics for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Memory {
    /// Current swap usage (in bytes)
    pub swap_usage: u64,
    /// Peak swap usage since instance start (in bytes)
    pub swap_usage_peak: u64,
    /// Total memory available to the instance (in bytes)
    pub total: u64,
    /// Current memory usage (in bytes)
    pub usage: u64,
    /// Peak memory usage since instance start (in bytes)
    pub usage_peak: u64,
}

/// Network interface information for an instance.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Iface {
    /// List of IP addresses assigned to this interface
    pub addresses: Vec<NetworkAddress>,
    /// Network traffic counters
    pub counters: NetworkCounters,
    /// Host-side interface name (e.g., "veth6ffa3053")
    pub host_name: String,
    /// MAC address of the interface
    pub hwaddr: String,
    /// Maximum transmission unit (MTU) size
    pub mtu: u64,
    /// Interface state (e.g., "up", "down")
    pub state: String,
    /// Interface type (e.g., "broadcast", "loopback")
    #[serde(rename = "type")]
    pub interface_type: String,
}

/// Network address assignment for an interface.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NetworkAddress {
    /// IP address (IPv4 or IPv6)
    pub address: String,
    /// Address family ("inet" for IPv4, "inet6" for IPv6)
    pub family: String,
    /// Network mask/prefix length
    pub netmask: String,
    /// Address scope ("global", "link", "local")
    pub scope: String,
}

/// Network traffic counters for an interface.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NetworkCounters {
    /// Total bytes received
    pub bytes_received: u64,
    /// Total bytes sent
    pub bytes_sent: u64,
    /// Number of receive errors
    pub errors_received: u64,
    /// Number of send errors
    pub errors_sent: u64,
    /// Packets dropped on incoming traffic
    pub packets_dropped_inbound: u64,
    /// Packets dropped on outgoing traffic
    pub packets_dropped_outbound: u64,
    /// Total packets received
    pub packets_received: u64,
    /// Total packets sent
    pub packets_sent: u64,
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_instance_status_deserialization() {
        let json = r#"{
			"cpu": {
				"allocated_time": 12000000000,
				"usage": 1523549000
			},
			"disk": {},
			"memory": {
				"swap_usage": 1097728,
				"swap_usage_peak": 0,
				"total": 32537828000,
				"usage": 32464896,
				"usage_peak": 0
			},
			"network": {
				"eth0": {
					"addresses": [
						{
							"address": "fd42:b2a1:f01d:eb3d:1266:6aff:fef5:7836",
							"family": "inet6",
							"netmask": "64",
							"scope": "global"
						},
						{
							"address": "fe80::1266:6aff:fef5:7836",
							"family": "inet6",
							"netmask": "64",
							"scope": "link"
						}
					],
					"counters": {
						"bytes_received": 592089,
						"bytes_sent": 76767,
						"errors_received": 0,
						"errors_sent": 0,
						"packets_dropped_inbound": 0,
						"packets_dropped_outbound": 0,
						"packets_received": 1314,
						"packets_sent": 342
					},
					"host_name": "veth6ffa3053",
					"hwaddr": "10:66:6a:f5:78:36",
					"mtu": 1500,
					"state": "up",
					"type": "broadcast"
				},
				"lo": {
					"addresses": [
						{
							"address": "127.0.0.1",
							"family": "inet",
							"netmask": "8",
							"scope": "local"
						},
						{
							"address": "::1",
							"family": "inet6",
							"netmask": "128",
							"scope": "local"
						}
					],
					"counters": {
						"bytes_received": 0,
						"bytes_sent": 0,
						"errors_received": 0,
						"errors_sent": 0,
						"packets_dropped_inbound": 0,
						"packets_dropped_outbound": 0,
						"packets_received": 0,
						"packets_sent": 0
					},
					"host_name": "",
					"hwaddr": "",
					"mtu": 65536,
					"state": "up",
					"type": "loopback"
				}
			},
			"os_info": null,
			"pid": 2312867,
			"processes": 19,
			"started_at": "2025-07-22T00:19:35.492180935-03:00",
			"status": "Running",
			"status_code": 103
		}"#;
        serde_json::from_str::<super::InstanceStatus>(json)
            .expect("Could not parse a sampled json output");
    }
    #[test]
    fn test_stopped_instance_status_deserialization() {
        let json = r#"{
			"cpu": {
				"allocated_time": 0,
				"usage": 0
			},
			"disk": {},
			"memory": {
				"swap_usage": 0,
				"swap_usage_peak": 0,
				"total": 0,
				"usage": 0,
				"usage_peak": 0
			},
			"network": null,
			"os_info": null,
			"pid": 0,
			"processes": 0,
			"started_at": "0001-01-01T00:00:00Z",
			"status": "Stopped",
			"status_code": 102
		}"#;
        serde_json::from_str::<super::InstanceStatus>(json)
            .expect("Could not parse a sampled json output");
    }
}
