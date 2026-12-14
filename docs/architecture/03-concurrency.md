# 3. Concurrency

## Rules

1. The main thread receives terminal events and runtime events.
2. Database input and output stays off the interface thread. Some local file operations still run there; see "File explorer" in `docs/decisions/files-and-persistence.md`.
3. Each console has an actor with a command channel, and that actor keeps the reserved session.
4. Cancellation uses an object separate from the connection, because the actor may be busy.
5. `rusqlite` and `duckdb` run on their own thread, because they are synchronous. `connector::worker` owns that thread and serves the requests of the session in order.
6. Each row batch goes to the interface through a bounded channel.

## Main loop

The main thread sleeps on one channel until a key, a signal, a wake, or its next timer.
A thread reads the terminal into that channel after the terminal queries of the start, and another thread turns the end signals into a message.
Background work wakes the loop through `sqln_core::wake::Wake`: a relay in the runtime moves the execution events to the channel of the interface and wakes the loop after each one, `Manager::spawn_blocking` and `spawn_ai` wake it after their operation, and the agent endpoint wakes it for each request and closed client.
`App::next_wakeup` returns the first timer of the steps of `tick_at`: the frame of a run, the minute of a transaction age, the end of a message, an auto-refresh, the syntax check, the parameter scan, an autosave, the file check, and the card of a long agent task. A timer that passed and still waits, and a file save, which does not wake the loop, ask for a 20 ms poll. The loop never sleeps longer than 250 ms, so a missed wake only delays the screen.
It does not wait while events arrive, because the bounded channel would then stop the database.
It reads events for up to 8 ms per frame, so a large load does not delay the keys.
The limit is a time and not a count, because the number of frames must not grow with the events.
A frame builds only what the screen shows: the visible tabs, the visible messages, and the styles of the visible columns.
The grid search advances 8 ms per loop turn. It checks the deadline after a row or 512 characters.
The search resumes inside a cell and streams binary hexadecimal text without a full copy.
The event channel is bounded, and that controls the speed of the database read.
The application draws only after a change.

## Why an actor per connection

`mysql_async` and `rusqlite` need exclusive access to the connection during a statement.
The actor keeps the read active and keeps consuming rows after a cancellation.
The tests showed that abandoning the read can block the server.

## Old events

Each execution receives an `ExecutionId`.
The application drops an event whose `ExecutionId` is not the current one of the tab.
That prevents an old response from refilling a grid.

