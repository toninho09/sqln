"""Serve fixed Elasticsearch answers for a screenshot without a database server."""

import json
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import urlsplit


ROOT = {
    "name": "node-1",
    "cluster_name": "search",
    "version": {"number": "9.5.5", "build_flavor": "default", "build_type": "docker"},
    "tagline": "You Know, for Search",
}

SOURCES = [
    {"status": "FAILED", "total": 300, "customer": "cid", "created": "2026-11-03"},
    {"status": "PAID", "total": 80, "customer": "bob", "created": "2026-11-02"},
    {"status": "FAILED", "total": 120.5, "customer": "ann", "created": "2026-11-01"},
]


def search_answer():
    hits = [
        {"_index": "orders", "_id": str(3 - index), "_score": None, "_source": source}
        for index, source in enumerate(SOURCES)
    ]
    return {
        "took": 3,
        "timed_out": False,
        "_shards": {"total": 1, "successful": 1, "skipped": 0, "failed": 0},
        "hits": {"total": {"value": 3, "relation": "eq"}, "max_score": None, "hits": hits},
    }


def sql_answer():
    return {
        "columns": [{"name": "status", "type": "keyword"}, {"name": "orders", "type": "long"}],
        "rows": [["FAILED", 2], ["PAID", 1]],
    }


def mapping_answer():
    return {
        "orders": {
            "mappings": {
                "properties": {
                    "total": {"type": "double"},
                    "customer": {"type": "keyword"},
                    "status": {"type": "keyword"},
                    "created": {"type": "date"},
                }
            }
        }
    }


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def do_GET(self):
        self.route()

    def do_POST(self):
        self.route()

    def route(self):
        # Drain the body, so the next request on the connection stays clean.
        length = int(self.headers.get("Content-Length") or 0)
        if length:
            self.rfile.read(length)
        path = urlsplit(self.path).path
        if path == "/":
            return self.reply(ROOT)
        if path == "/_cat/indices":
            return self.reply([{"index": "orders"}, {"index": "payments"}])
        if path == "/_cat/aliases":
            return self.reply([{"alias": "recent", "index": "orders"}])
        if path == "/_data_stream":
            return self.reply({"data_streams": []})
        if path.endswith("/_mapping"):
            return self.reply(mapping_answer())
        if path == "/_search" or path.endswith("/_search"):
            return self.reply(search_answer())
        if path in ("/_sql", "/_plugins/_sql"):
            return self.reply(sql_answer())
        if path.endswith("/_count"):
            return self.reply({"count": 3, "_shards": {"total": 1, "successful": 1, "failed": 0}})
        self.send_error(404)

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
def elasticsearch_server():
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server.server_port
        finally:
            server.shutdown()
            thread.join()
