# SQLN CQL language

A Cassandra or ScyllaDB connection runs CQL, not SQL. One connection type serves both servers. A `;` ends a statement. Comments are `--`, `//`, and `/* */`. `BEGIN BATCH … APPLY BATCH` is one statement, with its inner `;`. A `$$ … $$` body stays one value.

## Names

Name a table as keyspace.table, such as shop.orders. Without that form, the keyspace of the connection applies. `USE <keyspace>` lasts for one run only. The keyspace of the connection text is case-sensitive. DESCRIBE KEYSPACES shows the stored names.

## Statements

SELECT columns FROM keyspace.table WHERE partition_key = value [AND clustering_column > value] [ORDER BY clustering_column DESC] [LIMIT n] [ALLOW FILTERING]
INSERT INTO keyspace.table (columns) VALUES (values) [IF NOT EXISTS] [USING TTL seconds]
UPDATE keyspace.table SET column = value WHERE primary_key = value
DELETE FROM keyspace.table WHERE primary_key = value
DESCRIBE KEYSPACES | DESCRIBE TABLE keyspace.table
LIST ROLES
CREATE, ALTER, DROP, TRUNCATE, GRANT, and REVOKE as in CQL

CQL has no joins, no subqueries, and no OFFSET. A WHERE clause on a column outside the primary key needs ALLOW FILTERING at its end. ORDER BY needs a clustering column of one partition. The commands of cqlsh, such as CONSISTENCY, COPY, SOURCE, and EXPAND, are not CQL.

## Functions

count(*), min, max, sum, avg, now(), uuid(), token(partition_key), writetime(column), ttl(column), toDate, toTimestamp, toJson, currentDate(), currentTimestamp(), minTimeuuid, maxTimeuuid

## Parameters

A console takes :name parameters. They work for numbers, text, ascii, boolean, uuid, timeuuid, timestamp, date, time, inet, and blob (as 0x…). Write a list, a set, a map, a tuple, a user type, or a duration in the statement.

## Results

Numbers keep their text. A blob shows as bytes. A timestamp shows in UTC. A list, a set, a map, a tuple, and a user type show in the CQL form. A write shows no count of changed rows.

## Limits

No transactions. Stop ends the wait only, and the server can still do a write. A read-only connection runs only SELECT, DESCRIBE, DESC, LIST, and USE. A production connection asks before a statement outside the reads and `USE`. Without full access, an agent runs only SELECT, DESCRIBE, DESC, and LIST. It cannot run USE, so name the keyspace in each table name.
