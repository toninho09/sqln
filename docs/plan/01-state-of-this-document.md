# 1. State of this document

This document records the exploration and current functional rules.
Later approved decisions in [DECISIONS.md](../DECISIONS.md) replace earlier rules on the same subject.
Dated test results below remain historical records, not results for the current working tree.

- **Defined:** decision confirmed in the conversation.
- **Proposed:** technical or functional recommendation not yet confirmed.
- **Pending:** decision that needs to happen before the corresponding implementation.

## Current state

- The design, the navigation, the architecture, and the decisions of the project are complete.
- The technical tests ran before the implementation. [docs/RESULTS.md](../RESULTS.md) records their results: 109 tests passed with real databases.
- The local Git repository exists.
- The product implementation was authorized on 2026-10-30.
- The application works with SQLite, DuckDB, PostgreSQL, MySQL, Redis, Valkey, Kafka, Databricks, ClickHouse, and libSQL, with several consoles and several connections.
- The navigator, the tabs, the dividers, the key map, and the connection form exist.
- The table view exists, with pages, the `WHERE` and `ORDER BY` bar, sorting, and stop.
- The configuration and the saving exist: global and project `config.json`, automatic saving of the consoles, and reopening.
- The credential preparation uses `creds` and `trust` before execution, catalog, pages, and connection test.
- The interface asks for the password and trust and allows saving into the vault by explicit choice.
- Without that choice, the password stays in the session only. `Secret`, text fields, and passwords use `zeroize` when the values are dropped.
- The code of all phases is implemented. "What is missing for the release" lists what depends on third parties or a real environment.
- The user did a manual test on 2026-10-30. The record has neither the terminal nor what the test covered.

## What is implemented

| Area | Content | Rules |
|---|---|---|
| Editor | Conventional and Vim modes, selection, undo, search, replace, ANSI highlight, and `NO_COLOR` | Section 5 |
| Autocomplete | Schemas, tables, views, columns on demand, aliases, CTEs, built-in types, functions with signatures, and keywords | Section 6 |
| SQL analysis | Tokenizer per dialect, statement separation, `DELIMITER`, and statement classes | Sections 9 and 14 |
| Connectors | SQLite, PostgreSQL, MySQL, and Redis/Valkey, with URI, verified TLS, and client certificate; PostgreSQL and MySQL also have keepalive | Sections 3 and 14 |
| Pool | Limit, queue, wait cancellation, cleaning, idle expiry, discard, and lost connection replacement | Section 7 |
| Execution | Statement, selection, script, cap, deadline, stop, indicators, and error position | Sections 7 and 9 |
| Transactions | Autocommit, manual mode, commit, rollback, confirmations, SQL control, and unknown state | Section 8 |
| Grid | Tabs, **Messages**, selection, TSV, detail, budget, search, width, and tab close | Section 10 |
| Terminal | Restore at exit and on panic, mouse, paste, and small terminal warning | Section 5 |
| Interface | Several consoles in tabs, navigator, dividers, bar buttons, database or schema selector, and help per panel | Sections 5, 6, and 7 |
| Exit | Questions in order for each console, with each answer applied at once | Section 8 |
| Key map | Actions per region, multi-key sequences, Settings recorder, and `keymap` rules from `config.json` | `docs/KEYMAP.md` |
| Table view | Table or view tab, **Load more**, `WHERE` and `ORDER BY` bar with autocomplete, header sorting, stop, budget, and pool | Section 10 |
| Connection form | Form and URI, test, edit, removal, names per scope, global or project scope, SQL limit, TLS suggestion, and `foreign_keys` | Sections 3 and 11 |
| Folders and configuration | Global folder and project `.sqln/` folder, `--project`, creation question, `config.json`, precedence, error with file and position, **Reload**, and external change warning | Section 11 |
| Console saving | `.sql` and `.json` files per console, save 500 ms after the last edit, `Ctrl+S`, atomic write, failure with alert, close confirmation, and file lock | Section 12 |
| Saved consoles | List when asking for a console, reopening with cursor and scroll, choice per file on a change outside SQLN, scripts without connection, attach, and delete | Section 12 |
| Local state | `workspace.json` with cursor, scroll, and layout, outside Git | Section 11 |
| Capabilities | Each connector declares transactions, database or schema choice, SQL filter and pending changes in the table tab, named parameters, and the single-session limit | Section 3 |
| Credentials | First use, trust, masked password, session, vault, authorized plain text, migration, refused password with suspension, and separate deletion | Sections 3 and 13 |
| Consoles | Rename with `Ctrl+W N` and in the list; change the connection with `Ctrl+W a` | Section 12 |
| Settings | `Ctrl+W ,` dialog per scope, with inherited values and removal of a project definition | Section 11 |
| Tabs | Consoles and tables in the opening order; closing the last console with an open table does not create another | Section 10 |
| Operation | `--log`, shutdown signals, panic report, and binary without the example catalog | Sections 5 and 6 |
| Appearance | The built-in themes of `docs/UI.md`, per-connection theme and icon, Unicode or Nerd Font symbols, status bar, panel titles, scroll bars, and windows with a rounded border | Section 5 and `docs/DECISIONS.md` |
| Discovery | `Ctrl+W` menu, command palette with `Ctrl+P`, and welcome screen | Section 5 and `docs/KEYMAP.md` |
| Command-line target | `sqln file.db` and `sqln postgres://...`, with the connection only in the session | `docs/DECISIONS.md` |
| Run protection | Question before `UPDATE` or `DELETE` without `WHERE`, `PROD` badge, and confirmation in production | `docs/DECISIONS.md` |
| Formatter | `Ctrl+W f` on the selection or the statement under the cursor, with token check | `docs/DECISIONS.md` |
| History | Global `history.jsonl`, window with `Ctrl+W H`, secret filter, and option in Settings | `docs/DECISIONS.md` |
| Row window | `r` key in the grid, with the row vertical and row change through the arrows | `docs/DECISIONS.md` |
| JSON in the detail | Readable shape, `f` key, and **Format JSON** option in Settings | `docs/DECISIONS.md` |
| Comment | `Ctrl+W /` and `Ctrl+/` on the selection or the cursor line | `docs/DECISIONS.md` |
| Row count | `c` key in the table grid, with `COUNT(*)` on demand | `docs/DECISIONS.md` |
| Tree filter | `/` in the navigator, in the in-memory catalogs, without opening connections | `docs/DECISIONS.md` and `docs/KEYMAP.md` |
| Database notices | PostgreSQL `NOTICE` and MySQL notices in **Messages**, with `Messages (n)` | `docs/DECISIONS.md` |
| Production on Redis | Question before a command outside the read list | `docs/DECISIONS.md` |
| Bell at the end | BEL after `bellAfterSeconds`, with a default of 10 s | `docs/DECISIONS.md` |
| Transaction age | Minutes in the status line and error color from 5 min | `docs/DECISIONS.md` |
| SQL generation | `g` lists templates in the navigator, and `y` copies the name | `docs/DECISIONS.md` and `docs/KEYMAP.md` |
| File explorer | `Ctrl+O` or the `...` button in the path fields, with filter, hidden files, and **Use this folder** | `docs/DECISIONS.md` |
| `JOIN` by key | Suggestion after `ON`, with the keys read together with the columns | `docs/DECISIONS.md` |
| Objects and DDL | Groups for routines, sequences, triggers, and types; DDL in a new console without execution | `docs/DECISIONS.md` |
| Key navigation | `F` follows outgoing and incoming foreign keys from a table row | `docs/DECISIONS.md` |
| Query plans and sessions | Plan tree, server sessions, and confirmed query cancellation or session termination | `docs/DECISIONS.md` |
| Compare | Structure and data compare across SQL connections, with a sync script that does not run automatically | `docs/DECISIONS.md` |
| Import | CSV, TSV, JSON, and JSON Lines into existing tables, with mapping, preview, and failure modes | `docs/DECISIONS.md` |
| Export | CSV, TSV, JSON, JSON Lines, and SQL inserts, with explicit file confirmation | `docs/DECISIONS.md` |
| Command history | Per-console Messages history in memory, separate from query history and diagnostic logs | `docs/DECISIONS.md` |
| Visible schemas | Connection field with a searchable server list; the current schema always stays visible | `docs/DECISIONS.md` |
| Home | Closing the last tab shows the home screen; the Quit button uses the normal exit questions | `docs/DECISIONS.md` |

## Implemented credential base

Date: 2026-10-31. The code of the phase is complete. A repeat of the Secret Service on a real Linux desktop remains.

- `crates/store/src/creds.rs`: identity by scope, ID, engine, address, user, and TLS context; session cache; vault reading, writing, and deletion.
- `SystemVault`: `keyring-core`, Keychain on macOS, and Secret Service on Linux, without changing the default store of the process.
- `Credentials`: a save failure keeps the password in the session; `save_verified` writes and compares the read to support migration.
- `crates/store/src/trust.rs`: confirmations in the global `trust.json`, with the canonical paths of the projects and a lock between writers.
- An invalid or unreadable trust file returns an error, without authorizing access or overwriting the content.
- `Secret` and the form texts erase their buffers with `zeroize` when the values are dropped.
- The reload does not keep the password when the destination or the resolved TLS context changes.
- Writes of `config.json` and `trust.json` use exclusive temporaries and permission `0600` on Unix.

Second increment:

- `src/app/auth.rs` prepares the saved connections before it sends execution, catalog, columns, page, or test to the connector.
- `Stored::credential` defines the password retrieval. `none` allows passwordless authentication; `session` asks for the password; `vault` reads the vault.
- Imported destinations and new project paths need confirmation before the credential read.
- A local form skips the destination question, but it does not implicitly authorize reuse on a new project path.
- `crates/ui/src/ui/prompt.rs` shows the masked password, with save unchecked, conventional keyboard, Vim, paste, and mouse.
- The form offers **Session only** and **System vault**. A test does not write the typed password or replace the password of the saved connection.
- Vault failures offer cancel, explicit retry, and session use, without plain-text storage.
- When saving a requested password, the file receives only the `vault` reference, never the secret.
- The blocking calls use `Manager::spawn_blocking`, with one operation at a time, off the interface thread.
- Cancellation, definition change, or form change invalidates old responses. Jobs cancelled in the queue do not touch the vault.
- The execution keeps the SQL and the revision captured before the wait. An edit does not change the SQL sent and does not receive wrong marks.

Third increment:

- `ConnectError::password_refused` tells the refusal apart: `28P01` on PostgreSQL, `1045` and `1698` on MySQL. Network, TLS, and other errors stay out.
- `ExecEvent::PasswordRefused` arrives once per password. A new password passes `test_connection` before any write.
- After the second refusal, automatic reads stop, and each explicit action opens the password prompt.
- The refusal happens at session open, before the SQL. The first refusal does not repeat the execution; an action requested during the suspension continues after the accepted password.
- `PlainFile` keeps `credentials.json`. The file refuses a link, an open permission, and invalid content, without overwriting.
- `Credentials::lookup` follows the order of section 13. A `session` reference only touches the vault when the file has a password.
- `is_absent` recognizes only the responses confirmed on Linux. Only `Absent` and `Unsupported` offer plain text.
- With a vault available, a password only in `credentials.json` opens the migration: confirmation, write, check, and optional removal.
- The `p` key in the navigator erases the saved password. The removal of a connection offers that deletion separately, with **Keep password** as initial focus.

The real vault test needs explicit authorization; the common tests use an in-memory vault.

## What is missing for the release

All items below depend on third parties, a real environment, or user credentials.

| Item | Situation |
|---|---|
| Secret Service on a real desktop | The container does not cover a desktop session nor the real unlock dialog |
| Publishing | `Cargo.toml` permits publishing. Package availability and name checks need external confirmation |
| Binaries | The workflow builds Linux and macOS archives, and publishes a GitHub Release on `v*` tags. Signing and notarization remain absent |
| Audit | The security and license audit of the dependencies is missing |
| Manual checks | The section "Checks without a result" lists the tests on real terminals and networks |

## Technical debt

The items below do not block the release.

| Item | Situation | Details |
|---|---|---|
| Vim undo memory | EdTUI keeps full-text entries without a memory cap. Conventional undo uses `undoLimitBytes`, 64 MiB by default | `docs/ARCHITECTURE.md`, section "Known editor limit" |

## Checks without a result

These points have code, but no recorded test confirmed the behavior.
The manual test of 2026-10-30 does not close these items, because its details were not recorded.

- Application in iTerm, Terminal.app, and Linux terminals.
- Console lock on a network disk or another file system that is not local.
- Mouse in a real terminal, with clicks, double click on a table, header click, divider drag, and column drag.
- `Ctrl+P` and `Ctrl+W :` in iTerm. The PTY test delivered the byte of `Ctrl+P`, but the `keytest` did not record that key.
- `Ctrl+/` in iTerm and Linux terminals. The PTY test confirmed the byte `0x1F` and the shape `CSI 47;5u`, but not a real keyboard.
- `astrodark` theme and Unicode symbols in iTerm with the Monaco font.
- Nerd Font symbols in a terminal with that font. The test checks only the width of each symbol.
- System clipboard and OSC 52.
- Connection through a Unix socket.
- Operating system CA and certificate with an IP.
- Keepalive with a real network failure.

## Validation of the real vaults

Date: 2026-10-31.

- **macOS:** login Keychain on this machine and a throwaway Keychain in a temporary `HOME` folder.
- **Linux:** `rust:1.98-slim-bookworm` container, `arm64`, with D-Bus and `gnome-keyring`. It does not represent a desktop session.
- **Values:** one test credential only, without real secrets. The login Keychain ended without items of the `sqln` service.
- **Without a window session:** the scenario is simulated with `SecKeychainSetUserInteractionAllowed`, not with a real SSH session.

| System | Scenario | Read | Write | Delete |
|---|---|---|---|---|
| macOS | Login Keychain, `native_vault_round_trip` | Passed | Passed | Passed |
| macOS | Unlocked throwaway Keychain | No item and with item | Passed | With item and without item |
| macOS | Locked, without a window session | `Failed`, `-25293` | `Failed`, `-25293` | Removes the item |
| macOS | Locked, **Cancel** in the dialog | `Failed`, `-128` | Not tested | Not tested |
| macOS | Item of another application, without a window session | `Failed`, `-25293` | `Failed`, `-25299` | `NoAccess`, `-25244` |
| macOS | Item of another application, **Deny** in the dialog | `Failed`, `-128` | Not tested | Not tested |
| macOS | Keychain file removed, without a window session | No item | `Failed`, `-25308` | No item |
| macOS | Without a default Keychain | `Failed`, `-25307` | `Failed`, `-25307` | `Failed`, `-25307` |
| Linux | Without a session bus | `Absent` | `Absent` | `Absent` |
| Linux | Bus without Secret Service | `Absent` | `Absent` | `Absent` |
| Linux | Service without the `login` collection | No item | `NoAccess` | No item |
| Linux | Unlocked collection | No item and with item | Passed | With item and without item |
| Linux | Locked collection, without a screen for the dialog | `NoAccess` | `NoAccess` | `NoAccess` |

Before this validation, `Absent` never happened on a real service.
`is_absent` now recognizes only the responses confirmed on Linux.
No result of this table authorizes plain text on macOS.
The Linux desktop session, with a real dialog, stays without a result.

## Check of the complete implementation

Date: 2026-10-31.

| Check | Result |
|---|---|
| `cargo test --tests` on macOS | 803 passed and 6 ignored, with real PostgreSQL 18 and MySQL 8.4 |
| `cargo test --tests` on Linux | 804 passed and 6 ignored, in an `arm64` container, without databases: the server tests print `skipped` |
| Clippy | `-D warnings`, no warnings on macOS and Linux |
| Refused password | `tests/refused.rs` on real PostgreSQL and MySQL: classification, new password, suspension, and vault protection |
| Binary in a PTY | `SIGTERM`, `SIGHUP`, and `SIGINT` write the text, restore the screen, and exit with code 0; `--log` has no SQL; no example catalog |
| Injected defects | 15 critical rules: 13 detected. The other 2 fall on a second protection: file permission and script hash |
| Key and frame with 50,000 rows, in release | 21 to 24 ms in five rounds; the goal is 50 ms. The previous `HEAD` measures the same |
| Key with 255 MiB loaded, in release | 0.1 ms; the goal is 50 ms |
| Key in the navigator with 20,000 tables | Below the goal in the five rounds |
| Write of a 50,000-line script | 21 to 31 ms in the main loop; the goal is 50 ms |
| Panic report | `write_panic_report` has a test. The hook and the write after a real panic did not run |
| TLS of the real databases | Not enabled; `SQLN_TEST_TLS` was not set |

Under heavy CPU load, `the_row_cap_ends_a_large_read_soon_and_the_session_stays_usable` can pass the 5 s limit.
That test measures wall-clock time. It passes with the machine without that load.

## Check of the second credential increment

Date: 2026-10-31.

| Check | Result |
|---|---|
| `cargo test --tests` | 740 passed and 5 ignored, with real PostgreSQL 18 and MySQL 8.4 |
| Credential integration | 28 tests in `tests/auth.rs`, including a query with the simulated vault password on real PostgreSQL |
| Preparation safety | No TCP before authorization; cancellation, old response, copied project, write failure, and reference failure |
| Interface | Mask, paste, mouse, explicit choice, and edit while the simulated vault waits |
| Clippy | `cargo clippy --all-targets -- -D warnings`, no warnings |
| Real vault and TLS | Not run; the native test stays ignored and `SQLN_TEST_TLS` was not set |
| LSP | Does not start: the `rust-analyzer` component is missing from the local toolchain |

## Check of the first credential increment

Date: 2026-10-31.

| Check | Result |
|---|---|
| `cargo test --tests` | 712 passed and 5 ignored, with real PostgreSQL 18 and MySQL 8.4 |
| New credential tests | 38 passed: 36 in tests/credentials.rs and 2 in src/creds.rs (paths of that date; now `tests/auth/` and `crates/store/src/creds.rs`) |
| Real vault | The `native_vault_round_trip` test stays ignored by default; it did not run |
| TLS of the real databases | Not enabled in this increment; `SQLN_TEST_TLS` was not set |
| Clippy | `cargo clippy --all-targets -- -D warnings`, no warnings |
| LSP | Does not start: the `rust-analyzer` component is missing from the local toolchain |
| Terminals and performance | Not repeated in this increment |

