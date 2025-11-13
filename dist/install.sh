#!/bin/sh
# Installer for vestacp-lite
# Copyright (c) 2025 Outroll Ltd. All rights reserved.
# https://github.com/outroll/vestacp-lite

set -eu

# Configuration
BINARY_NAME="vestacp-lite"
INSTALL_DIR="/usr/local/bin"
RELEASE_URL="${VESTACP_RELEASE_URL:-http://localhost:3000/releases/latest}"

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
        fedora)
            echo "sudo dnf install -y $pkg"
            ;;
        rhel|centos|rocky|almalinux)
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

# Detect architecture
detect_arch() {
    case "$(uname -m)" in
        x86_64|amd64) echo "x86_64" ;;
        aarch64|arm64) echo "aarch64" ;;
        armv7l) echo "armv7" ;;
        *) print_error "Unsupported architecture: $(uname -m)"; exit 1 ;;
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

# Main installation
main() {
    print_info "Starting vestacp-lite installer..."

    # Check tar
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
        print_info "vestacp-lite requires Incus to manage containers"
        print_info "Visit: https://linuxcontainers.org/incus/docs/main/installing/"
        exit 1
    fi

    ARCH=$(detect_arch)
    print_info "Architecture: $ARCH"

    print_info "Release URL: $RELEASE_URL"

    # Ask user what they want to do
    printf "\nWhat would you like to do?\n"
    printf "  1) Install to %s (default)\n" "$INSTALL_DIR"
    printf "  2) Download only\n"
    printf "Enter choice [1-2]: "
    read -r choice

    case "$choice" in
        2)
            MODE="download"
            DOWNLOAD_DIR="${VESTACP_DOWNLOAD_DIR:-$(pwd)/vestacp-lite}"

            # Check if directory already exists
            if [ -e "$DOWNLOAD_DIR" ]; then
                print_error "Directory already exists: $DOWNLOAD_DIR"
                print_info "Please remove it or set VESTACP_DOWNLOAD_DIR to a different location"
                exit 1
            fi

            print_info "Download mode selected"
            print_info "Output directory: $DOWNLOAD_DIR"
            ;;
        1|"")
            MODE="install"
            print_info "Install mode selected"
            ;;
        *)
            print_error "Invalid choice"
            exit 1
            ;;
    esac

    # Fetch release info
    print_info "Fetching release information..."
    RELEASE_JSON=$(download "$RELEASE_URL") || {
        print_error "Failed to fetch release from $RELEASE_URL"
        exit 1
    }

    VERSION=$(echo "$RELEASE_JSON" | json_get "version")
    DOWNLOAD_URL=$(echo "$RELEASE_JSON" | json_get "download_url")

    if [ -z "$VERSION" ] || [ -z "$DOWNLOAD_URL" ]; then
        print_error "Failed to parse release information"
        exit 1
    fi

    print_info "Version: $VERSION"

    if [ "$MODE" = "download" ]; then
        # Download mode - use persistent directory
        WORK_DIR="$DOWNLOAD_DIR"
        mkdir -p "$WORK_DIR" || {
            print_error "Failed to create directory: $WORK_DIR"
            exit 1
        }
    else
        # Install mode - use temporary directory
        WORK_DIR=$(mktemp -d)
    fi

    # Download and extract
    print_info "Downloading binary..."

    # Extract filename from download URL
    ARCHIVE_FILENAME=$(basename "$DOWNLOAD_URL")
    ARCHIVE_PATH="$WORK_DIR/$ARCHIVE_FILENAME"

    if ! download "$DOWNLOAD_URL" "$ARCHIVE_PATH"; then
        print_error "Failed to download from $DOWNLOAD_URL"
        [ "$MODE" = "install" ] && rm -rf "$WORK_DIR"
        exit 1
    fi

    print_info "Extracting..."
    if ! tar -xzf "$ARCHIVE_PATH" -C "$WORK_DIR" 2>/dev/null; then
        print_error "Failed to extract archive"
        [ "$MODE" = "install" ] && rm -rf "$WORK_DIR"
        exit 1
    fi

    # Find binary
    BINARY_PATH=$(find "$WORK_DIR" -type f -name "$BINARY_NAME" -o -name "${BINARY_NAME}-*" | head -n 1)
    if [ -z "$BINARY_PATH" ]; then
        print_error "Binary not found in archive"
        [ "$MODE" = "install" ] && rm -rf "$WORK_DIR"
        exit 1
    fi

    if [ "$MODE" = "download" ]; then
        # Download only mode - keep everything in place
        chmod +x "$BINARY_PATH"
        print_info "Download complete!"
        print_info "Directory: $WORK_DIR"
        print_info "Binary: $BINARY_PATH"
    else
        # Install mode
        SUDO=""
        if [ ! -w "$INSTALL_DIR" ]; then
            if command_exists sudo; then
                SUDO="sudo"
                print_warn "Requires sudo for installation"
            else
                print_error "$INSTALL_DIR not writable and sudo unavailable"
                rm -rf "$WORK_DIR"
                exit 1
            fi
        fi

        print_info "Installing to $INSTALL_DIR/$BINARY_NAME..."
        $SUDO mv "$BINARY_PATH" "$INSTALL_DIR/$BINARY_NAME"
        $SUDO chmod +x "$INSTALL_DIR/$BINARY_NAME"
        rm -rf "$WORK_DIR"

        print_info "Installation complete!"

        # Verify
        if command_exists "$BINARY_NAME"; then
            print_info "Run '$BINARY_NAME' to start"
        else
            print_warn "$BINARY_NAME not in PATH"
            print_info "Run directly: $INSTALL_DIR/$BINARY_NAME"
        fi
    fi
}

main
