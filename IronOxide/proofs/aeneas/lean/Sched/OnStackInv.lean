import Sched.Trace
import Sched.Contain
import Sched.Calls
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # Every Job in progress is on the stack: an invariant of the Kernel's functions (2026-12-03)

The Health_Monitor's containment statements (`Sched/Contain.lean`:
`end_partition_jobs_ended`, `stop_partition_ended`,
`restart_partition_ended`) take the premise `OnStack`: every Job in
progress or killed is on the Job stack. It was discharged for the states
the Kernel's run reaches (`Sched/ContainRun.lean`), which rests on the
model's side of the run (`Follows`). This file proves it of the code
alone:

- `os_rstep`, `os_rsteps`, `os_start`, `os_same`: the scheduler's
  operations keep `OnStack`.
- `os_lstep`, `os_lsteps`: **each function of the Kernel's logic that an
  entry can call keeps `OnStack`**, by what it does to the scheduler state
  (`Sched/Calls.lean`, `Sched/Entry.lean`, `serve_slot_cases`).
- `tr_onstack`: so does any sequence of them on the linked Kernel (`Tr`,
  `Sched/Trace.lean`).
- `new_onstack`: the scheduler state `Sched::new` returns has `OnStack`.
- `svc_core_onstack`, `irq_entry_core_onstack`, `start_core_onstack`,
  `fault_core_onstack`, `epilogue_core_onstack`: **every entry core,
  called on a state with `BX` and `OnStack`, returns one with `OnStack`.**

So `OnStack` holds at every state between entries from the boot on, with
no premise on the model, and the containment statements apply there:
stated and proven over the run of core calls since 2026-12-06
(`Sched/OnStackRun.lean`, `arun_onstack`; until then this sentence was by
reading, the audit of 2026-12-05, finding 108).
Assumed, as `Sched/Trace.lean`: `HwT` and `TabT`, and for an interrupt
entry that the Partition taken as executing is 255 or one of the
layout's. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- A scheduler state with the same Job states, stack and depth. -/
theorem os_same {s s' : logic.sched.Sched NT NR NL} (hj : ∀ k, job s' k = job s k)
    (hs : ∀ p, stk s' p = stk s p) (hd : s'.depth = s.depth) (ho : OnStack s) : OnStack s' := by
  intro u hu hjn
  rw [hj u] at hjn
  obtain ⟨i, hi, he⟩ := ho u hu hjn
  exact ⟨i, by rw [hd]; exact hi, by rw [hs]; exact he⟩

theorem os_eq {s s' : logic.sched.Sched NT NR NL} (h : s' = s) (ho : OnStack s) : OnStack s' := by
  rw [h]; exact ho

/-- A response's step keeps `OnStack`. -/
theorem os_rstep {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL}
    (h : RStep cfg s s') (ho : OnStack s) : OnStack s' := by
  cases h
  case kend h => exact onstack_kend h ho
  case kkill p hp h =>
    obtain ⟨_, _, hjob, hstk, hdep, _⟩ := kill_views h
    intro u hu hjn
    rw [hjob u] at hjn
    by_cases e : u = stk s p.val
    · exact ⟨p.val, by rw [hdep]; exact hp, by rw [hstk, e]⟩
    · rw [if_neg e] at hjn
      obtain ⟨i, hi, he⟩ := ho u hu hjn
      exact ⟨i, by rw [hdep]; exact hi, by rw [hstk]; exact he⟩
  case kclear h =>
    obtain ⟨_, _, hjob, hstk, hdep, _⟩ := clear_release_views h
    exact os_same hjob hstk hdep ho

theorem os_rsteps {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL}
    (h : RSteps cfg s s') (ho : OnStack s) : OnStack s' := by
  induction h with
  | refl => exact ho
  | tail _ hs ih => exact os_rstep hs ih

/-- The start of a Job puts it on the stack. -/
theorem os_start {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {t : U8}
    (h : logic.sched.Sched.start s cfg t = ok s') (ho : OnStack s) : OnStack s' := by
  obtain ⟨_, _, _, hjob, hstk, hdep, _⟩ := start_views h
  intro u hu hjn
  rw [hjob u] at hjn
  by_cases e : u = t.val
  · exact ⟨s.depth.val, by omega, by rw [hstk, if_pos rfl, e]⟩
  · rw [if_neg e] at hjn
    obtain ⟨i, hi, he⟩ := ho u hu hjn
    exact ⟨i, by omega, by rw [hstk, if_neg (by omega)]; exact he⟩

theorem os_make_pending {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {t : U8}
    (h : logic.sched.Sched.make_pending s cfg t = ok s') (ho : OnStack s) : OnStack s' := by
  obtain ⟨_, _, hjob, hstk, hdep, _⟩ := make_pending_views h
  exact os_same hjob hstk hdep ho

theorem os_defer {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {t : U8}
    (h : logic.sched.Sched.defer s cfg t = ok s') (ho : OnStack s) : OnStack s' := by
  obtain ⟨_, _, hjob, hstk, hdep, _⟩ := defer_views h
  exact os_same hjob hstk hdep ho

/-- `Sched::lock` leaves the Job states and the stack, whatever it
answers. -/
theorem lock_stack {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {r : U8}
    {v : Bool} (h : logic.sched.Sched.lock s cfg r = ok (v, s')) :
    s'.job = s.job ∧ s'.stack = s.stack ∧ s'.depth = s.depth := by
  unfold logic.sched.Sched.lock at h
  peel h
  all_goals exact ⟨rfl, rfl, rfl⟩

/-- `Sched::unlock` likewise. -/
theorem unlock_stack {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {r : U8}
    {v : Bool} (h : logic.sched.Sched.unlock s cfg r = ok (v, s')) :
    s'.job = s.job ∧ s'.stack = s.stack ∧ s'.depth = s.depth := by
  unfold logic.sched.Sched.unlock at h
  peel h
  all_goals exact ⟨rfl, rfl, rfl⟩

theorem os_fields {s s' : logic.sched.Sched NT NR NL}
    (h : s'.job = s.job ∧ s'.stack = s.stack ∧ s'.depth = s.depth) (ho : OnStack s) :
    OnStack s' :=
  os_same (fun k => by unfold job; rw [h.1]) (fun p => by unfold stk; rw [h.2.1]) h.2.2 ho

/-- A boot check that failed records it and enters the safe state. -/
theorem boot_check_failed_r {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {f : U32}
    (h : logic.kernel.Kernel.boot_check_failed k cfg f = ok k') : RSteps cfg k.sched k'.sched := by
  unfold logic.kernel.Kernel.boot_check_failed at h
  peel h
  have hr := enter_safe_state_r h
  rw [push_event_sched (by assumption)] at hr
  exact hr

/-- **Each function of the Kernel's logic an entry can call keeps
`OnStack`.** -/
theorem os_lstep {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : LStep cfg k k') (ho : OnStack k.sched) : OnStack k'.sched := by
  cases h
  case observed h => exact os_eq (observe_sched h) ho
  case charged h => exact ho
  case served h =>
    cases serve_slot_cases h
    case release h =>
      rcases periodic_release_eff h with ⟨_, hm⟩ | hr
      · exact os_make_pending hm ho
      · exact os_rsteps hr ho
    case defer h =>
      rcases deferred_release_eff h with ⟨_, hm⟩ | hr
      · exact os_make_pending hm ho
      · exact os_rsteps hr ho
    case deadline h => exact os_rsteps (deadline_miss_eff h) ho
    case budget h => exact os_rsteps (budget_event_eff h) ho
    case opend h => exact os_rsteps h ho
    case kept h => exact os_eq h ho
    case quiet h => exact os_eq h ho
  case deadline h => exact os_rsteps (deadline_miss_eff h) ho
  case intake h =>
    rcases intake_release_eff h with ⟨_, hm⟩ | ⟨s1, _, hd, hr⟩ | hr
    · exact os_make_pending hm ho
    · exact os_rsteps hr (os_defer hd ho)
    · exact os_rsteps hr ho
  case dispatch h => exact os_start (dispatch_eff h) ho
  case settle h => exact os_eq (settle_sched h) ho
  case finish h =>
    obtain ⟨r, hr⟩ := job_return_eff h
    exact onstack_kend hr ho
  case lock h => exact os_fields (lock_stack (svc_lock_eff h)) ho
  case unlock h => exact os_fields (unlock_stack (svc_unlock_eff h)) ho
  case faulted h => exact os_rsteps (fault_r h) ho
  case faulted_of h => exact os_rsteps (fault_of_r h) ho
  case recorded h => exact os_eq (record_event_sched h) ho
  case acked_reinit h =>
    obtain ⟨a, e⟩ := ack_reinit_upd h
    rw [e]; exact ho
  case acked_stop h =>
    obtain ⟨a, e⟩ := ack_stop_dma_upd h
    rw [e]; exact ho
  case started h => exact os_eq (kernel_start_sched h) ho
  case boot_failed h => exact os_rsteps (boot_check_failed_r h) ho
  case boot_info h => exact os_eq (boot_info_sched h) ho

theorem os_lsteps {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : LSteps cfg k k') (ho : OnStack k.sched) : OnStack k'.sched := by
  induction h with
  | refl => exact ho
  | tail _ hs ih => exact os_lstep hs ih

/-- **A sequence of the Kernel's functions on the linked Kernel keeps
`OnStack`.** -/
theorem tr_onstack {b b' : arch.bound.Bound NT NR NP NL NS NE} (h : Tr b b')
    (ho : OnStack b.kernel.sched) : OnStack b'.kernel.sched :=
  os_lsteps h.steps ho

/-- The scheduler state at the boot has `OnStack`: no Job is in progress. -/
theorem new_onstack {cfg : logic.Config NT NR NP} {s0 : logic.sched.Sched NT NR NL}
    (h : logic.sched.Sched.new NL cfg = ok s0) : OnStack s0 := by
  obtain ⟨_, hjob, _⟩ := new_views h
  intro u hu hj
  exact absurd (hjob u hu) hj

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- **A supervisor call keeps `OnStack`.** -/
theorem svc_core_onstack [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : _} (hk : BX b) (ho : OnStack b.kernel.sched)
    (h : arch.cm4.entry.svc_core ki ai ti b hw tables state frame number
      = ok (r, b', hw', st', frame')) : OnStack b'.kernel.sched :=
  tr_onstack (svc_core_trace hb hk h) ho

/-- **An interrupt entry keeps `OnStack`.** -/
theorem irq_entry_core_onstack [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {r : _} (hk : BX b) (ho : OnStack b.kernel.sched)
    (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : arch.cm4.entry.irq_entry_core ki ai ti b hw tables state ipsr psp control er
      = ok (r, b', hw', st')) : OnStack b'.kernel.sched :=
  tr_onstack (irq_entry_core_trace hb hk hcp h) ho

/-- **The start keeps `OnStack`.** -/
theorem start_core_onstack [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {r : _} (hk : BX b) (ho : OnStack b.kernel.sched)
    (h : arch.cm4.entry.start_core ki ai ti b hw tables state = ok (r, b', hw', st')) :
    OnStack b'.kernel.sched :=
  tr_onstack (start_core_trace hb hk h) ho

/-- **A fault entry keeps `OnStack`.** -/
theorem fault_core_onstack [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {kind : U8} {ink : Bool}
    {r : _} (hk : BX b) (ho : OnStack b.kernel.sched)
    (h : arch.cm4.entry.fault_core ki ai ti b hw tables state kind ink = ok (r, b', hw', st')) :
    OnStack b'.kernel.sched :=
  tr_onstack (fault_core_trace hb hk h) ho

/-- **An unwind keeps `OnStack`.** -/
theorem epilogue_core_onstack [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {n : U32}
    {r : _} (hk : BX b) (ho : OnStack b.kernel.sched)
    (h : arch.cm4.entry.epilogue_core ki ai ti b hw tables state n = ok (r, b', hw', st')) :
    OnStack b'.kernel.sched :=
  tr_onstack (epilogue_core_trace hb hk h) ho

end P18
