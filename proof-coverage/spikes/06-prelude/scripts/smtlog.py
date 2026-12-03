"""Parse a Verus `--log smt` file into commands and per-query assertion lists.

Read only: the log is a transcript of the SMT-LIB commands Verus sent to one
Z3 process for one module ("bucket").  Top-level commands outside push/pop make
the module context; each `(push) ... (check-sat) ... (pop)` is one query.
Every top-level `;; <title>` comment opens a section (rust_verify/src/verifier.rs
and commands.rs name them); the query title is the section open at its push.
"""
import re
import sys


class Cmd:
    __slots__ = ("text", "section", "depth", "line", "comments")

    def __init__(self, text, section, depth, line, comments):
        self.text = text          # the S-expression text
        self.section = section    # title of the enclosing top-level section
        self.depth = depth        # push depth at which it was issued
        self.line = line          # 1-based start line in the log
        self.comments = comments  # comment lines immediately before it

    @property
    def head(self):
        m = re.match(r"\(\s*([^\s()]+)", self.text)
        return m.group(1) if m else ""

    def body(self):
        """Text of an (assert X) without the outer assert."""
        assert self.head == "assert"
        return self.text[len("(assert"):-1].strip()


def read_commands(path):
    src = open(path, encoding="utf-8").read()
    cmds = []
    i, n, line = 0, len(src), 1
    section, depth, pending = None, 0, []
    while i < n:
        c = src[i]
        if c == "\n":
            line += 1
            i += 1
        elif c in " \t\r":
            i += 1
        elif c == ";":
            j = src.find("\n", i)
            j = n if j < 0 else j
            text = src[i:j].lstrip(";").strip()
            if depth == 0 and text and not re.match(r"^\S+\.rs:\d+:\d+", text):
                section = text
                pending = []
            else:
                pending.append(text)
            i = j
        elif c == "(":
            start, start_line, d = i, line, 0
            while i < n:
                ch = src[i]
                if ch == "\n":
                    line += 1
                elif ch == "|":
                    k = src.index("|", i + 1)
                    line += src.count("\n", i, k)
                    i = k
                elif ch == '"':
                    k = i + 1
                    while src[k] != '"' or src[k + 1:k + 2] == '"':
                        k += 2 if src[k] == '"' else 1
                    line += src.count("\n", i, k)
                    i = k
                elif ch == ";":
                    k = src.find("\n", i)
                    i = k - 1
                elif ch == "(":
                    d += 1
                elif ch == ")":
                    d -= 1
                    if d == 0:
                        i += 1
                        break
                i += 1
            text = src[start:i]
            cmd = Cmd(text, section, depth, start_line, pending)
            pending = []
            if cmd.head == "push":
                depth += 1
            elif cmd.head == "pop":
                depth -= 1
            cmds.append(cmd)
        else:
            raise ValueError(f"{path}:{line}: unexpected {c!r}")
    return cmds


class Query:
    def __init__(self, title, push_line, context, local):
        self.title = title        # e.g. "Function-Def lib::sat_fn"
        self.push_line = push_line
        self.context = context    # top-level commands active at the push
        self.local = local        # commands between push and pop

    @property
    def kind(self):
        return self.title.split(" ", 1)[0]

    @property
    def function(self):
        return self.title.split(" ", 1)[1] if " " in self.title else ""


def queries(cmds):
    """Yield one Query per push/pop block that contains a check-sat."""
    context = []
    i = 0
    while i < len(cmds):
        c = cmds[i]
        if c.head == "push" and c.depth == 0:
            j = i + 1
            local = []
            while not (cmds[j].head == "pop" and cmds[j].depth == 1):
                local.append(cmds[j])
                j += 1
            if any(x.head == "check-sat" for x in local):
                yield Query(c.section, c.line, list(context), local)
            i = j + 1
            continue
        if c.depth == 0:
            context.append(c)
        i += 1


def split_local(q):
    """Split a body query's local asserts into (pre_goal, goal).

    pre_goal: the asserts Verus emits for the `axiom`s of the AIR query, in the
    order of body_stm_to_air (vir/src/sst_to_air.rs): fuel, trait bounds of the
    type parameters, parameter type invariants, requires.  goal: the final
    `(assert (not ...))` built from the weakest precondition of the body.
    """
    asserts = [c for c in q.local if c.head == "assert"]
    goal = asserts[-1] if asserts else None
    return asserts[:-1], goal


if __name__ == "__main__":
    for q in queries(read_commands(sys.argv[1])):
        pre, goal = split_local(q)
        print(f"{q.push_line:6d} {q.title}: {len(q.context)} context cmds, "
              f"{len(pre)} pre-goal asserts")
