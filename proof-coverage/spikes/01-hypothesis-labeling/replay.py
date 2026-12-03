#!/usr/bin/env python3
"""Spike 1: split, check, and replay the labeled SMT log of the patched Verus.

Usage:
  replay.py labeled.smt2 unlabeled.smt2 cov_dir out_dir z3

- labeled.smt2   --log smt output of the patched Verus (VERUS_COV_DIR set)
- unlabeled.smt2 --log smt output of the unmodified Verus on the same crate
- cov_dir        the patched Verus's sidecar (elements.jsonl, hyps.jsonl)
- out_dir        where the per-query standalone files and the results go
- z3             the Z3 executable

Checks:
 1. labeled log minus (Label declarations, Label guards, check-sat-assuming/get-unsat-core,
    produce-unsat-cores) == unlabeled log, s-expression by s-expression (Requirement 5.5 shape)
 2. per query, in a fresh Z3: check-sat-assuming(all Labels) -> unsat + unsat core;
    no Labels; core only (Confirmation_Check); every core Label dropped once
    (independent deletion) and the Shrinking_Pass (cumulative deletion, D-1)
 3. every Label in a core maps to a Source_Element with a span (elements.jsonl)
"""
import json
import os
import re
import subprocess
import sys

PREFIX = "cov%"


# ---------------------------------------------------------------- s-expressions
def tokenize(text):
    toks = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c == ";":
            j = text.find("\n", i)
            j = n if j < 0 else j
            toks.append(("comment", text[i:j]))
            i = j
        elif c in "()":
            toks.append((c, c))
            i += 1
        elif c == '"':
            j = i + 1
            while j < n:
                if text[j] == '"':
                    if j + 1 < n and text[j + 1] == '"':
                        j += 2
                        continue
                    break
                j += 1
            toks.append(("atom", text[i:j + 1]))
            i = j + 1
        elif c == "|":
            j = text.index("|", i + 1)
            toks.append(("atom", text[i:j + 1]))
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in " \t\r\n()\";":
                j += 1
            toks.append(("atom", text[i:j]))
            i = j
    return toks


def parse_top(text):
    """Top-level items: ('comment', str) or ('sexp', tree, source_text)."""
    toks = tokenize(text)
    items, stack = [], []
    for kind, val in toks:
        if kind == "comment":
            if not stack:
                items.append(("comment", val))
            continue
        if kind == "(":
            stack.append([])
        elif kind == ")":
            t = stack.pop()
            if stack:
                stack[-1].append(t)
            else:
                items.append(("sexp", t))
        else:
            if stack:
                stack[-1].append(val)
            else:
                items.append(("sexp", val))
    assert not stack, "unbalanced"
    return items


def show(t):
    if isinstance(t, str):
        return t
    return "(" + " ".join(show(x) for x in t) + ")"


def is_label(x):
    return isinstance(x, str) and x.startswith(PREFIX)


def guard_labels(t):
    """If t is (=> L e) or (=> (and L1 .. Ln) e) with cov labels, return ([L..], e)."""
    if isinstance(t, list) and len(t) == 3 and t[0] == "=>":
        g = t[1]
        if is_label(g):
            return [g], t[2]
        if isinstance(g, list) and len(g) >= 2 and g[0] == "and" and all(is_label(x) for x in g[1:]):
            return list(g[1:]), t[2]
    return None


def fold(t):
    """AIR's constant folding in mk_implies/mk_and/mk_or/mk_not (air/src/ast_util.rs),
    which the guards prevent from firing on guarded `assume false`."""
    if not isinstance(t, list) or not t:
        return t
    h = t[0]
    if h == "=>" and len(t) == 3:
        a, b = t[1], t[2]
        if a == "false":
            return "true"
        if a == "true":
            return b
        if b == "false":
            return mk_not(a)
        if b == "true":
            return "true"
        return t
    if h in ("and", "or"):
        unit, zero = ("true", "false") if h == "and" else ("false", "true")
        xs = t[1:]
        if zero in xs:
            return zero
        xs = [x for x in xs if x != unit]
        if not xs:
            return unit
        if len(xs) == 1:
            return xs[0]
        return [h] + xs
    # a (not ..) node is not folded: AIR folds only through mk_not, which mk_implies calls
    return t


def mk_not(a):
    if a == "false":
        return "true"
    if a == "true":
        return "false"
    if isinstance(a, list) and a[:1] == ["not"]:
        return a[1]
    return ["not", a]


def strip_guards(t):
    """Replace (=> L e) by e (and (not L), which is mk_implies(L, false), by false), then
    redo AIR's constant folding on the nodes above a replaced guard (AIR folds only nodes
    it builds with mk_implies/mk_and/mk_or, and the guards stop that folding)."""
    return _strip(t)[0]


def _strip(t):
    if isinstance(t, str):
        return t, False
    if len(t) == 2 and t[0] == "not" and is_label(t[1]):
        return "false", True
    gl = guard_labels(t)
    if gl is not None:
        return _strip(gl[1])[0], True
    kids = [_strip(x) for x in t]
    changed = any(c for _, c in kids)
    node = [k for k, _ in kids]
    if changed:
        return fold(node), True
    return node, False


def labels_in(t, acc):
    if isinstance(t, str):
        if is_label(t):
            acc.add(t)
    else:
        for x in t:
            labels_in(x, acc)
    return acc


def guards_in(t, acc):
    """All guard label sets occurring in t."""
    if isinstance(t, list):
        gl = guard_labels(t)
        if gl is not None:
            acc.append(tuple(gl[0]))
        for x in t:
            guards_in(x, acc)
    return acc


# ---------------------------------------------------------------- log structure
def split_log(items):
    """Return list of ('global', item) and ('query', [items], comments_before)."""
    out = []
    i = 0
    pending_comments = []
    while i < len(items):
        it = items[i]
        if it[0] == "sexp" and it[1] == ["push"]:
            j = i + 1
            depth = 1
            body = []
            while True:
                jt = items[j]
                if jt[0] == "sexp" and jt[1] == ["push"]:
                    depth += 1
                if jt[0] == "sexp" and jt[1] == ["pop"]:
                    depth -= 1
                    if depth == 0:
                        break
                body.append(jt)
                j += 1
            out.append(("query", body, pending_comments))
            pending_comments = []
            i = j + 1
        else:
            if it[0] == "comment":
                pending_comments.append(it[1])
            out.append(("global", it))
            i += 1
    return out


SKIP_HEADS = {"get-info", "check-sat", "check-sat-assuming", "get-unsat-core"}


def normalize(items, labeled):
    """Semantic content of a log, for the equality check."""
    res = []
    for it in items:
        if it[0] != "sexp":
            continue
        t = it[1]
        if isinstance(t, list) and t and t[0] in SKIP_HEADS:
            continue
        if t == ["set-option", ":produce-unsat-cores", "true"]:
            continue
        if labeled:
            if isinstance(t, list) and t[:1] == ["declare-const"] and is_label(t[1]):
                continue
            t = strip_guards(t)
        res.append(t)
    return [show(t) for t in renumber_goal_labels(res)]


LOC = "%%location_label%%"


def renumber_goal_labels(trees):
    """Per query (push..pop): drop goal labels no longer referenced and renumber the rest
    in order of first use.  A user's assume(false) is `assume (not L)` in the labeled
    query, so AIR does not fold the goals after it away there; stripping folds them away
    here, but their %%location_label%% declarations stay and shift the numbering."""
    out = []
    seg = None
    for t in trees:
        if t == ["push"]:
            out.append(t)
            seg = []
            continue
        if t == ["pop"] and seg is not None:
            used = []
            for u in seg:
                if not (isinstance(u, list) and u[:1] == ["declare-const"]):
                    collect_loc(u, used)
            ren = {old: LOC + str(i) for i, old in enumerate(used)}
            for u in seg:
                if isinstance(u, list) and u[:1] == ["declare-const"] and isinstance(u[1], str) \
                        and u[1].startswith(LOC):
                    if u[1] not in ren:
                        continue
                out.append(rename(u, ren))
            out.append(t)
            seg = None
            continue
        if seg is not None:
            seg.append(t)
        else:
            out.append(t)
    if seg is not None:
        out.extend(seg)
    return out


def collect_loc(t, acc):
    if isinstance(t, str):
        if t.startswith(LOC) and t not in acc:
            acc.append(t)
    else:
        for x in t:
            collect_loc(x, acc)


def rename(t, ren):
    if isinstance(t, str):
        return ren.get(t, t)
    return [rename(x, ren) for x in t]


def query_name(comments):
    for c in reversed(comments):
        m = re.match(r";; (Function-Def|Function-Termination|Function-Recommends|Function-Expand-Errors) (.*)", c)
        if m:
            return m.group(2)
    return "?"


# ---------------------------------------------------------------- z3
def run_z3(z3, script, timeout=120):
    p = subprocess.run([z3, "-in", "-T:%d" % timeout], input=script, capture_output=True, text=True)
    return p.stdout


def structural_only(labeled_path, unlabeled_path):
    nl = normalize(parse_top(open(labeled_path).read()), True)
    nu = normalize(parse_top(open(unlabeled_path).read()), False)
    if nl == nu:
        print("labeled-minus-labels == unlabeled: yes (%d commands)" % len(nl))
        return
    for k, (a, b) in enumerate(zip(nl, nu)):
        if a != b:
            print("labeled-minus-labels == unlabeled: NO at command %d" % k)
            print("  labeled:   " + a[:300])
            print("  unlabeled: " + b[:300])
            return
    print("labeled-minus-labels == unlabeled: NO (lengths %d vs %d)" % (len(nl), len(nu)))


def main():
    if sys.argv[1] == "--structural-only":
        structural_only(sys.argv[2], sys.argv[3])
        return
    labeled_path, unlabeled_path, cov_dir, out_dir, z3 = sys.argv[1:6]
    os.makedirs(out_dir, exist_ok=True)
    lab_items = parse_top(open(labeled_path).read())
    unl_items = parse_top(open(unlabeled_path).read())

    # 1. structural equality
    nl = normalize(lab_items, True)
    nu = normalize(unl_items, False)
    equal = nl == nu
    first_diff = None
    if not equal:
        for k, (a, b) in enumerate(zip(nl, nu)):
            if a != b:
                first_diff = {"index": k, "labeled": a[:400], "unlabeled": b[:400]}
                break
        if first_diff is None:
            first_diff = {"len_labeled": len(nl), "len_unlabeled": len(nu)}

    elements = {}
    for line in open(os.path.join(cov_dir, "elements.jsonl")):
        d = json.loads(line)
        elements[d["label"]] = d

    # 2. per-query replay
    parts = split_log(lab_items)
    global_text = []
    queries = []
    qn = 0
    for part in parts:
        if part[0] == "global":
            it = part[1]
            if it[0] == "sexp":
                global_text.append(show(it[1]))
            continue
        body, comments = part[1], part[2]
        name = query_name(comments)
        decls, rest, verus_core, cov_comments = [], [], None, []
        assumed = None
        for it in body:
            if it[0] == "comment":
                if it[1].startswith(";; cov-core: "):
                    verus_core = it[1][len(";; cov-core: "):].strip("()").split()
                elif it[1].startswith(";; cov-"):
                    cov_comments.append(it[1][3:])
                continue
            t = it[1]
            if isinstance(t, list) and t[:1] == ["check-sat-assuming"]:
                assumed = t[1]
                continue
            if isinstance(t, list) and t and t[0] in SKIP_HEADS:
                continue
            if isinstance(t, list) and t[:2] == ["set-option", ":rlimit"]:
                continue
            rest.append(show(t))
        if assumed is None:
            continue  # not a labeled query
        qn += 1
        base = "\n".join(global_text) + "\n(push)\n" + "\n".join(rest) + "\n"
        qfile = os.path.join(out_dir, "query%02d.smt2" % qn)
        with open(qfile, "w") as f:
            f.write(base)
            f.write("(check-sat-assuming (%s))\n(get-unsat-core)\n(pop)\n" % " ".join(assumed))
        # labels that guard something in this query (from the query text itself)
        guard_sets = []
        for r in rest:
            for it in parse_top(r):
                if it[0] == "sexp":
                    guards_in(it[1], guard_sets)
        # global guards (callee ensures) referenced through ens% are in the globals
        used = sorted({l for g in guard_sets for l in g})
        combined = [g for g in guard_sets if len(g) > 1]

        def cmd_check(labels, tag):
            return '(echo "@%s")\n(check-sat-assuming (%s))\n' % (tag, " ".join(labels))

        script = base + "(set-option :rlimit 30000000)\n"
        script += cmd_check(assumed, "all") + "(get-unsat-core)\n"
        script += cmd_check([], "none")
        out = run_z3(z3, script)
        res = parse_results(out)
        all_res = res.get("all")
        core = res.get("all_core", [])
        # second process: confirmation, independent drops, cumulative shrinking
        script2 = base + "(set-option :rlimit 30000000)\n"
        script2 += cmd_check(core, "confirm")
        for l in core:
            script2 += cmd_check([x for x in assumed if x != l], "dropall_" + l)
        out2 = run_z3(z3, script2)
        res2 = parse_results(out2)
        # cumulative Shrinking_Pass over the core, in core order (Requirement 8, D-1)
        working = list(core)
        shrink = []
        for l in core:
            trial = [x for x in working if x != l]
            o = run_z3(z3, base + "(set-option :rlimit 30000000)\n" + cmd_check(trial, "s"))
            r = parse_results(o).get("s")
            shrink.append({"label": l, "result": r})
            if r == "unsat":
                working = trial
        # per goal: enable one %%location_label%% (goal) and disable the others, as
        # Verus's own error localization does (F5), and read the core of that goal
        locs = sorted({x for r in rest for x in re.findall(r"%%location_label%%\d+", r)},
                      key=lambda x: int(x.rsplit("%", 1)[1]))
        notes = [c for c in comments_in_query(body)]
        per_goal = []
        if locs:
            script3 = base + "(set-option :rlimit 30000000)\n"
            for k, loc in enumerate(locs):
                lits = list(assumed) + [loc] + ["(not %s)" % o for o in locs if o != loc]
                script3 += cmd_check(lits, "goal%d" % k) + "(get-unsat-core)\n"
            res3 = parse_results(run_z3(z3, script3))
            for k, loc in enumerate(locs):
                core_k = [x for x in res3.get("goal%d_core" % k, []) if is_label(x)]
                per_goal.append({"goal_label": loc, "note": notes[k] if k < len(notes) else None,
                                 "result": res3.get("goal%d" % k), "core": core_k})
        q = {
            "query": qn,
            "per_goal": per_goal,
            "file": os.path.basename(qfile),
            "function": name,
            "header_comments": comments[-2:],
            "cov_comments": cov_comments,
            "labels_assumed": len(assumed),
            "labels_guarding_hypotheses_in_query": used,
            "combined_guards": [list(g) for g in combined],
            "guard_count": len(guard_sets),
            "verus_run_core": verus_core,
            "replay_all_labels": all_res,
            "replay_core": core,
            "replay_no_labels": res.get("none"),
            "confirmation_check": res2.get("confirm"),
            "drop_one_from_all": {l: res2.get("dropall_" + l) for l in core},
            "shrinking_pass": shrink,
            "final_core": working,
            "core_elements": [
                {
                    "label": l,
                    "fun": elements.get(l, {}).get("fun"),
                    "kind": elements.get(l, {}).get("kind"),
                    "span": elements.get(l, {}).get("span"),
                    "source_callsite": elements.get(l, {}).get("source_callsite"),
                }
                for l in core
            ],
        }
        queries.append(q)

    summary = {
        "structural_equality_labeled_minus_labels_vs_unlabeled": equal,
        "normalized_commands": [len(nl), len(nu)],
        "first_difference": first_diff,
        "queries": queries,
    }
    json.dump(summary, open(os.path.join(out_dir, "replay.json"), "w"), indent=1)
    print("structural equality (labeled minus labels == unlabeled):", equal, len(nl), len(nu))
    if first_diff:
        print("first difference:", json.dumps(first_diff)[:800])
    for q in queries:
        print("query %d %-20s all=%s none=%s confirm=%s core=%s final=%s" % (
            q["query"], q["function"], q["replay_all_labels"], q["replay_no_labels"],
            q["confirmation_check"], " ".join(q["replay_core"]), " ".join(q["final_core"])))
        print("   verus-run core: %s" % " ".join(q["verus_run_core"] or []))
        print("   drop-one: %s" % " ".join("%s=%s" % kv for kv in q["drop_one_from_all"].items()))
        print("   shrink:   %s" % " ".join("%s=%s" % (s["label"], s["result"]) for s in q["shrinking_pass"]))
        for g in q["per_goal"]:
            print("   goal %s (%s): %s core=%s" % (g["goal_label"], g["note"], g["result"], " ".join(g["core"])))
        for e in q["core_elements"]:
            print("     %-8s %-10s %-16s %s  callsite %s" % (e["label"], e["kind"], e["fun"], e["span"], e["source_callsite"]))


def comments_in_query(body):
    """The goal notes Verus writes before the query, one per %%location_label%%, in order."""
    return [it[1][3:] for it in body if it[0] == "comment" and not it[1].startswith(";; cov-")]


def parse_results(out):
    res = {}
    tag = None
    for line in out.splitlines():
        line = line.strip()
        if line.startswith("@"):
            tag = line[1:]
            continue
        if line in ("sat", "unsat", "unknown") and tag is not None:
            if tag in res:
                continue
            res[tag] = line
            continue
        if line.startswith("(") and tag is not None and res.get(tag) == "unsat" and tag + "_core" not in res:
            res[tag + "_core"] = line.strip("()").split()
            continue
        if line.startswith("(error"):
            res.setdefault("errors", []).append(line)
    return res


if __name__ == "__main__":
    main()
