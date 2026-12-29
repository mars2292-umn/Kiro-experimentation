import Sched.NeverDisabled
open Aeneas Aeneas.Std Result

/-! # No fault of an ended Job is left pending (2026-12-28)

The audit of 2026-12-22 (H3, and its proof P3). A Job that faults where
its exception frame does not fit raises two faults at once; the processor
enters one handler and leaves the other fault pending in SHCSR. The
handler entered ends the Job, and every entry core that can end a Job
calls `svc_of_ended_job_core` last, which is to drop what the ended Job
left pending: its supervisor call and its faults. Until this date the
Verus contract of that function said so only through two ghost marks of
the hardware trait (`svc_dropped`, `stacking_discarded`), which the two
trait methods set whatever they write; and the method behind the second
mark wrote nothing in the case above (it asked CFSR.MSTKERR, which the
fault handlers have cleared by then, and cleared the pending MemManage
alone). The fault left pending was taken on the context that ran next:
another Partition's Job, or the Kernel.

This file states what the marks stand for, of the compiled function on
the register model:

- `ended_job_no_fault_pending`: **when the entry left fewer Jobs in
  progress than `depth_before`, `svc_of_ended_job_core` returns a register
  file in which bits 12 to 14 of SHCSR (USGFAULTPENDED, MEMFAULTPENDED,
  BUSFAULTPENDED) and bit 15 (SVCALLPENDED) are clear and CFSR is zero,
  whatever the two registers held before.** The hardware is `archM` over
  any other methods whose two register-writing ones are the compiled
  drivers.
- `ended_job_no_fault_pending_drv`: the same for `drvRest rs0`, the
  methods with exactly those drivers (`Sched/RestHw.lean`).
- `no_job_ended_same_hardware`: when no Job was ended the function
  returns the hardware it was given (a pending supervisor call or fault
  is then the executing Job's own and stays).

Taken as given: nothing new (`LSpec`, `RSpec` as in `Sched/ApplyHw.lean`).
Not here: that the memory-mapped registers are the register file (HW-05),
that the processor takes no fault whose pending bit is clear (the pending
system exceptions are not in this model), and which fault the processor
leaves pending (both orders are covered: the statement is of all three
bits). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K L : Type} {ki : arch.bound.KernelOps K} {li : arch.cm4.apply.Leaves L} {lv : L → LV}

/-- **After an entry that ended a Job, none of that Job's faults and no
supervisor call of it is pending, and no fault status is left.** -/
theorem ended_job_no_fault_pending [LSpec li lv] {rs : Rest L} [RSpec rs lv]
    (hs : ∀ {r l r' l'}, rs.svc_clear_pending r l = ok (r', l') →
      arch.cm4.drivers.svc_clear_pending Hw.model r = ok r')
    (hf : ∀ {r l r' l'}, rs.stacking_fault_discard r l = ok (r', l') →
      arch.cm4.drivers.stacking_fault_discard Hw.model r = ok r')
    {k : K} {m m' : MA lv} {d i : Usize} (hd : ki.depth k = ok i) (hlt : i < d)
    (h : arch.cm4.entry.svc_of_ended_job_core ki (archM li rs lv) k m d = ok m') :
    m'.1.reg.mem 3758157092 &&& 28672#u32 = 0#u32 ∧
    m'.1.reg.mem 3758157092 &&& 32768#u32 = 0#u32 ∧
    m'.1.reg.mem 3758157096 = 0#u32 := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  simp only [Hw.bind_eq_ok] at h
  obtain ⟨i', hi, h⟩ := h
  rw [hd] at hi
  have e := Hw.ok_inj hi
  subst e
  rw [if_pos hlt] at h
  simp only [Hw.bind_eq_ok] at h
  obtain ⟨m1, h1, h2⟩ := h
  have d1 := hs (mkeep_run (hf := RSpec.svc_clear_pending) h1)
  have d2 := hf (mkeep_run (hf := RSpec.stacking_fault_discard) h2)
  obtain ⟨c1, c2⟩ := Hw.stacking_fault_discard_clear d2
  refine ⟨c1, ?_, c2⟩
  rw [Hw.stacking_fault_discard_keeps_svc d2]
  exact Hw.svc_clear_pending_clear d1

/-- The same for the methods with the compiled drivers
(`drvRest`, `Sched/RestHw.lean`). -/
theorem ended_job_no_fault_pending_drv [LSpec li lv] (rs0 : Rest L) [RSpecC rs0 lv]
    {k : K} {d i : Usize} (hd : ki.depth k = ok i) (hlt : i < d) :
    haveI := drv_rspec (lv := lv) rs0
    ∀ {m m' : MA lv},
      arch.cm4.entry.svc_of_ended_job_core ki (archM li (drvRest rs0) lv) k m d = ok m' →
      m'.1.reg.mem 3758157092 &&& 28672#u32 = 0#u32 ∧
      m'.1.reg.mem 3758157092 &&& 32768#u32 = 0#u32 ∧
      m'.1.reg.mem 3758157096 = 0#u32 := by
  have := drv_rspec (lv := lv) rs0
  intro m m' h
  exact ended_job_no_fault_pending (fun hh => (drv_svc hh).1) (fun hh => (drv_sfd hh).1) hd hlt h

/-- When the entry ended no Job the function returns the hardware it was
given. -/
theorem no_job_ended_same_hardware {A : Type} {ai : arch.cm4.entry.KernelArch A} {k : K}
    {hw hw' : A} {d i : Usize} (hd : ki.depth k = ok i) (hge : ¬ i < d)
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : hw' = hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  simp only [Hw.bind_eq_ok] at h
  obtain ⟨i', hi, h⟩ := h
  rw [hd] at hi
  have e := Hw.ok_inj hi
  subst e
  rw [if_neg hge] at h
  exact (Hw.ok_inj h).symm

end P18
