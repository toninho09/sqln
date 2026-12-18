---
name: add-cli-option
description: Use when you add or change an option, a command, or a help topic of the sqln command line (sqln --help, --execute, describe, watch, connections, completions), outside the terminal interface.
---

# Add a command-line option

## Exemplar

Copy `--exit-on-match` of `sqln watch`. Run `git grep -n --untracked "exit.on.match" src crates tests docs/CLI.md` to see every place.

A connection option of a target (such as `--read-only` or `--sslmode`) is an `OptionName` of the connection options, not a word of `OPTIONS`. Read "Options of a target" in `docs/CLI.md` for those.

## Steps

1. `crates/core/src/text/cli.rs`: add the option to `OPTIONS`. The parser refuses an option that is in no list, and the shell completions read this list.
2. In the same file, add the option to the usage lines and the option lines of `HELP`, and of each topic that has it (`CLI_TOPIC_EXECUTE`, `CLI_TOPIC_WATCH`, …). Start a description at column 25. Put a continued line at column 25 too.
3. `src/main.rs`: add the field to `Cli`, and the arm to `options` (refuse a second use: "Use --x only once."). Add the refusal of a wrong command to the checks after the loop (exemplar: the `watching` check, "need sqln watch."). Pass the value to the request in `options_of` or in the `match` of the mode.
4. Do the work in `src/batch.rs` or `src/batch/<command>.rs` (exemplar: `Watch` in `src/batch/watch.rs`). A failure returns `Error::usage` (exit code 2) or `Error::failed` (exit code 1).
5. A new command: add the word to `COMMANDS` and an arm to `parse` in `src/main.rs`. A new help topic: add it to `HELP_TOPICS` and to `help` in `src/cli.rs`.
6. Keep SQL, values, and passwords out of the messages. Pass external text through `printable`.

## Tests

- Run the binary in `tests/cli.rs`, or in `tests/batch/<command>.rs` for a batch command (`Home` of `tests/batch.rs` gives a temporary home, and `Home::run` runs the binary). Exemplar: `a_match_with_exit_on_match_prints_one_line_and_ends` in `tests/batch/watch.rs`.
- Test the effect, a refusal with its exit code and reason (helper `refused` in `tests/cli.rs`), and the help text.
- `crates/core/tests/sqln_core/docs.rs` fails when `docs/CLI.md` lacks an option, a usage line, or a topic of `HELP`, and when an option line of a help text does not start at column 2 or 25.
- `each_shell_gets_a_script_with_each_option` in `tests/cli.rs` checks the completions.

## Documents

- `docs/CLI.md`: the section of the command (`scripts/doc-section.sh --toc docs/CLI.md 2`).
- `README.md` when its command-line section names the command.

## Decisions

`scripts/doc-section.sh --find '<option word>' docs/decisions`, then read only the matching heading (most are in `docs/decisions/execution.md` and `docs/decisions/product.md`).

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
