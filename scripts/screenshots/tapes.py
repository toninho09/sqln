"""Records the terminals of the landing page into site/landing. Run `make tapes`.

A tape is a recorded run of SQLN: each screen, and the key that goes from one screen to
the next one. Each tape runs once for each built-in theme. The text of a screen must be the
same in all of them, so the file holds one text and the colors of each theme.

The arguments are the tapes to record. Without arguments, each tape runs.
"""

import json
import re
import sys
import threading
import time
from concurrent.futures import ProcessPoolExecutor
from contextlib import contextmanager
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

import run
from elasticsearch_fixture import elasticsearch_server
from loki_fixture import LINES, loki_server
from mongodb_fixture import mongodb_server
from prometheus_fixture import prometheus_server
from redis_fixture import redis_server
from run import McpClient, open_editor, open_schema, sqln, trust_destination
from terminal import NAMED, fix_clock, main_font

ROOT = run.ROOT
SHOP = ROOT / "src/app/demo/shop.sql"
SCHEMES = ROOT / "crates/ui/src/ui/schemes/builtin.rs"
SITE = ROOT / "site/landing"
# The theme that marks production on the page.
PRODUCTION_THEME = "ember"
# SQLN waits for the terminal most of the time, so a run needs little of a processor.
WORKERS = 16
# Shorter than the 400 ms of the syntax check, so no warning shows while the text grows.
TYPING_QUIET = 0.15
# The characters of the page itself. The tapes add their own.
PAGE_CHARACTERS = {*map(chr, range(0x20, 0x7F)), *"·×–—‘’“”…←↑→↓↵⇥⌃✓│─╭╮╰╯├┤┬┴┼█▌"}


# What the page writes beside the keys that the visitor can press.
LABELS = {
    "f5": "run", "^w j": "results", "V": "chart or grid", "up": "row", "down": "row",
    "e": "export", "r": "one row", "C": "copy as", "^p": "commands", "f1": "keys", "esc": "back",
}


def schemes():
    """Returns the colors of each built-in theme, from the source of SQLN."""
    themes = {}
    for name, body in re.findall(
        r"pub const (\w+): Scheme = Scheme \{(.*?)\n\};", SCHEMES.read_text(), re.S
    ):
        colors = dict(re.findall(r"(\w+): rgb\(0x([0-9A-F]{6})\)", body))
        themes[name.lower().replace("_", "-")] = colors
    return themes


class Take:
    """Records the screens of one run, and the keys that go from one screen to another."""

    def __init__(self, terminal, colors):
        self.t, self.colors = terminal, colors
        self.screens, self.edges, self.play, self.marks = [], [], [], {}

    def snap(self, key=None, hold=900, focus=None, play=True, mark=None):
        """Records the screen. `key` is the key that made it, `hold` its time in ms, `focus`
        the part that a small canvas shows (column, row, width, height), and `mark` the name
        of the button of the page that jumps here."""
        self.screens.append(self.screen())
        last = len(self.screens) - 1
        if key:
            self.edges.append((last - 1, key, last))
        if mark:
            self.marks[mark] = len(self.play)
        if play:
            self.play.append({"node": last, "key": key, "hold": hold, "focus": focus})

    def press(self, key, expect=None, **options):
        """Sends a key such as `f5`, or a chord such as `^w j`, and records the screen."""
        self.t.key(*key.split(" "))
        if expect:
            self.t.until(expect)
        self.snap(key, **options)

    def type(self, text, hold=60, focus=None):
        """Writes the text piece by piece, and records each screen."""
        for piece in re.findall(r"\s*\S+|\s+$", text):
            for character in piece:
                self.t.key("\r" if character == "\n" else character, quiet=False)
            self.t.settle(TYPING_QUIET)
            self.snap(hold=hold, focus=focus)

    def write(self, text, hold=60, focus=None):
        """Pastes the text piece by piece, so no list of suggestions opens."""
        for piece in re.findall(r"\s*\S+|\s+$", text):
            run.os.write(self.t.fd, f"\x1b[200~{piece}\x1b[201~".replace("\n", "\r").encode())
            self.t.read(1)
            self.t.settle(TYPING_QUIET)
            self.snap(hold=hold, focus=focus)

    def wait(self, seconds=1.2):
        """Reads for the full time, for a screen that keeps changing."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.t.read(0.05)

    def screen(self):
        screen = fix_clock(self.t.screen)
        rows = []
        for row in range(screen.lines):
            text, looks = "", []
            for column in range(screen.columns):
                cell = screen.buffer[row][column]
                if len(cell.data) != 1:
                    raise SystemExit(f"The page cannot draw the character {cell.data!r}.")
                fg = self.color(cell.fg, "text")
                bg = self.color(cell.bg, "base")
                if cell.reverse:
                    fg, bg = bg, fg
                text += cell.data
                looks.append((fg, bg, bool(cell.bold), bool(cell.underscore)))
            rows.append((text, looks))
        cursor = None if screen.cursor.hidden else (screen.cursor.x, screen.cursor.y)
        return {"rows": rows, "cursor": cursor}

    def color(self, value, default):
        value = self.colors[default] if value == "default" else NAMED.get(value, value)
        return value.lower()


SHOP_CONNECTION = {"name": "shop", "kind": "sqlite", "file": "shop.db"}

REVENUE = """SELECT date(o.ordered_at, 'start of month') AS month, p.category,
       round(sum(sum(i.quantity * p.price)) OVER year_to_date) AS revenue
FROM orders o
JOIN order_items i ON i.order_id = o.id
JOIN products p ON p.id = i.product_id
WHERE o.status <> 'cancelled' AND o.ordered_at < '2027'
GROUP BY month, p.category
WINDOW year_to_date AS (PARTITION BY p.category ORDER BY min(o.ordered_at))
ORDER BY month, p.category;"""

BEST_SELLERS = """SELECT p.name, p.category, p.price, sum(i.quantity) AS sold,
       round(sum(i.quantity * p.price), 2) AS revenue
FROM products p
JOIN order_items i ON i.product_id = p.id
GROUP BY p.id
ORDER BY revenue DESC;"""

# The parts of a screen of 110 x 28 that a small canvas shows.
EDITOR = (24, 1, 86, 12)
RESULTS = (24, 12, 86, 14)
WINDOW = (5, 4, 100, 20)


@contextmanager
def shop(theme, connection=None, **preferences):
    """Opens SQLN on the shop of `sqln --demo`."""
    connection = {**SHOP_CONNECTION, **(connection or {})}
    with sqln(None, rows=28, connection=connection, seed=SHOP,
              preferences={"theme": theme, **preferences}) as t:
        yield t, Take(t, schemes()[theme])


@contextmanager
def server(theme, connection, first, port):
    """Opens SQLN on a server fixture, with its explorer ready."""
    connection = {"host": "127.0.0.1", "port": port, **connection}
    with sqln(None, rows=28, connection=connection, preferences={"theme": theme}) as t:
        trust_destination(t, first)
        yield t, Take(t, schemes()[theme])


def open_table(t, name):
    """Opens a table of the shop. The explorer sorts the tables by name."""
    open_schema(t)
    place = ["customers", "order_items", "orders", "products"].index(name)
    t.key(*["down"] * (place + 1), "enter")
    t.until("rows loaded")


def hero(theme):
    """Writes the query of the demo, runs it, and opens its chart."""
    with shop(theme) as (t, take):
        open_editor(t)
        take.snap(hold=700, focus=EDITOR)
        take.write(REVENUE, focus=EDITOR)
        take.press("f5", "48 rows", hold=1500, focus=RESULTS)
        take.press("^w j", hold=700, focus=RESULTS, mark="ready")
        take.press("V", "4 series", hold=4200, focus=RESULTS)
        # The branches that the visitor can take.
        take.press("V", play=False)
        for key in ["down"] * 3 + ["up"] * 3:
            take.press(key, play=False)
        for key, expect in [("e", "JSON Lines"), ("r", "row 1 of 48"), ("C", "Markdown table"),
                            ("^p", "Commands"), ("f1", "Type a word to filter")]:
            take.press(key, expect, play=False)
            take.press("esc", play=False)
        return take


def write(theme):
    """Completes a join and a column, then asks for a parameter."""
    with shop(theme) as (t, take):
        open_schema(t)
        t.key("^w", "l")
        open_editor(t)
        take.snap(hold=700, focus=EDITOR)
        take.write("SELECT o.id, c.name, c.city, o.status\nFROM orders o\nJOIN ", focus=EDITOR)
        take.press("ctrl_space", hold=2200, focus=EDITOR, mark="join")
        take.press("tab", hold=1400, focus=EDITOR)
        take.write("\nWHERE c.", focus=EDITOR)
        take.press("ctrl_space", hold=2000, focus=EDITOR, mark="columns")
        take.type("ci", hold=500, focus=EDITOR)
        take.press("tab", hold=600, focus=EDITOR)
        take.write(" = :city", hold=300, focus=EDITOR)
        take.press("f5", "Parameters (", hold=1500, focus=RESULTS, mark="parameters")
        take.type("Recife", hold=700, focus=RESULTS)
        take.press("enter", hold=500, focus=RESULTS)
        take.press("f5", "rows", hold=3000, focus=RESULTS)
        return take


def see(theme):
    """Runs a query, puts a color scale on a column, and opens the profile of a column."""
    with shop(theme) as (t, take):
        open_editor(t)
        t.paste(BEST_SELLERS)
        t.settle()
        t.key("f5")
        t.until("12 rows")
        t.key("^w", "j")
        t.settle()
        take.snap(hold=1500, focus=RESULTS, mark="grid")
        for _ in range(4):
            take.press("right", hold=220, focus=RESULTS)
        take.press("M", hold=1300, focus=WINDOW)
        take.press("enter", "▇", hold=2600, focus=RESULTS, mark="scale")
        take.press("p", "Histogram", hold=3400, focus=WINDOW, mark="profile")
        take.press("esc", hold=500, focus=RESULTS)
        take.press("r", "row 1 of 12", hold=2600, focus=WINDOW, mark="row")
        take.press("esc", hold=500, focus=RESULTS)
        return take


def change(theme):
    """Edits two prices, reviews the SQL, and applies it."""
    with shop(theme) as (t, take):
        open_table(t, "products")
        take.snap(hold=1100, focus=EDITOR)
        for _ in range(3):
            take.press("right", hold=220, focus=EDITOR)
        take.press("f2", hold=900, focus=WINDOW, mark="edit")
        take.press("^a", hold=300, focus=WINDOW)
        take.type("13.90", hold=500, focus=WINDOW)
        take.press("f2", hold=1100, focus=EDITOR)
        take.press("down", hold=250, focus=EDITOR)
        take.press("f2", hold=500, focus=WINDOW)
        take.press("^a", hold=200, focus=WINDOW)
        take.type("8.50", hold=500, focus=WINDOW)
        take.press("f2", hold=1100, focus=EDITOR)
        take.press("^s", "8.50 WHERE", hold=3200, focus=WINDOW, mark="review")
        take.press("f2", hold=2600, focus=EDITOR, mark="apply")
        return take


def understand(theme):
    """Draws the ER diagram, opens the structure of a table, and the plan of a query."""
    with shop(theme) as (t, take):
        open_editor(t, BEST_SELLERS)
        t.key("^w", "h", "d")
        t.until("4 tables")
        t.key("^w", "b")
        t.settle()
        take.snap(hold=3600, focus=(0, 0, 70, 26), mark="diagram")
        take.press("i", hold=3000, focus=(0, 1, 80, 20), mark="structure")
        take.press("^w n", hold=900, focus=(0, 1, 80, 20))
        take.press("^w E", "SCAN", hold=3600, focus=(0, 1, 80, 26), mark="plan")
        return take


def production(_theme):
    """Changes too many rows on a production connection, and rolls back."""
    connection = {"name": "shop-prod", "production": True}
    with shop(PRODUCTION_THEME, connection) as (t, take):
        open_editor(t)
        take.snap(hold=700, focus=EDITOR)
        take.write("UPDATE orders\nSET status = 'open'\nWHERE status = 'shipped';", hold=90,
                   focus=EDITOR)
        take.press("f5", hold=2800, focus=WINDOW, mark="ask")
        take.press("right", hold=500, focus=WINDOW)
        take.press("enter", "Production row limit", hold=3400, focus=WINDOW, mark="limit")
        take.press("enter", hold=2800, focus=EDITOR, mark="rollback")
        return take


def redis(theme):
    with redis_server() as port, server(
            theme, {"name": "cache", "kind": "redis"}, "Consoles", port) as (t, take):
        t.key("down", "right", "down", "down", "right")
        t.until("user:1")
        t.key("^w", "l")
        ask(take, "HGETALL user:1", "4 rows")
        return take


def mongodb(theme):
    with mongodb_server() as port, server(
            theme, {"name": "shop", "kind": "mongodb", "database": "shop"}, "Consoles",
            port) as (t, take):
        t.key("down", "down", "right")
        t.until("orders")
        t.key("down", "right")
        t.until("document")
        t.key("^w", "l")
        ask(take, 'db.orders.find({"status": "paid"})', "2 rows")
        return take


def elasticsearch(theme):
    with elasticsearch_server() as port, server(
            theme, {"name": "search", "kind": "elasticsearch"}, "indices", port) as (t, take):
        t.key("down", "down", "right")
        t.until("payments")
        t.key("^w", "l")
        ask(take, 'GET /orders/_search\n{"query": {"match": {"status": "FAILED"}}, "size": 20}',
            "3 rows")
        return take


def prometheus(theme):
    with prometheus_server() as port, server(
            theme, {"name": "metrics", "kind": "prometheus"}, "metrics", port) as (t, take):
        t.key("down", "down", "right")
        t.until("http_requests_")
        t.key("^w", "l")
        ask(take, "sum by (job, status) (rate(http_requests_total[5m])) OVER 1h STEP 5m",
            "36 rows")
        return take


def loki(theme):
    with loki_server() as port, server(
            theme, {"name": "logs", "kind": "loki"}, "streams", port) as (t, take):
        t.key("down", "down", "right")
        t.until('{job="api", le')
        t.key("^w", "l")
        ask(take, '{job="api"} |= "error" OVER 1h LIMIT 500', f"{len(LINES)} rows")
        take.press("^w j", hold=400, focus=RESULTS)
        take.press("V", "counts per", hold=3600, focus=RESULTS)
        return take


def ask(take, query, answer):
    """Writes a query of a server fixture and runs it."""
    take.t.settle()
    take.snap(hold=600, focus=(0, 0, 80, 16))
    take.write(query, hold=90, focus=EDITOR)
    take.press("f5", answer, hold=3600, focus=RESULTS)


def agents(theme):
    """An MCP client asks for access, and the user allows it."""
    with shop(theme, mcp=True) as (t, take):
        client = McpClient("my-agent")
        instance = client.instance_of(t.pid)
        threading.Thread(target=client.call, daemon=True,
                         args=("request_access", {"instance_id": instance})).start()
        # The card keeps changing while the client waits.
        t.until("MCP access request", quiet=False)
        take.wait()
        take.snap(hold=2600, focus=(50, 8, 60, 20))
        t.key("^p", *"agent sessions", quiet=False)
        take.wait()
        t.key("enter", quiet=False)
        take.wait()
        t.key("enter", quiet=False)
        take.wait()
        take.snap(hold=3600, focus=(5, 6, 100, 20))
        for key, hold in (("tab", 1200), ("enter", 3200)):
            t.key(key, quiet=False)
            take.wait()
            take.snap(key, hold=hold, focus=(5, 6, 100, 20))
        client.close()
        return take


TAPES = {tape.__name__: tape for tape in [
    hero, write, see, change, understand, production, redis, mongodb, elasticsearch,
    prometheus, loki, agents]}


def record(name, theme):
    """Runs one tape in one theme. A process pool cannot send a terminal, only this data."""
    try:
        take = TAPES[name](theme)
    except (Exception, SystemExit) as error:
        raise RuntimeError(f"Tape {name} failed in the theme {theme}: {error}") from None
    return {"screens": take.screens, "edges": take.edges, "play": take.play, "marks": take.marks}


def merge(name, takes):
    """Makes one tape from its runs, one for each theme."""
    themes = list(takes)
    first = takes[themes[0]]
    for theme, take in takes.items():
        for number, (screen, other) in enumerate(zip(first["screens"], take["screens"])):
            for row, other_row in zip(screen["rows"], other["rows"]):
                if row[0] != other_row[0]:
                    raise SystemExit(f"Tape {name}: screen {number} has another text in the "
                                     f"theme {theme}:\n{row[0]}\n{other_row[0]}")
        if len(take["screens"]) != len(first["screens"]):
            raise SystemExit(f"Tape {name}: the theme {theme} has another number of screens.")
    # A style is the look of a cell in all the themes, and a row is a text with its styles.
    styles, rows, nodes, node_of = {}, {}, {}, []
    for number, screen in enumerate(first["screens"]):
        ids = []
        for line, (text, _) in enumerate(screen["rows"]):
            looks = zip(*(takes[theme]["screens"][number]["rows"][line][1] for theme in themes))
            runs = []
            for look in looks:
                style = styles.setdefault(look, len(styles))
                if runs and runs[-1] == style:
                    runs[-2] += 1
                else:
                    runs += [1, style]
            ids.append(rows.setdefault((text, tuple(runs)), len(rows)))
        node_of.append(nodes.setdefault((tuple(ids), screen["cursor"]), len(nodes)))
    keys = [{} for _ in nodes]
    for before, key, after in first["edges"]:
        if node_of[before] != node_of[after]:
            keys[node_of[before]][key] = node_of[after]
    size = first["screens"][0]["rows"]
    return {
        "columns": len(size[0][0]),
        "lines": len(size),
        "rows": [[text, runs] for text, runs in rows],
        "nodes": [{"rows": ids, "cursor": cursor, "keys": keys[number]}
                  for number, (ids, cursor) in enumerate(nodes)],
        "play": [{**step, "node": node_of[step["node"]]} for step in first["play"]],
        "marks": first["marks"],
        "labels": LABELS,
        "flags": "".join(str(look[0][2] + 2 * look[0][3]) for look in styles),
        "themes": {theme: "".join(look[at][0] + look[at][1] for look in styles)
                   for at, theme in enumerate(themes)},
    }


def write_themes(themes):
    """Writes the colors of the themes for the style sheet of the page."""
    names = [name.replace("_", "-") for name in themes["astrodark"]]
    lines = ["/* tapes.py writes this file from crates/ui/src/ui/schemes/builtin.rs. */"]
    for name, value in zip(names, themes["astrodark"].values()):
        lines.append(f'@property --{name} {{ syntax: "<color>"; inherits: true; '
                     f"initial-value: #{value.lower()}; }}")
    for theme, colors in themes.items():
        light = sum(bytes.fromhex(colors["base"])) > 3 * 128
        values = "".join(f" --{name}: #{value.lower()};" for name, value in zip(names, colors.values()))
        lines.append(f'[data-theme="{theme}"] {{ color-scheme: {"light" if light else "dark"};{values} }}')
    (SITE / "themes.css").write_text("\n".join(lines) + "\n")


def write_fonts(tapes):
    """Writes the two fonts of the page with only the characters that it shows."""
    text = PAGE_CHARACTERS | {
        character for tape in tapes.values() for row in tape["rows"] for character in row[0]}
    for style in ("Regular", "Bold"):
        # The time of the file stays the same, so a second run writes the same bytes.
        font = TTFont(main_font(style), recalcTimestamp=False)
        options = subset.Options(flavor="woff2", layout_features=[], hinting=False)
        options.drop_tables += ["PfEd"]
        subsetter = subset.Subsetter(options)
        subsetter.populate(unicodes=[ord(character) for character in text])
        subsetter.subset(font)
        font.flavor = "woff2"
        font.save(SITE / f"mono-{style.lower()}.woff2")


def main(names):
    unknown = [name for name in names if name not in TAPES]
    if unknown:
        raise SystemExit(f"Unknown tape: {', '.join(unknown)}. The tapes are: {', '.join(TAPES)}.")
    run.WORK.mkdir(parents=True, exist_ok=True)
    themes = schemes()
    page = (SITE.parent / "index.html").read_text()
    for theme in themes:
        if f'data-pick="{theme}"' not in page:
            raise SystemExit(f"site/index.html has no button for the theme {theme}.")
    file = SITE / "tapes.json"
    tapes = json.loads(file.read_text()) if names else {}
    # One process for each run, because a run forks a pseudo-terminal.
    with ProcessPoolExecutor(WORKERS, max_tasks_per_child=1) as pool:
        runs = {}
        for name in names or TAPES:
            of = [PRODUCTION_THEME] if name == "production" else themes
            runs[name] = {theme: pool.submit(record, name, theme) for theme in of}
        for name, takes in runs.items():
            try:
                tapes[name] = merge(name, {theme: take.result() for theme, take in takes.items()})
            except BaseException:
                pool.shutdown(wait=False, cancel_futures=True)
                raise
            print(f"{name}: {len(tapes[name]['nodes'])} screens")
    tapes = {name: tapes[name] for name in TAPES if name in tapes}
    file.write_text(json.dumps(tapes, ensure_ascii=False, separators=(",", ":")) + "\n")
    write_themes(themes)
    write_fonts(tapes)


if __name__ == "__main__":
    main(sys.argv[1:])
