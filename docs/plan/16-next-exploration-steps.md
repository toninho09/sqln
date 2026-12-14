# 16. Next exploration steps

## 1. Draw the screens

Detail:

- Main screen and space distribution.
- Navigator of connections and objects.
- Console tabs.
- Editor and indicators per statement.
- Console view with simultaneous editor and results.
- Table view opened through the object navigator.
- Filter and sorting bar above the table grid.
- Result tabs and grid.
- Execution, wait, row cap, and exhausted data budget states.
- Console list to open or reuse.
- Connection creation and edit.
- Global and project settings.
- Password prompt and authorization for plain text.
- Close confirmation with an open transaction.

## 2. Define the navigation

Detail:

- Focus between panels.
- Mouse navigation: clicks, double click, scroll, and possible drag actions.
- Navigation between consoles, tables, and results.
- Actions in the conventional and Vim modes across the interface.
- Shortcut priority according to focus, text input, dialogs, and autocomplete.
- Interaction with autocomplete suggestions.
- Configurable shortcuts and terminal conflicts.
- Load-more action in the table view.
- Stop script action and its interruption states.
- Access to errors and transaction states.

## 3. Detail the architecture

Detail:

- Console, execution, read, and transaction states and events.
- Identity and scope of connections and consoles.
- Responsibility limits between interface, execution, and connectors.
- Reservation and return of connections.
- Statement separation and mapping to the editor text.
- Integration between editor, catalog, and autocomplete.
- Safe persistence and automatic saving.
- Vault integration and temporary passwords.
- Validation of the candidate libraries.

These steps are complete, and the product implementation was authorized on 2026-10-30.
The record of the technical tests is in [docs/RESULTS.md](../RESULTS.md); the `spikes/` folder holds only the capture artifacts, outside Git.
The detail of this section is in [docs/UI.md](../UI.md), [docs/KEYMAP.md](../KEYMAP.md), and [docs/ARCHITECTURE.md](../ARCHITECTURE.md).
Those documents are approved.

