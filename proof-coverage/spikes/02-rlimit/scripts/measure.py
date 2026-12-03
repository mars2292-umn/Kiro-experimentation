"""Spike 2 measurements over Verus `--log smt` files.

For every query of every log file, five replays of the whole log in one Z3
session each (the way Verus runs a module):

  U   unlabeled, unsat cores off, (check-sat)            -- the Normal_Verus_Run
  UC  unlabeled, :produce-unsat-cores true, (check-sat)
  L   labeled,   cores off, (check-sat-assuming (labels))
  LC  labeled,   cores on,  (check-sat-assuming (labels)) + (get-unsat-core)
                 -- the whole-query Initial_Check
  P   labeled,   cores on, per goal: the per-obligation pipeline of
      Requirements 7 and 8 (Initial_Check under the Verus limit of the query,
      Confirmation_Check and Shrink_Checks under ceil(3 x Baseline_Cost)),
      every Check in its own push/pop. A Check that returns unknown with a
      resource reason is re-run under a limit of 30,000,000 to see whether
      the limit was spurious.

Usage: measure.py <z3> <out-dir> <crate>=<log-dir> [<crate>=<log-dir> ...]
Writes <out-dir>/queries.csv and <out-dir>/checks.csv.
"""
import csv
import glob
import os
import sys

from replay import replay, assuming, ceil_mult
from transcript import transcript_checks

MULT = 3
REF_LIMIT = 30_000_000
RESOURCE_REASONS = ('(:reason-unknown "canceled")',
                    '(:reason-unknown "max. resource limit exceeded")',
                    '(:reason-unknown "unknown")')


def classify(rec):
    if rec['result'] in ('sat', 'unsat'):
        return rec['result']
    if rec['result'] == 'unknown':
        return 'rle' if rec['reason'] in RESOURCE_REASONS else 'unknown'
    return 'error:' + rec['result']


def per_query_variant(path, crate, z3, labeled, cores, use_limit):
    rows = []

    def onq(z, q, labels):
        cmd = assuming(labels) if labeled else '(check-sat)'
        r = z.check(cmd, rlimit=q.rlimit if use_limit else 0, core=cores and labeled)
        lab = set(labels)
        rows.append({'q': q, 'init': q.init_cost, 'cost': r['cost'], 'res': classify(r),
                     'core_cost': r['core_cost'], 'n_labels': len(labels),
                     'core': len([c for c in (r['core'] or []) if c in lab])})

    _, errors = replay(path, crate, z3, labeled, cores, onq)
    if errors:
        raise RuntimeError('%s: %s' % (path, errors[:3]))
    return rows


def pipeline(path, crate, z3, checks_out, tag):
    """Session P. Appends one dict per Check to checks_out."""

    def run(z, cmd, limit, core=False):
        z.send('(push)')
        r = z.check(cmd, rlimit=limit, core=core)
        z.send('(pop)')
        r['class'] = classify(r)
        return r

    def onq(z, q, labels):
        labset = set(labels)
        goals = q.goals or [None]
        for g in goals:
            extra = ['(not %s)' % o for o in q.goals if o != g]
            base = {'tag': tag, 'qidx': q.idx, 'function': q.function, 'goal': g or '',
                    'n_goals': len(q.goals), 'n_labels': len(labels),
                    'verus_limit': q.rlimit}

            def rec(kind, r, limit, enabled, B):
                d = dict(base, kind=kind, limit=limit, enabled=enabled, baseline=B,
                         cost=r['cost'], result=r['class'], reason=r['reason'] or '',
                         ref_result='', ref_cost='')
                if r['class'] == 'rle' and limit != 0:
                    ref = run(z, cmd_for(enabled_list[0]), REF_LIMIT)
                    d['ref_result'], d['ref_cost'] = ref['class'], ref['cost']
                checks_out.append(d)
                return d

            enabled_list = [None]

            def cmd_for(en):
                return assuming(en, extra)

            enabled_list[0] = labels
            init = run(z, cmd_for(labels), q.rlimit, core=True)
            d = rec('initial', init, q.rlimit, len(labels), init['cost'])
            again = run(z, cmd_for(labels), q.rlimit)
            d['repeat_cost'] = again['cost']
            if init['class'] != 'unsat':
                continue
            B = init['cost']
            core = [c for c in init['core'] if c in labset]
            d['core'] = len(core)
            limit = ceil_mult(MULT, B)
            enabled_list[0] = core
            conf = run(z, cmd_for(core), limit)
            rec('confirmation', conf, limit, len(core), B)
            if conf['class'] != 'unsat':
                continue
            working = list(core)
            for lab in sorted(core, key=lambda s: int(s.split('!')[1][1:]) +
                              (0 if s.startswith('cov!g') else 10**6)):
                en = [w for w in working if w != lab]
                enabled_list[0] = en
                s = run(z, cmd_for(en), limit)
                rec('shrink', s, limit, len(en), B)
                if s['class'] == 'unsat':
                    working.remove(lab)

    _, errors = replay(path, crate, z3, True, True, onq)
    if errors:
        raise RuntimeError('%s: %s' % (path, errors[:3]))


def main():
    z3, outdir = sys.argv[1], sys.argv[2]
    os.makedirs(outdir, exist_ok=True)
    qrows, crows = [], []
    for spec in sys.argv[3:]:
        crate, logdir = spec.split('=', 1)
        for path in sorted(glob.glob(os.path.join(logdir, '*.smt2'))):
            name = os.path.basename(path)
            tr_path = path[:-len('.smt2')] + '.smt_transcript'
            tr = transcript_checks(tr_path) if os.path.exists(tr_path) else None
            u = per_query_variant(path, crate, z3, False, False, True)
            u2 = per_query_variant(path, crate, z3, False, False, True)
            uc = per_query_variant(path, crate, z3, False, True, True)
            lv = per_query_variant(path, crate, z3, True, False, False)
            lc = per_query_variant(path, crate, z3, True, True, False)
            for i, row in enumerate(u):
                q = row['q']
                qrows.append({
                    'crate': crate, 'file': name, 'qidx': q.idx, 'function': q.function,
                    'n_goals': len(q.goals), 'verus_limit': q.rlimit,
                    'verus_cost': tr[i]['cost'] if tr else '',
                    'U': row['cost'], 'U_repeat': u2[i]['cost'], 'UC': uc[i]['cost'],
                    'L': lv[i]['cost'], 'LC': lc[i]['cost'], 'LC_core_cost': lc[i]['core_cost'],
                    'n_labels': lc[i]['n_labels'], 'core': lc[i]['core'],
                    'U_res': row['res'], 'LC_res': lc[i]['res'],
                    'U_init': row['init'], 'LC_init': lc[i]['init'],
                })
            pipeline(path, crate, z3, crows, '%s/%s' % (crate, name))
            print('%s/%s: %d queries, %d checks so far' % (crate, name, len(u), len(crows)),
                  file=sys.stderr)
    with open(os.path.join(outdir, 'queries.csv'), 'w', newline='') as f:
        w = csv.DictWriter(f, fieldnames=list(qrows[0].keys()))
        w.writeheader()
        w.writerows(qrows)
    keys = ['tag', 'qidx', 'function', 'goal', 'n_goals', 'n_labels', 'verus_limit', 'kind',
            'enabled', 'baseline', 'limit', 'cost', 'result', 'reason', 'ref_result',
            'ref_cost', 'repeat_cost', 'core']
    with open(os.path.join(outdir, 'checks.csv'), 'w', newline='') as f:
        w = csv.DictWriter(f, fieldnames=keys, restval='')
        w.writeheader()
        w.writerows(crows)


if __name__ == '__main__':
    main()
