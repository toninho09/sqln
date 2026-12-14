# 9. Credential reference

A DuckDB bucket uses a separate vault destination with the scheme, host, and access key. Its account is `{scope}/{connection_id}/duckdb/{scheme}/{host}/{access_key}`, with each destination part escaped. If the connection specifies an endpoint, append the escaped endpoint to the account. The existing network account format does not change.

In the vault, each entry uses the service `sqln` and an account with this format:

```text
<scope>/<connection-id>/<engine>/<escaped-JSON-address>/<escaped-user>/<escaped-JSON-TLS>
```

`Identity::account` implements that format with percent escaping per component.
The engine also takes part in the identity, to separate PostgreSQL from MySQL.
The address includes host and port, or the socket path.
The TLS includes mode and the configured paths of CA, client certificate, and key.
Use the paths as configured, without including the project root in relative paths.
The separate confirmation of the project path controls reuse after a folder move or copy.
The escaping prevents collisions among separators, percent signs, and components with arbitrary text.

Changing the destination, the user, or the TLS changes the account.
Thus, the application does not find the previous password and needs to ask for another one.
Renaming the connection does not change the account.
The folder path is not part of the account.

**Defined:** use `keyring-core` with a store specific to each platform.
Use Keychain on macOS and Secret Service on Linux.
The documentation of `keyring` 4 recommends that path for applications.
`SystemVault` already offers reading, writing, and deletion with its own store, without changing the global default of the process.
`Credentials` keeps session passwords per `Identity` and holds the password in memory after a write failure.
`save_verified` writes and checks the reading; it removes no plain-text source.
Vault errors use fixed messages, without the provider text or password bytes.
`app::auth` already uses those adapters. The automated tests inject `Options::vault`, without touching the real vault.

The table below describes the real responses, according to the [plan validation](../plan/01-state-of-this-document.md#validation-of-the-real-vaults).

| Real response | System | Result | Action |
|---|---|---|---|
| `NoEntry` | macOS and Linux | No credential | Ask for the password |
| Missing bus socket | Linux | `Absent` | Apply the missing vault rules |
| D-Bus `ServiceUnknown` | Linux | `Absent` | Apply the missing vault rules |
| `secret_service::Error::Unavailable` | Linux | `Absent` | Apply the missing vault rules |
| `Locked`, `NoResult`, and `Prompt` | Linux | `NoAccess` | Offer retry and session password |
| `-25244` | macOS | `NoAccess` | Offer retry and session password |
| `-128`, `-25293`, `-25299`, `-25307`, and `-25308` | macOS | `Failed` | Offer retry and session password |
| Unknown failure | macOS and Linux | `Failed`, never `Absent` | Offer retry and session password |

`is_absent` accepts only the three `Absent` responses, by the error type.
On macOS, the Keychain is part of the system, so no failure means a missing vault.
`SystemVault` uses its own store, so `NoDefaultStore` does not happen on that path.
A locked Keychain returns `-25293` or `-128`, not `NoStorageAccess`, and the interface offers the same options.

On missing access or error, offer **Try again**, **Use password in this session**, and **Cancel**.
Ask for the password before the first use that needs it, including test and catalog read.
Start the prompt with session-only use; saving needs an explicit choice.
The trust confirmation shows destination, user, and TLS, with **Cancel** as initial focus.
The real tests confirm these criteria on Keychain and Secret Service in a container.
Repeat the Secret Service on a real Linux desktop before the release.

## Refused password

`ConnectError::password_refused` marks only the database refusal: `28P01` in PostgreSQL, `1045` and `1698` in MySQL.
An error message does not prove the refusal, and `28000` also covers a `pg_hba.conf` rule.
`ExecEvent::PasswordRefused` carries the pool number. An old pool does not speak about the current password.
Several sessions may fail with the same password, so only the first event counts.

| State | Behavior |
|---|---|
| First refusal | Open the prompt. The new password passes `test_connection` before the write |
| Second refusal | Suspend the definition and show the warning |
| During suspension | Catalog and columns do not open a session; each explicit action opens the prompt |
| Password accepted or connection edit | End the suspension. The pending action continues, because no SQL reached the database |

A network or TLS failure during the check shows the error and does not count as a refusal.
With sessions still open, the new password only enters after a disconnect.

