# 8. Complementary sketches

## Open manual transaction

The **Messages** tab keeps the command history of each open console in memory.
It shows the commands sent to the database, their results, notices, and errors.
A new execution replaces result grids, but it keeps this history.
A disconnect or a connection change also keeps the history and its connection labels.
Closing the console or the application discards it. SQLN does not save this history.

Commands include the effective SQL, with added limits and EXPLAIN prefixes, and parameters shown separately.
Internal commands include metadata reads, context, transaction control, cleanup, and health checks.
Operations without SQL show their technical names. Redis arguments use safe byte escapes.
Authentication and operations hidden inside drivers do not enter the history.
Import operations do not enter the history, including their setup and cleanup.

Commands of a console stay in that console, even while another tab is active.
Shared operations go only to the active SQL console of the same connection.
The destination stays fixed from the start of the operation. Without a matching console, SQLN discards the shared record.
Settings > Results > **System commands** (`showSystemCommands`) controls the visibility of Internal and Shared records.
The default is Off. The setting applies to existing records after Save, without deleting them or stopping capture.
Hidden records still use the history budget. The global and project scopes use the same precedence as other settings.
SQL from the editor and its errors stay visible.

Messages shows each command as a compact block, without a box.
The heading shows the command number, connection, and origin, with a separator rule.
SQL uses the same syntax styles as the editor, with the dialect of the recorded command.
Blank rows separate the heading, SQL, and result.
The result line combines the status, row count when available, and execution time in milliseconds.
Success, warning, error, and interrupted results have different marks and styles.
Notices and other details stay below the result. SQL keeps its syntax colors after an error.
Plain themes use text marks, and narrow views wrap the blocks without changing the SQL.

```text
── #24 · app_db · User ─────────────────

SELECT id, name
FROM users;

✓ Completed · 12 rows · 8.420 ms
```

Each completed or interrupted command keeps its execution time, including after text truncation.
The clock starts after the start record enters the event queue and stops before the completion record enters it.
Pool waiting and delivery of those history events do not enter the command time.

Internal records do not select the Messages tab or increase its warning count.
The warning count continues to describe the current execution.

Each console has a 10 MiB history budget, including stored text and record structures.
SQLN removes the oldest complete records when needed and shows a removal marker.
A command too large for one record has an explicit truncation marker; the database still receives its full text.
The view follows new records only while the scroll is at the end.
Reading older records keeps the current position, unless those records leave the budget.
With the pointer over Messages, the mouse wheel or touchpad scrolls three rows per event, without a click first.
This does not move the editor or change keyboard focus. Horizontal wheel events do not move Messages.
The scroll stops at each edge, and reversing the wheel moves it immediately.
Returning to the end resumes following new records.

```text
┌─ console-1 ──────────────────────────────────────────────┐
│ Schema: [public]                                         │
│ [Run] [Whole script] [Stop script]                       │
│ Mode: [Manual] · Open transaction · [Commit] [Rollback]  │
├──────────────────────────────────────────────────────────┤
│ 1 ✓ UPDATE users SET active = false WHERE id = 7;        │
├──────────────────────────────────────────────────────────┤
│ Messages                                                 │
│ 1 row changed. Transaction not confirmed yet.            │
└──────────────────────────────────────────────────────────┘
```

## Pool wait

**Stop script** cancels the wait without sending SQL to the database.

```text
┌─ console-2 ──────────────────────────────────────────────┐
│ Waiting for connection · Pool busy: 5/5                  │
│ The SQL has not reached the database yet.                │
│ [Stop script]                                            │
└──────────────────────────────────────────────────────────┘
```

## Cancellation

The first sketch shows the 5-second wait for the statement response.
The second appears only with an open transaction.

```text
┌─ Stop script ────────────────────────────────────────────┐
│ Cancellation sent. Waiting for the database response.    │
│ Time: 3 of 5 seconds                                     │
└──────────────────────────────────────────────────────────┘
```

```text
┌─ Close connection ───────────────────────────────────────┐
│ The database did not answer the cancellation.            │
│ Closing the connection ends the open transaction.        │
│ The uncommitted changes will be lost.                    │
│                                                          │
│ [Close connection]  [Keep waiting]                       │
└──────────────────────────────────────────────────────────┘
```

## Budget exhausted

In the consoles, the budget ends the read like the row cap.
In the table view, **Load more** stays unavailable until space exists.

```text
┌─ Grid data ──────────────────────────────────────────────┐
│ Budget reached: 256/256 MiB                              │
│ The loaded rows were kept.                               │
│ Close tabs or raise the limit to load more rows.         │
└──────────────────────────────────────────────────────────┘
```

## SQLite form

If the file does not exist, ask before creating it.

```text
┌─ Connection ─────────────────────────────────────────────┐
│ Type:         [SQLite]                                   │
│ Name:         [local]                                    │
│ Scope:        [Project]  (can change to Global)          │
│ File:         [data/app.db]                              │
│ foreign_keys: [SQLite default]                           │
│ Lock:         deadline [5] seconds                       │
│ Pool:         [5]                                        │
│                                                          │
│ [Test connection]  [Save]  [Cancel]                      │
└──────────────────────────────────────────────────────────┘
```

## URI input

A password in the URI follows the credential rules and does not stay in the project configuration.

```text
┌─ Connection ─────────────────────────────────────────────┐
│ Type:    [PostgreSQL]                                    │
│ Name:    [app]                                           │
│ Scope:   [Project]  (can change to Global)               │
│ Input:   [URI]                                           │
│ URI:     [postgres://app_user@db.example.test/app_db]    │
│                                                          │
│ [Test connection]  [Save]  [Cancel]                      │
└──────────────────────────────────────────────────────────┘
```

## Edit of a connected connection

Access data, TLS, and the pool limit need a disconnect.

```text
┌─ Edit connection: app (local) ───────────────────────────┐
│ This connection is connected.                            │
│ Disconnect to change access, TLS, or the pool limit.     │
│                                                          │
│ Name: [app]                                              │
│                                                          │
│ [Disconnect]  [Save name]  [Cancel]                      │
└──────────────────────────────────────────────────────────┘
```

## Destination confirmation

This question appears before the first connection to a destination on this machine, according to section 3 of the plan.
Show destination, user, and TLS; start with focus on **Cancel**.
The confirmation already exists in the code. A new path can show **Confirm project path**.
Cancel prevents sending the operation that awaits those credentials.

```text
┌─ Confirm destination ────────────────────────────────────┐
│ Host:    db.example.test                                 │
│ Port:    5432                                            │
│ User:    app_user                                        │
│ TLS:     Verify certificate                              │
│                                                          │
│ [Confirm]  [Cancel]                                      │
└──────────────────────────────────────────────────────────┘
```

A connection with **Run before connecting** asks before the first run of the command, and again when its text or the project folder changes. A command that the form saved also asks.

```text
┌─ Confirm command ────────────────────────────────────────────────────┐
│ app                                                                  │
│ PostgreSQL app_user@db.internal:5432 · auto TLS                      │
│ Confirm this destination before SQLN sends credentials. A new        │
│ project path also needs confirmation.                                │
│ SQLN runs this command on your computer before it connects. Trust it │
│ only if you know it.                                                 │
│ Command: ssh -N -L $SQLN_LOCAL_PORT:$SQLN_HOST:$SQLN_PORT bastion    │
│                                                                      │
│ [Cancel]  [Trust command]                                            │
└──────────────────────────────────────────────────────────────────────┘
```

## Password prompt

Start with session-only use, with the save option unchecked.
The option text changes according to the vault.
Without a vault, the option says that the global storage uses **plain text** and needs authorization.
A locked vault or a vault with an error does not allow that alternative.

```text
┌─ Password: app (local) ──────────────────────────────────┐
│ User:    app_user                                        │
│ Password:  [••••••••]                                    │
│                                                          │
│ [ ] Save in the system vault                             │
│                                                          │
│ [Connect]  [Cancel]                                      │
└──────────────────────────────────────────────────────────┘
```

## Scripts without a connection

The execution stays blocked until the choice and confirmation of a connection.

```text
┌─ Scripts without a connection ───────────────────────────┐
│ investigate-orders         yesterday, 16:20              │
│ monthly-report             10/12, 09:15                  │
│                                                          │
│ [Open]  [Attach to a connection]                         │
└──────────────────────────────────────────────────────────┘
```

