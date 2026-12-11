#!/usr/bin/env python3
"""R16.11 on an emulator: the registers a Job finds when the Kernel starts
or resumes it (2026-12-10). Run by hand, never by `cargo xtask verify`.

    python3 startclean.py <ELF of a QEMU Flight_Build> [--old] [--max N]

The image runs on `qemu-system-arm -M mps2-an386` under the debug stub. A
breakpoint stands at the exception return of the dispatch path of
`rsk_irq_entry` (`bx r2`) and at the one of `rsk_unwind`. At each stop the
script reads R0 to R12, D0 to D15 and FPSCR: the registers as the
exception return finds them. The return itself loads R0 to R3, R12, LR,
the PC and xPSR from the frame and, with a basic frame, leaves the others,
so R4 to R11, S0 to S31 and FPSCR read here are what the Job's first
instruction finds. (The script does not step over the return: QEMU may
tail-chain into a pending exception there, and the stop would then be in
that handler.)

- A start (the dispatch path): R4 to R11, S0 to S31 and FPSCR must be zero.
- A resumption of a context with no floating-point context (EXC_RETURN bit
  4 set): S0 to S31 and FPSCR must be zero.

It prints the counts and the first few stops that are not so, and exits 1
when one is found. `--old` is for an image built before 2026-12-10, whose
stubs are shorter (the `bx r2` lie at other offsets) and which is expected
to fail: it shows what a Job found before the clears.

What it is not: evidence about the board (QEMU's Cortex-M4 is another
implementation of the architecture), or about every interleaving (it sees
the dispatches of one run of the demo).
"""
import argparse, os, socket, struct, subprocess, sys, time, glob

QEMU = os.path.expanduser("~/.local/bin/qemu-system-arm")
REG_D0, REG_FPSCR = 26, 42
# offsets of `bx r2` from the stub's symbol: (rsk_irq_entry, rsk_unwind)
NEW = (158, 134)
OLD = (74, 62)


class Gdb:
    def __init__(self, port):
        for _ in range(100):
            try:
                self.s = socket.create_connection(("127.0.0.1", port))
                break
            except OSError:
                time.sleep(0.1)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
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
                d = self.s.recv(65536)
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
                continue
            return pkt

    def reg(self, n):
        return struct.unpack("<I", bytes.fromhex(self.cmd(f"p{n:x}").decode()))[0]

    def core(self):
        return list(struct.unpack("<17I", bytes.fromhex(self.cmd("g").decode())))

    def fp(self):
        s = []
        for k in range(16):
            s += list(struct.unpack("<II", bytes.fromhex(self.cmd(f"p{REG_D0 + k:x}").decode())))
        return s


def symbols(elf):
    nm = sorted(glob.glob(os.path.expanduser("~/.rustup/toolchains/*/lib/rustlib/*/bin/llvm-nm")))
    if not nm:
        sys.exit("llvm-nm of a Rust toolchain is needed (rustup component add llvm-tools)")
    out = subprocess.run([nm[-1], elf], capture_output=True, text=True, check=True).stdout
    table = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3:
            table[parts[2]] = int(parts[0], 16)
    return table


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("elf")
    ap.add_argument("--old", action="store_true")
    ap.add_argument("--max", type=int, default=400)
    ap.add_argument("--port", type=int, default=3391)
    a = ap.parse_args()
    sym = symbols(a.elf)
    off = OLD if a.old else NEW
    b_irq = (sym["rsk_irq_entry"] & ~1) + off[0]
    b_unw = (sym["rsk_unwind"] & ~1) + off[1]
    p = subprocess.Popen([QEMU, "-M", "mps2-an386", "-cpu", "cortex-m4", "-icount", "shift=auto,sleep=off",
                          "-nographic", "-monitor", "none", "-serial", "none",
                          "-semihosting-config", "enable=on,target=native,userspace=on", "-S",
                          "-gdb", f"tcp:127.0.0.1:{a.port}", "-kernel", a.elf],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    starts = resumes = resumes_fp = 0
    bad = []
    try:
        g = Gdb(a.port)
        for addr in (b_irq, b_unw):
            # the instruction at each breakpoint is `bx r2` (0x4710)
            word = bytes.fromhex(g.cmd(f"m{addr:x},2").decode())
            if word != b"\x10\x47":
                sys.exit(f"0x{addr:x} holds {word.hex()}, not `bx r2`: wrong offsets for this image (--old?)")
            assert g.cmd(f"Z1,{addr:x},2") == b"OK"
        at = None
        while starts + resumes + resumes_fp < a.max:
            if at is not None:
                # step off the breakpoint the last stop was at
                assert g.cmd(f"z1,{at:x},2") == b"OK"
                r = g.cmd("s")
                assert g.cmd(f"Z1,{at:x},2") == b"OK"
                if r[:1] != b"T":
                    break
            r = g.cmd("c")
            if r[:1] != b"T":
                break                       # the image exited
            core = g.core()
            pc = core[15]
            at = pc
            exc_return = core[2]
            fp = g.fp()
            fpscr = g.reg(REG_FPSCR)
            if pc == b_irq:
                starts += 1
                nz = {f"r{i}": core[i] for i in range(4, 12) if core[i]}
                nz.update({f"s{i}": v for i, v in enumerate(fp) if v})
                if fpscr:
                    nz["fpscr"] = fpscr
                if nz:
                    bad.append(("start", starts, core[15], nz))
            elif exc_return & 0x10:
                resumes += 1
                nz = {f"s{i}": v for i, v in enumerate(fp) if v}
                if fpscr:
                    nz["fpscr"] = fpscr
                if nz:
                    bad.append(("resume", resumes, core[15], nz))
            else:
                resumes_fp += 1
    finally:
        p.kill()
        p.wait()
    print(f"{a.elf}: {starts} Job starts, {resumes} resumptions of a context with no floating-point context, "
          f"{resumes_fp} with one (not judged)")
    bs = sum(1 for b in bad if b[0] == "start")
    print(f"{len(bad)} of the {starts + resumes} judged stops found a register that is not zero "
          f"({bs} starts, {len(bad) - bs} resumptions)")
    for kind, n, pc, nz in bad[:6]:
        shown = ", ".join(f"{k}=0x{v:08x}" for k, v in list(nz.items())[:8])
        more = "" if len(nz) <= 8 else f" and {len(nz) - 8} more"
        print(f"  {kind} {n} at pc 0x{pc:08x}: {shown}{more}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
