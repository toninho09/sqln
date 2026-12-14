# SQLN — Consolidated plan

<!-- Agents: this file is only the index. Each section is a file in docs/plan/; read the file of the section you need. -->

## Sections

| Section | File | Contents |
|---|---|---|
| 1. State of this document | [plan/01-state-of-this-document.md](plan/01-state-of-this-document.md) | Current state, What is implemented, Implemented credential base, What is missing for the release, Technical debt, Checks without a result, and more. |
| 1. State of this document (part 2) | [plan/01-state-of-this-document-2.md](plan/01-state-of-this-document-2.md) | Previous check of configuration and saving, How to run, Documents. |
| 2. Purpose and reference | [plan/02-purpose-and-reference.md](plan/02-purpose-and-reference.md) | Defined, Platforms, Privacy. |
| 3. Data sources | [plan/03-data-sources.md](plan/03-data-sources.md) | Defined, Connection form, Change of a connected connection, Connection cycle, TLS, Trust on the destination, SQLite, Future sources. |
| 4. Model terms | [plan/04-model-terms.md](plan/04-model-terms.md) | Use these terms consistently in the architecture design. |
| 5. Consoles and editor | [plan/05-consoles-and-editor.md](plan/05-consoles-and-editor.md) | Defined, Execution in the editor, Editor features, Technical points to validate, Mouse and panel sizes, Vim navigation, Appearance, language, and help, and more. |
| 6. Autocomplete and catalog | [plan/06-autocomplete-and-catalog.md](plan/06-autocomplete-and-catalog.md) | Defined, Defined approach, Autocomplete decisions. |
| 7. Pool and concurrent execution | [plan/07-pool-and-concurrent-execution.md](plan/07-pool-and-concurrent-execution.md) | Defined, Reservation rules, Cleaning before the return, Wait and cancellation of the wait, Connection establishment deadline, SQL execution deadline, and more. |
| 8. Transactions and autocommit | [plan/08-transactions-and-autocommit.md](plan/08-transactions-and-autocommit.md) | Defined, Availability of commit and rollback, Console close, Commit or rollback failure at close, Application exit, Switch to autocommit, Control through SQL. |
| 9. Scripts, errors, and indicators | [plan/09-scripts-errors-and-indicators.md](plan/09-scripts-errors-and-indicators.md) | Defined, Indicator semantics, Indicator after an edit, Specific commands, Technical points to validate. |
| 10. Results and pagination | [plan/10-results-and-pagination.md](plan/10-results-and-pagination.md) | Defined, Grid presentation, New execution in the same console, Value representation, Data copy, Clipboard, Result storage, Grid data budget, Table view, and more. |
| 11. Global and project settings | [plan/11-global-and-project-settings.md](plan/11-global-and-project-settings.md) | Defined, Project identification, Visible connections, Global path and format, File path resolution, File organization, Project files and Git, and more. |
| 12. Console scope and saving | [plan/12-console-scope-and-saving.md](plan/12-console-scope-and-saving.md) | Defined, Console names, Connection change, Automatic saving, External changes to the script, Opening and reopening, Multiple instances, and more. |
| 13. Passwords and credentials | [plan/13-passwords-and-credentials.md](plan/13-passwords-and-credentials.md) | Defined, Vault present, Vault absent, Plain-text warning, Credential cycle, Copy or folder change, Authentication methods, Refused password, and more. |
| 14. Technical proposal in Rust | [plan/14-technical-proposal-in-rust.md](plan/14-technical-proposal-in-rust.md) | Driver decision, Own pool requirements, Cleaning and transaction state per database, Rules confirmed by the tests, Validations of the dedicated drivers, and more. |
| 15. Verification scenarios | [plan/15-verification-scenarios.md](plan/15-verification-scenarios.md) | Consoles and interface, Connection form and transport, Pool and transactions, Scripts and indicators, Results. |
| 15. Verification scenarios (part 2) | [plan/15-verification-scenarios-2.md](plan/15-verification-scenarios-2.md) | Configuration and persistence, Credentials, Transactions controlled by SQL, Controls and transaction mode, Closing. |
| 16. Next exploration steps | [plan/16-next-exploration-steps.md](plan/16-next-exploration-steps.md) | 1. Draw the screens, 2. Define the navigation, 3. Detail the architecture. |
| 17. Scope and delivery of the first version | [plan/17-scope-and-delivery-of-the-first-version.md](plan/17-scope-and-delivery-of-the-first-version.md) | Delivery, Outside the first version, Performance, Tests, Checks before the release. |
| 18. Consulted references | [plan/18-consulted-references.md](plan/18-consulted-references.md) | The references support the initial technical assessment. |
