import Sched.Contain
import Sched.KRun
open Aeneas Aeneas.Std Result

/-! # The Health_Monitor's stop and restart over the Kernel's run (2026-12-01)

`Sched/Contain.lean` proves that a stop or a restart of a Partition leaves
none of its Tasks with a Release held or a Job running
(`end_partition_jobs_ended`, `stop_partition_ended`,
`restart_partition_ended`; `Kernel::partition_ended`), given that every Job
in progress or killed is on the stack (`OnStack`), which those theorems
take as a premise of the state. This file discharges the premise for every
state the run over the Kernel's functions reaches (`Sched/KRun.lean`): it
is the run's structure (`Wf.on_stack`).

- `kreach_on_stack`: in every state the Kernel's run reaches, every Job in
  progress or killed is on the stack.
- `kreach_end_partition_jobs_ended`, `kreach_stop_partition_ended`,
  `kreach_restart_partition_ended`: the three statements with no premise
  but that the state is reached.
- `kreach_response_ended`: a response that is the Partition's stop or
  restart, as `Kernel::apply_response` makes it, from a reached state.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- **In every state the Kernel's run reaches, every Job in progress or
killed is on the stack.** -/
theorem kreach_on_stack {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x) : OnStack x.k.sched :=
  fun u hu hj => ((reach_wf (ksim hNT h)).on_stack u hu).mp hj

/-- `Kernel::end_partition_jobs` from a reached state: no Task of the
Partition has a Release held or a Job running afterwards. -/
theorem kreach_end_partition_jobs_ended {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition : U8}
    (he : logic.kernel.Kernel.end_partition_jobs x.k cfg partition = ok k') :
    ∀ u, u < NT.val → ptOf cfg u = partition.val → rel k'.sched u = 0 ∧ job k'.sched u ≠ 1 := by
  haveI : Fact (NT.val ≤ 256) := ⟨hNT⟩
  exact (end_partition_jobs_ended he).2 (kreach_on_stack hNT h)

/-- **A stopped Partition has no Release held and no Job running**
(`partition_ended`, R14.5), from any state the Kernel's run reaches. -/
theorem kreach_stop_partition_ended {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition cause : U8}
    (hs : logic.kernel.Kernel.stop_partition x.k cfg partition cause = ok k') :
    ∀ u, u < NT.val → ptOf cfg u = partition.val → rel k'.sched u = 0 ∧ job k'.sched u ≠ 1 := by
  haveI : Fact (NT.val ≤ 256) := ⟨hNT⟩
  exact (stop_partition_ended hs).2 (kreach_on_stack hNT h)

/-- **A restarted Partition has no Release held and no Job running**, from
any state the Kernel's run reaches. -/
theorem kreach_restart_partition_ended {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition cause : U8}
    (hs : logic.kernel.Kernel.restart_partition x.k cfg partition cause = ok k') :
    ∀ u, u < NT.val → ptOf cfg u = partition.val → rel k'.sched u = 0 ∧ job k'.sched u ≠ 1 := by
  haveI : Fact (NT.val ≤ 256) := ⟨hNT⟩
  exact (restart_partition_ended hs).2 (kreach_on_stack hNT h)

/-- **A response from a reached state**, by `apply_response_cases`: it
left the state as it was, or ended the Job on top, or entered the safe
state, or was the Partition's restart or stop, and in those two cases no
Task of the Partition has a Release held or a Job running afterwards. -/
theorem kreach_response_ended {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition response cause t : U8}
    (hr : logic.kernel.Kernel.apply_response x.k cfg partition response cause t = ok k') :
    k' = x.k ∨
    (∃ r, logic.sched.Sched.finish_top x.k.sched cfg = ok (r, k'.sched) ∧
      stk x.k.sched (x.k.sched.depth.val - 1) = t.val) ∨
    logic.kernel.Kernel.enter_safe_state x.k cfg = ok k' ∨
    ((logic.kernel.Kernel.restart_partition x.k cfg partition cause = ok k' ∨
        logic.kernel.Kernel.stop_partition x.k cfg partition cause = ok k') ∧
      ∀ u, u < NT.val → ptOf cfg u = partition.val →
        rel k'.sched u = 0 ∧ job k'.sched u ≠ 1) := by
  haveI : Fact (NT.val ≤ 256) := ⟨hNT⟩
  rcases apply_response_cases hr with e | hf | hrs | hst | hsafe
  · exact Or.inl e
  · exact Or.inr (Or.inl hf)
  · exact Or.inr (Or.inr (Or.inr ⟨Or.inl hrs, kreach_restart_partition_ended hNT h hrs⟩))
  · exact Or.inr (Or.inr (Or.inr ⟨Or.inr hst, kreach_stop_partition_ended hNT h hst⟩))
  · exact Or.inr (Or.inr (Or.inl hsafe))

end P18
