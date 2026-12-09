# SQLN MongoDB language

A MongoDB connection accepts a subset of the `mongosh` syntax, not SQL and not JavaScript. Write one command in each statement. A command can use more lines. A line that starts with `.` continues the command of the line before it. A `;` ends a command.

## Commands

show dbs | show collections
db.getCollectionNames() | db.createCollection("name", {options}) | db.dropDatabase()
db.runCommand({command}) | db.adminCommand({command})
db.getSiblingDB("other").collection.method(...)

Collection methods: db.users.method(...) or db.getCollection("my-users").method(...)
- find(filter, projection), then .sort({field: 1}) .skip(n) .limit(n) .projection({...}) .hint(...)
- findOne(filter, projection)
- aggregate([stages], {options})
- countDocuments(filter, {skip, limit, hint, maxTimeMS, collation}) | estimatedDocumentCount() | distinct("field", filter)
- insertOne(document) | insertMany([documents])
- updateOne(filter, update, {upsert: true}) | updateMany(filter, update) | replaceOne(filter, document)
- The update of updateOne and updateMany starts with a $ operator, such as {$set: {...}}, or is a pipeline. The document of replaceOne has no $ operators.
- deleteOne(filter) | deleteMany(filter)
- createIndex({field: 1}, {unique: true}) | dropIndex("name") | getIndexes() | drop()

## Values

Documents with names without quotes, texts in single or double quotes, numbers, true, false, null, arrays, /regex/i, ObjectId("24 hex digits"), ISODate("2026-11-10T12:00:00Z"), NumberLong("9007199254740993"), NumberDecimal("12.50"), UUID("…"), Timestamp(t, i), MinKey(), MaxKey(). Extended JSON forms such as {"$oid": "…"} and {"$date": "…"} also work.
A whole number in the 32-bit range is an int, and other numbers are doubles. Use NumberLong for 64-bit numbers.

## Results

A command that reads documents shows one column, `document`, with each document as Extended JSON. A count or a list of values shows the column `value`. A write shows the number of changed documents.

## Not supported

JavaScript variables, functions, loops, and expressions; `use` (use the database selector of the console); watch() and $changeStream (they do not end); cursor methods other than the ones above, .pretty(), and .toArray(); transactions.

## Rules

- Field names and values must match the case of the data.
- Use $-operators in filters: {age: {$gte: 18}}, {status: {$in: ["A", "B"]}}, {name: /^ann/i}.
- A field with a dot in a filter takes quotes: {"address.city": "Lisbon"}.
- Bound a large read with .limit(n) or a $limit stage.
- $out and $merge write data.

## Examples

```javascript
db.orders.find({status: "FAILED", total: {$gt: 100}}, {_id: 0, customer: 1, total: 1})
  .sort({createdAt: -1})
  .limit(20)
```

```javascript
db.orders.aggregate([
  {$match: {createdAt: {$gte: ISODate("2026-11-01T00:00:00Z")}}},
  {$group: {_id: "$customer", total: {$sum: "$total"}}},
  {$sort: {total: -1}},
  {$limit: 10}
])
```

```javascript
db.users.updateOne({_id: ObjectId("6553f1a2b4c5d6e7f8091a2b")}, {$set: {active: false}})
```

```javascript
db.users.countDocuments({tags: "vip"})
```

```javascript
db.runCommand({collStats: "orders"})
```
