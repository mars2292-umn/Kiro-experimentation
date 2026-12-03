#!/usr/bin/env python3
"""Spike 4: list the goals of one logged Verus query and check each goal alone.

Usage: per_goal.py ROOT_SMT2 FUNCTION_NAME [OCCURRENCE] [--z3 Z3] [--rlimit N]

ROOT_SMT2 is a file written by `verus --log smt` (one Z3 session: prelude and
module declarations at top level, each query in its own (push) ... (pop)).
FUNCTION_NAME selects the query whose header comment is
`;; Function-Def FUNCTION_NAME` (or any other `;; <Kind> FUNCTION_NAME`
header, e.g. Spec-Termination); OCCURRENCE (default 0) picks among several
queries with the same header.

For each `%%location_label%%N` of the query the script prints the comment
Verus wrote above its declaration (the error message note) and the head of the
labeled goal expression. It then replays the query against Z3 several times in
one session: once as Verus sent it (all goal labels free) and once per goal
with every other goal label disabled by `(assert (not L))`, which is the
mechanism Verus itself uses to look for further errors (air smt_verify.rs).
Each replay also uses `(check-sat-assuming (L_i))` as a cross-check.
"""
import re
import subprocess
import sys

LABEL_RE = re.compile(r"%%location_label%%(\d+)")


def split_session(lines):
    """Return (prefix_chunks, queries). prefix_chunks[i] are the top-level
    lines before query i; queries are (header, lines) for each push..pop."""
    top = []          # top-level lines seen so far (outside push/pop)
    queries = []      # (header, start_index_in_top, body_lines)
    header = None
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith(";; ") and not re.search(r"\.rs:\d+:\d+", line):
            header = line[3:].strip()
        if line.rstrip() == "(push)":
            body = []
            i += 1
            depth = 1
            while i < len(lines):
                l2 = lines[i]
                if l2.rstrip() == "(push)":
                    depth += 1
                elif l2.rstrip() == "(pop)":
                    depth -= 1
                    if depth == 0:
                        break
                body.append(l2)
                i += 1
            queries.append((header, len(top), body))
            i += 1
            continue
        top.append(line)
        i += 1
    return top, queries


def query_until_first_check(body):
    out = []
    for line in body:
        s = line.strip()
        if s.startswith("(get-info") or s.startswith("(set-option :rlimit"):
            continue
        if s == "(check-sat)":
            break
        out.append(line)
    return out


def tokenize(text):
    return re.findall(r"\(|\)|[^\s()]+", text)


def parse(tokens, pos=0):
    if tokens[pos] == "(":
        lst = []
        pos += 1
        while tokens[pos] != ")":
            node, pos = parse(tokens, pos)
            lst.append(node)
        return lst, pos + 1
    return tokens[pos], pos + 1


def head(node, depth=0):
    if isinstance(node, str):
        return node
    if not node:
        return "()"
    h = node[0] if isinstance(node[0], str) else head(node[0])
    if depth < 1 and len(node) > 1:
        args = [a if isinstance(a, str) else "(" + head(a, depth + 1) + " ...)" for a in node[1:3]]
        return h + " " + " ".join(args) + (" ..." if len(node) > 3 else "")
    return h


def find_label_goals(node, out):
    if isinstance(node, list):
        if len(node) == 3 and node[0] == "=>" and isinstance(node[1], str):
            m = LABEL_RE.fullmatch(node[1])
            if m:
                out[int(m.group(1))] = node[2]
        for c in node:
            find_label_goals(c, out)


def list_goals(header, body, occ):
    """Print the goal labels of one query; return (query lines, labels)."""
    q = query_until_first_check(body)
    labels = []
    for k, line in enumerate(q):
        m = re.match(r"\s*\(declare-const (%%location_label%%(\d+)) Bool\)", line)
        if m:
            comment = q[k - 1].strip()[3:] if k > 0 and q[k - 1].strip().startswith(";;") else ""
            labels.append((int(m.group(2)), m.group(1), comment))
    # goal expression heads, from the last (assert ...) of the query
    text = "\n".join(l for l in q if not l.strip().startswith(";;"))
    asserts = [m.start() for m in re.finditer(r"\(assert\b", text)]
    goals = {}
    if asserts:
        node, _ = parse(tokenize(text[asserts[-1]:]))
        find_label_goals(node, goals)
    print(f"query: {header} (occurrence {occ}); {len(labels)} goal label(s)")
    for n, name, comment in labels:
        g = goals.get(n)
        print(f"  {name}  comment={comment!r}  goal={head(g) if g is not None else '?'}")
    return q, labels


def main():
    args = sys.argv[1:]
    z3 = "z3"
    rlimit = "30000000"
    if "--z3" in args:
        k = args.index("--z3"); z3 = args[k + 1]; del args[k:k + 2]
    if "--rlimit" in args:
        k = args.index("--rlimit"); rlimit = args[k + 1]; del args[k:k + 2]
    path, fname = args[0], args[1]
    occ = int(args[2]) if len(args) > 2 else 0
    lines = open(path).read().splitlines()
    top, queries = split_session(lines)
    if not queries:
        # single-check query (bit_vector spinoff): no push/pop, one check-sat
        hdrs = [l[3:].strip() for l in lines if re.match(r";; (Function-Def|Function-Recommends|Spec-Termination) ", l)]
        queries = [(hdrs[-1] if hdrs else "?", 0, lines)]
    if fname == "--all":
        counts = {}
        for header, _, body in queries:
            counts[header] = counts.get(header, -1) + 1
            list_goals(header, body, counts[header])
        return
    matches = [q for q in queries if q[0] and q[0].split(" ", 1)[-1] == fname]
    if len(matches) <= occ:
        sys.exit(f"no query #{occ} for {fname}; headers: {sorted(set(q[0] for q in queries))[:20]}")
    header, top_len, body = matches[occ]
    q, labels = list_goals(header, body, occ)
    # replay: one session, prefix once, then one push/pop per variant
    script = list(top[:top_len])
    variants = [("as sent (all labels free)", [], None)]
    names = [name for _, name, _ in labels]
    for name in names:
        others = [o for o in names if o != name]
        variants.append((f"only {name} (others asserted false)", others, None))
    for name in names:
        variants.append((f"only {name} (check-sat-assuming, others negated)", [], name))
    for title, disabled, assume in variants:
        script.append("(push)")
        script.extend(q)
        for o in disabled:
            script.append(f" (assert (not {o}))")
        script.append(f" (set-option :rlimit {rlimit})")
        if assume is None:
            script.append(" (check-sat)")
        else:
            lits = " ".join([assume] + [f"(not {o})" for o in names if o != assume])
            script.append(f" (check-sat-assuming ({lits}))")
        script.append(" (set-option :rlimit 0)")
        script.append("(pop)")
    res = subprocess.run([z3, "-in", "-smt2"], input="\n".join(script) + "\n",
                         capture_output=True, text=True, timeout=600)
    outs = [l for l in res.stdout.splitlines() if l in ("sat", "unsat", "unknown")]
    errs = [l for l in res.stdout.splitlines() if l.startswith("(error")]
    for (title, _, _), r in zip(variants, outs + ["<missing>"] * len(variants)):
        print(f"  {r:8s} {title}")
    for e in errs[:5]:
        print("  z3:", e)


if __name__ == "__main__":
    main()
