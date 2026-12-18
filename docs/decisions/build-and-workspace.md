# Decisions — Build and workspace

<!-- Agents: newest first. List the headings with scripts/doc-section.sh --toc docs/decisions/build-and-workspace.md, then read one: scripts/doc-section.sh docs/decisions/build-and-workspace.md 'heading'. -->

Part of the [decision record](../DECISIONS.md). The rules at the top of that file apply here.

## Agent commands — 2026-12-17

The owner asked for commands that make the work of agents simpler. Agents compiled the workspace to check a document change, wrote decision anchors by hand, and missed stale documents after a change.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Document checks | `make lint-docs` runs `scripts/check-doc-paths.sh`, `scripts/check-skills.sh`, `scripts/check-doc-links.sh`, and `scripts/decisions-index.sh --check`. `make lint` runs `make lint-docs`, so the list is in one place. | Run `make lint` for a change of documents only. | `make lint` compiles the workspace for Clippy; the document checks take about 2 s. |
| New decision | `scripts/new-decision.sh <area> "<title>" [--partly "<older heading>"]` adds the section with the date of today, an empty table, and TODO lines at the top of the area file. With `--partly` it adds or extends "Partly replaced by" under the older heading, with the anchor rule of `scripts/decisions-index.sh`. Then it writes `docs/DECISIONS.md` again. | Write the section and the anchor by hand. | Agents read the area file to copy the form and wrote wrong anchors. |
| Unfilled decision | `scripts/decisions-index.sh --check` fails while a line of `docs/decisions/` starts with `TODO` or `\| TODO \|`. | No check. | `make check` catches a decision that the script added and nobody filled. |
| Stale documents | `make doc-impact [BASE=<ref>]` runs `scripts/doc-impact.sh`. It lists the documents that name a changed file, the sections of `docs/FEATURE-MAP.md` whose `Files:` line names it or its folder, and the documents of a short list of path rules (keys, settings, command line, drawing, languages, version, new file, new skill). It marks the documents that the change already edits. | A table that the agent reads and matches by hand. | The documents already name their files, so a search finds most of them; the table only keeps the rows that depend on what the change does. |
| Filters | `BASE=<ref>` compares with a branch or a commit. `PATHS="<path> ..."` keeps the changed files in these files or folders. `USER_DOCS=1` leaves out `AGENTS.md`, `docs/AGENT-REFERENCE.md`, and `.agents/skills/`. "(changed)" still looks at all the changed files. | One list for the whole tree. | A long branch lists many documents; the filters show the documents of one step or only the guides for users. |
| Advice only | `make doc-impact` never fails and is not part of `make check`. | Fail when a listed document did not change. | Many listed documents need no edit; a failure would force edits without a reason. |
| Decisions of a word | `scripts/decisions-for.sh [--list] <text>...` lists the decision sections that name a setting, a key, an action, or a word: file, heading, count of lines, "partly replaced", and the first line. The sections whose heading names the text come first | Open the area file and search in it | An area file has 30–40 KB, and a task needs one section of it. A common word such as "stop" names table rows in about 10 files; in the fifth dry run, the decision of the subject was not in the first 15 lines. |
| Decisions in doc-impact | `make doc-impact` lists the decision sections that name an action of the key catalog or a setting of the configuration that the diff changes, as "read: names" | A list of decisions in each skill | The names come from the diff, so the list stays correct without edits. |
| Repeated test | `make repeat-test F=<test> [P] [T] [N=20]` builds one time, runs the test `N` times, counts the failures, and prints the first failure | Run `make test` many times by hand | A test that failed only sometimes (the `(loading)` suffix of `tests/persist/themes.rs`) had no proof of the failure or of its fix. |
| Screenshot failures | Each scenario writes into its own folder. A failure names the scenario and its last shot; the images of the other scenarios change; the check of images without a scenario does not run after a failure | Stop at the first failure and change no image | A failure lost the images of the scenarios that passed and did not say where the keys went wrong. |

## Agent skills in .agents/skills — 2026-12-17

An agent that adds a feature read `AGENTS.md`, `docs/FEATURE-MAP.md`, `docs/AGENT-REFERENCE.md`, large decision files, and the code to find the same short list of files each time. The owner asked for recipes that make the agent read less, in a layout that pi and other harnesses find.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Folder | `.agents/skills/<name>/SKILL.md` | `.claude/skills/` only | pi, Codex, Cursor, Gemini CLI, OpenCode, and Copilot read `.agents/skills/`. |
| Claude Code | `.claude/skills` is a relative symlink to `../.agents/skills`, tracked by git | A copy of each skill | One source; Claude Code reads only `.claude/skills`. |
| Size of a skill | One skill per recipe: `add-setting`, `add-key`, `add-screen`, `add-database`, `add-cli-option`, `add-export-format`, `add-text`, `dialect-feature`, `fix-bug`, `write-decision`, `update-screenshots`, `deliver` | Two large skills by task phase | The harness loads only the skill that matches, so the agent reads one short recipe. |
| Content of a skill | Exemplar, steps with files and functions, tests, documents, decision headings, and a stop rule; `SKILL.md` at most 4 KB, more text in `references/` | Free text | The agent reads one example and the exact files, and not the area. |
| Frontmatter | Only `name` (the folder name) and `description` (at most 300 characters) | Fields of one harness | Each harness reads these two fields. |
| One source | "Decision records", "Documentation", "Makefile commands", and "Integration tests" move from `docs/AGENT-REFERENCE.md` to skills `write-decision` and `deliver`; `docs/AGENT-REFERENCE.md` keeps "Rules in detail" and "Module map", with one line for each moved section | A copy in both places | A copy goes stale. |
| Check | `scripts/check-skills.sh` in `make lint` checks the format, the symlink, that the Skills table of `AGENTS.md` lists each skill, that each skill name in `AGENTS.md` and in the skills exists, and that each symbol in backticks of a skill is in the code; `scripts/check-doc-paths.sh` checks the paths of the skills | No check | A moved file or a broken skill fails `make lint`. |
| Skill or map | A task with a skill skips `docs/WHERE-TO-START.md` and `docs/FEATURE-MAP.md`; `docs/WHERE-TO-START.md` keeps only the areas without a skill | Read the map for each task | A dry run read the 10 KB map although the skill gave the files. |
| Map | `'## Map'` of `docs/FEATURE-MAP.md` lists the number and the name of each feature; the "Files:" line of its section lists the files. `scripts/check-doc-paths.sh` fails when a row and its section heading differ | The files in the map and in each section | One place for each file list, and the map drops from 10 KB to 1.3 KB. The check keeps the map name usable to print the section. |
| Rules in detail | Interface rules in `.agents/skills/add-screen/references/interface.md`, test rules in `.agents/skills/deliver/references/tests.md`, dialect rules in skill `dialect-feature`; `docs/AGENT-REFERENCE.md` keeps architecture, execution, and safety | All rules in one 3.9 KB section | An agent reads only the rules of its area, and a skill gives them without one more document. |
| Code search | Search, also with codegraph, with the exact symbol and file names of the skill or the section; search text with `git grep -n --untracked` | Search by a description of the task or by common words; `grep -r` | A search by description in the first dry run returned about 55 KB of files that did not apply. In the second dry run, the words `grid` and `console` still returned about 20 KB of such files, and `grep -r` matched the generated files of `book/`. In the fifth dry run, the shared type `SessionSignal` (33 callers) returned about 15 KB of Kafka, tunnel, and token code; so prefer the driver type or the exact function. |
| Fix of a skill | A task that finds a wrong or missing step of a skill fixes the skill in the same change, and the final reply names it | A review of the skills at times | A dry run found missing steps in `add-setting` that only a review saw. |
| Codegraph size | Give codegraph `maxFiles` 3 or 4, and one question per call | No limit | In the second dry run, codegraph returned about 46 KB, and about 20 KB did not apply. |
| No grep -r in skills | `scripts/check-skills.sh` fails when a skill uses `grep -r` | A rule in `AGENTS.md` only | A skill is copied as it is; a wrong command repeats in each task. |
| Skill fix-bug | Steps: find the code, check the decisions with `scripts/decisions-for.sh`, write the regression test first, fix in the lowest crate, prove a flaky fix with `make repeat-test` | No skill for a bug | A bug fix is the most common task. |
| Chart view row | `docs/WHERE-TO-START.md` has a row for the chart view and the chart panel | Only the results grid row | The chart has its own files and decisions. |
| Where to start file | The table of areas and the map rule move from `AGENTS.md` to `docs/WHERE-TO-START.md`; `AGENTS.md` keeps one line to it and the code search rule | The table in `AGENTS.md` | Each agent reads all of `AGENTS.md`. In the fourth dry run, an agent with a skill read the table (about 2.5 KB) and did not use it. `AGENTS.md` goes from 7.9 KB to 5.7 KB. After the fifth dry run, the execution row names `crates/<driver>/src/`, where the cancel and the reset of each database live, and the map rule gives the `scripts/doc-section.sh` command, because `docs/FEATURE-MAP.md` has 73 KB. |

## Bench profile with thin LTO — 2026-12-16

`cargo bench` built the 4 benches and the `sqln` binary with the release profile: fat LTO and 1 codegen unit. Each link joins the full graph of 652 packages into one module, in one thread. Four links at the same time on a computer with 8 GB of RAM used 5.9 GB of swap, and each link had 22 % of the processor after 34 minutes. The user chose a `bench` profile with thin LTO.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Bench profile | `[profile.bench]` with `lto = "thin"`. `codegen-units = 1` and `strip` come from the release profile | Keep fat LTO and run the links in sequence (`cargo bench -j 1`) | The user chose a build of the benchmarks with less time and memory. A measure of `benches/` is a little different from a measure of a release build, so a document says "bench build" when it gives a number of a benchmark |
| Release profile | No change: fat LTO | Thin LTO for the release | The decision of 2026-11-20 stays |
| Latency tests | `make bench` keeps `cargo test --release` for `tests/latency.rs` | `--profile bench` | The latency tests measure the release build. They need one fat LTO link only |

## Integration tests one group at a time in the CI — 2026-12-08

The CI started all the services with their TLS endpoints at the same time, and `loki-tls` never became healthy: the wget of the Loki image is BusyBox 1.36, and its TLS handshake with the server fails. The user asked to run the tests of each group in sequence, as `make test-integration` does on the computer of a developer.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Order of the groups in the CI | `make test-integration TLS=1`: each group starts only its services with their TLS endpoints, runs its tests, and removes the services with their volumes | All the services at the same time, then `--running` | User choice. The full stack failed, and one group needs less memory |
| Readiness of Loki with TLS | The health of `loki-tls-probe`, a container of `busybox:1.37.0` whose wget asks `/ready` of `loki-tls` over TLS | A newer image of Loki; a wait in the script | The newer images have no shell and no busybox, so they need the probe too, and they change the server under test. A probe belongs to the stack: `up --wait` waits for it |

Implementation notes: `--running` stays for a run on services that the caller starts. The integration job has one step, and the script prints the last 50 lines of the logs of a group that does not start.

## Screenshot generator in the repository — 2026-12-03

The user asks to keep the generator of the documentation images, so that an agent can run it again.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Place and command | `scripts/screenshots/` and `make screenshots`, documented in `AGENTS.md` | A script outside the repository | User choice |
| Clock | The generator replaces the texts of the clock before it draws the screen | A fake clock in the application | A fake clock changes the product only for the images |
| Check and selection | Each run writes sheets of the images. `S` selects scenarios | Always run all scenarios | User choice |

Implementation notes: the generator runs the debug binary in a pseudo-terminal and draws the screen with Python packages in `target/screenshots/venv`. It needs the fonts of macOS. The CI does not run it.

## aws-lc-rs in the build for ScyllaDB — 2026-12-03

The `rustls-023` feature of the `scylla` driver turns on the default features of `rustls`, and those include `aws-lc-rs`. The driver has no TLS feature without them. This entry is an exception to the **TLS provider** row of "Libraries".

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| `aws-lc-rs` in the build | Accept it. The connector gives the driver a `ClientConfig` of `sqln_session::connector::tls`, with `ring` | A fork of the driver; the OpenSSL feature of the driver; no TLS for Cassandra | User choice. The runtime keeps one provider |

Implementation notes: with two providers in `rustls`, `ClientConfig::builder()` fails without a process provider. No code of SQLN calls it, and the `reqwest` clients use `tls_backend_preconfigured`. `mysql_async` calls it, so the MySQL connector calls `tls::install_ring` before a TLS connection.

## TLS tests one group at a time — 2026-12-03

In a Docker with 4.9 GiB of memory, the full TLS stack failed because Kafka did not become healthy. Each run of the integration script also left new volumes. The user approved the suggestions below.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| TLS on the computer of a developer | `make test-integration TLS=1` starts the TLS services of each group with the group, and creates the certificates | All services at the same time, as the CI | User choice. One group needs less memory |
| Volumes | Each group ends with `down --volumes`, as the CI does | Keep the volumes | User choice. The volumes hold only test data |

## Maintenance checks — 2026-12-02

The user approved suggestions about the build, the CI, the dialects, and the tests.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Dependency audit | `cargo-deny` checks the advisories, locally with `make audit` and in the CI | No audit | User choice |
| `RUSTSEC-2026-0543` | An exception in `deny.toml`. SQLN moves from `chrono` to `jiff` or `time` in a later change | A migration in the same change | The advisory reports no vulnerability. The arrow crates also use `chrono`, so the exception stays while they do |
| Minimum Rust version | Each manifest declares 1.99 | No declared version | An old toolchain fails with a clear message |
| Pull requests | The jobs run on a pull request only for a fork | A run for each pull request | A branch of this repository already has the run of its push |
| Dialect checks | Code outside the dialect modules matches on `Dialect::language` | Comparisons of `Dialect` values | The compiler makes a new language handle each place |
| Large test files | One folder for each large file of `tests/`, with one file for each area, in the same test target | New test targets | A test is easier to find, and the link time stays |
| Waits in tests | A test waits for a condition. A fixed time stays where the test proves that nothing happens, or where no signal exists | Fixed waits for an event | A slow machine does not make the test fail |
## Check of unused public items — 2026-11-30

The compiler does not report a `pub` item that no other crate uses, or a variant of a `pub` enum that no code builds. Removed features left such code behind. The user approved a check with a list of exceptions for the tests, and then its extension to enum variants.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Check | `scripts/check-unused-pub.sh` fails when no production code uses a `pub` function, type, constant, static, or trait. `make lint` runs it, so the CI runs it too | — | User choice |
| Enum variants | The check also fails when no production code builds a variant of a `pub` enum. A pattern and a comparison do not build a variant. An enum with `Deserialize` and a `#[default]` variant pass | Count each use of the name | A `match` names each variant, so a count of uses never finds a dead one |
| Doubt | A variant passes when its line is not clearly a pattern or a comparison | Report it | A wrong report would block correct code |
| Exceptions | `scripts/unused-pub-allow.txt` lists the items and the variants that only the tests use. An entry that the check does not need fails | Ignore each item that a test uses | Each test hook is a choice, and the list stays short |

Implementation notes: the script compares names with POSIX `awk`, without a build, and it reads the line format of rustfmt. It misses an item whose name has another use, and a dead variant in a pattern with one element on each line. It does not examine struct fields and modules. The first run on the variants found `StatementStatus::Running`, which no code built: a statement gets a status only at its end.

## Kafka filter report without a broker — 2026-11-29

The user approved a report of the Kafka filter on messages built in memory, with numbers but without a target. It replaces nothing: the latency targets stay in `tests/latency.rs`, and the other reports stay in `benches/`.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Kafka filter | `benches/kafka_filter.rs` builds 100,000 messages of 50 to 100 bytes in memory, examines each as a read does (the JSON that `needs()` allows, then the filter), prints messages per second for six rows (four filters, a baseline that only parses the value JSON, and the same filter through one blocking task per batch of 256 messages), runs in `make bench`, and never fails | A target in `tests/latency.rs` that fails; a broker in Docker | User choice. The numbers vary by machine, and the read runs out of the interface thread |
| Shared harness | `benches/measure/mod.rs` holds `Bench`, `times`, `median`, `print_row`, `scaled`, and the run rules; `hot_paths.rs` and `kafka_filter.rs` load it | A copy of the block in each bench | One place for the run count, the measure time, and the table |

## Database tests that must run — 2026-11-28

A review found database tests that the CI never ran, and tests that skipped without a word. The user approved the suggestion below.

| Point | Approved decision | Rejected | Reason |
|---|---|---|---|
| Filters and skips | The integration script and the CI fail when a filter matches no test, or when a database test skips | A green run with skipped tests | User choice |
| Read list of Elasticsearch | A test with both real servers sends each `POST` path of the read list with bodies that write | Only tests without a server | User choice. A server can read a path in another way than SQLN |

Implementation notes: `plan()` in `scripts/test-integration.sh` is the only list of the database tests, and the CI runs it with `make test-integration TLS=1`. A group allows the skips of the variables that it leaves out. The test of the read list also writes without the read rule, to prove that it sees a write.

## Release profile and global allocator — 2026-11-20

`[profile.release]` had no settings, so releases had no cross-crate optimization and 16 codegen units. The user chose fat LTO, and a new allocator only if a measure proves it.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Release | `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"` | `lto = "thin"` | The user chose the faster binary over a faster release build |
| Panics | Unwinding stays | `panic = "abort"` | The main loop catches a panic to save the text of the consoles |
| Allocator | The system allocator stays | `mimalloc` 0.1.52 with its default options | `benches/rss.rs`, 4 grids of 1,000,000 rows filled by producer threads in 3 rounds: the system allocator peaked at 406 MiB and kept 10 to 52 MiB after the grids closed; `mimalloc` peaked at 424 MiB and kept 330 to 424 MiB. With `MIMALLOC_PURGE_DELAY=0` it peaked at 324 MiB and kept 16 to 19 MiB, but that option needs an `unsafe` call at start; it needs a decision of the user |
| Measure | `benches/rss.rs` reads `VmRSS` and `VmHWM` on Linux; `make bench` runs it | The counting allocator of `benches/memory.rs` | Only the resident memory shows what an allocator keeps |

## sccache in CI — 2026-11-19

The user chose a compiler cache over changes to the bundled DuckDB and the vendored OpenSSL. This complements "Build time and duplicate crates": the features and what a user needs on the system stay the same.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| CI | `mozilla-actions/sccache-action` v0.0.11 with sccache v0.19.0 and the GitHub Actions cache on every job; `CARGO_INCREMENTAL=0` | System OpenSSL or a prebuilt DuckDB | A cache changes nothing for users |
| C code | The `cc` crate follows `RUSTC_WRAPPER`; CMake gets `CMAKE_C_COMPILER_LAUNCHER` and `CMAKE_CXX_COMPILER_LAUNCHER` | `CC="sccache cc"` | A compiler with a wrapper inside `CC` breaks build scripts that read `CC` as one path |
| `rust-cache` | Kept for now | Drop it at once | The first runs measure both; if sccache covers the build, `rust-cache` keeps only the registry, and if it brings no gain, sccache goes |
| Local | Documented in the README as an optional `~/.cargo/config.toml` setting | A committed `.cargo/config.toml` | A wrapper that is not installed breaks every build |
| Measure | Pending: job times with a cold and a warm cache, and `sccache --show-stats` in the job summary | — | The cache works only on GitHub runners |

## Main loop woken by events — 2026-11-19

The main loop woke every 20 ms without work. In 10 s without input, a debug build used 0.47 s of CPU and about 600 context switches; after the change it used no measurable CPU and about 45 context switches. The answer of a query, the clock of a long run, a resize to 80×24, and `SIGTERM` during a run behave as before.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Wait | One channel for keys, signals, and wakes, with a timeout from `App::next_wakeup` | `crossterm::poll` with a longer timeout | A poll cannot end when background work delivers a result |
| Input | A thread reads the terminal after the start | Read on the main thread | Only another thread can wait on the terminal while the loop waits on the channel |
| Execution events | A relay task with a bounded channel wakes the loop | A waking sender in each crate that sends events | The senders live in core, session, drivers, and runtime; one relay covers all of them and keeps the pressure on the database |
| Background results | `spawn_blocking`, `spawn_ai`, the AI schema read, and the agent endpoint wake the loop | A waking sender per application channel | Almost every application channel gets its result from those executors |
| Safety | A timer that passed and still waits polls at 20 ms; a file save polls at 20 ms; the longest sleep is 250 ms | No limit | A missed wake or timer delays the screen and never stops it |
| `Wake` | `sqln-core`, replaceable receiver, no-op without one | One receiver for life | Tests, benches, and the batch mode run without the loop |

## No second run of failed tests — 2026-11-19

`scripts/test-summary.sh` ran a failed test binary a second time and counted only a second failure. That hid unstable tests: runs of the `sqln` binary under full CPU load failed in about half of the runs.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Retry | A failure counts at once | Retry alone; retry and report | A retry hides a race that a user can also meet |
| AI explanation tests | Wait for the end of the run, not only for its text, before a command of the finished run | Longer deadlines | The error text shows before the event that ends the run |
| Agent cancellation test | The long read names its column inside the CTE and the test checks that the job runs | Keep `n(x)` | The read policy refuses a CTE column list, so the old test never ran the read |
| Check | 17 runs of the suite without a failure, 12 under full CPU load; 9 runs with the databases | — | — |

## Build time and duplicate crates — 2026-11-19

Measured on 12 CPUs, dev profile, Rust 1.99 (which links with `rust-lld` by default on x86_64 Linux).

| Measure | Time |
|---|---|
| Clean `cargo build` | 259 s |
| `openssl-sys` build script (vendored OpenSSL of `rdkafka`) | 203 s, in parallel with the next one |
| `libduckdb-sys` build script (bundled DuckDB) | 203 s |
| `sqlparser` | 72 s |
| One-line change in `src/app/draw.rs`, `cargo build` | 1.4 s |
| One-line change in `crates/postgres/src/postgres.rs`, `cargo build` / `cargo test --workspace --no-run` | 1.8 s / 4.6 s |
| One-line change in `crates/exec/src/connection.rs`, `cargo build` / `cargo test --workspace --no-run` | 2.5 s / 5.2 s |

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Dev profile | Keep `opt-level = 1` and `debug = 0` | `split-debuginfo`, more codegen units, `mold` | The incremental builds already take a few seconds; the linker is already `rust-lld` |
| Duplicates | `signal-hook` follows the 0.3 line of `crossterm`. The other duplicate versions come from the drivers and libraries | Pin the versions of transitive crates | Only a direct dependency is ours to align. `base64` 0.23 stays, because `arrow-cast` uses it too |
| Clean build | No change | `rdkafka` with system OpenSSL (`ssl` instead of `ssl-vendored`); a prebuilt DuckDB library instead of `bundled` | Each one changes what a user needs on the system to build or run SQLN. It needs a decision of the user |

## Driver crates, connector contract, and runtime — 2026-11-14

The user asked for less dependency between the crates, so that a change recompiles less code. The user chose the full scope: a contract crate, a runtime crate, and one crate for each driver. This entry replaces the rejected alternative "One crate for each driver" of "Cargo workspace" below, and its layer order.

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Contract | `sqln-session` holds the connector contract, the connection targets, `pool`, `trace`, `tls`, `words`, and the parts of the Kafka and Redis drivers that need no driver library | Keep them in `sqln-connector` | `store`, `exec`, and `ui` use only these parts, so a driver change does not recompile them |
| Drivers | One crate for each driver: `sqln-postgres`, `sqln-mysql`, `sqln-sqlite`, `sqln-duckdb`, `sqln-redis`, `sqln-kafka`. Each one depends on `sqln-session` and on no other driver | One crate for all drivers | User choice. A change in one driver recompiles that driver, `sqln-connector`, and `sqln` |
| Factory | `sqln-connector` is a facade with the old `connector` paths. `connector::open(&Definition)` replaces `Definition::connector()` | Keep the factory in `store` | Only `sqln` opens connectors, so only `sqln` depends on the drivers |
| Vault | `sqln-vault` is its own crate | Keep it in a driver crate or in `store` | `store` and the Kafka driver both use it |
| Runtime | `sqln-runtime` holds `Manager`, the console tasks, and the jobs. `sqln-exec` keeps the event, end, option, and request types | Keep `Manager` in `sqln-exec` | `sqln-ui` uses only the types, so a runtime change does not recompile `sqln-ui` |
| Driver features | Each driver is an optional Cargo feature of `sqln-connector` and `sqln`, all on by default. Without a driver, `connector::open` returns `Unavailable`: the connection stays visible and editable, and connecting explains the missing feature | Hide the engine or refuse the saved connection | User choice. Faster builds and smaller binaries without losing saved configuration |
| Tests | A test that needs a driver lists the driver crate or `sqln-connector` as a dev-dependency | Move each such test to `sqln` | Only the test build depends on the driver |

Measured on 8 CPUs, dev profile, one-line change, after this split:

| Changed file | `cargo build` | `cargo test --workspace --no-run` |
|---|---|---|
| `postgres.rs` (driver) | 5.4–5.8 s (was 9.7 s for `connector`) | 17–18 s (was 30–34 s) |
| `exec/runner.rs` (runtime) | 4.3–6.2 s | 13 s |
| `compare` (exec models) | 7.9–10.4 s | 21 s |
| `ui` | 5.1–5.8 s (was 7.7 s) | 19 s (was 24–25 s) |
| `app` | 4.5–6.6 s (was 4.9 s) | 13–14 s (was 10–12 s) |

A crate without unit tests has `test = false`, so the new crates add only the unit test binaries of the crates that have unit tests.

## Cargo workspace — 2026-11-14

The user asked to split the project into separate crates, for a shorter compile time and for layers that the compiler checks. This entry replaces the rule "Start with a single Rust crate" of the [plan](../INITIAL_PLAN.md).

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Goal | Compile time and layers that the compiler checks | Optional connectors; reuse as a library | User choice |
| Crates | `sqln-core`, `sqln-sql`, `sqln-connector`, `sqln-store`, `sqln-exec`, `sqln-ui`, and `sqln`, in this layer order | One crate for each driver | The drivers share the session contract, and the user did not ask for optional connectors (YAGNI) |
| Paths | The `sqln` crate re-exports every module, and each lower crate re-exports its dependencies with `pub(crate) use` | Change every `crate::` and `sqln::` path | The tests and the code keep their paths |
| Lower layers | A connector sends `SinkEvent` and `TraceEvent`. `ExecEvent` implements `From` for both | Move `ExecEvent` to the connector crate | `ExecEvent` holds job types of higher layers. The sink boxes one future per batch of rows, not per row |
| Saved types | Connection definitions, execution limits, AI settings, and export and import choices move to `store` | Move `store::config` up to `sqln-exec` | The saved formats stay in one crate. No saved format changes |
| Screen states | The tab and form states of compare, diagram, data edit, export, and import move to `sqln-ui` as top-level modules | Keep them in the job modules | They use interface types. Their job models stay in `sqln-exec` |
| Version | `[workspace.package]` holds one version for all crates | One version per crate | `text` reads `CARGO_PKG_VERSION`, and the crates ship together |
| Publication | Each internal crate has `publish = false` | Publish the crates | The project does not publish to crates.io |
| Test helpers | A helper that the unit tests of another crate need uses a `test-support` feature of its crate | Make the helper always public | The helper stays out of the release binary |
| Integration tests | Each test is in the lowest crate that has all its dependencies, with one test binary per crate. Shared helpers are in `sqln-testkit` | Keep all tests in `tests/` of `sqln`; one binary per test file | User choice. A change in `app` does not link the tests of the lower crates |
| Test binaries | One integration test binary per crate. Only `vault_probe` stays alone. CI and the Makefile select a file with its module name | One binary per group of files | User choice. Each binary adds link time. Temporary folders include the test module, so tests in one binary do not share a folder |

Measured result on 8 CPUs, dev profile, one-line change, before and after the split:

| Changed file | `cargo build` | `cargo test --no-run` |
|---|---|---|
| `app` | 13.3 s → 4.9 s | 44.3 s → 45.2 s |
| `ui` | 8.8 s → 7.7 s | 45.0 s → 48.7 s |
| `connector` | 13.0 s → 9.7 s | 50.5 s → 45.8 s |
| `sql` | 13.9 s → 12.7 s | 52.5 s → 47.5 s |
| `grid` | 9.4 s → 13.7 s | — |

The link of the 22 test binaries takes most of `cargo test --no-run`, and the split does not change it. A change in a low crate recompiles each crate above it.

`cargo test --workspace --no-run` after the move of the integration tests to their crates (28 integration test binaries), and after the merge into one binary per crate (8 integration test binaries, and no unit test binary for `main.rs` and `sqln-testkit`):

| Changed file | Before the move | After the move | After the merge |
|---|---|---|---|
| `app` | 45.2 s | 39 s | 10–12 s |
| `ui` | 48.7 s | 49–56 s | 24–25 s |
| `connector` | 45.8 s | 57–60 s | 30–34 s |
| `sql` | 47.5 s | 58–59 s | 30–33 s |

The run of the test suite (`scripts/test-summary.sh`, without the build) goes from 15.5 s to 18–19 s, because more tests share one binary.

## Official version of EdTUI — 2026-11-01

The user removed the `vendor/edtui` fork, and the project goes back to the published `edtui` 0.11.7.
This decision reopens the item "4. Undo" of "Decision close" and the row "Undo limit" of "Credentials and editor".

| Point | Decision | Rejected | Reason |
|---|---|---|---|
| Undo limit | No memory cap. Each stack keeps up to 100 entries | Keep the fork; send the cap to the original project; publish the fork under another name; own history | `cargo install` ignores `[patch]`, and the fork blocked publishing. Sending it to the original project would make the release depend on the maintainer. The own history does not cap the memory in the Vim mode |
| Big entry warning | Removed | Keep the warning | Without a cap, every entry stays in the history |
| Memory risk | Technical debt, described in `ARCHITECTURE.md`, section "Known editor limit" | Block the release | User choice. Common scripts stay far below the worst case |

## Libraries

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| Drivers | `tokio-postgres`, `mysql_async`, and `rusqlite` | SQLx | `timeout` failed, cancellation and reset were missing, and the pool hid a refused connection |
| Pool | Own implementation | Library pool | Own rules of queue, reservation, and cleaning |
| Main loop | 20 ms wait on the key, with a bounded channel | Thread only for the keys | The bounded channel controls the database read, without another thread |
| Task per console | One Tokio task keeps the session | Session map in the manager | The transaction stays with its owner, and the cancellation stays with the read |
| Tokens per key | Reuse the highlight tokens in the autocomplete | Parse the text twice | With 50,000 lines, it went from 55 ms to 33 ms |
| Editor | EdTUI with a conventional layer | `ratatui-textarea` | No syntax highlight and no Vim mode |
| SQL analysis | Own tokenizer | `sqlparser-rs` or tree-sitter | Needs to tolerate incomplete text; approved prototype |
| Syntax highlight | Own tokenizer with `Highlight` | `syntect` through EdTUI | EdTUI generates RGB and resets the state on each line; the plan requires ANSI and `NO_COLOR` |
| Conventional mode editing | Own function over `state.lines` | EdTUI actions | `insert_str` counts bytes, and `Paste` treats a leading LF as a whole line |
| Undo | EdTUI stack, with groups per word | One entry per key | The stack keeps 100 entries; `DeleteChar(0)` creates the undo point |
| Redo | Counter over the EdTUI stack | Own stack | EdTUI does not clear `redo` after a new edit |
| Click in the editor | Own position calculation | EdTUI mapping | EdTUI counts one column per character and stops at the last character |
| Probe on PostgreSQL | Clock through the simple protocol | `SAVEPOINT` | `SAVEPOINT` generates log errors |
| State on MySQL | `SERVER_STATUS_IN_TRANS` of the response, and `DO 0` after an error | `SET TRANSACTION`; `performance_schema` | The probe erased the user `SET TRANSACTION` and cleared `SHOW WARNINGS`; `performance_schema` needs privileges |
| Types on PostgreSQL | `prepare` before the simple protocol | Heuristic over the text | `bytea` and numbers need the type; costs one round trip to the server |
| TLS provider | `ring`, except OpenSSL inside librdkafka for Kafka (2026-11-10) | `aws-lc-rs` | Avoids a second provider and the `aws-lc` build |

## Implementation — 2026-10-31

These choices follow the plan rules on the points the rules left open.

| Subject | Choice | Rejected | Reason |
|---|---|---|---|
| New password | Check with a test connection before writing | Write and find out on the next execution | A refused password never reaches a storage |
| First refusal | Do not repeat the execution | Repeat on its own after the new password | Simpler to explain; the action requested during the suspension continues, because no SQL left |
| Last console | Hidden console, outside the tab strip | Allow zero consoles | The code assumes an active console; the user sees no difference |
| End of the last table | End the application. Replaced on 2026-11-03: the home screen appears | Show the hidden console | "Close the last tab" is already an exit path |
| Keyboard switch | Change the mode in the editor itself | Recreate the editor and warn | Nothing is lost, so no warning is needed |
| Panic report | Place and call stack, without the message | Include the message | The message can quote SQL or a value |
| Log | Event types, without database error text | Record the messages | A database error can quote a value |
| Signals | `SIGHUP`, `SIGINT`, `SIGQUIT`, and `SIGTERM` | Only `SIGTERM` | Closing the terminal sends `SIGHUP` |
| Plain-text file | Refuse a link and an open permission | Fix the permission on its own | The same care of `ssh` with a private key |
