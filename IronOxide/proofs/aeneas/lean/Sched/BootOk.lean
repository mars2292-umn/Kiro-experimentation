import Sched.CoreReal
import Sched.LevelsVectors
open Aeneas Aeneas.Std Result

/-! # When the boot succeeds (2026-12-16)

`Sched/CoreTotal.lean` proves that `boot_core` returns, and the theorems
from the boot suppose that it returned `true`. Here is when it does
(`boot_core_true`): the tables validate, the platform's boot checks and
the Reset's cause report nothing, the two checksums are the expected ones,
the DMA registers' addresses lie in their windows, the vectors agree with
the bindings, and the interrupt lines fit. Then the Kernel it returns is
the one `init` built. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type}
variable {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

theorem boot_core_true {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {b : Bool}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (b, k', hw', s'))
    (hv : ki.validate k = ok true) (hinfo : ∀ hw, ai.boot_info hw = ok 0#u32)
    (hchk : ∀ hw e, ai.boot_checks hw e = ok 0#u32) {c l : U32} {irqs : U16}
    (hc : ti.config_checksum tables = ok c) (hl : ti.layout_checksum tables = ok l)
    (hirq : ti.irq_count tables = ok irqs) (hmax : irqs.val ≤ 496)
    (hk : ∀ k1 k2, ki.init k = ok k1 → ki.boot_info k1 false false = ok k2 →
      ki.config_checksum k2 = ok c ∧ ki.layout_checksum k2 = ok l ∧
      arch.cm4.entry.dma_windows_ok ki ti k2 tables = ok true ∧
      arch.cm4.entry.vectors_ok ki ti k2 tables = ok true) :
    b = true ∧ ∃ k1, ki.init k = ok k1 ∧ ki.boot_info k1 false false = ok k' := by
  have hgt : ¬ irqs > arch.cm4.entry.MAX_IRQS := by unfold arch.cm4.entry.MAX_IRQS; scalar_tac
  unfold arch.cm4.entry.boot_core at h
  simp only [bind_eq_ok] at h
  obtain ⟨_, _, _, _, hw2, _, b1, h1, h⟩ := h
  cases ok_inj (h1.symm.trans hv)
  simp only [ite_true, bind_eq_ok] at h
  obtain ⟨_, _, _, _, k1, hi, info, h2, h⟩ := h
  cases ok_inj (h2.symm.trans (hinfo _))
  have z1 : (0#u32 &&& arch.cm4.entry.BOOT_INFO_DEBUGGER) = 0#u32 := by
    unfold arch.cm4.entry.BOOT_INFO_DEBUGGER; decide
  have z2 : (0#u32 &&& arch.cm4.entry.BOOT_INFO_WATCHDOG_RESET) = 0#u32 := by
    unfold arch.cm4.entry.BOOT_INFO_WATCHDOG_RESET; decide
  have z3 : (0#u32 &&& arch.cm4.entry.BOOT_INFO_LOCKUP_RESET) = 0#u32 := by
    unfold arch.cm4.entry.BOOT_INFO_LOCKUP_RESET; decide
  obtain ⟨_, q1, _, q2, k2, hb, _, _, _, _, f0, q3, _, q4, _, q5, f1, q6, _, q7, _, q8, f2, q9, _, q10,
    f3, q11, _, q12, f4, q13, _, q14, f5, q15, _, q16, f6, q17, _, q18, h⟩ := h
  cases ok_inj q1; cases ok_inj q2
  simp only [z1, z2, bne_self_eq_false] at hb
  obtain ⟨e1, e2, e3, e4⟩ := hk k1 k2 hi hb
  cases ok_inj (q3.symm.trans (hchk _ _)); cases ok_inj (q4.symm.trans e1)
  cases ok_inj (q5.symm.trans hc); cases ok_inj (q7.symm.trans e2)
  cases ok_inj (q8.symm.trans hl); cases ok_inj q10; cases ok_inj q12
  cases ok_inj (q14.symm.trans e3); cases ok_inj (q16.symm.trans e4)
  cases ok_inj (q18.symm.trans hirq)
  simp only [z2, z3, bne_self_eq_false, Bool.false_eq_true, ite_false, ite_true] at q6 q9 q11 q13 q15 q17
  cases ok_inj q6; cases ok_inj q9; cases ok_inj q11; cases ok_inj q13; cases ok_inj q15; cases ok_inj q17
  rw [ite_eq_right hgt, ite_eq_right (by simp)] at h
  simp only [bind_eq_ok] at h
  obtain ⟨_, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, h⟩ := h
  cases ok_inj h
  exact ⟨rfl, k1, hi, hb⟩

end P18
