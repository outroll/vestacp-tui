#!/usr/bin/env python3
"""
Template Server
Serves template definitions and related YAML configuration files via HTTP.
Programmatically replaces relative URLs in index.json with absolute URLs based on the request host.
Use VESTA_TEMPLATES_URL=http://localhost:8000/index.json to point VestaCP-lite to this server.
"""

import json
import mimetypes
import os
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import urlparse, unquote


class TemplateHandler(BaseHTTPRequestHandler):
    """HTTP request handler for template serving."""

    def do_GET(self):
        """Handle GET requests."""
        # Parse the path
        parsed_path = urlparse(self.path)
        file_path = unquote(parsed_path.path).lstrip("/")

        # Security: prevent directory traversal
        if ".." in file_path or file_path.startswith("/"):
            self.send_error(400, "Invalid path")
            return

        # Serve files from the template_server directory
        server_dir = Path(__file__).parent
        full_path = server_dir / file_path

        # Ensure the file is within the server directory
        try:
            full_path.resolve().relative_to(server_dir.resolve())
        except ValueError:
            self.send_error(403, "Access denied")
            return

        # Check if file exists
        if not full_path.exists():
            self.send_error(404, "File not found")
            return

        # Serve the file
        try:
            with open(full_path, "rb") as f:
                content = f.read()

            # Special handling for index.json: replace relative URLs with absolute URLs
            if full_path.name == "index.json":
                try:
                    # Get the Host header for constructing absolute URLs
                    host = self.headers.get("Host", "0.0.0.0:8000")

                    # Parse the JSON
                    index_data = json.loads(content.decode("utf-8"))

                    # Replace relative URLs in containers
                    for template in index_data:
                        if "containers" in template:
                            for container in template["containers"]:
                                if "url" in container and container["url"].startswith(
                                    "./"
                                ):
                                    # Replace ./ with http://host/
                                    relative_path = container["url"][2:]  # Remove ./
                                    container["url"] = f"http://{host}/{relative_path}"

                    # Convert back to JSON
                    content = json.dumps(index_data, indent=2).encode("utf-8")
                except (json.JSONDecodeError, KeyError, TypeError):
                    # If processing fails, serve the original content
                    pass

            # Determine content type
            content_type, _ = mimetypes.guess_type(str(full_path))
            if content_type is None:
                # Default to text for YAML and JSON
                if full_path.suffix in [".json", ".yaml", ".yml"]:
                    content_type = (
                        "application/json"
                        if full_path.suffix == ".json"
                        else "text/yaml"
                    )
                else:
                    content_type = "application/octet-stream"

            self.send_response(200)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", len(content))
            self.send_header("Access-Control-Allow-Origin", "*")
            self.end_headers()
            self.wfile.write(content)

        except (IOError, OSError) as e:
            self.send_error(500, f"Error reading file: {e}")

    def do_OPTIONS(self):
        """Handle OPTIONS requests for CORS."""
        self.send_response(200)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.end_headers()

    def log_message(self, format, *args):
        """Log HTTP requests in a cleaner format."""
        print(f"[{self.client_address[0]}] {format % args}")


def run_server(host: str = "127.0.0.1", port: int = 8000) -> None:
    """Run the template server."""
    server_address = (host, port)
    httpd = HTTPServer(server_address, TemplateHandler)
    print(f"Template server running at http://{host}:{port}")
    print(f"Serving files from: {Path(__file__).parent}")
    print("Press Ctrl+C to stop the server")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("\nShutting down server...")
        httpd.shutdown()


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser(
        description="Template server for serving configuration templates"
    )
    parser.add_argument(
        "--host",
        default="0.0.0.0",
        help="Host to bind to (default: 0.0.0.0)",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=8000,
        help="Port to bind to (default: 8000)",
    )

    args = parser.parse_args()
    run_server(args.host, args.port)
