import Sched.SvcCall
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # The fault stubs on the machine: whose fault it is (2026-12-05)

`rsk_busfault_entry` and `rsk_usagefault_entry` hand their Rust half one
argument: whether the fault is the Kernel's. The stub model states which
value that is (`fault_stub`, `Sched/StubModel.lean`) and the stub's
machine code steps the model (`Sched/StubPaths.lean`). This file composes
the two with the exception entry of `Sched/ArmExc.lean`, on the machine
state, as `Sched/SvcCall.lean` does for the supervisor call:

- `exc_return_bit3`: the EXC_RETURN value an exception entry leaves in LR
  has bit 3 set exactly when the exception was taken from Thread mode.
- `fault_stub_to_call`: from the stub's first instruction, five
  instructions reach the call with R0 not zero exactly when PRIMASK was
  set or bit 3 of LR is clear.
- `fault_flag_machine`: **from the exception entry of a fault, the Rust
  half is called with the Kernel's-fault flag set exactly when the fault
  was taken from Handler mode or with PRIMASK set** (R14.3: a fault of a
  Job executing with interrupts enabled is attributed to its Partition,
  every other one to the Kernel).
- `fault_stub_from_call`: from the return of the Rust half with a plan
  that unwinds nothing, four instructions reach the exception return with
  the entry's EXC_RETURN in the PC.

Outside, as for the supervisor call: that the Rust half returns as a
callee must, and what `fault_core` does with the flag (Verus,
`fault_entry`). The MemManage stub, which also passes the faulting frame's
address, and the plan with an unwind are not composed here. Handwritten;
no `sorry`. -/

namespace Stub
open Arm

/-- **Bit 3 of the EXC_RETURN an entry leaves says the exception was
taken from Thread mode.** -/
theorem exc_return_bit3 (x : ExcIn) (a : Arm.St) :
    ((excReturn x a).toNat &&& 8 ≠ 0) ↔ x.thread = true := by
  unfold excReturn
  cases fpcaSet a <;> cases x.thread <;> cases onPsp x a <;> decide

/-- **The fault stub up to its call.** -/
theorem fault_stub_to_call (base : W) (c1 c2 u1 u2 : Nat) (a0 : Arm.St)
    (hit : a0.it = 0#8) (hpc : a0.pc = base + 0#32) (hsp8 : 8 ≤ a0.sp.toNat)
    (hal : a0.sp.toNat % 4 = 0) (hf : a0.hfnmi = false) (hl : a0.lspact = false)
    (ha : a0.aspen = true) (hc : a0.control.toNat < 8 ∧ a0.control.toNat / 2 % 2 = 0) :
    ∃ a5, run (codeAt base (faultCode c1 c2 u1 u2)) 5 a0 = some a5 ∧ a5.it = 0#8 ∧
      a5.pc = base + 14#32 ∧
      (a5.r 0 ≠ 0#32 ↔ (a0.primask = true ∨ a0.lr.toNat &&& 8 = 0)) := by
  obtain ⟨⟨a5, hrun, hit5, hpc5, hR⟩, _⟩ :=
    fault_to_call_run base c1 c2 u1 u2 (r_mOf a0 hal hf hl ha hc) hit hpc hsp8
  obtain ⟨hflag, _⟩ := fault_stub (mOf a0) (mOf a0) 0
  have e0 := hR.r 0 (by omega)
  have hbit : hasBit (mOf a0).lr 8 = decide (a0.lr.toNat &&& 8 ≠ 0) :=
    hasBit_nat _ _ a0.lr.isLt
  have hpm : (mOf a0).primask = a0.primask := rfl
  rw [hbit, hpm] at hflag
  refine ⟨a5, hrun, hit5, hpc5, ?_⟩
  have hz : a5.r 0 ≠ 0#32 ↔ (fault_to_call (mOf a0)).r 0 ≠ 0 := by
    constructor
    · intro h hm
      apply h
      apply BitVec.eq_of_toNat_eq
      rw [hm] at e0
      simp at e0
      simpa using e0.symm
    · intro h hm
      apply h
      rw [hm] at e0
      simp at e0
      omega
  rw [hz, hflag]
  simp

/-- **Whose fault it is, from the exception entry.** -/
theorem fault_flag_machine (base : W) (c1 c2 u1 u2 : Nat) (x : ExcIn) (a : Arm.St)
    (hpc : (excEntry x a).pc = base + 0#32) (hsp8 : 8 ≤ (excEntry x a).sp.toNat)
    (hal : (excEntry x a).sp.toNat % 4 = 0) (hf : (excEntry x a).hfnmi = false)
    (hl : a.lspact = false) (ha : a.aspen = true) :
    ∃ a5, run (codeAt base (faultCode c1 c2 u1 u2)) 5 (excEntry x a) = some a5 ∧ a5.it = 0#8 ∧
      a5.pc = base + 14#32 ∧ (a5.r 0 ≠ 0#32 ↔ (a.primask = true ∨ x.thread = false)) := by
  have hctl : (excEntry x a).control.toNat < 8 ∧ (excEntry x a).control.toNat / 2 % 2 = 0 := by
    show (BitVec.ofNat 32 (a.control.toNat % 2)).toNat < 8 ∧
      (BitVec.ofNat 32 (a.control.toNat % 2)).toNat / 2 % 2 = 0
    have : (BitVec.ofNat 32 (a.control.toNat % 2)).toNat = a.control.toNat % 2 := by
      simp only [BitVec.toNat_ofNat]; omega
    rw [this]; omega
  obtain ⟨a5, hrun, hit5, hpc5, hflag⟩ :=
    fault_stub_to_call base c1 c2 u1 u2 (excEntry x a) rfl hpc hsp8 hal hf hl ha hctl
  refine ⟨a5, hrun, hit5, hpc5, ?_⟩
  rw [hflag]
  have hb := exc_return_bit3 x a
  have hlr : (excEntry x a).lr = excReturn x a := rfl
  have hp : (excEntry x a).primask = a.primask := rfl
  rw [hlr, hp]
  constructor
  · rintro (h | h)
    · exact Or.inl h
    · right
      cases ht : x.thread with
      | false => rfl
      | true => exact absurd h (hb.mpr ht)
  · rintro (h | h)
    · exact Or.inl h
    · right
      by_contra hne
      have := hb.mp hne
      rw [h] at this; cases this

/-- **The fault stub from the return of its call to the exception
return**, for a plan without an unwind. `lr0` is the word the stub pushed
above R4. -/
theorem fault_stub_from_call (base : W) (c1 c2 u1 u2 : Nat) (b : Arm.St) (lr0 : W)
    (hit : b.it = 0#8) (hpc : b.pc = base + 18#32) (hhi : b.sp.toNat + 8 < 4294967296)
    (hal : b.sp.toNat % 4 = 0) (hf : b.hfnmi = false) (hl : b.lspact = false)
    (ha : b.aspen = true) (hc : b.control.toNat < 8 ∧ b.control.toNat / 2 % 2 = 0)
    (hr0 : b.r 0 = 0#32) (hpush : ∀ q, 4 * q = b.sp.toNat + 4 → wv b.mem q = lr0) :
    ∃ b3, run (codeAt base (faultCode c1 c2 u1 u2)) 4 b = some b3 ∧ b3.pc = lr0 ∧
      b3.psp = b.psp ∧ ∀ q, q < 1073741824 → wv b3.mem q = wv b.mem q := by
  obtain ⟨⟨b2, hrun2, hit2, hpc2, hR2⟩, _⟩ :=
    fault_after_call_run base c1 c2 u1 u2 (r_mOf b hal hf hl ha hc) hit hpc hhi
  have k0 : (kentry_after_call (mOf b)).r 0 = ((b.r 0).toNat : Int) := by
    simp [kentry_after_call, i_pop_r4_lr, mOf]
  have klr : (kentry_after_call (mOf b)).lr = ((wv b.mem ((b.sp.toNat + 4) / 4)).toNat : Int) := by
    simp only [kentry_after_call, i_pop_r4_lr, mOf]
    have : ((b.sp.toNat : Int) + 4).toNat / 4 = (b.sp.toNat + 4) / 4 := by omega
    rw [this]
  have e0 := hR2.r 0 (by omega)
  rw [k0, hr0] at e0
  have hz : b2.r 0 = 0#32 := BitVec.eq_of_toNat_eq (by simp [kset] at e0; simpa using e0.symm)
  rw [if_pos hz] at hpc2
  have elr := hR2.lr
  rw [klr, hpush ((b.sp.toNat + 4) / 4) (by omega)] at elr
  have hlr2 : b2.lr = lr0 := BitVec.eq_of_toNat_eq (by omega)
  obtain ⟨⟨b3, hrun3, hit3, hpc3, hR3⟩, _⟩ :=
    fault_return_run base c1 c2 u1 u2 hR2 hit2 hpc2
  refine ⟨b3, ?_, by rw [hpc3, hlr2], ?_, fun q hq => ?_⟩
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

end Stub
