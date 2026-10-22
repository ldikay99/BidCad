#!/usr/bin/env python3
"""Orchestrator helper: add a BITACORA.md entry and update TAREAS.md task marks.

usage: python3 -I scripts/logbook.py <entry.json>
entry.json: {"title": str, "bullets": {label: text}, "tasks": {"P0.7": "x"|"~"|"!"|"-"}, "notes": {"P0.7": str}}
"""
import json
import re
import subprocess
import sys
from pathlib import Path

repo = Path(__file__).resolve().parent.parent
spec = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
ts = subprocess.run(["date", "+%Y-%m-%d %H:%M %Z"], capture_output=True, text=True, check=True).stdout.strip()
day = ts[:10]

b = repo / "BITACORA.md"
s = b.read_text(encoding="utf-8")
entry = f"### {ts} — {spec['title']}\n" + "".join(f"- **{k}:** {v}\n" for k, v in spec["bullets"].items()) + "\n"
hdr = f"## {day}\n\n"
s = s.replace(hdr, hdr + entry, 1) if hdr in s else s.replace("---\n\n## ", f"---\n\n{hdr}{entry}## ", 1)
b.write_text(s, encoding="utf-8")

t = repo / "TAREAS.md"
s = t.read_text(encoding="utf-8")
for tid, mark in spec.get("tasks", {}).items():
    m = re.compile(r"^- \[[ ~x!\-]\] " + re.escape(tid) + r" (.*)$", re.M).search(s)
    if not m:
        print("task not found:", tid)
        continue
    rest = re.sub(r" · done \d{4}-\d\d-\d\d.*$", "", m.group(1))
    suffix = f" · done {day}" if mark == "x" else ""
    if spec.get("notes", {}).get(tid):
        suffix += f" · {spec['notes'][tid]}"
    s = s[: m.start()] + f"- [{mark}] {tid} {rest}{suffix}" + s[m.end():]
t.write_text(s, encoding="utf-8")
print("logged:", ts)
