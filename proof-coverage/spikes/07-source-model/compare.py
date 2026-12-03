#!/usr/bin/env python3
"""Spike 7: compare the syntax-level model (s7-parse JSON) with what Verus reports.

  compare.py trust MODEL.json NOCHEAT1.err NOCHEAT2.err
      every `--no-cheating` error against the parser's trust sites and classes
  compare.py exclusion MODEL.json SMTLOGDIR
      the functions the parser says the arguments keep (exec/proof, with a body,
      Verified or Contains_Assume) against the `;; Function-Def` queries in the
      --log smt output of the same arguments

Prints a small report; exits 0 (the report is the evidence).
"""
import json
import os
import re
import sys

ERR = re.compile(r"^error: (.*?)\n\s*--> ([^:]+):(\d+):(\d+)", re.M)


def span(s):
    f, rest = s.rsplit(":", 2)[0], s
    m = re.match(r"(.*):(\d+):(\d+)-(\d+):(\d+)$", s)
    return m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4)), int(m.group(5))


def trust(model, errfiles):
    d = json.load(open(model))
    errs = []
    for ef in errfiles:
        for m in ERR.finditer(open(ef).read()):
            errs.append((m.group(1).strip(), m.group(2), int(m.group(3)), int(m.group(4)), os.path.basename(ef)))
    errs = sorted(set(errs), key=lambda e: (e[1], e[2], e[3]))
    sites = [(f, s) for f in d["functions"] for s in f["trust_sites"]]
    macros = {m["name"]: span(m["span"]) for m in d["macro_rules"]}
    seen_sites = set()
    print("Verus --no-cheating error -> syntax model")
    for msg, file, line, col, src in errs:
        verdict = None
        if msg.startswith("assume/admit"):
            for f, s in sites:
                sf, l0, c0, _, _ = span(s["span"])
                if (sf, l0, c0) == (file, line, col):
                    verdict = f"site {s['kind']} in {f['name']} [{f['function_class']}]"
                    seen_sites.add((f["name"], s["span"]))
            if verdict is None:
                for name, (mf, l0, _, l1, _) in macros.items():
                    if mf == file and l0 <= line <= l1:
                        users = [f["name"] for f in d["functions"] for u in f["uninspected_macros"] if u["macro"] == name]
                        verdict = f"MISSED by syntax: inside macro_rules! {name} (invoked in {', '.join(users)}; parser emitted Req 3.14 diagnostic)"
        elif msg.startswith("external_body") or msg.startswith("#[verifier::assume_termination]"):
            for f in d["functions"]:
                sf, l0, _, l1, _ = span(f["span"])
                if sf == file and l0 <= line <= l1:
                    verdict = f"{f['name']} [{f['function_class']}]" + (f" notes={f['notes']}" if f["notes"] else "")
            for t in d["other_trust_items"]:
                sf, l0, _, l1, _ = span(t["span"])
                if sf == file and l0 <= line <= l1:
                    verdict = f"other trust item: {t['item']}"
        elif msg.startswith("call via externals_available_without_declaration"):
            for f in d["functions"]:
                sf, l0, _, l1, _ = span(f["span"])
                if sf == file and l0 <= line <= l1:
                    verdict = f"call in {f['name']} [{f['function_class']}] notes={f['notes']}"
        print(f"  {file}:{line}:{col}  {msg}  ({src})\n      -> {verdict or 'NO MATCH'}")
    print("syntax trust sites that Verus did not report")
    for f, s in sites:
        if (f["name"], s["span"]) not in seen_sites:
            print(f"  {s['span']} {s['kind']} in {f['name']} [{f['function_class']}]")


def exclusion(model, logdir):
    d = json.load(open(model))
    verus = set()
    if os.path.isdir(logdir):
        for fn in os.listdir(logdir):
            if fn.endswith(".smt2"):
                for line in open(os.path.join(logdir, fn)):
                    if line.startswith(";; Function-Def "):
                        verus.add(line.split(" ", 2)[2].strip().split("::", 1)[1])
    mine = set(
        f["name"]
        for f in d["functions"]
        if f["mode"] in ("exec", "proof") and f["has_body"] and not f["excluded_by_arguments"]
        and f["function_class"] in ("Verified", "Contains_Assume")
    )
    print(f"  parser keeps {len(mine)}, Verus Function-Def {len(verus)}, equal={mine == verus}")
    for n in sorted(mine - verus):
        print(f"    only parser: {n}")
    for n in sorted(verus - mine):
        print(f"    only Verus:  {n}")


if __name__ == "__main__":
    if sys.argv[1] == "trust":
        trust(sys.argv[2], sys.argv[3:])
    else:
        exclusion(sys.argv[2], sys.argv[3])
