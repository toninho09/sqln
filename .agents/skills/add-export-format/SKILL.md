---
name: add-export-format
description: Use when you add or change a file format of the sqln export (an ExportFormat such as CSV, JSON, Markdown, Parquet, XLSX, or SQL INSERT), its fields in the export form, or its options.
---

# Add an export format

## Exemplars

- A text format: `ExportFormat::Markdown`, written by `crates/export/src/markdown.rs`.
- A format that needs a library or a seekable file: `ExportFormat::Xlsx`, written by `crates/export/src/xlsx.rs`.

Run `git grep -n --untracked "ExportFormat::Xlsx" src crates` to see every place.

## Steps

1. `crates/store/src/store/choices.rs`: add the variant to `ExportFormat`, to `ExportFormat::ALL` (the order of the export form), and to `extension`. The serde name is saved in the settings, so never rename a variant.
2. `crates/export/src/<format>.rs`: write the encoder. Register it with `mod` in `crates/export/src/lib.rs`.
3. `crates/export/src/lib.rs`: add the arms of `Encoder` in `begin_set`, `row`, `close_set`, and `finish`. A format with one file for all result sets (such as XLSX) also goes in the check of `start_set`. Keep `NULL`, bytes, and large numbers as the grid has them. Give a cut or a change of a value as a warning (exemplar: `cut_cells` of XLSX).
4. `crates/ui/src/export_form.rs`: add the arm of `fields` (the fields that the format uses), and check `options`.
5. `crates/ui/src/ui/text.rs`: add the name to `export_format_name`.
6. `src/main.rs`: add the word to `--output` only when the format must also go to standard output. Then update the help text (skill `add-cli-option`).
7. A new library goes in `crates/export/Cargo.toml`. Run `make audit`.

## Tests

- Encoder: `crates/export/src/tests.rs`. Exemplar: `xlsx_is_a_zip_workbook_with_escaped_cells` and `markdown_keeps_cells_on_one_line_and_separates_result_sets`. Test `NULL`, an empty result, two result sets, control characters, and a cut value.
- Form and file: `crates/ui/tests/sqln_ui/export.rs` (`with_format`, `encode`, `ExportWriter::create`).
- A round trip with the import, when the import reads the format: `crates/runtime/tests/sqln_runtime/import.rs`.

## Documents

- "Export" in `docs/DATA.md` (`scripts/doc-section.sh docs/DATA.md 'Export'`).
- The format list of `README.md`, and `docs/CLI.md` for a new `--output` word.
- The export form sketch in `docs/ui/` and its image (skill `update-screenshots`) when the form changes.

## Decisions

Read only "XLSX limits and Parquet types — 2026-12-15" and "Export to file — 2026-10-31" of `docs/decisions/files-and-persistence.md`:

```sh
scripts/doc-section.sh docs/decisions/files-and-persistence.md 'XLSX limits and Parquet types — 2026-12-15'
```

Read nothing more unless a step fails or the code does not match the step. Then use skill `deliver` for checks.
