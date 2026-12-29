import Hw.Shcsr
import Mathlib.Tactic.IntervalCases
open Aeneas Aeneas.Std Result

/-! # The system handlers' priorities and enables in the register file (2026-12-02)

Assumptions A3 and A8 of the Verification_Plan say of the system handlers
(MemManage, BusFault, UsageFault, SVCall) that they have the Kernel's
priority and are never disabled after boot. Both are four registers:
SHPR1 to SHPR3 hold the priorities, SHCSR's bits 16 to 18 the three fault
handlers' enables (the supervisor call has none). On the register model:

- `SysOk s`: the three priority registers are zero and SHCSR has bits 16
  to 18 set.
- `kep_sysok`: **`set_kernel_exception_priorities`
  (`Action::KernelExceptionPriorities`) leaves the register file so**,
  from any state.
- **No other register driver of the Kernel's actions undoes it**:
  `nvic_*_sysok` (the five drivers of the interrupt lines),
  `prigroup_sysok`, `nonbasethrdena_sysok`, `disdefwbuf_sysok`,
  `fpu_eager_sysok`, `mpu_background_sysok`, `dwt_sysok`, and the two
  drivers that write SHCSR itself, `svc_clear_pending_sysok` (clears bit
  15) and `stacking_fault_discard_sysok` (clears bits 12 to 14 and writes CFSR).

Not here: the drivers of TIMER0 (the Kernel reaches the time base through
a board's leaves, not through these), and anything that is not a register
driver. Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

/-- The system handlers have priority 0 and the three fault handlers are
enabled: SHPR1, SHPR2 and SHPR3 are zero and SHCSR has bits 16 to 18. -/
def SysOk (s : RegFile) : Prop :=
  s.mem 3758157080 = 0#u32 ∧ s.mem 3758157084 = 0#u32 ∧ s.mem 3758157088 = 0#u32 ∧
  s.mem 3758157092 &&& 458752#u32 = 458752#u32

/-- A state whose four registers are another's. -/
theorem SysOk.of_same {s s' : RegFile} (h : SysOk s)
    (e : s'.mem 3758157080 = s.mem 3758157080 ∧ s'.mem 3758157084 = s.mem 3758157084 ∧
      s'.mem 3758157088 = s.mem 3758157088 ∧ s'.mem 3758157092 = s.mem 3758157092) : SysOk s' := by
  obtain ⟨e1, e2, e3, e4⟩ := e
  unfold SysOk
  rw [e1, e2, e3, e4]
  exact h

theorem c458752 : (458752#u32).bv = 458752#32 := rfl

theorem or_enables (x : U32) :
    (x ||| 65536#u32 ||| 131072#u32 ||| 262144#u32) &&& 458752#u32 = 458752#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_or]
  rw [c458752, show (65536#u32).bv = 65536#32 from rfl, show (131072#u32).bv = 131072#32 from rfl,
    show (262144#u32).bv = 262144#32 from rfl]
  generalize x.bv = y
  ext i hi
  have hi' : i < 32 := hi
  interval_cases i <;> simp

theorem andn15_enables (x : U32) : (x &&& ~~~32768#u32) &&& 458752#u32 = x &&& 458752#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [c458752, show (32768#u32).bv = 32768#32 from rfl]
  generalize x.bv = y
  ext i hi
  have hi' : i < 32 := hi
  interval_cases i <;> simp

/-- Clearing the three pending bits of the configurable faults (bits 12 to
14: 28672) leaves the three enable bits (16 to 18). Until 2026-12-28 the
lemma was of bit 13 alone (`andn13_enables`), the one bit the discard
cleared. -/
theorem andn_faults_enables (x : U32) : (x &&& ~~~28672#u32) &&& 458752#u32 = x &&& 458752#u32 := by
  rw [U32.eq_equiv_bv_eq]
  simp only [UScalar.bv_and, UScalar.bv_not]
  rw [c458752, show (28672#u32).bv = 28672#32 from rfl]
  generalize x.bv = y
  ext i hi
  have hi' : i < 32 := hi
  interval_cases i <;> simp

/-- **`set_kernel_exception_priorities` gives the system handlers the
Kernel's priority and enables the three fault handlers**, from any state. -/
theorem kep_sysok {s s' : RegFile} (h : drivers.set_kernel_exception_priorities model s = ok s') :
    SysOk s' := by
  rw [set_kernel_exception_priorities_spec] at h
  have e := ok_inj h
  subst e
  refine ⟨?_, ?_, ?_, ?_⟩
  · simp
  · simp
  · simp
  · simp only [Function.update_self]
    exact or_enables _

/-- A driver that leaves the plain registers. -/
theorem SysOk.of_mem {s s' : RegFile} (h : SysOk s) (e : s'.mem = s.mem) : SysOk s' :=
  h.of_same ⟨by rw [e], by rw [e], by rw [e], by rw [e]⟩

theorem nvic_enable_sysok {s s' : RegFile} {n : U16} (h : drivers.nvic_enable model s n = ok s')
    (hs : SysOk s) : SysOk s' := by
  rcases nvic_enable_spec h with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩
  · exact hs
  · exact hs.of_mem rfl

theorem nvic_disable_sysok {s s' : RegFile} {n : U16} (h : drivers.nvic_disable model s n = ok s')
    (hs : SysOk s) : SysOk s' := by
  rcases nvic_disable_spec h with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩
  · exact hs
  · exact hs.of_mem rfl

theorem nvic_set_pending_sysok {s s' : RegFile} {n : U16}
    (h : drivers.nvic_set_pending model s n = ok s') (hs : SysOk s) : SysOk s' := by
  rcases nvic_set_pending_spec h with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩
  · exact hs
  · exact hs.of_mem rfl

theorem nvic_clear_pending_sysok {s s' : RegFile} {n : U16}
    (h : drivers.nvic_clear_pending model s n = ok s') (hs : SysOk s) : SysOk s' := by
  rcases nvic_clear_pending_spec h with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩
  · exact hs
  · exact hs.of_mem rfl

theorem nvic_set_priority_sysok {s s' : RegFile} {n : U16} {p : U8}
    (h : drivers.nvic_set_priority model s n p = ok s') (hs : SysOk s) : SysOk s' := by
  rcases nvic_set_priority_spec h with ⟨rfl, _⟩ | ⟨_, _, rfl⟩
  · exact hs
  · exact hs.of_mem rfl

theorem prigroup_sysok {s s' : RegFile} (h : drivers.set_prigroup_all_preempt model s = ok s')
    (hs : SysOk s) : SysOk s' := by
  rw [set_prigroup_all_preempt_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

theorem nonbasethrdena_sysok {s s' : RegFile} {on : Bool}
    (h : drivers.set_nonbasethrdena model s on = ok s') (hs : SysOk s) : SysOk s' := by
  rw [set_nonbasethrdena_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

theorem disdefwbuf_sysok {s s' : RegFile} {on : Bool}
    (h : drivers.set_disdefwbuf model s on = ok s') (hs : SysOk s) : SysOk s' := by
  rw [set_disdefwbuf_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

theorem fpu_eager_sysok {s s' : RegFile} {fz : Bool}
    (h : drivers.fpu_configure_eager model s fz = ok s') (hs : SysOk s) : SysOk s' := by
  rw [fpu_configure_eager_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

theorem mpu_background_sysok {s s' : RegFile}
    (h : drivers.mpu_enable_background model s = ok s') (hs : SysOk s) : SysOk s' := by
  rw [mpu_enable_background_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

theorem dwt_sysok {s s' : RegFile} (h : drivers.dwt_enable model s = ok s') (hs : SysOk s) :
    SysOk s' := by
  rw [dwt_enable_spec] at h
  have e := ok_inj h
  subst e
  exact hs.of_same (by simp)

/-- **Clearing a pending supervisor call keeps the fault handlers enabled
and the priorities.** -/
theorem svc_clear_pending_sysok {s s' : RegFile}
    (h : drivers.svc_clear_pending model s = ok s') (hs : SysOk s) : SysOk s' := by
  rw [svc_clear_pending_spec] at h
  have e := ok_inj h
  subst e
  split
  · obtain ⟨h1, h2, h3, h4⟩ := hs
    refine ⟨by simpa [Function.update_apply] using h1, by simpa [Function.update_apply] using h2,
      by simpa [Function.update_apply] using h3, ?_⟩
    simp only [Function.update_self]
    rw [andn15_enables]
    exact h4
  · exact hs

/-- **The discard of the pending faults keeps them too**: bits 12 to 14 of
SHCSR go, the enable bits and the priorities stay. -/
theorem stacking_fault_discard_sysok {s s' : RegFile}
    (h : drivers.stacking_fault_discard model s = ok s') (hs : SysOk s) : SysOk s' := by
  rw [stacking_fault_discard_spec] at h
  have e := ok_inj h
  subst e
  obtain ⟨h1, h2, h3, h4⟩ := hs
  unfold discarded
  dsimp only
  split <;> split
  · refine ⟨by simpa [Function.update_apply] using h1, by simpa [Function.update_apply] using h2,
      by simpa [Function.update_apply] using h3, ?_⟩
    simp only [Function.update_apply, show (3758157092 : Nat) ≠ 3758157096 by decide, ite_false,
      ite_true]
    rw [andn_faults_enables]
    exact h4
  · refine ⟨by simpa [Function.update_apply] using h1, by simpa [Function.update_apply] using h2,
      by simpa [Function.update_apply] using h3, ?_⟩
    simp only [Function.update_apply, show (3758157092 : Nat) ≠ 3758157096 by decide, ite_false]
    exact h4
  · refine ⟨by simpa [Function.update_apply] using h1, by simpa [Function.update_apply] using h2,
      by simpa [Function.update_apply] using h3, ?_⟩
    simp only [Function.update_self]
    rw [andn_faults_enables]
    exact h4
  · exact ⟨h1, h2, h3, h4⟩

end Hw
