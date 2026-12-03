"""Minimal SMT-LIB2 reader/printer and a Z3 pipe session for Spike 2.

Only what the spike needs: read a Verus `--log smt` file into top-level
commands (keeping the `;; Section name` comment that precedes each), print
s-expressions back, and drive `z3 -smt2 -in` command by command, reading the
`rlimit-count` statistic around each check.
"""
import re
import subprocess


# ---------------------------------------------------------------- parsing

def tokenize(text):
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in ' \t\r\n':
            i += 1
        elif c == ';':
            j = text.find('\n', i)
            j = n if j < 0 else j
            yield ('comment', text[i:j])
            i = j
        elif c == '(' or c == ')':
            yield (c, c)
            i += 1
        elif c == '"':
            j = i + 1
            while True:
                j = text.find('"', j)
                if j + 1 < n and text[j + 1] == '"':
                    j += 2
                    continue
                break
            yield ('atom', text[i:j + 1])
            i = j + 1
        elif c == '|':
            j = text.find('|', i + 1)
            yield ('atom', text[i:j + 1])
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in ' \t\r\n();"|':
                j += 1
            yield ('atom', text[i:j])
            i = j


def parse_commands(text, named=False):
    """Return a list of (section, sexpr) for each top-level command.

    `section` is the most recent comment of the form ';; <Word-Word> <name>'
    (e.g. ';; Function-Specs basic::add1'), which Verus writes before each
    group of declarations. With named=True, return (section, fsection,
    sexpr), where fsection is the most recent such comment that names a
    function (contains '::'); a spun-off bit-vector file writes its
    ';; Function-Def f' comment before ';; AIR prelude'.
    """
    out = []
    stack = []
    section = ''
    fsection = ''
    for kind, tok in tokenize(text):
        if kind == 'comment':
            if not stack:
                m = re.match(r';; ([A-Z][A-Za-z-]+( [^ ].*)?)$', tok)
                if m:
                    section = m.group(1)
                    if '::' in section:
                        fsection = section
            continue
        if kind == '(':
            stack.append([])
        elif kind == ')':
            e = stack.pop()
            if stack:
                stack[-1].append(e)
            else:
                out.append((section, fsection, e) if named else (section, e))
        else:
            if stack:
                stack[-1].append(tok)
            else:
                out.append((section, fsection, tok) if named else (section, tok))
    assert not stack, 'unbalanced input'
    return out


def show(e):
    if isinstance(e, str):
        return e
    return '(' + ' '.join(show(x) for x in e) + ')'


def head(e):
    return e[0] if isinstance(e, list) and e else None


# ---------------------------------------------------------------- z3 session

SENTINEL = '@@spike2@@'
RE_RLIMIT = re.compile(r':rlimit-count\s+(\d+)')


class Z3:
    """A `z3 -smt2 -in` process (the way Verus starts it).

    `send(cmds)` writes commands and returns Z3's output lines up to a
    sentinel echo, so every batch is synchronous.
    """

    def __init__(self, exe, extra_args=()):
        self.p = subprocess.Popen([exe, '-smt2', '-in', *extra_args], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, bufsize=1)
        self.errors = []

    def send(self, cmds):
        if isinstance(cmds, str):
            cmds = [cmds]
        data = '\n'.join(cmds) + '\n(echo "' + SENTINEL + '")\n'
        self.p.stdin.write(data)
        self.p.stdin.flush()
        lines = []
        while True:
            line = self.p.stdout.readline()
            if line == '':
                raise RuntimeError('z3 exited; last lines: %r' % lines[-5:])
            line = line.rstrip('\n')
            if line == SENTINEL:
                break
            if line.startswith('(error'):
                self.errors.append(line)
            lines.append(line)
        return lines

    def rlimit_count(self):
        out = '\n'.join(self.send('(get-info :all-statistics)'))
        m = RE_RLIMIT.search(out)
        return int(m.group(1)) if m else 0

    def check(self, cmd, rlimit=0, core=False):
        """Run one check under `(set-option :rlimit rlimit)`.

        Returns dict(result, cost, reason, core, core_cost): `cost` is the
        rlimit-count delta across the check command alone; `reason` is the
        `:reason-unknown` line for unknown; `core_cost` the delta of the
        following (get-unsat-core).
        """
        self.send('(set-option :rlimit %d)' % rlimit)
        c0 = self.rlimit_count()
        out = self.send(cmd)
        c1 = self.rlimit_count()
        res = out[-1].strip() if out else ''
        r = {'result': res, 'cost': c1 - c0, 'reason': None, 'core': None, 'core_cost': 0,
             'out': out}
        if res == 'unknown':
            r['reason'] = ' '.join(self.send('(get-info :reason-unknown)'))
        if core and res == 'unsat':
            core_out = ' '.join(self.send('(get-unsat-core)')).strip()
            r['core'] = core_out.strip('()').split()
            r['core_cost'] = self.rlimit_count() - c1
        self.send('(set-option :rlimit 0)')
        return r

    def close(self):
        try:
            self.p.stdin.write('(exit)\n')
            self.p.stdin.flush()
        except BrokenPipeError:
            pass
        self.p.wait()
