#!/bin/sh
# Installer for vestacp-tui
# Copyright (c) 2025 Outroll Ltd. All rights reserved.
# https://github.com/outroll/vestacp-tui

set -eu

# Configuration
BINARY_NAME="vestacp-tui"
INSTALL_DIR="/usr/local/bin"
BELLJAR_DIR="${BELLJAR_DIR:-/opt/belljar}"
RELEASE_URL="${VESTACP_RELEASE_URL:-http://localhost:3000/releases/latest}"
BELLJAR_BASE_URL="https://get.vestacp.com/belljar"
BELLJAR_METADATA_URL="${BELLJAR_BASE_URL}/belljard.json"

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

# Detect architecture for vestacp-tui
detect_arch() {
    case "$(uname -m)" in
        x86_64|amd64) echo "x86_64" ;;
        aarch64|arm64) echo "aarch64" ;;
        armv7l) echo "armv7" ;;
        *) print_error "Unsupported architecture: $(uname -m)"; exit 1 ;;
    esac
}

# Detect architecture for belljar (uses different naming)
detect_belljar_arch() {
    case "$(uname -m)" in
        x86_64|amd64) echo "amd64" ;;
        aarch64|arm64) echo "arm64" ;;
        *) print_error "Unsupported architecture for belljar: $(uname -m)"; exit 1 ;;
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

# Install belljar
install_belljar() {
    printf "\n${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}\n"
    print_info "Installing Belljar - Reverse Proxy with Auto SSL"
    printf "${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}\n\n"

    print_info "Belljar provides:"
    printf "  ${GREEN}✓${NC} Automatic Let's Encrypt SSL certificates\n"
    printf "  ${GREEN}✓${NC} Zero-config HTTPS for your containers\n"
    printf "  ${GREEN}✓${NC} Production-ready reverse proxy\n"
    printf "\n"

    # Detect architecture
    BELLJAR_ARCH=$(detect_belljar_arch)
    print_info "Architecture: $BELLJAR_ARCH"

    # Fetch metadata
    print_info "Fetching belljar metadata..."
    BELLJAR_JSON=$(download "$BELLJAR_METADATA_URL") || {
        print_error "Failed to fetch belljar metadata from $BELLJAR_METADATA_URL"
        return 1
    }

    BELLJAR_VERSION=$(echo "$BELLJAR_JSON" | json_get "version")
    if [ -z "$BELLJAR_VERSION" ]; then
        print_error "Failed to parse belljar version"
        return 1
    fi
    print_info "Belljar version: $BELLJAR_VERSION"

    # Construct download URL
    BELLJAR_URL="${BELLJAR_BASE_URL}/linux/${BELLJAR_ARCH}/belljard"
    print_info "Belljar URL: $BELLJAR_URL"

    # Check sudo requirement
    SUDO=""
    if [ ! -w "$(dirname "$BELLJAR_DIR")" ] && [ ! -w "$BELLJAR_DIR" ] 2>/dev/null; then
        if command_exists sudo; then
            SUDO="sudo"
            print_warn "Requires sudo for belljar installation to $BELLJAR_DIR"
        else
            print_error "Cannot write to $BELLJAR_DIR and sudo unavailable"
            return 1
        fi
    fi

    # Create belljar directory
    print_info "Creating belljar directory: $BELLJAR_DIR"
    $SUDO mkdir -p "$BELLJAR_DIR" || {
        print_error "Failed to create directory: $BELLJAR_DIR"
        return 1
    }

    # Download belljar binary
    BELLJAR_TEMP=$(mktemp)
    print_info "Downloading belljar binary..."
    if ! download "$BELLJAR_URL" "$BELLJAR_TEMP"; then
        print_error "Failed to download belljar from $BELLJAR_URL"
        rm -f "$BELLJAR_TEMP"
        return 1
    fi

    # Install binary
    print_info "Installing belljard to $BELLJAR_DIR/belljard..."
    $SUDO mv "$BELLJAR_TEMP" "$BELLJAR_DIR/belljard" || {
        print_error "Failed to install belljard"
        rm -f "$BELLJAR_TEMP"
        return 1
    }
    $SUDO chmod +x "$BELLJAR_DIR/belljard"

    printf "${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}\n"
    print_info "Belljar installation complete!"
    printf "${GREEN}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}\n\n"

    print_info "Binary installed: $BELLJAR_DIR/belljard"

    # Check for config file
    if [ ! -f "$BELLJAR_DIR/config.json" ]; then
        printf "\n${YELLOW}Next steps:${NC}\n"
        printf "  1. Run ${GREEN}vestacp-tui${NC} to manage containers and configure belljar\n"
        printf "  2. vestacp-tui will automatically create ${GREEN}$BELLJAR_DIR/config.json${NC}\n"
        printf "  3. Start belljard to enable HTTPS with automatic SSL\n"
        printf "\n"
        print_info "vestacp-tui provides a UI to configure belljar domains and SSL settings"
    else
        printf "\n${GREEN}Config found!${NC} You can manage it via vestacp-tui or edit directly.\n"
    fi

    # Offer to run belljard
    printf "\nRun belljard now? [Y/n]: "
    read -r run_now
    case "$run_now" in
        n|N)
            print_info "To start belljard later: ${GREEN}cd $BELLJAR_DIR && sudo ./belljard${NC}"
            ;;
        *)
            print_info "Starting belljard..."
            cd "$BELLJAR_DIR" && $SUDO ./belljard
            ;;
    esac

    return 0
}

# Main installation
main() {
    print_info "Starting vestacp-tui installer..."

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
        print_info "vestacp-tui requires Incus to manage containers"
        print_info "Visit: https://linuxcontainers.org/incus/docs/main/installing/"
        exit 1
    fi

    ARCH=$(detect_arch)
    print_info "Architecture: $ARCH"

    print_info "Release URL: $RELEASE_URL"

    # Ask user what they want to do
    printf "\n${GREEN}Belljar${NC} is a reverse proxy with automatic Let's Encrypt SSL certificates.\n"
    printf "It works seamlessly with vestacp-tui for production deployments.\n"
    printf "\nWhat would you like to install?\n"
    printf "  1) vestacp-tui + ${GREEN}belljar${NC} (recommended for production)\n"
    printf "  2) vestacp-tui only\n"
    printf "  3) belljar only\n"
    printf "  4) Download vestacp-tui only (no install)\n"
    printf "Enter choice [1-4] (default: 1): "
    read -r choice

    case "$choice" in
        1|"")
            MODE="install"
            INSTALL_BELLJAR=true
            print_info "Installing vestacp-tui + belljar (recommended)"
            ;;
        2)
            MODE="install"
            INSTALL_BELLJAR=false
            print_info "Installing vestacp-tui only"
            ;;
        3)
            MODE="belljar_only"
            INSTALL_BELLJAR=true
            print_info "Installing belljar only"
            ;;
        4)
            MODE="download"
            INSTALL_BELLJAR=false
            DOWNLOAD_DIR="${VESTACP_DOWNLOAD_DIR:-$(pwd)/vestacp-tui}"

            # Check if directory already exists
            if [ -e "$DOWNLOAD_DIR" ]; then
                print_error "Directory already exists: $DOWNLOAD_DIR"
                print_info "Please remove it or set VESTACP_DOWNLOAD_DIR to a different location"
                exit 1
            fi

            print_info "Download mode selected"
            print_info "Output directory: $DOWNLOAD_DIR"
            ;;
        *)
            print_error "Invalid choice"
            exit 1
            ;;
    esac

    # Handle belljar-only installation
    if [ "$MODE" = "belljar_only" ]; then
        install_belljar
        exit $?
    fi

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

    # Install belljar if requested
    if [ "$INSTALL_BELLJAR" = true ]; then
        printf "\n"
        install_belljar
    fi
}

main
