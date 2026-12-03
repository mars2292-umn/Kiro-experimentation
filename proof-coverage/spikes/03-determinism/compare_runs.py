#!/usr/bin/env python3
"""Spike 3: compare two run.sh outputs (e.g. from two machines) for OQ-8.

Copy the other machine's spikes/03-determinism/logs directory here (e.g. as
logs-other/), then:  compare_runs.py logs logs-other

Checks, in order:
  1. the inputs are the same: sha256 of every labeled query and labels file
     (if they differ, Verus emitted different SMT text and nothing below is
     comparable as a Z3 determinism result)
  2. for each experiment file *.jsonl present in both: per run (matched by
     position), Check by Check, result / reason / unsat core / rlimit delta.
Prints a verdict per experiment and the first differences.
"""
import hashlib
import json
import os
import sys

SKIP_KEYS = {"ms", "pre", "s"}  # wall clock, and session offsets that follow from rlimit


def digest(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()[:16]


def strip(x):
    if isinstance(x, dict):
        return {k: strip(v) for k, v in x.items() if k not in SKIP_KEYS}
    if isinstance(x, list):
        return [strip(v) for v in x]
    return x


def main():
    a, b = sys.argv[1:3]
    qa, qb = os.path.join(a, "queries"), os.path.join(b, "queries")
    same_inputs = True
    for f in sorted(os.listdir(qa)):
        pb = os.path.join(qb, f)
        da = digest(os.path.join(qa, f))
        db = digest(pb) if os.path.exists(pb) else "missing"
        if da != db:
            same_inputs = False
            print("input differs: %s %s %s" % (f, da, db))
    print("labeled queries identical: %s" % same_inputs)
    for f in sorted(os.listdir(a)):
        if not f.endswith(".jsonl") or not os.path.exists(os.path.join(b, f)):
            continue
        ra = [strip(json.loads(l)) for l in open(os.path.join(a, f))]
        rb = [strip(json.loads(l)) for l in open(os.path.join(b, f))]
        diffs = [i for i, (x, y) in enumerate(zip(ra, rb)) if x != y]
        print("%-16s runs=%d/%d differing runs=%d" % (f, len(ra), len(rb), len(diffs)))
        for i in diffs[:3]:
            x, y = ra[i], rb[i]
            print("   run %d (%s %s %s)" % (i, x.get("query"), x.get("mode"), x.get("seed")))
            for cx, cy in zip(x.get("checks", []), y.get("checks", [])):
                if cx != cy:
                    print("      first differing check: %s\n                         vs %s" % (
                        json.dumps(cx)[:200], json.dumps(cy)[:200]))
                    break


if __name__ == "__main__":
    main()
