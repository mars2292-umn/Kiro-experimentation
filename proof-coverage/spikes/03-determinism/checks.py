#!/usr/bin/env python3
"""Spike 3: run the Core_Analyzer's check sequence on a labeled query.

Sequence (one Proof_Obligation): Initial_Check (all labels, unsat core
requested, rlimit = Verus default 30,000,000), Confirmation_Check (Initial_Core
labels, rlimit = ceil(M * baseline), M = Cost_Multiplier, default 3), then one Shrink_Check per Initial_Core
label in label order with the Working_Core minus that label (cumulative
deletion, D-1), same limit. Every Check records: result, reason-unknown,
unsat core, and the rlimit-count delta read with (get-info :all-statistics)
immediately before and after check-sat-assuming.

Modes (how each Check gets a solver context):
  push    one Z3 process; query asserted once at base level; each Check is
          (push) (set-option :rlimit R) check-sat-assuming ... (pop)
  pushq   one Z3 process; nothing at base level but the options; the whole
          labeled query is (re)asserted inside each (push)...(pop), the way
          Verus asserts a function's query inside push/pop
  nopush  one Z3 process; query at base level; check-sat-assuming without
          push/pop (the F11 hazard)
  reset   one Z3 process; (reset) and the whole query re-sent before each Check
  fresh   a new Z3 process per Check (query loaded, one Check, exit)

Output: one JSON object per run on stdout:
  {"mode":..., "seed":..., "checks":[{"kind","enabled_n","result","reason",
   "core","rlimit","limit","pre","ms"}...]}
"pre" is the rlimit-count before the Check (session position).

Usage: checks.py <z3> <query.smt2> <labels.json> <mode> <seed>
                 [--repeat-initial K] [--initial-only] [--multiplier M]
                 [--extra-option name=value ...]
"""
import json
import math
import re
import subprocess
import sys
import time

DONE = "cov3-done"
VERUS_RLIMIT = 30000000


class Z3:
    def __init__(self, z3, header):
        self.p = subprocess.Popen([z3, "-smt2", "-in"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, bufsize=1)
        self.errors = []
        if header:
            self.send(header)

    def send(self, cmds):
        self.p.stdin.write(cmds + '\n(echo "%s")\n' % DONE)
        self.p.stdin.flush()
        out = []
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("z3 exited; output so far: %r" % out)
            line = line.rstrip("\n")
            if line == DONE:
                break
            out.append(line)
        for l in out:
            if l.startswith("(error"):
                self.errors.append(l)
        return out

    def rlimit_count(self):
        out = " ".join(self.send("(get-info :all-statistics)"))
        m = re.search(r":rlimit-count\s+(\d+)", out)
        return int(m.group(1)) if m else 0

    def close(self):
        try:
            self.p.stdin.close()
        except Exception:
            pass
        self.p.wait()


def check_cmds(z, enabled, limit):
    """Run check-sat-assuming in the current scope; return a record."""
    pre = z.rlimit_count()
    z.send("(set-option :rlimit %d)" % limit)
    res = z.send("(check-sat-assuming (%s))" % " ".join(enabled))
    res = [l for l in res if l in ("sat", "unsat", "unknown")] or res
    result = res[0] if res else "solver_error"
    post = z.rlimit_count()
    rec = {"result": result, "rlimit": post - pre, "pre": pre, "limit": limit,
           "enabled_n": len(enabled), "core": None, "reason": None}
    if result == "unsat":
        core = z.send("(get-unsat-core)")
        rec["core"] = sorted(" ".join(core).strip("()").split(), key=label_key)
    elif result == "unknown":
        rec["reason"] = " ".join(z.send("(get-info :reason-unknown)"))
    z.send("(set-option :rlimit 0)")
    return rec


def label_key(s):
    m = re.match(r"cov3!L(\d+)$", s)
    return (0, int(m.group(1))) if m else (1, s)


class Runner:
    def __init__(self, z3, query, labels, mode, seed, extra):
        self.z3, self.mode = z3, mode
        opts = ["(set-option :produce-unsat-cores true)",
                "(set-option :smt.random_seed %s)" % seed,
                "(set-option :sat.random_seed %s)" % seed]
        opts += ["(set-option :%s %s)" % tuple(e.split("=", 1)) for e in extra]
        self.header = "\n".join(opts)
        self.query = query
        self.labels = labels
        self.session = None
        if mode in ("push", "nopush", "reset", "pushq"):
            self.session = Z3(z3, self.header)
            if mode in ("push", "nopush", "reset"):
                self.session.send(query)

    def check(self, enabled, limit):
        t0 = time.monotonic()
        r = self._check(enabled, limit)
        r["ms"] = round((time.monotonic() - t0) * 1000, 1)  # wall clock, incl. process start/reload
        return r

    def _check(self, enabled, limit):
        m = self.mode
        if m == "fresh":
            z = Z3(self.z3, self.header)
            z.send(self.query)
            r = check_cmds(z, enabled, limit)
            errs = z.errors
            z.close()
        else:
            z = self.session
            if m == "reset":
                z.send("(reset)")
                z.send(self.header)
                z.send(self.query)
                r = check_cmds(z, enabled, limit)
            elif m == "push":
                z.send("(push)")
                r = check_cmds(z, enabled, limit)
                z.send("(pop)")
            elif m == "pushq":
                z.send("(push)")
                z.send(self.query)
                r = check_cmds(z, enabled, limit)
                z.send("(pop)")
            elif m == "nopush":
                r = check_cmds(z, enabled, limit)
            errs = z.errors
        if errs:
            r["errors"] = errs[:3]
        return r

    def close(self):
        if self.session:
            self.session.close()


def sequence(runner, labels, repeat_initial=1, multiplier=3.0):
    checks = []
    for _ in range(repeat_initial):
        ini = runner.check(labels, VERUS_RLIMIT)
        ini["kind"] = "initial"
        checks.append(ini)
    if ini["result"] != "unsat":
        return checks
    limit = math.ceil(multiplier * ini["rlimit"])
    core = ini["core"]
    conf = runner.check(core, limit)
    conf["kind"] = "confirmation"
    checks.append(conf)
    if conf["result"] != "unsat":
        return checks
    working = list(core)
    for l in core:
        enabled = [x for x in working if x != l]
        r = runner.check(enabled, limit)
        r["kind"] = "shrink"
        r["dropped"] = l
        checks.append(r)
        if r["result"] == "unsat":
            working = enabled
    checks.append({"kind": "final_core", "core": working})
    return checks


def main():
    z3, qpath, lpath, mode, seed = sys.argv[1:6]
    rest = sys.argv[6:]
    repeat_initial, extra, multiplier, initial_only = 1, [], 3.0, False
    while rest:
        a = rest.pop(0)
        if a == "--repeat-initial":
            repeat_initial = int(rest.pop(0))
        elif a == "--initial-only":
            initial_only = True
        elif a == "--multiplier":
            multiplier = float(rest.pop(0))
        elif a == "--extra-option":
            extra.append(rest.pop(0))
    query = open(qpath).read()
    labels = [l["label"] for l in json.load(open(lpath))["labels"]]
    runner = Runner(z3, query, labels, mode, seed, extra)
    try:
        if initial_only:
            checks = [dict(runner.check(labels, VERUS_RLIMIT), kind="initial")
                      for _ in range(repeat_initial)]
        else:
            checks = sequence(runner, labels, repeat_initial, multiplier)
    finally:
        runner.close()
    print(json.dumps({"query": qpath.split("/")[-1], "mode": mode, "seed": seed,
                      "extra": extra, "repeat_initial": repeat_initial,
                      "multiplier": multiplier,
                      "checks": checks}))


if __name__ == "__main__":
    main()
