#!/usr/bin/env python3
"""Spike 3: replay a Verus `--log smt` file against a standalone Z3, command by
command in one process (as Verus does), and report per Function-Def block the
rlimit-count delta between the first and the last (get-info :all-statistics)
of the block ("rlimit") and of the run phase only ("rlimit_run": last read
minus the read before check-sat), plus the check-sat result. Verus's JSON
(--time) reports, per function, the sum of the run-phase deltas over the
function's queries (spun-off queries included, which are in other files).

Usage: replay_log.py <z3> <log.smt2> [seed]   (seed: optional; Verus sets none)
       replay_log.py --compare <replay.json> <log.smt_transcript>
         compares every rlimit-count read of the replay with the responses that
         Verus received in its own session (--log smt-transcript)
Prints one JSON object: {"blocks": [{"function", "result", "rlimit"}...],
"all_counts": every rlimit-count read, in order}
"""
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from label_query import parse_top, show  # noqa: E402
from checks import Z3  # noqa: E402


def compare(replay, transcript):
    t = open(transcript).read()
    tc = [int(x) for x in re.findall(r":rlimit-count\s+(\d+)", t)]
    rc = json.load(open(replay))["all_counts"]
    diff = [(i, a, b) for i, (a, b) in enumerate(zip(tc, rc)) if a != b]
    print("rlimit-count reads: Verus session %d, replay %d; differing reads: %d%s" % (
        len(tc), len(rc), len(diff), (" first: %s" % (diff[:3],)) if diff else ""))
    print("first reads (Verus):  %s" % tc[:6])
    print("first reads (replay): %s" % rc[:6])
    print("last read  (Verus/replay): %s / %s" % (tc[-1], rc[-1]))


def main():
    if sys.argv[1] == "--compare":
        return compare(sys.argv[2], sys.argv[3])
    z3, path = sys.argv[1:3]
    seed = sys.argv[3] if len(sys.argv) > 3 else None
    items = parse_top(open(path).read())
    z = Z3(z3, None)
    if seed is not None:
        z.send("(set-option :smt.random_seed %s)\n(set-option :sat.random_seed %s)" % (seed, seed))
    blocks, cur, fname, counts = [], None, None, []
    for kind, t in items:
        if kind == "comment":
            if t.startswith(";; Function-Def "):
                fname = t[len(";; Function-Def "):].strip()
            continue
        cmd = show(t)
        if t == ["push"] and cur is None:
            cur = {"function": fname, "stats": [], "result": []}
        out = z.send(cmd)
        if t == ["get-info", ":all-statistics"]:
            m = re.search(r":rlimit-count\s+(\d+)", " ".join(out))
            counts.append(int(m.group(1)) if m else 0)
        if cur is not None:
            if t == ["get-info", ":all-statistics"]:
                m = re.search(r":rlimit-count\s+(\d+)", " ".join(out))
                cur["stats"].append(int(m.group(1)) if m else 0)
            elif t == ["check-sat"]:
                cur["result"].extend(out)
        if t == ["pop"] and cur is not None:
            s = cur.pop("stats")
            cur["rlimit"] = s[-1] - s[0] if s else None
            # Verus's JSON counts only the run phase: the last read minus the
            # read just before check-sat (air/src/smt_verify.rs smt_check_query)
            cur["rlimit_run"] = s[-1] - s[-2] if len(s) >= 2 else None
            blocks.append(cur)
            cur = None
    z.close()
    print(json.dumps({"log": os.path.basename(path), "seed": seed, "blocks": blocks,
                      "all_counts": counts}))


if __name__ == "__main__":
    main()
