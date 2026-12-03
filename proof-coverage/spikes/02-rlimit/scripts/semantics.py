"""Spike 2: semantics of Z3's `rlimit` option in a session whose
`rlimit-count` is cumulative. Prints a report to stdout.

Usage: semantics.py <z3> <log.smt2> <crate>
"""
import signal
import sys
import time
from smt import Z3, parse_commands, show, head
from replay import replay, split_log, assuming


class Stop(Exception):
    pass


def run_until(path, crate, z3, k, limit, labeled=False, cores=False, use_assuming=False,
              after=None):
    """Replay the log; at query k check under `limit`; return that check's
    record plus the rlimit-count just before it. Queries before k run
    unlimited exactly as Verus ran them. If `after` is given, it is called
    with (z, q) for the query after k (to test the session after a cancel)."""
    out = {}

    def onq(z, q, labels):
        if q.idx < k:
            z.check('(check-sat)', rlimit=0)
            return
        if q.idx == k:
            out['count_before'] = z.rlimit_count()
            cmd = assuming(labels) if use_assuming else '(check-sat)'
            out['rec'] = z.check(cmd, rlimit=limit, core=cores)
            if after is None:
                raise Stop()
            return
        out['after'] = after(z, q)
        raise Stop()

    try:
        replay(path, crate, z3, labeled, cores, onq)
    except Stop:
        pass
    return out


def main():
    z3, path, crate = sys.argv[1:4]
    print('# rlimit semantics on %s' % path)

    # 1. bookkeeping commands and a limit left set across other commands
    cmds = parse_commands(open(path).read())
    z = Z3(z3)
    pre = []
    for _, c in cmds:
        if head(c) == 'push':
            break
        pre.append(show(c))
    z.send(pre)
    a = z.rlimit_count(); b = z.rlimit_count()
    z.send('(echo "x")'); c = z.rlimit_count()
    z.send('(set-option :rlimit 7)'); d = z.rlimit_count()
    z.send('(get-info :version)'); e = z.rlimit_count()
    print('\n## 1. Bookkeeping commands')
    print('rlimit-count after prelude: %d; after another get-info: %d; after echo: %d; '
          'after (set-option :rlimit 7): %d; after get-info :version: %d' % (a, b, c, d, e))
    out = z.send('(push)'); f = z.rlimit_count()
    print('(push) with :rlimit 7 still set -> output %r, rlimit-count %d' % (out, f))
    z.send('(set-option :rlimit 0)')
    out = z.send(['(push)', '(assert true)', '(check-sat)', '(pop)'])
    print('after (set-option :rlimit 0): push/assert/check-sat/pop -> %r' % out)
    z.close()

    # 2. per-query costs in one unlimited session
    costs = []
    counts = []
    def onq(z, q, labels):
        counts.append(z.rlimit_count())
        costs.append((q.idx, q.function, q.rlimit, z.check('(check-sat)', rlimit=0)['cost']))
    items, _ = replay(path, crate, z3, False, False, onq)
    print('\n## 2. Per-query cost (unlimited session), with the cumulative count before each check')
    for (i, f, lim, cst), cnt in zip(costs, counts):
        print('q%-2d %-36s verus-limit=%-9s count-before=%-8d cost=%d' % (i, f, lim, cnt, cst))

    # 3. relative or absolute: limit == cost while the cumulative count >> cost
    big = [x for x in sorted(costs, key=lambda x: -x[3])][:4]
    print('\n## 3. Limit equal to the per-check cost, far below the cumulative count')
    for i, f, lim, cst in big:
        r = run_until(path, crate, z3, i, cst)
        print('q%-2d cost=%-7d count-before=%-8d limit=%-7d -> %s %s (consumed %d)' % (
            i, cst, r['count_before'], cst, r['rec']['result'], r['rec']['reason'] or '',
            r['rec']['cost']))

    # 4. exact threshold: smallest limit that still gives unsat
    print('\n## 4. Smallest limit that gives unsat, by bisection (fresh session per probe)')
    for i, f, lim, cst in big[:3] + sorted(costs, key=lambda x: x[3])[:2]:
        lo, hi = 0, cst + 1000          # lo fails (or is 0 = no limit), hi passes
        rr = run_until(path, crate, z3, i, hi)
        assert rr['rec']['result'] == 'unsat', rr
        lo = 0
        while hi - lo > 1:
            mid = (lo + hi) // 2
            if mid == 0:
                break
            r = run_until(path, crate, z3, i, mid)
            if r['rec']['result'] == 'unsat':
                hi = mid
            else:
                lo = mid
                last_fail = r['rec']
        print('q%-2d cost=%-7d min-passing-limit=%-7d (limit %d gives %s %s, consumed %d)' % (
            i, cst, hi, lo, last_fail['result'], last_fail['reason'], last_fail['cost']))

    # 5. limit 0 is no limit; limit 1
    i, f, lim, cst = big[0]
    r0 = run_until(path, crate, z3, i, 0)
    r1 = run_until(path, crate, z3, i, 1)
    print('\n## 5. Limit 0 and limit 1 on q%d (cost %d)' % (i, cst))
    print('limit 0 -> %s (consumed %d); limit 1 -> %s %s (consumed %d)' % (
        r0['rec']['result'], r0['rec']['cost'], r1['rec']['result'], r1['rec']['reason'],
        r1['rec']['cost']))

    # 6. session after a cancel: next query unlimited
    nxt = i + 1
    ref = [c for c in costs if c[0] == nxt]
    if ref:
        def after(z, q):
            return z.check('(check-sat)', rlimit=0)
        r = run_until(path, crate, z3, i, cst // 2, after=after)
        print('\n## 6. Session after a canceled check')
        print('q%d at limit %d -> %s %s; then q%d unlimited -> %s cost %d (cost in an '
              'uncanceled session: %d)' % (i, cst // 2, r['rec']['result'], r['rec']['reason'],
                                          nxt, r['after']['result'], r['after']['cost'],
                                          ref[0][3]))

    # 7. same with the labeled form, check-sat-assuming, cores on
    print('\n## 7. Labeled form, check-sat-assuming, :produce-unsat-cores true, inside push')
    for i, f, lim, cst in big[:2]:
        full = run_until(path, crate, z3, i, 0, labeled=True, cores=True, use_assuming=True)
        lc = full['rec']['cost']
        half = run_until(path, crate, z3, i, lc // 2, labeled=True, cores=True,
                         use_assuming=True)
        exact = run_until(path, crate, z3, i, lc, labeled=True, cores=True, use_assuming=True)
        print('q%-2d labeled cost=%-7d count-before=%-8d: limit %d -> %s %s; limit %d -> %s' % (
            i, lc, full['count_before'], lc // 2, half['rec']['result'], half['rec']['reason'],
            lc, exact['rec']['result']))

    # 8. an interrupt (how Verus_Cov would stop a Check) vs a resource limit
    print('\n## 8. SIGINT during a check (a toy query that runs for seconds)')
    z = Z3(z3)
    z.send(['(declare-fun f (Int) Int)',
            '(assert (forall ((x Int)) (! (> (f x) (f (+ x 1))) :pattern ((f x)))))',
            '(assert (> (f 0) 0))', '(assert (< (f 50) 0))'])
    c0 = z.rlimit_count()
    z.p.stdin.write('(check-sat)\n(echo "@@spike2@@")\n')
    z.p.stdin.flush()
    time.sleep(1.0)
    z.p.send_signal(signal.SIGINT)
    out = []
    while True:
        line = z.p.stdout.readline().strip()
        if line == '@@spike2@@':
            break
        out.append(line)
    reason = z.send('(get-info :reason-unknown)')
    after = z.send(['(push)', '(assert false)', '(check-sat)', '(pop)'])
    print('result %s, %s, consumed %d; next check in the same session -> %s' % (
        out, reason[0], z.rlimit_count() - c0, after))
    z.close()


if __name__ == '__main__':
    main()
