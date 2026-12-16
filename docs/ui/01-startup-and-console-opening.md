# 1. Startup and console opening

The home screen groups **Connect to a database** and **Open saved work**.
Connection tasks include adding a connection, opening a console when the selected row supports it, and opening a SQL file.
Without connections, it shows **Add a connection before opening SQL files**.
Saved work uses separate entries for consoles of the selected connection and scripts without a connection.
The screen shows effective shortcuts. A palette shortcut followed by `→` means to choose the named command there.
Opening a SQL file keeps the existing connection choice and Copy/Link question. It runs no SQL.
A short area removes the logo and header spacing before task rows. Startup and restore conditions stay unchanged.

If `.sqln/` is not found in the current directory or the upper ones, ask about its creation.
Accept creates the project in the current directory. Refuse keeps only the global scope.

```text
┌─ Create project ────────────────────────────────────┐
│ No .sqln/ folder was found.                          │
│ Create a project in the current directory?           │
│                                                      │
│ [Create project]  [Use only global settings]         │
└──────────────────────────────────────────────────────┘
```

At startup, the application reopens the tabs of the last session, in the same order and with the same active tab.
The **Reopen tabs** option of the Settings dialog (`reopenTabs` in `config.json`) turns that off. The default is on.

`sqln file.db`, `sqln data.parquet`, and `sqln postgres://user@host/database` open a connection for this session only.
In that case, the saved tabs do not open, the **Create project** question does not appear, and nothing goes to the files.
A data file (CSV, TSV, JSON, JSON Lines, or Parquet) opens a DuckDB database in memory with a view of the file. A text file can have a `.gz` or `.zst` suffix.

A `duckdb:<url>` target opens in the same way. If it needs an extension download, SQLN shows **Network file** with **Cancel** and **Download**. For HTTP and HTTPS, the dialog also shows the size if known and offers **Copy the file**. The status shows copy progress. **Stop** cancels the copy.
`sqln -c <name>` opens the saved tabs, and then opens or selects a console of the connection, as `Enter` in the explorer does. It runs no SQL.
With `--read-only`, the status bar starts with `<name> is read-only in this session. Start without --read-only to write.` The connection form keeps the saved value.
The project uses the list of its `workspace.json`. Without a project, the application uses the global list.
No tab runs SQL or opens a connection at startup.
A console without text does not come back, because it has no file. A tab whose connection left the form also does not come back.
A console that another instance uses stays closed, and the file list does not change at exit.

Current implementation: `n` in the navigator opens a list over the screen, with the title `Consoles of <connection> · <scope>`.
The first line, **+ New console**, creates a console. The other lines show the name, the age of the last change, and the `(open)` mark.
The list has no search field and no buttons. `Enter` picks, `Delete` removes, and `Esc` cancels.
`s` in the navigator opens the **Scripts without a connection** list, which also shows the scope of each script.

```text
┌─ Connections ───────┬─ Consoles of app (local) ──────────────┐
│ app (local)         │ Search: [                             ]│
│ app (global)        │                                        │
│ warehouse           │ console-1                today, 10:30  │
│                     │ investigate-orders       yesterday, 16:20 │
│                     │                                        │
│                     │ [Open]  [Create new console]           │
└─────────────────────┴────────────────────────────────────────┘
```

The search field and the time presentation are design proposals.
The filtering by connection and the reuse offer are already defined.

Opening an already open console selects its existing tab.
Creating another console generates an automatic name, which can change later.
`Ctrl+W N` renames the current console; the list also offers the action.
Refuse empty or repeated names in the same connection, without changing identity, files, connection, or scope.

`Ctrl+W a` opens the connection change or attach of the console.
Block during an execution or an open transaction.
Show the current connection, the new connection, and the destination folder before the confirmation.
Save before the change; a failure cancels the change.
Keep text, name, cursor, scroll, and the Messages history; clear results and database or schema selection.
Do not run or convert the SQL automatically.

