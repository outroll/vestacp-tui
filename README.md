# vestacp-lite

A terminal-based tool to manage LXC/Incus containers with a modern TUI (Terminal User Interface).

## Features
- Create, list, and manage containers using Incus or LXC
- Pass YAML configuration for container creation
- Organize containers by project
- Interactive terminal UI: projects on the left, containers/details on the right

## Requirements
- Rust (for building)
- `incus` and/or `lxc` installed and available in your PATH

## Installation
Clone the repository and build with Cargo:

```sh
git clone <repo-url>
cd vestacp-lite
cargo build --release
```

## Usage

### Terminal UI
Just run:
```sh
./target/release/vestacp-lite
```
- Use the left column to view projects
- Use the right column to view project details, containers, and deployments
- Navigate with arrow keys
- Press `q` to quit

All container and project management is performed via the interactive UI. There are no command-line parameters.



## License
Business Source License 1.1 (BSL-1.1). See the [LICENSE](LICENSE) file for details.
