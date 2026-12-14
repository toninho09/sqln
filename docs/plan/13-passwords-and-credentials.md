# 13. Passwords and credentials

## Defined

Use the system password vault as the main storage.

Password retrieval order:

1. System vault.
2. Authorized global configuration, only when no vault exists.
3. Password prompt for session-only use.

A temporary password stays in memory, per connection, until the application closes.
**Defined:** use `zeroize` to erase the password when dropping it.
That guarantee does not reach the internal copies of the drivers.
All the consoles of that connection can use it to get pool connections.

Do not write that temporary password without an authorization that applies to the chosen storage.

## Vault present

Use the vault when it exists and allows access to the credential.

If it is locked or reports an error:

- Do not treat that as an absent vault.
- Do not use the global configuration as a replacement for the vault.
- Allow entering the password for the session as the last resort.

**Defined:** with the vault locked or with an error, offer **Try again**, **Use password in this session**, and **Cancel**.
An unknown failure is an error, not an absent vault.

## Vault absent

Allow using a password saved in the global configuration with explicit authorization.

If no usable password exists, ask for the password for the session.
In that case, the user can authorize its write into the global configuration.

The authorization does not allow writing the password into the project configuration.
The scope of the connection definition and of the consoles does not change.

## Plain-text warning

Saving into the global configuration means storing the password in plain text.
Report that fact before asking for authorization.

The save option does not start authorized.
Do not write automatically after a vault failure.

**Defined technical measures:**

- Configuration file with permission `0600` on macOS and Linux.
- File access limited to the owner.
- Do not record passwords in logs or error messages.
- Attach the credential to the connection identity, not to the visible name.

File permissions do not encrypt the content.

**Defined:** the authorized password stays in `credentials.json`, in the global folder, with permission `0600`.
The file keeps one entry per credential identity, for global and project connections.
`config.json` never receives the secret, in any scope.
The project connection does not change scope and does not receive a reference to the secret.

## Credential cycle

**Defined:** apply the six rules below.

1. **Write failure:** keep the password only in memory, warn that it was not saved, and offer an explicit retry.
   Do not switch automatically to global plain-text storage when the vault fails.
2. **Vault starts to exist:** offer migration with confirmation.
   Confirm the vault write before offering the removal of the global plain-text password.
   Do not erase the previous password if the write fails; report any incomplete migration.
3. **Project moved:** keep references by stable identity, not by the connection name or the folder path.
   When a folder change cannot be told apart from a copy, ask for confirmation before reusing a credential.
4. **Project copied or cloned:** ask for confirmation to reuse an existing credential on this computer.
   On another computer without that credential, ask for the password; never carry the secret through the project or Git.
5. **Credential attach:** tie it to the logical scope, connection ID, destination, and user, including the security context of the transport.
   Renaming does not change the attach; changing the destination does not authorize sending the previous password automatically.
   Do not accept project references as authorization to access credentials of other applications.
6. **Connection removal:** do not erase the vault password automatically.
   Offer separate deletion with confirmation, warning that other copies of the project may use the same credential.

## Copy or folder change

**Defined:** record on this machine the known path of each project.
Ask before reusing a credential if that path changes.

## Authentication methods

**Defined for the first version:** accept password and client certificate.
IAM and Kerberos stay out of the first version.

## Refused password

**Defined:** if the database refuses the password, ask for a new password once.
If it also fails, suspend new attempts of that definition until a user action.

**Defined:** during the suspension, the application does not try to connect on its own.
Each explicit user action opens the password prompt.
A password accepted by the database or the connection edit ends the suspension.

## Credential presentation

**Defined:** ask for the password before the first use that needs it, including test and catalog read.
Start the prompt with session-only use. Saving needs an explicit choice.
Without a vault, the global save option shows the **plain text** warning.
The trust confirmation shows destination, user, and TLS, with **Cancel** as initial focus.
Deleting a vault password needs a confirmation separate from the connection removal.

## Defined technical integration

| Platform | Service |
|---|---|
| macOS | Keychain |
| Linux | Secret Service compatible service |
| Windows, if supported | Credential Manager |

**Defined:** use `keyring-core` with a platform-specific integration, according to `docs/ARCHITECTURE.md`.
The architecture defines the absence, missing access, and error criteria.
Treat an unknown failure as an error, never as an absence.
Confirm those criteria in real tests before releasing plain text as an alternative.

## Implementation and pending validation

The code implements password and trust prompts, vault recovery, authorized global plain text, migration, and separate deletion.
It classifies password refusal and suspends automatic attempts after the second refusal, without repeating SQL already sent.
Repeat Secret Service tests on a real Linux desktop. The recorded Keychain and container results are in section 1.

