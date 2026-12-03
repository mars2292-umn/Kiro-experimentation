#!/usr/bin/env python3
"""Spike 4: summarize Verus stderr (rustc JSON diagnostics from --error-format=json,
plus any plain-text lines) one line per diagnostic.

Usage: diags.py STDERR_FILE
Each JSON diagnostic prints as
  D <level> code=<code> | <message> | primary=<file:line:col-line:col> | secondary=[...]
and each non-JSON line as
  T <text>
"""
import json
import re
import sys


def span(s):
    return f"{s['file_name']}:{s['line_start']}:{s['column_start']}-{s['line_end']}:{s['column_end']}"


for line in open(sys.argv[1], errors="replace"):
    line = line.rstrip("\n")
    if not line.strip():
        continue
    if line.startswith("{"):
        d = json.loads(line)
        code = d.get("code")
        code = code.get("code") if isinstance(code, dict) else code
        prim = [span(s) for s in d.get("spans", []) if s["is_primary"]]
        sec = [f"{span(s)} {s['label']!r}" for s in d.get("spans", []) if not s["is_primary"]]
        msg = d.get("message", "").replace("\n", " ")
        if len(msg) > 140:
            msg = msg[:140] + "..."
        kids = [c["message"].replace("\n", " ")[:60] for c in d.get("children", [])]
        out = f"D {d.get('level')} code={code} | {msg} | primary={prim}"
        if sec:
            out += f" | secondary={sec}"
        if kids:
            out += f" | children={kids}"
        print(out)
    else:
        print("T " + re.sub(r"\x1b\[[0-9;]*m", "", line)[:200])
