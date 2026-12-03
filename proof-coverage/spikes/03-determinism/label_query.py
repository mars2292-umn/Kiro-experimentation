#!/usr/bin/env python3
"""Spike 3: turn one function query of a Verus `--log smt` file into a labeled
Obligation_Query by text rewriting.

This is NOT the per-element labeling of Spike 1. It produces queries whose
unsat cores and Shrink_Checks look like the Core_Analyzer's, so that the
determinism of the check sequence can be measured. What is guarded:

  A. module-level `(assert X)` that Verus emitted under a section comment
     `;; Function-Axioms|Function-Specs|Broadcast <crate>::...` of the target
     crate (spec function definitions, callee spec axioms, broadcast lemmas of
     the user's crate)                                   -> kind "module"
  B. every top-level `(assert X)` inside the function's (push)...(pop) block
     except `fuel_defaults` and the final negated goal (requires clauses,
     parameter type invariants)                          -> kind "hyp"
  C. inside the negated goal `(assert (not G))`, the antecedent A of every
     `(=> A B)` reachable from G through and/or/=>/not only (not through
     let, forall, exists, or attributes), where A is not a bare symbol or the
     negation of one (Verus's own %%location_label%% / %%switch_label%%
     guards stay as they are): callee ensures, assert-as-hypothesis, branch
     conditions, let-equalities of the wp encoding           -> kind "wp"

Each guarded occurrence gets its own fresh label `cov3!L<n>` and becomes
`(=> cov3!L<n> X)`. Disabling a label (not passing it to check-sat-assuming)
leaves its formula unconstrained. Earlier function blocks of the same log
file are dropped (they were popped in Verus's session); every
`check-sat`, `get-info`, `get-model`, `get-unsat-core` and `rlimit` option
of the original is dropped, all other options are kept.

Usage: label_query.py <verus smt log> <Function-Def name> <occurrence:1..>
                      <crate prefix, e.g. lib::> <out.smt2> <out.labels.json>
"""
import json
import sys


def tokenize(text):
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c == ";":
            j = text.find("\n", i)
            j = n if j < 0 else j
            yield ("comment", text[i:j])
            i = j
        elif c == "(" or c == ")":
            yield (c, c)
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
            yield ("atom", text[i:j + 1])
            i = j + 1
        elif c == "|":
            j = text.index("|", i + 1)
            yield ("atom", text[i:j + 1])
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in " \t\r\n();\"|":
                j += 1
            yield ("atom", text[i:j])
            i = j


def parse_top(text):
    """Return a list of ('comment', str) and ('sexp', tree) items."""
    items, stack = [], []
    for kind, tok in tokenize(text):
        if kind == "comment":
            if not stack:
                items.append(("comment", tok))
        elif kind == "(":
            stack.append([])
        elif kind == ")":
            node = stack.pop()
            if stack:
                stack[-1].append(node)
            else:
                items.append(("sexp", node))
        else:
            if stack:
                stack[-1].append(tok)
            else:
                items.append(("sexp", tok))
    assert not stack, "unbalanced parentheses"
    return items


def show(t):
    if isinstance(t, str):
        return t
    return "(" + " ".join(show(x) for x in t) + ")"


def is_cmd(t, name):
    return isinstance(t, list) and t and t[0] == name


DROP = {"check-sat", "get-info", "get-model", "get-unsat-core", "check-sat-assuming", "echo"}


def dropped(t):
    if isinstance(t, list) and t and t[0] in DROP:
        return True
    if is_cmd(t, "set-option") and t[1] in (":rlimit", ":produce-unsat-cores"):
        return True
    return False


class Labeler:
    def __init__(self):
        self.labels = []  # (name, kind, info)

    def fresh(self, kind, info):
        name = "cov3!L%d" % len(self.labels)
        self.labels.append({"label": name, "kind": kind, "info": info})
        return name

    def guard(self, x, kind, info):
        return ["=>", self.fresh(kind, info), x]

    def walk_goal(self, g, path):
        if not isinstance(g, list) or not g:
            return g
        head = g[0]
        if head in ("and", "or", "not"):
            return [head] + [self.walk_goal(x, path) for x in g[1:]]
        if head == "=>" and len(g) == 3:
            a, b = g[1], g[2]
            bare = isinstance(a, str) or (is_cmd(a, "not") and isinstance(a[1], str))
            if not bare:
                a = self.guard(self.walk_goal(a, path), "wp", show(a)[:120])
            return ["=>", a, self.walk_goal(b, path)]
        return g


def main():
    src, fname, occ, crate, out_smt, out_labels = sys.argv[1:7]
    occ = int(occ)
    items = parse_top(open(src).read())

    # locate the k-th "(push)" that follows ";; Function-Def <fname>"
    want, seen, start = ";; Function-Def " + fname, 0, None
    pending = False
    for idx, (kind, t) in enumerate(items):
        if kind == "comment" and t.strip() == want:
            pending = True
        elif kind == "sexp" and t == ["push"] and pending:
            seen += 1
            pending = False
            if seen == occ:
                start = idx
                break
        elif kind == "sexp":
            pending = False
    if start is None:
        sys.exit("function block not found: %s #%d" % (fname, occ))
    depth, end = 0, None
    for idx in range(start, len(items)):
        kind, t = items[idx]
        if kind == "sexp" and t == ["push"]:
            depth += 1
        elif kind == "sexp" and t == ["pop"]:
            depth -= 1
            if depth == 0:
                end = idx
                break

    lab = Labeler()
    out = []
    section, in_module, depth = None, False, 0
    for idx in range(0, start):
        kind, t = items[idx]
        if kind == "comment":
            s = t.strip()
            if s.startswith(";; MODULE"):
                in_module = True
            for p in (";; Function-Axioms ", ";; Function-Specs ", ";; Broadcast "):
                if s.startswith(p):
                    section = s[len(p):]
            if s.startswith(";; Function-Def ") or s.startswith(";; Function-Decl "):
                section = None
            if depth == 0:
                out.append(t)
            continue
        if t == ["push"]:
            depth += 1
            continue
        if t == ["pop"]:
            depth -= 1
            continue
        if depth > 0 or dropped(t):
            continue
        if (in_module and is_cmd(t, "assert") and section and section.startswith(crate)):
            t = ["assert", lab.guard(t[1], "module", section)]
        out.append(show(t))

    body = [t for kind, t in items[start + 1:end] if kind == "sexp" and not dropped(t)]
    asserts = [i for i, t in enumerate(body) if is_cmd(t, "assert")]
    goal_i = asserts[-1]
    for i, t in enumerate(body):
        if not is_cmd(t, "assert"):
            continue
        if i == goal_i:
            assert is_cmd(t[1], "not"), "last assert is not a negated goal"
            body[i] = ["assert", ["not", lab.walk_goal(t[1][1], [])]]
        elif t[1] != "fuel_defaults":
            body[i] = ["assert", lab.guard(t[1], "hyp", show(t[1])[:120])]
    out.append(";; ---- function block %s #%d ----" % (fname, occ))
    out.extend(show(t) for t in body)

    decls = ["(declare-const %s Bool)" % l["label"] for l in lab.labels]
    # options must stay first; labels are declared right after them
    head = [l for l in out if l.startswith("(set-option")]
    rest = [l for l in out if not l.startswith("(set-option")]
    with open(out_smt, "w") as f:
        f.write("\n".join(head + decls + rest) + "\n")
    with open(out_labels, "w") as f:
        json.dump({"source": src, "function": fname, "occurrence": occ,
                   "labels": lab.labels}, f, indent=1)
    kinds = {}
    for l in lab.labels:
        kinds[l["kind"]] = kinds.get(l["kind"], 0) + 1
    print("%s #%d: %d labels %s" % (fname, occ, len(lab.labels), kinds))


if __name__ == "__main__":
    main()
