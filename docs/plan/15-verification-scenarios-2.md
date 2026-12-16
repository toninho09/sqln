# 15. Verification scenarios (part 2)

## Configuration and persistence

- Find the closest ancestor `.sqln/` folder.
- Use the project indicated by `--project` in the place of the `.sqln/` search.
- Ask about the project creation when that folder is not found, without creating it automatically.
- Create `.sqln/` in the current directory only after confirmation.
- Continue only with the global scope if the user refuses the creation.
- Use `~/.config/sqln/` as the global default and respect `XDG_CONFIG_HOME`.
- Resolve SQLite files and certificates relative to the project root for project connections.
- Resolve those files relative to the global folder for global connections, even inside a project.
- Not change absolute paths or use the current directory as the base of those connections.
- In the form, write the full path of a typed SQLite file, from the current directory.
- Read and write settings in JSON, keeping the scripts in `.sql`.
- Report the file and the position of errors in the configuration load.
- Block connections and queries until an invalid configuration is fixed, without a fallback to only the valid scopes.
- Keep the project settings and scripts versionable, ignoring the local interface state.
- Not add files to Git automatically.
- Apply project preferences over the global ones only for the declared values.
- Keep the global preference when the project does not declare that value.
- Use the application default when no scope declares the value.
- Show global and local connections together.
- Add `(local)` and `(global)` to the names when there is a collision.
- Reopen a console with the correct connection even when the names collide.
- Save global consoles in the global storage.
- Save local consoles inside the corresponding project.
- Save changes to open consoles automatically after 500 ms without new edits.
- Restart the saving interval when a new edit happens.
- Write pending changes before closing a console or exiting the application.
- Keep the text in memory and show an alert if the saving fails.
- Allow new executions despite the save failure, respecting the other console restrictions.
- Require confirmation before discarding pending changes when closing without saving.
- Ask before reloading or overwriting a script changed externally, even without local changes.
- Not run SQL or modify an execution already started just by reloading the file.
- Block the opening of the same console in a second instance while it is in use.
- Release that lock when the console closes and after an unexpected process end.
- Offer the console list and restore saved tabs at startup when `reopenTabs` is on, without running SQL.
- Show in that list only the consoles of the selected connection.
- Select the existing tab when picking an already open console, without duplicating the tab.
- Allow several different consoles for the same connection.
- Offer reuse before creating a new console.
- Generate an automatic name when creating a console, without requiring a name first.
- Rename a console without changing its identity, connection, or scope.
- Not run SQL automatically when reopening a console.
- Recover cursor and scroll on reopen, without restoring the grid data.
- Separate that local state from the versionable scripts.
- Keep the console and connection attach after cloning the project.
- Create `.sqln/.gitignore` when creating the project, without running Git commands.
- Reread `config.json` before writing and write atomically.
- Ask before reloading an externally changed configuration, without changing active connections.
- Write scripts in UTF-8, preserving the line ending.
- Ask when a script is removed externally, keeping the text.
- Use a single dialog for batch external changes, with a choice per file.
- Change the connection of a console only without an active execution and without an open transaction.
- Fix an invalid configuration outside the application and use Reload.
- Include a `version` field in each JSON file.
- Write scripts and settings atomically.
- Detect external changes and compare the hash before writing.
- Ask for confirmation before deleting a saved console or a connection definition.
- Not remove those items when the user cancels the confirmation.
- Not treat closing a tab as an authorization to delete its script.
- Keep the scripts on disk when removing a connection, without reattaching them by a name coincidence.
- List those scripts in Scripts without connection and allow editing without running SQL.
- Block execution until an explicit connection choice and confirmation.
- Report the new location when the attach changes the script scope.
- Not run SQL automatically after attaching the script.
- Keep the lock between processes when editing a script without a connection.

## Credentials

- Use the vault password when available.
- Not use the global file when the vault exists but is locked or with an error.
- Allow global storage only in the absence of a vault and with explicit authorization.
- Report that the global storage uses plain text.
- Never save a password in the project configuration.
- Ask for a session password when no usable credential exists.
- Reuse the temporary password between consoles of the same connection.
- Not persist the temporary password when the application closes.
- Not reveal passwords in logs and error messages.
- Keep the password only in memory and report the failure when the authorized write does not work.
- Offer an explicit retry, without switching automatically to plain text after a vault failure.
- Ask for confirmation to migrate a global password when the vault starts to exist.
- Confirm the vault write before offering the removal of the global password, without erasing the previous one after a failure.
- Report an incomplete migration, including a failure to remove the plain text after writing to the vault.
- Keep references by stable identity when moving a project, without depending on the folder name or path.
- Ask for confirmation before reusing credentials on copies or when copy and folder change cannot be told apart.
- Ask for the password on another computer without the credential, without carrying secrets through the project or Git.
- Tie credentials to the logical scope, ID, destination, user, and transport security context.
- Not send the previous password automatically after changing the destination nor access credentials of other applications through a project reference.
- Keep the vault password when removing a connection; require a separate confirmation to delete it.
- Warn that other copies of the project may use the credential before deleting it.
- Ask for a new password once after a refusal and suspend new attempts after that.
- Erase the session password from the application memory when dropping it.
- Offer a retry and a session password with the vault locked.
- Accept password and client certificate.
- Record the project path on this machine and ask if it changes.

## Transactions controlled by SQL

- Start a transaction with SQL in the editor and keep its connection reserved after the script ends.
- Run another statement in the same transaction using the already reserved connection.
- End through SQL a transaction started by the interface.
- End through the interface a transaction started by SQL.
- Reflect errors and implicit commits without depending only on the mode configured in the console.
- Not confuse the rollback of a savepoint with the end of the main transaction.

## Controls and transaction mode

- Disable the commit and rollback buttons during a pending or active execution, including during the read.
- Enable the resolution of open transactions again after the execution ends, according to the connection state.
- Allow SQL transaction commands inside the script without confusing them with another concurrent execution.
- Block the mode switch while an execution stays pending or active, including during the read.
- Not schedule a mode switch for after the execution.
- Ask before enabling autocommit when an open transaction exists.
- Offer commit, rollback, and cancel of the switch.
- Enable autocommit only after the success of the chosen commit or rollback.
- Keep the previous mode and not send commit or rollback when the user cancels the switch.
- Report failures without enabling autocommit automatically.
- Switch the mode through the bar selector and the shortcut.

## Closing

- Ask for confirmation when closing a console with a pending or active execution.
- Not interrupt the sequence if the user cancels that confirmation.
- Cancel the wait without sending SQL if the execution has not started yet.
- After confirmation, finish the current statement without sending the next ones to the database.
- Not promise that the shutdown interrupts the command at the server at once.
- Ask when closing a console with an open transaction.
- Offer commit, rollback, and cancel of the close.
- Keep the console open without a choice.
- Keep the console open and present a retry or cancel of the close after a commit or rollback failure.
- Allow a retry only through an explicit action on the original session, when usable and compatible with the transaction state.
- Report an unknown result when the connection drops without confirming the result.
- Not repeat the operation on another connection or move to the next console before resolving the current failure.
- Not run commit automatically.
- Not restart automatically a script whose stop was already confirmed.
- Ask separately for each console with an open transaction when exiting the application.
- Not replace those questions with a single summary screen.
- Run the choice of one console before asking about the next.
- Not postpone all the commits and rollbacks until the end of the questions.
- Keep the application open if the user cancels the exit.
- Not undo or present as undone the actions already finished in the previous consoles.

