#!/usr/bin/env python3
"""
Simple test server that mimics GitHub Releases API for testing the installer.
Serves binaries for multiple architectures.
"""

from http.server import HTTPServer, BaseHTTPRequestHandler
import json
import os

# Configuration
PORT = 3000
NEW_VERSION = "999.0.0"

# Architecture to filename mapping
ARCH_FILES = {
    "x86_64-unknown-linux-musl": "vestacp-tui-x86_64-unknown-linux-musl.tar.gz",
    "aarch64-unknown-linux-musl": "vestacp-tui-aarch64-unknown-linux-musl.tar.gz",
}


class GitHubReleasesHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        client_ip = self.client_address[0]
        user_agent = self.headers.get("User-Agent", "Unknown")
        print(f"Request from {client_ip} | User-Agent: {user_agent} | Path: {self.path}")

        if self.path == "/repos/outroll/vestacp-tui/releases/latest":
            self.serve_release_info()
        elif self.path.startswith("/download/"):
            filename = self.path[len("/download/"):]
            self.serve_binary(filename)
        else:
            self.send_response(404)
            self.end_headers()
            self.wfile.write(b"Not found")
            print("  -> 404 Not found")

    def serve_release_info(self):
        """Serve release info in GitHub API format."""
        host = self.headers.get("Host", f"localhost:{PORT}")

        # Build assets list mimicking GitHub releases
        assets = []
        for filename in ARCH_FILES.values():
            assets.append({
                "name": filename,
                "browser_download_url": f"http://{host}/download/{filename}",
                "content_type": "application/gzip",
                "size": os.path.getsize(filename) if os.path.exists(filename) else 0,
            })

        release_info = {
            "tag_name": f"v{NEW_VERSION}",
            "name": f"Release v{NEW_VERSION}",
            "draft": False,
            "prerelease": False,
            "assets": assets,
        }

        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(release_info, indent=2).encode())
        print(f"  -> Served release info: v{NEW_VERSION} with {len(assets)} assets")

    def serve_binary(self, filename):
        """Serve a binary file."""
        if not os.path.exists(filename):
            self.send_response(404)
            self.end_headers()
            self.wfile.write(f"File not found: {filename}".encode())
            print(f"  -> 404 File not found: {filename}")
            return

        with open(filename, "rb") as f:
            binary_data = f.read()

        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(binary_data)))
        self.send_header("Content-Disposition", f"attachment; filename={filename}")
        self.end_headers()
        self.wfile.write(binary_data)
        print(f"  -> Served {filename}: {len(binary_data)} bytes")

    def log_message(self, _format, *_args):
        pass


def run_server():
    server = HTTPServer(("0.0.0.0", PORT), GitHubReleasesHandler)
    print(f"GitHub Releases mock server running on http://0.0.0.0:{PORT}")
    print(f"Version: v{NEW_VERSION}")
    print()
    print("Endpoints:")
    print("  GET /repos/outroll/vestacp-tui/releases/latest  (release info)")
    print("  GET /download/<filename>                        (binary download)")
    print()
    print("Expected files:")
    for filename in ARCH_FILES.values():
        exists = "OK" if os.path.exists(filename) else "MISSING"
        print(f"  [{exists}] {filename}")
    print()
    print("Usage with installer:")
    print(f"  VESTACP_RELEASE_URL=http://localhost:{PORT}/repos/outroll/vestacp-tui/releases/latest sh install.sh")
    print()
    print("Press Ctrl+C to stop\n")

    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nServer stopped")
        server.shutdown()


if __name__ == "__main__":
    run_server()
