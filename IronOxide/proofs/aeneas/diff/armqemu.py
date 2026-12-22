#!/usr/bin/env python3
"""The second emulator of the Armv7-M differential test: qemu-system-arm
(mps2-an386, a Cortex-M4 with the NVIC), driven over its gdb stub. Run by
hand; see README.md.

  armqemu.py instr --out DIR [--seed N] [--per-form K]
  armqemu.py exc   --out DIR [--seed N] [--count N]

`instr` runs a sample of every instruction form of Sched/Arm.lean one step
in a real handler (SVCall active; a part with the NMI active, a part with
FPCCR.ASPEN clear) and compares with the Lean model, as armdiff.py does with
Unicorn. `exc` takes exceptions (SVCall from Thread mode, then the NMI or
PendSV from the SVCall handler) and returns from the nested handler with
EXC_RETURN 0xFFFFFFF1, and compares with `excEntry` and `excReturnHandler`
of Sched/ArmExc.lean.
"""
import argparse, collections, json, os, random, socket, struct, subprocess, sys, time
import armdiff as D

QEMU = os.path.expanduser("~/.local/bin/qemu-system-arm")
M32 = 0xFFFFFFFF
RAM_BASE, RAM_SIZE = D.RAM_BASE, D.RAM_SIZE
CODE_LO, CODE_HI = 0x100000, 0x1FF000     # where the tested instruction is put
# the stub page (in the image, so a reset restores it)
A_MSR_PSP, A_MSR_BASEPRI, A_MSR_CONTROL, A_MSR_PRIMASK, A_MSR_FAULTMASK = 0x400, 0x404, 0x408, 0x40C, 0x410
A_STR, A_SVC, A_BXLR, A_NOPS = 0x420, 0x424, 0x428, 0x430
V_SVC, V_NMI, V_PENDSV, V_HARD = 0x501, 0x541, 0x581, 0x5C1
REG_XPSR, REG_D0, REG_FPSCR, REG_MSP = 25, 26, 42, 43
# the window round SP that is compared and restored: as wide as armdiff.py's
# (1100 until 2026-12-21; the loads and stores through a register of that
# day are placed up to 0x1000 from SP, with up to 60 bytes written)
WIN = D.WIDE


def image():
    img = bytearray(0x1000)
    struct.pack_into("<II", img, 0, 0x20008000, 0x401)
    for n in range(2, 16):
        struct.pack_into("<I", img, 4 * n, V_HARD)
    struct.pack_into("<I", img, 4 * 2, V_NMI)
    struct.pack_into("<I", img, 4 * 3, V_HARD)
    struct.pack_into("<I", img, 4 * 11, V_SVC)
    struct.pack_into("<I", img, 4 * 14, V_PENDSV)
    for a in range(0x400, 0x1000, 2):
        struct.pack_into("<H", img, a, 0xBF00)            # nop
    struct.pack_into("<HH", img, A_MSR_PSP, 0xF380, 0x8809)        # msr psp, r0
    struct.pack_into("<HH", img, A_MSR_BASEPRI, 0xF381, 0x8811)    # msr basepri, r1
    struct.pack_into("<HH", img, A_MSR_CONTROL, 0xF382, 0x8814)    # msr control, r2
    struct.pack_into("<HH", img, A_MSR_PRIMASK, 0xF383, 0x8810)    # msr primask, r3
    struct.pack_into("<HH", img, A_MSR_FAULTMASK, 0xF384, 0x8813)  # msr faultmask, r4
    struct.pack_into("<H", img, A_STR, 0x6001)                     # str r1, [r0]
    struct.pack_into("<H", img, A_SVC, 0xDF00)                     # svc 0
    struct.pack_into("<H", img, A_BXLR, 0x4770)                    # bx lr
    return bytes(img)


class Gdb:
    def __init__(self, port):
        for _ in range(100):
            try:
                self.s = socket.create_connection(("127.0.0.1", port))
                break
            except OSError:
                time.sleep(0.1)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        # a step the emulator never reports back from (2026-12-21) is taken
        # as the emulator having ended: the caller starts a new one and
        # records the state
        self.s.settimeout(20)
        self.buf = b""
        self.noack = False
        self.cmd("QStartNoAckMode")
        self.noack = True

    def cmd(self, data):
        if isinstance(data, str):
            data = data.encode()
        self.s.sendall(b"$" + data + b"#" + b"%02x" % (sum(data) & 0xFF))
        while True:
            while b"#" not in self.buf or len(self.buf) < self.buf.index(b"#") + 3:
                try:
                    d = self.s.recv(65536)
                except socket.timeout:
                    raise EOFError
                if not d:
                    raise EOFError
                self.buf += d
            i = self.buf.index(b"$")
            j = self.buf.index(b"#", i)
            pkt = self.buf[i + 1:j]
            self.buf = self.buf[j + 3:]
            if not self.noack:
                self.s.sendall(b"+")
            if pkt[:1] == b"O" and pkt != b"OK":
                continue          # console output of a monitor command
            return pkt


class Qemu:
    def __init__(self, workdir, port):
        os.makedirs(workdir, exist_ok=True)
        img = os.path.join(workdir, f"armqemu_{port}.bin")
        with open(img, "wb") as f:
            f.write(image())
        self.p = subprocess.Popen([QEMU, "-M", "mps2-an386", "-cpu", "cortex-m4", "-nographic",
                                   "-monitor", "none", "-serial", "none", "-S",
                                   "-gdb", f"tcp:127.0.0.1:{port}", "-kernel", img])
        self.g = Gdb(port)
        self.ram = bytes(D.hash_byte(a) for a in range(RAM_BASE, RAM_BASE + RAM_SIZE))
        for off in range(0, RAM_SIZE, 1024):
            self.wm(RAM_BASE + off, self.ram[off:off + 1024])
        self.fp = None

    def close(self):
        self.p.kill()
        self.p.wait()

    # --- the stub's packets
    def rr(self, n):
        return struct.unpack("<I", bytes.fromhex(self.g.cmd(f"p{n:x}").decode()))[0]

    def wr(self, n, v):
        assert self.g.cmd(f"P{n:x}=" + struct.pack("<I", v & M32).hex()) == b"OK"

    def wm(self, a, b):
        assert self.g.cmd(f"M{a:x},{len(b):x}:" + bytes(b).hex()) == b"OK", hex(a)

    def rm(self, a, n):
        out = b""
        while n:
            k = min(n, 1024)
            out += bytes.fromhex(self.g.cmd(f"m{a:x},{k:x}").decode())
            a += k
            n -= k
        return out

    def regs(self):
        """r0 to r12, sp, lr, pc, xpsr."""
        return list(struct.unpack("<17I", bytes.fromhex(self.g.cmd("g").decode())))

    def setregs(self, v):
        assert self.g.cmd("G" + struct.pack("<17I", *[x & M32 for x in v]).hex()) == b"OK"

    def sys(self):
        """msp, psp, primask, control, basepri, faultmask."""
        return [self.rr(REG_MSP + k) for k in range(6)]

    def step(self):
        r = self.g.cmd("s")
        assert r[:1] == b"T", r

    def reset(self):
        self.g.cmd("qRcmd," + b"system_reset".hex())
        self.fp = None

    def sstep(self, bits):
        assert self.g.cmd(f"Qqemu.sstep={bits:x}") == b"OK"

    # --- through the stubs (privileged code)
    def at(self, pc, **r):
        v = [0] * 13 + [self.rr(13), 0, pc, 1 << 24]
        for k, x in r.items():
            v[int(k[1:])] = x
        self.setregs(v)
        self.step()

    def poke(self, addr, val):
        self.at(A_STR, r0=addr, r1=val)

    def peek(self, addr):
        return struct.unpack("<I", self.rm(addr, 4))[0]

    def msr_all(self, psp, basepri, control, primask, faultmask):
        v = [psp, basepri, control, primask, faultmask] + [0] * 8 + [self.rr(13), 0, A_MSR_PSP, 1 << 24]
        self.setregs(v)
        for _ in range(5):
            self.step()

    def set_fp(self, s):
        for k in range(16):
            d = struct.pack("<II", s[2 * k], s[2 * k + 1]).hex()
            assert self.g.cmd(f"P{REG_D0 + k:x}=" + d) == b"OK"
        self.fp = list(s)

    def get_fp(self):
        s = []
        for k in range(16):
            s += list(struct.unpack("<II", bytes.fromhex(self.g.cmd(f"p{REG_D0 + k:x}").decode())))
        self.fp = s
        return s

    def window(self, lo, hi):
        """The bytes of [lo, hi) that differ from the initial content; the
        initial content is written back."""
        out = {}
        if lo < RAM_BASE or hi > RAM_BASE + RAM_SIZE:
            return out
        cur = self.rm(lo, hi - lo)
        ref = self.ram[lo - RAM_BASE:hi - RAM_BASE]
        if cur != ref:
            for k in range(hi - lo):
                if cur[k] != ref[k]:
                    out[lo + k] = cur[k]
            ks = sorted(out)
            self.wm(ks[0], self.ram[ks[0] - RAM_BASE:ks[-1] + 1 - RAM_BASE])
        return out

    def ram_clean(self):
        return self.rm(RAM_BASE, RAM_SIZE) == self.ram


def xpsr_of(nzcv, it, ipsr=0, q=0, bit9=0):
    return (nzcv << 28) | (q << 27) | (1 << 24) | ((it & 3) << 25) | ((it >> 2) << 10) | (bit9 << 9) | ipsr


def it_of(x):
    return ((x >> 25) & 3) | (((x >> 10) & 0x3F) << 2)


def ram_sp(rnd):
    return RAM_BASE + 0x4000 + 4 * rnd.randrange((RAM_SIZE - 0x8000) // 4)


def lean_line(kind, tid, h1, h2, st, extra, overrides, wins):
    f = [kind, tid, 0, h1, h2, st["pc"], st["sp"], st["lr"], st["psp"], st["nzcv"], st["it"],
         st["primask"], st["faultmask"], st["control"], st["ipsr"], st["hfnmi"], st["lspact"],
         st["aspen"]] + st["r"] + st["s"] + extra + [len(overrides)]
    for a, v in overrides:
        f += [a, v]
    f += [len(wins)]
    for lo, hi in wins:
        f += [lo, hi - lo]
    return " ".join(map(str, f))


def parse_model(line):
    head, _, tail = line.partition("|")
    tk = head.split()
    tag, form = tk[1], tk[2]
    m, mdiff = None, {}
    if tag == "S":
        n = list(map(int, tk[3:]))
        m = {"r": n[0:13], "sp": n[13], "lr": n[14], "pc": n[15], "psp": n[16], "nzcv": n[17],
             "it": n[18], "primask": n[19], "faultmask": n[20], "control": n[21], "ipsr": n[22],
             "s": n[23:55], "fpscr": n[55]}
        for p in tail.split():
            a, b = p.split(":")
            mdiff[int(a)] = int(b)
    return tag, form, m, mdiff


def post_state(q, read_fp):
    v = q.regs()
    sy = q.sys()
    x = v[16]
    u = {"r": v[0:13], "sp": sy[0], "msp": sy[0], "cur_sp": v[13], "lr": v[14], "pc": v[15],
         "psp": sy[1], "nzcv": x >> 28, "q": (x >> 27) & 1, "t": (x >> 24) & 1, "it": it_of(x),
         "ipsr": x & 0x1FF, "xpsr": x, "primask": sy[2], "control": sy[3], "basepri": sy[4],
         "faultmask": sy[5], "err": None}
    u["s"] = q.get_fp() if read_fp else list(q.fp)
    return u


# ---------------------------------------------------------------- instructions

def establish(q, mode):
    """A handler with its exception active: SVCall taken from Thread mode
    (IPSR 11), and for mode H the NMI taken from that handler (IPSR 2).
    Mode F clears FPCCR.ASPEN."""
    q.reset()
    q.poke(0xE000ED88, 0xF << 20)                 # CPACR: the FPU enabled
    q.poke(0xE000ED1C, 0x80 << 24)                # SHPR2: SVCall at priority 0x80
    if mode == "F":
        q.poke(0xE000EF34, q.peek(0xE000EF34) & ~(1 << 31))
    q.at(A_SVC)
    assert q.regs()[16] & 0x1FF == 11
    if mode == "H":
        q.poke(0xE000ED04, 1 << 31)               # ICSR.NMIPENDSET
        q.sstep(1)
        v = q.regs()
        v[15] = A_NOPS
        v[16] = 1 << 24
        q.setregs(v)
        q.step()
        q.sstep(7)
        assert q.regs()[16] & 0x1FF == 2, hex(q.regs()[16])
    fpccr = q.peek(0xE000EF34)
    q.get_fp()
    # the frames of these entries lie below the reset value of SP_main
    q.wm(0x20007E00, q.ram[0x7E00:0x8000])
    return {"aspen": fpccr >> 31, "lspact": fpccr & 1, "ipsr": 2 if mode == "H" else 11,
            "hfnmi": 1 if mode == "H" else 0}


def instr_tests(enc, seed, per_form):
    """(mode, form, h1, h2, key): mode N in the SVCall handler, H in the NMI
    handler, F with FPCCR.ASPEN clear."""
    tests = []
    for (form, w), lst in sorted(enc.items()):
        lst = sorted(set(lst))
        rnd = random.Random(f"{seed}:q:{form}:{w}")
        n = per_form
        if form in ("msr", "mrs", "cps", "isb", "dsb", "it"):
            n = 2 * per_form
        for j in range(n):
            h1, h2 = lst[j % len(lst)] if len(lst) <= n else rnd.choice(lst)
            tests.append(("N", form, h1, h2, f"{seed}:q:{h1}:{h2}:{j}"))
        m = per_form if form == "cps" else per_form // 10
        for j in range(m):
            h1, h2 = rnd.choice(lst)
            tests.append(("H", form, h1, h2, f"{seed}:qh:{h1}:{h2}:{j}"))
        if form in D.FP_FORMS:
            for j in range(per_form):
                h1, h2 = rnd.choice(lst)
                tests.append(("F", form, h1, h2, f"{seed}:qf:{h1}:{h2}:{j}"))
    return tests


def avoid_exc_return(form, h1, h2, st):
    """A value of 0xFxxxxxxx loaded into the PC in Handler mode is an
    exception return, which the emulator performs: not this comparison's
    (see `exc`), so the state is moved off it."""
    if form == "bx":
        rm = (h1 >> 3) & 15
        if rm == 14:
            st["lr"] &= 0x7FFFFFFF
        elif rm < 13:
            st["r"][rm] &= 0x7FFFFFFF
    elif form in ("poppc", "ldrpc"):
        n = 0 if form == "ldrpc" else bin(h1 & 0xFF if h1 < 0xE800 else h2 & 0x1FFF).count("1")
        while True:
            a = st["sp"] + 4 * n
            if D.hash_byte(a + 3) < 0xF0:
                break
            st["sp"] += 4


def cmd_instr(a):
    enc = D.load_encodings(a.out)
    if a.only:
        enc = {k: v for k, v in enc.items() if k[0] in set(a.only.split(","))}
    tests = instr_tests(enc, a.seed, a.per_form)
    q = Qemu(a.out, a.port)
    inp = os.path.join(a.out, "qemu_instr.in")
    exp = []
    lost = collections.Counter()
    aborted = []
    t0 = time.time()
    try:
        with open(inp, "w") as f:
            for mode in "NHF":
                env = establish(q, mode)
                for (md, form, h1, h2, key) in tests:
                    if md != mode:
                        continue
                    try:
                        rnd = random.Random(key)
                        st = D.gen_state(rnd, form, h1, h2, "N")
                        st["pc"] = CODE_LO + 2 * rnd.randrange((CODE_HI - CODE_LO) // 2)
                        st["ipsr"], st["hfnmi"] = env["ipsr"], env["hfnmi"]
                        st["aspen"], st["lspact"] = env["aspen"], env["lspact"]
                        avoid_exc_return(form, h1, h2, st)
                        fpform = form in D.FP_FORMS
                        if fpform or q.fp is None:
                            q.set_fp(st["s"])
                        q.msr_all(st["psp"], st["basepri"], st["control"], st["primask"], st["faultmask"])
                        q.wm(st["pc"], struct.pack("<HH", h1, h2))
                        for ca, cb in D.code_reads(form, h1, h2, st):
                            q.wm(ca, cb)
                        q.setregs(st["r"] + [st["sp"], st["lr"], st["pc"],
                                             xpsr_of(st["nzcv"], st["it"], 0, st["q"])])
                        # the state as the emulator holds it is the model's input
                        sy = q.sys()
                        st["sp"], st["psp"], st["primask"], st["control"], st["basepri"], st["faultmask"] = sy
                        st["s"] = list(q.fp)
                        if form in ("vmovd", "vmsr"):
                            # FPSCR as drawn, where the stub takes the write
                            q.g.cmd(f"P{REG_FPSCR:x}=" + struct.pack("<I", st["fpscr"]).hex())
                        st["fpscr"] = q.rr(REG_FPSCR)
                        q.step()
                        u = post_state(q, fpform or len(exp) % 20 == 0)
                        u["fpscr"] = q.rr(REG_FPSCR)
                        sp = st["sp"]
                        wins, udiff = [], {}
                        if RAM_BASE + WIN <= sp <= RAM_BASE + RAM_SIZE - WIN:
                            wins = [(sp - WIN, sp + WIN)]
                            udiff = q.window(sp - WIN, sp + WIN)
                        else:
                            lo = (sp - 64) & M32
                            if lo + 128 <= M32:
                                wins = [(lo, lo + 128)]
                        u["writes"] = sorted(udiff)
                        f.write(D.line_of(len(exp), 0, h1, h2, st, wins) + "\n")
                        exp.append((mode, form, h1, h2, st, u, udiff))
                        if u["ipsr"] != env["ipsr"]:
                            # an exception return or a fault: the handler is gone
                            lost[(mode, form)] += 1
                            env = establish(q, mode)
                        if len(exp) % 2000 == 0:
                            print(f"{len(exp)} {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
                    except EOFError:
                        # the emulator ended itself (a fault it cannot escalate:
                        # "Lockup"): a new one, and the test is recorded
                        aborted.append({"mode": mode, "form": form, "h1": h1, "h2": h2, "st": st})
                        q.close()
                        q = Qemu(a.out, a.port)
                        env = establish(q, mode)
            clean = q.ram_clean()
    finally:
        q.close()
    res = os.path.join(a.out, "qemu_instr.out")
    D.lean([], inp, res)
    lines = open(res).read().splitlines()
    assert len(lines) == len(exp)
    stats = collections.Counter()
    dis = []
    for line, (mode, form, h1, h2, st, u, udiff) in zip(lines, exp):
        tag, mform, m, mdiff = parse_model(line)
        assert mform == form
        w = 32 if h1 >= 0xE800 else 16
        cat = "T" if D.it_unpredictable(form, st["it"]) else mode
        key = (form, w, cat)
        stats[key + ("n",)] += 1
        if tag == "X":
            stats[key + ("model-none", "emu-ok")] += 1
            dis.append({"kind": "model-none", "form": form, "w": w, "class": cat, "h1": h1,
                        "h2": h2, "st": st, "uc": u})
            continue
        if form in ("bx", "poppc", "ldrpc") and m["pc"] >= 0xF0000000:
            # an exception return, which the emulator performed (or faulted
            # on): the exception model's, not compared here
            stats[key + ("excret",)] += 1
            continue
        d, notes = D.compare(form, st, mode, tag, m, u, mdiff, udiff)
        for nt in notes:
            stats[key + ("note:" + nt,)] += 1
        d = D.judge(form, st, m, u, d, stats, key)
        if d:
            stats[key + ("differ",)] += 1
            stats[key + ("differ:" + ",".join(sorted(set(x.rstrip("0123456789") for x in d))),)] += 1
            dis.append({"kind": "differ", "form": form, "w": w, "class": cat, "h1": h1, "h2": h2,
                        "fields": d, "st": st, "model": m, "uc": u,
                        "mmem": sorted(mdiff.items()), "umem": sorted(udiff.items())})
        else:
            stats[key + ("agree",)] += 1
    with open(os.path.join(a.out, "qemu_instr_disagreements.jsonl"), "w") as f:
        for x in dis:
            f.write(json.dumps(x) + "\n")
    per = {}
    for (form, w), lst in enc.items():
        per[(form, w)] = (len(set(lst)), "sample")
    D.report(stats, per, len(exp), os.path.join(a.out, "qemu_instr_summary.txt"),
             f"armqemu instr: seed {a.seed}, per form {a.per_form}; classes: N in the SVCall "
             f"handler, H in the NMI handler (a HardFault or NMI active), F with FPCCR.ASPEN "
             f"clear, T UNPREDICTABLE in an IT block; RAM outside the windows unchanged: {clean}; "
             f"handler lost (exception return or fault) and set up again: {dict(lost)}; "
             f"emulator ended itself (lockup) on {len(aborted)} states, in qemu_instr_aborted.jsonl")
    with open(os.path.join(a.out, "qemu_instr_aborted.jsonl"), "w") as f:
        for x in aborted:
            f.write(json.dumps(x) + "\n")
    os.remove(inp)
    os.remove(res)


# ---------------------------------------------------------------- exceptions

def rand_regs(rnd):
    return [rnd.choice(D.EDGE) if rnd.random() < 0.2 else rnd.getrandbits(32) for _ in range(13)]


def rand_fp(rnd):
    return [rnd.getrandbits(32) for _ in range(32)]


def cmd_exc(a):
    q = Qemu(a.out, a.port)
    inp = os.path.join(a.out, "qemu_exc.in")
    exp = []
    t0 = time.time()
    notes = collections.Counter()
    try:
        # is CCR.STKALIGN writable in this emulator?
        q.reset()
        q.poke(0xE000ED14, 0)
        stk_writable = (q.peek(0xE000ED14) >> 9) & 1 == 0
        with open(inp, "w") as f:
            def emit(kind, st, extra, overrides, wins, u, udiff, info):
                f.write(lean_line(kind, len(exp), 0, 0, st, extra, overrides, wins) + "\n")
                exp.append((kind, st, u, udiff, info, extra, overrides))

            for sid in range(a.count):
                rnd = random.Random(f"{a.seed}:exc:{sid}")
                q.reset()
                q.poke(0xE000ED88, 0xF << 20)
                q.poke(0xE000ED1C, 0x80 << 24)            # SVCall at 0x80; PendSV stays at 0
                stk = rnd.randrange(2) if stk_writable else 1
                q.poke(0xE000ED14, stk << 9)
                stk = (q.peek(0xE000ED14) >> 9) & 1
                # eager stacking of the FP context, as the model has it
                aspen = rnd.randrange(2)
                q.poke(0xE000EF34, aspen << 31)
                fpccr = q.peek(0xE000EF34)
                assert fpccr >> 30 == aspen << 1, hex(fpccr)

                # ---- 1: SVCall from Thread mode
                while True:
                    msp0, psp0 = ram_sp(rnd), ram_sp(rnd)
                    if abs(msp0 - psp0) > 0x800:
                        break
                control = rnd.randrange(8)
                it = rnd.choice([0, 0, 0, 0xE8, 0xE4])
                nzcv = rnd.randrange(16)
                r, s, lr = rand_regs(rnd), rand_fp(rnd), rnd.getrandbits(32)
                basepri = rnd.choice([0, 0, 0xC0, 0xE0])      # not one that masks SVCall (0x80)
                q.wr(13, msp0)
                q.at(A_MSR_PSP, r0=psp0)
                q.at(A_MSR_BASEPRI, r1=basepri)
                q.at(A_MSR_CONTROL, r2=control)
                q.set_fp(s)
                q.wr(REG_FPSCR, rnd.choice([0, 0x10000000, 0x03C00000, 0xF0000000]))
                fpscr = q.rr(REG_FPSCR)
                cur = psp0 if control & 2 else msp0
                q.setregs(r + [cur, lr, A_SVC, xpsr_of(nzcv, it)])
                sy = q.sys()
                st = {"r": r, "s": list(q.fp), "sp": sy[0], "psp": sy[1], "primask": sy[2],
                      "control": sy[3], "basepri": sy[4], "faultmask": sy[5], "lr": lr,
                      "pc": A_SVC, "nzcv": nzcv, "it": it, "ipsr": 0, "hfnmi": 0, "lspact": 0,
                      "aspen": aspen, "q": 0}
                q.step()
                u = post_state(q, True)
                u["fpscr_post"] = q.rr(REG_FPSCR)
                u["fpccr_post"] = q.peek(0xE000EF34)
                wins = D.merge([(msp0 - 200, msp0 + 24), (psp0 - 200, psp0 + 24)])
                udiff = {}
                for lo, hi in wins:
                    udiff.update(q.window(lo, hi))
                itn = (it & 0xE0) | ((it << 1) & 0x1F) if it & 7 else 0
                extra = [1, stk, A_SVC + 2, xpsr_of(nzcv, itn), V_SVC, 11, 0, fpscr]
                emit(1, st, extra, [], wins, u, udiff,
                     {"case": "entry", "from": "thread", "num": 11, "spsel": (control >> 1) & 1,
                      "fpca": (control >> 2) & 1, "stkalign": stk, "sp8": cur % 8, "pre_fpscr": fpscr})
                if u["ipsr"] != 11:
                    notes["scenario abandoned: SVCall not entered"] += 1
                    continue

                # ---- 2: the NMI or PendSV from the SVCall handler
                nmi = rnd.random() < 0.4
                msp1, psp1 = ram_sp(rnd), ram_sp(rnd)
                control = (u["control"] & 1) | (rnd.randrange(2) << 2)
                primask = rnd.randrange(2) if nmi else 0
                faultmask = rnd.randrange(2) if nmi else 0
                it = 0 if rnd.random() < 0.5 else (rnd.randrange(15) << 4) | rnd.randrange(1, 16)
                nzcv = rnd.randrange(16)
                r, s, lr = rand_regs(rnd), rand_fp(rnd), rnd.getrandbits(32)
                q.wr(13, msp1)
                q.poke(0xE000ED04, (1 << 31) if nmi else (1 << 28))
                q.msr_all(psp1, 0, control, primask, faultmask)
                q.set_fp(s)
                fpscr = q.rr(REG_FPSCR)
                q.setregs(r + [msp1, lr, A_NOPS, xpsr_of(nzcv, it)])
                sy = q.sys()
                st = {"r": r, "s": list(q.fp), "sp": sy[0], "psp": sy[1], "primask": sy[2],
                      "control": sy[3], "basepri": sy[4], "faultmask": sy[5], "lr": lr,
                      "pc": A_NOPS, "nzcv": nzcv, "it": it, "ipsr": 11, "hfnmi": 0, "lspact": 0,
                      "aspen": aspen, "q": 0}
                q.sstep(1)
                q.step()
                q.sstep(7)
                u = post_state(q, True)
                u["fpscr_post"] = q.rr(REG_FPSCR)
                wins = [(msp1 - 200, msp1 + 24)]
                udiff = q.window(*wins[0])
                num = 2 if nmi else 14
                extra = [0, stk, A_NOPS, xpsr_of(nzcv, it, 11), V_NMI if nmi else V_PENDSV, num,
                         1 if nmi else 0, fpscr]
                emit(1, st, extra, [], wins, u, udiff,
                     {"case": "entry", "from": "handler", "num": num, "spsel": 0,
                      "fpca": (st["control"] >> 2) & 1, "stkalign": stk, "sp8": msp1 % 8,
                      "pre_fpscr": fpscr})
                if u["ipsr"] != num:
                    notes[f"scenario abandoned: exception {num} not entered"] += 1
                    continue

                # ---- 3: the return to the SVCall handler, EXC_RETURN 0xFFFFFFF1
                msp2 = ram_sp(rnd)
                control = (u["control"] & 1) | (rnd.randrange(2) << 2)
                q.msr_all(u["psp"], 0, control, rnd.randrange(2), rnd.randrange(2))
                r, lr = rand_regs(rnd), 0xFFFFFFF1
                it_f = 0 if rnd.random() < 0.5 else (rnd.randrange(15) << 4) | rnd.randrange(1, 16)
                # bit 9 as the entry would have set it for this address, or not
                natural = rnd.random() < 0.7
                bit9 = (1 if (stk and msp2 % 8 == 0 and rnd.random() < 0.5) else 0) if natural \
                    else rnd.randrange(2)
                if natural and bit9 == 0 and stk and msp2 % 8 == 4:
                    msp2 -= 4
                frame = rand_regs(rnd)[:5] + [rnd.getrandbits(32),
                                              CODE_LO + rnd.randrange(CODE_HI - CODE_LO),
                                              xpsr_of(rnd.randrange(16), it_f, 11, 0, bit9)]
                overrides = [(msp2 + 4 * k, frame[k]) for k in range(8)]
                q.wm(msp2, struct.pack("<8I", *frame))
                nz = rnd.randrange(16)
                q.setregs(r + [msp2, lr, A_BXLR, xpsr_of(nz, 0)])
                sy = q.sys()
                st = {"r": r, "s": list(q.fp), "sp": sy[0], "psp": sy[1], "primask": sy[2],
                      "control": sy[3], "basepri": sy[4], "faultmask": sy[5], "lr": lr,
                      "pc": 0xFFFFFFF1, "nzcv": nz, "it": 0, "ipsr": num, "hfnmi": 1 if nmi else 0,
                      "lspact": 0, "aspen": aspen, "q": 0}
                q.step()
                u = post_state(q, True)
                wins = [(msp2 - 64, msp2 + 64)]
                cur = q.rm(msp2 - 64, 128)
                ref = bytearray(q.ram[msp2 - 64 - RAM_BASE:msp2 + 64 - RAM_BASE])
                ref[64:96] = struct.pack("<8I", *frame)
                udiff = {msp2 - 64 + k: cur[k] for k in range(128) if cur[k] != ref[k]}
                q.wm(msp2 - 64, q.ram[msp2 - 64 - RAM_BASE:msp2 + 64 - RAM_BASE])
                emit(2, st, [0, stk, 0, 0, 0, 0, 0, 0], overrides, wins, u, udiff,
                     {"case": "return", "from": "handler", "num": num, "stkalign": stk,
                      "sp8": msp2 % 8, "bit9": bit9, "natural": natural,
                      "fpca": (st["control"] >> 2) & 1, "faultmask": st["faultmask"]})
                if (sid + 1) % 200 == 0:
                    print(f"{sid + 1} {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
            clean = q.ram_clean()
    finally:
        q.close()
    res = os.path.join(a.out, "qemu_exc.out")
    D.lean([], inp, res)
    lines = open(res).read().splitlines()
    assert len(lines) == len(exp)
    stats = collections.Counter()
    dis = []
    for line, (kind, st, u, udiff, info, extra, overrides) in zip(lines, exp):
        tag, _, m, mdiff = parse_model(line)
        if info["case"] == "entry":
            key = ("entry", f"from={info['from']}", f"num={info['num']}", f"spsel={info['spsel']}",
                   f"fpca={info['fpca']}", f"stkalign={info['stkalign']}", f"sp%8={info['sp8']}")
        else:
            key = ("return", f"from-num={info['num']}", f"stkalign={info['stkalign']}",
                   f"sp%8={info['sp8']}", f"bit9={info['bit9']}",
                   "frame-as-an-entry-leaves-it" if info["natural"] else "frame-arbitrary",
                   f"faultmask={info['faultmask']}")
        stats[key + ("n",)] += 1
        if tag != "S":
            stats[key + ("model-none",)] += 1
            dis.append({"kind": "model-none", "info": info, "st": st, "uc": u})
            continue
        d = []
        unknown = [0, 1, 2, 3, 12] if kind == 1 else []
        for k in range(13):
            if k not in unknown and m["r"][k] != u["r"][k]:
                d.append(f"r{k}")
        for k in range(32):
            # S0 to S15 and FPSCR are UNKNOWN after an entry that stacked them
            if kind == 1 and info["fpca"] and k < 16:
                continue
            if m["s"][k] != u["s"][k]:
                d.append(f"s{k}")
        fields = ["sp", "lr", "pc", "psp", "it", "primask", "faultmask", "control", "ipsr"]
        if kind == 2:
            fields.append("nzcv")
        for fld in fields:
            if m[fld] != u[fld]:
                d.append(fld)
        if mdiff != udiff:
            d.append("mem")
        if u["basepri"] != st["basepri"]:
            d.append("emu-basepri")
        if kind == 1:
            # what the model leaves UNKNOWN: did the emulator keep it?
            if all(u["r"][k] == st["r"][k] for k in unknown) and u["nzcv"] == st["nzcv"]:
                stats[key + ("note: R0-R3, R12 and the flags kept by the emulator",)] += 1
            if info["fpca"]:
                if u["s"][:16] == st["s"][:16]:
                    stats[key + ("note: S0-S15 kept by the emulator",)] += 1
                else:
                    stats[key + ("note: S0-S15 changed by the emulator",)] += 1
        if d:
            stats[key + ("differ",)] += 1
            stats[key + ("differ:" + ",".join(sorted(set(x.rstrip("0123456789") for x in d))),)] += 1
            dis.append({"kind": "differ", "info": info, "fields": d, "st": st, "extra": extra,
                        "overrides": overrides, "model": m, "uc": u,
                        "mmem": sorted(mdiff.items()), "umem": sorted(udiff.items())})
        else:
            stats[key + ("agree",)] += 1
    with open(os.path.join(a.out, "qemu_exc_disagreements.jsonl"), "w") as f:
        for x in dis:
            f.write(json.dumps(x) + "\n")
    with open(os.path.join(a.out, "qemu_exc_summary.txt"), "w") as f:
        f.write(f"armqemu exc: seed {a.seed}, scenarios {a.count}; CCR.STKALIGN writable in the "
                f"emulator: {stk_writable}; RAM outside the windows unchanged: {clean}; "
                f"{dict(notes)}\n\n")
        keys = sorted({k[:-1] for k in stats})
        for case in ("entry", "return"):
            n = sum(v for k, v in stats.items() if k[0] == case and k[-1] == "n")
            ag = sum(v for k, v in stats.items() if k[0] == case and k[-1] == "agree")
            df = sum(v for k, v in stats.items() if k[0] == case and k[-1] == "differ")
            mn = sum(v for k, v in stats.items() if k[0] == case and k[-1] == "model-none")
            f.write(f"{case}: compared={n} agree={ag} differ={df} model-none={mn}\n")
        f.write("\n")
        for key in keys:
            rest = {k[-1]: v for k, v in stats.items() if k[:-1] == key}
            f.write(" ".join(key) + ": " + "; ".join(f"{k}={v}" for k, v in sorted(rest.items())) + "\n")
    print(open(os.path.join(a.out, "qemu_exc_summary.txt")).read())
    os.remove(inp)
    os.remove(res)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["instr", "exc"])
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=20261129)
    ap.add_argument("--per-form", type=int, default=400)
    ap.add_argument("--count", type=int, default=2000)
    ap.add_argument("--port", type=int, default=23950)
    ap.add_argument("--only", default="")
    a = ap.parse_args()
    {"instr": cmd_instr, "exc": cmd_exc}[a.cmd](a)


if __name__ == "__main__":
    main()
