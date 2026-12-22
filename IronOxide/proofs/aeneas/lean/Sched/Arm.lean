import Mathlib.Tactic

/-! # Armv7-M: the instructions of the entry stubs (2026-11-26)

A formal semantics of the Thumb instructions the Kernel's assembly stubs
use (`crates/rsk-kernel/src/arch/cm4/unsafe_module/stubs.rs`), written
from the Armv7-M Architecture Reference Manual (DDI 0403): the encodings
of chapter A7 as a decoder from halfwords (`decode16`, `decode32`), the
operation pseudocode of each instruction as a function on a processor
state (`eff`), conditional execution and the IT block (A7.3, `execI`), and
one step of the machine from a code memory (`step`).

`Sched/StubCode.lean` holds the stubs' machine code and proves what each
halfword decodes to; `Sched/StubRefine.lean` proves that the machine
running that code does what the stub model of `Sched/StubModel.lean` says.

What is modelled, and how far:

- The stubs run in Handler mode, privileged, so SP is SP_main (B1.4.1),
  `cps` and `msr` are permitted, and CONTROL.SPSEL reads as zero and
  ignores writes (B1.4.4).
- Data memory is bytes, little-endian (`rdw`, `wrw`); an access the manual
  makes with `MemA` (the multiple loads and stores) at an address that is
  not a multiple of 4 has no result here (`none`): the hardware raises a
  UsageFault.
- The floating-point extension is present and enabled. An FP instruction
  runs `ExecuteFPCheck` (A2.5, B1.5.7): with lazy state preservation
  active (`lspact`) it has no result here; with FPCCR.ASPEN set (`aspen`)
  it sets CONTROL.FPCA. FPSCR is in the state since 2026-12-10, for the
  one instruction that writes it (`vmsr`, with `vmov` to a doubleword
  register: the clears of the two stubs that start or resume a Job,
  requirement R16.11). Not modelled: when `ExecuteFPCheck` sets
  CONTROL.FPCA it also loads FPSCR from FPDSCR (B1.5.7; by my reading of
  the manual its control bits AHP, DN, FZ and RMode, which I could not
  check against the text on 2026-12-10; Unicorn and QEMU's Cortex-M4 load
  the whole register); `fpCheck` leaves FPSCR. So what this file says of
  FPSCR after a floating-point instruction other than `vmsr` is not the
  processor's when that instruction was the first of its context. The
  statements that use FPSCR (`Sched/StartClean.lean`) are of the state
  after a `vmsr` that follows sixteen floating-point instructions.
- `cpsid f` sets FAULTMASK only when the execution priority is above -1
  (B5.2.1): `hfnmi` says a HardFault or an NMI is active.
- Code is read from a memory of its own (`code`), which no store changes:
  the stubs lie in flash.
- `bx` only loads the PC. In Handler mode a value of 0xFxxxxxxx is an
  exception return (B1.5.8), which is the exception model's, not this
  file's.

What is not modelled: every instruction and every encoding the stubs do
not use (the decoders answer `none`), modified immediates other than a
plain byte, exceptions taken between instructions, timing, and the bus.
The semantics is a transcription of the manual by hand; it has not been
compared with a reference model of the architecture.
Since 2026-11-29 it is compared with two emulators (Unicorn and QEMU's
Cortex-M4) by a test run by hand, `proofs/aeneas/diff`; the three
disagreements that test found were corrected on 2026-11-30 (SP written
through `spWr`, and two rules of `Sched/ArmExc.lean`).

The decoders, though, were compared with LLVM's disassembler (2026-11-26):
every 16-bit halfword `decode16` accepts and a sweep of the 32-bit
encodings `decode32` accepts, each disassembled by `llvm-objdump` and read
as the same instruction with the same operands. The first comparison
found encodings accepted here that the manual gives as UNPREDICTABLE or
reserved (a `push` or `pop` of no register, the 32-bit forms of one
register, `cps` with neither flag, `it` with the condition 1111, special
registers `eff` has no case for, `dsb` and `isb` with an option other
than SY); the decoders refuse them now. The comparison was run by a
script that is not kept. -/

namespace Arm

abbrev W := BitVec 32

/-! ## Memory -/

/-- The word at `a`, least significant byte first. -/
def rdw (mem : W → BitVec 8) (a : W) : W :=
  BitVec.ofNat 32 ((mem a).toNat + 256 * (mem (a + 1)).toNat + 65536 * (mem (a + 2)).toNat +
    16777216 * (mem (a + 3)).toNat)

/-- The memory with the word `v` stored at `a`. -/
def wrw (mem : W → BitVec 8) (a v : W) : W → BitVec 8 := fun x =>
  if x = a then BitVec.ofNat 8 v.toNat
  else if x = a + 1 then BitVec.ofNat 8 (v.toNat / 256)
  else if x = a + 2 then BitVec.ofNat 8 (v.toNat / 65536)
  else if x = a + 3 then BitVec.ofNat 8 (v.toNat / 16777216)
  else mem x

/-- The memory with the words `vs` stored from `a` upward. -/
def wrws (mem : W → BitVec 8) (a : W) : List W → W → BitVec 8
  | [] => mem
  | v :: vs => wrws (wrw mem a v) (a + 4) vs

/-! ## The processor state -/

structure St where
  /-- R0 to R12. -/
  r : Nat → W
  /-- SP_main: the stack pointer of Handler mode. -/
  sp : W
  lr : W
  /-- The address of the instruction to execute. -/
  pc : W
  /-- SP_process. -/
  psp : W
  n : Bool
  z : Bool
  c : Bool
  v : Bool
  /-- ITSTATE (EPSR.IT). -/
  it : BitVec 8
  primask : Bool
  faultmask : Bool
  /-- CONTROL: nPRIV (bit 0), SPSEL (bit 1), FPCA (bit 2). -/
  control : W
  ipsr : W
  /-- S0 to S31. -/
  s : Nat → W
  /-- FPSCR. -/
  fpscr : W
  mem : W → BitVec 8
  /-- A HardFault or an NMI is active: the execution priority is -1 or below. -/
  hfnmi : Bool
  /-- FPCCR.LSPACT: lazy floating-point state preservation is active. -/
  lspact : Bool
  /-- FPCCR.ASPEN. -/
  aspen : Bool

/-- R[n] as an instruction reads it: R13 is SP, R14 is LR, R15 reads as the
instruction's address plus 4. -/
def getR (s : St) (n : Nat) : W :=
  if n = 13 then s.sp else if n = 14 then s.lr else if n = 15 then s.pc + 4 else s.r n

/-- R[n] written (not the PC). Bits 1 and 0 of SP are always zero. -/
def setR (s : St) (n : Nat) (v : W) : St :=
  if n = 13 then { s with sp := v &&& ~~~3#32 }
  else if n = 14 then { s with lr := v }
  else { s with r := Function.update s.r n v }

/-- SP written by an instruction that computes it from an immediate: bits 1
and 0 of SP ignore the write (B1.4.1, RAZ/WI), so the value's two low bits
are dropped and SP's own are kept. From an SP that is a multiple of 4,
which is every SP the processor holds, this is `v` with bits 1 and 0
cleared, as `setR` writes it (2026-11-30: until then these rules wrote `v`
as it was, which QEMU's Cortex-M4 contradicted for an immediate that is
not a multiple of 4). -/
def spWr (old v : W) : W := BitVec.ofNat 32 (v.toNat / 4 * 4 + old.toNat % 4)

/-! ## The instructions the stubs use -/

/-- The width of a load or a store: a byte, a halfword, a word. -/
inductive Sz where
  | b | h | w
  deriving DecidableEq, Repr

/-- `MemU[a, size]` zero-extended, least significant byte first. -/
def rdn (mem : W → BitVec 8) (a : W) : Sz → W
  | .b => BitVec.ofNat 32 (mem a).toNat
  | .h => BitVec.ofNat 32 ((mem a).toNat + 256 * (mem (a + 1)).toNat)
  | .w => rdw mem a

/-- The memory with the low `size` bytes of `v` stored at `a`. -/
def wrn (mem : W → BitVec 8) (a v : W) : Sz → W → BitVec 8
  | .b => fun x => if x = a then BitVec.ofNat 8 v.toNat else mem x
  | .h => fun x =>
    if x = a then BitVec.ofNat 8 v.toNat
    else if x = a + 1 then BitVec.ofNat 8 (v.toNat / 256)
    else mem x
  | .w => wrw mem a v

/-- The arithmetic and logic operations of the data-processing forms. -/
inductive Alu where
  | and | bic | orr | orn | eor | add | adc | sbc | sub | rsb | mul
  deriving DecidableEq, Repr

/-- When a form writes the flags: never, always, or (the 16-bit forms)
outside an IT block only. -/
inductive Sf where
  | no | yes | notIT
  deriving DecidableEq, Repr

def Sf.sets (f : Sf) (it : BitVec 8) : Bool :=
  match f with
  | .no => false
  | .yes => true
  | .notIT => decide (it.toNat % 16 = 0)

/-- The second operand of a data-processing form. -/
inductive Src where
  /-- A constant, and the carry out of its expansion (`none`: the carry
  flag as it is; A5.3.2, `ThumbExpandImm_C`). -/
  | imm (v : W) (c : Option Bool)
  /-- A register shifted by a constant (A7.4.2, `DecodeImmShift`): type 0
  LSL, 1 LSR, 2 ASR, 3 ROR, 4 RRX. -/
  | reg (rm ty n : Nat)
  deriving DecidableEq, Repr

/-- `AddWithCarry` (A2.2.1): the result, the carry out, the overflow. -/
def addC (x y : W) (c : Bool) : W × Bool × Bool :=
  let u := x.toNat + y.toNat + (if c then 1 else 0)
  let r := BitVec.ofNat 32 u
  (r, decide (4294967296 ≤ u), decide (x.msb = y.msb ∧ r.msb ≠ x.msb))

/-- `Shift_C` (A2.2.1) for the amounts `DecodeImmShift` gives (0 to 31 for
LSL and ROR, 1 to 32 for LSR and ASR, 1 for RRX): the result and the carry
out. -/
def shiftC (v : W) (ty n : Nat) (cin : Bool) : W × Bool :=
  if n = 0 then (v, cin)
  else if ty = 0 then (v <<< n, v.getLsbD (32 - n))
  else if ty = 1 then (v >>> n, v.getLsbD (n - 1))
  else if ty = 2 then (v.sshiftRight n, v.getLsbD (min (n - 1) 31))
  else if ty = 3 then (v.rotateRight n, (v.rotateRight n).msb)
  else ((v >>> 1) ||| (if cin then 0x80000000#32 else 0#32), v.getLsbD 0)

/-- A data-processing operation on `x` and the operand `y`: the result, the
carry and the overflow. `cin` is the carry flag, `shc` the carry out of the
operand's expansion or shift, `v` the overflow flag (kept by the logical
operations and the multiplication, which also keeps the carry flag). -/
def aluRun (f : Alu) (x y : W) (cin shc v : Bool) : W × Bool × Bool :=
  match f with
  | .and => (x &&& y, shc, v)
  | .bic => (x &&& ~~~y, shc, v)
  | .orr => (x ||| y, shc, v)
  | .orn => (x ||| ~~~y, shc, v)
  | .eor => (x ^^^ y, shc, v)
  | .add => addC x y false
  | .adc => addC x y cin
  | .sbc => addC x (~~~y) cin
  | .sub => addC x (~~~y) true
  | .rsb => addC (~~~x) y true
  | .mul => (x * y, cin, v)

/-- `Shift_C` for an amount taken from a register (its low byte, 0 to
255; A7.7.68, A7.7.70, A7.7.10, A7.7.116): nothing for 0; for LSL and LSR
zero beyond 32, with the carry clear; for ASR the sign beyond 31; for ROR
the amount modulo 32, the carry the result's top bit. -/
def shiftRg (v : W) (ty n : Nat) (cin : Bool) : W × Bool :=
  if n = 0 then (v, cin)
  else if ty = 0 then (if n ≤ 32 then shiftC v 0 n cin else (0#32, false))
  else if ty = 1 then (if n ≤ 32 then shiftC v 1 n cin else (0#32, false))
  else if ty = 2 then shiftC v 2 (min n 32) cin
  else if n % 32 = 0 then (v, v.msb)
  else shiftC v 3 (n % 32) cin

/-- A loaded byte or halfword sign-extended; a word as it is. -/
def sx (v : W) : Sz → W
  | .b => (v.setWidth 8).signExtend 32
  | .h => (v.setWidth 16).signExtend 32
  | .w => v

/-- A floating-point data move of a single-precision register (2026-12-22;
audit of 2026-12-20, M5): no arithmetic, no flags of FPSCR.
`ld d rn off` is `vldr s<d>, [rn, #off]` (`rn` 15: a literal, at the
word-aligned PC); `st d rn off` is `vstr s<d>, [rn, #off]`; `imm d v` is
`vmov.f32 s<d>, #<constant>`, `v` the constant's 32 bits. -/
inductive FpMove where
  | ld (d rn : Nat) (off : W)
  | st (d rn : Nat) (off : W)
  | imm (d : Nat) (v : W)
  deriving DecidableEq, Repr

/-- An ordinary operation (2026-12-21; audit of 2026-12-20, M5): an
instruction of compiled code that writes one core register other than SP
and the PC, or memory, reads no PC, writes no flag and goes to the next
address. No stub contains one; the forms are here so that the machine-run
theorem of the Link_Checker's stack bound (`Tools/LinkItRun.lean`,
`mrun_within_frame`) covers runs through them. The operation of every
form is one function (`Op.run`), so that what the proofs need of a form
(SP, the PC, the masks) is proven once. Not compared with an emulator, as
the stubs' forms were. Since the second batch of that day a form may
write the flags too (`alu`), and the forms were compared with Unicorn
(`proofs/aeneas/diff`). -/
inductive Op where
  /-- `movw rd, #imm16` (MOV immediate, encoding T3: no flags). -/
  | movw (rd : Nat) (imm : W)
  /-- `movt rd, #imm16`: the upper halfword of `rd`. -/
  | movt (rd : Nat) (imm : W)
  /-- `ldr`/`ldrh`/`ldrb rt, [rn, #off]`, zero-extended. -/
  | ld (z : Sz) (rt rn : Nat) (off : W)
  /-- `str`/`strh`/`strb rt, [rn, #off]`. -/
  | st (z : Sz) (rt rn : Nat) (off : W)
  /-- `sxtb`, `sxth`, `uxtb`, `uxth rd, rm` (no rotation). -/
  | ext (signed byte : Bool) (rd rm : Nat)
  /-- `add rd, rm` (ADD register, encoding T2: no flags). -/
  | addr (rd rm : Nat)
  /-- A data-processing form: `rd` (none: a comparison, flags only) from
  `rn` (none: zero, for `mov`, `mvn` and the shifts) and the operand. -/
  | alu (f : Alu) (sf : Sf) (rd rn : Option Nat) (src : Src)
  /-- `ldrd rt, rt2, [rn, #off]`. -/
  | ld2 (rt rt2 rn : Nat) (off : W)
  /-- `strd rt, rt2, [rn, #off]`. -/
  | st2 (rt rt2 rn : Nat) (off : W)
  /-- The kinds from here on are the third batch of 2026-12-21.
  A load with a register index: `ldr`, `ldrh`, `ldrb`, `ldrsh`,
  `ldrsb rt, [rn, rm, lsl #sh]`. -/
  | ldx (z : Sz) (signed : Bool) (rt rn rm sh : Nat)
  /-- `str`, `strh`, `strb rt, [rn, rm, lsl #sh]`. -/
  | stx (z : Sz) (rt rn rm sh : Nat)
  /-- `ldrsb`, `ldrsh rt, [rn, #off]`. -/
  | lds (z : Sz) (rt rn : Nat) (off : W)
  /-- A load with writeback of the base register (not SP): the address is
  `rn + off` (`pre`) or `rn`, and `rn` becomes `rn + off`. -/
  | ldw (z : Sz) (signed pre : Bool) (rt rn : Nat) (off : W)
  /-- A store with writeback of the base register (not SP). -/
  | stw (z : Sz) (pre : Bool) (rt rn : Nat) (off : W)
  /-- A shift by a register: `lsl`, `lsr`, `asr`, `ror rd, rn, rm`. -/
  | shr (ty : Nat) (sf : Sf) (rd rn rm : Nat)
  /-- `sxtb`, `sxth`, `uxtb`, `uxth rd, rm, ror #8·rot`, and with `rn` the
  forms that add it (`sxtab`, `sxtah`, `uxtab`, `uxtah`). -/
  | extr (signed byte : Bool) (rd rm rot : Nat) (rn : Option Nat)
  /-- `ubfx`, `sbfx rd, rn, #lsb, #width`. -/
  | bfx (signed : Bool) (rd rn lsb width : Nat)
  /-- `bfi rd, rn, #lsb, #width`; without `rn`, `bfc`. -/
  | bfi (rd : Nat) (rn : Option Nat) (lsb width : Nat)
  /-- `mla rd, rn, rm, ra`; with `sub`, `mls`. -/
  | mla (sub : Bool) (rd rn rm ra : Nat)
  /-- `udiv`, `sdiv rd, rn, rm` (a division by zero gives zero: the trap
  of CCR.DIV_0_TRP is not modelled). -/
  | div (signed : Bool) (rd rn rm : Nat)
  /-- `umull`, `smull rdlo, rdhi, rn, rm`. -/
  | mull (signed : Bool) (rdlo rdhi rn rm : Nat)
  /-- `adr rd, <label>`: the word-aligned PC plus the offset. -/
  | adr (rd : Nat) (off : W)
  /-- `ldm rn, {regs}` (increment after; no SP, no PC), with writeback of
  `rn` or not. -/
  | ldm (rn regs : Nat) (wb : Bool)
  /-- `stm rn, {regs}` (increment after; no SP, no PC). -/
  | stm (rn regs : Nat) (wb : Bool)
  /-- The kinds from here on are the fourth batch of 2026-12-21.
  `clz rd, rm`. -/
  | clz (rd rm : Nat)
  /-- `uxtb16 rd, rm, ror #8·rot`. -/
  | ub16 (rd rm rot : Nat)
  /-- `umlal`, `smlal rdlo, rdhi, rn, rm`. -/
  | mlal (signed : Bool) (rdlo rdhi rn rm : Nat)
  /-- `pkhbt rd, rn, rm, lsl #sh`; with `tb`, `pkhtb rd, rn, rm, asr #sh`
  (`sh` from 1 to 32). -/
  | pkh (tb : Bool) (rd rn rm sh : Nat)
  /-- `nop` and `wfi`: nothing changes (that the processor may wait at
  `wfi` for an event is not modelled; an exception taken there is the
  exception model's, as between any two instructions). -/
  | hint
  /-- `ldr rt, <label>` in 16 bits: the word at the word-aligned PC plus
  the offset. -/
  | ldl (rt : Nat) (off : W)
  deriving DecidableEq, Repr

/-- The registers of an ordinary operation are ones its form allows: no
register written is SP or the PC, and none read is the PC (a store of SP
is left out with them: UNPREDICTABLE for the byte and halfword forms). -/
def Op.ok : Op → Bool
  | .movw rd _ => decide (rd ≠ 13 ∧ rd ≠ 15)
  | .movt rd _ => decide (rd ≠ 13 ∧ rd ≠ 15)
  | .ld _ rt rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 15)
  | .st _ rt rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 15)
  | .ext _ _ rd rm => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .addr rd rm => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rm ≠ 15)
  | .alu _ _ rd rn src =>
    (match rd with | some d => decide (d ≠ 13 ∧ d ≠ 15) | none => true) &&
    (match rn with | some n => decide (n ≠ 15) | none => true) &&
    (match src with | .reg rm _ _ => decide (rm ≠ 15) | .imm _ _ => true)
  | .ld2 rt rt2 rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rt2 ≠ 13 ∧ rt2 ≠ 15 ∧ rt ≠ rt2 ∧ rn ≠ 15)
  | .st2 rt rt2 rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rt2 ≠ 13 ∧ rt2 ≠ 15 ∧ rn ≠ 15)
  | .ldx _ _ rt rn rm _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .stx _ rt rn rm _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .lds _ rt rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 15)
  | .ldw _ _ _ rt rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rt ≠ rn)
  | .stw _ _ rt rn _ => decide (rt ≠ 13 ∧ rt ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rt ≠ rn)
  | .shr _ _ rd rn rm => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .extr _ _ rd rm _ rn =>
    decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15) &&
    (match rn with | some n => decide (n ≠ 13 ∧ n ≠ 15) | none => true)
  | .bfx _ rd rn lsb width =>
    decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ 1 ≤ width ∧ lsb + width ≤ 32)
  | .bfi rd rn lsb width =>
    decide (rd ≠ 13 ∧ rd ≠ 15 ∧ 1 ≤ width ∧ lsb + width ≤ 32) &&
    (match rn with | some n => decide (n ≠ 13 ∧ n ≠ 15) | none => true)
  | .mla _ rd rn rm ra =>
    decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15 ∧ ra ≠ 13 ∧ ra ≠ 15)
  | .div _ rd rn rm => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .mull _ rdlo rdhi rn rm =>
    decide (rdlo ≠ 13 ∧ rdlo ≠ 15 ∧ rdhi ≠ 13 ∧ rdhi ≠ 15 ∧ rdlo ≠ rdhi ∧
      rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .adr rd _ => decide (rd ≠ 13 ∧ rd ≠ 15)
  | .ldm rn regs wb =>
    decide (rn ≠ 13 ∧ rn ≠ 15 ∧ regs < 32768 ∧ regs / 8192 % 2 = 0 ∧ regs ≠ 0 ∧
      (wb = true → regs / 2 ^ rn % 2 = 0))
  | .stm rn regs wb =>
    decide (rn ≠ 13 ∧ rn ≠ 15 ∧ regs < 32768 ∧ regs / 8192 % 2 = 0 ∧ regs ≠ 0 ∧
      (wb = true → regs / 2 ^ rn % 2 = 0))
  | .clz rd rm => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .ub16 rd rm _ => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .mlal _ rdlo rdhi rn rm =>
    decide (rdlo ≠ 13 ∧ rdlo ≠ 15 ∧ rdhi ≠ 13 ∧ rdhi ≠ 15 ∧ rdlo ≠ rdhi ∧
      rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .pkh _ rd rn rm _ => decide (rd ≠ 13 ∧ rd ≠ 15 ∧ rn ≠ 13 ∧ rn ≠ 15 ∧ rm ≠ 13 ∧ rm ≠ 15)
  | .hint => true
  | .ldl rt _ => decide (rt ≠ 13 ∧ rt ≠ 15)

inductive Instr where
  /-- `cpsid`/`cpsie` with the I and F flags. -/
  | cps (disable i f : Bool)
  /-- `push` of the registers of the mask (bit n is Rn; LR is bit 14). -/
  | push (regs : Nat)
  /-- `pop` of the registers of the mask (no PC). -/
  | pop (regs : Nat)
  /-- `tst rn, #imm`, the immediate a plain byte. -/
  | tst (rn : Nat) (imm : W)
  /-- `it` with its first condition and mask. -/
  | it (firstcond mask : Nat)
  /-- `vpush` of `regs` single-precision registers from S`d`. -/
  | vpush (d regs : Nat)
  /-- `vpop`. -/
  | vpop (d regs : Nat)
  /-- `mrs rd, <special register>`. -/
  | mrs (rd sysm : Nat)
  /-- `msr <special register>, rn`. -/
  | msr (sysm rn : Nat)
  /-- `mov rd, rm` (encoding T1: no flags). -/
  | movr (rd rm : Nat)
  /-- `movs rd, #imm8` (encoding T1: flags outside an IT block only). -/
  | movi (rd : Nat) (imm : W)
  /-- `sub sp, sp, #imm`. -/
  | subsp (imm : W)
  /-- `add sp, sp, #imm`. -/
  | addsp (imm : W)
  /-- `add rd, sp, #imm`. -/
  | addrsp (rd : Nat) (imm : W)
  /-- `str rt, [sp, #imm]`. -/
  | strsp (rt : Nat) (imm : W)
  /-- `ldr rt, [sp, #imm]`. -/
  | ldrsp (rt : Nat) (imm : W)
  /-- `cmp rn, #imm`, the immediate a plain byte. -/
  | cmpi (rn : Nat) (imm : W)
  | dsb
  | isb
  /-- `b` to the instruction's address plus 4 plus `off`. -/
  | b (off : W)
  /-- `b<cond>` (encoding T1, outside an IT block). -/
  | bcond (cond : Nat) (off : W)
  /-- `cbz`/`cbnz`. -/
  | cbz (nonzero : Bool) (rn : Nat) (off : W)
  /-- `bl`. -/
  | bl (off : W)
  /-- `bx rm`. -/
  | bx (rm : Nat)
  /-- `tbb [pc, rm]`; with `half`, `tbh [pc, rm, lsl #1]` (the fourth batch
  of 2026-12-21): a branch forward by twice the entry of the table that
  follows the instruction. -/
  | tb (rm : Nat) (half : Bool)
  /-- `subs sp, sp, #imm` (the flags written). The five forms from here on
  were added on 2026-11-27 for the Link_Checker's decoder
  (`Tools/LinkThumbSpec.lean`); no stub contains one. -/
  | subspS (imm : W)
  /-- `adds sp, sp, #imm`. -/
  | addspS (imm : W)
  /-- `str rt, [sp, #-imm]!`: the store of one register below SP. -/
  | strpre (rt : Nat) (imm : W)
  /-- `ldr rt, [sp], #imm`: the load of one register from SP. -/
  | ldrpost (rt : Nat) (imm : W)
  /-- `strd rt, rt2, [sp, #-imm]!`. -/
  | strdpre (rt rt2 : Nat) (imm : W)
  /-- `pop` of the registers of the mask and the PC: a return. -/
  | poppc (regs : Nat)
  /-- `ldr pc, [sp], #imm`: a return. -/
  | ldrpc (imm : W)
  /-- `vmov dm, rt, rt2`: the doubleword register D`m` from two core
  registers (A7.7.243, to the extension register). This form and the next
  were added on 2026-12-10 for the clears of the stubs (R16.11). -/
  | vmovd (m rt rt2 : Nat)
  /-- `vmsr fpscr, rt` (A7.7.247). -/
  | vmsr (rt : Nat)
  /-- A floating-point data move (2026-12-22): see `FpMove`. -/
  | fpm (m : FpMove)
  /-- An ordinary operation (2026-12-21): see `Op`. -/
  | op (o : Op)
  deriving DecidableEq, Repr

/-! ## The decoders (chapter A7, by encoding) -/

/-- The registers of a mask, lowest first: R0 to R12 and LR. -/
def maskRegs (regs : Nat) : List Nat :=
  (List.range 15).filter fun i => regs / 2 ^ i % 2 = 1

/-- The first halfword of a 32-bit instruction: bits 15 to 11 are 0b11101,
0b11110 or 0b11111 (A5.1). -/
def is32 (h : Nat) : Bool := decide (29 ≤ h / 2048)

/-- The offset of `bl` and of `b.w` (encoding T4): `SignExtend(S:I1:I2:imm10:imm11:'0')`
with `I1 = NOT(J1 EOR S)`, `I2 = NOT(J2 EOR S)` (A7.7.18, A7.7.12). -/
def brOff (h1 h2 : Nat) : W :=
  let s := h1 / 1024 % 2
  let i1 := if h2 / 8192 % 2 = s then 1 else 0
  let i2 := if h2 / 2048 % 2 = s then 1 else 0
  BitVec.ofNat 32 (s * (4294967296 - 16777216) + i1 * 8388608 + i2 * 4194304 +
    (h1 % 1024) * 4096 + (h2 % 2048) * 2)

/-- The offset of `b<cond>.w` (encoding T3):
`SignExtend(S:J2:J1:imm6:imm11:'0')` (A7.7.12). -/
def brOff3 (h1 h2 : Nat) : W :=
  BitVec.ofNat 32 ((h1 / 1024 % 2) * (4294967296 - 1048576) + (h2 / 2048 % 2) * 524288 +
    (h2 / 8192 % 2) * 262144 + (h1 % 64) * 4096 + (h2 % 2048) * 2)

/-- The 16-bit data-processing forms 0100 00 op Rm Rdn (A5.2.2); the
shifts by a register since the third batch of 2026-12-21. -/
def dp16 (op rdn rm : Nat) : Option Op :=
  let r := Src.reg rm 0 0
  if op = 0 then some (.alu .and .notIT (some rdn) (some rdn) r)
  else if op = 1 then some (.alu .eor .notIT (some rdn) (some rdn) r)
  else if op = 5 then some (.alu .adc .notIT (some rdn) (some rdn) r)
  else if op = 6 then some (.alu .sbc .notIT (some rdn) (some rdn) r)
  else if op = 8 then some (.alu .and .yes none (some rdn) r)
  -- RSB (immediate) T1: `rsbs rd, rn, #0`
  else if op = 9 then some (.alu .rsb .notIT (some rdn) (some rm) (.imm 0#32 none))
  else if op = 10 then some (.alu .sub .yes none (some rdn) r)
  else if op = 11 then some (.alu .add .yes none (some rdn) r)
  else if op = 12 then some (.alu .orr .notIT (some rdn) (some rdn) r)
  -- MUL T1: `muls rdm, rn, rdm`
  else if op = 13 then some (.alu .mul .notIT (some rdn) (some rm) (.reg rdn 0 0))
  else if op = 14 then some (.alu .bic .notIT (some rdn) (some rdn) r)
  else if op = 15 then some (.alu .orn .notIT (some rdn) none r)
  -- LSL, LSR, ASR, ROR (register) T1 (the third batch of 2026-12-21)
  else if op = 2 then some (.shr 0 .notIT rdn rdn rm)
  else if op = 3 then some (.shr 1 .notIT rdn rdn rm)
  else if op = 4 then some (.shr 2 .notIT rdn rdn rm)
  else if op = 7 then some (.shr 3 .notIT rdn rdn rm)
  else none

/-- A 16-bit instruction. -/
def decode16 (h : Nat) : Option Instr :=
  -- CPS (A7.7.29? B5.2.1): 1011 0110 011 im (0) (0) I F
  -- (neither flag is UNPREDICTABLE)
  if h / 32 = 0xB66 / 2 ∧ h / 4 % 4 = 0 ∧ (h / 2 % 2 = 1 ∨ h % 2 = 1) then
    some (.cps (h / 16 % 2 = 1) (h / 2 % 2 = 1) (h % 2 = 1))
  -- PUSH T1: 1011 010 M register_list, the list not empty
  else if h / 512 = 0x5A ∧ (h / 256 % 2) * 16384 + h % 256 ≠ 0 then some (.push ((h / 256 % 2) * 16384 + h % 256))
  -- IT: 1011 1111 firstcond mask, mask not 0000; firstcond 1111, and 1110
  -- with more than one instruction, are UNPREDICTABLE
  else if h / 256 = 0xBF ∧ h % 16 ≠ 0 ∧ h / 16 % 16 ≠ 15 ∧ (h / 16 % 16 = 14 → h % 16 = 8) then some (.it (h / 16 % 16) (h % 16))
  -- MOV (register) T1: 0100 0110 D Rm Rd
  else if h / 256 = 0x46 then
    let rd := (h / 128 % 2) * 8 + h % 8
    let rm := h / 8 % 16
    if rd = 15 ∨ rd = 13 ∨ rm = 15 then none else some (.movr rd rm)
  -- SUB (SP minus immediate) T1: 1011 0000 1 imm7
  else if h / 128 = 0x161 then some (.subsp (BitVec.ofNat 32 ((h % 128) * 4)))
  -- ADD (SP plus immediate) T2: 1011 0000 0 imm7
  else if h / 128 = 0x160 then some (.addsp (BitVec.ofNat 32 ((h % 128) * 4)))
  -- ADD (SP plus immediate) T1: 1010 1 Rd imm8
  else if h / 2048 = 0x15 then some (.addrsp (h / 256 % 8) (BitVec.ofNat 32 ((h % 256) * 4)))
  -- STR (immediate) T2: 1001 0 Rt imm8
  else if h / 2048 = 0x12 then some (.strsp (h / 256 % 8) (BitVec.ofNat 32 ((h % 256) * 4)))
  -- LDR (immediate) T2: 1001 1 Rt imm8
  else if h / 2048 = 0x13 then some (.ldrsp (h / 256 % 8) (BitVec.ofNat 32 ((h % 256) * 4)))
  -- MOV (immediate) T1: 0010 0 Rd imm8
  else if h / 2048 = 0x04 then some (.movi (h / 256 % 8) (BitVec.ofNat 32 (h % 256)))
  -- CBZ, CBNZ: 1011 op 0 i 1 imm5 Rn
  else if h / 4096 = 0xB ∧ h / 1024 % 2 = 0 ∧ h / 256 % 2 = 1 then
    some (.cbz (h / 2048 % 2 = 1) (h % 8)
      (BitVec.ofNat 32 ((h / 512 % 2) * 64 + (h / 8 % 32) * 2)))
  -- B T1: 1101 cond imm8, cond not 111x
  else if h / 4096 = 0xD ∧ h / 256 % 16 < 14 then
    let imm8 := h % 256
    some (.bcond (h / 256 % 16)
      (BitVec.ofNat 32 (if imm8 < 128 then imm8 * 2 else 4294967296 - 512 + imm8 * 2)))
  -- B T2: 1110 0 imm11
  else if h / 2048 = 0x1C then
    let imm11 := h % 2048
    some (.b (BitVec.ofNat 32 (if imm11 < 1024 then imm11 * 2 else 4294967296 - 4096 + imm11 * 2)))
  -- BX: 0100 0111 0 Rm (000)
  else if h / 128 = 0x8E ∧ h % 8 = 0 then
    if h / 8 % 16 = 15 then none else some (.bx (h / 8 % 16))
  -- POP T1 without the PC: 1011 110 0 register_list, the list not empty.
  -- Added on 2026-11-27 for the Link_Checker's decoder
  -- (`Tools/LinkThumbSpec.lean`); no stub contains one.
  else if h / 512 = 0x5E ∧ h / 256 % 2 = 0 ∧ h % 256 ≠ 0 then some (.pop (h % 256))
  -- POP T1 with the PC: 1011 110 1 register_list (the list may be empty)
  else if h / 512 = 0x5E ∧ h / 256 % 2 = 1 then some (.poppc (h % 256))
  -- The forms below were added on 2026-12-21 (audit of 2026-12-20, M5) for
  -- the machine-run theorem of the Link_Checker's stack bound; no stub
  -- contains one.
  -- CMP (immediate) T1: 0010 1 Rn imm8
  else if h / 2048 = 0x05 then some (.cmpi (h / 256 % 8) (BitVec.ofNat 32 (h % 256)))
  -- STR (immediate) T1: 0110 0 imm5 Rn Rt
  else if h / 2048 = 0x0C then
    some (.op (.st .w (h % 8) (h / 8 % 8) (BitVec.ofNat 32 ((h / 64 % 32) * 4))))
  -- LDR (immediate) T1: 0110 1 imm5 Rn Rt
  else if h / 2048 = 0x0D then
    some (.op (.ld .w (h % 8) (h / 8 % 8) (BitVec.ofNat 32 ((h / 64 % 32) * 4))))
  -- STRB (immediate) T1: 0111 0 imm5 Rn Rt
  else if h / 2048 = 0x0E then
    some (.op (.st .b (h % 8) (h / 8 % 8) (BitVec.ofNat 32 (h / 64 % 32))))
  -- LDRB (immediate) T1: 0111 1 imm5 Rn Rt
  else if h / 2048 = 0x0F then
    some (.op (.ld .b (h % 8) (h / 8 % 8) (BitVec.ofNat 32 (h / 64 % 32))))
  -- STRH (immediate) T1: 1000 0 imm5 Rn Rt
  else if h / 2048 = 0x10 then
    some (.op (.st .h (h % 8) (h / 8 % 8) (BitVec.ofNat 32 ((h / 64 % 32) * 2))))
  -- LDRH (immediate) T1: 1000 1 imm5 Rn Rt
  else if h / 2048 = 0x11 then
    some (.op (.ld .h (h % 8) (h / 8 % 8) (BitVec.ofNat 32 ((h / 64 % 32) * 2))))
  -- SXTH, SXTB, UXTH, UXTB T1: 1011 0010 op Rm Rd (op 00, 01, 10, 11)
  else if h / 256 = 0xB2 then
    some (.op (.ext (decide (h / 128 % 2 = 0)) (decide (h / 64 % 2 = 1)) (h % 8) (h / 8 % 8)))
  -- ADD (register) T2: 0100 0100 DN Rm Rdn
  else if h / 256 = 0x44 then
    let rd := (h / 128 % 2) * 8 + h % 8
    let rm := h / 8 % 16
    if rd = 15 ∨ rd = 13 ∨ rm = 15 then none else some (.op (.addr rd rm))
  -- The second batch of 2026-12-21: the data-processing forms.
  -- MOV (register) T2 and LSL, LSR, ASR (immediate) T1: 000 op imm5 Rm Rd,
  -- op not 11 (`movs rd, rm` is the shift by nothing, and always sets flags)
  else if h / 8192 = 0 ∧ h / 2048 ≠ 3 then
    some (.op (.alu .orr (if h / 2048 = 0 ∧ h / 64 % 32 = 0 then .yes else .notIT) (some (h % 8)) none
      (.reg (h / 8 % 8) (h / 2048) (if h / 64 % 32 = 0 ∧ h / 2048 ≠ 0 then 32 else h / 64 % 32))))
  -- ADD, SUB (register) T1: 0001 10 op Rm Rn Rd; (immediate) T1: 0001 11 op imm3 Rn Rd
  else if h / 2048 = 3 then
    some (.op (.alu (if h / 512 % 2 = 0 then .add else .sub) .notIT (some (h % 8)) (some (h / 8 % 8))
      (if h / 1024 % 2 = 0 then .reg (h / 64 % 8) 0 0 else .imm (BitVec.ofNat 32 (h / 64 % 8)) none)))
  -- ADD, SUB (immediate) T2: 0011 op Rdn imm8
  else if h / 4096 = 3 then
    some (.op (.alu (if h / 2048 % 2 = 0 then .add else .sub) .notIT (some (h / 256 % 8))
      (some (h / 256 % 8)) (.imm (BitVec.ofNat 32 (h % 256)) none)))
  -- data processing: 0100 00 op Rm Rdn
  else if h / 1024 = 0x10 then (dp16 (h / 64 % 16) (h % 8) (h / 8 % 8)).map .op
  -- CMP (register) T2: 0100 0101 N Rm Rn, not both registers low
  else if h / 256 = 0x45 then
    let rn := (h / 128 % 2) * 8 + h % 8
    let rm := h / 8 % 16
    if (rn < 8 ∧ rm < 8) ∨ rn = 15 ∨ rm = 15 then none
    else some (.op (.alu .sub .yes none (some rn) (.reg rm 0 0)))
  -- The third batch of 2026-12-21.
  -- STR, STRH, STRB, LDRSB, LDR, LDRH, LDRB, LDRSH (register) T1:
  -- 0101 op Rm Rn Rt (op 000 to 111 in that order)
  else if h / 4096 = 5 then
    let rt := h % 8
    let rn := h / 8 % 8
    let rm := h / 64 % 8
    let op := h / 512 % 8
    some (.op (if op = 0 then .stx .w rt rn rm 0 else if op = 1 then .stx .h rt rn rm 0
      else if op = 2 then .stx .b rt rn rm 0 else if op = 3 then .ldx .b true rt rn rm 0
      else if op = 4 then .ldx .w false rt rn rm 0 else if op = 5 then .ldx .h false rt rn rm 0
      else if op = 6 then .ldx .b false rt rn rm 0 else .ldx .h true rt rn rm 0))
  -- ADR T1: 1010 0 Rd imm8
  else if h / 2048 = 0x14 then some (.op (.adr (h / 256 % 8) (BitVec.ofNat 32 ((h % 256) * 4))))
  -- STM T1: 1100 0 Rn register_list (writeback always; Rn in the list is
  -- not decoded: UNKNOWN is stored unless it is the lowest)
  else if h / 2048 = 0x18 then
    if h % 256 = 0 ∨ h % 256 / 2 ^ (h / 256 % 8) % 2 = 1 then none
    else some (.op (.stm (h / 256 % 8) (h % 256) true))
  -- LDM T1: 1100 1 Rn register_list (writeback unless Rn is in the list)
  else if h / 2048 = 0x19 then
    if h % 256 = 0 then none
    else some (.op (.ldm (h / 256 % 8) (h % 256) (decide (h % 256 / 2 ^ (h / 256 % 8) % 2 = 0))))
  -- The fourth batch of 2026-12-21.
  -- NOP T1 (1011 1111 0000 0000), WFI T1 (1011 1111 0011 0000)
  else if h = 0xBF00 ∨ h = 0xBF30 then some (.op .hint)
  -- LDR (literal) T1: 0100 1 Rt imm8
  else if h / 2048 = 9 then some (.op (.ldl (h / 256 % 8) (BitVec.ofNat 32 ((h % 256) * 4))))
  else none

/-- A modified immediate constant that is a plain byte: `i:imm3` is 0000
(A5.3.2), so the value is `imm8` and the carry flag is not changed. -/
def plainImm (h1 h2 : Nat) : Option W :=
  if h1 / 1024 % 2 = 0 ∧ h2 / 4096 % 8 = 0 then some (BitVec.ofNat 32 (h2 % 256)) else none

/-- `ThumbExpandImm` (A5.3.2) of the 12 bits `i:imm3:imm8`: the byte, or
the byte in two or four places, when the top two bits are 00 (UNPREDICTABLE
with a zero byte in the repeated forms); otherwise the 8 bits `'1':imm7`
rotated right by the top five bits. -/
def expandImm (imm12 : Nat) : Option W :=
  if imm12 / 1024 % 4 = 0 then
    if imm12 / 256 % 4 = 0 then some (BitVec.ofNat 32 (imm12 % 256))
    else if imm12 % 256 = 0 then none
    else if imm12 / 256 % 4 = 1 then some (BitVec.ofNat 32 (imm12 % 256 * 65536 + imm12 % 256))
    else if imm12 / 256 % 4 = 2 then
      some (BitVec.ofNat 32 (imm12 % 256 * 16777216 + imm12 % 256 * 256))
    else some (BitVec.ofNat 32 (imm12 % 256 * 16777216 + imm12 % 256 * 65536 + imm12 % 256 * 256 + imm12 % 256))
  else some ((BitVec.ofNat 32 (128 + imm12 % 128)).rotateRight (imm12 / 128 % 32))

/-- The 12 bits `i:imm3:imm8` of a data-processing instruction with an
immediate. -/
def imm12Of (h1 h2 : Nat) : Nat := (h1 / 1024 % 2) * 2048 + (h2 / 4096 % 8) * 256 + h2 % 256

/-- The operation of the four bits `op` of a 32-bit data-processing form
(A5.3.1, A5.3.11). -/
def aluOf (op : Nat) : Option Alu :=
  if op = 0 then some .and else if op = 1 then some .bic else if op = 2 then some .orr
  else if op = 3 then some .orn else if op = 4 then some .eor else if op = 8 then some .add
  else if op = 10 then some .adc else if op = 11 then some .sbc else if op = 13 then some .sub
  else if op = 14 then some .rsb else none

/-- The registers of a 32-bit data-processing form with the operand `src`:
a comparison where Rd is 1111 with S (`tst`, `teq`, `cmn`, `cmp`); `mov`
and `mvn` where Rn is 1111; SP as Rn for `add` and `sub` only. -/
def dpForm (op : Nat) (s : Bool) (rd rn : Nat) (src : Src) : Option Op :=
  (aluOf op).bind fun f =>
    if rd = 15 then
      if s ∧ (op = 0 ∨ op = 4 ∨ op = 8 ∨ op = 13) ∧ rn ≠ 15 ∧ rn ≠ 13 then
        some (.alu f .yes none (some rn) src)
      else none
    else if rn = 15 then
      if op = 2 ∨ op = 3 then some (.alu f (if s then .yes else .no) (some rd) none src) else none
    else if rn = 13 ∧ ¬ (op = 8 ∨ op = 13) then none
    else some (.alu f (if s then .yes else .no) (some rd) (some rn) src)

/-- A 32-bit data-processing form with a modified immediate constant:
11110 i 0 op S Rn | 0 imm3 Rd imm8. -/
def dpImm (h1 h2 : Nat) : Option Op :=
  (expandImm (imm12Of h1 h2)).bind fun v =>
    dpForm (h1 / 32 % 16) (decide (h1 / 16 % 2 = 1)) (h2 / 256 % 16) (h1 % 16)
      (.imm v (if imm12Of h1 h2 / 1024 % 4 = 0 then none else some v.msb))

/-- A 32-bit data-processing form with a shifted register:
1110 101 op S Rn | (0) imm3 Rd imm2 type Rm. -/
def dpReg (h1 h2 : Nat) : Option Op :=
  let rm := h2 % 16
  let ty := h2 / 16 % 4
  let imm5 := (h2 / 4096 % 8) * 4 + h2 / 64 % 4
  if rm = 13 ∨ rm = 15 then none
  -- PKHBT, PKHTB T1 (the fourth batch of 2026-12-21):
  -- 1110 1010 110 (0) Rn | (0) imm3 Rd imm2 tb (0) Rm
  else if h1 / 32 % 16 = 6 then
    if h1 / 16 % 2 = 1 ∨ ty % 2 = 1 ∨ h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h1 % 16 = 15 then none
    else if ty = 0 then
      (if imm5 = 0 then none else some (.pkh false (h2 / 256 % 16) (h1 % 16) rm imm5))
    else some (.pkh true (h2 / 256 % 16) (h1 % 16) rm (if imm5 = 0 then 32 else imm5))
  else
    dpForm (h1 / 32 % 16) (decide (h1 / 16 % 2 = 1)) (h2 / 256 % 16) (h1 % 16)
      (if ty = 0 then .reg rm 0 imm5
       else if ty = 1 then .reg rm 1 (if imm5 = 0 then 32 else imm5)
       else if ty = 2 then .reg rm 2 (if imm5 = 0 then 32 else imm5)
       else if imm5 = 0 then .reg rm 4 1
       else .reg rm 3 imm5)

/-- A 32-bit instruction, from its two halfwords. -/
def decode32 (h1 h2 : Nat) : Option Instr :=
  -- BL T1: 11110 S imm10 | 11 J1 1 J2 imm11
  if h1 / 2048 = 30 ∧ h2 / 16384 = 3 ∧ h2 / 4096 % 2 = 1 then some (.bl (brOff h1 h2))
  -- B T4: 11110 S imm10 | 10 J1 1 J2 imm11
  else if h1 / 2048 = 30 ∧ h2 / 16384 = 2 ∧ h2 / 4096 % 2 = 1 then some (.b (brOff h1 h2))
  -- PUSH T2: 1110 1001 0010 1101 | (0) M (0) register_list, two registers or more
  else if h1 = 0xE92D ∧ h2 / 32768 = 0 ∧ h2 / 8192 % 2 = 0 ∧ 2 ≤ (maskRegs h2).length then
    some (.push h2)
  -- POP T2: 1110 1000 1011 1101 | P M (0) register_list, no PC, two registers or more
  else if h1 = 0xE8BD ∧ h2 / 32768 = 0 ∧ h2 / 8192 % 2 = 0 ∧ 2 ≤ (maskRegs h2).length then
    some (.pop h2)
  -- TST (immediate) T1: 11110 i 0 0000 1 Rn | 0 imm3 1111 imm8
  else if h1 / 2048 = 30 ∧ h1 / 16 % 64 = 0x01 ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 15 then
    -- with a constant that is not a plain byte, the data-processing form
    -- (the fourth batch of 2026-12-21; until then refused)
    if (plainImm h1 h2).isSome then
      (plainImm h1 h2).bind fun imm => if h1 % 16 = 15 ∨ h1 % 16 = 13 then none else some (.tst (h1 % 16) imm)
    else (dpImm h1 h2).map .op
  -- CMP (immediate) T2: 11110 i 0 1101 1 Rn | 0 imm3 1111 imm8
  else if h1 / 2048 = 30 ∧ h1 / 16 % 64 = 0x1B ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 15 then
    if (plainImm h1 h2).isSome then
      (plainImm h1 h2).bind fun imm => if h1 % 16 = 15 then none else some (.cmpi (h1 % 16) imm)
    else (dpImm h1 h2).map .op
  -- VPUSH T2 (single precision): 1110 1101 0 D 10 1101 | Vd 1010 imm8
  else if h1 / 128 = 0x1DA ∧ h1 % 64 = 0x2D ∧ h2 / 256 % 16 = 10 then
    let d := (h2 / 4096) * 2 + h1 / 64 % 2
    let regs := h2 % 256
    if regs = 0 ∨ 32 < d + regs then none else some (.vpush d regs)
  -- VPOP T2 (single precision): 1110 1100 1 D 11 1101 | Vd 1010 imm8
  else if h1 / 128 = 0x1D9 ∧ h1 % 64 = 0x3D ∧ h2 / 256 % 16 = 10 then
    let d := (h2 / 4096) * 2 + h1 / 64 % 2
    let regs := h2 % 256
    if regs = 0 ∨ 32 < d + regs then none else some (.vpop d regs)
  -- MRS: 1111 0011 1110 1111 | 10 (0) 0 Rd SYSm
  else if h1 = 0xF3EF ∧ h2 / 4096 = 8 then
    -- IPSR, MSP, PSP, PRIMASK, CONTROL: the special registers `eff` has
    if h2 / 256 % 16 = 13 ∨ h2 / 256 % 16 = 15 ∨
        ¬ (h2 % 256 = 5 ∨ h2 % 256 = 8 ∨ h2 % 256 = 9 ∨ h2 % 256 = 16 ∨ h2 % 256 = 20) then none
    else some (.mrs (h2 / 256 % 16) (h2 % 256))
  -- MSR: 1111 0011 1000 Rn | 10 (0) 0 mask (0) (0) SYSm, mask 10
  else if h1 / 16 = 0xF38 ∧ h2 / 256 = 0x88 then
    -- PSP, CONTROL
    if h1 % 16 = 13 ∨ h1 % 16 = 15 ∨ ¬ (h2 % 256 = 9 ∨ h2 % 256 = 20) then none
    else some (.msr (h2 % 256) (h1 % 16))
  -- DSB: 1111 0011 1011 1111 | 1000 1111 0100 option, the option SY
  else if h1 = 0xF3BF ∧ h2 = 0x8F4F then some .dsb
  -- ISB: 1111 0011 1011 1111 | 1000 1111 0110 option, the option SY
  else if h1 = 0xF3BF ∧ h2 = 0x8F6F then some .isb
  -- LDR (immediate) T3 with Rn the SP: 1111 1000 1101 1101 | Rt imm12
  else if h1 = 0xF8DD then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 then none
    else some (.ldrsp (h2 / 4096) (BitVec.ofNat 32 (h2 % 4096)))
  -- The four forms below were added on 2026-11-27 for the Link_Checker's
  -- decoder (`Tools/LinkThumbSpec.lean`); no stub contains one. With the S
  -- bit set (flags written) they are not decoded: `subsp` and `addsp`
  -- leave the flags.
  -- SUB (SP minus immediate) T2: 11110 i 0 1101 0 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x1AD ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    (expandImm (imm12Of h1 h2)).map .subsp
  -- SUB (SP minus immediate) T3: 11110 i 1 0101 0 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x2AD ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    some (.subsp (BitVec.ofNat 32 (imm12Of h1 h2)))
  -- ADD (SP plus immediate) T3: 11110 i 0 1000 0 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x10D ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    (expandImm (imm12Of h1 h2)).map .addsp
  -- ADD (SP plus immediate) T4: 11110 i 1 0000 0 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x20D ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    some (.addsp (BitVec.ofNat 32 (imm12Of h1 h2)))
  -- The five forms below were added later on 2026-11-27, for the same
  -- comparison; no stub contains one.
  -- SUB (SP minus immediate) T2 with S: 11110 i 0 1101 1 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x1BD ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    (expandImm (imm12Of h1 h2)).map .subspS
  -- ADD (SP plus immediate) T3 with S: 11110 i 0 1000 1 1101 | 0 imm3 1101 imm8
  else if h1 / 2048 = 30 ∧ h1 % 1024 = 0x11D ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 = 13 then
    (expandImm (imm12Of h1 h2)).map .addspS
  -- STR (immediate) T4 with Rn the SP, P = 1, U = 0, W = 1:
  -- 1111 1000 0100 1101 | Rt 1 1 0 1 imm8 (A7.7.161; Rt not SP or PC)
  else if h1 = 0xF84D ∧ h2 / 256 % 16 = 13 then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 then none
    else some (.strpre (h2 / 4096) (BitVec.ofNat 32 (h2 % 256)))
  -- LDR (immediate) T4 with Rn the SP, P = 0, U = 1, W = 1:
  -- 1111 1000 0101 1101 | Rt 1 0 1 1 imm8 (A7.7.43; Rt = PC is a branch)
  else if h1 = 0xF85D ∧ h2 / 256 % 16 = 11 then
    if h2 / 4096 = 13 then none
    else if h2 / 4096 = 15 then some (.ldrpc (BitVec.ofNat 32 (h2 % 256)))
    else some (.ldrpost (h2 / 4096) (BitVec.ofNat 32 (h2 % 256)))
  -- STRD (immediate) T1 with Rn the SP, P = 1, U = 0, W = 1:
  -- 1110 1001 0110 1101 | Rt Rt2 imm8 (A7.7.166; neither register SP or PC)
  else if h1 = 0xE96D then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h2 / 256 % 16 = 15 ∨ h2 / 256 % 16 = 13 then none
    else some (.strdpre (h2 / 4096) (h2 / 256 % 16) (BitVec.ofNat 32 (h2 % 256 * 4)))
  -- POP T2 with the PC: 1110 1000 1011 1101 | 1 M (0) register_list, M clear
  -- (A7.7.99: P and M both set is UNPREDICTABLE), two registers or more
  else if h1 = 0xE8BD ∧ h2 / 32768 = 1 ∧ h2 / 16384 % 2 = 0 ∧ h2 / 8192 % 2 = 0 ∧
      1 ≤ (maskRegs (h2 % 8192)).length then
    some (.poppc (h2 % 8192))
  -- The two forms below were added on 2026-12-10 for the stubs' clears.
  -- VMOV (two core registers to a doubleword register) T1, op = 0:
  -- 1110 1100 0100 Rt2 | Rt 1011 00 M 1 Vm (A7.7.243; neither register SP or
  -- PC; M is 0, the Cortex-M4's sixteen doubleword registers)
  else if h1 / 16 = 0xEC4 ∧ h2 / 256 % 16 = 11 ∧ h2 / 16 % 16 = 1 then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 ∨ h1 % 16 = 13 then none
    else some (.vmovd (h2 % 16) (h2 / 4096) (h1 % 16))
  -- VMSR T1: 1110 1110 1110 0001 | Rt 1010 0001 0000 (A7.7.247; Rt not SP or PC)
  else if h1 = 0xEEE1 ∧ h2 % 4096 = 0xA10 then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 then none else some (.vmsr (h2 / 4096))
  -- The forms below were added on 2026-12-21 (audit of 2026-12-20, M5) for
  -- the machine-run theorem of the Link_Checker's stack bound; no stub
  -- contains one.
  -- MOV (immediate) T3 (`movw`): 11110 i 10 0100 imm4 | 0 imm3 Rd imm8,
  -- the constant `imm4:i:imm3:imm8`
  else if h1 / 2048 = 30 ∧ h1 / 16 % 64 = 0x24 ∧ h2 / 32768 = 0 then
    if h2 / 256 % 16 = 15 ∨ h2 / 256 % 16 = 13 then none
    else some (.op (.movw (h2 / 256 % 16) (BitVec.ofNat 32 ((h1 % 16) * 4096 + imm12Of h1 h2))))
  -- MOVT T1: 11110 i 10 1100 imm4 | 0 imm3 Rd imm8
  else if h1 / 2048 = 30 ∧ h1 / 16 % 64 = 0x2C ∧ h2 / 32768 = 0 then
    if h2 / 256 % 16 = 15 ∨ h2 / 256 % 16 = 13 then none
    else some (.op (.movt (h2 / 256 % 16) (BitVec.ofNat 32 ((h1 % 16) * 4096 + imm12Of h1 h2))))
  -- LDR (immediate) T3 (Rn the SP is above): 1111 1000 1101 Rn | Rt imm12
  else if h1 / 16 = 0xF8D then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.ld .w (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- LDRB (immediate) T2: 1111 1000 1001 Rn | Rt imm12
  else if h1 / 16 = 0xF89 then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.ld .b (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- LDRH (immediate) T2: 1111 1000 1011 Rn | Rt imm12
  else if h1 / 16 = 0xF8B then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.ld .h (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- STR (immediate) T3: 1111 1000 1100 Rn | Rt imm12
  else if h1 / 16 = 0xF8C then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.st .w (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- STRB (immediate) T2: 1111 1000 1000 Rn | Rt imm12
  else if h1 / 16 = 0xF88 then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.st .b (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- STRH (immediate) T2: 1111 1000 1010 Rn | Rt imm12
  else if h1 / 16 = 0xF8A then
    if h2 / 4096 = 15 ∨ h2 / 4096 = 13 ∨ h1 % 16 = 15 then none
    else some (.op (.st .h (h2 / 4096) (h1 % 16) (BitVec.ofNat 32 (h2 % 4096))))
  -- The second batch of 2026-12-21.
  -- data processing (modified immediate): 11110 i 0 op S Rn | 0 imm3 Rd imm8
  -- (`tst` and `cmp` with a plain byte, and the forms that write SP, are above)
  else if h1 / 2048 = 30 ∧ h1 / 512 % 2 = 0 ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 ≠ 13 then
    (dpImm h1 h2).map .op
  -- ADD, SUB (immediate) T4 (`addw`, `subw`): 11110 i 1 0 op 0 0 Rn | 0 imm3 Rd imm8
  else if h1 / 2048 = 30 ∧ (h1 / 16 % 64 = 0x20 ∨ h1 / 16 % 64 = 0x2A) ∧ h2 / 32768 = 0 ∧
      h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 15 then none
    else some (.op (.alu (if h1 / 16 % 64 = 0x20 then .add else .sub) .no (some (h2 / 256 % 16))
      (some (h1 % 16)) (.imm (BitVec.ofNat 32 (imm12Of h1 h2)) none)))
  -- data processing (shifted register): 1110 101 op S Rn | (0) imm3 Rd imm2 type Rm
  else if h1 / 512 = 0x75 ∧ h2 / 32768 = 0 ∧ h2 / 256 % 16 ≠ 13 then (dpReg h1 h2).map .op
  -- LDRD, STRD (immediate) T1 with P = 1, W = 0: 1110 1001 U 1 0 L Rn | Rt Rt2 imm8
  else if h1 / 256 = 0xE9 ∧ h1 / 64 % 2 = 1 ∧ h1 / 32 % 2 = 0 ∧ h2 / 4096 ≠ 13 ∧
      h2 / 256 % 16 ≠ 13 then
    let off : W :=
      if h1 / 128 % 2 = 1 then BitVec.ofNat 32 (h2 % 256 * 4) else 0#32 - BitVec.ofNat 32 (h2 % 256 * 4)
    if h1 % 16 = 15 ∨ h2 / 4096 = 15 ∨ h2 / 256 % 16 = 15 then none
    else if h1 / 16 % 2 = 1 then
      if h2 / 4096 = h2 / 256 % 16 then none
      else some (.op (.ld2 (h2 / 4096) (h2 / 256 % 16) (h1 % 16) off))
    else some (.op (.st2 (h2 / 4096) (h2 / 256 % 16) (h1 % 16) off))
  -- LDR, LDRH, LDRB, STR, STRH, STRB (immediate) with P = 1, U = 0, W = 0
  -- (a negative offset): 1111 1000 0 size L Rn | Rt 1 1 0 0 imm8
  else if h1 / 128 = 0x1F0 ∧ h1 / 32 % 4 ≠ 3 ∧ h2 / 256 % 16 = 0xC ∧ h2 / 4096 ≠ 13 then
    let off : W := 0#32 - BitVec.ofNat 32 (h2 % 256)
    let z : Sz := if h1 / 32 % 4 = 0 then .b else if h1 / 32 % 4 = 1 then .h else .w
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 then none
    else
      some (.op (if h1 / 16 % 2 = 1 then .ld z (h2 / 4096) (h1 % 16) off
        else .st z (h2 / 4096) (h1 % 16) off))
  -- The third batch of 2026-12-21.
  -- B T3 (`b<cond>.w`): 11110 S cond imm6 | 10 J1 0 J2 imm11, cond not 111x
  -- (A7.7.12; outside an IT block, as `execI` has it for `bcond`)
  else if h1 / 2048 = 30 ∧ h2 / 16384 = 2 ∧ h2 / 4096 % 2 = 0 ∧ h1 / 64 % 16 < 14 then
    some (.bcond (h1 / 64 % 16) (brOff3 h1 h2))
  -- LDR, LDRH, LDRB, STR, STRH, STRB (register) T2:
  -- 1111 1000 0 size L Rn | Rt 000000 imm2 Rm
  else if h1 / 128 = 0x1F0 ∧ h1 / 32 % 4 ≠ 3 ∧ h2 / 64 % 64 = 0 ∧ h2 / 4096 ≠ 13 then
    let z : Sz := if h1 / 32 % 4 = 0 then .b else if h1 / 32 % 4 = 1 then .h else .w
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (if h1 / 16 % 2 = 1 then .ldx z false (h2 / 4096) (h1 % 16) (h2 % 16) (h2 / 16 % 4)
        else .stx z (h2 / 4096) (h1 % 16) (h2 % 16) (h2 / 16 % 4)))
  -- LDRSB, LDRSH (register) T2: 1111 1001 0 size 1 Rn | Rt 000000 imm2 Rm, size 00 or 01
  else if h1 / 128 = 0x1F2 ∧ h1 / 64 % 2 = 0 ∧ h1 / 16 % 2 = 1 ∧ h2 / 64 % 64 = 0 ∧
      h2 / 4096 ≠ 13 then
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (.ldx (if h1 / 32 % 2 = 0 then .b else .h) true (h2 / 4096) (h1 % 16) (h2 % 16)
        (h2 / 16 % 4)))
  -- LDRSB (immediate) T1, LDRSH (immediate) T1: 1111 1001 1 size 1 Rn | Rt imm12, size 00 or 01
  else if h1 / 128 = 0x1F3 ∧ h1 / 64 % 2 = 0 ∧ h1 / 16 % 2 = 1 ∧ h2 / 4096 ≠ 13 then
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 then none
    else
      some (.op (.lds (if h1 / 32 % 2 = 0 then .b else .h) (h2 / 4096) (h1 % 16)
        (BitVec.ofNat 32 (h2 % 4096))))
  -- LDRSB, LDRSH (immediate) T2 with P = 1, U = 0, W = 0:
  -- 1111 1001 0 size 1 Rn | Rt 1 1 0 0 imm8
  else if h1 / 128 = 0x1F2 ∧ h1 / 64 % 2 = 0 ∧ h1 / 16 % 2 = 1 ∧ h2 / 256 % 16 = 0xC ∧
      h2 / 4096 ≠ 13 then
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 then none
    else
      some (.op (.lds (if h1 / 32 % 2 = 0 then .b else .h) (h2 / 4096) (h1 % 16)
        (0#32 - BitVec.ofNat 32 (h2 % 256))))
  -- Loads and stores (immediate) with writeback of a base register other
  -- than SP: 1111 100 S 0 size L Rn | Rt 1 P U 1 imm8 (S with L and a size
  -- of 00 or 01 only: `ldrsb`, `ldrsh`)
  else if (h1 / 128 = 0x1F0 ∧ h1 / 32 % 4 ≠ 3 ∨ h1 / 128 = 0x1F2 ∧ h1 / 64 % 2 = 0 ∧ h1 / 16 % 2 = 1) ∧
      h2 / 2048 % 2 = 1 ∧ h2 / 256 % 2 = 1 ∧ h2 / 4096 ≠ 13 ∧ h1 % 16 ≠ 13 then
    let z : Sz := if h1 / 32 % 4 = 0 then .b else if h1 / 32 % 4 = 1 then .h else .w
    let off : W :=
      if h2 / 512 % 2 = 1 then BitVec.ofNat 32 (h2 % 256) else 0#32 - BitVec.ofNat 32 (h2 % 256)
    if h2 / 4096 = 15 ∨ h1 % 16 = 15 ∨ h2 / 4096 = h1 % 16 then none
    else
      some (.op (if h1 / 16 % 2 = 1 then
          .ldw z (decide (h1 / 128 = 0x1F2)) (decide (h2 / 1024 % 2 = 1)) (h2 / 4096) (h1 % 16) off
        else .stw z (decide (h2 / 1024 % 2 = 1)) (h2 / 4096) (h1 % 16) off))
  -- LSL, LSR, ASR, ROR (register) T2: 1111 1010 0 type S Rn | 1111 Rd 0000 Rm
  else if h1 / 128 = 0x1F4 ∧ h2 / 4096 = 15 ∧ h2 / 16 % 16 = 0 ∧ h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (.shr (h1 / 32 % 4) (if h1 / 16 % 2 = 1 then .yes else .no) (h2 / 256 % 16)
        (h1 % 16) (h2 % 16)))
  -- SXTH, UXTH, SXTB, UXTB T2 and the forms that add Rn:
  -- 1111 1010 0 op Rn | 1111 Rd 1 (0) rot Rm, op 000, 001, 100, 101
  else if h1 / 128 = 0x1F4 ∧ h1 / 32 % 2 = 0 ∧ h2 / 4096 = 15 ∧ h2 / 64 % 4 = 2 ∧
      h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (.extr (decide (h1 / 16 % 2 = 0)) (decide (h1 / 64 % 2 = 1)) (h2 / 256 % 16)
        (h2 % 16) (h2 / 16 % 4) (if h1 % 16 = 15 then none else some (h1 % 16))))
  -- SBFX, UBFX: 1111 0011 0100 Rn / 1111 0011 1100 Rn | 0 imm3 Rd imm2 (0) widthm1
  else if (h1 / 16 = 0xF34 ∨ h1 / 16 = 0xF3C) ∧ h2 / 32768 = 0 ∧ h2 / 32 % 2 = 0 ∧
      h2 / 256 % 16 ≠ 13 then
    let lsb := (h2 / 4096 % 8) * 4 + h2 / 64 % 4
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h1 % 16 = 15 ∨ 32 < lsb + (h2 % 32 + 1) then none
    else some (.op (.bfx (decide (h1 / 16 = 0xF34)) (h2 / 256 % 16) (h1 % 16) lsb (h2 % 32 + 1)))
  -- BFI, BFC: 1111 0011 0110 Rn | 0 imm3 Rd imm2 (0) msb (Rn 1111: BFC)
  else if h1 / 16 = 0xF36 ∧ h2 / 32768 = 0 ∧ h2 / 32 % 2 = 0 ∧ h2 / 256 % 16 ≠ 13 then
    let lsb := (h2 / 4096 % 8) * 4 + h2 / 64 % 4
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h2 % 32 < lsb then none
    else
      some (.op (.bfi (h2 / 256 % 16) (if h1 % 16 = 15 then none else some (h1 % 16)) lsb
        (h2 % 32 + 1 - lsb)))
  -- MUL T2, MLA, MLS: 1111 1011 0000 Rn | Ra Rd 000x Rm (Ra 1111: MUL)
  else if h1 / 16 = 0xFB0 ∧ h2 / 32 % 8 = 0 ∧ h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 ∨
        h2 / 4096 = 13 then none
    else if h2 / 4096 = 15 then
      if h2 / 16 % 2 = 1 then none
      else some (.op (.alu .mul .no (some (h2 / 256 % 16)) (some (h1 % 16)) (.reg (h2 % 16) 0 0)))
    else some (.op (.mla (decide (h2 / 16 % 2 = 1)) (h2 / 256 % 16) (h1 % 16) (h2 % 16) (h2 / 4096)))
  -- SDIV, UDIV: 1111 1011 1001 Rn / 1111 1011 1011 Rn | (1111) Rd 1111 Rm
  else if (h1 / 16 = 0xFB9 ∨ h1 / 16 = 0xFBB) ∧ h2 / 4096 = 15 ∧ h2 / 16 % 16 = 15 ∧
      h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h1 % 16 = 13 ∨ h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else some (.op (.div (decide (h1 / 16 = 0xFB9)) (h2 / 256 % 16) (h1 % 16) (h2 % 16)))
  -- SMULL, UMULL: 1111 1011 1000 Rn / 1111 1011 1010 Rn | RdLo RdHi 0000 Rm
  else if (h1 / 16 = 0xFB8 ∨ h1 / 16 = 0xFBA) ∧ h2 / 16 % 16 = 0 ∧ h2 / 4096 ≠ 13 ∧
      h2 / 256 % 16 ≠ 13 then
    if h2 / 4096 = 15 ∨ h2 / 256 % 16 = 15 ∨ h2 / 4096 = h2 / 256 % 16 ∨ h1 % 16 = 13 ∨
        h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (.mull (decide (h1 / 16 = 0xFB8)) (h2 / 4096) (h2 / 256 % 16) (h1 % 16) (h2 % 16)))
  -- STM T2, LDM T2 (increment after), a base register other than SP, no SP
  -- and no PC in the list, two registers or more:
  -- 1110 1000 10 W L Rn | P M (0) register_list
  else if h1 / 64 = 0x3A2 ∧ h1 % 16 ≠ 13 ∧ h2 / 32768 = 0 ∧ h2 / 8192 % 2 = 0 then
    if h1 % 16 = 15 ∨ (maskRegs h2).length < 2 ∨ (h1 / 32 % 2 = 1 ∧ h2 / 2 ^ (h1 % 16) % 2 = 1) then none
    else if h1 / 16 % 2 = 1 then some (.op (.ldm (h1 % 16) h2 (decide (h1 / 32 % 2 = 1))))
    else some (.op (.stm (h1 % 16) h2 (decide (h1 / 32 % 2 = 1))))
  -- The fourth batch of 2026-12-21.
  -- CLZ T1: 1111 1010 1011 Rm | 1111 Rd 1000 Rm (the two Rm fields equal)
  else if h1 / 16 = 0xFAB ∧ h2 / 4096 = 15 ∧ h2 / 16 % 16 = 8 ∧ h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 ∨ h1 % 16 ≠ h2 % 16 then none
    else some (.op (.clz (h2 / 256 % 16) (h2 % 16)))
  -- UXTB16 T1: 1111 1010 0011 1111 | 1111 Rd 1 (0) rot Rm
  else if h1 = 0xFA3F ∧ h2 / 4096 = 15 ∧ h2 / 64 % 4 = 2 ∧ h2 / 256 % 16 ≠ 13 then
    if h2 / 256 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else some (.op (.ub16 (h2 / 256 % 16) (h2 % 16) (h2 / 16 % 4)))
  -- SMLAL, UMLAL T1: 1111 1011 1100 Rn / 1111 1011 1110 Rn | RdLo RdHi 0000 Rm
  else if (h1 / 16 = 0xFBC ∨ h1 / 16 = 0xFBE) ∧ h2 / 16 % 16 = 0 ∧ h2 / 4096 ≠ 13 ∧
      h2 / 256 % 16 ≠ 13 then
    if h2 / 4096 = 15 ∨ h2 / 256 % 16 = 15 ∨ h2 / 4096 = h2 / 256 % 16 ∨ h1 % 16 = 13 ∨
        h1 % 16 = 15 ∨ h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else
      some (.op (.mlal (decide (h1 / 16 = 0xFBC)) (h2 / 4096) (h2 / 256 % 16) (h1 % 16) (h2 % 16)))
  -- TBB, TBH T1 on the PC: 1110 1000 1101 1111 | (1111) (0000) 000 H Rm
  else if h1 = 0xE8DF ∧ h2 / 32 = 0x780 then
    if h2 % 16 = 13 ∨ h2 % 16 = 15 then none
    else some (.tb (h2 % 16) (decide (h2 / 16 % 2 = 1)))
  -- The floating-point data moves of 2026-12-22, single precision.
  -- VLDR T2: 1110 1101 U D 01 Rn | Vd 1010 imm8 (Rn 1111: a literal)
  else if h1 / 256 = 0xED ∧ h1 / 16 % 4 = 1 ∧ h2 / 256 % 16 = 10 then
    some (.fpm (.ld ((h2 / 4096) * 2 + h1 / 64 % 2) (h1 % 16)
      (if h1 / 128 % 2 = 1 then BitVec.ofNat 32 ((h2 % 256) * 4)
       else 0#32 - BitVec.ofNat 32 ((h2 % 256) * 4))))
  -- VSTR T2: 1110 1101 U D 00 Rn | Vd 1010 imm8 (Rn not the PC)
  else if h1 / 256 = 0xED ∧ h1 / 16 % 4 = 0 ∧ h2 / 256 % 16 = 10 then
    if h1 % 16 = 15 then none
    else
      some (.fpm (.st ((h2 / 4096) * 2 + h1 / 64 % 2) (h1 % 16)
        (if h1 / 128 % 2 = 1 then BitVec.ofNat 32 ((h2 % 256) * 4)
         else 0#32 - BitVec.ofNat 32 ((h2 % 256) * 4))))
  -- VMOV (immediate) T2, single precision: 1110 1110 1 D 11 imm4H |
  -- Vd 1010 0000 imm4L; `VFPExpandImm`: the sign, NOT(b):b:b:b:b:b:cd as
  -- the exponent, efgh and 19 zeros as the fraction
  else if h1 / 128 = 0x1DD ∧ h1 / 16 % 4 = 3 ∧ h2 / 256 % 16 = 10 ∧ h2 / 16 % 16 = 0 then
    some (.fpm (.imm ((h2 / 4096) * 2 + h1 / 64 % 2)
      (BitVec.ofNat 32 ((h1 / 8 % 2) * 2147483648 +
        ((1 - h1 / 4 % 2) * 128 + (h1 / 4 % 2) * 124 + h1 % 4) * 8388608 + (h2 % 16) * 524288))))
  else none

/-! ## Conditions and the IT block (A7.3) -/

/-- `ConditionPassed` for the condition `cond`. -/
def condHolds (cond : Nat) (s : St) : Bool :=
  match cond with
  | 0 => s.z
  | 1 => !s.z
  | 2 => s.c
  | 3 => !s.c
  | 4 => s.n
  | 5 => !s.n
  | 6 => s.v
  | 7 => !s.v
  | 8 => s.c && !s.z
  | 9 => !s.c || s.z
  | 10 => s.n == s.v
  | 11 => s.n != s.v
  | 12 => !s.z && (s.n == s.v)
  | 13 => s.z || (s.n != s.v)
  | _ => true

/-- `CurrentCond` outside a conditional branch: bits 7 to 4 of ITSTATE in
an IT block, always otherwise. -/
def curCond (s : St) : Nat := if s.it.toNat % 16 = 0 then 14 else s.it.toNat / 16

/-- `ITAdvance`. -/
def itAdvance (it : BitVec 8) : BitVec 8 :=
  if it.toNat % 8 = 0 then 0#8
  else BitVec.ofNat 8 ((it.toNat / 32) * 32 + (it.toNat % 32 * 2) % 32)

/-! ## The operations (chapter A7 and B5.2, by instruction) -/

/-- The number of registers of the mask below R`i`: the place of R`i`'s
word among the words a `pop` loads, lowest register first. -/
def regPos (regs i : Nat) : Nat := ((maskRegs regs).filter (· < i)).length

/-- `ExecuteFPCheck` for an FP instruction in a handler: no result while
lazy state preservation is active; CONTROL.FPCA is set when FPCCR.ASPEN
is. -/
def fpCheck (s : St) : Option St :=
  if s.lspact then none
  else some (if s.aspen then { s with control := s.control ||| 4#32 } else s)

/-- `AddWithCarry(x, NOT(y), '1')`: the flags of `x - y`. -/
def subFlags (x y : W) : Bool × Bool × Bool × Bool :=
  let r := x - y
  (r.msb, decide (r = 0#32), decide (y.toNat ≤ x.toNat), decide (x.msb ≠ y.msb ∧ r.msb ≠ x.msb))

/-- The addresses an ordinary operation needs word-aligned (A3.2.1: a load
or a store of two registers or of a list always faults at an address that
is not; the fault is not modelled, so the operation has no result there).
Stated since the third batch of 2026-12-21; until then `ld2` and `st2`
had a result at any address. -/
def Op.al (o : Op) (s : St) : Bool :=
  match o with
  | .ld2 _ _ rn off => decide ((getR s rn + off).toNat % 4 = 0)
  | .st2 _ _ rn off => decide ((getR s rn + off).toNat % 4 = 0)
  | .ldm rn _ _ => decide ((getR s rn).toNat % 4 = 0)
  | .stm rn _ _ => decide ((getR s rn).toNat % 4 = 0)
  | _ => true

/-- The address of a floating-point load or store (A7.7.248, A7.7.256):
the base register, or the word-aligned PC for a literal, plus the offset. -/
def fpAddr (s : St) (rn : Nat) (off : W) : W :=
  (if rn = 15 then (s.pc + 4#32) &&& 0xFFFFFFFC#32 else getR s rn) + off

/-- A floating-point load or store faults at an address that is not a
multiple of 4 (`MemA`); the fault is not modelled. -/
def FpMove.al (m : FpMove) (s : St) : Bool :=
  match m with
  | .ld _ rn off => decide ((fpAddr s rn off).toNat % 4 = 0)
  | .st _ rn off => decide ((fpAddr s rn off).toNat % 4 = 0)
  | .imm _ _ => true

/-- What a floating-point data move does (the PC and the check before it
apart). -/
def FpMove.run (m : FpMove) (s : St) : St :=
  match m with
  | .ld d rn off => { s with s := fun k => if k = d then rdw s.mem (fpAddr s rn off) else s.s k }
  | .st d rn off => { s with mem := wrw s.mem (fpAddr s rn off) (s.s d) }
  | .imm d v => { s with s := fun k => if k = d then v else s.s k }

/-- What an ordinary operation does (the PC apart). -/
def Op.run (o : Op) (s : St) : St :=
  match o with
  | .movw rd imm => setR s rd imm
  -- A7.7.79: `R[d]<31:16> = imm16`
  | .movt rd imm => setR s rd ((getR s rd &&& 0xFFFF#32) ||| (imm <<< 16))
  -- A7.7.43, A7.7.46, A7.7.55: `R[t] = ZeroExtend(MemU[R[n] + imm32, size])`
  | .ld z rt rn off => setR s rt (rdn s.mem (getR s rn + off) z)
  -- A7.7.161, A7.7.163, A7.7.170
  | .st z rt rn off => { s with mem := wrn s.mem (getR s rn + off) (getR s rt) z }
  -- A7.7.182, A7.7.184, A7.7.221, A7.7.223
  | .ext signed byte rd rm =>
    let v := getR s rm
    setR s rd
      (if byte then (if signed then (v.setWidth 8).signExtend 32 else v &&& 0xFF#32)
       else (if signed then (v.setWidth 16).signExtend 32 else v &&& 0xFFFF#32))
  -- A7.7.4 T2: `R[d] = R[d] + R[m]`, no flags
  | .addr rd rm => setR s rd (getR s rd + getR s rm)
  -- A7.7: `(result, carry, overflow)` from the operation; the flags when
  -- the form sets them
  | .alu f sf rd rn src =>
    let x := match rn with | some n => getR s n | none => 0#32
    let ys := match src with
      | .imm v c => (v, c.getD s.c)
      | .reg rm ty n => shiftC (getR s rm) ty n s.c
    let r := aluRun f x ys.1 s.c ys.2 s.v
    let t := match rd with | some d => setR s d r.1 | none => s
    if sf.sets s.it then { t with n := r.1.msb, z := decide (r.1 = 0#32), c := r.2.1, v := r.2.2 }
    else t
  -- A7.7.50: the two words at the address
  | .ld2 rt rt2 rn off =>
    let a := getR s rn + off
    setR (setR s rt (rdw s.mem a)) rt2 (rdw s.mem (a + 4#32))
  -- A7.7.166
  | .st2 rt rt2 rn off =>
    let a := getR s rn + off
    { s with mem := wrw (wrw s.mem a (getR s rt)) (a + 4#32) (getR s rt2) }
  -- A7.7.45, A7.7.48, A7.7.57, A7.7.60, A7.7.64: `R[n] + LSL(R[m], shift)`
  | .ldx z signed rt rn rm sh =>
    let v := rdn s.mem (getR s rn + (getR s rm <<< sh)) z
    setR s rt (if signed then sx v z else v)
  -- A7.7.162, A7.7.164, A7.7.171
  | .stx z rt rn rm sh =>
    { s with mem := wrn s.mem (getR s rn + (getR s rm <<< sh)) (getR s rt) z }
  -- A7.7.59, A7.7.63
  | .lds z rt rn off => setR s rt (sx (rdn s.mem (getR s rn + off) z) z)
  -- A7.7.43 T4 and its like: `address = if index then offset_addr else R[n]`,
  -- `R[n] = offset_addr`, `R[t] = data`
  | .ldw z signed pre rt rn off =>
    let a0 := getR s rn
    let v := rdn s.mem (if pre then a0 + off else a0) z
    setR (setR s rn (a0 + off)) rt (if signed then sx v z else v)
  -- A7.7.161 T4 and its like
  | .stw z pre rt rn off =>
    let a0 := getR s rn
    { setR s rn (a0 + off) with mem := wrn s.mem (if pre then a0 + off else a0) (getR s rt) z }
  -- A7.7.69, A7.7.71, A7.7.11, A7.7.117: the amount is `R[m]<7:0>`; N, Z and C
  | .shr ty sf rd rn rm =>
    let r := shiftRg (getR s rn) ty ((getR s rm).toNat % 256) s.c
    let t := setR s rd r.1
    if sf.sets s.it then { t with n := r.1.msb, z := decide (r.1 = 0#32), c := r.2 } else t
  -- A7.7.182 to A7.7.184, A7.7.221 to A7.7.223 and the adding forms:
  -- `rotated = ROR(R[m], rotation)`
  | .extr signed byte rd rm rot rn =>
    let v := (getR s rm).rotateRight (8 * rot)
    let e :=
      if byte then (if signed then (v.setWidth 8).signExtend 32 else v &&& 0xFF#32)
      else (if signed then (v.setWidth 16).signExtend 32 else v &&& 0xFFFF#32)
    setR s rd (match rn with | some n => getR s n + e | none => e)
  -- A7.7.125, A7.7.228: `R[n]<msbit:lsbit>`, sign- or zero-extended
  | .bfx signed rd rn lsb width =>
    let x := (getR s rn).toNat / 2 ^ lsb % 2 ^ width
    setR s rd (BitVec.ofNat 32
      (if signed ∧ 2 ^ (width - 1) ≤ x then x + 4294967296 - 2 ^ width else x))
  -- A7.7.14, A7.7.13: `R[d]<msbit:lsbit> = R[n]<(msbit-lsbit):0>` or zeros
  | .bfi rd rn lsb width =>
    let d := (getR s rd).toNat
    let v := match rn with | some n => (getR s n).toNat % 2 ^ width | none => 0
    setR s rd (BitVec.ofNat 32 (d - (d / 2 ^ lsb % 2 ^ width) * 2 ^ lsb + v * 2 ^ lsb))
  -- A7.7.74, A7.7.75
  | .mla sub rd rn rm ra =>
    setR s rd (if sub then getR s ra - getR s rn * getR s rm else getR s ra + getR s rn * getR s rm)
  -- A7.7.127, A7.7.227: rounded towards zero; zero for a zero divisor
  | .div signed rd rn rm =>
    setR s rd (if signed then (getR s rn).sdiv (getR s rm) else (getR s rn) / (getR s rm))
  -- A7.7.149, A7.7.226: the 64-bit product, low word and high word
  | .mull signed rdlo rdhi rn rm =>
    let p : Int :=
      if signed then (getR s rn).toInt * (getR s rm).toInt
      else ((getR s rn).toNat : Int) * ((getR s rm).toNat : Int)
    let lo := BitVec.ofInt 32 p
    setR (setR s rdlo lo) rdhi (BitVec.ofInt 32 ((p - (lo.toNat : Int)) / 4294967296))
  -- A7.7.7: `Align(PC, 4) + imm32`, the PC the instruction's address plus 4
  | .adr rd off => setR s rd (((s.pc + 4#32) &&& 0xFFFFFFFC#32) + off)
  -- A7.7.41: the registers of the list from `R[n]` upwards, lowest first
  | .ldm rn regs wb =>
    let a := getR s rn
    let ld := fun i => rdw s.mem (a + BitVec.ofNat 32 (4 * regPos regs i))
    let t : St := { s with
      r := fun i => if i ≤ 12 ∧ regs / 2 ^ i % 2 = 1 then ld i else s.r i,
      lr := if regs / 2 ^ 14 % 2 = 1 then ld 14 else s.lr }
    if wb then setR t rn (a + BitVec.ofNat 32 (4 * (maskRegs regs).length)) else t
  -- A7.7.159
  | .stm rn regs wb =>
    let a := getR s rn
    let t : St := { s with mem := wrws s.mem a ((maskRegs regs).map (getR s)) }
    if wb then setR t rn (a + BitVec.ofNat 32 (4 * (maskRegs regs).length)) else t
  -- A7.7.24: `CountLeadingZeroBits(R[m])`
  | .clz rd rm =>
    let v := (getR s rm).toNat
    setR s rd (BitVec.ofNat 32 (if v = 0 then 32 else 31 - Nat.log2 v))
  -- A7.7.224: bytes 0 and 2 of `ROR(R[m], rotation)`, each zero-extended
  | .ub16 rd rm rot => setR s rd ((getR s rm).rotateRight (8 * rot) &&& 0x00FF00FF#32)
  -- A7.7.146, A7.7.225: the product added to `R[dHi]:R[dLo]`
  | .mlal signed rdlo rdhi rn rm =>
    let acc : Int := ((getR s rdhi).toNat : Int) * 4294967296 + ((getR s rdlo).toNat : Int)
    let p : Int :=
      (if signed then (getR s rn).toInt * (getR s rm).toInt
       else ((getR s rn).toNat : Int) * ((getR s rm).toNat : Int)) + acc
    let lo := BitVec.ofInt 32 p
    setR (setR s rdlo lo) rdhi (BitVec.ofInt 32 ((p - (lo.toNat : Int)) / 4294967296))
  -- A7.7.103: one half of `R[n]`, the other of the shifted `R[m]`
  | .pkh tb rd rn rm sh =>
    let o := if tb then (shiftC (getR s rm) 2 sh s.c).1 else getR s rm <<< sh
    setR s rd
      (if tb then (getR s rn &&& 0xFFFF0000#32) ||| (o &&& 0x0000FFFF#32)
       else (o &&& 0xFFFF0000#32) ||| (getR s rn &&& 0x0000FFFF#32))
  | .hint => s
  -- A7.7.44: `MemU[Align(PC,4) + imm32, 4]`
  | .ldl rt off => setR s rt (rdw s.mem (((s.pc + 4#32) &&& 0xFFFFFFFC#32) + off))

/-- The effect of an instruction whose condition passed. The PC is the
address of the instruction, `len` its length in bytes. -/
def eff (i : Instr) (len : W) (s : St) : Option St :=
  let next := s.pc + len
  match i with
  | .cps disable fi ff =>
    -- B5.2.1, privileged
    if disable then
      some { s with
        primask := if fi then true else s.primask,
        faultmask := if ff ∧ ¬ s.hfnmi then true else s.faultmask, pc := next }
    else
      some { s with
        primask := if fi then false else s.primask,
        faultmask := if ff then false else s.faultmask, pc := next }
  | .push regs =>
    -- A7.7.101: the lowest register at the lowest address
    let rs := maskRegs regs
    let a := s.sp - BitVec.ofNat 32 (4 * rs.length)
    if a.toNat % 4 ≠ 0 then none
    else some { s with mem := wrws s.mem a (rs.map (getR s)), sp := a, pc := next }
  | .pop regs =>
    -- A7.7.99
    -- each register of the mask, lowest first, is loaded from the next word
    if s.sp.toNat % 4 ≠ 0 then none
    else
      let ld := fun i => rdw s.mem (s.sp + BitVec.ofNat 32 (4 * regPos regs i))
      some { s with
        r := fun i => if i ≤ 12 ∧ regs / 2 ^ i % 2 = 1 then ld i else s.r i,
        lr := if regs / 2 ^ 14 % 2 = 1 then ld 14 else s.lr,
        sp := s.sp + BitVec.ofNat 32 (4 * (maskRegs regs).length), pc := next }
  | .tst rn imm =>
    -- A7.7.188: N and Z from the result, C unchanged for a plain byte
    let r := getR s rn &&& imm
    some { s with n := r.msb, z := decide (r = 0#32), pc := next }
  | .it _ _ => none
  | .vpush d regs =>
    -- A7.7.249
    (fpCheck s).bind fun t =>
      let a := t.sp - BitVec.ofNat 32 (4 * regs)
      if a.toNat % 4 ≠ 0 then none
      else some { t with
        mem := wrws t.mem a ((List.range regs).map fun k => t.s (d + k)), sp := a, pc := next }
  | .vpop d regs =>
    -- A7.7.248
    (fpCheck s).bind fun t =>
      if t.sp.toNat % 4 ≠ 0 then none
      else some { t with
        s := fun k => if d ≤ k ∧ k < d + regs then rdw t.mem (t.sp + BitVec.ofNat 32 (4 * (k - d)))
          else t.s k,
        sp := t.sp + BitVec.ofNat 32 (4 * regs), pc := next }
  | .mrs rd sysm =>
    -- B5.2.2, privileged, Handler mode
    let v : Option W :=
      if sysm = 5 then some s.ipsr
      else if sysm = 8 then some s.sp
      else if sysm = 9 then some s.psp
      else if sysm = 16 then some (if s.primask then 1#32 else 0#32)
      else if sysm = 20 then some (s.control &&& 7#32)
      else none
    v.map fun v => { setR s rd v with pc := next }
  | .msr sysm rn =>
    -- B5.2.3, privileged, Handler mode: SPSEL is not written
    if sysm = 9 then some { s with psp := getR s rn &&& ~~~3#32, pc := next }
    else if sysm = 20 then
      some { s with control := (s.control &&& 2#32) ||| (getR s rn &&& 5#32), pc := next }
    else none
  | .movr rd rm => some { setR s rd (getR s rm) with pc := next }
  | .movi rd imm =>
    -- A7.7.76 T1: setflags = !InITBlock()
    let t := setR s rd imm
    if s.it.toNat % 16 = 0 then some { t with n := imm.msb, z := decide (imm = 0#32), pc := next }
    else some { t with pc := next }
  | .subsp imm => some { s with sp := spWr s.sp (s.sp - imm), pc := next }
  | .addsp imm => some { s with sp := spWr s.sp (s.sp + imm), pc := next }
  | .addrsp rd imm => some { setR s rd (s.sp + imm) with pc := next }
  | .strsp rt imm => some { s with mem := wrw s.mem (s.sp + imm) (getR s rt), pc := next }
  | .ldrsp rt imm => some { setR s rt (rdw s.mem (s.sp + imm)) with pc := next }
  | .cmpi rn imm =>
    -- A7.7.27
    let f := subFlags (getR s rn) imm
    some { s with n := f.1, z := f.2.1, c := f.2.2.1, v := f.2.2.2, pc := next }
  | .dsb => some { s with pc := next }
  | .isb => some { s with pc := next }
  | .b off => some { s with pc := s.pc + 4#32 + off }
  | .bcond _ _ => none
  | .cbz nonzero rn off =>
    -- A7.7.21
    some { s with pc := if nonzero != decide (getR s rn = 0#32) then s.pc + 4#32 + off else next }
  | .bl off =>
    -- A7.7.18: LR is the return address with bit 0 set
    some { s with lr := next ||| 1#32, pc := s.pc + 4#32 + off }
  | .bx rm => some { s with pc := getR s rm }
  -- A7.7.185: `halfwords = UInt(MemU[R[n]+LSL(R[m],1), 2])` or the byte at
  -- `R[n]+R[m]`, R[n] the PC (the instruction's address plus 4);
  -- `BranchWritePC(PC + 2*halfwords)`
  | .tb rm half =>
    let a := s.pc + 4#32 + (if half then getR s rm <<< 1 else getR s rm)
    some { s with pc := s.pc + 4#32 + (rdn s.mem a (if half then .h else .b) <<< 1) }
  | .subspS imm =>
    -- A7.7.176 with S: the flags of `AddWithCarry(SP, NOT(imm), '1')`
    let f := subFlags s.sp imm
    some { s with sp := spWr s.sp (s.sp - imm), n := f.1, z := f.2.1, c := f.2.2.1, v := f.2.2.2, pc := next }
  | .addspS imm =>
    -- A7.7.5 with S: the flags of `AddWithCarry(SP, imm, '0')`
    let r := s.sp + imm
    some { s with
      sp := spWr s.sp r, n := r.msb, z := decide (r = 0#32),
      c := decide (4294967296 ≤ s.sp.toNat + imm.toNat),
      v := decide (s.sp.msb = imm.msb ∧ r.msb ≠ s.sp.msb), pc := next }
  | .strpre rt imm =>
    -- A7.7.161, index and writeback: the word is stored at SP - imm, which
    -- becomes SP
    let a := s.sp - imm
    some { s with mem := wrw s.mem a (getR s rt), sp := spWr s.sp a, pc := next }
  | .ldrpost rt imm =>
    -- A7.7.43, post-indexed: the word at SP is loaded, and SP + imm becomes SP
    some { setR s rt (rdw s.mem s.sp) with sp := spWr s.sp (s.sp + imm), pc := next }
  | .strdpre rt rt2 imm =>
    -- A7.7.166, index and writeback (MemA: the address a multiple of 4)
    let a := s.sp - imm
    if a.toNat % 4 ≠ 0 then none
    else some { s with
      mem := wrw (wrw s.mem a (getR s rt)) (a + 4#32) (getR s rt2), sp := a, pc := next }
  | .poppc regs =>
    -- A7.7.99 with the PC in the list: the registers, then the PC from the
    -- next word (as `bx`, only the PC is loaded here)
    if s.sp.toNat % 4 ≠ 0 then none
    else
      let ld := fun i => rdw s.mem (s.sp + BitVec.ofNat 32 (4 * regPos regs i))
      let n := (maskRegs regs).length
      some { s with
        r := fun i => if i ≤ 12 ∧ regs / 2 ^ i % 2 = 1 then ld i else s.r i,
        lr := if regs / 2 ^ 14 % 2 = 1 then ld 14 else s.lr,
        sp := s.sp + BitVec.ofNat 32 (4 * (n + 1)),
        pc := rdw s.mem (s.sp + BitVec.ofNat 32 (4 * n)) }
  | .ldrpc imm =>
    -- A7.7.43, post-indexed, Rt the PC
    if s.sp.toNat % 4 ≠ 0 then none
    else some { s with sp := spWr s.sp (s.sp + imm), pc := rdw s.mem s.sp }
  | .vmovd m rt rt2 =>
    -- A7.7.243: `D[m] = R[t2]:R[t]`, so S(2m) is R[t] and S(2m+1) is R[t2]
    (fpCheck s).bind fun t =>
      some { t with
        s := fun k => if k = 2 * m then getR t rt else if k = 2 * m + 1 then getR t rt2 else t.s k,
        pc := next }
  | .vmsr rt =>
    -- A7.7.247: `FPSCR = R[t]`. The bits of FPSCR a Cortex-M4 does not
    -- implement ignore the write (reserved, RAZ/WI): N, Z, C, V, AHP, DN, FZ,
    -- RMode, IDC, IXC, UFC, OFC, DZC and IOC are kept. Until the differential
    -- test of 2026-12-10 (the day the form was added) the rule wrote all 32
    -- bits, which Unicorn and QEMU both contradicted.
    (fpCheck s).bind fun t =>
      some { t with fpscr := getR t rt &&& 0xF7C0009F#32, pc := next }
  | .fpm m =>
    (fpCheck s).bind fun t => if m.al t then some { m.run t with pc := next } else none
  | .op o => if o.ok && o.al s then some { o.run s with pc := next } else none

/-- One instruction: `it` sets ITSTATE; a conditional branch tests its own
condition; any other instruction is executed when the current condition
passes, and ITSTATE advances either way. -/
def execI (i : Instr) (len : W) (s : St) : Option St :=
  match i with
  | .it fc mask => some { s with it := BitVec.ofNat 8 (fc * 16 + mask), pc := s.pc + len }
  | .bcond cond off =>
    if s.it.toNat % 16 ≠ 0 then none
    else some { s with pc := if condHolds cond s then s.pc + 4#32 + off else s.pc + len }
  | _ =>
    if condHolds (curCond s) s then (eff i len s).map fun t => { t with it := itAdvance s.it }
    else some { s with pc := s.pc + len, it := itAdvance s.it }

/-- The instruction at `pc` and its length: one halfword, or two when the
first is the first half of a 32-bit instruction. -/
def fetch (code : W → Option Nat) (pc : W) : Option (Instr × W) :=
  (code pc).bind fun h1 =>
    if is32 h1 then (code (pc + 2#32)).bind fun h2 => (decode32 h1 h2).map fun i => (i, 4#32)
    else (decode16 h1).map fun i => (i, 2#32)

/-- One step of the machine. -/
def step (code : W → Option Nat) (s : St) : Option St :=
  (fetch code s.pc).bind fun p => execI p.1 p.2 s

/-- `n` steps. -/
def run (code : W → Option Nat) : Nat → St → Option St
  | 0, s => some s
  | n + 1, s => (step code s).bind (run code n)

/-- The code memory of a stub: the halfwords `l` from `base`. -/
def codeAt (base : W) (l : List Nat) (a : W) : Option Nat :=
  if (a - base).toNat % 2 = 0 then l[(a - base).toNat / 2]? else none

theorem codeAt_off (base : W) (l : List Nat) (k : Nat) (hk : k < 4294967296) :
    codeAt base l (base + BitVec.ofNat 32 k) = if k % 2 = 0 then l[k / 2]? else none := by
  unfold codeAt
  have e : (base + BitVec.ofNat 32 k - base).toNat = k := by
    have : base + BitVec.ofNat 32 k - base = BitVec.ofNat 32 k := by
      rw [BitVec.add_comm, BitVec.add_sub_cancel]
    rw [this, BitVec.toNat_ofNat]
    exact Nat.mod_eq_of_lt hk
  rw [e]

theorem fetch_at (base : W) (l : List Nat) (k : Nat) (hk : k + 2 < 4294967296) (he : k % 2 = 0) :
    fetch (codeAt base l) (base + BitVec.ofNat 32 k) =
      (l[k / 2]?).bind fun h1 =>
        if is32 h1 then (l[k / 2 + 1]?).bind fun h2 => (decode32 h1 h2).map fun i => (i, 4#32)
        else (decode16 h1).map fun i => (i, 2#32) := by
  unfold fetch
  have e2 : base + BitVec.ofNat 32 k + 2#32 = base + BitVec.ofNat 32 (k + 2) := by
    rw [BitVec.add_assoc]
    congr 1
    apply BitVec.eq_of_toNat_eq
    simp
  rw [e2, codeAt_off base l k (by omega), codeAt_off base l (k + 2) hk, if_pos he,
    if_pos (by omega), show (k + 2) / 2 = k / 2 + 1 by omega]

/-- The two halfwords are a `bl`. -/
def IsBl (h1 h2 : Nat) : Prop := h1 / 2048 = 30 ∧ h2 / 16384 = 3 ∧ h2 / 4096 % 2 = 1

/-- The two halfwords are a `b.w` (encoding T4). -/
def IsBw (h1 h2 : Nat) : Prop := h1 / 2048 = 30 ∧ h2 / 16384 = 2 ∧ h2 / 4096 % 2 = 1

theorem decode_bl {h1 h2 : Nat} (h : IsBl h1 h2) :
    is32 h1 = true ∧ decode32 h1 h2 = some (.bl (brOff h1 h2)) := by
  obtain ⟨a, b, c⟩ := h
  refine ⟨by simp [is32, a], ?_⟩
  unfold decode32
  rw [if_pos ⟨a, b, c⟩]

theorem decode_bw {h1 h2 : Nat} (h : IsBw h1 h2) :
    is32 h1 = true ∧ decode32 h1 h2 = some (.b (brOff h1 h2)) := by
  obtain ⟨a, b, c⟩ := h
  refine ⟨by simp [is32, a], ?_⟩
  unfold decode32
  rw [if_neg (by rintro ⟨_, hb, _⟩; omega), if_pos ⟨a, b, c⟩]

theorem run_succ (code : W → Option Nat) (n : Nat) (s t : St) (h : step code s = some t) :
    run code (n + 1) s = run code n t := by
  simp [run, h]

theorem run_add (code : W → Option Nat) (m n : Nat) (s t : St) (h : run code m s = some t) :
    run code (m + n) s = run code n t := by
  induction m generalizing s with
  | zero => simp [run] at h; subst h; simp
  | succ k ih =>
    simp only [run] at h
    cases hs : step code s with
    | none => rw [hs] at h; simp at h
    | some u =>
      rw [hs] at h
      simp only [Option.bind_some] at h
      rw [show k + 1 + n = (k + n) + 1 by omega, run_succ code _ s u hs]
      exact ih u h

end Arm
