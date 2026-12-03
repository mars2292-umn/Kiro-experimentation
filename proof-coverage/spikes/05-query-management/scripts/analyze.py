#!/usr/bin/env python3
"""Helpers for the Spike 5 evidence. Reads Verus `--log smt` files (*.smt2).

  analyze.py sections LOG              top-level ';; <kind> <name>' section headers (what pruning kept)
  analyze.py queries LOG...            one line per (check-sat): file, enclosing span comment, labels, options
  analyze.py extract LOG OUTDIR        write one standalone script per (push)...(pop) query of a shared
                                       session log: every top-level command before the push, then the block
  analyze.py normalize FILE            the commands of FILE without comments, one per line, for diffs
  analyze.py rlimit FILE Z3            run FILE through Z3, print rlimit-count deltas around each check-sat
"""
import os, re, subprocess, sys


def tokens(text):
    """Yield ('comment', str) or ('cmd', str) for each top-level item, with the push depth."""
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c == ";":
            j = text.find("\n", i)
            j = n if j < 0 else j
            yield "comment", text[i:j]
            i = j
        elif c == "(":
            depth, j = 0, i
            while j < n:
                d = text[j]
                if d == '"':
                    j = text.index('"', j + 1)
                elif d == "|":
                    j = text.index("|", j + 1)
                elif d == ";":
                    j = text.find("\n", j)
                    if j < 0:
                        j = n
                    continue
                elif d == "(":
                    depth += 1
                elif d == ")":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
            yield "cmd", text[i : j + 1]
            i = j + 1
        else:
            raise SystemExit(f"unexpected character {c!r} at {i}")


def squash(cmd):
    return re.sub(r"\s+", " ", cmd).replace("( ", "(").replace(" )", ")").strip()


def head(cmd):
    m = re.match(r"\(\s*([^\s()]+)", cmd)
    return m.group(1) if m else ""


def sections(path):
    for kind, s in tokens(open(path).read()):
        if kind == "comment" and re.match(r";; [A-Z][A-Za-z-]+( |$)", s) and not s.startswith(";; MODULE"):
            print(s[3:])


def queries(paths):
    for path in paths:
        last_span, last_sec, labels, opts, idx = None, "", 0, [], 0
        for kind, s in tokens(open(path).read()):
            if kind == "comment":
                if re.match(r";; \S+\.rs:\d+:\d+", s):
                    last_span = s[3:]
                elif re.match(r";; (Function-|Spec-|query spun off)", s):
                    last_sec = s[3:]
                continue
            h = head(s)
            if h == "declare-const" and "%%location_label%%" in s:
                labels += 1
            elif h == "set-option" and "rlimit" not in s:
                opts.append(squash(s)[12:-1])
            elif h == "check-sat":
                idx += 1
                print(f"{os.path.basename(path)}\t#{idx}\t{last_sec}\t{last_span}\tlabels={labels}")
                labels = 0
            elif h == "assert" and "(not %%location_label%%" in squash(s):
                print(f"{os.path.basename(path)}\t(re-check: {squash(s)})")


def extract(path, outdir):
    os.makedirs(outdir, exist_ok=True)
    prefix, block, depth, n = [], None, 0, 0
    for kind, s in tokens(open(path).read()):
        if kind == "comment":
            continue
        h = head(s)
        if h == "push":
            depth += 1
            if depth == 1:
                block = []
                continue
        elif h == "pop":
            depth -= 1
            if depth == 0:
                if any(head(c) == "check-sat" for c in block):
                    n += 1
                    base = os.path.splitext(os.path.basename(path))[0]
                    with open(os.path.join(outdir, f"{base}.q{n:02d}.smt2"), "w") as f:
                        f.write("\n".join(prefix + block) + "\n")
                block = None
                continue
        (prefix if block is None else block).append(s)
    # a log with no push (single-check, e.g. bit_vector) is itself one query
    if n == 0:
        base = os.path.splitext(os.path.basename(path))[0]
        with open(os.path.join(outdir, f"{base}.q01.smt2"), "w") as f:
            f.write("\n".join(prefix) + "\n")


def normalize(path):
    for kind, s in tokens(open(path).read()):
        if kind == "cmd":
            print(squash(s))


def rlimit(path, z3):
    """Verus brackets every query with three (get-info :all-statistics): after the push, after the
    query's assertions, after the check-sat. Print (init, run) rlimit-count deltas per query."""
    out = subprocess.run([z3, "-smt2", path], capture_output=True, text=True).stdout
    counts = [int(m) for m in re.findall(r":rlimit-count\s+(\d+)", out)]
    results = re.findall(r"^(unsat|sat|unknown)$", out, re.M)
    deltas = [(counts[i + 1] - counts[i], counts[i + 2] - counts[i + 1]) for i in range(0, len(counts) - 2, 3)]
    print(f"{os.path.basename(path)}\tresults={','.join(results)}\t(init,run)={deltas}")


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "sections":
        sections(sys.argv[2])
    elif cmd == "queries":
        queries(sys.argv[2:])
    elif cmd == "extract":
        extract(sys.argv[2], sys.argv[3])
    elif cmd == "normalize":
        normalize(sys.argv[2])
    elif cmd == "rlimit":
        rlimit(sys.argv[2], sys.argv[3])
    else:
        raise SystemExit(__doc__)
