# Decisions — Credentials

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

## The password command — 2026-12-13

The owner chose a command that gives the token, instead of an SDK for each cloud.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Source of the token | A command whose output is the password, run at each new session of the pool (`passwordCommand`) | AWS SDK, Azure SDK, GCP SDK in SQLN | No new dependency; the cloud tool of the user already holds the sign-in |
| Engines | PostgreSQL and MySQL | All network engines | Only the SQL servers take a short token as the password |
| Storage | No password for the connection: no vault, no session cache, no password question | Cache the token | The token expires in minutes |
| Trust | The command needs the same confirmation as the command before the connection, with the text `password: <command>` | A new trust list | One rule for the commands that SQLN runs |
| With `preConnect` | Refused | Allow both | The tunnel stays open for all sessions, and the token changes at each session |
| Output | One line, 16 KiB at most, 60 seconds; nothing goes to a log | Longer limits | A token is short, and the output is a secret |

## Trust for the command before a connection — 2026-12-02

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Who | Global and project connections can have the command | Global only | User choice |
| Confirmation | SQLN shows the command and asks before its first run, and again when its text or the project folder changes. Also for a command that the form saved | Trust a local form | User choice. The command runs on the computer of the user |
| Batch | The confirmation uses the terminal. `--yes` does not authorize it | `--yes` authorizes | The same rule as the destination |

Implementation notes: `trust.json` gets the optional list `commands`: connection id, project folder, and text. A file without a confirmed command keeps the old format.

## State of the credential delivery

The code implements the credential phase, with authorized plain text, migration, refused password, and separate deletion.
Keychain and Secret Service in a container are validated; the Secret Service still needs a repeat on a real Linux desktop.
The [vault validation](../plan/01-state-of-this-document.md#validation-of-the-real-vaults) records the native checks and pending desktop validation.
The tests with an in-memory vault and real databases do not replace that native validation.
The missing-vault criterion comes from the validation: only responses confirmed on Linux, never on macOS.

## Credentials and editor — 2026-10-31

**Defined:** the user approves these points after reading the code.
The approval closes the decisions, but does not declare the changes as implemented.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Keychain | Validate on this machine, with the user present | Postpone | Plain text depends on that validation |
| Secret Service | Linux container now and a real desktop before the release | Real desktop only | The container covers missing service, lock, and common operations, but not a desktop session |
| Plain-text password | `credentials.json` in the global folder, with `0600`, per identity, for both scopes | `password` in the global `config.json` and a section for project connections | `config.json` stays without secrets, and both scopes use one format |
| End of the suspension | Each explicit action opens the password prompt; an accepted password or the connection edit ends the suspension | Only **Disconnect** or edit | Executions and catalog stop insisting, without an extra step for the user |
| Undo limit | Small fork of `edtui` through `[patch]`; at release, send to the original project or publish under another name | Copy the code into `src/`; own history | The change stays in `Stack`; the copy brings 10,169 third-party lines, and the own history is fragile |
