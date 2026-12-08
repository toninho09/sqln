"""A local Redis server that answers the RESP2 protocol of the SQLN driver.

It keeps a small keyspace: a string, a hash, a set, a list, and a sorted set.
`MONITOR` and `SUBSCRIBE` stream live lines until the client closes the connection.
"""

import socketserver
import threading
import time
from contextlib import contextmanager

# The keys of the keyspace, in the order the explorer shows them after a SCAN.
STRINGS = {"greeting": "hello sqln"}
HASHES = {"user:1": [("name", "ana"), ("city", "Lisbon"), ("plan", "pro"), ("seats", "3")]}
SETS = {"tags": ["news", "offers", "alerts"]}
LISTS = {"queue": ["a", "b", "c"]}
ZSETS = {"scores": [("ana", "10"), ("bob", "7"), ("cleo", "12")]}
KEYS = sorted([*STRINGS, *HASHES, *SETS, *LISTS, *ZSETS])
# The pages of a hash or a set in a key tab, before the last page of HSCAN/SSCAN.
PAGE = 3
# The time between two live lines.
LIVE = 0.4


def simple(text):
    return f"+{text}\r\n".encode()


def error(text):
    return f"-ERR {text}\r\n".encode()


def integer(value):
    return f":{value}\r\n".encode()


def bulk(value):
    if value is None:
        return b"$-1\r\n"
    data = value if isinstance(value, bytes) else str(value).encode()
    return b"$" + str(len(data)).encode() + b"\r\n" + data + b"\r\n"


def array(items):
    if items is None:
        return b"*-1\r\n"
    head = b"*" + str(len(items)).encode() + b"\r\n"
    return head + b"".join(items)


def flat(pairs):
    """The flat array of a hash: field, value, field, value."""
    return array([bulk(item) for pair in pairs for item in pair])


def hello():
    """The RESP3 map of `HELLO`: the server is Redis and speaks protocol 3."""
    pairs = [("server", "redis"), ("version", "7.4.0"), ("proto", integer(3)),
             ("id", integer(1)), ("mode", integer(0)), ("role", "master")]
    head = b"%" + str(len(pairs)).encode() + b"\r\n"
    parts = []
    for key, value in pairs:
        parts.append(bulk(key))
        parts.append(value if isinstance(value, bytes) else bulk(value))
    return head + b"".join(parts)


def slice_items(items, start, stop):
    """The slice of a list or a sorted set, as `LRANGE` and `ZRANGE` read it."""
    size = len(items)
    start = start if start >= 0 else size + start
    stop = stop if stop >= 0 else size + stop
    start, stop = max(start, 0), min(stop, size - 1)
    return items[start:stop + 1] if start <= stop else []


def read_command(stream):
    """One command of the client: a RESP array, or an inline line."""
    first = stream.readline().strip()
    if not first:
        return None
    if not first.startswith(b"*"):
        return [part.decode() for part in first.split()]
    count = int(first[1:])
    args = []
    for _ in range(count):
        head = stream.readline().strip()
        length = int(head[1:])
        args.append(stream.read(length))
        stream.read(2)
    return [arg.decode() for arg in args]


def page_reply(verb, key, cursor):
    """One page of HSCAN or SSCAN: the first page leaves the cursor of the next one."""
    if verb == b"HSCAN":
        pairs = HASHES.get(key, [])
        page = pairs[:PAGE] if cursor == "0" else pairs[PAGE:]
        items = [item for pair in page for item in pair]
    else:
        values = SETS.get(key, [])
        items = (values[:PAGE] if cursor == "0" else values[PAGE:])
    next_cursor = "1" if cursor == "0" else "0"
    return array([bulk(next_cursor), array([bulk(item) for item in items])])


def handle(stream):
    """Answers the commands of one connection until it closes."""
    while True:
        command = read_command(stream)
        if command is None:
            return
        verb, *args = command
        verb = verb.upper().encode()
        if verb == b"PING":
            stream.write(simple("PONG"))
        elif verb == b"HELLO":
            stream.write(hello())
        elif verb == b"CLIENT":
            stream.write(integer(1) if args and args[0].upper() == "ID" else simple("OK"))
        elif verb == b"INFO":
            stream.write(bulk(f"# Keyspace\r\ndb0:keys={len(KEYS)},expires=0,avg_ttl=0\r\n"))
        elif verb == b"DBSIZE":
            stream.write(integer(len(KEYS)))
        elif verb == b"SCAN":
            stream.write(array([bulk("0"), array([bulk(key) for key in KEYS])]))
        elif verb == b"TYPE":
            key = args[0] if args else ""
            kind = ("string" if key in STRINGS else "hash" if key in HASHES else "set" if key in SETS
                    else "list" if key in LISTS else "zset" if key in ZSETS else "none")
            stream.write(simple(kind))
        elif verb == b"GET":
            stream.write(bulk(STRINGS.get(args[0])))
        elif verb == b"HGETALL":
            stream.write(flat(HASHES.get(args[0], [])))
        elif verb in (b"HSCAN", b"SSCAN"):
            stream.write(page_reply(verb, args[0], args[1] if len(args) > 1 else "0"))
        elif verb in (b"LRANGE", b"ZRANGE"):
            items = LISTS.get(args[0]) or [pair[0] for pair in ZSETS.get(args[0], [])]
            start, stop = int(args[1]), int(args[2])
            stream.write(array([bulk(item) for item in slice_items(items, start, stop)]))
        elif verb == b"SMEMBERS":
            stream.write(array([bulk(item) for item in SETS.get(args[0], [])]))
        elif verb == b"MONITOR":
            stream.write(simple("MONITOR"))
            stream.flush()
            number = 0
            while True:
                time.sleep(LIVE)
                number += 1
                try:
                    stream.write(bulk(
                        f"17965155{number:02d}.000000 [0 127.0.0.1:6379] "
                        f'"SET" "cache:hit:{number}" "1"'))
                    stream.flush()
                except OSError:
                    return
        elif verb == b"SUBSCRIBE":
            channel = args[0] if args else ""
            stream.write(array([simple("subscribe"), bulk(channel), integer(1)]))
            stream.flush()
            while True:
                time.sleep(LIVE)
                try:
                    stream.write(array([
                        simple("message"), bulk(channel), bulk(f"news {int(time.time()) % 1000}"),
                    ]))
                    stream.flush()
                except OSError:
                    return
        elif verb == b"XREAD":
            stream.write(array([]))
        elif verb in (b"UNWATCH", b"DISCARD", b"SELECT"):
            stream.write(simple("OK"))
        else:
            stream.write(error(f"unknown command '{command[0]}'"))
        stream.flush()


class Handler(socketserver.BaseRequestHandler):
    def handle(self):
        with self.request.makefile("rwb") as stream:
            handle(stream)


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


@contextmanager
def redis_server():
    """Starts the fixture on a free port and yields it, then stops it."""
    server = Server(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        yield server.server_address[1]
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=2)