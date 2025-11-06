# Contributing to vestacp-lite

Thank you for your interest in contributing to vestacp-lite! This guide will help you get started with contributing to our terminal-based Incus container management tool.

## Table of Contents
- [Getting Started](#getting-started)
- [Development Setup](#development-setup)
- [Contribution Workflow](#contribution-workflow)
- [Code Standards](#code-standards)
- [Testing](#testing)
- [Submitting Changes](#submitting-changes)
- [Communication](#communication)

## Getting Started

We welcome contributions of all kinds:
- **Bug fixes**: Find and fix issues, improve stability
- **New features**: Add functionality, expand capabilities
- **Documentation**: Improve guides, examples, code comments
- **UI/UX improvements**: Enhance the terminal interface and usability

Before writing code, please familiarize yourself with our [issue-first workflow](#contribution-workflow).

## Development Setup

### System Requirements

vestacp-lite is designed with minimal system dependencies:

- **Required**:
  - Rust (stable toolchain, managed via `rust-toolchain.toml`)
  - [Incus](https://linuxcontainers.org/incus/) runtime for testing with real containers

- **Optional**:
  - Nix with flakes enabled (for reproducible dev environment)

### Setup Steps

1. **Clone the repository**:
   ```bash
   git clone https://github.com/outroll/vestacp-lite.git
   cd vestacp-lite
   ```

2. **Choose your setup method**:

   **Option A: Standard Rust (recommended for most contributors)**
   ```bash
   # rust-toolchain.toml will automatically configure the correct Rust version
   cargo build
   ```

   **Option B: Nix flake devshell (for dependency syncing)**
   ```bash
   nix develop
   cargo build
   ```

3. **Verify your setup**:
   ```bash
   cargo clippy --all-targets
   cargo test
   cargo run
   ```

4. **Ensure Incus is running**:
   ```bash
   incus list
   ```

## Contribution Workflow

To avoid duplicate work, we follow an **issue-first approach** to ensure alignment before implementation work begins.

### Before You Start Coding

1. **Search existing issues**: Check if your bug/feature is already reported
2. **Open an issue**: If not found, create a new issue describing:
   - For bugs: Steps to reproduce, expected vs actual behavior
   - For features: Use case, proposed approach, potential alternatives
3. **Wait for discussion**: Maintainers will review and provide feedback
4. **Get approval**: Once aligned on approach, you're ready to code!

### Why Issue-First?

This prevents wasted effort on:
- Features that don't align with project goals
- Duplicate work
- Approaches that won't be accepted

## Code Standards

### Mandatory Checks

Before submitting any code, you **MUST** run:

```bash
cargo fmt          # Format code (non-negotiable)
cargo clippy --all-targets  # Lint with pedantic rules
```

Better yet, use clippy's auto-fix when available:
```bash
cargo clippy --fix --all-targets
```

### Code Style

We maintain high code quality standards. Key requirements:

#### Error Handling
- **Never use `.unwrap()` or `.expect()`** in production code
- Only allowed in: tests, examples, or documented panic scenarios
- Prefer `?`, `match`, or combinators (`ok_or`, `unwrap_or_else`)
- Use `thiserror` for error types

#### Documentation
- Add rustdoc to all public items and non-trivial private items
- Include examples for non-obvious behavior
- Document panics, errors, and safety invariants

#### Naming & Organization
- Use descriptive variable names (avoid single letters except in closures/iterators)
- Organize imports: std → external crates → workspace → local modules
- Write focused, single-purpose functions

#### Best Practices
- Avoid boolean parameters; use enums for clarity
- Minimize `clone()` usage when reasonable; prefer references or `Cow`
- Use iterators over manual loops when maintainable
- Run tests before submitting

### Linting Configuration

The project enforces strict lints via `Cargo.toml`:
- `clippy::pedantic` = warn
- `clippy::perf` = deny
- `missing_docs` = warn
- `unreachable_pub` = warn

Your code must pass these checks.

## Testing

### Running Tests
```bash
cargo test                    # Run all tests
cargo test --test integration # Integration tests only
cargo test unit_test_name     # Specific test
```

### Writing Tests
- Add tests for new functionality and bug fixes
- Prefer unit tests close to the code
- Use integration tests for end-to-end workflows
- Mock Incus API calls when appropriate (see existing tests)

### Manual Testing
Since this is a TUI application that integrates with LXC/Incus, manual testing is important:
1. Run `cargo run` and test your changes interactively
2. Test with real Incus containers when relevant
3. Verify UI behavior across different terminal sizes
4. Consider including screenshots/recordings in PRs for UI changes

## Submitting Changes

### Branch Naming
Use descriptive names with type prefix:
- `feat/add-container-logs`
- `fix/crash-on-empty-list`
- `docs/update-installation`

### Commit Messages
Follow [Conventional Commits](https://www.conventionalcommits.org/):

```
type(scope): description

- Detailed explanation if needed
- Reference issues with #123
```

**Types**: feat, fix, refactor, test, docs, chore, perf, style

**Example**:
```
feat(ui): add pagination to container list

- Implement page navigation with n/p keys
- Display page indicator in footer
- Closes #42
```

Keep first line under 72 characters, and imperative.

### Pull Request Process

1. **Ensure issue exists**: Reference it in PR description
2. **Use PR template**: Fill out all sections
3. **Pass CI checks**: All tests and lints must pass
4. **Request review**: Tag maintainers if needed
5. **Address feedback**: Make requested changes promptly
6. **Keep updated**: Rebase on main if needed

See our [PR template](.github/PULL_REQUEST_TEMPLATE.md) for details.

## Communication

- **Issues**: Primary discussion channel for bugs and features
- **Pull Requests**: Technical review and code discussion
- **GitHub Discussions**: General questions, ideas, support (if enabled)

Please be respectful and constructive. We're building this together!

## License

By contributing, you agree that your contributions will be licensed under the Business Source License 1.1 (BSL-1.1). See [LICENSE](LICENSE) for details.

## Questions?

If anything is unclear, please open an issue asking for clarification. We're happy to help new contributors!
