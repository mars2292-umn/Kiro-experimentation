import Sched.Arm
import Sched.ArmExc

/-! # The driver of the Armv7-M differential test (2026-11-29)

Not part of any library of `proofs/aeneas/lean/lakefile.lean`; run by hand
with `lake env lean --run ../diff/ArmDiff.lean` from `proofs/aeneas/lean`
(see `README.md` beside this file). It reads test lines from standard
input, runs `Arm.step` (or `Arm.excEntry`, `Arm.excReturnHandler`) of
`Sched/Arm.lean` and `Sched/ArmExc.lean` as they are built, and prints the
resulting state. `enum16` and `enum32` print what the decoders accept.

The mutants below are deliberately wrong copies of single rules of the
model, used only to show that the comparison notices a wrong model
(`armdiff.py selftest`). The model itself is never edited from here. -/

open Arm

namespace ArmDiff

/-- The initial content of data memory: a hash of the address (the same
function is in `armdiff.py`). -/
def hashByte (a : Nat) : Nat :=
  let x := ((a ^^^ 0x5bd1e995) * 0x9E3779B1) % 4294967296
  let x := x ^^^ (x / 32768)
  let x := (x * 0x85EBCA6B) % 4294967296
  x / 16777216

def initMem : W → BitVec 8 := fun a => BitVec.ofNat 8 (hashByte a.toNat)

def formName : Instr → String
  | .cps .. => "cps" | .push .. => "push" | .pop .. => "pop" | .tst .. => "tst"
  | .it .. => "it" | .vpush .. => "vpush" | .vpop .. => "vpop" | .mrs .. => "mrs"
  | .msr .. => "msr" | .movr .. => "movr" | .movi .. => "movi" | .subsp .. => "subsp"
  | .addsp .. => "addsp" | .addrsp .. => "addrsp" | .strsp .. => "strsp"
  | .ldrsp .. => "ldrsp" | .cmpi .. => "cmpi" | .dsb => "dsb" | .isb => "isb"
  | .b .. => "b" | .bcond .. => "bcond" | .cbz .. => "cbz" | .bl .. => "bl" | .bx .. => "bx"
  | .subspS .. => "subspS" | .addspS .. => "addspS" | .strpre .. => "strpre"
  | .ldrpost .. => "ldrpost" | .strdpre .. => "strdpre" | .poppc .. => "poppc"
  | .ldrpc .. => "ldrpc" | .vmovd .. => "vmovd" | .vmsr .. => "vmsr"
  -- the ordinary operations of 2026-12-21, by form
  | .op (.movw ..) => "movw" | .op (.movt ..) => "movt" | .op (.ld ..) => "ld"
  | .op (.st ..) => "st" | .op (.ext ..) => "ext" | .op (.addr ..) => "addr"
  | .op (.alu ..) => "alu" | .op (.ld2 ..) => "ld2" | .op (.st2 ..) => "st2"
  -- the third batch of 2026-12-21
  | .op (.ldx ..) => "ldx" | .op (.stx ..) => "stx" | .op (.lds ..) => "lds"
  | .op (.ldw ..) => "ldw" | .op (.stw ..) => "stw" | .op (.shr ..) => "shr"
  | .op (.extr ..) => "extr" | .op (.bfx ..) => "bfx" | .op (.bfi ..) => "bfi"
  | .op (.mla ..) => "mla" | .op (.div ..) => "div" | .op (.mull ..) => "mull"
  | .op (.adr ..) => "adr" | .op (.ldm ..) => "ldm" | .op (.stm ..) => "stm"
  -- the fourth batch of 2026-12-21
  | .op (.clz ..) => "clz" | .op (.ub16 ..) => "ub16" | .op (.mlal ..) => "mlal"
  | .op (.pkh ..) => "pkh" | .op .hint => "hint" | .op (.ldl ..) => "ldl" | .tb .. => "tb"
  -- 2026-12-22: the single-precision data moves
  | .fpm (.ld ..) => "vldr" | .fpm (.st ..) => "vstr" | .fpm (.imm ..) => "vmovi"

/-! ## Mutants: wrong copies of single rules (the self-test) -/

/-- `eff` with one rule replaced, by mutant number. -/
def effM (m : Nat) (i : Instr) (len : W) (s : St) : Option St :=
  let next := s.pc + len
  match m, i with
  -- 1: `cmp` computes the carry as an addition does
  | 1, .cmpi rn imm =>
    let f := subFlags (getR s rn) imm
    some { s with n := f.1, z := f.2.1,
                  c := decide (4294967296 ≤ (getR s rn).toNat + imm.toNat), v := f.2.2.2, pc := next }
  -- 2: `pop` without the writeback of SP
  | 2, .pop _ => (eff i len s).map fun t => { t with sp := s.sp }
  -- 3: `push` stores the highest register at the lowest address
  | 3, .push regs =>
    let rs := (maskRegs regs).reverse
    let a := s.sp - BitVec.ofNat 32 (4 * rs.length)
    if a.toNat % 4 ≠ 0 then none
    else some { s with mem := wrws s.mem a (rs.map (getR s)), sp := a, pc := next }
  -- 4: `mrs rd, primask` returns the mask in bit 1
  | 4, .mrs rd 16 => some { setR s rd (if s.primask then 2#32 else 0#32) with pc := next }
  -- 5: `bl` leaves bit 0 of LR clear
  | 5, .bl off => some { s with lr := next, pc := s.pc + 4#32 + off }
  -- 7: `vpush` does not set CONTROL.FPCA
  | 7, .vpush d regs =>
    if s.lspact then none
    else
      let a := s.sp - BitVec.ofNat 32 (4 * regs)
      if a.toNat % 4 ≠ 0 then none
      else some { s with
        mem := wrws s.mem a ((List.range regs).map fun k => s.s (d + k)), sp := a, pc := next }
  -- 8: `vmov dm, rt, rt2` writes only the low word of the register
  | 8, .vmovd dm rt _ =>
    (fpCheck s).bind fun t =>
      some { t with s := fun k => if k = 2 * dm then getR t rt else t.s k, pc := next }
  -- 9: `vmsr` leaves FPSCR
  | 9, .vmsr _ => (fpCheck s).bind fun t => some { t with pc := next }
  -- The mutants of the forms of 2026-12-21.
  -- 10: `clz` counts one bit too many
  | 10, .op (.clz rd rm) =>
    let v := (getR s rm).toNat
    some { setR s rd (BitVec.ofNat 32 (if v = 0 then 32 else 32 - Nat.log2 v)) with pc := next }
  -- 11: a shift by a register takes the amount modulo 32
  | 11, .op (.shr ty sf rd rn rm) =>
    let r := shiftRg (getR s rn) ty ((getR s rm).toNat % 32) s.c
    let t := setR s rd r.1
    some { (if sf.sets s.it then { t with n := r.1.msb, z := decide (r.1 = 0#32), c := r.2 } else t)
           with pc := next }
  -- 12: `sbfx` does not extend the sign
  | 12, .op (.bfx true rd rn lsb width) => eff (.op (.bfx false rd rn lsb width)) len s
  -- 13: a register index is not shifted
  | 13, .op (.ldx z sg rt rn rm _) => eff (.op (.ldx z sg rt rn rm 0)) len s
  -- 14: `stm` without the writeback
  | 14, .op (.stm rn regs _) => eff (.op (.stm rn regs false)) len s
  -- 15: a table branch does not double the entry
  | 15, .tb rm half =>
    let a := s.pc + 4#32 + (if half then getR s rm <<< 1 else getR s rm)
    some { s with pc := s.pc + 4#32 + rdn s.mem a (if half then .h else .b) }
  -- 16: `smull` multiplies as `umull`
  | 16, .op (.mull true rdlo rdhi rn rm) => eff (.op (.mull false rdlo rdhi rn rm)) len s
  -- 17: a load with writeback always reads at the new address
  | 17, .op (.ldw z sg _ rt rn off) => eff (.op (.ldw z sg true rt rn off)) len s
  -- The mutants of 2026-12-22 (the single-precision data moves).
  -- 18: `vldr` reads the word four bytes further
  | 18, .fpm (.ld d rn off) => eff (.fpm (.ld d rn (off + 4#32))) len s
  -- 19: `vstr` stores the neighbouring register
  | 19, .fpm (.st d rn off) => eff (.fpm (.st (d ^^^ 1) rn off)) len s
  -- 20: `vmov` of a constant drops the sign
  | 20, .fpm (.imm d v) => eff (.fpm (.imm d (v &&& 0x7FFFFFFF#32))) len s
  | _, _ => eff i len s

/-- `execI` over `effM`; mutant 6 does not advance ITSTATE over an
instruction whose condition fails. -/
def execIM (m : Nat) (i : Instr) (len : W) (s : St) : Option St :=
  match i with
  | .it fc mask => some { s with it := BitVec.ofNat 8 (fc * 16 + mask), pc := s.pc + len }
  | .bcond cond off =>
    if s.it.toNat % 16 ≠ 0 then none
    else some { s with pc := if condHolds cond s then s.pc + 4#32 + off else s.pc + len }
  | _ =>
    if condHolds (curCond s) s then (effM m i len s).map fun t => { t with it := itAdvance s.it }
    else some { s with pc := s.pc + len, it := if m = 6 then s.it else itAdvance s.it }

/-- The model's step (mutant 0), or a mutant's. -/
def stepM (m : Nat) (code : W → Option Nat) (s : St) : Option St :=
  if m = 0 then step code s else (fetch code s.pc).bind fun p => execIM m p.1 p.2 s

/-! ## Input and output -/

def b2n (b : Bool) : Nat := if b then 1 else 0

def showSt (t : St) : String := Id.run do
  let mut o := ""
  for i in [0:13] do o := o ++ toString (t.r i).toNat ++ " "
  o := o ++ s!"{t.sp.toNat} {t.lr.toNat} {t.pc.toNat} {t.psp.toNat} "
  o := o ++ s!"{8 * b2n t.n + 4 * b2n t.z + 2 * b2n t.c + b2n t.v} {t.it.toNat} "
  o := o ++ s!"{b2n t.primask} {b2n t.faultmask} {t.control.toNat} {t.ipsr.toNat}"
  for i in [0:32] do o := o ++ " " ++ toString (t.s i).toNat
  o := o ++ " " ++ toString t.fpscr.toNat
  return o

/-- The bytes of the windows that differ between two memories. -/
def memDiff (m0 m1 : W → BitVec 8) (wins : Array (Nat × Nat)) : String := Id.run do
  let mut o := ""
  for (lo, len) in wins do
    for k in [0:len] do
      let a := BitVec.ofNat 32 (lo + k)
      let b := (m1 a).toNat
      if b ≠ (m0 a).toNat then o := o ++ s!" {a.toNat}:{b}"
  return o

/-- The decimal numbers of a line. -/
def nums (line : String) : Array Nat :=
  let (acc, cur) := line.toList.foldl (fun (p : Array Nat × Option Nat) c =>
    if c.isDigit then (p.1, some (p.2.getD 0 * 10 + (c.toNat - 48)))
    else match p.2 with
      | some n => (p.1.push n, none)
      | none => (p.1, none)) (#[], none)
  match cur with
  | some n => acc.push n
  | none => acc

/-- One test line: kind (0 an instruction, 1 an exception entry, 2 an
exception return), id, mutant, h1, h2, pc, sp, lr, psp, nzcv, it, primask,
faultmask, control, ipsr, hfnmi, lspact, aspen, r0 to r12, s0 to s31, then
thread, stkalign, ret, xpsr, vec, num, fatal, fpscr (the entry's inputs;
the last is also the state's FPSCR, for an instruction and for an entry),
the number of words stored over the initial memory and each as address and
value, the number of windows and each as address and length. -/
def runLine (f : Array Nat) : String := Id.run do
  let g := fun (i : Nat) => f[i]!
  let kind := g 0
  let id := g 1
  let mut_ := g 2
  let h1 := g 3
  let h2 := g 4
  let rs : Array Nat := f.extract 18 31
  let ss : Array Nat := f.extract 31 63
  let nzcv := g 9
  let nov := g 71
  let mut mem0 := initMem
  for k in [0:nov] do
    mem0 := wrw mem0 (BitVec.ofNat 32 (g (72 + 2 * k))) (BitVec.ofNat 32 (g (73 + 2 * k)))
  let wb := 72 + 2 * nov
  let nwin := g wb
  let mut wins : Array (Nat × Nat) := #[]
  for k in [0:nwin] do
    wins := wins.push (g (wb + 1 + 2 * k), g (wb + 2 + 2 * k))
  let s : St :=
    { r := fun i => BitVec.ofNat 32 (rs.getD i 0), sp := BitVec.ofNat 32 (g 6),
      lr := BitVec.ofNat 32 (g 7), pc := BitVec.ofNat 32 (g 5), psp := BitVec.ofNat 32 (g 8),
      n := nzcv / 8 % 2 = 1, z := nzcv / 4 % 2 = 1, c := nzcv / 2 % 2 = 1, v := nzcv % 2 = 1,
      it := BitVec.ofNat 8 (g 10), primask := g 11 = 1, faultmask := g 12 = 1,
      control := BitVec.ofNat 32 (g 13), ipsr := BitVec.ofNat 32 (g 14),
      s := fun i => BitVec.ofNat 32 (ss.getD i 0), fpscr := BitVec.ofNat 32 (g 70), mem := mem0,
      hfnmi := g 15 = 1, lspact := g 16 = 1, aspen := g 17 = 1 }
  if kind = 0 then
    let pc := s.pc
    let code : W → Option Nat := fun a =>
      if a = pc then some h1 else if a = pc + 2#32 then some h2 else none
    match fetch code pc with
    | none => return s!"{id} D -"
    | some (i, _) =>
      match stepM mut_ code s with
      | none => return s!"{id} X {formName i}"
      | some t => return s!"{id} S {formName i} {showSt t} |{memDiff mem0 t.mem wins}"
  else if kind = 1 then
    let x : ExcIn :=
      { thread := g 63 = 1, stkalign := g 64 = 1, ret := BitVec.ofNat 32 (g 65),
        xpsr := BitVec.ofNat 32 (g 66), vec := BitVec.ofNat 32 (g 67),
        num := BitVec.ofNat 32 (g 68), fatal := g 69 = 1, fpscr := BitVec.ofNat 32 (g 70), unk := s }
    let t := excEntry x s
    return s!"{id} S entry {showSt t} |{memDiff mem0 t.mem wins}"
  else
    match excReturnHandler (g 64 = 1) s with
    | none => return s!"{id} X return"
    | some t => return s!"{id} S return {showSt t} |{memDiff mem0 t.mem wins}"

partial def loop (hin hout : IO.FS.Stream) : IO Unit := do
  let line ← hin.getLine
  if line.isEmpty then return
  let f := nums line
  if f.size > 0 then hout.putStrLn (runLine f)
  loop hin hout

/-- Lines `h1 lo`: every `h2` from `lo` to `lo + 4095` the decoder accepts. -/
partial def enumBlocks (hin hout : IO.FS.Stream) : IO Unit := do
  let line ← hin.getLine
  if line.isEmpty then return
  let f := nums line
  if f.size = 2 then
    for k in [0:4096] do
      match decode32 f[0]! (f[1]! + k) with
      | some i => hout.putStrLn s!"{f[0]!} {f[1]! + k} {formName i}"
      | none => pure ()
  enumBlocks hin hout

/-- Lines `h1 h2`: those the decoder accepts. -/
partial def enumPairs (hin hout : IO.FS.Stream) : IO Unit := do
  let line ← hin.getLine
  if line.isEmpty then return
  let f := nums line
  if f.size = 2 then
    match decode32 f[0]! f[1]! with
    | some i => hout.putStrLn s!"{f[0]!} {f[1]!} {formName i}"
    | none => pure ()
  enumPairs hin hout

end ArmDiff

open ArmDiff in
def main (args : List String) : IO Unit := do
  let hout ← IO.getStdout
  let hin ← IO.getStdin
  match args with
  | ["enum16"] =>
    for h in [0:65536] do
      if !is32 h then
        match decode16 h with
        | some i => hout.putStrLn s!"{h} {formName i}"
        | none => pure ()
  | ["enum32"] => enumBlocks hin hout
  | ["pairs32"] => enumPairs hin hout
  | _ => loop hin hout
