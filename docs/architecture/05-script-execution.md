# 5. Script execution

1. The console requests the execution and receives an `ExecutionId`.
2. The console keeps its result tabs. Each statement replaces the tabs of its number, from `RunPlan::ordinals`, when it makes its first grid or ends without one, and the replaced tabs leave the budget.
3. The editor delivers a copy of the text.
4. `sql` separates the statements and keeps their positions.
5. `pool` delivers a reservation, or the execution enters the queue.
6. The actor applies the selected database or schema.
7. For each statement, the actor runs `run`.
8. After each statement, the actor asks for the transaction state.
9. On error, timeout, or stop, the sequence ends.
10. Without an open transaction, `pool` cleans and returns the connection.

## Row cap

With `Settings::cap_in_sql`, the runner first sends `LIMIT` with the cap and one row on a new line at the end of a plain read. `sql::with_row_limit` decides from the text: the read must start with `SELECT`, `WITH`, `VALUES`, or `TABLE` and have no `LIMIT`, `OFFSET`, `FETCH`, `FOR`, or `LOCK` in the main level. `ExecEvent::LimitAdded` puts an `Info` line in **Messages**, and an error place stays inside the text of the user. An export and a run without a cap keep the text.

The consoles of a connection share its settings through `Binding`. A save in Settings calls `Manager::update_settings`, and each execution copies the values at its start, so a running script keeps its cap.

1. The actor delivers rows up to the cap, plus one row to know whether more exist.
2. In a read query without a transaction, the actor triggers the cancellation. `sql::is_plain_read` decides from the text.
3. In the other cases, the actor consumes the rest without keeping the rows.
4. In both cases, the actor reads until the statement response.
5. A cancellation caused by the cap does not become a statement error.

## Interruption

1. `exec` triggers `Canceller` and starts the 5-second deadline.
2. The actor keeps reading and discarding the rows. `Flow::Discard` marks that state.
3. With the response, the actor waits for the cancellation request to finish, and the connection follows the normal flow.
4. Without a response and without a transaction, `exec` closes the connection.
5. Without a response and with a transaction, the interface asks for confirmation.
6. If the request fails, the deadline ends at once.
7. If the request does not finish after the response, the session is dropped, because it could hit the next statement.

## Continuous statements

`sql::is_continuous` names the statements that send rows until the user stops them. A new source adds its rule there.

1. Only a console run sets `RunOptions::live`. The runner refuses a run with a continuous statement that is not the last statement, or a run without `live`.
2. The runner removes the time limit and puts `ResultSink` in live mode. The sink keeps no cap and reserves no budget. `SinkEvent::Columns` carries the row cap in `live`.
3. The connector loops until `ResultSink::stopped` returns. It calls `ResultSink::flush` before a read that can wait.
4. **Stop** cancels only the stop token. The connector ends by itself; the 5-second deadline still closes a session that does not answer.
5. `ResultTab::append_live` reserves each row in the budget. At the cap or at a full budget, the oldest rows leave the grid, and the cursor, the selection, and the search stay on their rows.

Redis opens its own connection for Pub/Sub, `MONITOR`, `SYNC`, and `PSYNC`, with RESP2 and `connector::redis::live`. `XREAD` with `BLOCK`, and `XREADGROUP` with `BLOCK` and `>`, run again on the session connection and stop with `CLIENT UNBLOCK`.

Kafka `TAIL` assigns the partitions to its own consumer, without a commit, and waits for messages until the stop token. It calls `ResultSink::flush` after 200 ms without a message.

Kafka evaluates the expressions of a batch of messages in one blocking task, so the runner can process cancellation and its statement deadline: the first message of a batch waits as before, the others come only when the consumer already holds them, up to 256 messages or 1 MiB of them (`batchMessages` and `batchBytes` of the connection). The visitor checks the stop token on each message, so Stop answers within one message, and the rows before a stop reach the sink. The JSON of the key, of the value, and of the headers is parsed once per message, only for a filter or a column that reads it; the headers are built only for a reader of them. The expression visitor generates Cartesian combinations on demand and checks the stop token during traversal. `lang/src/kafka/filter/evaluation.rs` bounds temporary generated text and projection buffers per read, using `ResultSink::memory_limit`. `filter/functions.rs` holds the function table, the argument checks, and the function evaluation; the parser, the completion, and the keyword colors read the names from that table. `filter/time.rs` reads `INTERVAL` texts and `TO_CHAR` formats. `filter::Meta` carries `NOW()` and the received bytes of each message to the filter and the projection. This ceiling applies to live, export, and streaming delivery too; it does not cap total output. Projection serialization writes each list item directly into a bounded text buffer and sends no partial row on failure.

`Canceller::cancel` returns after the database handles the request.
In PostgreSQL, that requires reading until the server closes the request connection.
In MySQL, the response of `KILL QUERY` already confirms the request.

