# MongoDB guide

This guide shows how to work with MongoDB in SQLN. A MongoDB console accepts a subset of the `mongosh` syntax. It does not run JavaScript, and it does not run SQL.

## Contents

- [Connect](#connect)
- [Explore the databases](#explore-the-databases)
- [Write commands](#write-commands)
- [Values](#values)
- [Results](#results)
- [Collection tabs](#collection-tabs)
- [Read-only connections](#read-only-connections)
- [Stop a command](#stop-a-command)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Limits](#limits)

## Connect

Open a connection to a local server:

```sh
sqln 'mongodb://localhost/shop'
sqln 'mongodb://alice@db.example.com/shop?authSource=admin'
sqln 'mongodb+srv://alice@cluster0.example.mongodb.net/shop'
```

- The path is the start database of each console. Without a path, a console uses `test`.
- Without `authSource`, the path is also the authentication database, as in `mongosh`.
- The default port is 27017. A `mongodb+srv://` text has no port, and it always uses TLS unless it has `tls=false`.
- Write one host. For a replica set, add `replicaSet=<name>` to one member, or use `mongodb+srv://`.
- One host without `replicaSet` connects to that server only (`directConnection=true`), as in `mongosh`.
- The text accepts `authSource`, `authMechanism`, `replicaSet`, `readPreference`, `retryWrites`, `retryReads`, `w`, `appName`, `directConnection`, and `tls=true` or `tls=false`. SQLN refuses other parameters.

In the connection form, choose **MongoDB** in **Type**. Turn on **SRV record** for a `mongodb+srv` host. The form keeps the parameters of a connection text through an edit.

TLS:

- Without a TLS choice, a local address uses no TLS, and a remote address uses verified TLS. SQLN does not try again without TLS.
- Without a CA file, SQLN verifies the server with the system roots.
- MongoDB reads the client certificate and its key from one PEM file. Give that file as the certificate and as the key.

## Explore the databases

The explorer shows the databases that the user can read, and the collections and views of each database. The `system.` collections stay hidden; a command can still read them. The database of the console is always on the list, also when it has no collection yet.

Choose the database of a console in the database selector. `use <db>` is refused, because a console session goes back to the pool after each run.

## Write commands

Write one command in each statement. A command can use more lines: a line that starts with `.` continues the command of the line before it. A `;` also ends a command. Comments are `//` and `/* */`.

```javascript
show dbs
show collections
db.getCollectionNames()
```

Collection methods take the collection after `db.`, or with `db.getCollection("name")` for a name with special characters:

```javascript
db.orders.find({status: "FAILED"}, {_id: 0, customer: 1, total: 1})
  .sort({createdAt: -1})
  .skip(20)
  .limit(10)

db.getCollection("order-items").findOne({sku: "A-1"})
```

| Group | Methods |
|---|---|
| Read | `find(filter, projection)` with `.sort`, `.skip`, `.limit`, `.projection`, `.hint`; `findOne`; `aggregate([stages], options)`; `countDocuments(filter)`; `estimatedDocumentCount()`; `distinct("field", filter)`; `getIndexes()` |
| Write | `insertOne`, `insertMany`, `updateOne`, `updateMany`, `replaceOne`, `deleteOne`, `deleteMany`, `createIndex`, `dropIndex`, `drop` |
| Database | `db.runCommand({...})`, `db.adminCommand({...})`, `db.createCollection("name", options)`, `db.dropDatabase()`, `db.getSiblingDB("other").<collection>.<method>(...)` |

`.pretty()` and `.toArray()` are accepted and change nothing.

The update of `updateOne` and `updateMany` starts with a `$` operator, such as `{$set: {...}}`, or is a pipeline. A document without operators would replace the whole document, so SQLN refuses it, as `mongosh` does. Use `replaceOne` to replace a document. The document of `replaceOne` cannot have `$` operators.

A method of a cursor replaces the option of `find` with the same name. Another option cannot replace a field that the call sets, such as `limit` in `deleteOne` or `multi` in `updateOne`. A document cannot repeat a field name.

`countDocuments(filter, options)` accepts `skip`, `limit`, `hint`, `maxTimeMS`, and `collation`. SQLN refuses other options.

Aggregation:

```javascript
db.orders.aggregate([
  {$match: {createdAt: {$gte: ISODate("2026-11-01T00:00:00Z")}}},
  {$group: {_id: "$customer", total: {$sum: "$total"}}},
  {$sort: {total: -1}},
  {$limit: 10}
])
```

Writes:

```javascript
db.users.updateOne({_id: ObjectId("6553f1a2b4c5d6e7f8091a2b")}, {$set: {active: false}})
db.users.updateMany({plan: "trial"}, {$set: {plan: "free"}}, {upsert: false})
db.users.deleteMany({active: false})
db.users.createIndex({email: 1}, {unique: true})
```

Any other server command runs with `runCommand`:

```javascript
db.runCommand({collStats: "orders"})
db.adminCommand({currentOp: 1})
```

## Values

| Form | Value |
|---|---|
| `{name: "Ann", 'tag': 'a', n: 1,}` | A document. Names can go without quotes, texts take single or double quotes, and a comma at the end is accepted |
| `1`, `-3` | An `int` when the number is in the 32-bit range |
| `2.5`, `3000000000` | A `double` |
| `NumberLong("9007199254740993")` | A 64-bit `long` |
| `NumberDecimal("12.50")` | A `decimal` |
| `ObjectId("6553f1a2b4c5d6e7f8091a2b")`, `ObjectId()` | An id, or a new id |
| `ISODate("2026-11-10T12:00:00Z")`, `ISODate("2026-11-10")`, `new Date()` | A date. A date without a time is the start of the day in UTC |
| `/^ann/i` | A regular expression |
| `UUID("…")`, `BinData(0, "AQI=")`, `Timestamp(1, 2)`, `MinKey()`, `MaxKey()` | The other BSON types |
| `true`, `false`, `null` | Constants. `undefined` is `null` |

The Extended JSON forms also work, such as `{"$oid": "…"}`, `{"$date": "…"}`, and `{"$numberLong": "…"}`. So a document that you copy from the grid works in a filter.

## Results

- A command that reads documents shows one column, `document`. Each document is relaxed Extended JSON on one line, with its fields in the order of the server.
- A count, `distinct`, `show dbs`, and `show collections` show the column `value`. A number stays a number, and a text stays a text.
- A write shows the number of changed documents: `n` for an insert or a delete, and the changed documents plus the upserted documents for an update.
- Another command shows its answer as one `document` row.
- The row cap of a console stops the read. SQLN then closes the cursor on the server.

## Collection tabs

`Enter` on a collection in the explorer opens a collection tab:

- **Filter** takes one filter document, such as `{status: "A", total: {$gt: 100}}`.
- **Order** takes one sort document, such as `{total: -1}`.
- The pages use `skip` and `limit`. A late page is slow on a large collection, as `OFFSET` in SQL.
- The total uses `countDocuments` with the filter.
- A click on the column header does not sort, because the tab has one column. Write the sort document in **Order**.

## Read-only connections

MongoDB does not mark its commands as reads, so SQLN has a fixed list of reads. A read-only connection runs only these:

- `find`, `findOne`, `countDocuments`, `estimatedDocumentCount`, `distinct`, `getIndexes`, `show dbs`, `show collections`, and `getCollectionNames`.
- `aggregate` without a `$out` or `$merge` stage.
- `runCommand` and `adminCommand` with a read command, such as `find`, `count`, `listCollections`, `collStats`, `dbStats`, `serverStatus`, or `explain`.

A production connection asks before each command out of this list. The auto-refresh repeats only these reads.

## Stop a command

**Stop** finds the operation of the command on the server, and SQLN kills it with `killOp`. SQLN puts the key `sqln-<id>` at the start of the comment of each command, before the text of a `comment` that you write. A stop finds its operation by that key, so it never kills a command of another console with the same comment. A user can kill an own operation without a special role. The statement time limit uses the same path.

SQLN refuses `watch()` and `$changeStream` in all execution modes because they do not end.

## AI completion and MCP

The AI completion and the MCP agents get a short guide of this syntax (`syntax.MongoDB` of `get_context`). Without full access, an agent runs only the reads of the list above.

Without the interface, `sqln help mongodb` prints the same guide, and `sqln describe <target>` lists the collections.

## Limits

- No transactions, grid editing, query parameters, ER diagram, schema compare, or import.
- JavaScript does not run: no variables, functions, loops, or expressions such as `new Date() - 1000`.
- A missing field and `null` differ only inside the JSON text.
- The AI completion gets the names of the collections, without their fields.
- An `Int64` beyond ±(2^53 − 1) shows as `{"$numberLong": "…"}`, so it keeps its value. A smaller `Int64` is a plain number, and the console reads it back as an `Int32` or a double with the same value.
- `readPreference` applies to the reads of a console and of a collection tab, not to the explorer. `retryReads`, `retryWrites`, and `w` do not apply to the commands of a console. To set a write concern, write `writeConcern` in the command of `runCommand`.
- A write of many documents is not one unit. After a stop or a time limit, some documents can have changed, and **Messages** tells it.
- Without a CA file, only the system roots verify the server.
- One host for each connection.
- A wrong password and an unknown user give the same error.
