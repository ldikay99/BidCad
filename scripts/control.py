#!/usr/bin/env python3
"""BidCad for another program of this computer: the tools of `bidcad-cli mcp` over HTTP, with one drawing kept open between calls.

  python3 -I scripts/control.py serve                      the service: http://127.0.0.1:47320/mcp
  python3 -I scripts/control.py status                     is it there, and what is open
  python3 -I scripts/control.py tools [NAME]               the tools, or one with its data
  python3 -I scripts/control.py call TOOL ['{"json": 1}']  one call; pictures are saved and their path is printed

It listens on this computer only. Every request needs the key of ~/.config/bidcad/control.key (`Authorization: Bearer …`; made at
the first start, readable by its owner only), and requests of web pages are refused. The key opens the files of this user.
BIDCAD_CLI, BIDCAD_CONTROL_PORT and BIDCAD_CONTROL_KEY (a file) change the program, the port and the key.
"""
import base64
import hmac
import http.client
import http.server
import json
import os
import secrets
import subprocess
import sys
import threading
import time
from pathlib import Path

HOST = "127.0.0.1"
PORT = int(os.environ.get("BIDCAD_CONTROL_PORT") or 47320)
KEY = Path(os.environ.get("BIDCAD_CONTROL_KEY") or Path.home() / ".config/bidcad/control.key")
CLI = os.environ.get("BIDCAD_CLI") or str(Path.home() / ".local/share/bidcad/bidcad-cli")
PICTURES = Path.home() / ".cache/bidcad/control"
LARGEST = 32 * 1024 * 1024


def key(make: bool = False) -> str:
    if make and not KEY.exists():
        KEY.parent.mkdir(parents=True, exist_ok=True)
        with os.fdopen(os.open(KEY, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as f:
            f.write(secrets.token_urlsafe(32) + "\n")
    k = KEY.read_text(encoding="utf-8").strip()
    if len(k) < 32:
        raise ValueError(f"the key in {KEY} is too short: delete the file and start the service again")
    return k


class Program:
    """The running `bidcad-cli mcp`. A new one, with an empty drawing and a new session, takes the place of one that ended."""

    def __init__(self) -> None:
        self.turn = threading.Lock()  # one request at a time: they all work on the same drawing
        self.writing = threading.Lock()
        self.child: subprocess.Popen | None = None
        self.session = ""

    def alive(self) -> bool:
        return self.child is not None and self.child.poll() is None

    def ready(self) -> None:
        if not self.alive():
            self.child = subprocess.Popen([CLI, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            self.session = secrets.token_hex(16)

    def send(self, line: bytes) -> None:
        with self.writing:
            self.child.stdin.write(line + b"\n")
            self.child.stdin.flush()

    def ask(self, message: dict) -> bytes:
        self.send(json.dumps(message).encode())
        while line := self.child.stdout.readline():
            if json.loads(line).get("id") == message["id"]:
                return line
        self.child.wait()
        raise OSError("BidCad stopped while it worked on this; the drawing that was open is gone")

    def stop(self) -> None:
        if self.alive():
            self.child.stdin.close()
            try:
                self.child.wait(10)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version, sys_version = "BidCad", ""
    timeout = 120
    program: Program
    secret: str

    def log_message(self, *_: object) -> None:
        pass

    def answer(self, status: int, body: bytes = b"", **headers: str) -> None:
        self.send_response(status)
        for name, value in headers.items():
            self.send_header(name.replace("_", "-"), value)
        if body:
            self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        if status >= 400:
            self.close_connection = True  # what was sent may not have been read
            self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(body)

    def refuse(self, status: int, why: str, id_: object = None, **headers: str) -> None:
        self.answer(status, json.dumps({"jsonrpc": "2.0", "id": id_, "error": {"code": -32000, "message": why}}).encode(), **headers)

    def allowed(self) -> bool:
        given = (self.headers.get("Authorization") or "").encode()
        if self.headers.get("Origin") or self.headers.get("Host") not in (f"{HOST}:{PORT}", f"localhost:{PORT}"):
            self.refuse(403, "only programs of this computer")
        elif not hmac.compare_digest(given, b"Bearer " + self.secret.encode()):
            self.refuse(401, f"the key is in {KEY}", WWW_Authenticate="Bearer")
        elif self.path != "/mcp":
            self.refuse(404, "the address is /mcp")
        else:
            return True
        return False

    def do_GET(self) -> None:
        if self.allowed():
            self.refuse(405, "POST only", Allow="POST")

    do_DELETE = do_GET

    def do_POST(self) -> None:
        if not self.allowed():
            return
        try:
            size = int(self.headers.get("Content-Length") or "")
        except ValueError:
            return self.refuse(411, "Content-Length is missing")
        if not 0 < size <= LARGEST:
            return self.refuse(413, "the request is empty or too large")
        try:
            message = json.loads(self.rfile.read(size))
        except (ValueError, RecursionError):
            return self.refuse(400, "this is not JSON")
        if not isinstance(message, dict) or not isinstance(message.get("method"), str):
            return self.refuse(400, "one request at a time")
        p, id_ = self.program, message.get("id")
        if id_ is None:  # a notice: it does not wait for its turn, so that a render can be cancelled
            if p.alive():
                p.send(json.dumps(message).encode())
            return self.answer(202)
        try:
            with p.turn:
                p.ready()
                if message["method"] != "initialize" and self.headers.get("Mcp-Session-Id") != p.session:
                    return self.refuse(404, "begin with initialize: BidCad started again with an empty drawing", id_)
                reply, session = p.ask(message), p.session
        except (OSError, ValueError) as e:
            return self.refuse(502, str(e), id_)
        self.answer(200, reply, Mcp_Session_Id=session)


def serve() -> None:
    Handler.secret, Handler.program = key(make=True), Program()
    server = http.server.ThreadingHTTPServer((HOST, PORT), Handler)
    server.daemon_threads = True
    print(f"BidCad answers at http://{HOST}:{PORT}/mcp; the key is in {KEY}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        Handler.program.stop()


class Client:
    def __init__(self) -> None:
        self.headers = {"Authorization": f"Bearer {key()}", "Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
        self.about = self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "control.py", "version": "1"}})

    def ask(self, method: str, params: dict) -> dict:
        c = http.client.HTTPConnection(HOST, PORT, timeout=900)
        try:
            c.request("POST", "/mcp", json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}), self.headers)
            r = c.getresponse()
            d = json.loads(r.read())
            self.headers["Mcp-Session-Id"] = r.getheader("Mcp-Session-Id") or ""
        finally:
            c.close()
        if "error" in d:
            sys.exit("ERROR: " + d["error"]["message"])
        return d["result"]


def show(result: dict) -> int:
    for part in result.get("content", []):
        if part.get("type") == "image":
            PICTURES.mkdir(parents=True, exist_ok=True)
            path = PICTURES / f"{time.strftime('%Y%m%d-%H%M%S')}-{secrets.token_hex(2)}.png"
            path.write_bytes(base64.b64decode(part["data"]))
            print(f"picture: {path}")
        elif part.get("text"):
            print(part["text"])
    return 1 if result.get("isError") else 0


def main(a: list[str]) -> int:
    if a == ["serve"]:
        serve()
        return 0
    if not a or a[0] not in ("status", "tools", "call") or (a[0] == "call" and len(a) < 2):
        print(__doc__)
        return 2
    try:
        arguments = json.loads(a[2]) if a[0] == "call" and a[2:] else {}
    except ValueError as e:
        sys.exit(f"ERROR: the data is not JSON: {e}")
    try:
        c = Client()
    except (OSError, http.client.HTTPException) as e:
        sys.exit(f"ERROR: the service does not answer ({e}). Start it with: systemctl --user start bidcad-control")
    if a[0] == "call":
        return show(c.ask("tools/call", {"name": a[1], "arguments": arguments}))
    if a[0] == "status":
        print(f"BidCad {c.about['serverInfo']['version']} answers at http://{HOST}:{PORT}/mcp")
        return show(c.ask("tools/call", {"name": "inspect_drawing", "arguments": {"entities": False}}))
    for t in c.ask("tools/list", {})["tools"]:
        if not a[1:]:
            print(f"{t['name']}: {t['description'].split('. ')[0][:160]}")
        elif t["name"] == a[1]:
            print(t["description"] + "\n" + json.dumps(t["inputSchema"], ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
