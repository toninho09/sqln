# SQLN — Screen sketches

<!-- Agents: this file is only the index. Each section is a file in docs/ui/; read the file of the section you need. -->

## State of the design

This document presents a visual proposal based on the [functional plan](INITIAL_PLAN.md).
The plan remains the reference for the confirmed decisions.

The values, names, and data below are fictional examples.
Sizes, spacing, and colors are still visual proposals.
The approved shortcuts are in `docs/KEYMAP.md`.
The user approved the flows and adjustments recorded in `docs/DECISIONS.md` on 2026-10-31.
That approval does not mean that all flows already exist in the code.
The final interface uses English; the Portuguese labels in these sketches were examples.
The application implements sections 1 to 4 and 6, and part of sections 5 and 8.
The form offers **Session only** and **System vault**. Without a vault, saving offers plain text after the warning.
The opening screen of section 1 is a list over the screen, not a panel with search.
Section 2 describes the current screen, in the style approved on 2026-10-31.
The other sketches show the content of each screen, not its exact drawing.
Windows have a rounded border, and buttons lose the brackets in themes with color.

## Sections

| Section | File | Contents |
|---|---|---|
| Local assistant controls | [ui/local-assistant-controls.md](ui/local-assistant-controls.md) | The palette commands for agent access, review, and stop. |
| Inline review | [ui/inline-review.md](ui/inline-review.md) | AI completion responses and agent edit proposals show in the editor, as in an IDE. |
| 1. Startup and console opening | [ui/01-startup-and-console-opening.md](ui/01-startup-and-console-opening.md) | The home screen groups **Connect to a database** and **Open saved work**. |
| 2. Console view | [ui/02-console-view.md](ui/02-console-view.md) | Editor and results appear together. |
| 2. Console view (part 2) | [ui/02-console-view-2.md](ui/02-console-view-2.md) | Local SQL syntax warnings. |
| 3. Table view | [ui/03-table-view.md](ui/03-table-view.md) | Grid editing, Structure tab, Diagram tab. |
| 3. Table view (part 2) | [ui/03-table-view-2.md](ui/03-table-view-2.md) | Compare tab, Copy as, Chart view, Export, Import, File explorer, Redis or Valkey key, Kafka topic or group, Loki lists, Prometheus lists. |
| 4. Connection form | [ui/04-connection-form.md](ui/04-connection-form.md) | Offer form and URI input, with the same credential policy. |
| 5. Confirmations and errors | [ui/05-confirmations-and-errors.md](ui/05-confirmations-and-errors.md) | Open transaction, Connection, Reading and closing, File and configuration, Credentials. |
| 6. Navigation and focus | [ui/06-navigation-and-focus.md](ui/06-navigation-and-focus.md) | The conventional mode is the default. |
| 7. Return to the console | [ui/07-return-to-the-console.md](ui/07-return-to-the-console.md) | Reopening a console recovers its text, cursor, and scroll. |
| 8. Complementary sketches | [ui/08-complementary-sketches.md](ui/08-complementary-sketches.md) | Open manual transaction, Pool wait, Cancellation, Budget exhausted, SQLite form, URI input, Edit of a connected connection, Destination confirmation, and more. |
| 8. Complementary sketches (part 2) | [ui/08-complementary-sketches-2.md](ui/08-complementary-sketches-2.md) | Settings, Close with an open transaction, Detail window, Row window, Help screen, Prefix menu, Query history. |
| 8. Complementary sketches (part 3) | [ui/08-complementary-sketches-3.md](ui/08-complementary-sketches-3.md) | Command palette, Home screen, Welcome screen, Small terminal, Batch external changes, Search and replace in the editor. |
| UI kit | [ui/ui-kit.md](ui/ui-kit.md) | The screens share `crates/ui/src/ui/kit`. |
