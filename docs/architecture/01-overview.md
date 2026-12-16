# 1. Overview

The project is a Cargo workspace. Its crates form a graph without cycles. See [Crates and modules](02-crates-and-modules.md).
The interface runs on the main thread and never waits for the database.
Each console has its own task, owner of the reserved session. This document calls that task an actor.
The execution manager keeps one pool per connection, and all connections use a single runtime and a single event channel.

```text
Main thread                        Tokio runtime
┌─────────────────────┐  Command   ┌───────────────────────────┐
│ Terminal events     │ ─────────▶ │ Execution manager         │
│ Key router          │            │  ├── Script runner        │
│ Application state   │ ◀───────── │  └── Pool per definition  │
│ Drawing             │  Event     │       └── Connection actor│
└─────────────────────┘            └───────────────────────────┘
                                     Own thread: rusqlite
```

