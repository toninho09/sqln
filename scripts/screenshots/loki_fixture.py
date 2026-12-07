"""Serve fixed Loki log lines for a screenshot without a database server."""

import base64
import hashlib
import json
import struct
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import urlsplit


class LokiHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/loki/api/v1/tail":
            self.tail()
            return
        responses = {
            "/loki/api/v1/status/buildinfo": {"version": "3.5.1"},
            "/loki/api/v1/labels": {"data": ["job"]},
            "/loki/api/v1/series": {"data": [{"job": "api"}]},
            "/prometheus/api/v1/rules": {"data": {"groups": []}},
            "/prometheus/api/v1/alerts": {"data": {"alerts": []}},
        }
        if path not in responses:
            self.send_error(404)
            return
        body = json.dumps({"status": "success", **responses[path]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def tail(self):
        key = self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        self.end_headers()
        payload = json.dumps({"streams": [
            {"stream": {"job": "api", "level": "info"},
             "values": [["1796515500000000000", "Service ready"]]},
            {"stream": {"job": "api", "level": "warn"},
             "values": [["1796515501000000000", "Request slow"]]},
        ]}).encode()
        self.wfile.write(struct.pack("!BBH", 0x81, 126, len(payload)) + payload)
        # Keep the result live until the terminal closes.
        self.close_connection = True
        self.rfile.read(1)

    def log_message(self, *_):
        pass


@contextmanager
def loki_server():
    with ThreadingHTTPServer(("127.0.0.1", 0), LokiHandler) as server:
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server.server_port
        finally:
            server.shutdown()
            thread.join()
