import Sched.StubPaths

/-! # A Job starts and resumes with clean registers (R16.11; 2026-12-10)

Requirement 16.11: when the Kernel starts a Job, R4 to R11, S0 to S31 and
FPSCR are zero; when it resumes a Job that has no floating-point context,
S0 to S31 and FPSCR are zero. So no Job finds in a register what a Job of
another Partition left there.

This file states it of the processor model of `Sched/Arm.lean` running the
stubs' machine code (`Sched/StubCode.lean`), from the path theorems of
`Sched/StubPaths.lean` and the stub model's statements of the clears
(`irq_clear_spec`, `unwind_clear_spec`, `Sched/StubModel.lean`):

- `dispatch_starts_clean`: `rsk_irq_entry` from the instruction after its
  `cbz` (the plan names a frame) to its exception return: 32 instructions,
  after which R4 to R11, every S register and FPSCR are zero, PSP is the
  plan's frame and the return is made with the plan's EXC_RETURN.
- `unwind_resumes_clean`: `rsk_unwind` from the instruction after its
  `beq` (the resumed context has no floating-point context) to the test of
  the next plan: 24 instructions, after which every S register and FPSCR
  are zero.

What the exception return then does is the exception model's
(`Sched/ArmThread.lean`): with a basic frame it loads R0 to R3, R12, LR,
the PC and xPSR from the frame the Kernel wrote and leaves the registers
stated here. The Verus counterpart is `regs_cleared` and `fp_cleared` in
`theorem_irq_stub` and `theorem_unwind` (`stub_model.rs`).

Assumed, as in the path theorems: the relation `R` at the start (Handler
mode, an aligned main stack, no lazy floating-point state preservation
pending, FPCCR.ASPEN set). Handwritten; no `sorry`. -/

namespace Stub
open Arm

/-- A machine word whose value is zero as a natural number is zero. -/
theorem w_zero {x : W} (h : ((x.toNat : Nat) : Int) = 0) : x = 0#32 := by
  apply BitVec.eq_of_toNat_eq
  simp only [BitVec.toNat_ofNat]
  omega

/-- **A Job starts with R4 to R11, S0 to S31 and FPSCR zero** (R16.11), on
the machine. -/
theorem dispatch_starts_clean (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32)
    (h4 : (a.r 0).toNat % 4 = 0) (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0)
    (hm : a.primask = true) :
    ∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 32 a = some a' ∧ a'.pc = a.r 2 ∧
      (∀ i, 4 ≤ i → i ≤ 11 → a'.r i = 0#32) ∧ (∀ k, k < 32 → a'.s k = 0#32) ∧
      a'.fpscr = 0#32 ∧ a'.psp = a.r 0 ∧ a'.primask = false ∧ a'.faultmask = true := by
  obtain ⟨⟨a1, hrun1, hit1, hpc1, hR1⟩, _⟩ := irq_clear_run base c1 c2 u1 u2 hR hit hpc hm
  obtain ⟨k1, k2, k3, k4, k5, k6, k7, k8, k9, k10, k11⟩ := irq_clear_spec m
  have e0 : (a1.r 0).toNat = (a.r 0).toNat := by
    have y1 := hR1.r 0 (by omega)
    have y0 := hR.r 0 (by omega)
    rw [k1 0, if_neg (by omega)] at y1
    omega
  have e1 : (a1.r 1).toNat = (a.r 1).toNat := by
    have y1 := hR1.r 1 (by omega)
    have y0 := hR.r 1 (by omega)
    rw [k1 1, if_neg (by omega)] at y1
    omega
  have e2 : a1.r 2 = a.r 2 := by
    have y1 := hR1.r 2 (by omega)
    have y0 := hR.r 2 (by omega)
    rw [k1 2, if_neg (by omega)] at y1
    apply BitVec.eq_of_toNat_eq
    omega
  have hm1 : a1.primask = true := by rw [← hR1.primask, k9, hR.primask]; exact hm
  obtain ⟨⟨a2, hrun2, _, hpc2, hR2⟩, _⟩ :=
    irq_dispatch_run base c1 c2 u1 u2 hR1 hit1 hpc1 (by omega) ⟨by omega, by omega⟩ hm1
  have hrun : run (codeAt base (irqCode c1 c2 u1 u2)) (25 + 7) a = some a2 := by
    rw [run_add _ 25 7 a a1 hrun1]; exact hrun2
  have dr : ∀ i, (irq_dispatch (irq_clear m)).r i = (irq_clear m).r i := fun _ => rfl
  have dfp : (irq_dispatch (irq_clear m)).fp = (irq_clear m).fp := rfl
  have dfl : (irq_dispatch (irq_clear m)).fplo = (irq_clear m).fplo := rfl
  have dfs : (irq_dispatch (irq_clear m)).fpscr = (irq_clear m).fpscr := rfl
  refine ⟨a2, hrun, by rw [hpc2, e2], ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro i h4' h11
    have y := hR2.r i (by omega)
    rw [dr, k1 i, if_pos ⟨h4', h11⟩] at y
    exact w_zero (by omega)
  · intro k hk
    by_cases c : k < 16
    · have y := hR2.fplo k c
      rw [dfl, k3 k c] at y
      exact w_zero (by omega)
    · have y := hR2.fp (k - 16) (by omega)
      rw [dfp, k2 (k - 16) (by omega), show 16 + (k - 16) = k by omega] at y
      exact w_zero (by omega)
  · have y := hR2.fpscr
    rw [dfs, k4] at y
    exact w_zero (by omega)
  · have y := hR2.psp
    have yp : (irq_dispatch (irq_clear m)).psp = (irq_clear m).r 0 := rfl
    have y0 := hR.r 0 (by omega)
    rw [yp, k1 0, if_neg (by omega)] at y
    apply BitVec.eq_of_toNat_eq
    omega
  · rw [← hR2.primask]; rfl
  · rw [← hR2.faultmask]; rfl

/-- **A Job with no floating-point context resumes with S0 to S31 and FPSCR
zero** (R16.11), on the machine: `rsk_unwind` from the instruction after
its `beq`, not taken, to the test of the next plan. -/
theorem unwind_resumes_clean (base : W) (c1 c2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 34#32)
    (hhi : a.sp.toNat + 40 < 4294967296) (h4 : (a.r 0).toNat % 4 = 0)
    (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0) (hm : a.primask = true) :
    ∃ a', run (codeAt base (unwindCode c1 c2)) 24 a = some a' ∧
      (∀ k, k < 32 → a'.s k = 0#32) ∧ a'.fpscr = 0#32 ∧ a'.psp = a.r 0 := by
  obtain ⟨⟨a1, hrun1, hit1, hpc1, hR1⟩, _⟩ := unwind_clear_run base c1 c2 hR hit hpc hm
  obtain ⟨c1', c2', c3, c4, c5, c6, c7, c8, c9, c10, c11, c12⟩ := unwind_clear_spec m
  have e0 : (a1.r 0).toNat = (a.r 0).toNat := by
    have y1 := hR1.r 0 (by omega)
    have y0 := hR.r 0 (by omega)
    rw [c4 0 (by omega)] at y1
    omega
  have e1 : (a1.r 1).toNat = (a.r 1).toNat := by
    have y1 := hR1.r 1 (by omega)
    have y0 := hR.r 1 (by omega)
    rw [c4 1 (by omega)] at y1
    omega
  have esp : a1.sp.toNat = a.sp.toNat := by
    have y1 := hR1.sp
    have y0 := hR.sp
    rw [c6] at y1
    omega
  have hm1 : a1.primask = true := by rw [← hR1.primask, c9, hR.primask]; exact hm
  obtain ⟨⟨a2, hrun2, _, _, hR2⟩, _⟩ :=
    unwind_rest_run base c1 c2 hR1 hit1 hpc1 (by omega) (by omega) ⟨by omega, by omega⟩ hm1
  have hrun : run (codeAt base (unwindCode c1 c2)) (18 + 6) a = some a2 := by
    rw [run_add _ 18 6 a a1 hrun1]; exact hrun2
  have dfp : (unwind_rest (unwind_clear m)).fp = (unwind_clear m).fp := rfl
  have dfl : (unwind_rest (unwind_clear m)).fplo = (unwind_clear m).fplo := rfl
  have dfs : (unwind_rest (unwind_clear m)).fpscr = (unwind_clear m).fpscr := rfl
  refine ⟨a2, hrun, ?_, ?_, ?_⟩
  · intro k hk
    by_cases c : k < 16
    · have y := hR2.fplo k c
      rw [dfl, c2' k c] at y
      exact w_zero (by omega)
    · have y := hR2.fp (k - 16) (by omega)
      rw [dfp, c1' (k - 16) (by omega), show 16 + (k - 16) = k by omega] at y
      exact w_zero (by omega)
  · have y := hR2.fpscr
    rw [dfs, c3] at y
    exact w_zero (by omega)
  · have y := hR2.psp
    have yp : (unwind_rest (unwind_clear m)).psp = (unwind_clear m).r 0 := by
      simp [unwind_rest, i_cmp_imm, i_isb, i_msr_control, i_msr_psp, i_pop_r3_r11_lr]
    have y0 := hR.r 0 (by omega)
    rw [yp, c4 0 (by omega)] at y
    apply BitVec.eq_of_toNat_eq
    omega

end Stub
