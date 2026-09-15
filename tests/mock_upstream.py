"""Mock upstream docker calendar (sans auth, comme le reel sur loopback)."""
import json
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 13000
TOOLS = [{"name": n} for n in (
    "get-current-time", "get-event", "get-freebusy", "list-calendars",
    "list-colors", "list-events", "search-events",
    "create-event", "update-event", "delete-event",
    "create-events", "respond-to-event", "manage-accounts")]


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _send(self, obj, code=200):
        body = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        length = int(self.headers.get("content-length", 0) or 0)
        try:
            data = json.loads(self.rfile.read(length) or b"{}")
        except Exception:
            return self._send({"jsonrpc": "2.0", "id": None,
                               "error": {"code": -32700, "message": "parse"}})
        method = data.get("method")
        rid = data.get("id")
        if method == "initialize":
            return self._send({"jsonrpc": "2.0", "id": rid, "result": {
                "protocolVersion": "2025-11-25", "capabilities": {},
                "serverInfo": {"name": "google-calendar", "version": "mock"}}})
        if method == "tools/list":
            return self._send({"jsonrpc": "2.0", "id": rid, "result": {"tools": TOOLS}})
        return self._send({"jsonrpc": "2.0", "id": rid,
                           "error": {"code": -32601, "message": "unknown"}})


HTTPServer(("127.0.0.1", PORT), H).serve_forever()
