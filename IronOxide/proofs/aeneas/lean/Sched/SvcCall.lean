import Sched.StubPaths
import Sched.StubExc
import Sched.SvcReply
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # A supervisor call of a Job: the stub's machine code with the exception model (2026-12-03)

Three things are proven apart about a supervisor call: the exception
entry and return (`Sched/SvcReply.lean`), the stub's machine code
(`Sched/StubPaths.lean`: each stretch of `rsk_svc_entry` steps the stub
model), and the handler (`svc_core`, Verus `svc_served`). This file
composes the first two on the machine state of `Sched/Arm.lean`.

- `mOf`, `r_mOf`: the stub model's state read off a machine state, for
  which the refinement relation holds.
- `svc_stub_to_call`: from the stub's first instruction with the
  EXC_RETURN of a Job in LR, six instructions reach the call with R0 the
  process stack pointer and R1 the EXC_RETURN, R4 and LR pushed on the
  main stack, and every other word of memory as it was.
- `svc_stub_from_call`: from the instruction after the call, with R0 zero
  (no unwind) and the two pushed words as they were, four instructions
  reach the exception return with the EXC_RETURN in the PC, the process
  stack pointer and memory as the Rust half left them.
- `svc_stub_to_unwind` (2026-12-03): with R0 not zero, three instructions
  reach `rsk_unwind` with the plan in R0, LR the entry's EXC_RETURN and the
  main stack pointer as at the stub's entry.
- `svc_call_machine`: **a Job's supervisor call, from the exception entry
  to the return.** The Rust half is called with R0 pointing at a frame
  whose first four words are the Job's R0 to R3; if it returns as a
  callee must (`RustHalf`: to the instruction after the call, with the
  main stack pointer, the two pushed words, the process stack pointer,
  CONTROL and the frame's last six words as they were, and R0 zero), the
  Job resumes at the instruction after its `svc` with R0 and R1 the first
  two words the Rust half left in the frame, R1 its own where the second
  word is as at the call, and R2, R3, R12, LR, the process stack pointer
  and the flags as they were at the call; and, since
  2026-12-06, with R4 to R11 and S16 to S31 as they were (R4 through the
  word the stub pushes and pops; the others because the stub leaves them
  and `RustHalf` now says the callee does).

What stays outside: that the Rust half (`rsk_svc_rust`, the shell and
`svc_core`) returns as `RustHalf` says, which is the calling convention of
the compiled code and the shell's frame writes (G1, G6; the handler's
reply is `svc_served` in Verus; since 2026-12-15 `Sched/SvcServe.lean`
proves the frame writes of the translated shell and takes the compiler's
part alone), and the instruction at the Job's `svc` itself. Until
2026-12-17 `RustHalf` allowed a change of the first word only, so that the
time base's service, whose reply is two words, never met it. For a Job with CONTROL.FPCA clear, the stub's call a `bl`, and a
frame that does not overlap the two words the stub pushes. The plan with
an unwind (R0 not zero) is not composed here. Handwritten; no `sorry`. -/

namespace Stub
open Arm

/-- The stub model's state read off a machine state. -/
def mOf (a : Arm.St) : M :=
  { r := fun i => ((a.r i).toNat : Int), sp := (a.sp.toNat : Int), lr := (a.lr.toNat : Int),
    psp := (a.psp.toNat : Int), control := (a.control.toNat : Int),
    ipsr := (a.ipsr.toNat : Int), primask := a.primask, faultmask := a.faultmask, z := a.z,
    fp := fun i => ((a.s (16 + i)).toNat : Int),
    fplo := fun i => ((a.s i).toNat : Int), fpscr := (a.fpscr.toNat : Int),
    mem := fun x => ((wv a.mem (x.toNat / 4)).toNat : Int) }

/-- The refinement relation holds between a machine state in Handler mode
on an aligned main stack and its reading. -/
theorem r_mOf (a : Arm.St) (hal : a.sp.toNat % 4 = 0) (hf : a.hfnmi = false)
    (hl : a.lspact = false) (ha : a.aspen = true)
    (hc : a.control.toNat < 8 ∧ a.control.toNat / 2 % 2 = 0) : R 0 (fun _ => 0) a (mOf a) := by
  refine ⟨fun i _ => by simp [mOf], rfl, rfl, rfl, by simp [mOf], rfl, rfl, rfl, rfl,
    fun i _ => rfl, fun i _ => rfl, rfl, fun k _ => ?_, hal, hf, hl, ha, hc⟩
  show ((wv a.mem ((4 * (k : Int)).toNat / 4)).toNat : Int) = _
  have : (4 * (k : Int)).toNat / 4 = k := by omega
  rw [this]

/-- The EXC_RETURN of a Job has bit 2 set: the frame is on the process
stack. -/
theorem job_return_bit (a : Arm.St) (hlr : a.lr = 0xFFFFFFFD#32) : hasBit (mOf a).lr 4 = true := by
  show hasBit ((a.lr.toNat : Nat) : Int) 4 = true
  rw [hlr, hasBit_nat _ _ (by decide)]
  decide

/-- **The stub up to its call.** -/
theorem svc_stub_to_call (base : W) (c1 c2 u1 u2 : Nat) (a0 : Arm.St)
    (hit : a0.it = 0#8) (hpc : a0.pc = base + 0#32) (hsp8 : 8 ≤ a0.sp.toNat)
    (hal : a0.sp.toNat % 4 = 0) (hf : a0.hfnmi = false) (hl : a0.lspact = false)
    (ha : a0.aspen = true) (hc : a0.control.toNat < 8 ∧ a0.control.toNat / 2 % 2 = 0)
    (hlr : a0.lr = 0xFFFFFFFD#32) :
    ∃ a6, run (codeAt base (svcCode c1 c2 u1 u2)) 6 a0 = some a6 ∧ a6.it = 0#8 ∧
      a6.pc = base + 18#32 ∧ a6.r 0 = a0.psp ∧ a6.r 1 = a0.lr ∧
      a6.sp.toNat + 8 = a0.sp.toNat ∧ a6.psp = a0.psp ∧ a6.control = a0.control ∧
      a6.hfnmi = false ∧ a6.lspact = false ∧ a6.aspen = true ∧
      (∀ q, q < 1073741824 → 4 * q + 8 ≠ a0.sp.toNat → 4 * q + 4 ≠ a0.sp.toNat →
        wv a6.mem q = wv a0.mem q) ∧
      (∀ q, 4 * q + 4 = a0.sp.toNat → wv a6.mem q = a0.lr) ∧
      (∀ q, 4 * q + 8 = a0.sp.toNat → wv a6.mem q = a0.r 4) ∧
      (∀ i, 4 ≤ i → i ≤ 11 → a6.r i = a0.r i) ∧
      (∀ i, i < 16 → a6.s (16 + i) = a0.s (16 + i)) := by
  have hb4 := job_return_bit a0 hlr
  obtain ⟨⟨a6, hrun, hit6, hpc6, hR⟩, _⟩ :=
    svc_to_call_run base c1 c2 u1 u2 (r_mOf a0 hal hf hl ha hc) hit hpc hsp8
  have m0 : (svc_to_call (mOf a0)).r 0 = (a0.psp.toNat : Int) := by
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have m1 : (svc_to_call (mOf a0)).r 1 = (a0.lr.toNat : Int) := by
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have msp : (svc_to_call (mOf a0)).sp = (a0.sp.toNat : Int) - 8 := by
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have mpsp : (svc_to_call (mOf a0)).psp = (a0.psp.toNat : Int) := by
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have mctl : (svc_to_call (mOf a0)).control = (a0.control.toNat : Int) := by
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have mmem : ∀ x : Int, (svc_to_call (mOf a0)).mem x =
      if x = (a0.sp.toNat : Int) - 8 then ((a0.r 4).toNat : Int)
      else if x = (a0.sp.toNat : Int) - 8 + 4 then (a0.lr.toNat : Int)
      else ((wv a0.mem (x.toNat / 4)).toNat : Int) := by
    intro x
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have mri : ∀ i, 4 ≤ i → (svc_to_call (mOf a0)).r i = ((a0.r i).toNat : Int) := by
    intro i hi
    have h0 : i ≠ 0 := by omega
    have h1 : i ≠ 1 := by omega
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf, h0, h1]
  have mfp : ∀ i, (svc_to_call (mOf a0)).fp i = ((a0.s (16 + i)).toNat : Int) := by
    intro i
    simp only [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]
    simp [mOf]
  have e0 := hR.r 0 (by omega)
  have e1 := hR.r 1 (by omega)
  have esp := hR.sp
  have epsp := hR.psp
  have ectl := hR.control
  rw [m0] at e0
  rw [m1] at e1
  rw [msp] at esp
  rw [mpsp] at epsp
  rw [mctl] at ectl
  refine ⟨a6, hrun, hit6, hpc6, BitVec.eq_of_toNat_eq (by omega), BitVec.eq_of_toNat_eq (by omega),
    by omega, BitVec.eq_of_toNat_eq (by omega), BitVec.eq_of_toNat_eq (by omega), hR.hf, hR.lsp,
    hR.asp, fun q hq h8 h4 => ?_, fun q h4 => ?_, fun q h8 => ?_, fun i h4 h11 => ?_,
    fun i hi => ?_⟩
  · have em := hR.mem q hq
    rw [mmem, if_neg (by omega), if_neg (by omega)] at em
    have : (4 * (q : Int)).toNat / 4 = q := by omega
    rw [this] at em
    exact BitVec.eq_of_toNat_eq (by omega)
  · have em := hR.mem q (by have := a0.sp.isLt; omega)
    rw [mmem, if_neg (by omega), if_pos (by omega)] at em
    exact BitVec.eq_of_toNat_eq (by omega)
  · have em := hR.mem q (by have := a0.sp.isLt; omega)
    rw [mmem, if_pos (by omega)] at em
    exact BitVec.eq_of_toNat_eq (by omega)
  · have e := hR.r i (by omega)
    rw [mri i h4] at e
    exact BitVec.eq_of_toNat_eq (by omega)
  · have e := hR.fp i hi
    rw [mfp i] at e
    exact BitVec.eq_of_toNat_eq (by omega)

/-- **The stub from the return of its call to the exception return**, for
a plan without an unwind (R0 zero). `lr0` is the word the stub pushed
above R4. -/
theorem svc_stub_from_call (base : W) (c1 c2 u1 u2 : Nat) (b : Arm.St) (lr0 : W)
    (hit : b.it = 0#8) (hpc : b.pc = base + 22#32) (hhi : b.sp.toNat + 8 < 4294967296)
    (hal : b.sp.toNat % 4 = 0) (hf : b.hfnmi = false) (hl : b.lspact = false)
    (ha : b.aspen = true) (hc : b.control.toNat < 8 ∧ b.control.toNat / 2 % 2 = 0)
    (hr0 : b.r 0 = 0#32) (hpush : ∀ q, 4 * q = b.sp.toNat + 4 → wv b.mem q = lr0) :
    ∃ b3, run (codeAt base (svcCode c1 c2 u1 u2)) 4 b = some b3 ∧ b3.pc = lr0 ∧
      b3.psp = b.psp ∧ (∀ q, q < 1073741824 → wv b3.mem q = wv b.mem q) ∧
      b3.r 4 = wv b.mem (b.sp.toNat / 4) ∧
      (∀ i, 5 ≤ i → i ≤ 11 → b3.r i = b.r i) ∧
      (∀ i, i < 16 → b3.s (16 + i) = b.s (16 + i)) := by
  obtain ⟨⟨b2, hrun2, hit2, hpc2, hR2⟩, _⟩ :=
    svc_after_call_run base c1 c2 u1 u2 (r_mOf b hal hf hl ha hc) hit hpc hhi
  have k0 : (kentry_after_call (mOf b)).r 0 = ((b.r 0).toNat : Int) := by
    simp [kentry_after_call, i_pop_r4_lr, mOf]
  have klr : (kentry_after_call (mOf b)).lr = ((wv b.mem ((b.sp.toNat + 4) / 4)).toNat : Int) := by
    simp only [kentry_after_call, i_pop_r4_lr, mOf]
    have : ((b.sp.toNat : Int) + 4).toNat / 4 = (b.sp.toNat + 4) / 4 := by omega
    rw [this]
  have kpsp : (kentry_after_call (mOf b)).psp = (b.psp.toNat : Int) := rfl
  have kmem : ∀ x, (kentry_after_call (mOf b)).mem x = ((wv b.mem (x.toNat / 4)).toNat : Int) :=
    fun _ => rfl
  have e0 := hR2.r 0 (by omega)
  rw [k0, hr0] at e0
  have hz : b2.r 0 = 0#32 := BitVec.eq_of_toNat_eq (by simp [kset] at e0; simpa using e0.symm)
  rw [if_pos hz] at hpc2
  have elr := hR2.lr
  rw [klr, hpush ((b.sp.toNat + 4) / 4) (by omega)] at elr
  have hlr2 : b2.lr = lr0 := BitVec.eq_of_toNat_eq (by omega)
  obtain ⟨⟨b3, hrun3, hit3, hpc3, hR3⟩, _⟩ :=
    svc_return_run base c1 c2 u1 u2 hR2 hit2 hpc2
  have hk : ∀ i, kset (fun _ => (0 : Int)) 4 0 i = 0 := by
    intro i; unfold kset; split <;> rfl
  refine ⟨b3, ?_, by rw [hpc3, hlr2], ?_, fun q hq => ?_, ?_, fun i h5 h11 => ?_, fun i hi => ?_⟩
  rotate_left 3
  · have e := hR3.r 4 (by omega)
    have m4 : (kentry_return (kentry_after_call (mOf b))).r 4
        = ((wv b.mem (b.sp.toNat / 4)).toNat : Int) := by
      simp [kentry_return, i_dsb, kentry_after_call, i_pop_r4_lr, mOf]
    rw [m4, hk] at e
    exact BitVec.eq_of_toNat_eq (by omega)
  · have e := hR3.r i (by omega)
    have h4 : i ≠ 4 := by omega
    have mi : (kentry_return (kentry_after_call (mOf b))).r i = ((b.r i).toNat : Int) := by
      simp [kentry_return, i_dsb, kentry_after_call, i_pop_r4_lr, mOf, h4]
    rw [mi, hk] at e
    exact BitVec.eq_of_toNat_eq (by omega)
  · have e := hR3.fp i hi
    have mf : (kentry_return (kentry_after_call (mOf b))).fp i = ((b.s (16 + i)).toNat : Int) := rfl
    rw [mf] at e
    exact BitVec.eq_of_toNat_eq (by omega)
  · rw [show (4 : Nat) = 2 + 2 from rfl, run_add _ 2 2 b b2 hrun2]
    exact hrun3
  · have e := hR3.psp
    have : (kentry_return (kentry_after_call (mOf b))).psp = (b.psp.toNat : Int) := rfl
    rw [this] at e
    exact BitVec.eq_of_toNat_eq (by omega)
  · have e := hR3.mem q hq
    have : (kentry_return (kentry_after_call (mOf b))).mem (4 * (q : Int))
        = ((wv b.mem ((4 * (q : Int)).toNat / 4)).toNat : Int) := rfl
    rw [this] at e
    have h4 : (4 * (q : Int)).toNat / 4 = q := by omega
    rw [h4] at e
    exact BitVec.eq_of_toNat_eq (by omega)

/-- **The stub from the return of its call to the unwind**, for a plan
that unwinds (R0 not zero): three instructions reach the branch's target
(`rsk_unwind`) with the plan still in R0, LR the word the stub pushed
(the entry's EXC_RETURN), the main stack pointer as at the stub's entry,
and the process stack pointer and memory as the Rust half left them. -/
theorem svc_stub_to_unwind (base : W) (c1 c2 u1 u2 : Nat) (b : Arm.St) (lr0 : W)
    (hit : b.it = 0#8) (hpc : b.pc = base + 22#32) (hhi : b.sp.toNat + 8 < 4294967296)
    (hal : b.sp.toNat % 4 = 0) (hf : b.hfnmi = false) (hl : b.lspact = false)
    (ha : b.aspen = true) (hc : b.control.toNat < 8 ∧ b.control.toNat / 2 % 2 = 0)
    (hr0 : b.r 0 ≠ 0#32) (hpush : ∀ q, 4 * q = b.sp.toNat + 4 → wv b.mem q = lr0)
    (hu : IsBw u1 u2) :
    ∃ b3, run (codeAt base (svcCode c1 c2 u1 u2)) 3 b = some b3 ∧
      b3.pc = base + (32#32 + brOff u1 u2) ∧ b3.r 0 = b.r 0 ∧ b3.lr = lr0 ∧
      b3.sp.toNat = b.sp.toNat + 8 ∧ b3.psp = b.psp ∧
      ∀ q, q < 1073741824 → wv b3.mem q = wv b.mem q := by
  obtain ⟨⟨b2, hrun2, hit2, hpc2, hR2⟩, _⟩ :=
    svc_after_call_run base c1 c2 u1 u2 (r_mOf b hal hf hl ha hc) hit hpc hhi
  have k0 : (kentry_after_call (mOf b)).r 0 = ((b.r 0).toNat : Int) := by
    simp [kentry_after_call, i_pop_r4_lr, mOf]
  have klr : (kentry_after_call (mOf b)).lr = ((wv b.mem ((b.sp.toNat + 4) / 4)).toNat : Int) := by
    simp only [kentry_after_call, i_pop_r4_lr, mOf]
    have : ((b.sp.toNat : Int) + 4).toNat / 4 = (b.sp.toNat + 4) / 4 := by omega
    rw [this]
  have ksp : (kentry_after_call (mOf b)).sp = (b.sp.toNat : Int) + 8 := rfl
  have e0 := hR2.r 0 (by omega)
  rw [k0] at e0
  have h20 : b2.r 0 = b.r 0 := BitVec.eq_of_toNat_eq (by simp [kset] at e0; omega)
  rw [if_neg (by rw [h20]; exact hr0)] at hpc2
  have elr := hR2.lr
  rw [klr, hpush ((b.sp.toNat + 4) / 4) (by omega)] at elr
  have hlr2 : b2.lr = lr0 := BitVec.eq_of_toNat_eq (by omega)
  have esp := hR2.sp
  rw [ksp] at esp
  have epsp := hR2.psp
  have kpsp : (kentry_after_call (mOf b)).psp = (b.psp.toNat : Int) := rfl
  rw [kpsp] at epsp
  have hst := svc_to_unwind_step base c1 c2 u1 u2 hit2 hpc2 hu
  refine ⟨{ b2 with pc := base + (32#32 + brOff u1 u2), it := 0#8 }, ?_, rfl, h20, hlr2, by
    show b2.sp.toNat = _
    omega, BitVec.eq_of_toNat_eq (by show b2.psp.toNat = _; omega), fun q hq => ?_⟩
  · rw [show (3 : Nat) = 2 + 1 from rfl, run_add _ 2 1 b b2 hrun2]
    simp [run, hst]
  · have e := hR2.mem q hq
    have : (kentry_after_call (mOf b)).mem (4 * (q : Int))
        = ((wv b.mem ((4 * (q : Int)).toNat / 4)).toNat : Int) := rfl
    rw [this] at e
    have h4 : (4 * (q : Int)).toNat / 4 = q := by omega
    rw [h4] at e
    show wv b2.mem q = wv b.mem q
    exact BitVec.eq_of_toNat_eq (by omega)

/-- What the Rust half of the supervisor call leaves when it returns to
the stub with a plan that unwinds nothing: `c` is the state at the call
(R0 the frame's address), `b` the state at the instruction after it. The
main stack pointer, the word the stub pushed for LR, the process stack
pointer and CONTROL are as they were, R0 is zero, and of the frame only
its first two words (the reply) may differ; the second differs for the
reading of the time base alone (`svcRust_words`). Since 2026-12-06 (the audit of
2026-12-05, finding 110) also what a callee keeps under the procedure
call standard and the stub relies on for the Job's context: R5 to R11
and S16 to S31 are as at the call, and so is the word the stub pushed for
R4 (the callee may use R4 itself; the stub pops it from that word). -/
def RustHalf (base : W) (c b : Arm.St) : Prop :=
  b.it = 0#8 ∧ b.pc = base + 22#32 ∧ b.sp = c.sp ∧ b.psp = c.psp ∧ b.control = c.control ∧
  b.hfnmi = false ∧ b.lspact = false ∧ b.aspen = true ∧ b.r 0 = 0#32 ∧
  wv b.mem ((c.sp.toNat + 4) / 4) = wv c.mem ((c.sp.toNat + 4) / 4) ∧
  (∀ k, 2 ≤ k → k < 8 → wv b.mem ((c.r 0).toNat / 4 + k) = wv c.mem ((c.r 0).toNat / 4 + k)) ∧
  wv b.mem (c.sp.toNat / 4) = wv c.mem (c.sp.toNat / 4) ∧
  (∀ i, 5 ≤ i → i ≤ 11 → b.r i = c.r i) ∧
  (∀ i, i < 16 → b.s (16 + i) = c.s (16 + i))

set_option maxHeartbeats 4000000 in
/-- **A Job's supervisor call on the machine, from the exception entry to
the return**, for every service whose plan is zero. R0 and R1 are the two
words of the reply; a service that leaves the second word leaves the Job's
R1. -/
theorem svc_call_machine (base : W) (c1 c2 u1 u2 : Nat) (x : ExcIn) (a : Arm.St)
    (hth : x.thread = true) (hsp : spselSet a = true) (hfp : fpcaSet a = false)
    (hal : a.psp.toNat % 4 = 0) (hroom : 36 ≤ a.psp.toNat)
    (hvec : BitVec.ofNat 32 (x.vec.toNat / 2 * 2) = base + 0#32)
    (hmal : a.sp.toNat % 4 = 0) (hm8 : 8 ≤ a.sp.toNat)
    (hf : a.hfnmi = false) (hfat : x.fatal = false) (hl : a.lspact = false) (ha : a.aspen = true)
    (hdis : (framePtr x a).toNat + 32 + 8 ≤ a.sp.toNat ∨ a.sp.toNat ≤ (framePtr x a).toNat) :
    ∃ a6, run (codeAt base (svcCode c1 c2 u1 u2)) 6 (excEntry x a) = some a6 ∧
      a6.it = 0#8 ∧ a6.pc = base + 18#32 ∧ a6.r 0 = (excEntry x a).psp ∧
      a6.r 1 = 0xFFFFFFFD#32 ∧
      (∀ k, k < 4 → rdw a6.mem (a6.r 0 + BitVec.ofNat 32 (4 * k)) = a.r k) ∧
      ∀ b, RustHalf base a6 b →
        ∃ b3 c, run (codeAt base (svcCode c1 c2 u1 u2)) 4 b = some b3 ∧
          excReturnThread x.stkalign b3 = some c ∧
          c.r 0 = rdw b.mem (a6.r 0) ∧
          c.r 1 = rdw b.mem (a6.r 0 + 4#32) ∧
          (rdw b.mem (a6.r 0 + 4#32) = rdw a6.mem (a6.r 0 + 4#32) → c.r 1 = a.r 1) ∧
          (∀ i, i = 2 ∨ i = 3 ∨ i = 12 → c.r i = a.r i) ∧
          c.lr = a.lr ∧ c.pc = BitVec.ofNat 32 (x.ret.toNat / 2 * 2) ∧ c.psp = a.psp ∧
          c.ipsr = BitVec.ofNat 32 (x.xpsr.toNat % 512) ∧
          spselSet c = true ∧ fpcaSet c = false ∧
          (∀ i, 4 ≤ i → i ≤ 11 → c.r i = a.r i) ∧
          (∀ i, i < 16 → c.s (16 + i) = a.s (16 + i)) := by
  have hlt := a.psp.isLt
  have hslt := a.sp.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hcase⟩ := thread_frame x a hth hsp hfp hal hroom
  have hqr : 4 * q + 32 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, _, h, _⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  have hesp : (excEntry x a).sp = a.sp := by simp [excEntry, hop]
  have hlr : (excEntry x a).lr = 0xFFFFFFFD#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  have hctl : (excEntry x a).control.toNat < 8 ∧ (excEntry x a).control.toNat / 2 % 2 = 0 := by
    show (BitVec.ofNat 32 (a.control.toNat % 2)).toNat < 8 ∧
      (BitVec.ofNat 32 (a.control.toNat % 2)).toNat / 2 % 2 = 0
    have : (BitVec.ofNat 32 (a.control.toNat % 2)).toNat = a.control.toNat % 2 := by
      simp only [BitVec.toNat_ofNat]; omega
    rw [this]; omega
  have hhf : (excEntry x a).hfnmi = false := by
    show (a.hfnmi || x.fatal) = false
    rw [hf, hfat]; rfl
  obtain ⟨a6, hrun, hit6, hpc6, hr0, hr1, hsp6, hpsp6, hctl6, hf6, hl6, ha6, hkeep, hslot, hslot4,
      hreg6, hfp6⟩ :=
    svc_stub_to_call base c1 c2 u1 u2 (excEntry x a) rfl hvec (by rw [hesp]; exact hm8)
      (by rw [hesp]; exact hmal) hhf hl ha hctl hlr
  rw [hesp] at hsp6 hkeep hslot hslot4
  have her : ∀ i, 4 ≤ i → i ≤ 11 → (excEntry x a).r i = a.r i := by
    intro i h4 h11
    show (if i ≤ 3 ∨ i = 12 then x.unk.r i else a.r i) = a.r i
    rw [if_neg (by omega)]
  have hes : ∀ i, (excEntry x a).s i = a.s i := by
    intro i
    show (if fpcaSet a ∧ i < 16 then x.unk.s i else a.s i) = a.s i
    rw [if_neg (by rw [hfp]; simp)]
  have hr0n : (a6.r 0).toNat = 4 * q := by rw [hr0, hep, hq]
  -- a word of the frame, read by address
  have hw : ∀ (mem : W → BitVec 8) (k : Nat), k < 8 →
      rdw mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) = wv mem (q + k) := by
    intro mem k hk
    refine rdw_wv mem _ (q + k) ?_
    rw [hep, BitVec.toNat_add, hq, BitVec.toNat_ofNat]
    omega
  -- the frame's words are not the two the stub pushed
  have hfr : ∀ k, k < 8 → wv a6.mem (q + k) = wv (excEntry x a).mem (q + k) := by
    intro k hk
    exact hkeep (q + k) (by omega) (by rw [hq] at hdis; omega) (by rw [hq] at hdis; omega)
  refine ⟨a6, hrun, hit6, hpc6, hr0, hr1.trans hlr, fun k hk => ?_, fun b hb => ?_⟩
  · rw [hr0, hw a6.mem k (by omega), hfr k (by omega), ← hw (excEntry x a).mem k (by omega)]
    exact svc_request_words x a hth hsp hfp hal hroom k hk
  · obtain ⟨bit, bpc, bsp, bpsp, bctl, bhf, bl, ba, br0, bslot, bfr, bslot4, breg, bfp⟩ := hb
    have hbsp : b.sp.toNat + 8 = a.sp.toNat := by rw [bsp]; exact hsp6
    obtain ⟨b3, hrun3, hpc3, hpsp3, hmem3, h34, h3r, h3s⟩ :=
      svc_stub_from_call base c1 c2 u1 u2 b (excEntry x a).lr bit bpc (by omega) (by omega) bhf bl ba
        (by rw [bctl, hctl6]; exact hctl) br0
        (fun q' hq' => by
          have e : q' = (a6.sp.toNat + 4) / 4 := by rw [bsp] at hq'; omega
          rw [e, bslot]
          exact hslot _ (by omega))
    -- the Job's state with the second word the Rust half left in R1
    let a' : Arm.St := { a with r := fun i => if i = 1 then wv b.mem (q + 1) else a.r i }
    have hfp' : fpcaSet a' = false := hfp
    have hptr : framePtr x a' = framePtr x a := rfl
    have hep' : (excEntry x a').psp = (excEntry x a).psp := by
      have hop' : onPsp x a' = true := hop
      rw [hep, ← hptr]
      simp [excEntry, hop']
    have hlr' : (excEntry x a').lr = (excEntry x a).lr := rfl
    have hmem : ∀ k, 1 ≤ k → k < 8 →
        rdw b3.mem ((excEntry x a').psp + BitVec.ofNat 32 (4 * k)) =
          rdw (excEntry x a').mem ((excEntry x a').psp + BitVec.ofNat 32 (4 * k)) := by
      intro k h1 h8
      rw [hep', hw b3.mem k h8, hmem3 _ (by omega), hep, ← hptr,
        thread_frame_words x a' hfp' (by rw [hptr]; exact hq) hqr k h8]
      by_cases hk : k = 1
      · subst hk; rfl
      · have e1 := bfr k (by omega) h8
        have e : 4 * q / 4 = q := by omega
        rw [hr0n, e, hfr k h8, ← hw (excEntry x a).mem k h8, hep, thread_frame_words x a hfp hq hqr k h8] at e1
        rw [e1]
        interval_cases k <;> first | rfl | omega
    obtain ⟨c, hc, c0, c1', cr, c3, c4, c5, _, c7, _, _, _, _, c12, c13, _, cs⟩ :=
      svc_reply_roundtrip x a' b3 hth hsp hfp' hal hroom (by rw [hpc3, hlr'])
        (by rw [hpsp3, bpsp, hpsp6, hep']) hmem
    have e4 : (4#32 : W) = BitVec.ofNat 32 (4 * 1) := rfl
    have hc1 : c.r 1 = rdw b.mem (a6.r 0 + 4#32) := by
      rw [hr0, e4, hw b.mem 1 (by omega)]
      exact c1' 1 (by omega)
    have ha1 : rdw a6.mem (a6.r 0 + 4#32) = a.r 1 := by
      rw [hr0, e4, hw a6.mem 1 (by omega), hfr 1 (by omega), ← hw (excEntry x a).mem 1 (by omega)]
      exact svc_request_words x a hth hsp hfp hal hroom 1 (by omega)
    have c23 : ∀ i, i = 2 ∨ i = 3 ∨ i = 12 → c.r i = a.r i := by
      intro i hi
      rw [c1' i (by omega)]
      exact if_neg (by omega)
    refine ⟨b3, c, hrun3, hc, ?_, hc1, fun h => by rw [hc1, h, ha1], c23, c3, c4, c5, c7, c12, c13, fun i h4 h11 => ?_, fun i hi => ?_⟩
    rotate_left 1
    · rw [cr i (by omega)]
      by_cases h : i = 4
      · subst h
        rw [h34, bsp, bslot4, hslot4 (a6.sp.toNat / 4) (by omega), her 4 (by omega) (by omega)]
      · rw [h3r i (by omega) h11, breg i (by omega) h11, hreg6 i h4 h11, her i h4 h11]
    · rw [cs, h3s i hi, bfp i hi, hfp6 i hi, hes]
    rw [c0, hep']
    have h0 := hw b3.mem 0 (by omega)
    simp only [Nat.mul_zero, Nat.add_zero] at h0
    have h0' : (excEntry x a).psp + BitVec.ofNat 32 0 = (excEntry x a).psp := by simp
    rw [h0'] at h0
    rw [h0, hmem3 q (by omega), hr0]
    have hb0 := hw b.mem 0 (by omega)
    simp only [Nat.mul_zero, Nat.add_zero] at hb0
    rw [h0'] at hb0
    exact hb0.symm

end Stub
