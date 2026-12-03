"""Print, for each Verus log directory given, every check-sat with the
section (function) it belongs to, the `(set-option :rlimit N)` that Verus
sent before it, and the cost Verus observed (from the transcript).

Usage: limits_in_log.py <logs/verus> -- lists the `limits*` runs in detail
and, for every other run, the distinct limits and the number of check-sats
per function.
"""
import collections
import glob
import os
import sys

from smt import parse_commands
from replay import split_log
from transcript import transcript_checks


def queries(logdir):
    out = []
    for path in sorted(glob.glob(os.path.join(logdir, '*.smt2'))):
        items = split_log(parse_commands(open(path).read(), named=True))
        qs = [it[1] for it in items if it[0] == 'q']
        tr_path = path[:-5] + '.smt_transcript'
        tr = transcript_checks(tr_path) if os.path.exists(tr_path) else [None] * len(qs)
        for q, t in zip(qs, tr):
            out.append((os.path.basename(path), q, t))
    return out


def main():
    root = sys.argv[1]
    for d in sorted(glob.glob(os.path.join(root, 'limits*'))):
        if not os.path.isdir(d):
            continue
        args = open(d + '.args').read().strip() if os.path.exists(d + '.args') else ''
        print('## %s  (verus %s)' % (os.path.basename(d), args))
        for name, q, t in queries(d):
            print('  %-34s %-28s :rlimit %-10s cost %-6s %s' % (
                name, q.function, q.rlimit, t['cost'] if t else '?', t['result'] if t else ''))
    print('## other runs: distinct limits and check-sats per function')
    for d in sorted(glob.glob(os.path.join(root, '*'))):
        if not os.path.isdir(d) or os.path.basename(d).startswith('limits'):
            continue
        qs = queries(d)
        limits = collections.Counter(q.rlimit for _, q, _ in qs)
        per_fun = collections.Counter(q.function for _, q, _ in qs)
        multi = sum(1 for v in per_fun.values() if v > 1)
        print('  %-14s queries=%-3d limits=%s functions=%d with>1 query=%d (max %d)' % (
            os.path.basename(d), len(qs), dict(limits), len(per_fun), multi,
            max(per_fun.values())))


if __name__ == '__main__':
    main()
