"""Serve fixed AI answers for a screenshot without an AI provider.

The server speaks the chat protocol of an OpenAI-compatible endpoint: it answers
`POST /chat/completions` with one choice and `GET /models` with an empty list. The system
message of the request chooses the answer: a completion or an explanation.
"""

import json
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread

COMPLETION = "WHERE o.status IN ('paid', 'shipped')\nORDER BY o.total DESC;"

EXPLANATION = """The likely cause
----------------
The statement reads the table `orders`, but the catalog of `store` has no table with
that name. SQLite reports an unknown column as "no such column", so the name resolved:
the table exists, and the statement uses a column that it does not have.

What to check
-------------
1. The columns of `orders`: `id`, `customer_id`, `product_id`, `quantity`, `total`,
   and `status`.
2. The spelling of the column: `totals` is not a column, `total` is.

A corrected statement
---------------------
SELECT id, total FROM orders WHERE total > 100;
"""


def answer(system):
    if "You complete SQL" in system:
        return COMPLETION
    return EXPLANATION


class AiHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.reply({"object": "list", "data": []})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        system = "".join(
            message.get("content", "") for message in body["messages"] if message["role"] == "system"
        )
        self.reply({
            "choices": [{"message": {"role": "assistant", "content": answer(system)},
                         "finish_reason": "stop"}],
        })

    def reply(self, value):
        content = json.dumps(value).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    def log_message(self, *_):
        pass


@contextmanager
def ai_server():
    with ThreadingHTTPServer(("127.0.0.1", 0), AiHandler) as server:
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server.server_port
        finally:
            server.shutdown()
            thread.join()
