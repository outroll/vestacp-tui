# vestacp-tui

A modern terminal user interface (TUI) for managing Incus containers. Built with Rust for speed and minimal system dependencies, vestacp-tui provides an intuitive interface for container lifecycle management, project organization, and configuration.


![vestacp-tui in usage](https://github.com/user-attachments/assets/7e52e23c-bb94-4715-bf17-3b5f1ac8d61e)


## Features

- **Interactive TUI**: Navigate projects and containers with an intuitive split-pane interface
- **Project Organization**: Group and manage containers by project
- **Container Management**: Create, start, stop, and configure Incus containers
- **YAML Configuration**: Pass custom YAML configs for advanced container setup
- **Minimal Dependencies**: Requires only Rust and Incus runtime
- **Fast & Lightweight**: Built in Rust with performance in mind

## Quick Start

### Prerequisites

**Runtime requirements** (minimal by design):
- [Incus](https://linuxcontainers.org/incus/) runtime
- Linux system with terminal

**Development requirements**:
- Rust (stable) - managed via `rust-toolchain.toml`
- Incus runtime for testing
- Optional: Nix with flakes (for reproducible dev environment)

### Installation

**Quick install** (downloads vestacp-tui and belljard):
```bash
curl -fsSL https://raw.githubusercontent.com/outroll/vestacp-tui/main/dist/install.sh | sh
```

**From source**:
```bash
git clone https://github.com/outroll/vestacp-tui.git
cd vestacp-tui
cargo build --release
```

### Running

```bash
./target/release/vestacp-tui
```

**Navigation**:
- Arrow keys: Navigate interface
- `q`: Quit application
- See in-app help for additional keybindings

All container and project management is performed via the interactive UI. There are no command-line parameters.

## Contributing

We welcome contributions! Whether you're fixing bugs, adding features, improving documentation, or enhancing the UI/UX, your help is appreciated.

**Before contributing**:
1. Read [CONTRIBUTING.md](CONTRIBUTING.md) for workflow and standards
2. Open an issue to discuss your proposed changes
3. Wait for maintainer feedback before starting implementation

**Key requirements**:
- Run `cargo fmt` and `cargo clippy --all-targets` before submitting
- Follow our code quality standards (no `.unwrap()`, comprehensive docs)
- Add tests for new functionality
- Follow Conventional Commits for messages

See [CONTRIBUTING.md](CONTRIBUTING.md) for complete guidelines.

## Architecture

vestacp-tui is structured as a TUI application built on:
- **ratatui**: Terminal UI framework
- **tokio**: Async runtime for non-blocking operations
- **reqwest**: HTTP client for Incus REST API communication
- **serde**: Configuration and state serialization

The application maintains a clean separation between UI components, business logic, and Incus API integration.

## Development

### Standard Setup
```bash
# rust-toolchain.toml configures the correct Rust version automatically
cargo build
cargo test
cargo run
```

### With Nix (optional)
```bash
nix develop  # Enter devshell with pinned dependencies
cargo build
```

### Code Quality
```bash
cargo fmt                        # Format code (mandatory)
cargo clippy --all-targets       # Lint (mandatory)
cargo clippy --fix --all-targets # Auto-fix lints
cargo test                       # Run tests
```

## License

**Business Source License 1.1 (BSL-1.1)**

This project uses the Business Source License 1.1. See [LICENSE](LICENSE) for full terms.

In summary: The source code is available for review, modification, and non-production use. Production use requires a commercial license or is permitted after the Change Date specified in the license.

## Support

- **Issues**: [GitHub Issues](https://github.com/outroll/vestacp-tui/issues)
- **Discussions**: [GitHub Discussions](https://github.com/outroll/vestacp-tui/discussions) (if enabled)
- **Documentation**: See [CONTRIBUTING.md](CONTRIBUTING.md) and inline code documentation
