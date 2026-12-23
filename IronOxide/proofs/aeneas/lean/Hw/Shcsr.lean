import Hw.LinePend
open Aeneas Aeneas.Std Result

/-! # The two SHCSR drivers on the register model (2026-12-02)

`svc_clear_pending` and `stacking_fault_discard` are the two methods of
the hardware trait that write registers and are no action of `apply`
(`KernelArch::svc_clear_pending`, `stacking_fault_discard`). Until this
date each was volatile accesses inside the Kernel_Unsafe_Module, and what
the trait's contract on the register model asks of them (`RSpec`,
`RSpecP` of `Sched/ApplyHw.lean`, `Sched/ApplyPend.lean`: they leave
every interrupt line's enable bit, priority and pending bit) was an
assumption. They are register drivers of `drivers.rs` now, translated in
`Hw/Drivers.lean`, and this file proves of the compiled functions on the
register model:

- `svc_clear_pending_spec`: SHCSR has bit 15 (SVCALLPENDED) clear and
  every other bit as it was; nothing is written when the bit is clear;
  no other register changes. The driver never fails.
- `stacking_fault_discard_spec`: when CFSR's bit 4 (MSTKERR) is set,
  SHCSR has bit 13 (MEMFAULTPENDED) clear and CFSR keeps only its
  MemManage byte; otherwise nothing is written.
- `svc_clear_pending_lines`, `stacking_fault_discard_lines`: **neither
  changes a line's enable bit, priority or pending bit.**

Not here: that `Mmio` is the register file (HW-05), and what clearing
the two pending bits does to the exceptions the processor takes (the
pending system exceptions are not in this model). -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

theorem a_cfsr : addr.CFSR.val = 3758157096 := by unfold addr.CFSR; rfl
/-- A write to CFSR clears the bits written and keeps the others (write
one to clear). -/
theorem w_cfsr (s : RegFile) (v : U32) :
    s.write addr.CFSR v =
      { s with mem := (Function.update s.mem 3758157096 (s.mem 3758157096 &&& ~~~v)) } := by
  unfold RegFile.write
  have h1 : word addr.CFSR.val ISER = none := word_miss _ _ (by rw [a_cfsr]; unfold ISER; omega)
  have h2 : word addr.CFSR.val ICER = none := word_miss _ _ (by rw [a_cfsr]; unfold ICER; omega)
  have h3 : word addr.CFSR.val ISPR = none := word_miss _ _ (by rw [a_cfsr]; unfold ISPR; omega)
  have h4 : word addr.CFSR.val ICPR = none := word_miss _ _ (by rw [a_cfsr]; unfold ICPR; omega)
  have h5 : ¬ addr.CFSR.val = INTENSET := by rw [a_cfsr]; unfold INTENSET; omega
  have h6 : ¬ addr.CFSR.val = INTENCLR := by rw [a_cfsr]; unfold INTENCLR; omega
  have h7 : addr.CFSR.val = CFSRA := by rw [a_cfsr]; rfl
  simp only [h1, h2, h3, h4, h5, h6, h7, if_false, if_true]
  rfl

theorem shl_1_15 : (1#u32 <<< 15#i32 : Result U32) = ok 32768#u32 := by
  rfl

theorem shl_1_13 : (1#u32 <<< 13#i32 : Result U32) = ok 8192#u32 := by
  rfl

theorem shl_1_4 : (1#u32 <<< 4#i32 : Result U32) = ok 16#u32 := by
  rfl

/-- `svc_clear_pending`: SHCSR without bit 15 when it was set, else
nothing. -/
theorem svc_clear_pending_spec (s : RegFile) :
    drivers.svc_clear_pending model s = ok
      (if s.mem 3758157092 &&& 32768#u32 != 0#u32
       then { s with mem := Function.update s.mem 3758157092 (s.mem 3758157092 &&& ~~~32768#u32) }
       else s) := by
  unfold drivers.svc_clear_pending
  by_cases hb : (s.mem 3758157092 &&& 32768#u32 != 0#u32) = true
  · rw [if_pos hb]
    simp [model, lift, a_shcsr, w_shcsr, shl_1_15] at hb ⊢
    intro h0
    exact absurd h0 hb
  · rw [if_neg hb]
    simp [model, lift, a_shcsr, w_shcsr, shl_1_15] at hb ⊢
    intro h0
    exact absurd hb h0

/-- `stacking_fault_discard`: when CFSR.MSTKERR is set, SHCSR without bit
13 and CFSR without the bits of its MemManage byte that were set (the
driver writes that byte back, and the register clears the bits written:
the BusFault and UsageFault status are kept); else nothing. Until the
audit of 2026-12-20 the statement was that CFSR kept its MemManage byte
alone, the plain register's reading of the same write. -/
theorem stacking_fault_discard_spec (s : RegFile) :
    drivers.stacking_fault_discard model s = ok
      (if s.mem 3758157096 &&& 16#u32 != 0#u32
       then { s with mem := (Function.update
          (Function.update s.mem 3758157092 (s.mem 3758157092 &&& ~~~8192#u32))
          3758157096 (s.mem 3758157096 &&& ~~~(s.mem 3758157096 &&& 255#u32))) }
       else s) := by
  unfold drivers.stacking_fault_discard
  by_cases hb : (s.mem 3758157096 &&& 16#u32 != 0#u32) = true
  · rw [if_pos hb]
    simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, shl_1_13, shl_1_4] at hb ⊢
    intro h0
    exact absurd h0 hb
  · rw [if_neg hb]
    simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, shl_1_13, shl_1_4] at hb ⊢
    intro h0
    exact absurd hb h0

/-- **`svc_clear_pending` changes no interrupt line.** -/
theorem svc_clear_pending_lines {s s' : RegFile} (h : drivers.svc_clear_pending model s = ok s') :
    ∀ x, lineEn s' x = lineEn s x ∧ linePrio s' x = linePrio s x ∧ linePend s' x = linePend s x := by
  rw [svc_clear_pending_spec] at h
  have e := ok_inj h
  subst e
  intro x
  split <;> exact ⟨rfl, rfl, rfl⟩

/-- **`stacking_fault_discard` changes no interrupt line.** -/
theorem stacking_fault_discard_lines {s s' : RegFile}
    (h : drivers.stacking_fault_discard model s = ok s') :
    ∀ x, lineEn s' x = lineEn s x ∧ linePrio s' x = linePrio s x ∧ linePend s' x = linePend s x := by
  rw [stacking_fault_discard_spec] at h
  have e := ok_inj h
  subst e
  intro x
  split <;> exact ⟨rfl, rfl, rfl⟩

end Hw
