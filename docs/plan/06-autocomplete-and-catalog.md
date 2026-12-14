# 6. Autocomplete and catalog

## Defined

**Defined coverage for the first version:** schemas, tables, views, columns, and CTEs (`WITH`).
Suggest the names of the CTEs available in the current statement and their columns when the SQL allows identifying them.
Respect aliases and the scope of the subqueries.
Do not query the database to discover columns of a CTE.
Do not suggest columns when the analysis cannot determine them.
**Expanded coverage:** suggest built-in types in `CREATE TABLE`, `ALTER TABLE`, and `CAST`, according to the connection dialect.
Suggest column options, functions with parameter signatures, and query clauses according to the cursor context.
Accept a function as `COUNT()` and put the cursor inside the parentheses.
Keep existing parentheses and arguments when the function name already has them.
Use local lists for built-in types and functions. Do not query the database for each key.

**Defined:** the navigator shows schemas, tables, views, columns, and groups of supported routines, sequences, triggers, and types.
These extra objects open their DDL. They do not add user-defined function completion.

**Defined:** update the catalog by manual action and after DDL run in the application.

**Defined:** read schemas and tables first and read the columns when each table is used.

## Defined approach

Combine three pieces of information:

1. Text and cursor position.
2. Catalog of the source.
3. Rules of the dialect used by the connection.

Example of desired behavior:

```sql
SELECT u.
FROM users AS u;
```

Suggest the columns of `users` after `u.`.
The exact support of aliases and other constructs will be detailed in the architecture.

The catalog must stay cached to avoid a database query on each key.

Rules to respect the connection model:

- The catalog read uses the same connection limit of the source.
- Do not open a hidden extra connection to load metadata.
- Use the already loaded catalog when a connection is busy with a transaction.
- Allow the first catalog read to wait for a free connection.

## Autocomplete decisions

**Defined:**

- Keep the catalog cache only in memory.
- Use an own tokenizer per dialect, tolerant to incomplete text.
- Without a catalog available, suggest the keywords of the dialect.
- Suggest qualified names, quoted identifiers, and aliases.
- Open the list while typing a name or a dot, as in the JetBrains IDEs; `Ctrl+Space` opens the list without a prefix.
- Keep the list closed in comments, strings, and numbers.
- Follow the typed case in keywords: `sel` suggests `select`, and `SEL` suggests `SELECT`.
- Quote names that need quotes, according to the dialect.

**Defined:** the binary does not use the example catalog.
A console without a connection suggests only the keywords of the dialect.
The `--no-catalog` option stops existing, because it loses its role.
The tests keep the example catalog.

