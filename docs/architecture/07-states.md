# 7. States

| Dimension | Values |
|---|---|
| Execution | Idle, waiting for connection, running, finishing, done, cap reached, error, timeout, stopped, cancelled before start, interrupted for close |
| Transaction mode | Autocommit or manual |
| Transaction | None, open, with error, or unknown |
| Reservation | No connection, waiting, in use, or cleaning |

The interface refuses **Disconnect** and removal before it sends the command, while a console of the connection has an execution or a transaction.

| Command | Response event |
|---|---|
| `Run` | `Queued`, `Started`, `Rows`, `StatementFinished`, `ExecutionFinished` |
| `Stop` | `Stopping`, `ConfirmClose`, `ExecutionFinished` |
| `Commit`, `Rollback` | `TransactionChanged` or `TransactionFailed` |
| `CancelWait` | `ExecutionFinished` |
| `Disconnect` | `Disconnected` |
| `TestConnection` | `ConnectionTested` |

