"""Build and run Precondition_Check queries from a Verus `--log smt` file.

usage: precond.py Z3 OUTDIR RESULTS_TSV CORES_TSV LOG.smt2 [LOG.smt2 ...]

For every function body query with requires clauses (count from
classify.REQUIRES_COUNT) this writes one query per variant to OUTDIR and runs
Z3 on it under the rlimit Verus used for the function (30000000 = default
--rlimit 10).  Each variant keeps every declaration of the module context, the
Verus solver options, the function's local declarations and the pre-goal
asserts named in the variant; it drops the negated goal:

  V1 req+tc           requires + type constraints only (no Prelude axioms)
  V2 req+tc+prelude   + Prelude section + fuel_defaults        (14.1 as written, strict Prelude)
  V3 +generated       + every generated background axiom      (datatype, trait, fuel, dependency)
  V4 +specdefs        + Target_Crate spec fn definitions      (recommended Prelude)
  V5 full context     + ens%/req%/broadcast axioms of the crate (everything Verus had)
  V6 full - fuel      V5 without the fuel_defaults assert
  V4m, V5m            V4 and V5 with `smt.mbqi true` instead of Verus's `false`

For the V5 variant of every function it also asks for an unsat core over
named assertions and reports the families in it.
"""
import os
import re
import subprocess
import sys

from classify import (BROADCAST, ENS_DEF, GEN_CRATE, PRELUDE_DEP, PRELUDE_FIXED, REQ_DEF,
                      REQUIRES, REQUIRES_COUNT, SPEC_DEF, TYPE_C, classify_context,
                      classify_local)
from smtlog import queries, read_commands

RLIMIT = 30000000
VARIANTS = [
    ("V1", {TYPE_C, REQUIRES}, set()),
    ("V2", {TYPE_C, REQUIRES, "fuel"}, {PRELUDE_FIXED}),
    ("V3", {TYPE_C, REQUIRES, "fuel"}, {PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE}),
    ("V4", {TYPE_C, REQUIRES, "fuel"}, {PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE, SPEC_DEF}),
    ("V5", {TYPE_C, REQUIRES, "fuel"}, {PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE, SPEC_DEF,
                                       ENS_DEF, BROADCAST, REQ_DEF}),
    ("V6", {TYPE_C, REQUIRES}, {PRELUDE_FIXED, PRELUDE_DEP, GEN_CRATE, SPEC_DEF,
                                ENS_DEF, BROADCAST, REQ_DEF}),
]
VARIANTS += [("V4m",) + VARIANTS[3][1:], ("V5m",) + VARIANTS[4][1:]]


def name_assert(text, name):
    body = text[len("(assert"):-1].strip()
    return f"(assert (! {body} :named {name}))"


def build(cmds, q, crate, local_keep, ctx_keep, named=False):
    out, names = [], {}
    if named:
        out.append("(set-option :produce-unsat-cores true)")
    for c in q.context:
        if c.head == "assert":
            cls, fam, own = classify_context(c, crate)
            if cls in ctx_keep:
                if named:
                    n = f"c{c.line}"
                    names[n] = f"{cls}:{fam}:{c.section}"
                    out.append(name_assert(c.text, n))
                else:
                    out.append(c.text)
        elif c.head in ("set-option", "declare-sort", "declare-fun", "declare-const",
                        "declare-datatypes", "define-fun", "define-sort"):
            if named and c.head == "set-option" and ":produce-unsat-cores" in c.text:
                continue
            out.append(c.text)
    nreq = REQUIRES_COUNT[q.function]
    for c in q.local:
        if c.head.startswith("declare"):
            if "%%location_label%%" in c.text:
                continue
            out.append(c.text)
    for c, cls, fam in classify_local(q, nreq):
        tag = "fuel" if fam == "fuel-switch" else cls
        if tag in local_keep:
            if named:
                n = f"l{c.line}"
                names[n] = f"{cls}:{fam}"
                out.append(name_assert(c.text, n))
            else:
                out.append(c.text)
    out.append(f"(set-option :rlimit {RLIMIT})")
    out.append("(check-sat)")
    out.append("(get-info :reason-unknown)")
    if named:
        out.append("(get-unsat-core)")
    return "\n".join(out) + "\n", names


def short(reason):
    if "incomplete quantifiers" in reason or "quantifi" in reason:
        return "quantifiers"
    if "theory arithmetic" in reason:
        return "arith"
    if "rlimit" in reason or "canceled" in reason:
        return "rlimit"
    return reason[:30]


MBQI_SECONDS = 20  # MBQI does not honour the rlimit promptly; cap wall-clock time


def run(z3, path, seconds=None):
    args = [z3, "-smt2", path] + ([f"-T:{seconds}"] if seconds else [])
    p = subprocess.run(args, capture_output=True, text=True, timeout=600)
    if seconds and not p.stdout.strip() or "timeout" in p.stdout[:20]:
        return "unknown", "timeout", ""
    lines = [x for x in p.stdout.splitlines() if x.strip()]
    res = lines[0] if lines else "error:" + p.stderr.strip()[:80]
    reason = lines[1].strip('()" :reason-unknown') if len(lines) > 1 else ""
    if res == "unknown" and "rlimit" not in reason and "canceled" not in reason:
        reason = reason or "?"
    core = lines[2] if len(lines) > 2 else ""
    return res, reason, core


def main():
    z3, outdir, res_tsv, core_tsv, logs = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5:]
    crate = "lib"
    os.makedirs(outdir, exist_ok=True)
    rows, core_rows = [], []
    for log in logs:
        cmds = read_commands(log)
        qs = [q for q in queries(cmds) if q.kind == "Function-Def"]
        last = {}
        for q in qs:
            last[q.title] = q  # the function's main query is its last Function-Def query
        for title, q in last.items():
            if REQUIRES_COUNT.get(q.function, 0) == 0:
                continue
            fn = q.function.replace("lib::", "").replace("::", "__")
            results = []
            sizes = []
            for vname, lk, ck in VARIANTS:
                text, _ = build(cmds, q, crate, lk, ck)
                if vname.endswith("m"):
                    assert "(set-option :smt.mbqi false)" in text
                    text = text.replace("(set-option :smt.mbqi false)", "(set-option :smt.mbqi true)")
                path = os.path.join(outdir, f"{fn}.{vname}.smt2")
                open(path, "w").write(text)
                n_assert = text.count("\n(assert") + text.startswith("(assert")
                res, reason, _ = run(z3, path, MBQI_SECONDS if vname.endswith("m") else None)
                results.append(res + (f"({short(reason)})" if res == "unknown" else ""))
                sizes.append(str(n_assert))
            rows.append((q.function, *results, "/".join(sizes)))
            text, names = build(cmds, q, crate, VARIANTS[4][1], VARIANTS[4][2], named=True)
            path = os.path.join(outdir, f"{fn}.V5-core.smt2")
            open(path, "w").write(text)
            res, reason, core = run(z3, path)
            core_names = core.strip("()").split() if res == "unsat" else []
            fams = sorted({names.get(n, n) for n in core_names})
            n_req = sum(1 for v in names.values() if v.startswith("local-requires"))
            req_in_core = sum(1 for n in core_names if names.get(n, "").startswith("local-requires"))
            core_rows.append((q.function, res, f"{req_in_core}/{n_req}", "; ".join(fams)))
    with open(res_tsv, "w") as f:
        f.write("function\t" + "\t".join(v[0] for v in VARIANTS) + "\tasserts_per_variant\n")
        for r in rows:
            f.write("\t".join(r) + "\n")
    with open(core_tsv, "w") as f:
        f.write("function\tV5_result\trequires_in_core\tunsat_core_families\n")
        for r in core_rows:
            f.write("\t".join(r) + "\n")


if __name__ == "__main__":
    main()
