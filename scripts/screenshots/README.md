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
| `loki_tail` | `loki-tail` at 80×24 |
| `editor` | `autocomplete`, `parameters`, `confirm-no-where`, `history`, `help` |
| `table` | `table-*`, `value-editor`, `pending-edits`, `review-changes`, `er-diagram`, `column-profile`, `bar-chart` |
| `import_file` | `import-*` |
| `settings` | `settings-*` |
| `connection_form` | `connection-*` |
| `prometheus` | `prometheus-explorer`, `prometheus-range`, `prometheus-range-bar`, `prometheus-rest` |
| `loki` | `loki-explorer`, `loki-logs`, `loki-metric` |
| `prometheus_form` | `prometheus-form-*` |
| `loki_form` | `loki-form-*` |
| `elasticsearch` | `elasticsearch-explorer`, `elasticsearch-search`, `elasticsearch-sql` |
| `elasticsearch_form` | `elasticsearch-form-*` |
| `mongodb_form` | `mongodb-form-*` |
| `cassandra_form` | `cassandra-form-*` |
| `kafka_form` | `kafka-form-*` |

The command does these steps:

1. It builds the debug binary of SQLN.
2. It makes a Python environment in `target/screenshots/venv` with the packages of `requirements.txt`.
3. It runs the scenarios in parallel, one process for each. Each one runs SQLN in a pseudo-terminal, sends keys, and draws the screen into PNG files.
4. It copies the changed files to `docs/images` when all the scenarios pass.
5. It writes sheets with the images side by side into `target/screenshots/sheets`.
6. It prints the list of the images that changed.

Each start of SQLN uses a new folder in `target/screenshots/work` and an empty home folder. Your configuration does not change.
Most scenarios use a SQLite project from `seed.sql`. The Prometheus, Loki, and Elasticsearch scenarios use a local fixture that serves fixed answers, and the form scenarios use no server.

## Requirements

- macOS or Linux.
- The font **JetBrainsMonoNL Nerd Font Mono**, regular and bold. The script looks for it in `~/Library/Fonts`, `~/.local/share/fonts`, `~/.fonts`, and `/usr/share/fonts`, at any depth. `SCREENSHOT_FONT_DIR` names another folder, which comes first.
- Fonts for the symbols that the main font does not have. On macOS, the system fonts have them. On Linux, the script uses DejaVu Sans Mono and Noto Sans Mono, Symbols, Symbols 2, and Math when they exist. `SCREENSHOT_OTHER_FONTS` replaces that list with font paths separated by `:`.
- `python3` with the `venv` module.
- A network connection for the first run, to install the Python packages.

## Check the result

The longest scenario sets the time of a run. A file changes only when its screen changes.
Other symbol fonts draw some symbols with other pixels, so a run on Linux can change images whose screen is the same. Keep the images of one system, or check each changed image.
For that, `CLOCK` in `terminal.py` replaces the run durations and the dates of export file names with fixed texts.
A new version changes `home.png`.

1. Run `make screenshots`.
2. Open each image that the command lists as changed.
3. For a general check, open the sheets in `target/screenshots/sheets`.
4. Check that the text of the documents agrees with the image.

If a scenario fails, the command prints the text that it waits for and the screen. No file of `docs/images` changes.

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

No image shows server sessions, lock waits, or schema compare. These screens need a database server.
