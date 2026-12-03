"""Print one query of a Verus log in both forms Spike 2 measures: as Verus
logged it (query-local part only; the prelude and module context are
omitted) and labeled, followed by the check protocol the spike uses.

Usage: sample_query.py <log.smt2> <crate> <function>
"""
import sys
from smt import parse_commands, show
from replay import split_log, Labeler, is_user_section, head


def pretty(e, ind=0):
    s = show(e)
    if len(s) + ind <= 100 or not isinstance(e, list):
        return ' ' * ind + s
    return (' ' * ind + '(' + show(e[0]) + '\n' +
            '\n'.join(pretty(x, ind + 1) for x in e[1:]) + ')')


def main():
    path, crate, fun = sys.argv[1:4]
    items = split_log(parse_commands(open(path).read(), named=True))
    lab = Labeler()
    glabels = []
    for it in items:
        if it[0] == 'g':
            if head(it[2]) == 'assert' and is_user_section(it[1], crate):
                glabels.append(lab.fresh_global())
            continue
        q = it[1]
        local, labels = lab.label_query(q)
        if q.function != fun:
            continue
        print(';; Spike 2 sample: query of %s from %s' % (fun, path.split('/logs/')[-1]))
        print(';; Prelude and module context omitted. Verus limit for this query: %s' % q.rlimit)
        print(';; ---- unlabeled (as logged; Verus brackets the check-sat with get-info)')
        print('(push)')
        for c in q.local:
            print(pretty(c, 1))
        print(' (set-option :rlimit %s)\n (check-sat)\n (set-option :rlimit 0)\n(pop)' % q.rlimit)
        print(';; ---- labeled: %d global labels (crate axioms/specs before this query) and '
              '%d query labels' % (len(glabels), len(labels)))
        print(';; (set-option :produce-unsat-cores true) is the session\'s first command')
        print('(push)')
        for c in local:
            print(pretty(c, 1))
        print(' (push)')
        print(' (set-option :rlimit %s)' % q.rlimit)
        print(' (get-info :all-statistics)   ; rlimit-count c0')
        print(' (check-sat-assuming (%s))' % ' '.join(glabels + labels))
        print(' (get-info :all-statistics)   ; rlimit-count c1; consumption = c1 - c0')
        print(' (get-unsat-core)')
        print(' (set-option :rlimit 0)')
        print(' (pop)')
        print('(pop)')
        return
    sys.exit('function not found: ' + fun)


if __name__ == '__main__':
    main()
