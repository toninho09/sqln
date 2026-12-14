# SQLN — Architecture

<!-- Agents: this file is only the index. Each section is a file in docs/architecture/; read the file of the section you need. -->

## State of this document

**Defined:** this document is approved.
It details the architecture of the [plan](INITIAL_PLAN.md).
The connector signature below is a summary, not the complete trait. See `crates/session/src/connector/mod.rs` for the contract.
The facts about the drivers come from [RESULTS](RESULTS.md).

## Sections

| Section | File | Contents |
|---|---|---|
| 1. Overview | [architecture/01-overview.md](architecture/01-overview.md) | The project is a Cargo workspace. |
| 2. Crates and modules | [architecture/02-crates-and-modules.md](architecture/02-crates-and-modules.md) | Each crate depends only on the crates below it in this graph. |
| 2. Crates and modules (part 2) | [architecture/02-crates-and-modules-2.md](architecture/02-crates-and-modules-2.md) | Commands without the interface, Local assistant operations, Inline review, AI SQL completion, Local syntax diagnostics, Files and saving, Credential preparation. |
| 2. Crates and modules (part 3) | [architecture/02-crates-and-modules-3.md](architecture/02-crates-and-modules-3.md) | Table tab, Grid editing, Undo history, Known editor limit, Editor frame, Result rows, Loaded-result analysis. |
| 3. Concurrency | [architecture/03-concurrency.md](architecture/03-concurrency.md) | Rules, Main loop, Why an actor per connection, Old events. |
| 4. Connector contract | [architecture/04-connector-contract.md](architecture/04-connector-contract.md) | Command before a connection. |
| 4. Connector contract (part 2) | [architecture/04-connector-contract-2.md](architecture/04-connector-contract-2.md) | Dialects. |
| 5. Script execution | [architecture/05-script-execution.md](architecture/05-script-execution.md) | Row cap, Interruption, Continuous statements. |
| 6. Own pool | [architecture/06-own-pool.md](architecture/06-own-pool.md) | Each connection definition has a pool, with this state. |
| 7. States | [architecture/07-states.md](architecture/07-states.md) | The interface refuses **Disconnect** and removal before it sends the command, while a console of the connection has an execution or a transaction. |
| 8. Files | [architecture/08-files.md](architecture/08-files.md) | `config.json`, Console metadata, Local state, File list. |
| 9. Credential reference | [architecture/09-credential-reference.md](architecture/09-credential-reference.md) | Refused password. |
| 10. Recovery flows | [architecture/10-recovery-flows.md](architecture/10-recovery-flows.md) | File write, Unexpected shutdown, Password write failure, Migration to the vault, Attaching a script without connection, Project moved or copied, Connection loss. |
