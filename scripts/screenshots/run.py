"""Writes the images of the user documentation into docs/images. Run `make screenshots`.

The arguments are the scenarios to run. Without arguments, each scenario runs.
"""

import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
import tempfile
import threading
from concurrent.futures import ProcessPoolExecutor
from contextlib import contextmanager
from pathlib import Path

from ai_fixture import ai_server
from elasticsearch_fixture import elasticsearch_server
from loki_fixture import LINES, loki_server
from mongodb_fixture import mongodb_server
from prometheus_fixture import prometheus_server
from redis_fixture import redis_server
from sheets import write_sheets
from terminal import Painter, Terminal, screen_of

SOURCE = Path(__file__).resolve().parent
ROOT = SOURCE.parent.parent
BINARY = ROOT / "target/debug/sqln"
WORK = ROOT / "target/screenshots/work"
OUTPUT = ROOT / "target/screenshots/images"
# The folder of the scenario that this process runs: OUTPUT/<scenario>.
scenario_output = OUTPUT
SHEETS = ROOT / "target/screenshots/sheets"
IMAGES = ROOT / "docs/images"

ORDERS = """-- Orders ready for delivery
SELECT o.id, c.name AS customer, c.city,
       p.name AS product, o.quantity, o.total, o.status
FROM orders AS o
JOIN customers AS c ON c.id = o.customer_id
JOIN products AS p ON p.id = o.product_id
WHERE o.status IN ('paid', 'shipped')
ORDER BY o.total DESC;"""


CHART_SQL = """-- Orders over time
SELECT created_at, status, total
FROM orders
ORDER BY created_at"""

BARS_SQL = """-- Sales by product and status
SELECT p.name AS product,
       sum(CASE WHEN o.status = 'paid' THEN o.total ELSE 0 END) AS paid,
       sum(CASE WHEN o.status = 'shipped' THEN o.total ELSE 0 END) AS shipped
FROM orders AS o
JOIN products AS p ON p.id = o.product_id
GROUP BY p.name
ORDER BY p.name"""


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"version": 1, **value}))


def sample_project(connection, preferences=None, seed=SOURCE / "seed.sql"):
    """Makes a new project and a new home folder, so one run does not see another one.

    `preferences` adds settings of the global file. A SQLite connection gets the rows of
    the file `seed`. Returns the folder that holds both.
    """
    work = Path(tempfile.mkdtemp(dir=WORK))
    project = work / "demo"
    project.mkdir()
    (work / "home").mkdir()
    if connection is None:
        shutil.copy(SOURCE / "new-products.csv", project)
        connection = {"name": "store", "kind": "sqlite", "file": "store.db"}
    if connection["kind"] == "sqlite":
        database = sqlite3.connect(project / connection["file"])
        database.executescript(seed.read_text())
        database.close()
    write_json(project / ".sqln/config.json", {"connections": [{
        "id": "7b0f3c3e-0000-4000-8000-000000000001", **connection,
    }]})
    write_json(
        work / "config/sqln/config.json",
        {"preferences": {
            "theme": "astrodark", "reopenTabs": False, "mcp": False, **(preferences or {}),
        }, "connections": []},
    )
    return work


@contextmanager
def sqln(painter, rows=30, columns=110, connection=None, preferences=None, command=None,
         seed=SOURCE / "seed.sql"):
    work = sample_project(connection, preferences, seed)
    # Only these variables, so no setting of the user reaches an image.
    env = {
        "PATH": "/usr/bin:/bin", "SHELL": "/bin/sh", "LANG": "en_US.UTF-8",
        "TERM": "xterm-256color", "COLORTERM": "truecolor",
        "HOME": str(work / "home"), "XDG_CONFIG_HOME": str(work / "config"),
    }
    terminal = Terminal(
        BINARY, work / "demo", env, painter, scenario_output, rows, columns, command=command)
    # The project folder, so a scenario can change its database while SQLN runs.
    terminal.folder = work / "demo"
    try:
        yield terminal
    finally:
        terminal.close()


def open_schema(t):
    """Expands the connection and the schema `main` in the explorer."""
    t.key("^w", "h")
    t.key("right")
    t.until("main")
    t.key("down", "down", "down", "right")
    t.until("products")


def open_orders_table(t):
    open_schema(t)
    t.key("down", "down", "enter")
    t.until("rows loaded")


def open_editor(t, sql=None):
    open_schema(t)
    t.key("^w", "l")
    if sql:
        t.paste(sql)


def move_right(t, columns):
    t.key(*["right"] * columns)


def home(painter):
    with sqln(painter) as t:
        t.shot("home", "Write SQL here")


def console(painter):
    with sqln(painter) as t:
        open_editor(t, ORDERS)
        t.key("f5")
        t.shot("query-console", "11 rows")
        t.key("^p")
        t.shot("command-palette", "Commands")
        t.key("esc")
        t.key("^w", "E")
        t.shot("query-plan", "SCAN o")
    with sqln(painter) as t:
        open_editor(t, ORDERS)
        t.key("f5")
        t.until("11 rows")
        t.key("^w", "j")
        t.key("e")
        t.shot("export-dialog", "JSON Lines")
        t.key("esc")
        t.key("r")
        t.shot("row-view", "row 1 of 11")
        t.key("esc")
        t.key("C")
        t.shot("copy-as", "Markdown table")


def chart_view(painter):
    with sqln(painter) as t:
        open_editor(t, CHART_SQL)
        t.key("f5")
        t.until("14 rows")
        t.key("^w", "j")
        t.key("V")
        t.shot("chart-view", "4 series")
        # The panel of the chart columns at the right of the chart.
        t.key("B")
        t.shot("chart-panel", "Apply")
        t.key("esc")
        # Grouped bars: the panel adds the second value column.
        t.key("^w", "k", "^a")
        t.paste(BARS_SQL)
        t.key("f5")
        t.until("4 rows")
        t.key("^w", "j")
        t.key("V")
        t.key("B")
        t.key("down", "down", "right", " ", "enter")
        t.shot("chart-bars", "■2 shipped")


def loki_tail(painter):
    with loki_server() as port:
        connection = {"name": "logs", "kind": "loki", "host": "127.0.0.1", "port": port}
        with sqln(painter, rows=24, columns=80, connection=connection) as t:
            t.key("^w", "h", "right")
            t.until("Confirm destination")
            t.key("tab", "enter")
            t.until("streams")
            t.key("^w", "l")
            t.paste('{job="api"} | logfmt TAIL')
            t.key("^w", "b")
            t.key("f5", quiet=False)
            live = "2 rows received. Live."
            t.until(live, quiet=False)
            try:
                headers = [row.split("│")[1:4] for row in t.screen.display]
                if not any([cell.strip() for cell in row] == ["time", "line", "labels"] for row in headers):
                    t.fail("The live grid does not show all three headers.")
                if 'job="api", level="warn"' not in t.text() or "Stop" not in t.text():
                    t.fail("The live grid does not show the full labels or the Stop control.")
                t.shot("loki-tail", live, quiet=False)
            finally:
                t.key("^w", quiet=False)
                t.until("Toggle the explorer", quiet=False)
                t.key("x")


def editor(painter):
    with sqln(painter) as t:
        # A complete statement, because an incomplete one shows a syntax warning.
        # The cursor returns to the end of `c.`, then Ctrl+Space opens the list.
        tail = "name LIKE '%';"
        open_editor(t, "SELECT c.name, c.city\nFROM customers AS c\nWHERE c." + tail)
        t.key(*["left"] * len(tail), "ctrl_space")
        t.shot("autocomplete", "col email")
    with sqln(painter) as t:
        open_editor(t, "SELECT * FROM orders\nWHERE total > :min_total AND status = :status;")
        t.key("f5")
        t.shot("parameters", "Parameters (2)")
    with sqln(painter) as t:
        open_editor(t, "SELECT * FROM customers;")
        t.key("f5")
        t.until("6 rows")
        t.key("^a")
        t.paste("DELETE FROM orders;")
        t.key("f5")
        t.shot("confirm-no-where", "Confirm the run")
        t.key("esc")
        t.key("^a")
        t.paste(ORDERS)
        t.key("f5")
        t.until("11 rows")
        t.key("^w", "H")
        t.shot("history", "Query history")
        t.key("esc")
        t.key("f1")
        t.shot("help", "Type a word to filter")


def table(painter):
    with sqln(painter, rows=32) as t:
        open_orders_table(t)
        t.shot("table-browser", "14 rows loaded")
        t.key("f")
        t.paste("status = 'paid' AND total > 50")
        t.key("enter")
        t.shot("table-filter", "7 rows loaded")
    with sqln(painter) as t:
        open_orders_table(t)
        move_right(t, 5)
        t.key("f2")
        t.key("^a")
        t.paste("shipped")
        t.shot("value-editor", "Edit cell")
        t.key("f2")
        t.key("down", "d")
        t.shot("pending-edits", "1 update, 1 delete")
    with sqln(painter) as t:
        open_orders_table(t)
        move_right(t, 5)
        t.key("f2")
        t.key("^a")
        t.paste("shipped")
        t.key("f2")
        t.key("down", "d")
        t.key("^s")
        t.shot("review-changes", "DELETE FROM")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("i")
        t.shot("table-structure", "Foreign keys")
    with sqln(painter) as t:
        open_schema(t)
        t.key("down", "down", "T")
        t.shot("table-form", "Write DDL")
    with sqln(painter) as t:
        open_orders_table(t)
        move_right(t, 4)
        t.key("M", "enter")
        t.shot("column-format", "▇")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("^p")
        t.paste("autoRefresh")
        t.key("enter")
        t.until("Auto-refresh is off")
        # Cancel, Off, then 1s.
        t.key("right", "right", "enter")
        t.until("auto 1s")
        # Another client changes one row and adds one, so the next read marks both.
        database = sqlite3.connect(t.folder / "store.db")
        database.executescript(
            "UPDATE orders SET status = 'shipped' WHERE id = 1002;"
            "INSERT INTO orders VALUES(1015,3,1,1,89,'paid','2026-11-30');")
        database.close()
        t.shot("refresh-marks", "1 row changed, 1 new")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("^w", "h")
        t.key("up", "up")
        t.key("d")
        t.shot("er-diagram", "3 tables")
    with sqln(painter) as t:
        open_orders_table(t)
        move_right(t, 4)
        t.key("p")
        t.shot("column-profile", "Histogram")
        t.key("esc")
        t.key("b")
        t.key("enter")
        t.key("enter")
        t.key("down", "down", "down", "down", "enter")
        t.shot("bar-chart", "Points:")


def import_file(painter):
    with sqln(painter) as t:
        open_schema(t)
        t.key("down", "down", "down", "I")
        # A relative path, so no folder of this computer shows in an image.
        t.paste("new-products.csv")
        t.key("tab")
        t.key("backtab", "backtab")
        t.key("down", "down")
        t.shot("import-columns", "< price >")
        t.key("down")
        t.shot("import-options", "On failure")
        t.key("down")
        t.shot("import-preview", "Headset")


def settings(painter):
    with sqln(painter, rows=32) as t:
        t.key("^w", ",")
        t.shot("settings-general", "Reopen tabs")
        for section, expect in [
            ("editor", "Undo (MiB)"), ("results", "Row cap"), ("appearance", "Default theme"),
            ("mcp", "Max access"), ("autocomplete", "Context tokens"), ("shortcuts", "Key mode"),
        ]:
            t.key("down")
            t.shot(f"settings-{section}", expect)


def focus_sections(t):
    """Moves the focus back to the section list of the connection form."""
    for _ in range(12):
        if "▌" in "".join(line[:22] for line in t.screen.display):
            return
        t.key("backtab")
    raise SystemExit("The section list of the connection form does not get the focus.")


def select_kind(t, name):
    """Changes the Type of a new connection until it shows `name`."""
    for _ in range(20):
        if name in t.text():
            return
        t.key("right", quiet=False)
        t.settle(0.2)
    t.fail(f"The type {name} does not appear.")


def trust_destination(t, first, shot=None):
    """Opens the navigator, confirms the trust of the server, and waits for its first list."""
    t.key("^w", "h", "right")
    t.until("Confirm destination")
    if shot is not None:
        t.shot(shot, "Confirm destination")
    t.key("tab", "enter")
    t.until(first)


def next_section(t):
    focus_sections(t)
    t.key("down")


def connection_form(painter):
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        t.key("tab")
        t.paste("shop-prod")
        t.key("tab")
        t.paste("Production")
        t.shot("connection-general", "shop-prod")
        next_section(t)
        t.key("tab")
        t.paste("db.example.com")
        t.key("tab")
        t.paste("5432")
        t.key("tab")
        t.paste("shop")
        t.shot("connection-address", "db.example.com")
        next_section(t)
        t.key("tab")
        t.paste("alice")
        t.shot("connection-credentials", "alice")
        next_section(t)
        t.shot("connection-security", "CA file")
        next_section(t)
        t.shot("connection-options", "Pool limit")


def prometheus(painter):
    """The explorer, the PromQL chart, the range bar, and a REST request."""
    with prometheus_server() as port:
        connection = {"name": "metrics", "kind": "prometheus", "host": "127.0.0.1", "port": port}
        with sqln(painter, connection=connection) as t:
            trust_destination(t, "metrics")
            t.key("down", "down", "right")
            t.until("http_requests_")
            t.settle()
            t.shot("prometheus-explorer", "http_requests_")
            t.key("^w", "l")
            t.paste("sum by (job, status) (rate(http_requests_total[5m])) OVER 1h STEP 5m")
            t.key("f5")
            t.shot("prometheus-range", "36 rows")
            t.key("^w", "j")
            t.key("f")
            t.shot("prometheus-range-bar", "Tab field")
            t.key("^w", "k", "^a")
            t.paste("up")
            t.key("f5")
            t.key("^w", "j")
            t.key("V")
            t.shot("prometheus-bar", "2 bars")
            t.key("^w", "k", "^a")
            t.paste("GET /api/v1/targets?state=any")
            t.key("f5")
            t.shot("prometheus-rest", "droppedTargets")


def loki(painter):
    """A LogQL log grid, a metric chart, and the streams of the explorer."""
    with loki_server() as port:
        connection = {"name": "logs", "kind": "loki", "host": "127.0.0.1", "port": port}
        with sqln(painter, connection=connection) as t:
            trust_destination(t, "streams", shot="trust-dialog")
            t.key("down", "down", "right")
            t.until('{job="api", le')
            # The cursor on a stream shows its full selector in the status line.
            t.key("down")
            t.until('EXPLORER   {env="prod"')
            t.settle()
            t.shot("loki-explorer", '{job="api", le')
            t.key("^w", "l")
            t.paste('{job="api"} |= "error" OVER 1h LIMIT 500')
            t.key("f5")
            t.shot("loki-logs", f"{len(LINES)} rows")
            t.key("^w", "j")
            t.key("V")
            t.shot("loki-volume", "counts per")
            t.key("^w", "k", "^a")
            t.paste('count_over_time({job="api"} |= "error" [5m]) OVER 1h STEP 5m')
            t.key("f5")
            t.shot("loki-metric", "24 rows")


def loki_server_count(painter):
    """The count of the log lines on the server, in a chart of its own tab."""
    with loki_server() as port:
        connection = {"name": "logs", "kind": "loki", "host": "127.0.0.1", "port": port}
        with sqln(painter, connection=connection) as t:
            trust_destination(t, "streams")
            t.key("down", "down", "right")
            t.until('{job="api", le')
            t.key("^w", "l")
            t.paste('{job="api"} |= "error" OVER 1h LIMIT 500')
            t.key("f5")
            t.until(f"{len(LINES)} rows")
            # The count chart of the log result; the command needs it on screen.
            t.key("^w", "j")
            t.key("V")
            t.until("2 series")
            t.key("^p")
            t.paste("Count the log lines on the server")
            t.key("enter")
            t.shot("loki-server-count", 'job="api", level="error"')


def mongodb(painter):
    """The explorer, a grid of a collection, and two consoles of a MongoDB server."""
    with mongodb_server() as port:
        connection = {"name": "shop", "kind": "mongodb", "host": "127.0.0.1", "port": port, "database": "shop"}
        with sqln(painter, connection=connection) as t:
            trust_destination(t, "Consoles")
            t.key("down", "down", "right")
            t.until("orders")
            t.key("down", "right")
            t.until("document")
            t.settle()
            t.shot("mongodb-explorer", "document")
            t.key("^w", "l")
            t.paste('db.orders.find({"status": "paid"})')
            t.key("f5")
            t.shot("mongodb-find", "2 rows")
            t.key("^w", "k", "^a")
            t.paste('db.orders.aggregate([\n'
                    '  {"$group": {\n'
                    '    "_id": "$status",\n'
                    '    "orders": {"$sum": 1},\n'
                    '    "total": {"$sum": "$total"}\n'
                    '  }}\n'
                    '])')
            t.key("f5")
            t.shot("mongodb-aggregate", "3 rows")
            t.key("^w", "h")
            t.until("orders")
            t.key("down", "down", "down", "enter")
            t.shot("mongodb-table", "4 rows")
            t.key("f")
            t.paste('{"total": {"$gt": 100}, "status": {"$in": ["paid", "shipped"]}}')
            t.key("enter")
            t.shot("mongodb-where", "2 rows loaded")


def prometheus_form(painter):
    """A Prometheus connection with a bearer token and a free header."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "Prometheus")
        t.key("tab")
        t.paste("metrics-prod")
        t.shot("prometheus-form-general", "Prometheus")
        next_section(t)
        t.key("tab")
        t.paste("prometheus.example.com")
        t.key("tab")
        t.paste("9090")
        t.shot("prometheus-form-address", "prometheus.example.com")
        next_section(t)
        t.key("tab")
        t.key("right")
        t.key("tab")
        t.paste("glsa_2x9ztoken")
        t.key("tab")
        t.paste("X-Scope-OrgID: team-api")
        t.shot("prometheus-form-credentials", "Bearer token")


def loki_form(painter):
    """A Loki connection with a bearer token and a free header."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "Loki")
        t.key("tab")
        t.paste("logs-prod")
        t.shot("loki-form-general", "Loki")
        next_section(t)
        t.key("tab")
        t.paste("loki.example.com")
        t.key("tab")
        t.paste("3100")
        t.shot("loki-form-address", "loki.example.com")
        next_section(t)
        t.key("tab")
        t.key("right")
        t.key("tab")
        t.paste("glsa_7k4mtenant")
        t.key("tab")
        t.paste("X-Scope-OrgID: team-api")
        t.shot("loki-form-credentials", "Bearer token")


def elasticsearch(painter):
    """The explorer, a search grid, and a SQL grid of an Elasticsearch server."""
    with elasticsearch_server() as port:
        connection = {"name": "search", "kind": "elasticsearch", "host": "127.0.0.1", "port": port}
        with sqln(painter, connection=connection) as t:
            t.key("^w", "h", "right")
            t.until("Confirm destination")
            t.key("tab", "enter")
            t.until("indices")
            t.key("down", "down", "right")
            t.until("payments")
            t.settle()
            t.shot("elasticsearch-explorer", "payments")
            t.key("^w", "l")
            t.paste('GET /orders/_search\n{"query": {"match": {"status": "FAILED"}}, "size": 20}')
            t.key("f5")
            t.shot("elasticsearch-search", "3 rows")
            t.key("^w", "k", "^a")
            t.paste("SELECT status, COUNT(*) AS orders FROM orders GROUP BY status")
            t.key("f5")
            t.shot("elasticsearch-sql", "2 rows")


def elasticsearch_form(painter):
    """An Elasticsearch connection with an API key."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "Elasticsearch")
        t.key("tab")
        t.paste("search-prod")
        t.shot("elasticsearch-form-general", "Elasticsearch")
        next_section(t)
        t.key("tab")
        t.paste("search.example.com")
        t.key("tab")
        t.paste("9200")
        t.shot("elasticsearch-form-address", "search.example.com")
        next_section(t)
        t.key("tab")
        t.key("right")
        t.key("tab")
        t.paste("VnVhZ2xvc2VkLWFwaS1rZXk=")
        t.shot("elasticsearch-form-credentials", "API key")


def mongodb_form(painter):
    """A MongoDB connection with a user and a password."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "MongoDB")
        t.key("tab")
        t.paste("shop-prod")
        t.shot("mongodb-form-general", "MongoDB")
        next_section(t)
        t.key("tab")
        t.paste("mongo.example.com")
        # Skip the SRV record flag, which takes one tab stop.
        t.key("tab", "tab")
        t.paste("27017")
        t.key("tab")
        t.paste("shop")
        t.shot("mongodb-form-address", "mongo.example.com")
        next_section(t)
        t.key("tab")
        t.paste("alice")
        t.key("tab")
        t.paste("correct-horse")
        t.shot("mongodb-form-credentials", "alice")


def cassandra_form(painter):
    """A Cassandra connection with a keyspace and a user."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "Cassandra/ScyllaDB")
        t.key("tab")
        t.paste("shop-prod")
        t.shot("cassandra-form-general", "Cassandra/ScyllaDB")
        next_section(t)
        t.key("tab")
        t.paste("cassandra.example.com")
        t.key("tab")
        t.paste("9042")
        t.key("tab")
        t.paste("shop")
        t.shot("cassandra-form-address", "cassandra.example.com")
        next_section(t)
        t.key("tab")
        t.paste("alice")
        t.key("tab")
        t.paste("correct-horse")
        t.shot("cassandra-form-credentials", "alice")


def kafka_form(painter):
    """A Kafka connection with SASL and a Schema Registry."""
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("a")
        select_kind(t, "Kafka")
        t.key("tab")
        t.paste("billing")
        t.shot("kafka-form-general", "Kafka")
        next_section(t)
        t.key("tab")
        t.paste("kafka.example.com")
        t.key("tab")
        t.paste("9093")
        t.shot("kafka-form-address", "kafka.example.com")
        next_section(t)
        t.key("tab")
        t.paste("alice")
        t.key("tab")
        t.paste("correct-horse")
        t.shot("kafka-form-credentials", "SCRAM-SHA-512")
        next_section(t)
        next_section(t)
        t.key("tab")
        t.paste("https://registry.example.com")
        t.shot("kafka-form-registry", "Registry URL")


COMPOSE = ["docker", "compose", "-f", str(ROOT / "compose.test.yaml")]


def seed_cassandra():
    """Makes the `demo` keyspace and its orders table in the Cassandra service."""
    script = (
        "CREATE KEYSPACE IF NOT EXISTS demo WITH replication = "
        "{'class': 'SimpleStrategy', 'replication_factor': 1}; "
        "CREATE TABLE IF NOT EXISTS demo.orders (id int PRIMARY KEY, "
        "customer text, total int, status text); "
    )
    # CQL takes one VALUES tuple per INSERT, and a trailing `; ` makes cqlsh fail.
    inserts = [
        f"INSERT INTO demo.orders (id, customer, total, status) VALUES "
        f"({index}, '{name}', {total}, '{status}')"
        for index, (name, total, status) in enumerate(
            [("ana", 120, "paid"), ("bob", 80, "shipped"), ("cleo", 45, "paid"),
             ("dino", 210, "pending"), ("ela", 65, "shipped")], start=1)
    ]
    script += "; ".join(inserts)
    subprocess.run(COMPOSE + ["exec", "-T", "cassandra", "cqlsh", "-e", script],
                   check=True, capture_output=True)


# Twelve topics with the prefix `events.`: the explorer puts them in one folder.
EVENT_TOPICS = [
    "cart", "checkout", "click", "login", "logout", "page_view",
    "payment", "refund", "review", "search", "shipment", "signup",
]


def seed_kafka():
    """Makes the `orders` topic with six messages, and the `events.` topics, in the Kafka service."""
    topics = COMPOSE + [
        "exec", "-T", "kafka", "/opt/kafka/bin/kafka-topics.sh",
        "--bootstrap-server", "kafka:29092",
    ]
    # A run before this one left its messages in the topic, and the read would
    # count them too. The topic goes away before the seed.
    subprocess.run(topics + ["--delete", "--topic", "orders"],
                   check=False, capture_output=True)
    for _ in range(30):
        listed = subprocess.run(topics + ["--list"], check=False, capture_output=True,
                                text=True)
        if "orders" not in listed.stdout:
            break
        time.sleep(1)
    subprocess.run(topics + ["--create", "--topic", "orders", "--partitions", "1",
                             "--if-not-exists"], check=True, capture_output=True)
    # One process makes all the topics: a process for each topic is slow.
    create = "; ".join(
        "/opt/kafka/bin/kafka-topics.sh --bootstrap-server kafka:29092 --create"
        f" --topic events.{name} --partitions 1 --if-not-exists"
        for name in EVENT_TOPICS)
    subprocess.run(COMPOSE + ["exec", "-T", "kafka", "sh", "-c", create],
                   check=True, capture_output=True)
    messages = "\n".join(json.dumps({
        "id": index, "customer": name, "total": total, "status": status,
    }) for index, (name, total, status) in enumerate([
        ("ana", 120, "paid"), ("bob", 80, "shipped"), ("cleo", 45, "paid"),
        ("dino", 210, "pending"), ("ela", 65, "shipped"), ("ana", 30, "paid"),
    ], start=1))
    subprocess.run(COMPOSE + [
        "exec", "-T", "kafka", "/opt/kafka/bin/kafka-console-producer.sh",
        "--bootstrap-server", "kafka:29092", "--topic", "orders",
    ], input=messages, text=True, check=True, capture_output=True)


class McpClient:
    """Speaks the stdio MCP of `sqln mcp` with newline-delimited JSON."""

    def __init__(self, name="screenshot"):
        # The terminal of a run has none of these variables. Without them, SQLN and the
        # bridge look for the instances in the same temporary folder of the system.
        env = {name: value for name, value in os.environ.items()
               if name not in ("XDG_RUNTIME_DIR", "TMPDIR")}
        self.proc = subprocess.Popen(
            [str(BINARY), "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, text=True, bufsize=1,
            env=env)
        self.id = 0
        self.lock = threading.Lock()
        self.waiters = {1: []}
        reader = threading.Thread(target=self.read_replies, daemon=True)
        reader.start()
        self.proc.stdin.write(json.dumps({
            "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2024-11-05", "capabilities": {},
                "clientInfo": {"name": name, "version": "1"},
            },
        }) + "\n")
        self.proc.stdin.flush()
        self.reply(1)
        self.id = 1
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
        self.proc.stdin.flush()

    def send(self, wanted, method, params):
        self.proc.stdin.write(
            json.dumps({"jsonrpc": "2.0", "id": wanted, "method": method, "params": params}) + "\n")
        self.proc.stdin.flush()

    def read_replies(self):
        """One reader thread hands each reply to the request that waits for it."""
        for line in self.proc.stdout:
            message = json.loads(line)
            waiter = self.waiters.pop(message.get("id"), None)
            if waiter is not None:
                waiter.append(message)

    def reply(self, wanted):
        """Waits for the reply of the request `wanted`."""
        waiter = self.waiters[wanted]
        end = time.monotonic() + 10
        while not waiter:
            if not self.proc.poll() and time.monotonic() < end:
                time.sleep(0.01)
                continue
            raise SystemExit("The MCP bridge ended or is silent.")
        return waiter[0]

    def call(self, name, arguments):
        with self.lock:
            self.id += 1
            wanted = self.id
            self.waiters[wanted] = []
        self.send(wanted, "tools/call", {"name": name, "arguments": arguments})
        return self.reply(wanted)

    def instance_of(self, pid):
        """The instance id of the SQLN process `pid`, waiting for its registration."""
        end = time.monotonic() + 20
        while True:
            message = self.call("list_instances", {})
            for instance in json.loads(message["result"]["content"][0]["text"])["instances"]:
                if instance["pid"] == pid:
                    return instance["instance_id"]
            if time.monotonic() > end:
                raise SystemExit(f"The MCP bridge does not list the instance of pid {pid}.")
            time.sleep(0.5)

    def close(self):
        self.proc.terminate()
        self.proc.wait(timeout=5)


def redis(painter):
    """The keys of the explorer, a grid of commands, and a live MONITOR."""
    with redis_server() as port:
        connection = {"name": "cache", "kind": "redis", "host": "127.0.0.1", "port": port}
        with sqln(painter, connection=connection) as t:
            trust_destination(t, "Consoles")
            t.key("down", "right", "down", "down", "right")
            t.until("user:1")
            t.settle()
            t.shot("redis-explorer", "user:1")
            t.key("^w", "l")
            t.paste("HGETALL user:1")
            t.key("f5")
            t.until("4 rows")
            t.shot("redis-grid", "4 rows")
            t.key("^w", "k", "^a")
            t.paste("MONITOR")
            t.key("f5", quiet=False)
            t.read(2)
            t.shot("redis-live", "cache:hit", quiet=False)


def cassandra(painter):
    """A CQL grid in the `demo` keyspace of the Cassandra service."""
    seed_cassandra()
    connection = {"name": "shop", "kind": "cassandra", "host": "127.0.0.1", "port": 19042,
                  "database": "demo"}
    with sqln(painter, connection=connection) as t:
        trust_destination(t, "Consoles")
        t.key("^w", "l")
        # CQL refuses ORDER BY without an EQ on the partition key.
        t.paste("SELECT id, customer, total, status FROM demo.orders;")
        t.key("f5")
        t.until("5 rows")
        t.settle()
        t.shot("cassandra-grid", "5 rows")


def kafka(painter):
    """The topics of the explorer and a finite read of the `orders` topic of the Kafka service."""
    seed_kafka()
    connection = {"name": "billing", "kind": "kafka", "host": "127.0.0.1", "port": 19092}
    with sqln(painter, connection=connection) as t:
        trust_destination(t, "Consoles")
        t.key("down", "down", "right")
        t.until("events. (12)")
        t.key("down", "right")
        t.until("events.cart")
        # The cursor on a cut name shows the full name in the status line.
        t.key("down", "down")
        t.until("EXPLORER   events.checkout")
        t.settle()
        t.shot("kafka-explorer", "events. (12)")
        t.key("^w", "l")
        t.paste("CONSUME orders FROM earliest")
        t.key("f5")
        t.until("6 rows")
        t.settle()
        t.shot("kafka-grid", "6 rows")


def mcp(painter):
    """An MCP client asks access, and the instance shows the request."""
    # The global file of a run turns MCP off; this scenario turns it back on.
    with sqln(painter, preferences={"mcp": True}) as t:
        client = McpClient()
        instance = client.instance_of(t.pid)
        thread = threading.Thread(
            target=client.call, args=("request_access", {"instance_id": instance}), daemon=True)
        thread.start()
        # The card of a request keeps changing while the client waits.
        t.shot("mcp-access", "MCP access request", quiet=False)
        client.close()


AI_SQL = """SELECT o.id, c.name AS customer, o.total
FROM orders AS o
JOIN customers AS c ON c.id = o.customer_id
"""


def ai_preferences(port):
    return {"aiCompletion": {"enabled": True, "provider": {
        "kind": "compatible", "model": "fixture-model",
        "baseUrl": f"http://127.0.0.1:{port}", "credential": {"source": "none"},
    }}}


def accept_ai(t):
    """Accepts the first AI row of the list, then allows the request in its dialog."""
    t.key("ctrl_space")
    t.until("Complete with AI")
    t.key("up", quiet=False)
    t.read(0.5)
    t.key("tab", quiet=False)
    # The dialog starts on Cancel, and the screen of the request changes with the clock.
    t.until("Send SQL and schema to AI", quiet=False)
    t.read(0.8)
    t.key("tab", quiet=False)
    t.read(0.8)
    t.key("enter", quiet=False)


def ai_completion(painter):
    with ai_server() as port:
        with sqln(painter, preferences=ai_preferences(port)) as t:
            open_editor(t, AI_SQL)
            t.key("ctrl_space")
            t.until("Complete with AI")
            t.key("up", quiet=False)
            t.read(0.5)
            t.shot("ai-list", "Complete with AI with a request", quiet=False)
            t.key("tab", quiet=False)
            t.until("Send SQL and schema to AI", quiet=False)
            t.read(0.8)
            t.shot("ai-consent", "Allow this connection", quiet=False)
            t.key("tab", quiet=False)
            t.read(0.8)
            t.key("enter", quiet=False)
            t.until("Tab Accept", quiet=False)
            t.read(1)
            t.shot("ai-completion", "Tab Accept", quiet=False)


def commands(painter):
    with sqln(painter) as t:
        open_editor(t, ORDERS)
        t.key("^w")
        t.shot("panel-commands", "Toggle the explorer")
        t.key("esc")
        t.key("^w", " ")
        t.shot("editor-commands", "Suggestions")
        t.key("esc")
        t.key("^f")
        t.paste("total")
        t.shot("editor-find", "Replace:")
        t.key("esc")
        t.key("^w", "N")
        t.shot("rename-console", "Rename console")
        t.key("esc")
        t.key("^p")
        t.paste("autoRefresh")
        t.key("enter")
        t.shot("auto-refresh", "Auto-refresh is off")
        t.key("esc")
        t.key("^w", "m")
        t.key("f5")
        t.until("11 rows")
        t.shot("manual-transaction", "Manual")
    with sqln(painter) as t:
        open_editor(t, "SELECT * FROM orders;\nSELECT * FROM missing;")
        t.key("f5")
        t.shot("run-error", "missing")
    with sqln(painter, preferences={"keyboardMode": "vim"}) as t:
        open_editor(t, ORDERS)
        t.key("esc")
        t.shot("vim-mode", "NORMAL")
    with sqln(painter, rows=24) as t:
        open_editor(t, "SELECT '{\"a\": 1, \"b\": [1, 2]}' AS j, 2 AS k;")
        t.key("f5")
        t.until("1 row")
        t.key("^w", "j")
        t.key("enter")
        t.shot("value-json", "row 1")


def table_tools(painter):
    with sqln(painter) as t:
        t.key("^w", "h")
        t.key("^w", "tab")
        t.shot("explorer-commands", "ER diagram")
        t.key("esc")
        open_schema(t)
        t.key("/")
        t.key(*list("cust"))
        t.shot("explorer-filter", "customers")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("^w", "h")
        t.key("g")
        t.shot("generate-sql", "Generate SQL")
        t.key("esc")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("^f")
        t.paste("paid")
        t.shot("grid-find", "1 of 8")
        t.key("esc")
        t.key("F")
        t.shot("follow-key", "Follow a key")
        t.key("esc")
        t.key("+")
        t.shot("column-filter", "\"status\" = 'paid'")
        t.key("n")
        t.shot("new-row", "Apply changes")
        t.key("esc")
    with sqln(painter) as t:
        open_orders_table(t)
        t.key("^w", "v")
        t.shot("compare-dialog", "Removals as statements")
        t.key("esc")


def help_pages(painter):
    """The topics of the `F1` guide that a screen without a server can show."""
    # The place of the topic in the guide, its title, and the name of the image.
    pages = [
        (7, "8. Read Kafka", "help-kafka"),
        (8, "9. Query Prometheus", "help-prometheus"),
        (9, "10. Completion", "help-ai"),
        (10, "11. MCP", "help-mcp"),
    ]
    with sqln(painter, rows=32) as t:
        # `Tab` opens the next page of the guide.
        for place, title, name in pages:
            t.key("f1")
            t.key(*(["tab"] * place), quiet=False)
            t.shot(name, title, quiet=False)
            t.key("esc")


def command_line(painter):
    with sqln(painter, rows=34, columns=96, command=["help", "execute"]) as t:
        t.read(1)
        t.shot("cli-help", "run SQL without the terminal interface")
    with sqln(painter, rows=20, columns=96, command=["describe", "store.db", "orders"]) as t:
        t.until("customer_id", quiet=False)
        t.read(1)
        t.shot("cli-describe", "Foreign keys")
    with sqln(
        painter, rows=14, columns=96,
        command=["store.db", "--execute", "SELECT status, count(*) AS n FROM orders"
                 " GROUP BY status", "--output", "csv"],
    ) as t:
        t.until("status", quiet=False)
        t.read(1)
        t.shot("cli-execute", "csv")


SCENARIOS = {
    scenario.__name__: scenario
    for scenario in [
        home,
        console,
        chart_view,
        loki_tail,
        editor,
        table,
        table_tools,
        help_pages,
        commands,
        ai_completion,
        command_line,
        import_file,
        settings,
        connection_form,
        prometheus,
        loki,
        loki_server_count,
        mongodb,
        prometheus_form,
        loki_form,
        elasticsearch,
        elasticsearch_form,
        mongodb_form,
        cassandra_form,
        kafka_form,
        redis,
        cassandra,
        kafka,
        mcp,
    ]
}


def differs(image, old):
    """Returns true when the screen of the image changed. The signatures compare the
    screens, so other fonts do not change an image. An old image without a signature
    compares by its bytes."""
    if not old.exists():
        return True
    before = screen_of(old)
    if before is None:
        return image.read_bytes() != old.read_bytes()
    return screen_of(image) != before


def run_scenario(name):
    """Runs a scenario into its own folder, so the images of the other scenarios stay
    when it fails. A failure names the scenario and its last shot."""
    global scenario_output
    scenario_output = OUTPUT / name
    scenario_output.mkdir(parents=True)
    Terminal.last_shot = None
    try:
        # A painter for each process, because a process cannot send its fonts to another one.
        SCENARIOS[name](Painter())
    except BaseException as error:
        shot = Terminal.last_shot
        where = f"after the shot {shot}" if shot else "before the first shot"
        raise SystemExit(f"Scenario {name} failed {where}: {error}") from None


def main(names):
    unknown = [name for name in names if name not in SCENARIOS]
    if unknown:
        raise SystemExit(f"Unknown scenario: {', '.join(unknown)}. Use: {', '.join(SCENARIOS)}.")
    for folder in (WORK, OUTPUT, SHEETS):
        shutil.rmtree(folder, ignore_errors=True)
    for folder in (WORK, OUTPUT):
        folder.mkdir(parents=True)
    selected = names or list(SCENARIOS)
    # Processes, not threads, because each scenario forks a pseudo-terminal.
    failed = {}
    with ProcessPoolExecutor(max_workers=len(selected)) as pool:
        runs = {name: pool.submit(run_scenario, name) for name in selected}
        for name, run in runs.items():
            try:
                run.result()
            except BaseException as error:
                failed[name] = error
    # Only the images of the scenarios that passed change docs/images.
    passed = [name for name in selected if name not in failed]
    images = sorted((image for name in passed for image in (OUTPUT / name).glob("*.png")),
                    key=lambda image: image.name)
    changed = [image for image in images if differs(image, IMAGES / image.name)]
    for image in changed:
        shutil.copy(image, IMAGES)
    write_sheets(images, SHEETS)
    print(f"{len(images)} images written. Sheets: {SHEETS.relative_to(ROOT)}.")
    print(f"{len(changed)} images changed in docs/images.")
    for image in changed:
        print(f"  docs/images/{image.name}")
    if failed:
        for error in failed.values():
            print(error, file=sys.stderr)
        raise SystemExit(f"{len(failed)} of {len(selected)} scenarios failed: "
                         f"{', '.join(failed)}. The other scenarios updated docs/images.")
    # A part of the scenarios cannot show which images have no scenario.
    if not names:
        unused = sorted({p.name for p in IMAGES.glob("*.png")} - {p.name for p in images})
        if unused:
            raise SystemExit(f"No scenario writes these images: {', '.join(unused)}")
    # A document shows each image, so a reader finds every screen.
    texts = [ROOT / "README.md", *(ROOT / "docs").glob("*.md")]
    linked = " ".join(text.read_text() for text in texts)
    unlinked = sorted(p.name for p in IMAGES.glob("*.png") if p.name not in linked)
    if unlinked:
        raise SystemExit(f"No document shows these images: {', '.join(unlinked)}. "
                         "Show each image in README.md or a document of docs/.")


if __name__ == "__main__":
    main(sys.argv[1:])
