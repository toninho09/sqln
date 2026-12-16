# 5. Confirmations and errors

## Open transaction

When closing a console with an open transaction, offer commit, rollback, or cancel of the close.
At application exit, ask separately for each console.
Run the choice before presenting the question of the next console.
Cancelling later does not undo already finished operations.

When switching to autocommit with an open transaction, use the same three decisions to finish or cancel the switch.
Do not select commit as an automatic consequence of the switch request.

If the commit or rollback of the close fails, keep the console open and show the error.
Offer a retry, when the original session and the transaction state allow it, or cancel the close.
Do not repeat the operation automatically or use another connection to try to finish the previous transaction.
If the connection is lost without confirming the result, indicate that the result is unknown.
During exit, resolve the current failure before asking about another console.

## Connection

- Connect on first use, without opening connections at application startup.
- Offer the **Disconnect** action on each connected definition.
- Before the first connection to a destination on this machine, show host, port, user, and TLS.
- Ask again when one of those values changes.
- After losing an open transaction, mark the state as unknown and require confirmation before the next execution.

## Reading and closing

- Closing an active console asks for confirmation to stop the sequence after the current statement finishes.
- Do not allow closing a result while its statement still reads rows; use **Stop script**.
- Do not promise immediate cancellation of the command in progress at the server.

## File and configuration

- Deleting a saved console or a connection needs confirmation of the affected items.
- Closing a tab does not delete its saved script.
- Removing a connection keeps its scripts on disk, without cascade deletion or automatic reattach by name.
- Show those scripts in the Scripts without a connection list, allowing open and edit without running SQL.
- Require the choice and confirmation of a connection before running; attaching does not run SQL automatically.
- If the attach changes the scope, report the new file location before finishing.
- A save failure keeps the text in memory and shows an alert.
- Closing with unwritten changes needs explicit confirmation.
- An external change of the script needs a choice between reload and overwrite.
- An invalid JSON configuration shows file and error position, without unlocking database operations until the fix.
- The user fixes that file outside the application and uses **Reload**.
- An unreadable `workspace.json` uses the initial state and shows a non-blocking warning.
- The action for a removed script uses the label **Close and discard the text**.

## Credentials

Use the vault as the main storage.
Only the absence of a vault allows offering global plain-text storage, with explicit authorization.
A locked vault or a vault with an error does not enable that exception.
With the vault locked or with an error, offer **Try again**, **Use password in this session**, and **Cancel**.
Treat an unknown failure as an error, never as an absence.
Confirm that distinction in real tests before releasing plain text as an alternative.
A session password stays in memory, per connection, until the application closes.
If the write fails, keep the password in memory, report that it was not saved, and offer an explicit retry.
When a vault starts to exist, ask for confirmation to migrate and verify the write before offering to remove the global password.
A migration failure does not authorize erasing the previous password.

Use stable identities when moving a project.
Ask for confirmation before reusing credentials on copies or when copy and folder change cannot be told apart.
On another computer without the credential, ask for the password, without carrying secrets through the project.
Changing the destination does not authorize sending the previous password automatically.
Removing a connection does not erase its password from the vault; deleting that password needs a separate confirmation.
Warn that other copies of the project may use the same credential.

Ask for the password before the first use that needs it, including test and catalog read.
Start with session-only use. Saving needs an explicit choice.
The password prompt, the trust confirmation, and the vault failure recovery already exist in the code.
The password stays masked, and the save option starts unchecked.
The form allows session or vault; testing a typed password does not write it or replace the password of the saved connection.
A new project path needs confirmation also when testing or saving an existing definition.

### Credential flows

These flows follow approved rules.

| Flow | Required content | Security rule |
|---|---|---|
| Global plain text | Warning before authorization, unchecked option, and identification of `credentials.json` in the global folder | Offer only with a confirmed absence of vault; never write the secret into the project |
| Migration | Confirmation to migrate and, after the check, the offer to remove the global password | Keep the source on failure and report the incomplete migration |
| Refused password | Prompt for another password once and suspension notice after the second refusal; during suspension, each explicit action opens the prompt | Do not confuse refusal with network, TLS, or SQL failure; do not try to connect on its own during suspension |
| Credential deletion | Separate confirmation, with the connection identified and a warning about other project copies | Removing the connection does not authorize erasing the secret |

The current screen tests do not validate the native dialogs of Keychain or Secret Service.
The [vault validation](../plan/01-state-of-this-document.md#validation-of-the-real-vaults) separates recorded checks from pending desktop validation.

