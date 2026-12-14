# 9. Scripts, errors, and indicators

## Defined

Run the statements of the script in order.
Stop at the first error.
Do not run the next statements after that failure.

Show visually, beside the statement, whether it ends with success or error.

Illustrative example:

```text
✓  SELECT id FROM users;

✗  SELECT id FROM missing_table;

—  SELECT id FROM orders;
```

Defined states to represent the execution:

| State | Meaning |
|---|---|
| Running | The statement is in progress |
| Success | The statement ends without error |
| Error | The statement fails |
| Not run | The execution does not reach the statement |
| Stopped | The user interrupts the statement |
| Timeout | The statement exceeds the configured deadline |
| Cap reached | The statement ends the read at the row cap |

Use the same states in the indicators and in the execution of section 14.
The symbols and the exact position of the indicators still depend on the screen design.

## Indicator semantics

- Execution success does not mean commit.
- The console shows the transaction state separately.
- Rows received do not guarantee final success.
- An error can happen during the read of the next rows.
- The statement does not receive final success while its execution can still return an error.

The interface must allow consulting the database error message.

**Defined:** a script that ends normally shows the last result.
Any other end shows the **Messages** tab, because it explains the reason.

## Indicator after an edit

**Defined:** remove the indicator of a statement when the user changes its text.
That avoids presenting an old execution as the result of the current text.

## Specific commands

**Defined:**

- **`DELIMITER`:** accept on MySQL, handling the command in the client.
- **`COPY FROM STDIN`:** refuse with a clear message.
- **`CALL` with several results:** show one tab per result.
- **`EXPLAIN`:** show in the common grid. A plan from `Ctrl+W E` shows as a tree; see `docs/DECISIONS.md`.

## Technical points to validate

- Identify statement limits according to the dialect.
- Do not separate scripts only by a simple split on `;`.
- Preserve semicolons inside texts, comments, and database constructs.
- Map errors to the correct editor snippet.
- Handle several statements on the same line and statements with several lines.
- Tell error, user interruption, and not-run statement apart.

