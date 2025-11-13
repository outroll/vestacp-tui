#!/usr/bin/env python3
"""
Simple test server for testing the self-update functionality.
Serves the echo binary as version 999.0.0 update.
"""

from http.server import HTTPServer, BaseHTTPRequestHandler
import json
import os

# Configuration
PORT = 3000
BINARY_FILE = "../target/release/vestacp-lite-0.1.0-x86_64-unknown-linux-gnu.tar.gz"  # Path to the binary to serve
NEW_VERSION = "999.0.0"

class UpdateServerHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        # Get client information
        client_ip = self.client_address[0]
        user_agent = self.headers.get('User-Agent', 'Unknown')
        
        print(f"📥 Request from {client_ip} | User-Agent: {user_agent}")
        
        if self.path == "/releases/latest":
            # Serve release information as JSON
            # Use the Host header to construct download_url so it works with any address
            host = self.headers.get('Host', f'0.0.0.0:{PORT}')
            release_info = {
                "version": NEW_VERSION,
                "download_url": f"http://{host}/download/binary.tar.gz"
            }
            
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps(release_info).encode())
            print(f"✓ Served release info: version {NEW_VERSION}")
            
        elif self.path == "/download/binary.tar.gz":
            # Serve the binary file
            if not os.path.exists(BINARY_FILE):
                self.send_response(404)
                self.end_headers()
                self.wfile.write(b"Binary file not found")
                print(f"✗ Binary file '{BINARY_FILE}' not found")
                return
            
            # Read and serve the binary
            with open(BINARY_FILE, "rb") as f:
                binary_data = f.read()
            
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Length", str(len(binary_data)))
            self.end_headers()
            self.wfile.write(binary_data)
            print(f"✓ Served binary: {len(binary_data)} bytes")
            
        else:
            # 404 for any other path
            self.send_response(404)
            self.end_headers()
            self.wfile.write(b"Not found")
            print(f"✗ Unknown path: {self.path}")
    
    def log_message(self, format, *args):
        # Suppress default logging
        pass

def run_server():
    server = HTTPServer(("0.0.0.0", PORT), UpdateServerHandler)
    print(f"🚀 Update test server running on http://0.0.0.0:{PORT}")
    print(f"📦 Serving binary: {BINARY_FILE} as version {NEW_VERSION}")
    print(f"📍 Release endpoint: http://0.0.0.0:{PORT}/releases/latest")
    print(f"📍 Binary endpoint: http://0.0.0.0:{PORT}/download/binary")
    print("\nPress Ctrl+C to stop\n")
    
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n\n✓ Server stopped")
        server.shutdown()

if __name__ == "__main__":
    # Check if binary exists
    if not os.path.exists(BINARY_FILE):
        print(f"⚠️  Warning: Binary file '{BINARY_FILE}' not found in current directory")
        print("   The server will start but downloads will fail until the file is present.\n")
    
    run_server()
