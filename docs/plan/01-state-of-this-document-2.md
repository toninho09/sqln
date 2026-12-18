# 1. State of this document (part 2)

## Previous check of configuration and saving

Date: 2026-10-31.

| Check | Result |
|---|---|
| Automated tests | 674 passed, with the real databases |
| Tests with real databases | 64 of the tests above, on PostgreSQL 18 and MySQL 8.4 |
| Simulated real terminal | The 116 checks of an earlier phase did not run again. This phase had one round in a PTY with the binary: project question, saved console, local state, and reopening |
| Lock between processes | In a PTY, a test process saw the console lock while SQLN ran, and saw the lock free after `kill -9` |
| Key with 255 MiB loaded | 0.18 to 0.57 ms; the goal is 50 ms |
| Key in the navigator with 20,000 tables | 0.65 to 1.1 ms; the goal is 50 ms |
| Write of a 50,000-line script | 24 ms in the main loop; the goal is 50 ms |
| Key and frame with 50,000 lines in the editor | 38 to 56 ms in three rounds. This test does not use code of this phase, and the variation comes from the machine load |
| Injected defects in configuration and saving | 47 of 47 detected, after strengthening three tests |
| Clippy | No warnings |

## How to run

```sh
cargo run                                 # uses the global and project configuration
cargo run -- --project ../store           # uses the project of that folder
cargo run -- data.db                      # opens a SQLite file for this session only
cargo run -- postgres://ana@host/store    # opens a URI for this session only
cargo run -- --log sqln.log               # records events, without SQL or values
cargo run -- --dialect sqlite             # development option
cargo test --tests                        # tests
cargo test --release --test latency -- --nocapture
```

The connections and the preferences stay in `config.json`, in the global folder (`~/.config/sqln/` or `$XDG_CONFIG_HOME/sqln/`) and in the `.sqln/` folder of the project.
Without the `.sqln/` folder, SQLN asks whether to create a project in the current directory.
Example of `config.json`, with the connections of the schema of `docs/ARCHITECTURE.md`:

```json
{
  "version": 1,
  "preferences": { "keyboardMode": "vim", "pageSize": 50 },
  "connections": [
    { "id": "6a1d4c12-7c0e-4f0b-9a55-0c2f4b6f7d10", "name": "local", "kind": "sqlite", "file": "data/app.db" }
  ]
}
```

The connection form also accepts a URI, with `sslmode=disable` or `verify-full`, `sslrootcert`, `sslcert`, and `sslkey`.
A remote host needs TLS with verification by default.
`tests/servers.rs` uses real databases; without the variables, those tests print "skipped" and pass.
To run with PostgreSQL 18 and MySQL 8.4:

```sh
docker compose -f compose.test.yaml up -d --wait
. scripts/test-env.sh && cargo test --tests
docker compose -f compose.test.yaml down
```

The real vault test stays ignored by default.
To run it, authorize the access to the vault of this machine with the command below.
It creates and removes a test credential with a random ID in the `sqln` service.

```sh
SQLN_TEST_SYSTEM_VAULT=1 cargo test -p sqln-store --test sqln_store credentials::native_vault_round_trip -- --ignored
```

The scripts below repeat the lock, denied access, absence, and error scenarios.
`scripts/test-vault-macos.sh` uses a throwaway Keychain in a temporary `HOME` folder, without touching the login Keychain.
`scripts/test-vault-linux.sh` uses a container with D-Bus and `gnome-keyring`.

```sh
sh scripts/test-vault-macos.sh            # scenarios without dialogs
sh scripts/test-vault-macos.sh --dialogs  # needs a person in the macOS dialogs
sh scripts/test-vault-linux.sh
```

The commands of the technical tests are in [docs/RESULTS.md](../RESULTS.md).

`F5` runs, `Shift+F5` runs the script, `Ctrl+W x` stops, `Ctrl+W c` closes the tab, and `Ctrl+W q` quits.
`Ctrl+S` writes the console at once, and `Ctrl+W r` reads the configuration again.
`Ctrl+W h` goes to the navigator, where `a` adds a connection, `n` opens the console list, `s` lists the scripts without connection, and `Enter` on a table opens the table view.
In the table view, `f` and `o` go to the `WHERE` and `ORDER BY` fields, `Enter` applies, `s` sorts, and `m` loads more.
`F1` shows the keys of the focused panel.
`Ctrl+W N` renames the console, `Ctrl+W a` changes the connection, and `Ctrl+W ,` opens the settings.
In the navigator, `p` erases the saved password of the connection.
The development option `--dialect` applies only to a console without a connection.

## Documents

| File | Content |
|---|---|
| [AGENTS.md](../../AGENTS.md) | Rules for agents in this repository |
| [docs/AGENT-REFERENCE.md](../AGENT-REFERENCE.md) | Details for agents: rules in detail and module map |
| [.agents/skills/](../../.agents/skills/deliver/SKILL.md) | Recipes for agents: setting, key, screen, database, command-line option, export format, text, dialect feature, bug fix, decision, screenshots, delivery (documents to update, Makefile commands, tests) |
| [INITIAL_PLAN.md](../INITIAL_PLAN.md) | Functional rules and verification scenarios |
| [docs/UI.md](../UI.md) | Screen sketches |
| [docs/KEYMAP.md](../KEYMAP.md) | Navigation, shortcuts, and key priority |
| [docs/ARCHITECTURE.md](../ARCHITECTURE.md) | Modules, concurrency, pool, files, and recovery |
| [docs/DECISIONS.md](../DECISIONS.md) | Choices and rejected alternatives |
| [docs/TOOLS.md](../TOOLS.md) | How other tools solve the same points |
| [docs/FEATURE-MAP.md](../FEATURE-MAP.md) | Feature map, with the main files of each feature |
| [docs/WHERE-TO-START.md](../WHERE-TO-START.md) | For agents: the first files and documents of each area without a skill |
| [docs/PAGINATION-VALIDATION.md](../PAGINATION-VALIDATION.md) | Verification report of the table page buttons |
| [docs/RESULTS.md](../RESULTS.md) | Results of the technical tests and how to repeat them |
| [compose.test.yaml](../../compose.test.yaml) | Throwaway databases for tests |

This document remains the reference for the functional rules.
It does not represent a complete specification to implement the whole application.

**Defined name:** `sqln`. Check the availability of that name before the release.

