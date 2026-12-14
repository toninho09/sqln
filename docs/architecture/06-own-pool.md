# 6. Own pool

Each connection definition has a pool, with this state:

| Field | Content |
|---|---|
| `limit` | Configured limit, with a default of five |
| `idle` | Free connections |
| `in_use` | Reserved connections |
| `opening` | Connections being established |
| `cleaning` | Connections being cleaned |
| `waiters` | Queue in arrival order |

The sum of `idle`, `in_use`, `opening`, and `cleaning` never goes above `limit`.
The temporary cancellation connection stays out of that sum.

1. With a free connection, deliver that connection.
2. Below the limit, open a connection with a `timeout` of 30 seconds over the whole operation.
3. At the limit, put the request in the queue, without a deadline.
4. When a slot frees, serve the first request still active.
5. On a connection error, return the error to the request, without a retry.
6. Cancelling a wait removes the request from the queue.
7. On reuse of an idle connection, call `is_alive`. A lost connection gives place to a new one.
8. Each idle session keeps the moment of its return. The last session to return is the first to leave, so the other sessions age.
9. With an idle limit (`idleTimeoutSeconds`, 300 by default), a task of `Manager` calls `Pool::close_expired` and closes each idle session that waited that time. The task holds a `WeakPool`, so it ends after the pool. A session in use stays, also the session of an open transaction. `ExecEvent::IdleClosed` redraws the explorer without a message.

A reserved session does not receive `apply_context` again, because a transaction with an error refuses `SET`.
A session with an unknown state is dropped.
**Disconnect** closes the idle sessions and raises the generation of the pool.
A session of a previous generation closes on return, such as one of an in-flight catalog read.
The `Disconnected` event waits for that session for up to 5 seconds, and the interface reports when it stays in use.

A connection with unconfirmed cleaning is dropped.
The cleaning has the time limit of the connection. A server that stops answering during it gives a dropped connection and a free slot.
The replacement happens only when a new need exists.

