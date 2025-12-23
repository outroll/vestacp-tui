# Update Test Server

A simple HTTP server that mimics the GitHub Releases API for testing the installer locally.

## What it does

This server simulates GitHub's releases API by providing:
1. Release metadata at `/repos/outroll/vestacp-tui/releases/latest` (GitHub API format)
2. Binary downloads at `/download/<filename>`

The response format matches what the installer expects from GitHub:
```json
{
  "tag_name": "v999.0.0",
  "name": "Release v999.0.0",
  "assets": [
    {
      "name": "vestacp-tui-x86_64-unknown-linux-musl.tar.gz",
      "browser_download_url": "http://localhost:3000/download/vestacp-tui-x86_64-unknown-linux-musl.tar.gz"
    },
    {
      "name": "vestacp-tui-aarch64-unknown-linux-musl.tar.gz",
      "browser_download_url": "http://localhost:3000/download/vestacp-tui-aarch64-unknown-linux-musl.tar.gz"
    }
  ]
}
```

## Usage

1. Place your test binaries in this directory:
   ```
   vestacp-tui-x86_64-unknown-linux-musl.tar.gz
   vestacp-tui-aarch64-unknown-linux-musl.tar.gz
   ```

2. Start the server:
   ```bash
   cd utils/update_server
   python3 server.py
   ```

3. Run the installer pointing to the local server:
   ```bash
   VESTACP_RELEASE_URL=http://localhost:3000/repos/outroll/vestacp-tui/releases/latest sh dist/install.sh
   ```

## Creating test binaries

To create a test tarball from an existing build:
```bash
# From project root
cargo build --release
tar -czvf utils/update_server/vestacp-tui-x86_64-unknown-linux-musl.tar.gz -C target/release vestacp-tui
```

## Configuration

Edit `server.py` to change:
- `PORT`: Server port (default: 3000)
- `NEW_VERSION`: Version string to serve (default: 999.0.0)
- `ARCH_FILES`: Architecture to filename mapping

## Notes

- Version is set to `999.0.0` to ensure it's always "newer" than any real version
- The server automatically detects which files are present/missing on startup
- Press Ctrl+C to stop the server
