# Armv7-M semantics: the differential test of `Sched/Arm.lean` and `Sched/ArmExc.lean`

Run by hand. It is not part of `cargo xtask verify`, of the repository
checks or of CI: it needs two emulators that are installed from the
network (Unicorn in a Python virtual environment, and `qemu-system-arm`).

It runs every instruction form of the Lean machine model one step from
random states, in the model and in an emulator, and compares the
resulting registers, flags, ITSTATE, masks, CONTROL, SP_main, SP_process,
S0 to S31 and memory; and it takes exceptions and returns from them in
QEMU and compares with `excEntry` and `excReturnHandler`. It edits no
Lean file: a disagreement is reported, and the model is changed only on
the user's word.

## Files

- `ArmDiff.lean`: the Lean driver. It imports `Sched.Arm` and
  `Sched.ArmExc` as built, is in no library of `lean/lakefile.lean`, and is
  run with `lake env lean --run` (which builds nothing). It reads test
  lines, calls `Arm.step`, `Arm.excEntry` or `Arm.excReturnHandler`, and
  prints the state. `enum16`, `enum32`, `pairs32` print what the model's
  decoders accept. It also holds the self-test's mutants: seven wrong
  copies of single rules (`effM`, `execIM`), used only when a test line
  names one.
- `armdiff.py`: the comparison with Unicorn 2.1.4 (`UC_CPU_ARM_CORTEX_M4`).
- `armqemu.py`: the comparison with `qemu-system-arm` 9.2.4 (machine
  `mps2-an386`, a Cortex-M4 with the NVIC) over its gdb stub: a sample of
  every form in a real handler, and the exception entries and returns.

## Requirements

- The Lean libraries built (`lake build` in `proofs/aeneas/lean`; the
  driver only reads the `.olean` files).
- `$HOME/.local/opt/unicorn-venv/bin/python` with `unicorn` 2.1.4.
- `~/.local/bin/qemu-system-arm` (xPack QEMU 9.2.4).
- `elan`'s `lake` in `~/.elan/bin`.

## Commands (the run of 2026-11-29, seed 20261129)

```sh
cd proofs/aeneas/diff
PY=$HOME/.local/opt/unicorn-venv/bin/python
OUT=<a directory for the logs>

$PY armdiff.py enum     --out $OUT                    # the decoders' accepted encodings
$PY armdiff.py run      --out $OUT --seed 20261129    # Unicorn, every encoding (about 11 minutes, 5 jobs)
$PY armqemu.py instr    --out $OUT --seed 20261129 --per-form 400   # QEMU, a sample of every form
$PY armqemu.py exc      --out $OUT --seed 20261129 --count 4000     # QEMU, exception entry and return
$PY armdiff.py selftest --out $OUT --seed 20261129 --scale 0.1      # the mutants
```

Everything is a function of the seed: each state is drawn from a
generator seeded with the seed, the encoding and the state's index.
Outputs in `$OUT`: `enum_summary.txt`, `summary.txt` and
`run_disagreements.jsonl` (Unicorn), `qemu_instr_summary.txt` and
`qemu_instr_disagreements.jsonl`, `qemu_exc_summary.txt` and
`qemu_exc_disagreements.jsonl`, `selftest.txt`. A disagreement line holds
the encoding, the whole initial state, both results and the bytes of
memory each side changed.

## Method

- **Encodings.** Every 16-bit halfword `decode16` accepts; every second
  halfword `decode32` accepts under each first halfword of its families
  (the list `FAMILY_H1`); `bl` and `b.w` by a fixed sample of 15,000 each
  from the families' first halfwords and 15,000 each from random pairs
  over all first halfwords. Two million random pairs are decoded to check
  that nothing outside the families is accepted but `bl` and `b.w`.
- **States.** R0 to R12, LR, S0 to S31 random with edge values (0,
  0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, values next to the instruction's
  immediate, EXC_RETURN values); SP_main in RAM at any multiple of 4, at a
  page boundary, and (for forms that touch no memory) anywhere, the ends
  of the address space included; the four flags; ITSTATE zero or any
  state inside a block; PRIMASK, FAULTMASK, BASEPRI; CONTROL.nPRIV and
  FPCA; the exception number. Handler mode throughout: the model has no
  Thread mode.
- **Classes.** N is a state the model's premises admit. T is an
  instruction the manual makes UNPREDICTABLE inside an IT block. U
  (Unicorn only) starts from an SP that is not a multiple of 4, which
  hardware cannot hold. P (Unicorn only) has CONTROL.SPSEL set in Handler
  mode, which an exception entry never leaves. H has a HardFault or the
  NMI active (`hfnmi`): in Unicorn only the model's flag, in QEMU the NMI
  really taken. F has FPCCR.LSPACT set or ASPEN clear: in Unicorn only
  the model's flags, in QEMU ASPEN really cleared.
- **Memory.** Data memory starts as a hash of the address on both sides.
  Compared: every byte either side changed in a window round SP (1,100
  bytes each way in QEMU and in one Unicorn state of eight, 200 below and
  72 above otherwise, plus 12 bytes round every byte Unicorn changed);
  Unicorn's whole RAM is compared with its initial content at the end of
  each chunk, QEMU's at the end of the run.
- **What the emulators cannot referee.** Unicorn has no NVIC, takes no
  exception, does not clear bits 1 and 0 of a value written to SP or to
  SP_process (since 2026-11-30 the model does, and a difference of exactly
  those bits from an SP that is a multiple of 4 is counted as a note of
  the emulator), stores CONTROL.SPSEL in Handler mode, clears ITSTATE after
  `isb` inside an IT block, and sets bit 3 of CONTROL on an FP
  instruction (masked in the comparison); QEMU 9.2.4 does none of these.
  QEMU sets FAULTMASK on `cpsid f` with the NMI active, aligns an
  exception frame by CCR.STKALIGN alone (not also for an extended frame)
  and undoes the alignment on return by bit 9 of the stacked xPSR alone.
- **The self-test.** Seven mutants in `ArmDiff.lean`, each run on the
  forms it touches together with the unchanged model on the same states:
  the mutant must differ from Unicorn in class N and the model must not.
  They are not in `docs/proof_mutations.toml`: that register holds
  mutants a prover kills, and these are killed by a test that is run by
  hand.

## Result of 2026-11-29, and of 2026-11-30 after the fixes

See the dated paragraphs in `docs/proof_coverage.md` and the logs under
`~/.claude/projects/-Users-mars2292-repos-Kiro-experimentation/runs-2026-11-26/arm-diff-2026-11-29/`
(the first run) and its `after-fix/` (the same seed after the corrections).

The first run found three disagreements of the model: SP written with
bits 1 and 0 set by the forms that compute it from an immediate that is
not a multiple of 4; the exception return adding 4 to SP where the manual
ORs bit 2; the exception entry keeping S0 to S15 where the manual makes
them UNKNOWN. All three were corrected on the user's word of 2026-11-30
(`Arm.spWr`, `excReturnHandler`, `excEntry`). In the rerun every QEMU
state inside the model's premises agrees, and what differs is the
emulators' own: Unicorn's three behaviours and its SP bits (counted as
the note `uc-sp-bits-1-0-kept` since the model clears them), QEMU's
`cpsid f` in the NMI and its two alignment rules.

## The registers a Job finds (R16.11; 2026-12-10)

`startclean.py` is a separate check, of the Kernel's image and not of the
Lean semantics: it runs a QEMU Flight_Build of the demo under the debug
stub, stops at the exception return of the dispatch path of
`rsk_irq_entry` and at the one of `rsk_unwind`, and reads R0 to R12, D0 to
D15 and FPSCR. At a start R4 to R11, S0 to S31 and FPSCR must be zero; at
the resumption of a context with no floating-point context S0 to S31 and
FPSCR must be. It needs only `qemu-system-arm` and the toolchain's
`llvm-nm` (no Unicorn, no Lean build):

```
python3 startclean.py ../../../target/qemu/thumbv7em-none-eabihf/release/p1-demo
python3 startclean.py <an image built before 2026-12-10> --old    # expected to fail
```

On 2026-12-10: the image of that day, 30 starts and 29 resumptions, every
register judged zero; the image the verification job built on 2026-12-06,
a register not zero at each of its 30 starts. 
## The two forms of 2026-12-10: `vmov` to a doubleword register, `vmsr`

Both are in the lists since the day they were added to the model
(`vmovd`, `vmsr`; FPSCR is a field of the test line and of the printed
state; `--only` on both scripts restricts a run to named forms).

```sh
$PY armdiff.py enum     --out $OUT
$PY armdiff.py run      --out $OUT --seed 20261210 --only vmovd,vmsr
$PY armqemu.py instr    --out $OUT --seed 20261210 --per-form 400 --only vmovd,vmsr
$PY armdiff.py selftest --out $OUT --seed 20261210 --scale 0.1
```

The run of 2026-12-10 (logs in `runs-2026-11-26/arm-diff-2026-12-10/`):
3,136 encodings of `vmovd` and 14 of `vmsr` accepted by the decoder.

- **One disagreement, corrected the same day**: `vmsr` wrote all 32 bits
  of FPSCR; both emulators keep only the bits a Cortex-M4 implements
  (`0xF7C0009F`). After the correction: Unicorn, 52,178 states, the
  classes N, U and P agree on every state; QEMU, 1,680 states, every
  class agrees.
- **A note, not a difference of the forms**: an instruction that creates a
  floating-point context (CONTROL.FPCA clear, FPCCR.ASPEN set) loads
  FPSCR from FPDSCR in both emulators, the whole register. The model's
  check sets FPCA and leaves FPSCR. Counted as `fpscr-loaded-from-fpdscr`
  (Unicorn does it with FPCA set too, when it sets its CONTROL bit 3).
- Unicorn's class F (LSPACT set or ASPEN clear) differs as it does for
  `vpush` and `vpop`: it has neither bit. QEMU's class F agrees.
- Self-test: nine mutants, each killed; two are of the new forms (`vmov`
  writing one word of the register, `vmsr` leaving FPSCR).

## The ordinary operations of 2026-12-21 (`Instr.op`; audit M5)

The model gained `Instr.op` with the kinds `movw`, `movt`, `ld`, `st`,
`ld2`, `st2`, `ext`, `addr` and `alu` (the names `formName` prints). The
32-bit families are too large to enumerate, so `enum` also decodes
300,000 random pairs from each range of first halfwords in `OP_RANGES`
and `run` samples 30,000 accepted encodings of each form from them
(`OP_SAMPLE`). For a load or a store the base register is set so that the
address falls in the window round SP that is mapped and compared.

```sh
$PY armdiff.py enum --out $OUT --seed 20261221
$PY armdiff.py run  --out $OUT --seed 20261221 --only movw,movt,ld,st,ext,addr,cmpi
$PY armdiff.py run  --out $OUT --seed 20261221 --only alu,ld2,st2,ld,st
```

The runs of 2026-12-21, against Unicorn only:

- First run (the forms of the first batch): 679,968 states, every state
  agrees.
- Second run (after the second batch): 804,040 states; the classes N
  (747,289), U (24,306) and P (32,241) agree on every state. Class T has
  204 states, 97 differ in the flags: all are `movs rd, rm` (the shift by
  nothing) inside an IT block, UNPREDICTABLE there, where the
  model sets the flags and Unicorn does not.
- Not run for these forms: `armqemu.py` and `selftest`.

### The third batch (2026-12-21, evening)

Fifteen more kinds (`ldx`, `stx`, `lds`, `ldw`, `stw`, `shr`, `extr`,
`bfx`, `bfi`, `mla`, `div`, `mull`, `adr`, `ldm`, `stm`) and the
conditional branch in 32 bits (`bcond`, sampled like the operations).
`OP_RANGES` has their first halfwords. `gen_state` puts the address of a
load or a store in the compared window for every one of them, a register
index included (with SP as the base the index is kept under 0x1000 after
its shift, so that a store stays inside the window that is restored).
The model gives `ldrd`, `strd`, `ldm` and `stm` a result only at an
address that is a multiple of 4 (`Op.al`; the processor faults
otherwise), so nine states in ten of those forms get one
(`ALIGNED_OPS`); the rest are counted as `model-none` with `uc-ok`,
since Unicorn executes them.

```sh
$PY armdiff.py enum --out $OUT
$PY armdiff.py run  --out $OUT --seed 20261129 \
    --only ldx,stx,lds,ldw,stw,shr,extr,bfx,bfi,mla,div,mull,adr,ldm,stm,ld2,st2,bcond,alu
```

The run of 2026-12-21, against Unicorn only: 1,515,456 states. Classes N
(1,343,404), U (43,104) and P (57,793): no state differs; 28,447 are
`model-none`, every one an `ldrd`, `strd`, `ldm` or `stm` at an address
that is not a multiple of 4. Class T (71,155): the 90 `movs rd, rm`
states inside an IT block differ in the flags as before; 70,941 are
conditional branches inside an IT block, which the model refuses. A first
run of the same states had 946 differences in memory, spread over every
form: an index on SP of up to 0x400 shifted by up to 3 put stores outside
the window, and their bytes stayed in the emulator's RAM for later
states (11 chunks reported it). With the index bounded the count is 0.
Not run for these forms then: `armqemu.py` and `selftest` (see the fourth
batch).

### The fourth batch (2026-12-21, night)

Kinds `clz`, `ub16`, `mlal`, `pkh`, `hint` (`nop`, `wfi`), `ldl` (the
literal load in 16 bits) and the instruction `tb` (`tbb`, `tbh` on the
PC); `tst` and `cmp` in 32 bits with a constant that is not a plain byte
decode to `alu`. A literal load and a table branch read code memory, where
the model holds `hash_byte` and the emulators do not: `code_reads` gives
the bytes read, and both scripts write them into the emulator after the
instruction. `clz`, `uxtb16` and the table branch are enumerated
(`FAMILY_H1`). A table branch inside an IT block that is not at its end
is UNPREDICTABLE and counted in class T.

```sh
$PY armdiff.py enum --out $OUT
$PY armdiff.py run  --out $OUT --seed 20261129 --only clz,ub16,mlal,pkh,hint,ldl,tb,alu,tst,cmpi
$PY armdiff.py selftest --out $OUT --scale 0.1
$PY armqemu.py instr --out $OUT --per-form 400 --only movw,movt,ld,st,ext,addr,alu,ld2,st2,ldx,stx,lds,ldw,stw,shr,extr,bfx,bfi,mla,div,mull,adr,ldm,stm,clz,ub16,mlal,pkh,ldl,tb,bcond,tst,cmpi
```

- Unicorn: 463,800 states; no state of the classes N (430,441), U (13,933)
  and P (18,436) differs. Class T: 387 of 776 table branches inside an IT
  block differ, and the 90 `movs` states.
- Self-test: 17 mutants, each killed; mutants 10 to 17 are of the forms of
  2026-12-21 (`clz`, shift by a register, `sbfx`, register index, `stm`,
  table branch, `smull`, load with writeback).
- QEMU, every form of 2026-12-21 but `hint` (a `wfi` would wait): 18,743
  states; classes N (16,638) and H (1,665) have no difference. 71 states
  of class N are `model-none`: `ldrd`, `strd`, `ldm`, `stm` at an address
  that is not a multiple of 4, and on each of them QEMU takes a fault (the
  handler is lost and set up again: 10, 25, 11, 25 by form), where Unicorn
  executes them. The emulator ended itself on 177 states: conditional
  branches inside an IT block (95) and those unaligned accesses (82).
- `armqemu.py` changed for this: the compared window is `armdiff.WIDE`
  (it was 1,100 bytes either side of SP, and stores placed up to 0x1000
  from SP stayed in RAM and showed as memory differences in a first run),
  and the gdb link has a timeout of 20 s, after which the emulator is
  started again and the state recorded as aborted (one run hung without
  it).


### The single-precision data moves (2026-12-22)

Forms `vldr`, `vstr` and `vmovi` (`vmov` with a constant), all three
`Arm.FpMove`. Encodings come from random pairs under their first
halfwords (`OP_RANGES`). The base register of a load or store is placed
as for `ldrd`; nine states in ten get an address that is a multiple of 4
(the model has no result elsewhere). A `vldr` relative to the PC reads
code memory: `fp_literal` gives the word, which may lie over the
instruction itself, to the emulator (`code_reads`) and to the model (a
memory word on the input line).

```sh
$PY armdiff.py enum --out $OUT
$PY armdiff.py run  --out $OUT --seed 20261129 --only vldr,vstr,vmovi
$PY armdiff.py selftest --out $OUT --scale 0.25 --mutants 18,19,20
$PY armqemu.py instr --out $OUT --per-form 1500 --only vldr,vstr,vmovi
```

- Unicorn: 301,800 states; no state of the classes N (265,441), U (9,144)
  and P (12,037) differs. 14,568 of them are `model-none`, each a `vldr`
  or `vstr` at an address that is not a multiple of 4. Class F (15,178)
  differs as for `vpush` and `vpop` (1,881 in CONTROL with ASPEN clear;
  8,527 `model-none`).
- Self-test, mutants 18 to 20 only (`vldr` four bytes further, `vstr` of
  the neighbouring register, `vmov` without the sign): each killed; the
  model itself differs on none of the same states. Mutants 1 to 17 were
  not run again.
- QEMU: 9,267 states; classes N (4,413), H (428) and F (4,426) have no
  difference. 164 states are `model-none`, each an unaligned `vldr` or
  `vstr`, and on each QEMU takes a fault (the handler is lost and set up
  again: 41 and 51 in class N, 32 and 40 in class F). The emulator ended
  itself on 183 states, each such an unaligned access.
