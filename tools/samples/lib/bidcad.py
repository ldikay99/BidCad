"""Thin client for `bidcad-cli mcp` (newline-delimited JSON-RPC over stdio).

Every drawing script talks to a headless BidCad engine through this module, so the sample files are
written by BidCad itself and exercise its commands. Failed commands never abort a build: they are
recorded in `Engine.defects` and reported at the end, so the sample set doubles as a QA probe.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from typing import Any

# Path of the bidcad-cli binary: BIDCAD_CLI, else the first `bidcad-cli` on PATH.
DEFAULT_CLI = os.environ.get("BIDCAD_CLI") or shutil.which("bidcad-cli") or "bidcad-cli"


class CommandError(RuntimeError):
    pass


class Engine:
    """One headless BidCad session."""

    def __init__(self, cli: str = DEFAULT_CLI, strict: bool = False):
        self.cli = cli
        self.strict = strict
        self.defects: list[dict[str, Any]] = []
        self.count = 0
        self._id = 0
        self.proc = subprocess.Popen(
            [cli, "mcp"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            bufsize=1,
        )
        self._rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "samples", "version": "1"}})
        self._notify("notifications/initialized")

    # ------------------------------------------------------------------ transport
    def _send(self, msg: dict[str, Any]) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(json.dumps(msg, ensure_ascii=False) + "\n")
        self.proc.stdin.flush()

    def _notify(self, method: str) -> None:
        self._send({"jsonrpc": "2.0", "method": method})

    def _rpc(self, method: str, params: dict[str, Any]) -> Any:
        self._id += 1
        self._send({"jsonrpc": "2.0", "id": self._id, "method": method, "params": params})
        assert self.proc.stdout is not None
        line = self.proc.stdout.readline()
        if not line:
            raise CommandError("bidcad-cli mcp closed the pipe")
        reply = json.loads(line)
        if "error" in reply:
            raise CommandError(reply["error"].get("message", str(reply["error"])))
        return reply["result"]

    def tool(self, name: str, **args: Any) -> tuple[bool, Any]:
        res = self._rpc("tools/call", {"name": name, "arguments": args})
        text = "".join(c.get("text", "") for c in res.get("content", []) if c.get("type") == "text")
        try:
            value: Any = json.loads(text)
        except ValueError:
            value = text
        return bool(res.get("isError")), value

    # ------------------------------------------------------------------ commands
    def x(self, command: str, **params: Any) -> Any:
        """Run one JSON command; returns its result (or None after recording a defect)."""
        self.count += 1
        try:
            is_err, value = self.tool("execute", command=command, params=params)
        except CommandError as e:
            is_err, value = True, str(e)
        if is_err:
            self.defects.append({"command": command, "params": params, "symptom": value})
            if self.strict:
                raise CommandError(f"{command} {json.dumps(params, ensure_ascii=False)[:300]}: {value}")
            return None
        return value

    def new_drawing(self, metric: bool = True) -> None:
        is_err, value = self.tool("new_drawing", metric=metric)
        if is_err:
            raise CommandError(str(value))

    def save(self, path: str) -> None:
        is_err, value = self.tool("save", path=path)
        if is_err:
            raise CommandError(f"save {path}: {value}")

    def inspect(self, **args: Any) -> Any:
        return self.tool("inspect_drawing", **args)[1]

    def close(self) -> None:
        try:
            if self.proc.stdin:
                self.proc.stdin.close()
            self.proc.wait(timeout=10)
        except Exception:
            self.proc.kill()

    def report(self, out=sys.stderr) -> None:
        print(f"commands: {self.count}, defects: {len(self.defects)}", file=out)
        for d in self.defects:
            print(f"  DEFECT {d['command']} {json.dumps(d['params'], ensure_ascii=False)[:240]} -> {str(d['symptom'])[:300]}", file=out)
