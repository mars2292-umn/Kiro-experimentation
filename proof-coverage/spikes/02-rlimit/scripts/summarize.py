"""Summarize Spike 2 measurements (queries.csv, checks.csv from measure.py).

Usage: summarize.py <measure-dir> <evidence-dir>
Prints the summary and writes the small evidence CSVs.
"""
import csv
import math
import os
import shutil
import statistics
import sys
from collections import Counter, defaultdict


def pct(xs, p):
    xs = sorted(xs)
    if not xs:
        return float('nan')
    k = (len(xs) - 1) * p
    lo, hi = math.floor(k), math.ceil(k)
    return xs[lo] + (xs[hi] - xs[lo]) * (k - lo)


def dist(name, xs):
    return '%-34s n=%-4d min=%.3f median=%.3f p90=%.3f max=%.3f' % (
        name, len(xs), min(xs), statistics.median(xs), pct(xs, 0.9), max(xs))


def bucket(b):
    for lim, name in ((100, '<100'), (1000, '100-999'), (10_000, '1k-9.9k'),
                      (100_000, '10k-99k')):
        if b < lim:
            return name
    return '>=100k'


BUCKETS = ['<100', '100-999', '1k-9.9k', '10k-99k', '>=100k']


def main():
    mdir, edir = sys.argv[1:3]
    Q = list(csv.DictReader(open(os.path.join(mdir, 'queries.csv'))))
    C = list(csv.DictReader(open(os.path.join(mdir, 'checks.csv'))))
    for r in Q:
        for k in ('U', 'U_repeat', 'UC', 'L', 'LC', 'LC_core_cost', 'n_labels', 'n_goals',
                  'verus_limit'):
            r[k] = int(r[k])
    for r in C:
        for k in ('baseline', 'limit', 'cost', 'verus_limit'):
            r[k] = int(r[k])

    print('# Spike 2 summary')
    print('\n## Corpus')
    crates = Counter(r['crate'] for r in Q)
    print('%d queries from %d crates: %s' % (len(Q), len(crates),
                                               ', '.join('%s %d' % kv for kv in crates.items())))
    us = [r['U'] for r in Q]
    print('unlabeled cost per query: min=%d median=%d p90=%d max=%d; Verus limits: %s' % (
        min(us), statistics.median(us), pct(us, .9), max(us),
        dict(Counter(r['verus_limit'] for r in Q))))
    goals = [r for r in C if r['kind'] == 'initial']
    print('goals (per-goal Initial_Checks): %d; labels per query: median %d, max %d' % (
        len(goals), statistics.median(r['n_labels'] for r in Q), max(r['n_labels'] for r in Q)))

    print('\n## Replay fidelity and repeatability (unlabeled, as Verus ran it)')
    with_tr = [r for r in Q if r['verus_cost'] != '']
    same = sum(1 for r in with_tr if int(r['verus_cost']) == r['U'])
    print('replayed cost == cost Verus observed (transcript): %d/%d' % (same, len(with_tr)))
    for r in with_tr:
        if int(r['verus_cost']) != r['U']:
            print('  differs: %s %s verus=%s replay=%d' % (r['crate'], r['function'],
                                                          r['verus_cost'], r['U']))
    print('two replays give the same cost: %d/%d' % (sum(r['U'] == r['U_repeat'] for r in Q),
                                                     len(Q)))
    rep = [int(r['repeat_cost']) / r['cost'] for r in goals if r['repeat_cost'] and r['cost']]
    print(dist('same Initial_Check run twice in one session, 2nd/1st', rep))

    print('\n## Whole-query cost ratios (labeled form has every goal enabled)')
    print(dist('UC/U  (cores on, no labels)', [r['UC'] / r['U'] for r in Q]))
    print(dist('L/U   (labels, cores off)', [r['L'] / r['U'] for r in Q]))
    print(dist('LC/L  (cores on, given labels)', [r['LC'] / r['L'] for r in Q]))
    print(dist('LC/U  (Initial_Check form vs Verus)', [r['LC'] / r['U'] for r in Q]))
    print('get-unsat-core cost: max %d' % max(r['LC_core_cost'] for r in Q))
    print('LC/U by unlabeled cost bucket:')
    by = defaultdict(list)
    for r in Q:
        by[bucket(r['U'])].append(r['LC'] / r['U'])
    for b in BUCKETS:
        if by[b]:
            print('  ' + dist('U ' + b, by[b]))
    worst = sorted(Q, key=lambda r: -r['LC'] / r['U'])[:5]
    print('largest LC/U: ' + '; '.join('%s q%s U=%d LC=%d (%.2f)' % (
        r['function'], r['qidx'], r['U'], r['LC'], r['LC'] / r['U']) for r in worst))

    print('\n## Per-goal Initial_Check (labels + cores, other goals disabled) vs the query')
    qcost = {(r['crate'] + '/' + r['file'], r['qidx']): r for r in Q}
    gr = []
    for g in goals:
        q = qcost[(g['tag'], g['qidx'])]
        gr.append((g['cost'] / q['U'], g, q))
    print(dist('goal Initial cost / query U', [x for x, _, _ in gr]))
    print('per-goal Initial_Check results under the Verus limit: %s' % dict(
        Counter(g['result'] for g in goals)))
    print('Baseline_Cost (per-goal Initial) distribution: min=%d median=%d max=%d; '
          'baselines < 100: %d; == 0: %d' % (
              min(g['cost'] for g in goals), statistics.median(g['cost'] for g in goals),
              max(g['cost'] for g in goals), sum(g['cost'] < 100 for g in goals),
              sum(g['cost'] == 0 for g in goals)))

    print('\n## D-25: Initial_Checks that would exceed a limit of h x (unlabeled query cost)')
    print('(h = how close the Normal_Verus_Run limit is to the query\'s own cost)')
    print('%-6s %-28s %-28s' % ('h', 'whole-query LC > h*U', 'per-goal Initial > h*U'))
    for h in (1.0, 1.1, 1.25, 1.5, 2.0, 3.0):
        a = sum(r['LC'] > h * r['U'] for r in Q)
        b = sum(x > h for x, _, _ in gr)
        print('%-6s %4d/%-4d (%5.1f%%)          %4d/%-4d (%5.1f%%)' % (
            h, a, len(Q), 100 * a / len(Q), b, len(gr), 100 * b / len(gr)))
    print('with the default limit (30,000,000): per-goal Initial RLE %d/%d' % (
        sum(g['result'] == 'rle' for g in goals), len(goals)))

    print('\n## Confirmation and Shrink checks at ceil(3 x Baseline_Cost)')
    pc = [r for r in C if r['kind'] in ('confirmation', 'shrink')]
    for kind in ('confirmation', 'shrink'):
        ks = [r for r in pc if r['kind'] == kind]
        print('%s: %d checks, results %s' % (kind, len(ks), dict(Counter(r['result'] for r in ks))))
    rle = [r for r in pc if r['result'] == 'rle']
    print('RLE checks re-run under 30,000,000: %s' % dict(Counter(r['ref_result'] for r in rle)))
    print('by baseline bucket (checks / RLE / RLE whose re-run gave unsat or sat):')
    for b in BUCKETS:
        bs = [r for r in pc if bucket(r['baseline']) == b]
        if bs:
            br = [r for r in bs if r['result'] == 'rle']
            sp = [r for r in br if r['ref_result'] in ('unsat', 'sat')]
            print('  B %-8s %5d / %4d / %d' % (b, len(bs), len(br), len(sp)))
    # real cost relative to baseline (unlimited where known)
    real = []
    for r in pc:
        c = int(r['ref_cost']) if r['result'] == 'rle' and r['ref_cost'] else r['cost']
        if r['result'] == 'rle' and r['ref_result'] == 'rle':
            continue
        real.append((r, c))
    print('true cost / Baseline_Cost of checks whose result is unsat (what a limit must allow):')
    for b in BUCKETS:
        xs = [c / r['baseline'] for r, c in real
              if r['baseline'] and bucket(r['baseline']) == b and
              (r['result'] == 'unsat' or r['ref_result'] == 'unsat')]
        if xs:
            print('  ' + dist('B ' + b, xs))
    unsat_abs = [c for r, c in real if r['result'] == 'unsat' or r['ref_result'] == 'unsat']
    print('largest true cost of an unsat Confirmation/Shrink check: %d' % max(unsat_abs))
    print('spurious RLE (re-run gives unsat or sat) avoided by a floor F on the limit:')
    sp = [r for r in rle if r['ref_result'] in ('unsat', 'sat')]
    for F in (0, 1000, 2000, 5000, 10_000, 50_000):
        left = sum(1 for r in sp if int(r['ref_cost']) > max(F, r['limit']))
        print('  F=%-6d spurious RLE left %d/%d' % (F, left, len(sp)))

    # evidence files
    shutil.copy(os.path.join(mdir, 'queries.csv'), os.path.join(edir, 'queries.csv'))
    with open(os.path.join(edir, 'rle_checks.csv'), 'w', newline='') as f:
        keys = ['tag', 'qidx', 'function', 'goal', 'kind', 'enabled', 'baseline', 'limit',
                'cost', 'result', 'reason', 'ref_result', 'ref_cost']
        w = csv.DictWriter(f, fieldnames=keys, extrasaction='ignore')
        w.writeheader()
        w.writerows(rle)
    with open(os.path.join(edir, 'goal_initial.csv'), 'w', newline='') as f:
        w = csv.writer(f)
        w.writerow(['tag', 'qidx', 'function', 'goal', 'query_U', 'baseline', 'repeat_cost',
                    'core', 'n_labels', 'verus_limit', 'result'])
        for x, g, q in gr:
            w.writerow([g['tag'], g['qidx'], g['function'], g['goal'], q['U'], g['cost'],
                        g['repeat_cost'], g['core'], g['n_labels'], g['verus_limit'],
                        g['result']])


if __name__ == '__main__':
    main()
