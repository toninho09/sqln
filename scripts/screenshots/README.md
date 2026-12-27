# Screenshots of the documentation

`make screenshots` writes each image of `docs/images`. Run it from the repository root.

To write only some images, set `S` to one scenario or more:

```sh
make screenshots S=settings
make screenshots S="table console"
```

| Scenario | Images |
|---|---|
| `home` | `home` |
| `console` | `query-console`, `command-palette`, `query-plan`, `export-dialog`, `row-view`, `copy-as` |
| `chart_view` | `chart-view`, `chart-panel`, `chart-bars` |
| `loki_tail` | `loki-tail` at 80×24 |
| `editor` | `autocomplete`, `parameters`, `confirm-no-where`, `history`, `help` |
| `table` | `table-*`, `column-format`, `value-editor`, `pending-edits`, `review-changes`, `er-diagram`, `column-profile`, `bar-chart` |
| `table_tools` | `explorer-commands`, `explorer-filter`, `generate-sql`, `grid-find`, `follow-key`, `column-filter`, `new-row`, `compare-dialog` |
| `commands` | `panel-commands`, `editor-commands`, `editor-find`, `rename-console`, `auto-refresh`, `manual-transaction`, `run-error`, `vim-mode`, `value-json` |
| `ai_completion` | `ai-list`, `ai-consent`, `ai-completion`, with the local fixture `ai_fixture.py` |
| `command_line` | `cli-help`, `cli-describe`, `cli-execute`, without the interface |
| `help_pages` | `help-kafka`, `help-prometheus`, `help-ai`, `help-mcp`: the topics of the `F1` guide, with no server |
| `import_file` | `import-*` |
| `settings` | `settings-*` |
| `connection_form` | `connection-*` |
| `prometheus` | `prometheus-explorer`, `prometheus-range`, `prometheus-range-bar`, `prometheus-bar`, `prometheus-rest` |
| `loki` | `loki-explorer`, `loki-logs`, `loki-volume`, `loki-metric`, `trust-dialog` |
| `loki_server_count` | `loki-server-count` |
| `prometheus_form` | `prometheus-form-*` |
| `loki_form` | `loki-form-*` |
| `elasticsearch` | `elasticsearch-explorer`, `elasticsearch-search`, `elasticsearch-sql` |
| `elasticsearch_form` | `elasticsearch-form-*` |
| `mongodb` | `mongodb-explorer`, `mongodb-find`, `mongodb-aggregate`, `mongodb-table`, `mongodb-where`: a local server that answers the wire protocol of MongoDB (`mongodb_fixture.py`) |
| `mongodb_form` | `mongodb-form-*` |
| `cassandra_form` | `cassandra-form-*` |
| `kafka_form` | `kafka-form-*` |
| `redis` | `redis-explorer`, `redis-grid`, `redis-live`: a local server that answers the RESP protocol (`redis_fixture.py`) |
| `cassandra` | `cassandra-grid`: the CQL grid of the `demo` keyspace of the Cassandra service |
| `kafka` | `kafka-explorer`: the `events.` folder of twelve topics; `kafka-grid`: a finite read of the `orders` topic of the Kafka service |
| `mcp` | `mcp-access`: the access card of an MCP request, with a local MCP client |

The command does these steps:

1. It builds the debug binary of SQLN.
2. It makes a Python environment in `target/screenshots/venv` with the packages of `requirements.txt`.
3. It runs the scenarios in parallel, one process for each. Each one runs SQLN in a pseudo-terminal, sends keys, and draws the screen into PNG files.
4. It copies the changed files to `docs/images` when all the scenarios pass.
5. It writes sheets with the images side by side into `target/screenshots/sheets`.
6. It prints the list of the images that changed.

Each start of SQLN uses a new folder in `target/screenshots/work` and an empty home folder. Your configuration does not change.
Most scenarios use a SQLite project from `seed.sql`. The Prometheus, Loki, Elasticsearch, Redis, and MongoDB scenarios use a local fixture that serves fixed answers, and the form scenarios use no server. The Cassandra and Kafka scenarios use the Docker services of `compose.test.yaml`; start them with `docker compose -f compose.test.yaml up -d cassandra kafka` before the run.
The scenarios of the command line run SQLN without the interface in a shell that prints the command line first. The process ends, so their scenarios wait for the end of the output, not for a quiet screen.

## Requirements

- macOS or Linux.
- The font **JetBrainsMonoNL Nerd Font Mono**, regular and bold. The script looks for it in `~/Library/Fonts`, `~/.local/share/fonts`, `~/.fonts`, and `/usr/share/fonts`, at any depth. `SCREENSHOT_FONT_DIR` names another folder, which comes first.
- Fonts for the symbols that the main font does not have. On macOS, the system fonts have them. On Linux, the script uses DejaVu Sans Mono and Noto Sans Mono, Symbols, Symbols 2, and Math when they exist. `SCREENSHOT_OTHER_FONTS` replaces that list with font paths separated by `:`.
- `python3` with the `venv` module.
- A network connection for the first run, to install the Python packages.

## Check the result

The longest scenario sets the time of a run. A file changes only when its screen changes.
Each image holds a signature of its screen in a PNG text field, `sqln-screen`: a hash of the text, the colors, and the styles of the cells. The run compares the signatures, not the pixels, so other fonts do not change an image whose screen is the same. An image without a signature compares by its bytes, and its first run on another system can change it. After that run, the image holds a signature.
For that, `CLOCK` in `terminal.py` replaces the run durations and the dates of export file names with fixed texts.
A new version changes `home.png`.

1. Run `make screenshots`.
2. Open each image that the command lists as changed.
3. For a general check, open the sheets in `target/screenshots/sheets`.
4. Check that the text of the documents agrees with the image.

If a scenario fails, the command prints the scenario, its last shot, the text that it waits for, and the screen. The images of that scenario do not change; the images of the other scenarios change as usual.

## Add or change an image

1. Change or add a scenario in `run.py`.
2. Call `t.shot(name, expect)`. The command waits for the text `expect`, then for a screen that does not change.
   Make `expect` a text that shows only after the keys have their effect.
   When a later key needs the result of a slow action, such as a run or a connection, call `t.until(text)` first.
   Do not add a fixed pause. For a live screen with a clock, use `quiet=False` and wait for the live result text.
3. Add a new function to `SCENARIOS`, and its row to the table of scenarios.
4. If the screen shows another text that changes with the clock, add it to `CLOCK`.
5. Link the image in a document. Remove an image from `docs/images` when no scenario writes it.

Do not type a full path of your computer in a scenario. It shows in the image.

## Limits

No image shows a server session, a lock wait, the result of a data compare, or a schema compare. These screens need a database server.
The compare image shows its dialog on one SQLite project only.
Kafka and Cassandra have no local fixture: their guides show the connection forms, and Kafka also the topic of the guide. The screens of their results need a server.

## Landing page

The terminals of the landing page `site/index.html` are not images. `make tapes` runs SQLN and records its screens into `site/landing`. Run it when a change makes a tape stale, and also after a new theme.

```sh
make tapes
make tapes S="hero redis"
```

| Tape | Shows |
|---|---|
| `hero` | The query of the demo shop, its results, its chart, and the keys that the visitor can press |
| `write` | The completion of a join and of a column, and a parameter |
| `see` | A color scale on a column, the profile of a column, and the row window |
| `change` | Two edits, their review, and the commit |
| `understand` | The ER diagram, the structure of a table, and a query plan |
| `production` | The questions of a production connection, only in the theme `ember` |
| `redis`, `mongodb`, `elasticsearch`, `prometheus`, `loki` | A query on the server fixture of each database |
| `agents` | The access request of an MCP client, and the user who allows it |

Each tape runs one time for each built-in theme, because the page can wear all of them. The text of the screens must be the same in all the themes: a text that changes with the clock needs a line in `CLOCK`. The command also writes `themes.css` from the source of the themes, and the two fonts with only the characters that the page shows. Do not edit these files.

To change a tape, edit its function in `tapes.py`. `take.press(key, text)` sends a key, waits for the text, and records the screen. `mark` names the button of the page that jumps to that screen, `hold` is its time, and `focus` is the part that a small screen shows.

`make docs-serve` shows the result. The page takes the version of the binaries from `Cargo.toml`. The image `card.png` for shared links is a capture of the page, 1200×630, made by hand.

## MongoDB server

`mongodb_server()` of `mongodb_fixture.py` answers the wire protocol of MongoDB without a server. Each server starts with a copy of the `shop` database of the file, with the collections `customers` and `orders`. A write changes that copy until the scenario closes the server.

| The server answers | With |
|---|---|
| The handshake and the heartbeats | `hello`, `isMaster`, `ping` |
| The catalog | `listDatabases`, `listCollections`, `listIndexes`, `dbStats` |
| A read | `find` with `filter`, `sort`, `skip`, `limit`, and `projection`; `aggregate`; `count`; `distinct` |
| A write | `insert`, `update`, `delete`, `createIndexes`, `dropIndexes`, `create`, `drop`, `dropDatabase` |

A filter takes an equality, the operators `$eq`, `$ne`, `$gt`, `$gte`, `$lt`, `$lte`, `$in`, `$nin`, `$exists`, `$regex` with `$options`, `$all`, `$size`, `$elemMatch`, `$mod`, and `$not`, written as `/pattern/flags` or as `{$regex: …}`, and the joins `$and`, `$or`, and `$nor`. A pipeline takes the stages `$match`, `$group` with `$sum`, `$avg`, `$min`, and `$max`, `$sort`, `$skip`, `$limit`, `$count`, and `$project`. An update takes `$set`, `$unset`, `$inc`, `$mul`, and `$rename`, as operators or as a pipeline, and a document that replaces the whole document.

A command, an operator, a stage, or an update without an answer gets `CommandNotFound`, so an image never shows a wrong result. To find the command that the driver sends, set `SQLN_MONGODB_LOG` to a file: the server writes each command there. For example, `db.orders.countDocuments({status: "paid"})` sends an `aggregate` with `$match` and `$group`, not a `count`.

```python
with mongodb_server() as port:
    connection = {"name": "shop", "kind": "mongodb", "host": "127.0.0.1", "port": port, "database": "shop"}
    with sqln(painter, connection=connection) as t:
        trust_destination(t, "Consoles")
        t.key("down", "down", "right")
        t.until("orders")
        t.shot("mongodb-explorer", "document")
```

The images of `docs/MONGODB.md` use this server. To change the data of a new image, add it to `COLLECTIONS` of the fixture, then run `make screenshots S=mongodb`.
After a full run, the command fails when a document does not show an image, and when no scenario writes one.
