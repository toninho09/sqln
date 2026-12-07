"""Serve fixed Loki answers for a screenshot without a database server."""

import base64
import hashlib
import json
import struct
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import parse_qs, urlsplit


STREAMS = [
    {"job": "api", "level": "error", "env": "prod"},
    {"job": "api", "level": "info", "env": "prod"},
    {"job": "web", "level": "info", "env": "prod"},
]

# The nanosecond time and text of each log line. The order is the Loki order.
LINES = [
    (1796515500000000000, "Request finished in 12ms"),
    (1796515501000000000, "Payment service refused the request"),
    (1796515502000000000, "Retrying the payment"),
    (1796515503000000000, "Request finished in 48ms"),
    (1796515504000000000, "Database connection lost"),
    (1796515505000000000, "Request finished in 31ms"),
]


def log_answer():
    """A stream result with the error and the info lines."""
    errors = [
        [str(time), text]
        for time, text in LINES
        if time in (1796515501000000000, 1796515504000000000)
    ]
    infos = [
        [str(time), text]
        for time, text in LINES
        if time in (1796515500000000000, 1796515503000000000, 1796515505000000000)
    ]
    return {
        "status": "success",
        "data": {
            "resultType": "streams",
            "result": [
                {"stream": {"job": "api", "level": "error", "env": "prod"}, "values": errors},
                {"stream": {"job": "api", "level": "info", "env": "prod"}, "values": infos},
            ],
        },
    }


def metric_answer():
    """A matrix with one series for each level."""
    result = []
    for level, base, step in [("error", 2, 1), ("info", 40, 5)]:
        values = [[1796515500 + i * 300, str(base + i * step)] for i in range(12)]
        result.append({"metric": {"level": level, "job": "api"}, "values": values})
    return {"status": "success", "data": {"resultType": "matrix", "result": result}}


class LokiHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path = urlsplit(self.path).path
        if path == "/loki/api/v1/tail":
            self.tail()
            return
        responses = {
            "/loki/api/v1/status/buildinfo": {"version": "3.5.1"},
            "/loki/api/v1/labels": {"data": ["env", "job", "level"]},
            "/loki/api/v1/series": {"data": STREAMS},
            "/prometheus/api/v1/rules": {"data": {"groups": []}},
            "/prometheus/api/v1/alerts": {"data": {"alerts": []}},
        }
        if path not in responses:
            self.send_error(404)
            return
        self.reply(responses[path])

    def do_POST(self):
        # Drain the form body, so the next request on the connection stays clean.
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length).decode() if length else ""
        query = parse_qs(body).get("query", [""])[0]
        if any(call in query for call in ("count_over_time", "rate(", "sum by")):
            self.reply(metric_answer())
        else:
            self.reply(log_answer())

    def reply(self, answer):
        body = json.dumps({"status": "success", **answer}).encode()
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
