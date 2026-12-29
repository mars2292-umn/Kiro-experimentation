import Hw.LinePend
import Mathlib.Tactic.IntervalCases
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
- `stacking_fault_discard_spec`: SHCSR has bits 12 to 14 (USGFAULTPENDED,
  MEMFAULTPENDED, BUSFAULTPENDED) clear and every other bit as it was, and
  CFSR is written back as read (the register clears the bits written); a
  register with nothing to clear is not written (`discarded`).
- `stacking_fault_discard_clear`: **whatever the two registers held, no
  configurable fault is pending afterwards and no fault status is left**
  (audit of 2026-12-22, H3). Until 2026-12-28 the driver cleared bit 13
  alone and only where it read CFSR's bit 4 (MSTKERR) set; the fault
  handlers clear CFSR before their core, so it then wrote nothing, and
  nothing ever cleared bits 12 and 14.
- `svc_clear_pending_clear`, `stacking_fault_discard_keeps_svc`: bit 15
  is clear after the first and kept by the second, so that after the two
  in the order `svc_of_ended_job_core` calls them bits 12 to 15 are clear
  (`Sched/EndedJobFaults.lean`).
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

theorem c_faults : FAULTS_PENDED = 28672#u32 := by
  unfold FAULTS_PENDED; rfl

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

/-- What `stacking_fault_discard` leaves of a register file: SHCSR
without bits 12 to 14 (28672) where one of them was set, and CFSR written
with the value read where it was not zero (write one to clear: the bits
read are the bits cleared). -/
def discarded (s : RegFile) : RegFile :=
  let t : RegFile :=
    if s.mem 3758157092 &&& 28672#u32 != 0#u32
    then { s with mem := Function.update s.mem 3758157092 (s.mem 3758157092 &&& ~~~28672#u32) }
    else s
  if s.mem 3758157096 != 0#u32
  then { t with mem := (Function.update t.mem 3758157096
          (s.mem 3758157096 &&& ~~~(s.mem 3758157096))) }
  else t

/-- `stacking_fault_discard` is `discarded`. Until 2026-12-28 the
statement was of the driver that asked CFSR.MSTKERR first: SHCSR without
bit 13 and CFSR without the set bits of its MemManage byte when that bit
was set, else nothing. -/
theorem stacking_fault_discard_spec (s : RegFile) :
    drivers.stacking_fault_discard model s = ok (discarded s) := by
  unfold drivers.stacking_fault_discard discarded
  by_cases hb : (s.mem 3758157092 &&& 28672#u32 != 0#u32) = true
  · by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, c_faults] at hb hc ⊢
      simp [hb, hc]
    · simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, c_faults] at hb hc ⊢
      simp [hb, hc]
  · by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, c_faults] at hb hc ⊢
      simp [hb, hc]
    · simp [model, lift, a_shcsr, a_cfsr, w_shcsr, w_cfsr, c_faults] at hb hc ⊢
      simp [hb, hc]

theorem andn_self (x : U32) : x &&& ~~~x = 0#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [show (0#u32).bv = 0#32 from rfl]
  generalize x.bv = y
  ext i hi
  simp

theorem andn_faults (x : U32) : (x &&& ~~~28672#u32) &&& 28672#u32 = 0#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [show (28672#u32).bv = 28672#32 from rfl, show (0#u32).bv = 0#32 from rfl]
  generalize x.bv = y
  ext i hi
  simp only [BitVec.getElem_and, BitVec.getElem_not]
  cases y[i] <;> cases (28672#32 : BitVec 32)[i] <;> simp

/-- **`stacking_fault_discard` leaves no configurable fault pending and no
fault status, from any state** (audit of 2026-12-22, H3): bits 12 to 14 of
SHCSR are clear and CFSR is zero, whether or not the fault handler has
cleared the status before. -/
theorem stacking_fault_discard_clear {s s' : RegFile}
    (h : drivers.stacking_fault_discard model s = ok s') :
    s'.mem 3758157092 &&& 28672#u32 = 0#u32 ∧ s'.mem 3758157096 = 0#u32 := by
  rw [stacking_fault_discard_spec] at h
  have e := ok_inj h
  subst e
  unfold discarded
  by_cases hb : (s.mem 3758157092 &&& 28672#u32 != 0#u32) = true
  · by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp only [if_pos hb, if_pos hc]
      refine ⟨?_, ?_⟩
      · rw [Function.update_of_ne (by decide), Function.update_self]
        exact andn_faults _
      · rw [Function.update_self]
        exact andn_self _
    · have hc' : s.mem 3758157096 = 0#u32 := by
        by_contra hne
        exact hc (bne_iff_ne.mpr hne)
      simp only [if_pos hb, if_neg hc]
      refine ⟨?_, ?_⟩
      · rw [Function.update_self]
        exact andn_faults _
      · rw [Function.update_of_ne (by decide)]
        exact hc'
  · have hb' : s.mem 3758157092 &&& 28672#u32 = 0#u32 := by
      by_contra hne
      exact hb (bne_iff_ne.mpr hne)
    by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp only [if_neg hb, if_pos hc]
      refine ⟨?_, ?_⟩
      · rw [Function.update_of_ne (by decide)]
        exact hb'
      · rw [Function.update_self]
        exact andn_self _
    · have hc' : s.mem 3758157096 = 0#u32 := by
        by_contra hne
        exact hc (bne_iff_ne.mpr hne)
      simp only [if_neg hb, if_neg hc]
      exact ⟨hb', hc'⟩

theorem andn_svc (x : U32) : (x &&& ~~~32768#u32) &&& 32768#u32 = 0#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [show (32768#u32).bv = 32768#32 from rfl, show (0#u32).bv = 0#32 from rfl]
  generalize x.bv = y
  ext i hi
  simp only [BitVec.getElem_and, BitVec.getElem_not]
  cases y[i] <;> cases (32768#32 : BitVec 32)[i] <;> simp

theorem andn_faults_svc (x : U32) : (x &&& ~~~28672#u32) &&& 32768#u32 = x &&& 32768#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [show (28672#u32).bv = 28672#32 from rfl, show (32768#u32).bv = 32768#32 from rfl]
  generalize x.bv = y
  ext i hi
  have hi' : i < 32 := hi
  interval_cases i <;> simp

/-- **`svc_clear_pending` leaves no supervisor call pending, from any
state**: bit 15 of SHCSR is clear afterwards. -/
theorem svc_clear_pending_clear {s s' : RegFile} (h : drivers.svc_clear_pending model s = ok s') :
    s'.mem 3758157092 &&& 32768#u32 = 0#u32 := by
  rw [svc_clear_pending_spec] at h
  have e := ok_inj h
  subst e
  by_cases hb : (s.mem 3758157092 &&& 32768#u32 != 0#u32) = true
  · rw [if_pos hb]
    simp only [Function.update_self]
    exact andn_svc _
  · rw [if_neg hb]
    by_contra hne
    exact hb (bne_iff_ne.mpr hne)

/-- `stacking_fault_discard` keeps bit 15 of SHCSR as it finds it (the
pending supervisor call is `svc_clear_pending`'s). -/
theorem stacking_fault_discard_keeps_svc {s s' : RegFile}
    (h : drivers.stacking_fault_discard model s = ok s') :
    s'.mem 3758157092 &&& 32768#u32 = s.mem 3758157092 &&& 32768#u32 := by
  rw [stacking_fault_discard_spec] at h
  have e := ok_inj h
  subst e
  unfold discarded
  by_cases hb : (s.mem 3758157092 &&& 28672#u32 != 0#u32) = true
  · by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp only [if_pos hb, if_pos hc]
      rw [Function.update_of_ne (by decide), Function.update_self]
      exact andn_faults_svc _
    · simp only [if_pos hb, if_neg hc]
      rw [Function.update_self]
      exact andn_faults_svc _
  · by_cases hc : (s.mem 3758157096 != 0#u32) = true
    · simp only [if_neg hb, if_pos hc]
      rw [Function.update_of_ne (by decide)]
    · simp only [if_neg hb, if_neg hc]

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
  unfold discarded
  dsimp only
  split <;> split <;> exact ⟨rfl, rfl, rfl⟩

end Hw
