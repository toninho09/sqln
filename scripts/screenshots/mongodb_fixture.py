"""Serve fixed MongoDB answers for a screenshot without a database server.

The server speaks the part of the wire protocol that the driver of SQLN uses for a
read and a write: the handshake, the commands of the catalog, a cursor with its
`getMore`, and the commands of a write. A command without an answer gets `CommandNotFound`.
"""

import copy
import datetime
import os
import re
import socketserver
import struct
import threading
from contextlib import contextmanager


def _command(message):
    """The body of an `OP_MSG`, with the documents of each sequence joined to their key."""
    body, place = _decode_document(message, 21)
    length = struct.unpack_from("<i", message, 0)[0]
    while place < length:
        size, name_end = struct.unpack_from("<i", message, place)[0], message.index(b"\0", place + 5)
        name = message[place + 5:name_end].decode()
        body[name] = []
        end, item = place + size, name_end + 1
        while item < end:
            value, item = _decode_document(message, item)
            body[name].append(value)
        place = end
    return body


class ObjectId(bytes):
    """A 12-byte document identifier."""

    def __new__(cls, value):
        return super().__new__(cls, bytes.fromhex(value) if isinstance(value, str) else bytes(value))


class Int64(int):
    """An integer that keeps the 64-bit BSON type, such as a counter."""


class Array(list):
    """A list that keeps the BSON type of an array, such as a list of cursors."""


class Regex:
    """A regular expression of a filter, with its pattern and its flags."""

    def __init__(self, pattern, flags=""):
        self.pattern, self.flags = pattern, flags

    def __eq__(self, other):
        return isinstance(other, Regex) and (self.pattern, self.flags) == (other.pattern, other.flags)

    def __hash__(self):
        return hash((self.pattern, self.flags))

    def __repr__(self):
        return f"/{self.pattern}/{self.flags}"


# A database with its collections. Each collection has its documents in its order.
DATABASE = "shop"
COLLECTIONS = {
    "customers": [
        {"_id": ObjectId("6a1f0c0d0e0f0a0b0c0d0e01"), "name": "Alex Morgan", "city": "London", "since": datetime.datetime(2019, 4, 12)},
        {"_id": ObjectId("6a1f0c0d0e0f0a0b0c0d0e02"), "name": "Sam Rivera", "city": "Lisbon", "since": datetime.datetime(2021, 9, 3)},
        {"_id": ObjectId("6a1f0c0d0e0f0a0b0c0d0e03"), "name": "Taylor Chen", "city": "Toronto", "since": datetime.datetime(2020, 1, 20)},
    ],
    "orders": [
        {"_id": ObjectId("6b1f0c0d0e0f0a0b0c0d0e01"), "customer": "Alex Morgan", "items": 2, "total": 178.0, "status": "paid"},
        {"_id": ObjectId("6b1f0c0d0e0f0a0b0c0d0e02"), "customer": "Sam Rivera", "items": 1, "total": 89.0, "status": "pending"},
        {"_id": ObjectId("6b1f0c0d0e0f0a0b0c0d0e03"), "customer": "Taylor Chen", "items": 6, "total": 310.5, "status": "shipped"},
        {"_id": ObjectId("6b1f0c0d0e0f0a0b0c0d0e04"), "customer": "Alex Morgan", "items": 1, "total": 45.0, "status": "paid"},
    ],
}


# The description of the server, as its handshake and each heartbeat return it.
TOPOLOGY = {"processId": ObjectId("6b1a2c3d4e5f60718293a4b5"), "counter": Int64(0)}
SERVER = {
    "maxBsonObjectSize": 16777216, "maxMessageSizeBytes": 48000000, "maxWriteBatchSize": 100000,
    "localTime": datetime.datetime.now(datetime.UTC), "logicalSessionTimeoutMinutes": 30, "connectionId": 1,
    "minWireVersion": 0, "maxWireVersion": 25, "readOnly": False, "ok": 1.0,
}


# The BSON codec. Only the types of the answers above and of the commands of the driver.

def _integer_kind(value):
    """The BSON type of an integer: 32 bits when it fits, else 64 bits."""
    if isinstance(value, Int64) or not -(2**31) <= value < 2**31:
        return 0x12
    return 0x10


def _integer(value):
    return struct.pack("<q", value) if _integer_kind(value) == 0x12 else struct.pack("<i", value)

def _cstring(text):
    return text.encode() + b"\0"


def _element(kind, name, value):
    return bytes([kind]) + _cstring(name) + value


def _string(text):
    data = text.encode()
    return struct.pack("<i", len(data) + 1) + data + b"\0"


def _document(pairs):
    body = b"".join(_element(*pair) for pair in pairs)
    return struct.pack("<i", len(body) + 5) + body + b"\0"


def encode(value):
    """Encodes one Python value as the body of its BSON element."""
    if isinstance(value, bool):
        return bytes([value])
    if value is None:
        return b""
    if isinstance(value, ObjectId):
        return bytes(value)
    if isinstance(value, bytes):
        return struct.pack("<iQB", len(value), 0, 0) + value
    if isinstance(value, str):
        return _string(value)
    if isinstance(value, Regex):
        return _string(value.pattern) + _string(value.flags)
    if isinstance(value, float):
        return struct.pack("<d", value)
    if isinstance(value, int):
        return _integer(value)
    if isinstance(value, datetime.datetime):
        return struct.pack("<q", int(value.timestamp() * 1000))
    if isinstance(value, dict):
        return _document([(kind_of(item), key, encode(item)) for key, item in value.items()])
    if isinstance(value, Array):
        return _document([(kind_of(item), str(place), encode(item)) for place, item in enumerate(value)])
    if isinstance(value, (list, tuple)):
        return _document([(kind_of(item), str(place), encode(item)) for place, item in enumerate(value)])
    raise TypeError(type(value))


def kind_of(value):
    if isinstance(value, bool):
        return 0x08
    if value is None:
        return 0x0A
    if isinstance(value, Regex):
        return 0x0B
    if isinstance(value, ObjectId):
        return 0x07
    if isinstance(value, bytes):
        return 0x05
    if isinstance(value, str):
        return 0x02
    if isinstance(value, float):
        return 0x01
    if isinstance(value, datetime.datetime):
        return 0x09
    if isinstance(value, dict):
        return 0x03
    if isinstance(value, (list, tuple)):
        return 0x04
    return _integer_kind(value)


def document(value):
    return _document([(kind_of(item), key, encode(item)) for key, item in value.items()])


def _decode_element(data, place):
    kind = data[place]
    end = data.index(b"\0", place + 1)
    name = data[place + 1:end].decode()
    value, place = _decode_value(kind, data, end + 1)
    return name, value, place


def _decode_value(kind, data, place):
    if kind == 0x01:
        return struct.unpack_from("<d", data, place)[0], place + 8
    if kind == 0x02:
        length = struct.unpack_from("<i", data, place)[0]
        return data[place + 4:place + 4 + length - 1].decode(), place + 4 + length
    if kind == 0x03:
        return _decode_document(data, place)
    if kind == 0x04:
        value, place = _decode_document(data, place)
        return [value[key] for key in sorted(value, key=int)], place
    if kind == 0x05:
        length, subtype = struct.unpack_from("<iB", data, place)
        place += 5
        raw = data[place:place + length]
        return (ObjectId(raw.hex()) if subtype == 0x04 and len(raw) == 12 else raw), place + length
    if kind == 0x07:
        return ObjectId(data[place:place + 12].hex()), place + 12
    if kind == 0x08:
        return bool(data[place]), place + 1
    if kind in (0x09, 0x70):
        return struct.unpack_from("<q", data, place)[0], place + 8
    if kind == 0x0A:
        return None, place
    if kind == 0x0B:
        # A regular expression holds two texts that end with a zero character.
        end = data.index(0, place)
        pattern = data[place:end].decode()
        start = end + 1
        end = data.index(0, start)
        return Regex(pattern, data[start:end].decode()), end + 1
    if kind == 0x10:
        return struct.unpack_from("<i", data, place)[0], place + 4
    if kind in (0x0C, 0x0D, 0x0E, 0x63):  # database pointer, code, and symbol
        length = struct.unpack_from("<i", data, place)[0]
        return data[place + 4:place + 4 + length], place + 4 + length
    if kind == 0x12:
        return struct.unpack_from("<q", data, place)[0], place + 8
    if kind in (0x0F, 0x64):
        length = struct.unpack_from("<i", data, place)[0]
        return data[place:place + length], place + length
    if kind in (0xFF, 0x7F):
        return kind, place
    raise ValueError(f"BSON type {kind}")


def _decode_document(data, place=0):
    end = place + struct.unpack_from("<i", data, place)[0]
    place += 4
    value = {}
    while data[place] != 0:
        name, item, place = _decode_element(data, place)
        value[name] = item
    return value, end


def cursor(name, first_batch, database=DATABASE, identifier=0):
    """A command answer with a cursor, as a driver without a document sequence gets it."""
    ns = f"{database}.{name}"
    return {
        "cursor": {"firstBatch": first_batch, "id": Int64(identifier), "ns": ns},
        "ok": 1.0,
    }


# The data of the server. Each server starts with a copy of `COLLECTIONS`, and the writes change it.
STATE = {}
ID_INDEX = {"v": 2, "key": {"_id": 1}, "name": "_id_"}


def _reset():
    STATE.clear()
    STATE["databases"] = {DATABASE: copy.deepcopy(COLLECTIONS)}
    STATE["indexes"] = {(DATABASE, name): [dict(ID_INDEX)] for name in COLLECTIONS}
    STATE["next"] = 0x70


def _documents(database, name):
    return STATE["databases"].get(database, {}).get(name, [])


def _new_id():
    """An identifier of 12 bytes that grows, as the ones of a server."""
    STATE["next"] += 1
    return ObjectId(f"70f1a2b3c4d5e{STATE['next']:08x}")


def _comparable(value):
    """A key that orders the values of a type, and keeps the types apart."""
    if value is None:
        return (0, 0)
    if isinstance(value, bool):
        return (1, int(value))
    if isinstance(value, (int, float)):
        return (1, value)
    if isinstance(value, str):
        return (2, value)
    if isinstance(value, (bytes, datetime.datetime)):
        return (3, bytes(value) if isinstance(value, bytes) else str(value))
    return (4, str(value))


def _sort(documents, spec):
    for key, direction in reversed(list((spec or {}).items())):
        documents = sorted(documents, key=lambda document: _comparable(document.get(key)), reverse=direction < 0)
    return documents


def _project(documents, projection):
    """A projection with inclusion or with exclusion, not both."""
    projection = projection or {}
    if not projection:
        return documents
    keep = [key for key, value in projection.items() if value]
    fields = keep or [key for key in documents[0] if key not in projection] if documents else []
    return [{key: document[key] for key in fields if key in document} for document in documents]


def _compare(name, value, operand, options=None):
    """An operator of a field. A missing field fails each operator but `$ne`, `$nin`, and `$exists: false`."""
    if name == "$eq":
        return _same(value, operand)
    if name == "$ne":
        return not _same(value, operand)
    if name in ("$gt", "$gte", "$lt", "$lte"):
        try:
            return value is not None and {"$gt": value > operand, "$gte": value >= operand, "$lt": value < operand, "$lte": value <= operand}[name]
        except TypeError:
            return False
    if name == "$in":
        return any(_same(value, item) for item in operand)
    if name == "$nin":
        return not any(_same(value, item) for item in operand)
    if name == "$exists":
        return (value is not None) == operand
    if name == "$regex":
        pattern, flags = (operand.pattern, operand.flags) if isinstance(operand, Regex) else (operand, options)
        return isinstance(value, str) and re.search(pattern, value, _flags(flags)) is not None
    if name == "$all":
        return isinstance(value, list) and all(item in value for item in operand)
    if name == "$size":
        return isinstance(value, list) and len(value) == operand
    if name == "$elemMatch":
        return isinstance(value, list) and any(_passes(item, operand) if isinstance(item, dict) else _condition({"x": item}, "x", operand) for item in value)
    if name == "$mod":
        return isinstance(value, (int, float)) and value % operand[0] == operand[1]
    raise ValueError(f"no fixture answer for the operator {name}")




def _flags(options):
    return re.IGNORECASE if "i" in (options or "") else 0


def _same(left, right):
    """The equality of a filter, where a regular expression matches the text of the field."""
    if isinstance(right, Regex):
        return isinstance(left, str) and re.search(right.pattern, left, _flags(right.flags)) is not None
    return left == right


def _condition(document, key, value):
    """One condition of a filter document: a value, or the operators applied to the field."""
    if not isinstance(value, dict) or not any(name.startswith("$") for name in value):
        return _same(document.get(key), value)
    for name, item in value.items():
        if name == "$options":
            continue
        if name == "$not":
            if all(_condition(document, key, {inner: each}) for inner, each in item.items() if inner != "$options"):
                return False
        elif not _compare(name, document.get(key), item, value.get("$options")):
            return False
    return True


def _passes(document, conditions):
    """A filter: each field, and `$and`, `$or`, and `$nor`."""
    for key, value in (conditions or {}).items():
        if key == "$and" and not all(_passes(document, item) for item in value):
            return False
        if key == "$or" and not any(_passes(document, item) for item in value):
            return False
        if key == "$nor" and any(_passes(document, item) for item in value):
            return False
        if key not in ("$and", "$or", "$nor") and not _condition(document, key, value):
            return False
    return True


def _match(documents, query):
    return [document for document in documents if _passes(document, query)]


ACCUMULATORS = {"$sum": sum, "$avg": lambda values: sum(values) / len(values) if values else None, "$min": min, "$max": max}


def _group(documents, spec):
    groups = {}
    for document in documents:
        key = spec["_id"][1:] if isinstance(spec["_id"], str) else None
        groups.setdefault(document.get(key), []).append(document)
    rows = []
    for key, members in groups.items():
        row = {"_id": key}
        for field, expression in spec.items():
            if field == "_id":
                continue
            accumulator, source = next(iter(expression.items()))
            values = [member.get(source[1:]) if isinstance(source, str) else source for member in members]
            values = [value for value in values if value is not None] if accumulator in ("$sum", "$avg") else values
            row[field] = ACCUMULATORS[accumulator](values)
        rows.append(row)
    return rows


def _stages(documents, pipeline):
    """The stages of a pipeline that a guide shows: `$match`, `$group`, `$sort`, `$skip`, `$limit`, `$count`, and `$project`."""
    for stage in pipeline or []:
        name = next(iter(stage))
        if name == "$match":
            documents = _match(documents, stage[name])
        elif name == "$group":
            documents = _group(documents, stage[name])
        elif name == "$sort":
            documents = _sort(documents, stage[name])
        elif name == "$skip":
            documents = documents[stage[name]:]
        elif name == "$limit":
            documents = documents[: stage[name]]
        elif name == "$count":
            documents = [{"_id": stage[name], "n": len(documents)}] if documents else []
        elif name == "$project":
            documents = _project(documents, stage[name])
        else:
            raise ValueError(f"no fixture answer for the stage {name}")
    return documents


def _set(document, key, value):
    """Sets a field, with a dot in its name for a field of a document."""
    head, _, tail = key.partition(".")
    if not tail:
        document[head] = value
    else:
        _set(document.setdefault(head, {}), tail, value)


def _change(document, update):
    """An update of `$set`, `$unset`, `$inc`, `$mul`, and `$rename`, as operators or as a pipeline."""
    for stage in update if isinstance(update, list) else [update]:
        for name, changes in stage.items():
            for key, value in changes.items():
                if name == "$set":
                    _set(document, key, value)
                elif name == "$unset":
                    document.pop(key, None)
                elif name == "$inc":
                    document[key] = document.get(key, 0) + value
                elif name == "$mul":
                    document[key] = document.get(key, 1) * value
                elif name == "$rename":
                    document[value] = document.pop(key)
                else:
                    raise ValueError(f"no fixture answer for the update {name}")


# The fields of each command, which are not its name.
FIELDS = {"$db", "lsid", "$clusterTime", "$readPreference", "$audit", "apiVersion", "apiStrict", "apiDeprecationErrors", "readConcern", "comment", "$namespace"}


class Connection(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            self.serve()
        except (OSError, ValueError, IndexError, struct.error):
            # A message of another protocol ends the connection.
            pass

    def serve(self):
        while True:
            head = self.request.recv(16)
            if len(head) < 16:
                return
            length, _, _, opcode = struct.unpack("<iiii", head)
            message = head
            while len(message) < length:
                part = self.request.recv(length - len(message))
                if not part:
                    return
                message += part
            if opcode == 2013:
                self.command(message)

    def command(self, message):
        request = struct.unpack_from("<i", message, 4)[0]
        flags = struct.unpack_from("<I", message, 16)[0]
        self.log(message)
        body = _command(message)
        try:
            answer = self.answer(body)
        except (KeyError, ValueError) as error:
            answer = {"ok": 0.0, "errmsg": f"no fixture answer: {error}", "code": 59, "codeName": "CommandNotFound"}
        if answer is not None:
            data = document(answer)
            # The answer names the request, so the driver hands it to the right call.
            response = struct.pack("<iiii", 16 + 4 + 1 + len(data), 2, request, 2013)
            # An awaited heartbeat streams, so its answer keeps the `moreToCome` bit.
            response += struct.pack("<I", flags & 1) + b"\0" + data
            self.request.sendall(response)

    def log(self, message):
        """Writes each command, so a new command of the driver gets found."""
        path = os.environ.get("SQLN_MONGODB_LOG")
        if not path:
            return
        try:
            text = repr(_command(message))
        except (ValueError, IndexError, struct.error):
            text = "decode failed"
        with open(path, "a") as log:
            print(text[:600], file=log)
            if path.endswith(".hex"):
                print(message.hex(), file=log)

    def answer(self, body):
        database = body.get("$db", DATABASE)
        name = next((key for key in body if key not in FIELDS), "$empty")
        if name in ("hello", "ismaster", "isMaster"):
            # The fields of the answer of a server, in its order.
            if "helloOk" in body:
                return {"helloOk": True, "ismaster": True, "topologyVersion": TOPOLOGY, **SERVER}
            return {"isWritablePrimary": True, "topologyVersion": TOPOLOGY, **SERVER}
        if name == "ping":
            return {"ok": 1.0}
        if name == "listDatabases":
            return {"ok": 1.0, "databases": [
                {"name": key, "sizeOnDisk": 1, "empty": not value} for key, value in STATE["databases"].items()]}
        if name == "listCollections":
            return cursor("$cmd.listCollections", [{"name": key, "type": "collection"} for key in STATE["databases"].get(database, {})], database)
        if name == "listIndexes":
            indexes = STATE["indexes"].get((database, body["listIndexes"]))
            if indexes is None:
                return {"ok": 0.0, "errmsg": "ns does not exist", "code": 26, "codeName": "NamespaceNotFound"}
            return cursor(f"{database}.$cmd.listIndexes", [dict(index) for index in indexes], database)
        if name == "find":
            documents = _match(_documents(database, body["find"]), body.get("filter"))
            documents = _sort(documents, body.get("sort"))[body.get("skip", 0):]
            documents = _project(documents, body.get("projection"))
            return cursor(body["find"], documents[: body["limit"]] if body.get("limit") else documents, database)
        if name == "aggregate":
            collection = body["aggregate"]
            if not isinstance(collection, str):
                raise ValueError("an aggregate without a collection")
            return cursor(collection, _stages(_documents(database, collection), body.get("pipeline")), database)
        if name == "count":
            return {"n": len(_match(_documents(database, body["count"]), body.get("query"))), "ok": 1.0}
        if name == "distinct":
            found = _match(_documents(database, body["distinct"]), body.get("query"))
            return {"values": Array(list(dict.fromkeys(document[body["key"]] for document in found if body["key"] in document))), "ok": 1.0}
        if name == "insert":
            for document in body["documents"]:
                document.setdefault("_id", _new_id())
                STATE["databases"].setdefault(database, {}).setdefault(body["insert"], []).append(document)
                STATE["indexes"].setdefault((database, body["insert"]), [dict(ID_INDEX)])
            return {"n": len(body["documents"]), "ok": 1.0}
        if name == "update":
            matched = modified = 0
            for change in body["updates"]:
                found = _match(_documents(database, body["update"]), change["q"])
                for document in found[: None if change.get("multi") else 1]:
                    if isinstance(change["u"], dict) and not any(key.startswith("$") for key in change["u"]):
                        identifier = document["_id"]
                        document.clear()
                        document.update(change["u"])
                        document["_id"] = identifier
                    else:
                        _change(document, change["u"])
                    modified += 1
                matched += len(found)
            return {"n": matched, "nModified": modified, "ok": 1.0}
        if name == "delete":
            documents = _documents(database, body["delete"])
            deleted = 0
            for change in body["deletes"]:
                found = _match(documents, change["q"])[: change.get("limit") or None]
                for document in found:
                    documents.remove(document)
                deleted += len(found)
            return {"n": deleted, "ok": 1.0}
        if name == "createIndexes":
            indexes = STATE["indexes"].setdefault((database, body["createIndexes"]), [dict(ID_INDEX)])
            before = len(indexes)
            for index in body["indexes"]:
                if not any(each["name"] == index["name"] for each in indexes):
                    indexes.append({"v": 2, "key": dict(index["key"]), "name": index["name"]})
            return {"numIndexesBefore": before, "numIndexesAfter": len(indexes), "ok": 1.0}
        if name == "dropIndexes":
            indexes = STATE["indexes"][database, body["dropIndexes"]]
            keep = [index for index in indexes if index["name"] == "_id_"] if body["index"] == "*" else [index for index in indexes if index["name"] != body["index"]]
            del indexes[:]
            indexes.extend(keep)
            return {"nIndexesWas": len(keep), "ok": 1.0}
        if name == "drop":
            if body["drop"] not in STATE["databases"].get(database, {}):
                return {"ok": 0.0, "errmsg": "ns not found", "code": 26, "codeName": "NamespaceNotFound"}
            del STATE["databases"][database][body["drop"]]
            return {"ns": f"{database}.{body['drop']}", "nIndexesWas": len(STATE["indexes"].pop((database, body["drop"]), [])), "ok": 1.0}
        if name == "create":
            if body["create"] in STATE["databases"].get(database, {}):
                return {"ok": 0.0, "errmsg": "collection already exists", "code": 48, "codeName": "NamespaceExists"}
            STATE["databases"].setdefault(database, {})[body["create"]] = []
            return {"ok": 1.0}
        if name == "dropDatabase":
            STATE["databases"].pop(database, None)
            return {"db": database, "dropped": database, "ok": 1.0}
        if name == "dbStats":
            collections = STATE["databases"].get(database, {})
            return {"db": database, "collections": len(collections), "objects": sum(len(value) for value in collections.values()), "ok": 1.0}
        if name == "getMore":
            return {"cursor": {"nextBatch": [], "id": Int64(0), "ns": f"{database}.{body.get('collection')}"}, "ok": 1.0}
        if name == "killCursors":
            return {"cursors": Array([Int64(0)]), "ok": 1.0}
        return {"ok": 0.0, "errmsg": f"no fixture answer for {name}", "code": 59, "codeName": "CommandNotFound"}


@contextmanager
def mongodb_server():
    with socketserver.ThreadingTCPServer(("127.0.0.1", 0), Connection) as server:
        _reset()
        server.daemon_threads = True
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server.server_address[1]
        finally:
            server.shutdown()
            thread.join()
