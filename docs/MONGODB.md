# MongoDB guide

This guide shows how to work with MongoDB in SQLN. A MongoDB console accepts a subset of the `mongosh` syntax. It does not run JavaScript, and it does not run SQL.

## Contents

- [Connect](#connect)
- [Configure the connection](#configure-the-connection)
- [Connection texts and options](#connection-texts-and-options)
- [Explore the databases](#explore-the-databases)
- [Write commands](#write-commands)
- [Values](#values)
- [Results](#results)
- [Collection tabs](#collection-tabs)
- [Read-only connections](#read-only-connections)
- [Stop a command](#stop-a-command)
- [AI completion and MCP](#ai-completion-and-mcp)
- [Troubleshooting](#troubleshooting)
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

## Configure the connection

In the explorer, press `a` to add a connection, then choose **MongoDB** in **Type**. The form has the sections **General**, **Address**, **Credentials**, **Security**, and **Options**.

![General section of a new MongoDB connection with the MongoDB type and a name](images/mongodb-form-general.png)

| Field | Value | Notes |
|---|---|---|
| **Type** | MongoDB | The icon in the explorer is `mg`. |
| **Name** | Any name, such as `shop-prod` | Unique in its scope. |
| **Folder** | Optional | Groups connections in the explorer. |
| **Scope** | Project or Global | A project connection is saved in `.sqln/config.json`. |

The **Address** section holds the server and the start database:

![Address section with the host, port, and database of a MongoDB server](images/mongodb-form-address.png)

| Field | Default | Notes |
|---|---|---|
| **Host or socket** | Empty | One host name or IP address. Do not write the scheme. For a replica set, use a SRV host or add `replicaSet` to the text. |
| **SRV record** | Off | Turn it on for a `mongodb+srv` host. The port hides, and the connection always uses TLS. |
| **Port** | 27017 | The port of the server. |
| **Database** | `test` | The start database of each console. |

The **Credentials** section holds the user:

![Credentials section with the user of a MongoDB connection](images/mongodb-form-credentials.png)

| Field | Notes |
|---|---|
| **User**, **Password** | The user. Leave both empty for a server without authentication. |
| **Credential** | **Session only** keeps the password in memory. **System vault** saves it in the Keychain or Secret Service. |

The **Options** section holds the databases that the explorer shows, plus the shared settings:

| Field | Default | Notes |
|---|---|---|
| **Databases** | Empty (all) | The databases that the explorer shows, after the **Database** of the address. |
| **Pool limit** | 5 | The number of connections. |
| **Read only** | Off | Runs only the known reads. See [Read-only connections](#read-only-connections). |
| **Production** | Off | Asks before each command outside the read list. |

The form has no field for the driver parameters, such as `authSource` and `replicaSet`. Put them in the connection text, and the form keeps them through an edit.

## Connection texts and options

The command line and the URI entry of the form accept the same connection text:

```text
mongodb://alice:secret@db.example.com:27017/shop?authSource=admin&replicaSet=rs0&tls=true
```

| Part | Values |
|---|---|
| Scheme | `mongodb` or `mongodb+srv`. An SRV text has no port and always uses TLS. |
| User and password | Optional. The password is percent-encoded. |
| Host, port, database | The server and the start database. The default port is 27017. |
| `authSource` | The authentication database. Without it, the path is also the authentication database. |
| `authMechanism` | The mechanism, such as `SCRAM-SHA-256` or `SCRAM-SHA-1`. |
| `replicaSet` | The name of the replica set. |
| `readPreference` | Such as `primary`, `secondary`, or `nearest`. |
| `retryWrites`, `retryReads` | `true` or `false`. |
| `w` | The write concern, such as `majority`. |
| `appName` | The name that the server shows for the client. |
| `directConnection` | `true` connects to that server only. |
| `tls` | `true` or `false`. A remote address uses verified TLS without it. |

`config.json` keeps the settings under the connection:

| Key | Meaning |
|---|---|
| `host`, `port`, `database`, `username` | The server and the start database. |
| `srv` | `true` for a `mongodb+srv` host. |
| `mongodbOptions` | An object of the driver parameters, such as `{"authSource": "admin", "replicaSet": "rs0"}`. |

The password stays in the vault. The form keeps `mongodbOptions` through an edit, so a parameter of the text stays after you change another field.

## Explore the databases

The explorer shows the databases that the user can read, and the collections and views of each database. The `system.` collections stay hidden; a command can still read them. The database of the console is always on the list, also when it has no collection yet.

![MongoDB connection in the explorer with the shop database, its collections, and the document type of a collection](images/mongodb-explorer.png)

Choose the database of a console in the database selector. `use <db>` is refused, because a console session goes back to the pool after each run.

## Write commands

Write one command in each statement. A command can use more lines: a line that starts with `.` continues the command of the line before it. A `;` also ends a command. Comments are `//` and `/* */`.

```javascript
show dbs
show collections
db.getCollectionNames()
```

![A `find` of the orders with the status paid, with two `document` rows under the editor](images/mongodb-find.png)

A `find` returns the documents that pass its filter, as relaxed Extended JSON. The filter takes the operators of MongoDB on each field, and `$and`, `$or`, and `$nor` to join conditions:

```javascript
db.orders.find({
  total: {$gt: 100},
  status: {$in: ["paid", "shipped"]},
  customer: {$regex: "^alex", $options: "i"}
}).sort({total: -1}).skip(1).limit(10)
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
![An `aggregate` with a `$group` stage by status, with the number of orders and their total in three rows](images/mongodb-aggregate.png)

An `aggregate` takes a pipeline, which can use more lines:

```javascript
db.orders.aggregate([
  {"$group": {
    "_id": "$status",
    "orders": {"$sum": 1},
    "total": {"$sum": "$total"}
  }}
])
```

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
- The filter accepts the operators of a `find`, such as `{total: {$gt: 100}, status: {$in: ["paid", "shipped"]}}`.

![The collection tab of the orders with a filter of the total and the status in WHERE, and two `document` rows](images/mongodb-where.png)
- A click on the column header does not sort, because the tab has one column. Write the sort document in **Order**.

![The collection tab of the orders with a WHERE and an ORDER BY filter, and four `document` rows](images/mongodb-table.png)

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

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `MongoDB refused the user or the password.` | Check the user, the password, and `authSource`. Without `authSource`, the path is also the authentication database. |
| `Write one host.` | A plain `mongodb://` text holds one host. Add `replicaSet=<name>` to one member, or use `mongodb+srv://`. |
| `MongoDB reads the client certificate and its key from one PEM file.` | Put the certificate and its key in one PEM file, and give that file as both the certificate and the key. |
| `SQLN found no system root certificates for MongoDB.` | The system has no root certificates. Give the **CA file** of the server. |
| `The MongoDB database name needs 1 to 63 characters…` | Fix the name: no spaces, and none of `/ \ . " $ * < > : | ?`. |
| `Write a sort document in Order, such as {age: -1}.` | A click on a column does not sort a collection tab. Write the sort document in **Order**. |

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
