#!/usr/bin/env python3
"""Spike 1: attribution statistics from the patched Verus's logs and sidecar.

  stats.py <run-dir>                       one patched run (root.smt2 + cov/)
  stats.py --examples <logs-dir> ex1 ex2.. the example sweep (logs/ex-<name>-p)
  stats.py --fallback <unlabeled.smt2>     what an unmodified SMT log says about hypotheses
"""
import collections
import json
import os
import re
import sys


def query_comments(smt2):
    """Per query (push..pop at column 0): header comments before it and cov comments in it."""
    out = []
    header = []
    cur = None
    for line in open(smt2):
        if line.startswith("(push)"):
            cur = {"header": header[-2:], "guarded": {}, "unguarded": [], "combined": 0, "assume_false": 0,
                   "comments": [], "core": None}
            header = []
            continue
        if line.startswith("(pop)"):
            out.append(cur)
            cur = None
            continue
        s = line.strip()
        if cur is None:
            if s.startswith(";;"):
                header.append(s)
            continue
        if s.startswith(";; cov-guarded:"):
            for kv in s[len(";; cov-guarded:"):].split():
                k, v = kv.split("=")
                cur["guarded"][k] = int(v)
        elif s.startswith(";; cov-unguarded: "):
            cur["unguarded"].append(s[len(";; cov-unguarded: "):])
        elif s.startswith(";; cov-combined-count: "):
            cur["combined"] = int(s.split(":")[1])
        elif s.startswith(";; cov-assume-false-count: "):
            cur["assume_false"] = int(s.split(":")[1])
        elif s.startswith(";; cov-core: "):
            cur["core"] = s[len(";; cov-core: "):].strip("()").split()
        elif s.startswith(";;"):
            cur["comments"].append(s)
    return out


def classify_unguarded(u):
    if u == 'axiom Var("fuel_defaults")':
        return "fuel_defaults"
    if re.match(r'axiom Apply\("(uInv|iInv|has_type|tuple%|.*%height)', u) or "has_type" in u or "uInv" in u or "iInv" in u:
        return "type_invariant"
    if u.startswith("axiom"):
        return "other_axiom"
    return "other_assume"


def load_jsonl(path):
    if not os.path.exists(path):
        return []
    return [json.loads(l) for l in open(path)]


def one_run(d):
    qs = query_comments(os.path.join(d, "root.smt2"))
    elements = load_jsonl(os.path.join(d, "cov", "elements.jsonl"))
    hyps = load_jsonl(os.path.join(d, "cov", "hyps.jsonl"))
    print("queries: %d" % len(qs))
    all_guarded = set()
    for i, q in enumerate(qs, 1):
        cats = collections.Counter(classify_unguarded(u) for u in q["unguarded"])
        all_guarded |= set(q["guarded"])
        print("  query %d %s" % (i, " ".join(h for h in q["header"] if "Function" in h)))
        print("    guarded hypotheses per label: %s" % " ".join("%s=%d" % kv for kv in q["guarded"].items()))
        print("    hypotheses guarded by >1 label (combined): %d" % q["combined"])
        print("    unguarded: %d %s; assume false left unguarded: %d" % (len(q["unguarded"]), dict(cats), q["assume_false"]))
        for u in q["unguarded"]:
            print("      - %s" % u)
        print("    core of the patched Verus run: %s" % " ".join(q["core"] or []))
    print("elements: %d" % len(elements))
    kinds = collections.Counter(e["kind"] for e in elements)
    print("  by kind: %s" % dict(kinds))
    by_label = {e["label"]: e for e in elements}
    # ensures labels guard through the callee's ens% axiom (global), not in the query text
    no_hyp = [e for e in elements if e["label"] not in all_guarded and not e["kind"].startswith("ensures")]
    print("  non-ensures elements guarding no hypothesis in any query: %d" % len(no_hyp))
    for e in no_hyp:
        print("    %s %s %s %s" % (e["label"], e["fun"], e["kind"], e["span"]))
    exp = [e for e in elements if e["from_expansion"]]
    print("  elements whose span is a macro expansion: %d" % len(exp))
    for e in exp:
        chain = " <- ".join("%s at %s" % (c["kind"], c["call_site"]) for c in e["expansion_chain"])
        print("    %s %s %s span %s; source_callsite %s; chain: %s" % (
            e["label"], e["fun"], e["kind"], e["span"], e["source_callsite"], chain))
    spans = collections.Counter(e["span"] for e in elements)
    dup = [s for s, n in spans.items() if n > 1]
    print("  spans shared by several elements: %d %s" % (len(dup), dup))
    print("hypothesis-producing SST statements (hyps.jsonl): %d" % len(hyps))
    multi = [h for h in hyps if len(h["exp_owners"]) > 1]
    noguard = [h for h in hyps if not h["guard"]]
    print("  whose expressions come from more than one element: %d" % len(multi))
    for h in multi:
        print("    %s %s guard=%s owners=%s %s" % (h["fun"], h["kind"], h["guard"], h["exp_owners"], h["span"]))
    print("  with no guarding element: %d" % len(noguard))
    for h in noguard:
        print("    %s %s %s" % (h["fun"], h["kind"], h["span"]))


def examples(logs, names):
    tot = collections.Counter()
    samples = collections.defaultdict(list)
    print("%-18s %7s %8s %9s %9s %s" % ("example", "queries", "guarded", "combined", "unguarded", "unguarded by category"))
    for ex in names:
        d = os.path.join(logs, "ex-%s-p" % ex)
        smts = sorted(f for f in os.listdir(d) if f.endswith(".smt2"))
        qs = [q for f in smts for q in query_comments(os.path.join(d, f))]
        g = sum(sum(q["guarded"].values()) for q in qs)
        c = sum(q["combined"] for q in qs)
        ug = [u for q in qs for u in q["unguarded"]]
        cats = collections.Counter(classify_unguarded(u) for u in ug)
        for u in ug:
            k = classify_unguarded(u)
            if k.startswith("other") and len(samples[k]) < 12:
                samples[k].append("%s: %s" % (ex, u))
        hyps = load_jsonl(os.path.join(d, "cov", "hyps.jsonl"))
        multi = sum(1 for h in hyps if len(h["exp_owners"]) > 1)
        af = sum(q["assume_false"] for q in qs)
        tot.update({"queries": len(qs), "guarded": g, "combined": c, "unguarded": len(ug), "assume_false": af,
                    "hyp_stms": len(hyps), "hyp_stms_multi": multi})
        tot.update(cats)
        print("%-18s %7d %8d %9d %9d %s" % (ex, len(qs), g, c, len(ug), dict(cats)))
    print("total: %s" % dict(tot))
    for k, v in samples.items():
        print("samples of %s:" % k)
        for s in v:
            print("  " + s[:200])


def fallback(smt2):
    qs = query_comments(smt2)
    for i, q in enumerate(qs, 1):
        print("query %d %s" % (i, " ".join(q["header"])))
        locs = [c for c in q["comments"] if re.search(r"\.rs:\d+", c)]
        print("  comments inside the query: %d, mentioning a source location: %d" % (len(q["comments"]), len(locs)))
        for c in sorted(set(q["comments"])):
            print("    " + c)


if __name__ == "__main__":
    if sys.argv[1] == "--examples":
        examples(sys.argv[2], sys.argv[3:])
    elif sys.argv[1] == "--fallback":
        fallback(sys.argv[2])
    else:
        one_run(sys.argv[1])
