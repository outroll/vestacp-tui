# Update Test Server

A simple HTTP server to test the self-update functionality of vestacp-lite.

## What it does

This server simulates a release server that provides:
1. Release metadata (version info and download URL) at `/releases/latest`
2. The actual binary file at `/download/binary`

The server serves the `bat` (a modern `cat`) binary as version `999.0.0` to test the update mechanism.

## Usage

1. Make sure you're in the `update-test` directory:
   ```bash
   cd update-test
   ```

2. Start the server:
   ```bash
   python3 server.py
   # or
   ./server.py
   ```

3. The server will run on `http://localhost:3000`

4. In another terminal, run vestacp-lite to test the update:
   ```bash
   cd ..
   cargo run
   ```

## How it works

When vestacp-lite starts:
1. It queries `http://localhost:3000/releases/latest`
2. Gets JSON response: `{"version": "999.0.0", "download_url": "http://localhost:3000/download/binary"}`
3. Compares `999.0.0` with current version (0.1.0)
4. Downloads the binary from the download_url
5. Replaces itself with the downloaded binary
6. The app is now running `bat` instead of vestacp-lite!

## Testing

After the update completes, you can verify it worked by running:
```bash
./target/debug/vestacp-lite --help
# Should behave like bat, and display bat --help, not show vestacp-lite help
```

## Notes

- The server serves the `bat` binary as a test
- Version is hardcoded to `999.0.0` to ensure it's always "newer"
- Port is set to 3000 (matches the URL in `src/self_update.rs`)
- Press Ctrl+C to stop the server
