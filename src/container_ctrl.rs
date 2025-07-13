use std::process::Command;

use crate::models::ContainerConfig;

#[allow(dead_code)]
pub fn create_container(cfg: &ContainerConfig, backend: &str) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
            .expect("Failed to execute incus")
    } else {
        Command::new("lxc")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
            .expect("Failed to execute lxc")
    };
    println!("{}", String::from_utf8_lossy(&output.stdout));
}

#[allow(dead_code)]
pub fn list_containers(backend: &str) {
    let output = if backend == "incus" {
        Command::new("incus")
            .arg("list")
            .output()
            .expect("Failed to execute incus")
    } else {
        Command::new("lxc")
            .arg("list")
            .output()
            .expect("Failed to execute lxc")
    };
    println!("{}", String::from_utf8_lossy(&output.stdout));
}

// Returns (output, error)
pub fn create_container_with_output(cfg: &ContainerConfig, backend: &str) -> (String, String) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
    } else {
        Command::new("lxc")
            .args(["launch", &cfg.image, &cfg.name])
            .output()
    };
    match output {
        Ok(output) => (
            String::from_utf8_lossy(&output.stdout).to_string(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        ),
        Err(e) => (String::new(), format!("Failed to execute {backend}: {e}")),
    }
}

pub fn restart_container(container_name: &str, backend: &str) -> (bool, String) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["restart", container_name])
            .output()
    } else {
        Command::new("lxc")
            .args(["restart", container_name])
            .output()
    };
    match output {
        Ok(output) => {
            let success = output.status.success();
            let msg = if success {
                format!("Container '{container_name}' restarted successfully.")
            } else {
                format!(
                    "Failed to restart container '{}':\n{}",
                    container_name,
                    String::from_utf8_lossy(&output.stderr)
                )
            };
            (success, msg)
        }
        Err(e) => (false, format!("Failed to execute {backend}: {e}")),
    }
}

pub fn stop_container(container_name: &str, backend: &str) -> (bool, String) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["stop", container_name])
            .output()
    } else {
        Command::new("lxc").args(["stop", container_name]).output()
    };
    match output {
        Ok(output) => {
            let success = output.status.success();
            let msg = if success {
                format!("Container '{container_name}' stopped successfully.")
            } else {
                format!(
                    "Failed to stop container '{container_name}':\n{}",
                    String::from_utf8_lossy(&output.stderr)
                )
            };
            (success, msg)
        }
        Err(e) => (false, format!("Failed to execute {backend}: {e}")),
    }
}

pub fn start_container(container_name: &str, backend: &str) -> (bool, String) {
    let output = if backend == "incus" {
        Command::new("incus")
            .args(["start", container_name])
            .output()
    } else {
        Command::new("lxc").args(["start", container_name]).output()
    };
    match output {
        Ok(output) => {
            let success = output.status.success();
            let msg = if success {
                format!("Container '{container_name}' started successfully.")
            } else {
                format!(
                    "Failed to start container '{}':\n{}",
                    container_name,
                    String::from_utf8_lossy(&output.stderr)
                )
            };
            (success, msg)
        }
        Err(e) => (false, format!("Failed to execute {backend}: {e}")),
    }
}

pub fn exec_bash_in_container(container_name: &str, backend: &str) -> String {
    let output = if backend == "incus" {
        Command::new("incus")
            .args([
                "exec",
                container_name,
                "--",
                "/bin/sh",
                "-c",
                "echo 'Connected to container. Type exit to return.' && exec /bin/sh",
            ])
            .output()
    } else {
        Command::new("lxc")
            .args([
                "exec",
                container_name,
                "--",
                "/bin/sh",
                "-c",
                "echo 'Connected to container. Type exit to return.' && exec /bin/sh",
            ])
            .output()
    };
    match output {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.trim().is_empty() {
                stdout.to_string()
            } else {
                format!("{stdout}\nError: {stderr}")
            }
        }
        Err(e) => format!("Failed to execute {backend}: {e}"),
    }
}
