# Settings

Press `Ctrl+W ,` to open Settings. The palette also finds each field: type its name, such as `row cap`.

## Scopes

The **Scope** field at the top chooses the file that you edit.

| Scope | File | Use |
|---|---|---|
| Global | `~/.config/sqln/config.json` | Your defaults |
| Project | `<project>/.sqln/config.json` | Rules of one project |

Built-in defaults apply first, then global values, then project values.
A field shows where its value comes from: `Default: …` or `from global: …`.
Choose the default choice, or clear a text field, to remove the value from the scope.
Settings writes nothing before **Save**. `Ctrl+S` saves from each field. `Esc` cancels.

| Key | Effect |
|---|---|
| `Up`, `Down` | Change section from the list. Change field elsewhere. |
| `Tab`, `Shift+Tab` | Next or previous field. |
| `Left`, `Right` | Change a `< choice >`. |

## General

![General section of Settings](images/settings-general.png)

| Field | Values | Default | `config.json` key | Effect |
|---|---|---|---|---|
| **Keyboard** | Conventional, Vim | Conventional | `keyboardMode` | Editor and navigation keys. |
| **Reopen tabs** | On, Off | On | `reopenTabs` | Opens the tabs of the last session at start. |
| **Pin sessions** | On, Off | Off | `pinSessions` | A console keeps its session between runs from the moment it receives a connection, as with `pinSession`. The pool keeps one place free, so with a pool of 5 at most 4 consoles of a connection pin, and a pool of 1 pins none. |
| **Query history** | On, Off | On | `queryHistory` | Saves statements to `history.jsonl`. |
| **Audit log** | On, Off | Off | `auditProduction` | Writes each statement of a production connection to `audit.jsonl`. See [Security](SECURITY.md#audit-log-of-production-connections). |
| **Production rows** | 0 or more | 1000 | `productionRowLimit` | A write of rows (`INSERT`, `UPDATE`, `DELETE`, `MERGE`, `REPLACE`) on a production connection in autocommit runs in a transaction. Above this count of changed rows, a console or an agent run asks Commit or Rollback; `--execute` rolls back and fails. `0` turns it off. A plan with its own `BEGIN`, `COMMIT`, or MySQL DDL gets no limit. |
| **Bell seconds** | 0 or more | 10 | `bellAfterSeconds` | A run of this time or more rings the bell. `0` turns it off. |

## Editor

![Editor section of Settings](images/settings-editor.png)

| Field | Values | Default | `config.json` key | Effect |
|---|---|---|---|---|
| **Autocomplete** | Tab, Enter, Tab and Enter | Tab | `suggestionKeys` (`tab`, `enter`, `both`) | The key that accepts a suggestion. |
| **Undo (MiB)** | 1 or more | 64 | `undoLimitBytes` (bytes) | Undo memory of each console in conventional mode. |

## Results

![Results section of Settings](images/settings-results.png)

| Field | Values | Default | `config.json` key | Effect |
|---|---|---|---|---|
| **Page size** | 1 or more | 100 | `pageSize` | Rows of one table page. |
| **Row cap** | 1 or more | 1000 | `rowCap` | Most rows that a console result loads. |
| **Limit in SQL** | On, Off | On | `capInSql` | Adds `LIMIT` to plain reads without a limit. |
| **Kafka max scan** | 1 or more | 100000 | `maxScan` | `SCAN` of a Kafka read without one. A connection can replace it. |
| **Data (MiB)** | 1 or more | 256 | `gridBudgetBytes` (bytes) | Memory for loaded results. |
| **Format JSON** | On, Off | On | `formatJson` | Opens JSON values formatted. |
| **Time charts** | On, Off | On | `chartAutoOpen` | Opens a Prometheus or Loki range result as a chart. `V` switches to the grid. |
| **Chart numbers** | 1 234.5, 1,234.5, 1.234,5, 1234.5 | 1 234.5 | `chartNumbers` (`thin-space`, `comma`, `dot`, `plain`) | The separator of the digit groups in the full numbers of a chart: the bar values, the cursor line, and the SVG picture. The axes keep the `k` and `M` suffixes. `Ctrl+C` copies a point without separators. |
| **System commands** | On, Off | Off | `showSystemCommands` | Shows internal and shared commands in **Messages**. |
| **Header sort** | Memory, Database | Memory | `headerSort` (`memory`, `database`) | What a click on a column header of the console or table grid does. **Memory** orders the loaded rows and runs no SQL. **Database** reads the table again with `ORDER BY`, or runs the console query again inside `SELECT * FROM (…) sqln_sort ORDER BY …`. Two columns with the same name refuse the order. |

## Appearance

![Appearance section of Settings](images/settings-appearance.png)

| Field | Values | Default | `config.json` key |
|---|---|---|---|
| **Default theme** | See below | Auto | `theme` |
| **Explorer side** | Left, Right | Left | `explorerSide` (`left`, `right`) |

A connection can use its own theme. See [Connections](CONNECTIONS.md#options).

**Built-in themes:** `auto`, `astrodark`, `ansi`, `tokyo-night`, `catppuccin-mocha`, `catppuccin-latte`, `gruvbox`, `nord`, `dracula`, `one-dark`, `monokai`, `solarized-dark`, `solarized-light`, `github-dark`, `rose-pine`, `high-contrast`, `high-contrast-light`, `everforest`, `kanagawa`, `night-owl`, `rose-pine-dawn`, `everforest-light`, and `ember`.
`auto` follows the terminal. `ansi` uses the terminal colors. The other themes need a truecolor terminal.
Set `NO_COLOR=1` to remove colors.

### Custom themes

Select **New theme** to copy a base palette. Then change the colors, each in the form `#RRGGBB`.

- The name gives an id of lowercase letters, numbers, and `-`, up to 64 characters.
- The id cannot be a built-in theme or an existing theme.
- Each theme is one file: `themes/<id>.json` in the scope folder.
- You cannot delete a theme that the settings or a connection use.
- SQLN warns about low contrast.

### Icons

The form has no field for the symbol set. Set it in `config.json`:

```json
{ "version": 1, "preferences": { "icons": "nerd" } }
```

The values are `unicode` (default) and `nerd`. `nerd` needs a Nerd Font.
Do not replace your file with this example. Add the key to your file.

## MCP

![MCP section of Settings](images/settings-mcp.png)

| Field | Values | Default | `config.json` key |
|---|---|---|---|
| **MCP** | On, Off | On | `mcp` |
| **Default access** | Ask, Propose, Direct, Full | Ask | `mcpDefaultAccess` |
| **Max access** | Propose, Direct, Full | Full | `mcpMaxAccess` |
| **Remember clients** | On, Off | On | `mcpRememberClients` |

See [Local MCP assistant](MCP.md#mcp-settings) for each access level.

## Autocomplete (AI)

This section configures AI completion. Local suggestions do not need it.

![Autocomplete section of Settings](images/settings-autocomplete.png)

| Field | Default | Rules |
|---|---|---|
| **Enabled** | Off | |
| **Provider** | Inherited | **Custom** lets you edit the fields of this scope. |
| **Model** | Empty | Required. |
| **Endpoint** | OpenRouter | A base URL or a full completion URL. |
| **Key source** | None | None, System vault, or Key file. |
| **Key file** | Empty | The path of the key file, up to 64 KiB. |
| **New vault key** | Empty | **System vault** needs a key. **Save** writes it to the vault. |
| **Context tokens** | 32768 | At least output tokens + 2048. At most 1048576. |
| **Output tokens** | 1024 | 16 to 4096. |
| **Timeout seconds** | 60 | 1 to 600. |
| **Reasoning effort** | Disabled | Disabled, None, Low, Medium, or High. |
| **Max simultaneous** | 3 | 1 to 9. Answers that wait at once in one console. |
| **Test** | | Checks the endpoint. |

See [AI completion](AI_COMPLETION.md) for consent and privacy.

## Shortcuts

![Shortcuts section of Settings with each command and its keys](images/settings-shortcuts.png)

**Key mode** selects the keyboard mode to edit: Conventional or Vim. Each mode has its own shortcuts.
The list shows each command and its keys. Select a command to record a new key sequence, to remove it, or to restore it.
SQLN blocks **Save** while two commands share a key.
See [Keyboard reference](KEYMAP.md#configuration) for the steps.

## Files and folders

The global folder is `$XDG_CONFIG_HOME/sqln`, or `~/.config/sqln`. `XDG_CONFIG_HOME` must be an absolute path.
SQLN looks for the nearest `.sqln` folder from the current folder upward. Use `--project <folder>` to choose one.

| File | Content |
|---|---|
| `config.json` | Connections and preferences |
| `consoles/<id>.sql`, `consoles/<id>.json` | Console text and data |
| `themes/<id>.json` | Custom themes |
| `workspace.json` | Open tabs, cursor, scroll, and layout |
| `locks/` | Locks for several instances |
| `history.jsonl` (global) | Query history |
| `profiles.jsonl` (global) | Time and plan of each statement, with **Query history** on |
| `trust.json` (global) | Trusted destinations and project paths |
| `credentials.json` (global) | Plain text passwords, only if you allowed it |

Project `config.json` files and consoles can enter Git. Review them before you share a project.
Press `Ctrl+W r` to read the configuration again.
SQLN reports an invalid file with its position. It also refuses to save over a change from another program.

The dialogs for export and import remember their last choices in the global `preferences.export` and `preferences.import` keys.
