# 8. Transactions and autocommit

## Defined

New consoles start with **autocommit on by default**.
Allow switching to a manual transaction per console.
Offer a selector in the console bar and a shortcut for that switch.

In autocommit, SQL changes commit automatically according to the database semantics.
Return the connection to the pool only after the script ends and no active transaction exists.

In a manual transaction, the console keeps the connection until `COMMIT` or `ROLLBACK`.
Even after the transaction ends, a script or a read still in progress keeps its reservation.

A transaction reserves one connection, not the whole pool.

If an error leaves the transaction open, the connection stays reserved.
Do not return to the pool a connection with a transaction that still belongs to the console.

Ending the read of a result does not end a manual transaction.

## Availability of commit and rollback

**Defined:** disable the commit and rollback buttons while an execution stays pending or active.
That restriction includes the wait for connection, the read, and the finalization.
Do not use those buttons to interrupt the running statement sequence.

Make those controls available after the execution ends, when an open transaction still exists and the connection allows the action.
An open transaction does not block, by itself, a new execution in the same console.

That rule covers the buttons, not the SQL transaction commands that are part of the running script.
The close decisions are processed after the needed finalization of the execution or read.

## Console close

**Defined:** ask for confirmation when closing a console with a pending or active execution.

If the user confirms:

- Cancel the wait if the SQL has not started yet.
- Do not send the next statements of the script to the database.
- Finish the current statement or read before completing the close.
- Do not promise immediate interruption of a command already sent to the server.

If the user cancels that confirmation, do not request the stop and do not close the console.
Stopping the sequence does not undo commands already committed by the database.

If there is an open transaction, ask the user what to do:

- **Commit and close.**
- **Rollback and close.**
- **Cancel close.**

Without a choice, the console stays open.
Do not run commit automatically in that flow.
Do not restart automatically a script whose stop was already confirmed.

## Commit or rollback failure at close

**Defined:** keep the console open if the commit or rollback requested at close fails.
Show the error and offer a retry, when the connection state allows it, or cancel the close.
A retry needs an explicit action and uses the original session, only if it stays usable and the transaction state allows it.
Do not repeat the operation automatically or run it on another connection as a replacement of the original transaction.

If the connection is lost and the result cannot be confirmed, report that the transaction result is unknown.
Do not present a communication failure as proof of commit or rollback.
During application exit, resolve that dialog before moving to another console.
Cancelling the close does not undo actions already finished in the previous consoles.

## Application exit

**Defined:** ask separately for each console with an open transaction.
Do not replace those questions with a single summary screen.

Each question offers commit, rollback, or cancel of the exit.
Cancelling the exit keeps the application open.
Do not end the application with a pending transaction without the corresponding decision.
That rule applies to the exit requested by the interface.
A shutdown signal does not allow those questions.

Apply the console close finalization rules to pending or active executions.

**Defined moment:** run the choice of each console at once, before presenting the question of the next console.
Do not collect all the choices to apply them only at the end.
Process the result of the action before moving forward.

If the user cancels a later question, stop the exit and keep the application open.
Do not undo or announce as undone commits or rollbacks already finished in the previous questions.

## Switch to autocommit

**Defined:** block the switch between autocommit and manual mode while an execution stays pending or active in the console.
That restriction includes the wait for connection, the read, and the finalization.
Do not schedule a switch for after the execution.

Without a pending or active execution, when autocommit is requested with an open transaction, ask the user:

- **Commit and enable autocommit.**
- **Rollback and enable autocommit.**
- **Cancel the switch.**

Do not commit the transaction just because the user requests the mode switch.
Enable autocommit only after the chosen commit or rollback finishes with success.
Cancelling the switch does not request commit or rollback and keeps the previous mode.
If the action fails, report the error and do not enable autocommit automatically.

An open transaction does not represent, by itself, an active execution.
The user can run another statement in the same transaction after the previous execution ends.

## Control through SQL

**Defined:** allow controlling transactions through SQL in the editor, besides the interface controls.
That includes commands such as `BEGIN`, `COMMIT`, and `ROLLBACK`, according to the database dialect.

- The SQL commands and the interface controls act on the same session and transaction.
- Update the presented state according to the effective result of the commands.
- Reserve the connection when the SQL starts a transaction, even if the console is configured with autocommit.
- Keep that reservation between separate executions while the transaction stays open.
- Do not return the connection in the middle of a script just because an SQL statement ended the transaction.
- Do not commit automatically a transaction started by SQL just because of the default mode of the console.

The detection needs to consider the database state, not only words found in the editor.

