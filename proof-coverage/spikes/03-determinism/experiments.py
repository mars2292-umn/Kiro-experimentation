#!/usr/bin/env python3
"""Spike 3 experiments. Raw runs go to logs/<exp>.jsonl, summaries to
evidence/<exp>.txt. Each experiment repeats checks.py runs and compares
"signatures": per Check (kind, result, reason, core, rlimit delta).

Usage: experiments.py <z3> <queries dir> <exp> [<exp> ...]
  exp in: seq repeat seeds seedbits seedparam threads limit unknown hazard scope
"""
import collections
import hashlib
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
LOGS = os.path.join(HERE, "logs")
EVID = os.path.join(HERE, "evidence")
WORKERS = 4  # runs in parallel: also puts the runs under CPU contention

FAST = ["sorted_count", "binary_search", "insert_sorted", "sum_vec", "redundant", "chain"]
SLOW = ["php11"]


def run_checks(z3, qdir, q, mode, seed, *extra):
    cmd = [sys.executable, os.path.join(HERE, "checks.py"), z3,
           os.path.join(qdir, q + ".smt2"), os.path.join(qdir, q + ".labels.json"),
           mode, str(seed)] + list(extra)
    out = subprocess.run(cmd, check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def sig(run, with_rlimit=True):
    s = []
    for c in run["checks"]:
        if c["kind"] == "final_core":
            s.append(("final", tuple(c["core"])))
        else:
            s.append((c["kind"], c["result"], c.get("reason"), tuple(c["core"] or ()),
                      c["rlimit"] if with_rlimit else None))
    return s


def h(x):
    return hashlib.sha1(json.dumps(x).encode()).hexdigest()[:10]


def summary_line(run):
    cs = [c for c in run["checks"] if c["kind"] != "final_core"]
    cnt = collections.Counter("%s:%s" % (c["kind"][:4], c["result"]) for c in cs)
    return "checks=%d %s initial_rlimit=%s final_core=%d" % (
        len(cs), dict(sorted(cnt.items())), cs[0]["rlimit"], len(run["checks"][-1].get("core") or []))


def pmap(fn, jobs):
    with ThreadPoolExecutor(WORKERS) as ex:
        return list(ex.map(lambda j: fn(*j), jobs))


def write(name, lines, runs):
    with open(os.path.join(LOGS, name + ".jsonl"), "w") as f:
        for r in runs:
            f.write(json.dumps(r) + "\n")
    with open(os.path.join(EVID, name + ".txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
    print("\n".join(lines))


def exp_seq(z3, qdir):
    """Whole Core_Analyzer sequence, repeated, per mode; compare across modes."""
    modes = {"push": 8, "pushq": 8, "nopush": 8, "reset": 4, "fresh": 4}
    jobs = []
    for q in FAST + SLOW:
        for m, n in modes.items():
            if q in SLOW and m in ("pushq",):
                continue  # see FINDINGS: minutes per sequence
            jobs += [(z3, qdir, q, m, 0)] * (n if q not in SLOW else 3)
    runs = pmap(run_checks, jobs)
    lines = ["# exp seq: Initial + Confirmation + Shrink_Checks, seed 0, multiplier 3",
             "# per query and mode: runs, distinct signatures with rlimit / without rlimit,",
             "# and whether results+reasons+cores (no rlimit) / rlimits equal the fresh-process run", ""]
    by = collections.defaultdict(list)
    for r in runs:
        by[(r["query"], r["mode"])].append(r)
    for q in FAST + SLOW:
        fresh = by.get((q + ".smt2", "fresh"))
        fs = sig(fresh[0]) if fresh else None
        fs_nr = sig(fresh[0], False) if fresh else None
        for m in modes:
            rs = by.get((q + ".smt2", m))
            if not rs:
                lines.append("%-14s %-7s not run" % (q, m))
                continue
            d = {h(sig(r)) for r in rs}
            dn = {h(sig(r, False)) for r in rs}
            lines.append("%-14s %-7s runs=%d distinct=%d distinct_no_rlimit=%d same_as_fresh: results+reasons+cores=%s rlimits=%s | %s" % (
                q, m, len(rs), len(d), len(dn),
                sig(rs[0], False) == fs_nr, sig(rs[0]) == fs, summary_line(rs[0])))
        lines.append("")
    lines.append("# mean wall-clock ms per Check (all queries, 4 runs in parallel, other spikes")
    lines.append("# also running: indicative only)")
    for m in modes:
        ms = [c["ms"] for r in runs if r["mode"] == m for c in r["checks"] if "ms" in c]
        q_ms = collections.defaultdict(list)
        for r in runs:
            if r["mode"] == m:
                q_ms[r["query"]].extend(c["ms"] for c in r["checks"] if "ms" in c)
        lines.append("%-7s all=%.0f  %s" % (m, sum(ms) / len(ms), " ".join(
            "%s=%.0f" % (q.replace(".smt2", ""), sum(v) / len(v)) for q, v in sorted(q_ms.items()))))
    write("seq", lines, runs)


def exp_repeat(z3, qdir):
    """The same Initial_Check K times in one session vs fresh processes."""
    K = 8
    jobs = [(z3, qdir, q, m, 0, "--repeat-initial", str(K))
            for q in FAST + SLOW for m in ("push", "pushq", "nopush", "reset")
            if not (q in SLOW and m == "pushq")]
    runs = pmap(run_checks, jobs)
    lines = ["# exp repeat: the same Initial_Check (all labels) %d times in one session" % K,
             "# rlimit delta, core size and result per repetition", ""]
    for r in runs:
        ini = [c for c in r["checks"] if c["kind"] == "initial"]
        lines.append("%-18s %-7s %s" % (r["query"], r["mode"], " ".join(
            "%s/%d/%s" % (c["result"][:5], c["rlimit"], len(c["core"] or [])) for c in ini)))
    write("repeat", lines, runs)


SEEDS = [0, 1, 12345, 2147483648, 4294967295, 4294967296]


def exp_seeds(z3, qdir):
    jobs = [(z3, qdir, q, m, s) for q in ("insert_sorted", "redundant", "php11")
            for m in ("push", "fresh") for s in SEEDS for _ in range(2)]
    runs = pmap(run_checks, jobs)
    lines = ["# exp seeds: whole sequence per seed, 2 runs each; smt.random_seed and",
             "# sat.random_seed both set to the seed. signature hash with rlimit.", ""]
    by = collections.defaultdict(list)
    for r in runs:
        by[(r["query"], r["mode"], r["seed"])].append(r)
    for (q, m, s), rs in sorted(by.items(), key=lambda kv: (kv[0][0], kv[0][1], int(kv[0][2]))):
        lines.append("%-18s %-6s seed=%-10s sig=%s repeats_equal=%s | %s" % (
            q, m, s, h(sig(rs[0])), len({h(sig(r)) for r in rs}) == 1, summary_line(rs[0])))
    write("seeds", lines, runs)


def exp_threads(z3, qdir):
    """Initial_Check only (whole sequences with smt.threads>1 take minutes),
    fresh process, 3 runs per setting."""
    jobs = []
    for q in ("insert_sorted", "sorted_count", "php11"):
        for opt in ([], ["--extra-option", "smt.threads=2"], ["--extra-option", "smt.threads=4"]):
            jobs += [(z3, qdir, q, "fresh", 0, "--initial-only", *opt)] * 3
    runs = pmap(run_checks, jobs)
    lines = ["# exp threads: Initial_Check only, fresh process, Z3 smt.threads 1 (default, what",
             "# Verus uses) / 2 / 4; 3 runs each: result, core size, rlimit delta", ""]
    by = collections.defaultdict(list)
    for r in runs:
        by[(r["query"], tuple(r["extra"]))].append(r)
    for (q, ex), rs in by.items():
        lines.append("%-18s %-16s distinct=%d %s" % (
            q, " ".join(ex) or "smt.threads=1", len({h(sig(r)) for r in rs}),
            ["%s/%d/%d" % (r["checks"][0]["result"], len(r["checks"][0]["core"] or []),
                           r["checks"][0]["rlimit"]) for r in rs]))
        for r in rs:
            errs = [c.get("errors") for c in r["checks"] if c.get("errors")]
            if errs:
                lines.append("    errors: %s" % errs[0])
    write("threads", lines, runs)


def exp_limit(z3, qdir):
    """Tight limits (multiplier 0.5 and 1.0) so that Checks hit the rlimit."""
    jobs = []
    for q in ("insert_sorted", "sorted_count", "php11"):
        for m in ("push", "fresh"):
            for mult in ("0.5", "1.0"):
                jobs += [(z3, qdir, q, m, 0, "--multiplier", mult)] * 3
    runs = pmap(run_checks, jobs)
    lines = ["# exp limit: Cost_Multiplier 0.5 / 1.0, 3 runs each; results incl. unknown with",
             "# reason 'max. resource limit exceeded' (resource_limit_exceeded)", ""]
    by = collections.defaultdict(list)
    for r in runs:
        by[(r["query"], r["mode"], r["multiplier"])].append(r)
    for (q, m, mu), rs in by.items():
        reasons = collections.Counter(c.get("reason") for c in rs[0]["checks"] if c.get("reason"))
        lines.append("%-18s %-6s mult=%-4s distinct=%d | %s | reasons=%s" % (
            q, m, mu, len({h(sig(r)) for r in rs}), summary_line(rs[0]), dict(reasons)))
    write("limit", lines, runs)


def exp_unknown(z3, qdir):
    """Unlabeled nl_mod query (Verus: rlimit exceeded), fresh process, 4 runs;
    and the same with a 1 s wall-clock timeout instead of an rlimit."""
    from checks import Z3
    from label_query import parse_top, show
    src = os.path.join(HERE, "crates", "unknown", "logs", "rootlib!nl_mod._01.smt2")
    items = [show(t) for k, t in parse_top(open(src).read()) if k == "sexp"]
    keep = [c for c in items if not c.startswith(("(check-sat", "(get-info", "(set-option :rlimit", "(get-model", "(push", "(pop"))]
    q = "\n".join(keep)
    runs, lines = [], ["# exp unknown: unlabeled nl_mod query (by(nonlinear_arith), spun off by Verus),",
                       "# fresh process per run. limit=rlimit 30000000 vs timeout=1000 ms", ""]

    def one(kind):
        z = Z3(z3, None)
        z.send(q)
        pre = z.rlimit_count()
        if kind == "rlimit":
            z.send("(set-option :rlimit 30000000)")
        else:
            z.send("(set-option :timeout 1000)")
        res = z.send("(check-sat)")
        post = z.rlimit_count()
        reason = " ".join(z.send("(get-info :reason-unknown)")) if res == ["unknown"] else None
        z.close()
        return {"kind": kind, "result": res, "reason": reason, "rlimit": post - pre}

    runs = pmap(one, [("rlimit",)] * 4 + [("timeout",)] * 4)
    for r in runs:
        lines.append("%-8s result=%s rlimit=%d reason=%s" % (r["kind"], r["result"], r["rlimit"], r["reason"]))
    write("unknown", lines, runs)


def exp_hazard(z3, qdir):
    """Z3 #7525-style interference: in one session, alternate the Initial_Check
    with a Check that the rlimit interrupts (all labels, limit = baseline/10),
    10 rounds; 3 sessions per mode. Does an interrupted Check change the next
    result, and is the whole session reproducible?"""
    from checks import Runner, VERUS_RLIMIT

    def session(q, mode):
        query = open(os.path.join(qdir, q + ".smt2")).read()
        labels = [l["label"] for l in json.load(open(os.path.join(qdir, q + ".labels.json")))["labels"]]
        r = Runner(z3, query, labels, mode, 0, [])
        out = []
        try:
            base = None
            for _ in range(10):
                i = r.check(labels, VERUS_RLIMIT)
                base = base or i["rlimit"]
                x = r.check(labels, max(1, base // 10))
                out.append((i["result"], i["reason"], len(i["core"] or []), i["rlimit"],
                            x["result"], x["reason"], x["rlimit"]))
        finally:
            r.close()
        return {"query": q, "mode": mode, "rounds": out}

    jobs = [(q, m) for q in ("insert_sorted", "sorted_count", "chain", "php11")
            for m in ("push", "nopush") for _ in range(3)]
    runs = pmap(session, jobs)
    lines = ["# exp hazard: one session, 10 rounds of [Initial_Check (limit 30M), interrupted",
             "# Check (all labels, limit = first baseline / 10)]; 3 sessions per mode.",
             "# per session: Initial results, distinct Initial core sizes, Initial rlimits",
             "# (first 5), interrupted-check results; and whether the 3 sessions are equal", ""]
    by = collections.defaultdict(list)
    for r in runs:
        by[(r["query"], r["mode"])].append(r)
    for (q, m), rs in by.items():
        r0 = rs[0]["rounds"]
        lines.append("%-14s %-6s sessions_equal=%s initial=%s cores=%s rlimits=%s interrupted=%s" % (
            q, m, len({json.dumps(r["rounds"]) for r in rs}) == 1,
            dict(collections.Counter(x[0] for x in r0)), sorted({x[2] for x in r0}),
            [x[3] for x in r0[:5]], dict(collections.Counter("%s %s" % (x[4], x[5]) for x in r0))))
    write("hazard", lines, runs)


def exp_seedbits(z3, qdir):
    """Seeds that differ only in bit 31 (s and s + 2^31), whole sequence, fresh."""
    pairs = [(1, 2147483649), (7, 2147483655), (12345, 2147495993), (2147483647, 4294967295)]
    jobs = [(z3, qdir, q, "fresh", s) for q in ("insert_sorted", "redundant", "sorted_count")
            for p in pairs for s in p]
    runs = pmap(run_checks, jobs)
    lines = ["# exp seedbits: seeds s and s + 2^31, whole sequence, fresh process;",
             "# signature hash (results, reasons, cores, rlimits) and Initial rlimit", ""]
    by = {(r["query"], int(r["seed"])): r for r in runs}
    for q in ("insert_sorted", "redundant", "sorted_count"):
        for a, b in pairs:
            ra, rb = by[(q + ".smt2", a)], by[(q + ".smt2", b)]
            lines.append("%-18s seed %-10d sig=%s initial=%-7d | seed %-10d sig=%s initial=%-7d | equal=%s" % (
                q, a, h(sig(ra)), ra["checks"][0]["rlimit"], b, h(sig(rb)), rb["checks"][0]["rlimit"],
                sig(ra) == sig(rb)))
    write("seedbits", lines, runs)


def exp_seedparam(z3, qdir):
    """Which seed parameter matters: base seed 0 for both smt and sat, then one
    parameter changed to 7 (extra options are sent after the base ones)."""
    variants = [[], ["--extra-option", "sat.random_seed=7"], ["--extra-option", "nlsat.seed=7"],
                ["--extra-option", "smt.random_seed=7"]]
    jobs = [(z3, qdir, q, "fresh", 0, *v) for q in ("insert_sorted", "redundant", "sorted_count")
            for v in variants]
    runs = pmap(run_checks, jobs)
    lines = ["# exp seedparam: seed 0, then one seed parameter set to 7; whole sequence, fresh", ""]
    for r in runs:
        lines.append("%-18s %-20s sig=%s initial=%d" % (
            r["query"], " ".join(r["extra"]) or "(seed 0 only)", h(sig(r)), r["checks"][0]["rlimit"]))
    write("seedparam", lines, runs)


def exp_scope(z3, qdir):
    """php11's labeled query at base level vs asserted inside (push), with a
    10 s wall-clock timeout (to bound the run; Verus sets none) and the 30M rlimit."""
    import time
    from checks import Z3
    q = open(os.path.join(qdir, "php11.smt2")).read()
    labels = [l["label"] for l in json.load(open(os.path.join(qdir, "php11.labels.json")))["labels"]]
    variants = {
        "base + check-sat-assuming": (False, True),
        "push + query + check-sat-assuming": (True, True),
        "push + query + labels asserted + check-sat": (True, False),
    }

    def one(name):
        inpush, assuming = variants[name]
        z = Z3(z3, "(set-option :produce-unsat-cores true)")
        if inpush:
            z.send("(push)")
        z.send(q)
        if not assuming:
            z.send("\n".join("(assert %s)" % l for l in labels))
        pre = z.rlimit_count()
        z.send("(set-option :rlimit 30000000)\n(set-option :timeout 10000)")
        t0 = time.monotonic()
        res = z.send("(check-sat-assuming (%s))" % " ".join(labels) if assuming else "(check-sat)")
        dt = time.monotonic() - t0
        post = z.rlimit_count()
        reason = " ".join(z.send("(get-info :reason-unknown)")) if res == ["unknown"] else ""
        z.close()
        return {"variant": name, "result": res, "reason": reason, "rlimit": post - pre, "s": round(dt, 2)}

    runs = pmap(one, [(n,) for n in variants])
    lines = ["# exp scope: php11 labeled query, rlimit 30M plus a 10 s timeout", ""]
    for r in runs:
        lines.append("%-44s result=%s %s rlimit=%d wall=%.1fs" % (r["variant"], r["result"], r["reason"], r["rlimit"], r["s"]))
    write("scope", lines, runs)


def main():
    z3, qdir = sys.argv[1:3]
    sys.path.insert(0, HERE)
    for e in sys.argv[3:]:
        globals()["exp_" + e](z3, qdir)


if __name__ == "__main__":
    main()
