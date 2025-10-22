#!/bin/sh
# Installer for vestacp-lite
# Fetches the latest release from GitHub and installs it
# Copyright (c) 2025 Outroll Ltd. All rights reserved.
# https://github.com/outroll/vestacp-lite

set -e

# Constants
REPO="outroll/vestacp-lite"
BINARY_NAME="vestacp-lite"
INSTALL_DIR="/usr/local/bin"
GITHUB_API="https://api.github.com/repos/${REPO}/releases/latest"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Helper functions
print_info() {
    printf "${GREEN}[INFO]${NC} %s\n" "$1"
}

print_warn() {
    printf "${YELLOW}[WARN]${NC} %s\n" "$1"
}

print_error() {
    printf "${RED}[ERROR]${NC} %s\n" "$1"
}

# Detect OS type
detect_os() {
    if [ -f /etc/os-release ]; then
        . /etc/os-release
        OS_TYPE="$ID"
    elif [ -f /etc/redhat-release ]; then
        OS_TYPE="rhel"
    elif [ -f /etc/arch-release ]; then
        OS_TYPE="arch"
    else
        print_warn "Could not detect OS type, assuming generic Linux"
        OS_TYPE="unknown"
    fi
    print_info "Detected OS: $OS_TYPE"
}

# Detect architecture
detect_arch() {
    ARCH=$(uname -m)
    case "$ARCH" in
        x86_64|amd64)
            ARCH="x86_64"
            ;;
        aarch64|arm64)
            ARCH="aarch64"
            ;;
        armv7l)
            ARCH="armv7"
            ;;
        *)
            print_error "Unsupported architecture: $ARCH"
            exit 1
            ;;
    esac
    print_info "Detected architecture: $ARCH"
}

# Check if command exists
command_exists() {
    command -v "$1" >/dev/null 2>&1
}

# Check for required dependencies
check_dependencies() {
    print_info "Checking dependencies..."

    # Check for curl or wget
    if command_exists curl; then
        DOWNLOADER="curl"
    elif command_exists wget; then
        DOWNLOADER="wget"
    else
        print_error "Neither curl nor wget found. Please install one of them."
        exit 1
    fi

    # Check for tar
    if ! command_exists tar; then
        print_error "tar not found. Please install tar."
        exit 1
    fi

    print_info "Using $DOWNLOADER for downloads"
}

# Download file
download_file() {
    url="$1"
    output="$2"

    if [ "$DOWNLOADER" = "curl" ]; then
        curl -fsSL "$url" -o "$output"
    else
        wget -q "$url" -O "$output"
    fi
}

# Fetch latest release info from GitHub
fetch_latest_release() {
    print_info "Fetching latest release information..."

    TEMP_JSON=$(mktemp)
    download_file "$GITHUB_API" "$TEMP_JSON"

    # Extract tag name and download URL (POSIX-compliant parsing)
    # This assumes the release asset naming follows: vestacp-lite-{version}-{arch}-unknown-linux-gnu.tar.gz
    TAG_NAME=$(grep -o '"tag_name"[[:space:]]*:[[:space:]]*"[^"]*"' "$TEMP_JSON" | head -n 1 | sed 's/.*"\([^"]*\)".*/\1/')

    if [ -z "$TAG_NAME" ]; then
        print_error "Could not find latest release tag"
        rm -f "$TEMP_JSON"
        exit 1
    fi

    print_info "Latest version: $TAG_NAME"

    # Construct expected asset name
    ASSET_NAME="${BINARY_NAME}-${TAG_NAME}-${ARCH}-unknown-linux-gnu.tar.gz"

    # Try to find the download URL for the asset
    DOWNLOAD_URL=$(grep -o '"browser_download_url"[[:space:]]*:[[:space:]]*"[^"]*'"$ASSET_NAME"'"' "$TEMP_JSON" | sed 's/.*"\(https[^"]*\)".*/\1/')

    if [ -z "$DOWNLOAD_URL" ]; then
        print_error "Could not find download URL for asset: $ASSET_NAME"
        print_info "Available assets:"
        grep -o '"name"[[:space:]]*:[[:space:]]*"[^"]*\.tar\.gz"' "$TEMP_JSON" | sed 's/.*"\([^"]*\)".*/\1/' || true
        rm -f "$TEMP_JSON"
        exit 1
    fi

    rm -f "$TEMP_JSON"
    print_info "Download URL: $DOWNLOAD_URL"
}

# Download and install binary
install_binary() {
    print_info "Downloading $BINARY_NAME..."

    TEMP_DIR=$(mktemp -d)
    TEMP_ARCHIVE="$TEMP_DIR/$ASSET_NAME"

    download_file "$DOWNLOAD_URL" "$TEMP_ARCHIVE"

    print_info "Extracting archive..."
    tar -xzf "$TEMP_ARCHIVE" -C "$TEMP_DIR"

    # Find the binary in extracted files
    BINARY_PATH=$(find "$TEMP_DIR" -type f -name "$BINARY_NAME" | head -n 1)

    if [ -z "$BINARY_PATH" ]; then
        print_error "Could not find binary in archive"
        rm -rf "$TEMP_DIR"
        exit 1
    fi

    # Check if we need sudo
    if [ -w "$INSTALL_DIR" ]; then
        SUDO=""
    else
        if command_exists sudo; then
            SUDO="sudo"
            print_warn "Installation requires sudo privileges"
        else
            print_error "$INSTALL_DIR is not writable and sudo is not available"
            rm -rf "$TEMP_DIR"
            exit 1
        fi
    fi

    print_info "Installing to $INSTALL_DIR/$BINARY_NAME..."
    $SUDO mv "$BINARY_PATH" "$INSTALL_DIR/$BINARY_NAME"
    $SUDO chmod +x "$INSTALL_DIR/$BINARY_NAME"

    # Cleanup
    rm -rf "$TEMP_DIR"

    print_info "Installation complete!"
}

# Verify installation
verify_installation() {
    if command_exists "$BINARY_NAME"; then
        VERSION=$($BINARY_NAME --version 2>/dev/null || echo "unknown")
        print_info "$BINARY_NAME installed successfully!"
        print_info "Run '$BINARY_NAME' to start the application"
    else
        print_warn "Installation completed but $BINARY_NAME is not in PATH"
        print_info "You may need to add $INSTALL_DIR to your PATH"
        print_info "Or run it directly: $INSTALL_DIR/$BINARY_NAME"
    fi
}

# Check for Incus and offer installation
check_incus() {
    print_info "Checking for Incus..."

    if command_exists incus; then
        print_info "Incus is already installed"
        return 0
    fi

    print_warn "Incus is not installed"
    print_info "vestacp-lite requires Incus to manage containers"
    printf "Would you like to install Incus? [y/N] "
    read -r response

    case "$response" in
        [yY][eE][sS]|[yY])
            install_incus
            ;;
        *)
            print_warn "Skipping Incus installation"
            print_info "You can install Incus later from: https://linuxcontainers.org/incus/docs/main/installing/"
            return 1
            ;;
    esac
}

# Install Incus based on detected OS
install_incus() {
    print_info "Installing Incus..."

    # Determine sudo usage
    if command_exists sudo; then
        SUDO="sudo"
    else
        SUDO=""
    fi

    case "$OS_TYPE" in
        ubuntu|debian|pop|linuxmint)
            print_info "Installing via apt (Ubuntu/Debian)..."
            $SUDO apt-get update
            $SUDO apt-get install -y incus
            ;;
        fedora)
            print_info "Installing via dnf (Fedora)..."
            $SUDO dnf install -y incus
            ;;
        rhel|centos|rocky|almalinux)
            print_info "Installing via dnf (RHEL-based)..."
            # RHEL may need EPEL
            if ! $SUDO dnf list installed epel-release >/dev/null 2>&1; then
                print_info "Enabling EPEL repository..."
                $SUDO dnf install -y epel-release
            fi
            $SUDO dnf install -y incus
            ;;
        arch|manjaro)
            print_info "Installing via pacman (Arch-based)..."
            $SUDO pacman -Sy --noconfirm incus
            ;;
        *)
            print_warn "Automatic installation not supported for OS: $OS_TYPE"
            print_info "Please install Incus manually from: https://linuxcontainers.org/incus/docs/main/installing/"
            print_info "Or use the official install script:"
            print_info "  curl -fsSL https://pkgs.zabbly.com/get/incus-stable | sh"
            return 1
            ;;
    esac

    if command_exists incus; then
        print_info "Incus installed successfully!"
        print_info "You may need to initialize Incus with: sudo incus admin init"
        return 0
    else
        print_error "Incus installation failed"
        return 1
    fi
}

# Main installation flow
main() {
    print_info "Starting vestacp-lite installer..."

    detect_os
    detect_arch
    check_dependencies
    check_incus
    fetch_latest_release
    install_binary
    verify_installation

    print_info "Done!"
}

# Run main function
main
