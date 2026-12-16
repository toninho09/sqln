# 6. Navigation and focus

The conventional mode is the default. The Vim mode also acts on the interface navigation.
The mouse works in both modes.

Contexts that need separate handling:

| Context | Behavior |
|---|---|
| Navigator | Select connection or object; open table by double click |
| Main tabs | Switch between already open consoles and tables |
| Editor | Edit SQL; `Tab` accepts suggestions and `Enter` breaks the line, unless another choice in **Autocomplete**; run only through an explicit action |
| Filters | `Tab` completes; `Enter` applies |
| Results | Select and copy data; navigate only in the loaded rows |
| Dialog | Resolve the question without triggering execution commands in the background |

Autocomplete offers schemas, tables, views, columns, aliases, CTEs, and dialect keywords.
After `JOIN`, it offers each relation that a foreign key joins to a relation of the statement, with an alias and the condition (`orders o ON c.id = o.customer_id`). These items come first and keep the case of the typed text. A relation that the statement already reads comes after the plain relations.
In an expression, it also offers the user functions of the catalog, with the signature in the detail (PostgreSQL and MySQL).
Local lists also provide built-in types, functions with signatures, column options, and query clauses.
A list that waits for the columns of a relation shows the note `Reading the columns of <relation>.` below the cursor, in the hint style. A Kafka list shows `Reading the fields of <topic>.`. The note takes no keys and no clicks; a key that closes a list closes it. A failed read closes the note, and the status line gives the reason.
Without a catalog available, suggest the keywords of the dialect.
The focus, tab, and execution shortcuts are defined in [KEYMAP.md](../KEYMAP.md).
Navigation shortcuts do not capture characters during text input.
Data, names, and external errors must not be interpreted as terminal control sequences.

