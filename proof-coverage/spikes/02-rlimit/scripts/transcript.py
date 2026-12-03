"""Read the per-query rlimit deltas Verus itself observed from a
`--log smt-transcript` file: for each (check-sat), the rlimit-count reported
just before it (Verus's count 2) and just after it (count 3), and the
result Z3 gave Verus."""
import re

RE_BLOCK = re.compile(r';;;>>> (QUERY|RESPONSE)\n(.*?)\n;;;<<<', re.S)
RE_RL = re.compile(r':rlimit-count\s+(\d+)')


def transcript_checks(path):
    text = open(path).read()
    last_count = 0
    out = []
    pending = None
    want_after = None
    for kind, body in RE_BLOCK.findall(text):
        if kind == 'QUERY':
            lines = [l.strip() for l in body.splitlines()]
            if '(check-sat)' in lines:
                limit = None
                for l in lines:
                    m = re.match(r'\(set-option :rlimit (\d+)\)', l)
                    if m:
                        limit = int(m.group(1))
                pending = {'before': last_count, 'limit': limit}
            continue
        # RESPONSE
        m = RE_RL.search(body)
        if pending is not None and 'before' in pending and 'result' not in pending:
            pending['result'] = body.strip().splitlines()[0]
            continue
        if m:
            last_count = int(m.group(1))
            if pending is not None and 'result' in pending:
                pending['after'] = last_count
                pending['cost'] = pending['after'] - pending['before']
                out.append(pending)
                pending = None
    return out
