#!/bin/sh
# Installer for vestacp-tui and belljard
# Copyright (c) 2025 Outroll Ltd. All rights reserved.
# https://github.com/outroll/vestacp-tui

set -eu

# Configuration - vestacp-tui
VESTACP_BINARY_NAME="vestacp-tui"
VESTACP_INSTALL_DIR="/usr/local/bin"
VESTACP_GITHUB_REPO="outroll/vestacp-tui"
VESTACP_RELEASE_URL="${VESTACP_RELEASE_URL:-https://api.github.com/repos/$VESTACP_GITHUB_REPO/releases/latest}"

# Configuration - belljard
BELLJAR_BINARY_NAME="belljard"
BELLJAR_INSTALL_DIR="./belljar"
BELLJAR_RELEASE_URL="${BELLJAR_RELEASE_URL:-https://get.vestacp.com/belljar/belljard.json}"
BELLJAR_DOWNLOAD_BASE_URL="${BELLJAR_DOWNLOAD_BASE_URL:-https://get.vestacp.com/belljar/linux}"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

print_info() { printf "${GREEN}[INFO]${NC} %s\n" "$1"; }
print_warn() { printf "${YELLOW}[WARN]${NC} %s\n" "$1"; }
print_error() { printf "${RED}[ERROR]${NC} %s\n" "$1"; }

command_exists() { command -v "$1" >/dev/null 2>&1; }

# Detect OS
detect_os() {
    if [ -f /etc/os-release ]; then
        . /etc/os-release
        echo "$ID"
    elif [ -f /etc/redhat-release ]; then
        echo "rhel"
    elif [ -f /etc/arch-release ]; then
        echo "arch"
    else
        echo "unknown"
    fi
}

# Get install command for a package based on OS
get_install_cmd() {
    pkg="$1"
    os="$2"

    case "$os" in
        ubuntu|debian|pop|linuxmint)
            echo "sudo apt-get update && sudo apt-get install -y $pkg"
            ;;
        rocky|fedora)
            echo "sudo dnf install -y $pkg"
            ;;
        rhel|centos|almalinux)
            echo "sudo dnf install -y $pkg"
            ;;
        arch|manjaro)
            echo "sudo pacman -Sy --noconfirm $pkg"
            ;;
        alpine)
            echo "sudo apk add $pkg"
            ;;
        opensuse*|sles)
            echo "sudo zypper install -y $pkg"
            ;;
        *)
            echo ""
            ;;
    esac
}

# Detect architecture (returns canonical name)
detect_arch() {
    case "$(uname -m)" in
        x86_64|amd64) echo "x86_64" ;;
        aarch64|arm64) echo "aarch64" ;;
        *) print_error "Unsupported architecture: $(uname -m)"; exit 1 ;;
    esac
}

# Map architecture to belljar URL path
arch_to_belljar() {
    case "$1" in
        x86_64) echo "amd64" ;;
        aarch64) echo "arm64" ;;
        *) print_error "Unsupported architecture for belljar: $1. Belljar supports x86_64 and aarch64"; exit 1 ;;
    esac
}

# Download helper - output to file if specified, otherwise to stdout
download() {
    url="$1"
    output="${2:-}"

    if command_exists curl; then
        if [ -n "$output" ]; then
            curl -fsSL "$url" -o "$output" || return 1
        else
            curl -fsSL "$url" || return 1
        fi
    elif command_exists wget; then
        if [ -n "$output" ]; then
            wget -q "$url" -O "$output" || return 1
        else
            wget -qO- "$url" || return 1
        fi
    else
        print_error "curl or wget required"
        os=$(detect_os)
        cmd=$(get_install_cmd "curl" "$os")
        if [ -n "$cmd" ]; then
            print_info "Install with: $cmd"
        fi
        exit 1
    fi
}

# Parse JSON without jq (simple extraction)
json_get() {
    grep -o "\"$1\"[[:space:]]*:[[:space:]]*\"[^\"]*\"" | sed 's/.*"\([^"]*\)".*/\1/' | head -n 1
}

# Map architecture to vestacp-tui asset name pattern
arch_to_vestacp() {
    case "$1" in
        x86_64) echo "x86_64-unknown-linux-musl" ;;
        aarch64) echo "aarch64-unknown-linux-musl" ;;
        *) print_error "Unsupported architecture for vestacp-tui: $1"; return 1 ;;
    esac
}

# Download vestacp-tui to work_dir
# Sets: VESTACP_BINARY_PATH, VESTACP_ARCHIVE_PATH
# Args: work_dir, arch
download_vestacp() {
    work_dir="$1"
    arch="$2"

    print_info "Fetching vestacp-tui release information from GitHub..."
    RELEASE_JSON=$(download "$VESTACP_RELEASE_URL") || {
        print_error "Failed to fetch vestacp-tui release from $VESTACP_RELEASE_URL"
        return 1
    }

    VERSION=$(echo "$RELEASE_JSON" | json_get "tag_name")
    if [ -z "$VERSION" ]; then
        print_error "Failed to parse vestacp-tui version from release"
        return 1
    fi

    # Find download URL for this architecture
    ARCH_PATTERN=$(arch_to_vestacp "$arch") || return 1
    DOWNLOAD_URL=$(echo "$RELEASE_JSON" | grep -o "\"browser_download_url\"[[:space:]]*:[[:space:]]*\"[^\"]*${ARCH_PATTERN}[^\"]*\"" | sed 's/.*"\(http[^"]*\)".*/\1/' | head -n 1)

    if [ -z "$DOWNLOAD_URL" ]; then
        print_error "No vestacp-tui release found for architecture: $arch ($ARCH_PATTERN)"
        return 1
    fi

    print_info "vestacp-tui version: $VERSION"
    print_info "Downloading vestacp-tui..."

    ARCHIVE_FILENAME=$(basename "$DOWNLOAD_URL")
    VESTACP_ARCHIVE_PATH="$work_dir/$ARCHIVE_FILENAME"

    if ! download "$DOWNLOAD_URL" "$VESTACP_ARCHIVE_PATH"; then
        print_error "Failed to download vestacp-tui from $DOWNLOAD_URL"
        return 1
    fi

    print_info "Extracting vestacp-tui..."
    if ! tar -xzf "$VESTACP_ARCHIVE_PATH" -C "$work_dir" 2>/dev/null; then
        print_error "Failed to extract vestacp-tui archive"
        return 1
    fi

    # Find binary and export path
    VESTACP_BINARY_PATH=$(find "$work_dir" -type f -name "$VESTACP_BINARY_NAME" -o -name "${VESTACP_BINARY_NAME}-*" 2>/dev/null | head -n 1)
    if [ -z "$VESTACP_BINARY_PATH" ]; then
        print_error "vestacp-tui binary not found in archive"
        return 1
    fi

    chmod +x "$VESTACP_BINARY_PATH"
    print_info "vestacp-tui downloaded to: $VESTACP_BINARY_PATH"
    return 0
}

# Install vestacp-tui binary to system directory
# Args: binary_path
install_vestacp() {
    binary_path="$1"

    SUDO=""
    if [ ! -w "$VESTACP_INSTALL_DIR" ]; then
        if command_exists sudo; then
            SUDO="sudo"
            print_warn "Requires sudo for vestacp-tui installation"
        else
            print_error "$VESTACP_INSTALL_DIR not writable and sudo unavailable"
            return 1
        fi
    fi

    print_info "Installing vestacp-tui to $VESTACP_INSTALL_DIR/$VESTACP_BINARY_NAME..."
    $SUDO mv "$binary_path" "$VESTACP_INSTALL_DIR/$VESTACP_BINARY_NAME"
    $SUDO chmod +x "$VESTACP_INSTALL_DIR/$VESTACP_BINARY_NAME"

    if command_exists "$VESTACP_BINARY_NAME"; then
        print_info "vestacp-tui installed. Run '$VESTACP_BINARY_NAME' to start"
    else
        print_warn "$VESTACP_BINARY_NAME not in PATH"
        print_info "Run directly: $VESTACP_INSTALL_DIR/$VESTACP_BINARY_NAME"
    fi

    return 0
}

# Download belljard directly to target directory
# Args: target_dir, arch
download_belljar() {
    target_dir="$1"
    arch="$2"

    BELLJAR_ARCH=$(arch_to_belljar "$arch")

    print_info "Fetching belljard release information..."
    BELLJAR_JSON=$(download "$BELLJAR_RELEASE_URL") || {
        print_error "Failed to fetch belljard release from $BELLJAR_RELEASE_URL"
        return 1
    }

    BELLJAR_VERSION=$(echo "$BELLJAR_JSON" | json_get "version")
    if [ -z "$BELLJAR_VERSION" ]; then
        print_warn "Could not determine belljard version, proceeding anyway"
    else
        print_info "belljard version: $BELLJAR_VERSION"
    fi

    BELLJAR_URL="$BELLJAR_DOWNLOAD_BASE_URL/$BELLJAR_ARCH/$BELLJAR_BINARY_NAME"
    print_info "Downloading belljard from: $BELLJAR_URL"

    mkdir -p "$target_dir" || {
        print_error "Failed to create belljar directory: $target_dir"
        return 1
    }

    BELLJAR_PATH="$target_dir/$BELLJAR_BINARY_NAME"

    if ! download "$BELLJAR_URL" "$BELLJAR_PATH"; then
        print_error "Failed to download belljard from $BELLJAR_URL"
        return 1
    fi

    chmod +x "$BELLJAR_PATH"
    print_info "belljard installed to: $BELLJAR_PATH"
    return 0
}

# Start belljard as a daemon
# Args: belljar_path
start_belljar_daemon() {
    belljar_path="$1"

    print_info "Starting belljard daemon..."
    nohup "$belljar_path" > /dev/null 2>&1 &
    BELLJAR_PID=$!

    # Give it a moment to start
    sleep 1

    if kill -0 "$BELLJAR_PID" 2>/dev/null; then
        print_info "belljard started (PID: $BELLJAR_PID)"
        return 0
    else
        print_error "belljard failed to start"
        return 1
    fi
}

# Main installation
main() {
    print_info "Starting vestacp-tui installer..."
    print_info ""
    print_info "This installer will set up:"
    print_info "  - vestacp-tui: TUI for managing Incus containers"
    print_info "  - belljard (optional): Reverse proxy, WAF, and Let's Encrypt daemon"
    print_info "    Learn more: https://belljar.com/"
    print_info ""

    # Check tar (needed for vestacp-tui)
    if ! command_exists tar; then
        print_error "tar is required"
        os=$(detect_os)
        cmd=$(get_install_cmd "tar" "$os")
        if [ -n "$cmd" ]; then
            print_info "Install with: $cmd"
        fi
        exit 1
    fi

    # Check Incus
    if ! command_exists incus; then
        print_warn "Incus is not installed or not configured in \$PATH"
        print_info "vestacp-tui requires Incus to manage containers"
        print_info "Visit: https://linuxcontainers.org/incus/docs/main/installing/"
        exit 1
    fi

    ARCH=$(detect_arch)
    print_info "Architecture: $ARCH"

    # Ask user what they want to do
    printf "\nWhat would you like to do?\n"
    printf "  1) Install to system (default)\n"
    printf "     - vestacp-tui -> %s\n" "$VESTACP_INSTALL_DIR"
    printf "     - belljard    -> %s\n" "$BELLJAR_INSTALL_DIR"
    printf "  2) Download only (to current directory)\n"
    printf "Enter choice [1-2]: "
    read -r choice

    case "$choice" in
        2)
            MODE="download"
            DOWNLOAD_DIR="${VESTACP_DOWNLOAD_DIR:-$(pwd)/vestacp-tui}"

            if [ -e "$DOWNLOAD_DIR" ]; then
                # Check if it's a directory
                if [ ! -d "$DOWNLOAD_DIR" ]; then
                    print_error "Path exists but is not a directory: $DOWNLOAD_DIR"
                    exit 1
                fi
                # Check if directory is empty
                if [ -n "$(ls -A "$DOWNLOAD_DIR" 2>/dev/null)" ]; then
                    print_error "Directory exists and is not empty: $DOWNLOAD_DIR"
                    print_info "Please remove it or set VESTACP_DOWNLOAD_DIR to a different location"
                    exit 1
                fi
                # Check if we have write permissions
                if [ ! -w "$DOWNLOAD_DIR" ]; then
                    print_error "Directory exists but is not writable: $DOWNLOAD_DIR"
                    exit 1
                fi
                print_info "Using existing empty directory: $DOWNLOAD_DIR"
            else
                mkdir -p "$DOWNLOAD_DIR" || {
                    print_error "Failed to create directory: $DOWNLOAD_DIR"
                    exit 1
                }
            fi

            print_info "Download mode selected"
            print_info "Output directory: $DOWNLOAD_DIR"
            WORK_DIR="$DOWNLOAD_DIR"
            ;;
        1|"")
            MODE="install"
            print_info "Install mode selected"
            WORK_DIR=$(mktemp -d)
            ;;
        *)
            print_error "Invalid choice"
            exit 1
            ;;
    esac

    VESTACP_SUCCESS=0
    BELLJAR_SUCCESS=0
    BELLJAR_SKIPPED=0

    # Download and optionally install vestacp-tui
    print_info ""
    print_info "=== vestacp-tui ==="
    if download_vestacp "$WORK_DIR" "$ARCH"; then
        if [ "$MODE" = "install" ]; then
            if install_vestacp "$VESTACP_BINARY_PATH"; then
                VESTACP_SUCCESS=1
            fi
        else
            VESTACP_SUCCESS=1
        fi
    fi

    # Ask about belljard installation
    print_info ""
    printf "Install belljard (reverse proxy + WAF + Let's Encrypt)? [Y/n]: "
    read -r belljar_choice
    case "$belljar_choice" in
        n|N|no|No|NO)
            BELLJAR_SKIPPED=1
            print_info "Skipping belljard installation"
            print_info "You can install it later from: https://belljar.com/"
            ;;
        *)
            print_info ""
            print_info "=== belljard ==="
            if [ "$MODE" = "download" ]; then
                BELLJAR_TARGET="$WORK_DIR/belljar"
            else
                BELLJAR_TARGET="$BELLJAR_INSTALL_DIR"
            fi

            if download_belljar "$BELLJAR_TARGET" "$ARCH"; then
                BELLJAR_SUCCESS=1
                # Start daemon in install mode
                if [ "$MODE" = "install" ]; then
                    start_belljar_daemon "$BELLJAR_TARGET/$BELLJAR_BINARY_NAME" || true
                fi
            fi
            ;;
    esac

    # Cleanup temp directory in install mode
    if [ "$MODE" = "install" ]; then
        rm -rf "$WORK_DIR"
    fi

    # Offer to clean up temporary files in download mode
    if [ "$MODE" = "download" ] && [ "$VESTACP_SUCCESS" = "1" ] && [ -f "$VESTACP_ARCHIVE_PATH" ]; then
        printf "\nClean up temporary files (.tar.gz archive)? [Y/n]: "
        read -r cleanup_choice
        case "$cleanup_choice" in
            n|N|no|No|NO)
                print_info "Keeping archive: $VESTACP_ARCHIVE_PATH"
                ;;
            *)
                rm -f "$VESTACP_ARCHIVE_PATH"
                print_info "Removed: $VESTACP_ARCHIVE_PATH"
                ;;
        esac
    fi

    # Summary
    print_info ""
    if [ "$MODE" = "download" ]; then
        print_info "=== Download Summary ==="
    else
        print_info "=== Installation Summary ==="
    fi

    if [ "$VESTACP_SUCCESS" = "1" ]; then
        print_info "vestacp-tui: SUCCESS"
    else
        print_error "vestacp-tui: FAILED"
    fi

    if [ "$BELLJAR_SKIPPED" = "1" ]; then
        print_info "belljard: SKIPPED"
    elif [ "$BELLJAR_SUCCESS" = "1" ]; then
        print_info "belljard: SUCCESS"
    else
        print_error "belljard: FAILED"
    fi

    # Exit with error only if vestacp failed, or belljar failed (not skipped)
    if [ "$VESTACP_SUCCESS" = "0" ]; then
        exit 1
    fi
    if [ "$BELLJAR_SKIPPED" = "0" ] && [ "$BELLJAR_SUCCESS" = "0" ]; then
        exit 1
    fi

    print_info ""
    if [ "$MODE" = "download" ]; then
        print_info "Download complete!"
    else
        print_info "Installation complete!"
    fi
}

main
