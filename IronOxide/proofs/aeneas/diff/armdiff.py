#!/usr/bin/env python3
"""Differential test of the Armv7-M semantics of proofs/aeneas/lean/Sched/Arm.lean
against Unicorn (Cortex-M4). Run by hand; see README.md.

  armdiff.py enum     --out DIR            what the model's decoders accept
  armdiff.py run      --out DIR [--seed N] [--scale F] [--jobs J]
  armdiff.py selftest --out DIR [--seed N]  the mutants of ArmDiff.lean

Every instruction form of the model is run one step from random states, in
the Lean model (ArmDiff.lean, through `lake env lean --run`) and in Unicorn,
and the resulting states are compared.
"""
import argparse, collections, json, os, random, struct, subprocess, sys, time
from multiprocessing import Pool

HERE = os.path.dirname(os.path.abspath(__file__))
LEAN_DIR = os.path.join(os.path.dirname(HERE), "lean")
DRIVER = os.path.join(HERE, "ArmDiff.lean")
ENV = dict(os.environ)
ENV["PATH"] = os.path.expanduser("~/.elan/bin") + ":" + ENV.get("PATH", "")

CODE_BASE, CODE_SIZE = 0x08000000, 0x100000
RAM_BASE, RAM_SIZE = 0x20000000, 0x20000
M32 = 0xFFFFFFFF
WIDE = 0x1400   # the window round SP searched for an instruction's writes

FORMS = ["cps", "push", "pop", "tst", "it", "vpush", "vpop", "mrs", "msr", "movr", "movi",
         "subsp", "addsp", "addrsp", "strsp", "ldrsp", "cmpi", "dsb", "isb", "b", "bcond",
         "cbz", "bl", "bx", "subspS", "addspS", "strpre", "ldrpost", "strdpre", "poppc", "ldrpc",
         "vmovd", "vmsr",
         # the ordinary operations of 2026-12-21 (`Arm.Op`)
         "movw", "movt", "ld", "st", "ext", "addr", "alu", "ld2", "st2",
         # the third batch of 2026-12-21
         "ldx", "stx", "lds", "ldw", "stw", "shr", "extr", "bfx", "bfi", "mla", "div", "mull",
         "adr", "ldm", "stm",
         # the fourth batch of 2026-12-21
         "clz", "ub16", "mlal", "pkh", "hint", "ldl", "tb",
         # 2026-12-22: the single-precision data moves (`Arm.FpMove`)
         "vldr", "vstr", "vmovi"]
# the forms of 2026-12-21: more encodings than a run can take, so a fixed
# sample of each (as for `bl` and `b.w`)
OP_FORMS = {"movw", "movt", "ld", "st", "ext", "addr", "alu", "ld2", "st2",
            "ldx", "stx", "lds", "ldw", "stw", "shr", "extr", "bfx", "bfi", "mla", "div", "mull",
            "adr", "ldm", "stm", "clz", "ub16", "mlal", "pkh", "hint", "ldl", "tb",
            "vldr", "vstr", "vmovi",
            # the 32-bit conditional branch (the third batch of 2026-12-21)
            "bcond"}
# first halfwords of the families too large to enumerate (the data-processing
# forms, the two-register and the negative-offset loads and stores): random
# pairs under them are decoded instead
OP_RANGES = [(0xF000, 0xF800), (0xEA00, 0xEC00), (0xE940, 0xE960), (0xE9C0, 0xE9E0),
             (0xF800, 0xF880),
             # the third batch of 2026-12-21: the signed loads, the forms with
             # a register index or writeback, shifts by a register, extensions,
             # multiply and divide, and ldm/stm on a base register
             (0xF900, 0xF940), (0xF980, 0xF9C0), (0xFA00, 0xFC00), (0xE880, 0xE8C0),
             # 2026-12-22: `vldr`, `vstr` (offset subtracted, added) and
             # `vmov` of a constant, single precision
             (0xED00, 0xED20), (0xED80, 0xEDA0), (0xEEB0, 0xEEC0), (0xEEF0, 0xEF00)]
OP_PAIRS = 300000
OP_SAMPLE = 30000
# loads and stores through a register: the address is put inside the window
# round SP, where memory is mapped and compared
MEM_OPS = {"ld", "st", "ld2", "st2", "ldx", "stx", "lds", "ldw", "stw", "ldm", "stm",
           "vldr", "vstr"}
# of those, the ones that fault at an address that is not a multiple of 4
# (the model has no result there; neither emulator raises the fault's
# effect on the state compared here): nine states in ten are given one
ALIGNED_OPS = {"ld2", "st2", "ldm", "stm", "vldr", "vstr"}
# forms that touch no data memory: the stack pointer may be anywhere
NO_MEM = {"cps", "tst", "it", "mrs", "msr", "movr", "movi", "subsp", "addsp", "addrsp", "cmpi",
          "dsb", "isb", "b", "bcond", "cbz", "bl", "bx", "subspS", "addspS", "vmovd", "vmsr",
          "movw", "movt", "ext", "addr", "alu",
          "shr", "extr", "bfx", "bfi", "mla", "div", "mull", "adr",
          "clz", "ub16", "mlal", "pkh", "hint", "ldl", "tb", "vmovi"}
# the floating-point forms (added 2026-12-10: `vmov` to a doubleword register, `vmsr`)
FP_FORMS = {"vpush", "vpop", "vmovd", "vmsr", "vldr", "vstr", "vmovi"}
FPSCR_BITS = 0xF7C0009F   # the bits of FPSCR a Cortex-M4 implements
# forms that compute SP from an immediate that need not be a multiple of 4
SP_WRITERS = {"subsp", "addsp", "subspS", "addspS", "strpre", "ldrpost", "ldrpc"}
EDGE = [0, 1, 2, 3, 4, 8, 0x7F, 0x80, 0xFF, 0x100, 0x7FFFFFFF, 0x80000000, 0x80000001,
        0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFF00, 0x7FFFFFFE, 0xFFFFFFF1, 0xFFFFFFF9, 0xFFFFFFFD,
        0xFFFFFFE1, 0x08000101, 0x08000100]
SP_WILD = [0, 4, 8, 0x100, 0x7FFFFFFC, 0x80000000, 0x80000004, 0xFFFFFFFC, 0xFFFFFF00,
           0x7FFFFFF8, 0xFFC, 0x1000]


def hash_byte(a):
    x = ((a ^ 0x5BD1E995) * 0x9E3779B1) & M32
    x ^= x >> 15
    x = (x * 0x85EBCA6B) & M32
    return x >> 24


def lean(args, inp_path, out_path):
    with open(inp_path, "rb") as fi, open(out_path, "wb") as fo:
        subprocess.run(["lake", "env", "lean", "--run", DRIVER] + args, cwd=LEAN_DIR, env=ENV,
                       stdin=fi, stdout=fo, check=True)


# ---------------------------------------------------------------- enumeration

FAMILY_H1 = ([0xE92D, 0xE8BD, 0xF3EF, 0xF3BF, 0xF8DD, 0xF84D, 0xF85D, 0xE96D,
              0xED2D, 0xED6D, 0xECBD, 0xECFD, 0xEEE1,
              0xF1AD, 0xF5AD, 0xF2AD, 0xF6AD, 0xF10D, 0xF50D, 0xF20D, 0xF60D, 0xF11D, 0xF51D]
             + list(range(0xF380, 0xF390)) + list(range(0xF010, 0xF020))
             + list(range(0xF410, 0xF420)) + list(range(0xF1B0, 0xF1C0))
             + list(range(0xF5B0, 0xF5C0)) + list(range(0xEC40, 0xEC50))
             # 2026-12-21: movw, movt; ldr, ldrb, ldrh, str, strb, strh with imm12
             + list(range(0xF240, 0xF250)) + list(range(0xF640, 0xF650))
             + list(range(0xF2C0, 0xF2D0)) + list(range(0xF6C0, 0xF6D0))
             + list(range(0xF880, 0xF8E0))
             # the fourth batch of 2026-12-21: the table branch on the PC
             + [0xE8DF]
             # `clz` and `uxtb16`: too sparse for the random pairs
             + list(range(0xFAB0, 0xFAC0)) + [0xFA3F])


def cmd_enum(a):
    os.makedirs(a.out, exist_ok=True)
    e16 = os.path.join(a.out, "enum16.txt")
    open(os.path.join(a.out, "empty"), "w").close()
    lean(["enum16"], os.path.join(a.out, "empty"), e16)
    # 32-bit: every h2 of the first halfwords of the decoder's families
    blk = os.path.join(a.out, "enum32.in")
    with open(blk, "w") as f:
        for h1 in sorted(set(FAMILY_H1)):
            for lo in range(0, 65536, 4096):
                f.write(f"{h1} {lo}\n")
    lean(["enum32"], blk, os.path.join(a.out, "enum32.txt"))
    # the large families of 2026-12-21: random pairs, decoded, added to the list
    rndo = random.Random(f"{a.seed}:op-pairs")
    opin = os.path.join(a.out, "op32.in")
    with open(opin, "w") as f:
        for lo, hi in OP_RANGES:
            for _ in range(OP_PAIRS):
                f.write(f"{rndo.randrange(lo, hi)} {rndo.randrange(65536)}\n")
    lean(["pairs32"], opin, os.path.join(a.out, "op32.txt"))
    with open(os.path.join(a.out, "enum32.txt"), "a") as fo:
        for line in open(os.path.join(a.out, "op32.txt")):
            if line.split()[2] in OP_FORMS:
                fo.write(line)
    # completeness: random pairs over every first halfword of a 32-bit
    # instruction; what is accepted outside the families must be bl or b
    rnd = random.Random(f"{a.seed}:pairs")
    pr = os.path.join(a.out, "pairs32.in")
    with open(pr, "w") as f:
        for _ in range(a.pairs):
            f.write(f"{rnd.randrange(0xE800, 0x10000)} {rnd.randrange(65536)}\n")
        # and bl / b.w with a spread of offsets
        for _ in range(a.pairs // 4):
            h1 = 0xF000 | rnd.randrange(2048)
            h2 = (0xD000 if rnd.random() < 0.5 else 0x9000) | (rnd.randrange(2) << 13) | \
                 (rnd.randrange(2) << 11) | rnd.randrange(2048)
            f.write(f"{h1} {h2}\n")
    lean(["pairs32"], pr, os.path.join(a.out, "pairs32.txt"))
    fam = set(FAMILY_H1)
    outside = collections.Counter()
    for line in open(os.path.join(a.out, "pairs32.txt")):
        h1, h2, form = line.split()
        if int(h1) not in fam and form not in ("bl", "b") and \
                not any(lo <= int(h1) < hi for lo, hi in OP_RANGES):
            outside[(int(h1), form)] += 1
    cnt = collections.Counter()
    for line in open(e16):
        cnt[("16", line.split()[1])] += 1
    for line in open(os.path.join(a.out, "enum32.txt")):
        cnt[("32", line.split()[2])] += 1
    with open(os.path.join(a.out, "enum_summary.txt"), "w") as f:
        for k in sorted(cnt):
            f.write(f"{k[0]} {k[1]} {cnt[k]}\n")
        f.write(f"accepted outside the families (not bl/b), of {a.pairs} random pairs: "
                f"{dict(outside)}\n")
    print(open(os.path.join(a.out, "enum_summary.txt")).read())


def load_encodings(out):
    """(form, width) -> list of (h1, h2)."""
    enc = collections.defaultdict(list)
    for line in open(os.path.join(out, "enum16.txt")):
        h, form = line.split()
        enc[(form, 16)].append((int(h), 0xBF00))
    for line in open(os.path.join(out, "enum32.txt")):
        h1, h2, form = line.split()
        enc[(form, 32)].append((int(h1), int(h2)))
    # bl and b.w: of the 753,664 enumerated under the families' first
    # halfwords and of the random ones over all first halfwords, a fixed
    # sample of 15,000 each
    for form in ("bl", "b"):
        lst = sorted(set(enc[(form, 32)]))
        enc[(form, 32)] = random.Random("fam:" + form).sample(lst, 15000)
    for (form, w) in list(enc):
        if form in OP_FORMS and len(set(enc[(form, w)])) > OP_SAMPLE:
            enc[(form, w)] = random.Random(f"op:{form}:{w}").sample(sorted(set(enc[(form, w)])), OP_SAMPLE)
    rnd = collections.defaultdict(list)
    for line in open(os.path.join(out, "pairs32.txt")):
        h1, h2, form = line.split()
        if form in ("bl", "b"):
            rnd[form].append((int(h1), int(h2)))
    for form in ("bl", "b"):
        lst = sorted(set(rnd[form]))
        enc[(form, 32)] += random.Random("rnd:" + form).sample(lst, 15000)
    return enc


# ---------------------------------------------------------------- states

def rv(rnd, hint):
    p = rnd.random()
    if p < 0.30:
        return rnd.choice(EDGE)
    if p < 0.42:
        return (hint + rnd.choice([-1, 0, 1, 0x80000000, 0x100])) & M32
    if p < 0.47:
        return rnd.randrange(256)
    return rnd.getrandbits(32)


def gen_state(rnd, form, h1, h2, klass):
    """A random state. klass: N normal, U unaligned SP, P SPSEL set in
    Handler mode, H HardFault/NMI active, F lazy FP state or ASPEN clear."""
    hint = h2 & 0xFF if h1 >= 0xE800 else h1 & 0xFF
    st = {}
    st["r"] = [rv(rnd, hint) for _ in range(13)]
    st["s"] = [rnd.choice(EDGE) if rnd.random() < 0.2 else rnd.getrandbits(32) for _ in range(32)]
    if form in NO_MEM and rnd.random() < 0.3:
        sp = rnd.choice(SP_WILD) if rnd.random() < 0.6 else rnd.getrandbits(32) & ~3
    else:
        p = rnd.random()
        if p < 0.08:
            sp = RAM_BASE + 0x10000 + 4 * rnd.randrange(-4, 5)   # a page boundary
        else:
            sp = RAM_BASE + 0x4000 + 4 * rnd.randrange((RAM_SIZE - 0x8000) // 4)
    if klass == "U":
        sp |= rnd.randrange(1, 4)
    st["sp"] = sp
    st["lr"] = rv(rnd, hint)
    if form in MEM_OPS:
        # the base register holds an address whose offset lands near SP
        rm, sh = None, 0
        if h1 >= 0xE800:
            rn, off = h1 & 15, h2 & 0xFFF
            if form in ("ld2", "st2", "vldr", "vstr"):   # imm8 * 4, added or subtracted
                off = (h2 & 0xFF) * 4 * (1 if (h1 >> 7) & 1 else -1)
            elif form in ("ldm", "stm"):
                off = 0
            elif form in ("ldx", "stx"):
                off, rm, sh = 0, h2 & 15, (h2 >> 4) & 3
            elif form in ("ldw", "stw"):   # the offset counts only when indexed
                off = (h2 & 0xFF) * (1 if (h2 >> 9) & 1 else -1) if (h2 >> 10) & 1 else 0
            elif form == "lds":
                off = h2 & 0xFFF if h1 >> 7 == 0x1F3 else -(h2 & 0xFF)
            elif h1 >> 7 == 0x1F0:   # the negative offset
                off = -(h2 & 0xFF)
        elif form in ("ldx", "stx"):
            rn, off, rm = (h1 >> 3) & 7, 0, (h1 >> 6) & 7
        elif form in ("ldm", "stm"):
            rn, off = (h1 >> 8) & 7, 0
        else:
            rn, off = (h1 >> 3) & 7, ((h1 >> 6) & 31) * {12: 4, 13: 4, 14: 1, 15: 1, 16: 2, 17: 2}[h1 >> 11]
        target = (sp + rnd.randrange(-0x1000, 0x1000)) & M32
        if form in ALIGNED_OPS and rnd.random() < 0.9:
            target &= ~3

        def put(n, v):
            if n <= 12:
                st["r"][n] = v & M32
            elif n == 14:
                st["lr"] = v & M32

        if rm is None:
            put(rn, target - off)
        elif rn == 13:
            # within the window round SP that is compared and restored
            put(rm, rnd.randrange(0x1000 >> sh))
        elif rm == rn:
            # v + (v << sh) is the target
            if sh == 0:
                put(rn, (target & ~1) >> 1)
            else:
                put(rn, target * pow(1 + (1 << sh), -1, 1 << 32))
        else:
            x = rnd.randrange(0x400) if rnd.random() < 0.5 else rnd.getrandbits(32)
            put(rm, x)
            put(rn, target - (x << sh))
    if form == "tb":
        # the index of a table that follows the instruction (see `code_reads`)
        rm = h2 & 15
        if rm <= 12:
            st["r"][rm] = rnd.randrange(0x200)
        elif rm == 14:
            st["lr"] = rnd.randrange(0x200)
    st["psp"] = rnd.getrandbits(32) & ~3 if rnd.random() < 0.7 else rnd.choice(SP_WILD)
    st["pc"] = CODE_BASE + 0x1000 + 2 * rnd.randrange((CODE_SIZE - 0x2000) // 2)
    st["nzcv"] = rnd.randrange(16)
    st["q"] = rnd.randrange(2)
    if rnd.random() < 0.6:
        st["it"] = 0
    else:
        st["it"] = (rnd.randrange(15) << 4) | rnd.randrange(1, 16)
    st["primask"] = rnd.randrange(2)
    st["faultmask"] = rnd.randrange(2)
    st["basepri"] = rnd.choice([0, 0x20, 0x40, 0x80, 0xE0, 0xFF]) if rnd.random() < 0.7 else rnd.randrange(256)
    st["control"] = rnd.choice([0, 1, 4, 5])
    if klass == "P":
        st["control"] |= 2
    st["ipsr"] = rnd.choice([2, 3, 4, 5, 6, 11, 12, 14, 15, 16, 17, 22, 63, 255]) if rnd.random() < 0.8 \
        else rnd.randrange(1, 256)
    st["hfnmi"] = 1 if klass == "H" else 0
    # FPSCR: zero for the forms of 2026-11-29 (as then); any implemented
    # bits for the two forms that came with the register
    st["fpscr"] = rnd.getrandbits(32) & FPSCR_BITS if form in ("vmovd", "vmsr") else 0
    st["lspact"], st["aspen"] = 0, 1
    if klass == "F":
        st["lspact"], st["aspen"] = rnd.choice([(1, 1), (0, 0), (1, 0)])
    return st


def code_reads(form, h1, h2, st):
    """What an instruction reads from code memory, as (address, bytes): the
    model's memory holds `hash_byte` everywhere, so the emulator is given
    the same bytes there (after the instruction is written; a literal may
    lie over the filler that follows a 16-bit instruction)."""
    pc = st["pc"]
    if form == "ldl":
        a = ((pc + 4) & ~3) + (h1 & 0xFF) * 4
        n = 4
    elif form == "tb":
        rm = h2 & 15
        idx = st["lr"] if rm == 14 else st["r"][rm]
        half = (h2 >> 4) & 1
        a = pc + 4 + (idx << half)
        n = 2 if half else 1
    elif form == "vldr" and h1 & 15 == 15:
        return [fp_literal(h1, h2, st["pc"])]
    else:
        return []
    return [(a, bytes(hash_byte(a + k) for k in range(n)))]


def fp_literal(h1, h2, pc):
    """The word a `vldr` reads relative to the PC, as (address, bytes): the
    literal may lie over the instruction itself, whose bytes then stand;
    the rest is `hash_byte`. The model is given the same word (`line_of`)."""
    a = (((pc + 4) & ~3) + (h2 & 0xFF) * 4 * (1 if (h1 >> 7) & 1 else -1)) & M32
    ins = struct.pack("<HH", h1, h2)
    return a, bytes(ins[a + k - pc] if pc <= a + k < pc + 4 else hash_byte(a + k) for k in range(4))


def pick_class(rnd, form):
    p = rnd.random()
    if p < 0.03:
        return "U"
    if p < 0.07:
        return "P"
    if form == "cps" and p < 0.30:
        return "H"
    if form in FP_FORMS and p < 0.12:
        return "F"
    return "N"


def merge(wins):
    wins = sorted(wins)
    out = []
    for lo, hi in wins:
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out


def line_of(tid, mut, h1, h2, st, wins):
    f = [0, tid, mut, h1, h2, st["pc"], st["sp"], st["lr"], st["psp"], st["nzcv"], st["it"],
         st["primask"], st["faultmask"], st["control"], st["ipsr"], st["hfnmi"], st["lspact"],
         st["aspen"]] + st["r"] + st["s"] + [0] * 7 + [st.get("fpscr", 0)]
    # words of the model's memory that differ from `hash_byte`: the literal
    # of a `vldr` on the PC that lies over the instruction
    if h1 & 0xFF3F == 0xED1F and (h2 >> 8) & 15 == 10:
        la, lb = fp_literal(h1, h2, st["pc"])
        f += [1, la, struct.unpack("<I", lb)[0]]
    else:
        f += [0]
    f += [len(wins)]
    for lo, hi in wins:
        f += [lo, hi - lo]
    return " ".join(map(str, f))


# ---------------------------------------------------------------- Unicorn

class Emu:
    def __init__(self):
        from unicorn import Uc, UcError, UC_ARCH_ARM, UC_MODE_THUMB, UC_MODE_MCLASS
        import unicorn.arm_const as A
        self.A, self.UcError = A, UcError
        uc = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_MCLASS)
        uc.ctl_set_cpu_model(A.UC_CPU_ARM_CORTEX_M4)
        uc.mem_map(CODE_BASE, CODE_SIZE)
        uc.mem_map(RAM_BASE, RAM_SIZE)
        self.ram = bytes(hash_byte(a) for a in range(RAM_BASE, RAM_BASE + RAM_SIZE))
        uc.mem_write(RAM_BASE, self.ram)
        # No memory hook: with one installed Unicorn restores ITSTATE to its
        # value before the instruction when a store is the last instruction
        # of an IT block. What an instruction wrote is found by comparing a
        # wide window round SP with the initial content, and all of RAM at
        # the end of a chunk.
        self.uc = uc
        self.rd = ([A.UC_ARM_REG_R0 + k for k in range(13)] +
                   [A.UC_ARM_REG_SP, A.UC_ARM_REG_MSP, A.UC_ARM_REG_LR, A.UC_ARM_REG_PC,
                    A.UC_ARM_REG_PSP, A.UC_ARM_REG_XPSR, A.UC_ARM_REG_PRIMASK,
                    A.UC_ARM_REG_FAULTMASK, A.UC_ARM_REG_BASEPRI, A.UC_ARM_REG_CONTROL,
                    A.UC_ARM_REG_FPSCR] + [A.UC_ARM_REG_S0 + k for k in range(32)])

    def run(self, h1, h2, st, form=""):
        A, uc = self.A, self.uc
        it = st["it"]
        xpsr = (st["nzcv"] << 28) | (st["q"] << 27) | (1 << 24) | ((it & 3) << 25) | \
               ((it >> 2) << 10) | st["ipsr"]
        w = [(A.UC_ARM_REG_XPSR, xpsr), (A.UC_ARM_REG_CONTROL, st["control"]),
             (A.UC_ARM_REG_MSP, st["sp"]), (A.UC_ARM_REG_SP, st["sp"]),
             (A.UC_ARM_REG_PSP, st["psp"]), (A.UC_ARM_REG_LR, st["lr"]),
             (A.UC_ARM_REG_PRIMASK, st["primask"]), (A.UC_ARM_REG_FAULTMASK, st["faultmask"]),
             (A.UC_ARM_REG_BASEPRI, st["basepri"]), (A.UC_ARM_REG_FPSCR, st.get("fpscr", 0))]
        w += [(A.UC_ARM_REG_R0 + k, st["r"][k]) for k in range(13)]
        w += [(A.UC_ARM_REG_S0 + k, st["s"][k]) for k in range(32)]
        uc.reg_write_batch(w)
        # the model's input is FPSCR as the emulator holds it
        st["fpscr"] = uc.reg_read(A.UC_ARM_REG_FPSCR)
        pc = st["pc"]
        uc.mem_write(pc, struct.pack("<HH", h1, h2))
        patches = code_reads(form, h1, h2, st)
        for a, b in patches:
            uc.mem_write(a, b)
        # also what was translated earlier at the address the step stops at:
        # a cached block there runs on past it
        uc.ctl_remove_cache(pc, pc + 8)
        err = None
        try:
            # one instruction: `count=1` alone runs on to the end of an IT
            # block, so the address after the instruction stops it as well
            uc.emu_start(pc | 1, pc + (4 if h1 >= 0xE800 else 2), count=1)
        except self.UcError as e:
            err = str(e)
        for a, b in patches:
            uc.mem_write(a, bytes(len(b)))
        v = uc.reg_read_batch(self.rd)
        x = v[18]
        res = {"r": list(v[0:13]), "sp": v[13], "msp": v[14], "lr": v[15], "pc": v[16],
               "psp": v[17], "nzcv": x >> 28, "q": (x >> 27) & 1, "t": (x >> 24) & 1,
               "it": ((x >> 25) & 3) | (((x >> 10) & 0x3F) << 2), "ipsr": x & 0x1FF,
               "primask": v[19], "faultmask": v[20], "basepri": v[21], "control": v[22],
               "fpscr": v[23], "s": list(v[24:56]), "err": err}
        # the bytes of the wide window that changed
        sp = st["sp"]
        res["writes"] = []
        self.dirty = None
        if RAM_BASE + WIDE <= sp <= RAM_BASE + RAM_SIZE - WIDE:
            lo = sp - WIDE
            cur = uc.mem_read(lo, 2 * WIDE)
            ref = self.ram[lo - RAM_BASE:lo - RAM_BASE + 2 * WIDE]
            if cur != ref:
                self.dirty = lo
                res["writes"] = [lo + k for k in range(2 * WIDE) if cur[k] != ref[k]]
        return res

    def memdiff(self, wins):
        out = {}
        for lo, hi in wins:
            if lo >= RAM_BASE and hi <= RAM_BASE + RAM_SIZE:
                cur = self.uc.mem_read(lo, hi - lo)
                ref = self.ram[lo - RAM_BASE:hi - RAM_BASE]
                if cur != ref:
                    for k in range(hi - lo):
                        if cur[k] != ref[k]:
                            out[lo + k] = cur[k]
        return out

    def restore(self):
        if self.dirty is not None:
            lo = self.dirty
            self.uc.mem_write(lo, self.ram[lo - RAM_BASE:lo - RAM_BASE + 2 * WIDE])

    def ram_clean(self):
        return bytes(self.uc.mem_read(RAM_BASE, RAM_SIZE)) == self.ram


def windows(rnd, st, ures):
    sp = st["sp"]
    wins = []
    in_ram = RAM_BASE + WIDE <= sp <= RAM_BASE + RAM_SIZE - WIDE
    if in_ram:
        if rnd.random() < 0.125:
            wins.append((sp - 1100, sp + 1100))
        else:
            wins.append((sp - 200, sp + 72))
        for addr in ures["writes"]:
            wins.append((addr - 12, addr + 13))
    else:
        # nothing is mapped there in Unicorn: the model must write nothing
        lo = (sp - 64) & M32
        if lo + 128 <= M32:
            wins.append((lo, lo + 128))
    return merge(wins)


# ---------------------------------------------------------------- comparison

def it_unpredictable(form, it):
    """Inside an IT block: `it`, `cps`, `cbz`, `b<cond>` are UNPREDICTABLE; a
    branch is unless it is the last instruction of the block (A7.3)."""
    if it % 16 == 0:
        return False
    if form in ("it", "cps", "cbz", "bcond"):
        return True
    if form in ("b", "bl", "bx", "poppc", "ldrpc", "tb") and it % 8 != 0:
        return True
    return False


def compare(form, st, klass, tag, m, u, mdiff, udiff):
    """The fields that differ, and the notes that do not count as a
    difference of the model."""
    d, notes = [], []
    if tag != "S":
        return d, notes
    for k in range(13):
        if m["r"][k] != u["r"][k]:
            d.append(f"r{k}")
    for k in range(32):
        if m["s"][k] != u["s"][k]:
            d.append(f"s{k}")
    for f in ("sp", "lr", "psp", "nzcv", "it", "primask", "faultmask", "ipsr"):
        if m[f] != u[f]:
            d.append(f)
    if m["pc"] != u["pc"]:
        d.append("pc")
    if m["control"] != (u["control"] & 7):
        d.append("control")
    if u["control"] & ~7:
        notes.append("uc-control-bit3")
    if mdiff != udiff:
        d.append("mem")
    # what the model does not hold must not change in the emulator
    if u["sp"] != u["msp"]:
        d.append("uc-sp-not-msp")
    if u["basepri"] != st["basepri"]:
        d.append("uc-basepri")
    if u["q"] != st["q"]:
        d.append("uc-q")
    if m["fpscr"] != u["fpscr"]:
        # The model's check before a floating-point instruction sets
        # CONTROL.FPCA and leaves FPSCR; the processor, creating a context
        # (FPCA clear, ASPEN set), also loads FPSCR's control bits 26 to 22
        # from FPDSCR (B1.5.7; FPDSCR is 0 in both emulators). That known
        # omission of the model (`Sched/Arm.lean`'s header) is a note.
        # Both emulators load the whole register; Unicorn does so too with
        # FPCA set, when it sets its CONTROL bit 3 (a bit of Armv8-M that a
        # Cortex-M4 does not have).
        new_ctx = st["aspen"] == 1 and st["lspact"] == 0 and \
            ((st["control"] >> 2) & 1 == 0 or u["control"] & 8)
        if form in FP_FORMS and form != "vmsr" and new_ctx and \
                u["fpscr"] in (0, m["fpscr"] & ~0x07C00000):
            notes.append("fpscr-loaded-from-fpdscr")
        else:
            d.append("fpscr")
    return d, notes


def judge(form, st, m, u, d, stats, key):
    """What is known beforehand of the branches that load the PC: a value
    of 0xFxxxxxxx is an exception return in Handler mode (not this file's:
    the PC is not compared); otherwise the model holds the loaded value,
    bit 0 included, where the machine holds the address in the PC and bit 0
    in EPSR.T."""
    # Unicorn keeps bits 1 and 0 of a value an instruction writes to SP
    # (the processor and QEMU clear them, and since 2026-11-30 so does the
    # model): from an SP that is a multiple of 4, a difference of exactly
    # those bits is the emulator's and is counted as a note
    if ("sp" in d and form in SP_WRITERS and st["sp"] % 4 == 0 and u["sp"] != m["sp"]
            and (u["sp"] & ~3) == m["sp"]):
        d = [x for x in d if x != "sp"]
        stats[key + ("note:uc-sp-bits-1-0-kept",)] += 1
    sub = None
    if form in ("bx", "poppc", "ldrpc"):
        sub = "excret" if m["pc"] >= 0xF0000000 else "interwork"
    if u["err"] and sub != "excret":
        # an error with the PC moved is the next instruction's (its
        # address not mapped, or the Thumb bit clear): the step is done
        if u["pc"] == st["pc"]:
            d.append("uc-error")
        else:
            stats[key + ("note:uc-error-after-step",)] += 1
    if sub == "excret":
        d = [x for x in d if x != "pc"]
        stats[key + ("excret",)] += 1
    if sub == "interwork" and "pc" in d:
        if m["pc"] == (u["pc"] | u["t"]) and (m["pc"] & 1):
            d.remove("pc")
            stats[key + ("interwork-pc-bit0",)] += 1
    if sub == "interwork" and u["t"] == 0:
        stats[key + ("interwork-to-arm",)] += 1
    return d


def run_chunk(arg):
    out, cid, tests, mut = arg
    emu = Emu()
    inp = os.path.join(out, f"chunk{cid}.in")
    exp = []
    with open(inp, "w") as f:
        for tid, (form, h1, h2, key) in enumerate(tests):
            rnd = random.Random(key)
            klass = pick_class(rnd, form)
            st = gen_state(rnd, form, h1, h2, klass)
            u = emu.run(h1, h2, st, form)
            wins = windows(rnd, st, u)
            udiff = emu.memdiff(wins)
            emu.restore()
            f.write(line_of(tid, mut, h1, h2, st, wins) + "\n")
            exp.append((form, h1, h2, klass, st, u, udiff, wins))
    res = os.path.join(out, f"chunk{cid}.out")
    lean([], inp, res)
    stats = collections.Counter()
    if not emu.ram_clean():
        stats[("-", 0, "N", "UC-WROTE-OUTSIDE-THE-WINDOW")] += 1
    dis = []
    with open(res) as f:
        lines = f.read().splitlines()
    assert len(lines) == len(exp), (len(lines), len(exp))
    for line, (form, h1, h2, klass, st, u, udiff, wins) in zip(lines, exp):
        head, _, tail = line.partition("|")
        tk = head.split()
        tag, mform = tk[1], tk[2]
        assert mform == form, (line, form)
        w = 32 if h1 >= 0xE800 else 16
        itu = it_unpredictable(form, st["it"])
        # `movs rd, rm` (MOV register T2: 0000 0000 00 Rm Rd) is UNPREDICTABLE
        # inside an IT block
        if form == "alu" and h1 < 0x40 and st["it"] % 16 != 0:
            itu = True
        cat = klass
        if itu:
            cat = "T"
        m = None
        mdiff = {}
        if tag == "S":
            n = list(map(int, tk[3:]))
            m = {"r": n[0:13], "sp": n[13], "lr": n[14], "pc": n[15], "psp": n[16],
                 "nzcv": n[17], "it": n[18], "primask": n[19], "faultmask": n[20],
                 "control": n[21], "ipsr": n[22], "s": n[23:55], "fpscr": n[55]}
            for p in tail.split():
                a, b = p.split(":")
                mdiff[int(a)] = int(b)
        d, notes = compare(form, st, klass, tag, m, u, mdiff, udiff)
        key = (form, w, cat)
        stats[key + ("n",)] += 1
        for nt in notes:
            stats[key + ("note:" + nt,)] += 1
        if tag == "X":
            stats[key + ("model-none", "uc-err" if u["err"] else "uc-ok")] += 1
            dis.append({"kind": "model-none", "form": form, "w": w, "class": cat, "h1": h1,
                        "h2": h2, "st": st, "uc": u})
            continue
        d = judge(form, st, m, u, d, stats, key)
        if d:
            stats[key + ("differ",)] += 1
            stats[key + ("differ:" + ",".join(sorted(set(x.rstrip("0123456789") for x in d))),)] += 1
            dis.append({"kind": "differ", "form": form, "w": w, "class": cat, "h1": h1, "h2": h2,
                        "fields": d, "st": st, "model": m, "uc": u,
                        "mmem": sorted(mdiff.items()), "umem": sorted(udiff.items())})
        else:
            stats[key + ("agree",)] += 1
    with open(os.path.join(out, f"chunk{cid}.dis"), "w") as f:
        for x in dis:
            f.write(json.dumps(x) + "\n")
    os.remove(inp)
    os.remove(res)
    return stats


def plan(enc, seed, scale, only=None):
    tests = []
    per = {}
    for (form, w), lst in sorted(enc.items()):
        if only and form not in only:
            continue
        lst = sorted(set(lst))
        n = len(lst)
        if (form, w) in (("bl", 32), ("b", 32)):
            k = 2
        elif n <= 4096:
            k = 16
        elif n <= 20000:
            k = 8
        else:
            k = 4
        k = max(k, -(-2000 // n))
        k = max(1, int(round(k * scale)))
        per[(form, w)] = (n, k)
        for (h1, h2) in lst:
            for j in range(k):
                tests.append((form, h1, h2, f"{seed}:{h1}:{h2}:{j}"))
    return tests, per


def execute(a, mut, only, tagname):
    enc = load_encodings(a.out)
    tests, per = plan(enc, a.seed, a.scale, only)
    random.Random(f"{a.seed}:shuffle").shuffle(tests)
    csize = 20000
    chunks = [(a.out, f"{tagname}_{i // csize}", tests[i:i + csize], mut)
              for i in range(0, len(tests), csize)]
    t0 = time.time()
    total = collections.Counter()
    with Pool(a.jobs) as p:
        for i, st in enumerate(p.imap_unordered(run_chunk, chunks)):
            total.update(st)
            print(f"chunk {i + 1}/{len(chunks)} {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
    # gather the disagreements
    dis_path = os.path.join(a.out, f"{tagname}_disagreements.jsonl")
    with open(dis_path, "w") as fo:
        for c in chunks:
            p = os.path.join(a.out, f"chunk{c[1]}.dis")
            fo.write(open(p).read())
            os.remove(p)
    return total, per, len(tests), dis_path


def report(total, per, ntests, path, header):
    forms = sorted({(k[0], k[1]) for k in total if k[0] != "-"})
    with open(path, "w") as f:
        f.write(header + "\n")
        bad = total[("-", 0, "N", "UC-WROTE-OUTSIDE-THE-WINDOW")]
        f.write(f"chunks in which Unicorn's RAM changed outside the compared windows: {bad}\n")
        f.write(f"states run: {ntests}\n\n")
        f.write("form width encodings states/enc | per class: states agree differ model-none\n")
        for (form, w) in forms:
            n, k = per[(form, w)]
            f.write(f"{form:8} {w} enc={n} k={k}\n")
            for cat in "NTUPHF":
                key = (form, w, cat)
                if total[key + ("n",)] == 0:
                    continue
                extra = {kk[3:]: v for kk, v in total.items() if kk[:3] == key and
                         kk[3] not in ("n", "agree", "differ")}
                mn = sum(v for kk, v in extra.items() if kk[0] == "model-none")
                f.write(f"    {cat}: states={total[key + ('n',)]} agree={total[key + ('agree',)]} "
                        f"differ={total[key + ('differ',)]} model-none={mn}")
                if extra:
                    f.write("  " + "; ".join(f"{'/'.join(kk)}={v}" for kk, v in sorted(extra.items())))
                f.write("\n")
        f.write("\ntotals per class (N normal, T UNPREDICTABLE in an IT block, U unaligned SP at "
                "the start, P SPSEL set in Handler mode, H HardFault or NMI active, F LSPACT set "
                "or ASPEN clear):\n")
        for cat in "NTUPHF":
            n = sum(v for kk, v in total.items() if kk[2] == cat and kk[3] == "n")
            enc_n = 0
            ag = sum(v for kk, v in total.items() if kk[2] == cat and kk[3] == "agree")
            df = sum(v for kk, v in total.items() if kk[2] == cat and kk[3] == "differ")
            mn = sum(v for kk, v in total.items() if kk[2] == cat and kk[3] == "model-none")
            f.write(f"  {cat}: states={n} agree={ag} differ={df} model-none={mn}\n")
    print(open(path).read())


def cmd_run(a):
    only = set(a.only.split(",")) if a.only else None
    total, per, n, dis = execute(a, 0, only, "run")
    report(total, per, n, os.path.join(a.out, "summary.txt"),
           f"armdiff run: seed {a.seed}, scale {a.scale}; disagreements in {dis}")


MUTANTS = {1: ("cmpi", "cmp computes the carry as an addition does"),
           2: ("pop", "pop without the writeback of SP"),
           3: ("push", "push stores the highest register at the lowest address"),
           4: ("mrs", "mrs rd, primask returns the mask in bit 1"),
           5: ("bl", "bl leaves bit 0 of LR clear"),
           6: ("movi,strsp,ldrsp,movr", "ITSTATE not advanced over an instruction whose condition fails"),
           7: ("vpush", "vpush does not set CONTROL.FPCA"),
           8: ("vmovd", "vmov dm, rt, rt2 writes only the low word of the register"),
           9: ("vmsr", "vmsr leaves FPSCR"),
           # the forms of 2026-12-21
           10: ("clz", "clz counts one bit too many"),
           11: ("shr", "a shift by a register takes the amount modulo 32"),
           12: ("bfx", "sbfx does not extend the sign"),
           13: ("ldx", "a register index is not shifted"),
           14: ("stm", "stm without the writeback"),
           15: ("tb", "a table branch does not double the entry"),
           16: ("mull", "smull multiplies as umull"),
           17: ("ldw", "a load with writeback always reads at the new address"),
           # 2026-12-22
           18: ("vldr", "vldr reads the word four bytes further"),
           19: ("vstr", "vstr stores the neighbouring register"),
           20: ("vmovi", "vmov of a constant drops the sign")}


def cmd_selftest(a):
    ok = True
    lines = []
    pick = {int(x) for x in a.mutants.split(",")} if a.mutants else set(MUTANTS)
    for m, (forms, what) in MUTANTS.items():
        if m not in pick:
            continue
        a2 = argparse.Namespace(**vars(a))
        a2.scale = a.scale
        total, per, n, dis = execute(a2, m, set(forms.split(",")), f"mut{m}")
        differ = sum(v for kk, v in total.items() if kk[2] == "N" and kk[3] == "differ")
        nn = sum(v for kk, v in total.items() if kk[2] == "N" and kk[3] == "n")
        killed = differ > 0
        ok &= killed
        lines.append(f"mutant {m} ({what}): forms {forms}; class N states {nn}, "
                     f"differ {differ}: {'KILLED' if killed else 'SURVIVED'}")
        # the same forms on the model itself, for the baseline
        total0, _, _, _ = execute(a2, 0, set(forms.split(",")), f"base{m}")
        d0 = sum(v for kk, v in total0.items() if kk[2] == "N" and kk[3] == "differ")
        lines.append(f"    the model itself on the same states: differ {d0}")
    with open(os.path.join(a.out, "selftest.txt"), "w") as f:
        f.write(f"armdiff selftest: seed {a.seed}, scale {a.scale}\n" + "\n".join(lines) + "\n")
    print("\n".join(lines))
    sys.exit(0 if ok else 1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["enum", "run", "selftest"])
    ap.add_argument("--out", required=True)
    ap.add_argument("--seed", type=int, default=20261129)
    ap.add_argument("--scale", type=float, default=1.0)
    ap.add_argument("--jobs", type=int, default=5)
    ap.add_argument("--pairs", type=int, default=2000000)
    ap.add_argument("--only", default="")
    ap.add_argument("--mutants", default="", help="selftest: only these mutant numbers")
    a = ap.parse_args()
    os.makedirs(a.out, exist_ok=True)
    {"enum": cmd_enum, "run": cmd_run, "selftest": cmd_selftest}[a.cmd](a)


if __name__ == "__main__":
    main()
