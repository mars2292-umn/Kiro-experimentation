import Sched.ChargePoint
open Aeneas Aeneas.Std Result

/-! # The entry cores hand the charge point's value to the Kernel (2026-12-06)

The audit's low finding 22, the half left open in `Sched/ChargePoint.lean`.
Three entry cores call `charge_point`. Each hands the value it returns, and
no other, to the Kernel function that charges the Budget account:

- `timer_core_charges`: the timer core calls `timer_event` with the cycles
  from the charge point before to its one reading of the counter.
- `dispatch_job_core_charges`: a dispatch core that returns a plan with a
  frame called `dispatch` with that count, for the Job that was executing.
- `svc_job_end_charges`: the SVC core serving a Job's end calls
  `job_return` with that count.

In each the count is `c - last_switch` in the counter's 32 bits, for the
reading `c` of the hardware state the core read.

Stated in `Sched/ChargeMarks.lean` (2026-12-15), not here: that over a run
the stretches charged to one Job are disjoint and cover its execution (the charge point after each entry is the
start of the next stretch only when `epilogue_core` and the cores between
keep or restart `last_switch` as the Verus contracts say), and that fewer
than 2^32 cycles pass between two charge points.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- What a charge point handed on: one reading `c` of the counter on `hw`,
and the count `x` from the charge point before to it. -/
def Charged (ai : arch.cm4.entry.KernelArch A) (hw : A) (s : arch.cm4.plan.ArchState)
    (x : U32) : Prop :=
  ∃ c : U32, ai.cycles hw = ok c ∧ x = core.num.U32.wrapping_sub c s.last_switch

theorem charged_of {hw : A} {s s' : arch.cm4.plan.ArchState} {x : U32}
    (h : arch.cm4.entry.charge_point ai hw s = ok (x, s')) : Charged ai hw s x := by
  obtain ⟨c, hc, hx, _, _⟩ := charge_point_value h
  exact ⟨c, hc, hx⟩

set_option maxHeartbeats 4000000 in
/-- **The timer core charges the count of its charge point.** -/
theorem timer_core_charges {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    ∃ hw1 now i hw2 run k1, ai.apply hw arch.cm4.entry.Action.TimebaseAck = ok hw1
      ∧ ai.now hw1 = ok now
      ∧ ai.apply hw1 (arch.cm4.entry.Action.Trace arch.cm4.entry.TR_TICK i) = ok hw2
      ∧ Charged ai hw2 s run ∧ ki.timer_event k now run = ok k1 := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals exact ⟨_, _, _, _, _, _, by assumption, by assumption, by assumption,
    charged_of (by assumption), by assumption⟩

set_option maxHeartbeats 16000000 in
/-- **A dispatch charges the count of its charge point to the Job that was
executing.** -/
theorem dispatch_job_core_charges {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return
      = ok ((plan, safe), k', hw', s'))
    (hp : plan.psp ≠ 0#u32) :
    ∃ pre, Charged ai hw s pre ∧ ki.dispatch k t pre = ok k' := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals first
    | exact absurd rfl hp
    | exact ⟨_, charged_of (by assumption), by assumption⟩

set_option maxHeartbeats 16000000 in
/-- **The SVC core serving a Job's end charges the count of its charge
point.** -/
theorem svc_job_end_charges {k k' : K} {hw hw' : A} {tables : T} {x : U32 × Bool}
    {frame frame' : Array U32 8#usize} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame
      arch.cm4.entry.SVC_JOB_END = ok (x, k', hw', s', frame')) :
    ∃ el k1, Charged ai hw s el ∧ ki.job_return k el = ok k1 := by
  unfold arch.cm4.entry.svc_service_core at h
  simp only [show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_DMA from by decide +kernel,
    show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_DMA_DISARM from by decide +kernel,
    show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_RAISE from by decide +kernel,
    show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_VIOLATION from by decide +kernel,
    show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_SEND from by decide +kernel,
    show ¬ arch.cm4.entry.SVC_JOB_END = arch.cm4.entry.SVC_RECV from by decide +kernel,
    ite_false, ite_true] at h
  peel h
  all_goals exact ⟨_, _, charged_of (by assumption), by assumption⟩

end P18
