# 17. Scope and delivery of the first version

## Delivery

**Defined:** develop the complete first version before the release.
Do not publish partial versions.
Version the work locally during development.

**Defined:** after the validations of section 14, follow this internal order: SQLite, scripts, and pool; transactions; autocomplete; complete interface; table; configuration; credentials.
Section 1 shows what is already done in that order and what is missing.

- **Defined license:** `MIT OR Apache-2.0`.
- **Defined distribution:** binaries and `cargo install` at release.
- **Defined publishing:** `publish = false` left the `Cargo.toml`, because `cargo install sqln` depends on crates.io.

## Outside the first version

**Defined:** these items stay outside the first version.

- MongoDB and Kafka. The user reopened Redis and Valkey on 2026-10-31; see `docs/DECISIONS.md`. The user reopened the query history on 2026-11-01. The user reopened MongoDB on 2026-11-27.
- In-memory SQLite databases.
- Grid inserts, deletes, binary editing, and edits without a primary key. Checked table updates replace the earlier exclusion on 2026-11-04.
- User-defined function and signature autocomplete. Built-in functions and signatures already have local completion.
- Extractor editor. The user reopened the export to file on 2026-10-31; see `docs/DECISIONS.md`.
- Integrated SSH tunnel.
- `COPY FROM STDIN`.
- Own view for `EXPLAIN`. The user reopened it on 2026-11-02; see `docs/DECISIONS.md`.
- Session preservation between executions, outside a script or transaction.
- IAM and Kerberos authentication.
- Detection of definitions that point to the same physical database.
- Catalog cache on disk.
- Opening `.sql` files outside `.sqln/`.
- Interface translation.
- Homebrew distribution.

Windows support stays optional.

## Performance

**Defined:** answer a key in under 50 ms with 256 MiB of loaded data.

## Tests

**Defined:** test the connectors on real databases, in containers.
Test the interface with the Ratatui `TestBackend`.
Use [compose.test.yaml](../../compose.test.yaml) and the scripts of `scripts/`.

## Checks before the release

- Shortcuts in Terminal.app and Linux terminals.
- Letters after `Ctrl+W`, `F1`, and `Shift+F5` with the application.
- Mouse drag and paste.
- Locked Keychain and the Linux vault, with a real Linux desktop.
- Keepalive with a real network failure.
- Operating system CA and certificate with an IP.
- OSC 52 and clipboard on Linux.
- Result without rows in the TSV format.
- Security and license audit of the dependencies.
- Signing and notarization of the binaries on macOS.
- Confirm package-name and trademark availability through external checks. The repository alone does not establish availability.

