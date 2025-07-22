use std::{collections::HashMap, process::Command};

use serde::Deserialize;
use tracing::info;

use crate::models::IncusInvocationError;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ContainerStatus {
    pub cpu: Cpu,
    pub disk: HashMap<String, Disk>,
    pub memory: Memory,
    pub network: HashMap<String, Iface>,
    pub pid: u64,
    pub processes: u64,
    pub started_at: String,
    pub status: String,
    pub status_code: u64,
}

impl ContainerStatus {
    #[tracing::instrument]
    pub fn get(
        instance_name: impl std::fmt::Display + std::fmt::Debug,
    ) -> Result<Self, IncusInvocationError> {
        let mut command = Command::new("incus");
        command
            .arg("query")
            .arg(format!("/1.0/instances/{instance_name}/state"));
        info!(?command);

        let output = command.output()?;
        info!(?output);

        if !output.status.success() {
            let error_message = String::from_utf8_lossy(if !output.stderr.is_empty() {
                &output.stderr
            } else {
                &output.stdout
            })
            .to_string();
            return Err(IncusInvocationError::IncusError(error_message));
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Cpu {
    pub allocated_time: u64,
    pub usage: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Disk {
    pub total: u64,
    pub usage: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Memory {
    pub swap_usage: u64,
    pub swap_usage_peak: u64,
    pub total: u64,
    pub usage: u64,
    pub usage_peak: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Iface {
    pub addresses: Vec<Address>,
    pub counters: Counters,
    pub host_name: String,
    pub hwaddr: String,
    pub mtu: u64,
    pub state: String,
    #[serde(rename = "type")]
    pub type_field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Address {
    pub address: String,
    pub family: String,
    pub netmask: String,
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Counters {
    pub bytes_received: u64,
    pub bytes_sent: u64,
    pub errors_received: u64,
    pub errors_sent: u64,
    pub packets_dropped_inbound: u64,
    pub packets_dropped_outbound: u64,
    pub packets_received: u64,
    pub packets_sent: u64,
}

#[cfg(test)]
mod tests {
    #[test]
    fn can_parse() {
        let json = r##"{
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
		}"##;
        serde_json::from_str::<super::ContainerStatus>(json)
            .expect("Could not parse a sampled json output");
    }
}
