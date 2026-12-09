"""Serve fixed Prometheus answers for a screenshot without a database server."""

import json
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import urlsplit


METRICS = [
    "http_request_duration_seconds_bucket",
    "http_requests_total",
    "node_cpu_seconds_total",
    "process_resident_memory_bytes",
    "up",
]

LABELS = ["__name__", "instance", "job", "le", "status"]


def range_answer():
    """A matrix with three series and twelve samples."""
    series = []
    for job, status, base in [("api", "200", 20), ("api", "500", 4), ("web", "200", 11)]:
        values = [[1700000000 + i * 300, str(base + i * 3)] for i in range(12)]
        series.append(
            {
                "metric": {"__name__": "http_requests_total", "job": job, "status": status},
                "values": values,
            }
        )
    return {"status": "success", "data": {"resultType": "matrix", "result": series}}


def instant_answer():
    return {
        "status": "success",
        "data": {
            "resultType": "vector",
            "result": [
                {
                    "metric": {"__name__": "up", "job": "prometheus", "instance": "localhost:9090"},
                    "value": [1700000000, "1"],
                },
                {
                    "metric": {"__name__": "up", "job": "node", "instance": "10.0.0.12:9100"},
                    "value": [1700000000, "0"],
                },
            ],
        },
    }


def targets_answer():
    return {
        "status": "success",
        "data": {
            "activeTargets": [
                {
                    "discoveredLabels": {"__address__": "localhost:9090"},
                    "labels": {"instance": "localhost:9090", "job": "prometheus"},
                    "scrapePool": "prometheus",
                    "scrapeUrl": "http://localhost:9090/metrics",
                    "globalUrl": "http://localhost:9090/metrics",
                    "lastError": "",
                    "lastScrape": "2026-12-01T00:10:00Z",
                    "lastScrapeDuration": 0.004,
                    "health": "up",
                    "scrapeInterval": "5s",
                    "scrapeTimeout": "5s",
                },
                {
                    "discoveredLabels": {"__address__": "10.0.0.12:9100"},
                    "labels": {"instance": "10.0.0.12:9100", "job": "node"},
                    "scrapePool": "node",
                    "scrapeUrl": "http://10.0.0.12:9100/metrics",
                    "globalUrl": "http://10.0.0.12:9100/metrics",
                    "lastError": "connection refused",
                    "lastScrape": "2026-12-01T00:10:00Z",
                    "lastScrapeDuration": 0.0,
                    "health": "down",
                    "scrapeInterval": "15s",
                    "scrapeTimeout": "10s",
                },
            ],
            "droppedTargets": [],
        },
    }


def rules_answer():
    return {
        "status": "success",
        "data": {
            "groups": [
                {
                    "name": "example",
                    "file": "alerts.yml",
                    "rules": [
                        {
                            "name": "HighErrorRate",
                            "query": 'rate(http_requests_total{status="500"}[5m]) > 1',
                            "type": "alerting",
                            "health": "ok",
                            "state": "firing",
                            "labels": {"severity": "page"},
                            "annotations": {"summary": "The error rate is high"},
                            "value": "1.2e+00",
                        },
                        {
                            "name": "job:http_requests:rate5m",
                            "query": "sum by (job) (rate(http_requests_total[5m]))",
                            "type": "recording",
                            "health": "ok",
                        },
                    ],
                }
            ]
        },
    }


def alerts_answer():
    return {
        "status": "success",
        "data": {
            "alerts": [
                {
                    "labels": {
                        "alertname": "HighErrorRate",
                        "instance": "localhost:9090",
                        "severity": "page",
                    },
                    "annotations": {"summary": "The error rate is high"},
                    "state": "firing",
                    "activeAt": "2026-12-01T00:05:00Z",
                    "value": "1.2e+00",
                }
            ]
        },
    }


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        path = urlsplit(self.path).path
        answer = {
            "/api/v1/status/buildinfo": lambda: {"status": "success", "data": {"version": "3.13.5"}},
            "/api/v1/label/__name__/values": lambda: {"status": "success", "data": METRICS},
            "/api/v1/labels": lambda: {"status": "success", "data": LABELS},
            "/api/v1/targets": targets_answer,
            "/api/v1/rules": rules_answer,
            "/api/v1/alerts": alerts_answer,
            "/api/v1/metadata": lambda: {"status": "success", "data": {}},
        }.get(path)
        if answer is None:
            self.send_error(404)
            return
        self.reply(answer())

    def do_POST(self):
        # Drain the form body, so the next request on the connection stays clean.
        length = int(self.headers.get("Content-Length") or 0)
        if length:
            self.rfile.read(length)
        path = urlsplit(self.path).path
        self.reply(range_answer() if path == "/api/v1/query_range" else instant_answer())

    def reply(self, answer):
        body = json.dumps(answer).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


@contextmanager
def prometheus_server():
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server.server_port
        finally:
            server.shutdown()
            thread.join()
