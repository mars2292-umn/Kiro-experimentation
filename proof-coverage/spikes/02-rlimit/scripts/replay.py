"""Split a Verus `--log smt` file into global commands and queries, and
rewrite it into the labeled form used by Spike 2.

Labeled form (a text-level approximation of the per-element Labels of the
spec; Spike 1 builds the real ones inside Verus):

* every top-level `assert` of a query other than the negated goal (requires,
  parameter type invariants, fuel_defaults, ...) becomes `(assert (=> L A))`;
* inside the negated goal `(assert (not W))`, every hypothesis on the
  weakest-precondition spine, i.e. every `(=> H P)` reached from W through
  `and`, `=>` and `let` whose H is not a Verus goal label
  `%%location_label%%n`, becomes `(=> (=> L H) P)`; goal formulas (the P of
  `(=> %%location_label%%n P)`) are left alone;
* every global `assert` in a section that belongs to the crate under test
  (`;; Function-Specs <crate>::f`, `;; Function-Axioms <crate>::f`,
  `;; Broadcast <crate>::...`, ...) becomes `(assert (=> G A))`.

L and G are fresh Bool constants (`cov!h<n>`, `cov!g<n>`), enabled with
`check-sat-assuming`. A label that is not assumed is free, so the solver may
set it false, which removes the guarded hypothesis.
"""
import math
from smt import parse_commands, show, head, Z3

GOAL_PREFIX = '%%location_label%%'


class Query:
    def __init__(self, idx, section, pushed):
        self.idx = idx            # position among the file's queries
        self.section = section    # e.g. 'Function-Def basic::add1'
        self.pushed = pushed      # wrapped in (push)/(pop) by Verus
        self.local = []           # commands between the first stats call and check-sat
        self.rlimit = None        # value of the (set-option :rlimit N) before check-sat
        self.goals = []           # goal label names declared in the query

    @property
    def function(self):
        parts = self.section.split(' ', 1)
        return parts[1] if len(parts) > 1 else self.section


def split_log(cmds):
    """Return (items, header) where items is a list of ('g', section, sexpr)
    and ('q', Query), in log order. `header` are the leading set-options."""
    items = []
    q = None
    nq = 0
    last_rlimit = None
    for cmd in cmds:
        if len(cmd) == 3:
            section, fsection, c = cmd
        else:
            (section, c), fsection = cmd, cmd[0]
        h = head(c)
        if q is None:
            if h == 'push':
                q = Query(nq, fsection, True)
                continue
            if h == 'get-info' and c[1] == ':all-statistics':
                q = Query(nq, fsection, False)
                continue
            items.append(('g', section, c))
            continue
        # inside a query
        if h == 'get-info':
            continue
        if h == 'set-option' and c[1] == ':rlimit':
            last_rlimit = int(c[2])
            continue
        if h == 'check-sat':
            q.rlimit = last_rlimit
            q.checked = True
            continue
        if h == 'pop':
            items.append(('q', q))
            nq += 1
            q = None
            continue
        if getattr(q, 'checked', False):
            raise ValueError('unexpected command after check-sat: %s' % show(c)[:200])
        if h == 'declare-const' and c[1].startswith(GOAL_PREFIX):
            q.goals.append(c[1])
        q.local.append(c)
    if q is not None:            # single-check query without push/pop (bit-vector spinoff)
        items.append(('q', q))
    return items


class Labeler:
    def __init__(self):
        self.n_local = 0
        self.n_global = 0

    def fresh_local(self):
        self.n_local += 1
        return 'cov!h%d' % self.n_local

    def fresh_global(self):
        self.n_global += 1
        return 'cov!g%d' % self.n_global

    def spine(self, e, labels):
        if isinstance(e, list) and e:
            if e[0] == 'and':
                return ['and'] + [self.spine(x, labels) for x in e[1:]]
            if e[0] == '=>' and len(e) == 3:
                hyp, rest = e[1], e[2]
                if isinstance(hyp, str) and hyp.startswith(GOAL_PREFIX):
                    return e                       # labeled goal: leave the goal formula
                lab = self.fresh_local()
                labels.append(lab)
                return ['=>', ['=>', lab, hyp], self.spine(rest, labels)]
            if e[0] == 'let' and len(e) == 3:
                return ['let', e[1], self.spine(e[2], labels)]
        return e

    def label_query(self, q):
        """Return (commands, labels) for the labeled form of the query's local part."""
        labels = []
        out = []
        asserts = [i for i, c in enumerate(q.local) if head(c) == 'assert']
        goal_i = asserts[-1] if asserts else None
        for i, c in enumerate(q.local):
            if head(c) == 'assert':
                body = c[1]
                if i == goal_i and head(body) == 'not':
                    out.append(['assert', ['not', self.spine(body[1], labels)]])
                else:
                    lab = self.fresh_local()
                    labels.append(lab)
                    out.append(['assert', ['=>', lab, body]])
            else:
                out.append(c)
        decls = [['declare-const', l, 'Bool'] for l in labels]
        return decls + out, labels


def is_user_section(section, crate):
    parts = section.split(' ', 1)
    return len(parts) == 2 and parts[1].startswith(crate + '::')


def replay(path, crate, z3exe, labeled, cores, on_query, z3_args=()):
    """Replay the log in one Z3 session (as Verus ran it), calling
    on_query(z, q, labels) in place of each Verus check-sat. Each query's
    local commands are wrapped in push/pop like Verus does."""
    cmds = parse_commands(open(path).read(), named=True)
    items = split_log(cmds)
    z = Z3(z3exe, z3_args)
    lab = Labeler()
    global_labels = []
    if cores:
        z.send('(set-option :produce-unsat-cores true)')
    batch = []
    for it in items:
        if it[0] == 'g':
            _, section, c = it
            if labeled and head(c) == 'assert' and is_user_section(section, crate):
                g = lab.fresh_global()
                global_labels.append(g)
                batch.append('(declare-const %s Bool)' % g)
                batch.append(show(['assert', ['=>', g, c[1]]]))
            else:
                batch.append(show(c))
            continue
        q = it[1]
        if batch:
            z.send(batch)
            batch = []
        if q.pushed:
            z.send('(push)')
        if labeled:
            local, labels = lab.label_query(q)
            labels = global_labels + labels
        else:
            local, labels = q.local, []
        c0 = z.rlimit_count()
        z.send([show(c) for c in local])
        q.init_cost = z.rlimit_count() - c0
        on_query(z, q, labels)
        if q.pushed:
            z.send('(pop)')
    if batch:
        z.send(batch)
    errors = z.errors
    z.close()
    return items, errors


def assuming(labels, extra=()):
    lits = list(labels) + list(extra)
    return '(check-sat-assuming (%s))' % ' '.join(lits)


def ceil_mult(m, b):
    return int(math.ceil(m * b))
