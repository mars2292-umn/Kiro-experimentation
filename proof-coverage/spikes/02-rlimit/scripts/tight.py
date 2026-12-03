"""Spike 2, D-25 with tight limits: give every function of a crate a
`#[verifier::rlimit(x)]` with x * 3,000,000 = k * (its most expensive
query's unlabeled cost), run Verus, and replay the logged queries under the
limits Verus logged: unlabeled (as Verus), labeled whole-query, and the
per-goal Initial_Check (labels + cores, other goals disabled).

Usage: tight.py <verus> <z3> <queries.csv> <out-dir> <crate>=<lib.rs> ...
"""
import csv
import glob
import json
import os
import re
import subprocess
import sys
from collections import defaultdict

from replay import replay, assuming
from measure import classify

KS = [1.0, 1.1, 1.25, 1.5, 2.0]
PER_SECOND = 3_000_000
HEADROOM = 2.0          # recommended Initial_Check limit: max(2 L, L + 100,000), 0 if L == 0
ADDITIVE = 100_000


def recommended(limit):
    return 0 if limit == 0 else max(int(HEADROOM * limit), limit + ADDITIVE)


def with_limits(src, limits):
    lines = src.split('\n')
    for name, x in limits.items():
        pat = re.compile(r'^(\s*)(pub )?(open |closed )?(proof |spec )?fn %s\b' % re.escape(name))
        idx = [i for i, l in enumerate(lines) if pat.match(l)]
        if not idx:
            continue
        i = idx[-1]                       # the impl, not a trait declaration
        indent = pat.match(lines[i]).group(1)
        lines.insert(i, '%s#[verifier::rlimit(%.9g)]' % (indent, x))
    return '\n'.join(lines)


def replay_checks(path, crate, z3, limit_of):
    """Per-goal Initial_Checks (and one whole-query check) under limit_of(L),
    L being the limit Verus logged for the query. One replay per call, so
    each check runs once at its place in the session."""
    rows = []

    def onq(z, q, labels):
        lim = limit_of(q.rlimit)
        for g in (q.goals or [None]):
            extra = ['(not %s)' % o for o in q.goals if o != g]
            z.send('(push)')
            r = z.check(assuming(labels, extra), rlimit=lim, core=True)
            z.send('(pop)')
            rows.append((q, g, classify(r), r['cost']))
        z.send('(push)')
        r = z.check(assuming(labels), rlimit=lim, core=True)
        z.send('(pop)')
        rows.append((q, 'ALL', classify(r), r['cost']))

    replay(path, crate, z3, True, True, onq)
    return rows


def main():
    verus, z3, qcsv, outdir = sys.argv[1:5]
    crates = dict(a.split('=', 1) for a in sys.argv[5:])
    cost = defaultdict(int)
    for r in csv.DictReader(open(qcsv)):
        if r['crate'] in crates:
            name = r['function'].split('::')[-1]
            cost[(r['crate'], name)] = max(cost[(r['crate'], name)], int(r['U']))
    print('k = per-function limit / unlabeled cost of the function\'s most expensive query.')
    print('Per k: Verus result; queries; unlabeled replay under the logged limit (RLE count);')
    print('labeled whole-query check RLE; per-goal Initial_Check RLE / goals under the logged')
    print('limit L, and under the recommended max(2 L, L + 100,000).')
    for k in KS:
        tot = defaultdict(int)
        for crate, src_path in crates.items():
            limits = {n: k * c / PER_SECOND for (cr, n), c in cost.items() if cr == crate}
            d = os.path.join(outdir, 'k%s' % k, crate)
            os.makedirs(d, exist_ok=True)
            open(os.path.join(d, 'lib.rs'), 'w').write(with_limits(open(src_path).read(), limits))
            logd = os.path.join(d, 'log')
            res = subprocess.run([verus, os.path.join(d, 'lib.rs'), '--crate-type=lib',
                                  '--crate-name', crate, '--log', 'smt', '--log-dir', logd,
                                  '--output-json'], capture_output=True, text=True)
            vr = json.loads(res.stdout)['verification-results']
            tot['verus_ok'] += vr['success']
            tot['verus_err'] += vr['errors']
            for path in sorted(glob.glob(os.path.join(logd, '*.smt2'))):
                # unlabeled, as Verus ran it
                un = []
                replay(path, crate, z3, False, False,
                       lambda z, q, l: un.append((q, classify(z.check('(check-sat)',
                                                                       rlimit=q.rlimit)))))
                for q, c in un:
                    tot['queries'] += 1
                    tot['U_rle'] += c == 'rle'
                lab = replay_checks(path, crate, z3, lambda l: l)
                rec_rows = replay_checks(path, crate, z3, recommended)
                for (q, g, c, _), (_, _, rec, _) in zip(lab, rec_rows):
                    if g == 'ALL':
                        tot['LC_rle'] += c == 'rle'
                    else:
                        tot['goals'] += 1
                        tot['G_rle'] += c == 'rle'
                        tot['G_rle_rec'] += rec == 'rle'
                        if rec == 'rle':
                            tot.setdefault('rec_examples', []).append(
                                '%s %s limit=%d recommended=%d' % (
                                    q.function, g, q.rlimit, recommended(q.rlimit)))
                        if c == 'rle':
                            tot.setdefault('examples', [])
                            if len(tot['examples']) < 3:
                                tot['examples'].append('%s %s limit=%d' % (q.function, g,
                                                                           q.rlimit))
        print('k=%-4s verus success %d/%d crates (errors %d); queries %d; U RLE %d; '
              'labeled whole-query RLE %d; per-goal Initial RLE %d/%d, with headroom %d' % (
                  k, tot['verus_ok'], len(crates), tot['verus_err'], tot['queries'],
                  tot['U_rle'], tot['LC_rle'], tot['G_rle'], tot['goals'], tot['G_rle_rec']))
        for e in tot.get('examples', []):
            print('       e.g. ' + e)
        for e in tot.get('rec_examples', []):
            print('       RLE even with headroom: ' + e)


if __name__ == '__main__':
    main()
