# 10. Recovery flows

## File write

1. Write the temporary file in the same folder. For `config.json`, `trust.json`, and `credentials.json`, use an exclusive name and permission `0600` on Unix.
2. Sync the file to disk.
3. Compare the hash of the target file with the last known hash.
4. Rename the temporary file over the target.
5. On failure, remove the temporary file, keep the text, and show the alert.

## Unexpected shutdown

1. At startup, remove the old `.tmp` files.
2. The system releases the locks of the ended process.
3. The database ends the open sessions and transactions, according to its semantics.
4. The application does not try to recover transactions and runs no SQL.

The saving can lose up to 500 ms of typing.

## Password write failure

1. Keep the password in memory.
2. Report that the password was not saved.
3. Offer an explicit retry.

## Migration to the vault

1. Detect a global password with a vault available.
2. Ask for confirmation.
3. Write the password to the vault.
4. Read the password from the vault and compare.
5. Offer removal of the global password.
6. On any failure, keep the global password and report the incomplete migration.

## Attaching a script without connection

1. The user picks a connection.
2. If the scope changes, the interface shows the new location.
3. The user confirms.
4. Copy the `.sql` and the `.json` to the destination.
5. Verify both files.
6. Remove the originals.
7. Update `connectionId` and `connectionScope`.

The application runs no SQL in that flow.

## Project moved or copied

1. Compare the project root with the paths of `trust.json`.
2. If the path is new, ask for confirmation before reusing a credential.
3. Record the new path after the confirmation.

## Connection loss

1. Idle connection: remove from the pool, without a message.
2. Connection running: fail the statement and do not repeat the SQL.
3. Open transaction: mark the state as unknown.
4. Before the next execution in that console, require confirmation.
