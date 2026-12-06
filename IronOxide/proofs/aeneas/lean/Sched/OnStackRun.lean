import Sched.OnStackInv
import Sched.ArchRun
import Sched.CoreReal
import Sched.BootStart
import Sched.ArchHwSvcCheck
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # Every Job in progress is on the stack: over a run from the boot (2026-12-06)

`Sched/OnStackInv.lean` proves that five entry cores keep `OnStack`, each
from `BX` and `OnStack` of the state it is called on, and for the
interrupt entry from a premise on the Partition taken as executing. That
`OnStack` holds at every state between entries was by reading (the audit
of 2026-12-05, finding 108). This file joins the calls over the run of
`Sched/ArchRun.lean` (`ARun`: a boot that passed its checks, the start,
then core calls, each on the state the one before left) on the Kernel
that is linked:

- `timer_core_bxt` … `epilogue_core_bxt`: each of the nine cores a run can
  call (the five of `OnStackInv.lean`, and the timer, intake, unbound,
  stack-violation and SVC-check cores, which `CoreCall` also has), called
  on a state with `BX`, returns one with `BX` that the Kernel's functions
  reach from it (`Tr`).
- `corecall_onstack`: so every call of a run keeps `BX` and `OnStack`.
- `arun_onstack`: **every state of a run from the boot has `BX` and
  `OnStack`.** The boot's state has them (`boot_core_real`,
  `boot_core_sched_new`, `new_onstack`); the premise on the Partition
  taken as executing is the entry invariant's, which every state of a
  run has (`arun_ai`, `ai_cp`), and no longer a premise.
- `arun_stop_partition_ended`, `arun_restart_partition_ended`: the
  Health_Monitor's containment statements at a state of a run, without
  the premise `OnStack`.

Assumed, as in `Sched/Trace.lean` and `Sched/ArchRun.lean`: `HwT`,
`HwDiscardT` and `TabT`; that the trait instance is the extracted Kernel's
(`IsBoundT`, `IsBound`, `IsBoundBoot`); and what a run is made of (the
cores run one at a time on the state the one before left). The entry's
observation (`observe_core`), which the shells call before a core, is not
a call of `ARun` and is not covered here; it keeps the scheduler state
(`bobserve_tr`). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

theorem timer_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {r : _} (hk : BX b)
    (h : arch.cm4.entry.timer_core ki ai ti b hw tables state = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := timer_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem fault_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {kind : U8} {ink : Bool} {r : _} (hk : BX b)
    (h : arch.cm4.entry.fault_core ki ai ti b hw tables state kind ink = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := fault_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state kind ink
    ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem stack_violation_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {ofj : U8} {r : _} (hk : BX b)
    (h : arch.cm4.entry.stack_violation_core ki ai ti b hw tables state ofj = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := stack_violation_core_t (ki := ki) (ai := ai) (ti := ti) (ofj := ofj) b hw tables state
    ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem intake_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {r : _}
    (hk : BX b) (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : arch.cm4.entry.intake_core ki ai ti b hw tables state n task partition psp er
      = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := intake_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state n task partition psp er
    ⟨hk, Tr.rfl' b⟩ hcp
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem unbound_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {n : U16} {r : _} (hk : BX b)
    (h : arch.cm4.entry.unbound_core ki ai ti b hw tables state n = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := unbound_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state n ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem svc_check_core_bxt [HwT ai] [HwDiscardT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {psp er : U32} {r : _}
    (hk : BX b) (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : arch.cm4.entry.svc_check_core ki ai ti b hw tables state psp er = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := svc_check_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state psp er
    ⟨hk, Tr.rfl' b⟩ hcp
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem svc_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : _} (hk : BX b)
    (h : arch.cm4.entry.svc_core ki ai ti b hw tables state frame number
      = ok (r, b', hw', st', frame')) : BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := svc_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state frame number
    ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem irq_entry_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {ipsr psp control er : U32} {r : _} (hk : BX b)
    (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : arch.cm4.entry.irq_entry_core ki ai ti b hw tables state ipsr psp control er
      = ok (r, b', hw', st')) : BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := irq_entry_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state ipsr psp control er
    ⟨hk, Tr.rfl' b⟩ hcp
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem start_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {r : _} (hk : BX b)
    (h : arch.cm4.entry.start_core ki ai ti b hw tables state = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := start_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem epilogue_core_bxt [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {n : U32} {r : _} (hk : BX b)
    (h : arch.cm4.entry.epilogue_core ki ai ti b hw tables state n = ok (r, b', hw', st')) :
    BX b' ∧ Tr b b' := by
  haveI := bound_kopst_tr hb b
  have s := epilogue_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state n ⟨hk, Tr.rfl' b⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

/-- **Every call of a run keeps `BX` and `OnStack`**: whichever of the
nine cores it is. `hcp`: the Partition taken as executing is 255 or one
of the layout's (of a run's state: `ai_cp`). -/
theorem corecall_onstack [HwT ai] [HwDiscardT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {s s' : arch.cm4.plan.ArchState} {h0 h1 : Nat}
    (c : CoreCall ki ai ti b s h0 b' s' h1) (hk : BX b)
    (hcp : s.current_partition = 255#u8 ∨ s.current_partition.val < NP.val)
    (ho : OnStack b.kernel.sched) : BX b' ∧ OnStack b'.kernel.sched := by
  have fin : BX b' ∧ Tr b b' → BX b' ∧ OnStack b'.kernel.sched :=
    fun x => ⟨x.1, tr_onstack x.2 ho⟩
  cases c with
  | timer h => exact fin (timer_core_bxt hb hk h)
  | fault h => exact fin (fault_core_bxt hb hk h)
  | stack_violation h => exact fin (stack_violation_core_bxt hb hk h)
  | intake h => exact fin (intake_core_bxt hb hk hcp h)
  | unbound h => exact fin (unbound_core_bxt hb hk h)
  | svc_check h => exact fin (svc_check_core_bxt hb hk hcp h)
  | svc h => exact fin (svc_core_bxt hb hk h)
  | irq h => exact fin (irq_entry_core_bxt hb hk hcp h)
  | unwind hhop hn h => exact fin (epilogue_core_bxt hb hk h)

/-- **Every state of a run from the boot has `BX` and `OnStack`**: every
Job in progress or killed is on the Job stack at every state between
core calls, on the Kernel that is linked, with no premise on the state. -/
theorem arun_onstack [HwT ai] [HwDiscardT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {b : arch.bound.Bound NT NR NP NL NS NE} {s : arch.cm4.plan.ArchState} {hop : Nat}
    (r : ARun ki ai ti kvB okB b s hop) : BX b ∧ OnStack b.kernel.sched := by
  haveI := bound_kspec hbi
  haveI := bound_kboot hbb
  induction r with
  | @start k0 k k' hw0 hw hw1 hw' tables s0 s s' safe hboot hstart =>
    have t := boot_core_real (ai := ai) (ti := ti) hb k0 hw0 tables s0
    rw [hboot] at t
    have t' := (WP.spec_ok _).mp t
    have hk : BX k := t' rfl
    have ho : OnStack k.kernel.sched := new_onstack (boot_core_sched_new hbi hbb hboot)
    obtain ⟨hx, ht⟩ := start_core_bxt hb hk hstart
    exact ⟨hx, tr_onstack ht ho⟩
  | call r c ih => exact corecall_onstack hb c ih.1 (ai_cp ih.1 (arun_ai r).2) ih.2

/-- **A Partition's stop at a state of a run ends its Jobs**:
`stop_partition_ended` with `OnStack` from the run. -/
theorem arun_stop_partition_ended [Fact (NT.val ≤ 256)] [HwT ai] [HwDiscardT ai] [TabT ti NT.val NP.val]
    (hb : IsBoundT ki) (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {b : arch.bound.Bound NT NR NP NL NS NE} {s : arch.cm4.plan.ArchState} {hop : Nat}
    (r : ARun ki ai ti kvB okB b s hop)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition cause : U8}
    (h : logic.kernel.Kernel.stop_partition b.kernel b.cfg partition cause = ok k') :
    ∀ u, u < NT.val → ptOf b.cfg u = partition.val → rel k'.sched u = 0 ∧ job k'.sched u ≠ 1 :=
  (stop_partition_ended h).2 (arun_onstack hb hbi hbb r).2

/-- **A Partition's restart at a state of a run ends its Jobs.** -/
theorem arun_restart_partition_ended [Fact (NT.val ≤ 256)] [HwT ai] [HwDiscardT ai] [TabT ti NT.val NP.val]
    (hb : IsBoundT ki) (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {b : arch.bound.Bound NT NR NP NL NS NE} {s : arch.cm4.plan.ArchState} {hop : Nat}
    (r : ARun ki ai ti kvB okB b s hop)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {partition cause : U8}
    (h : logic.kernel.Kernel.restart_partition b.kernel b.cfg partition cause = ok k') :
    ∀ u, u < NT.val → ptOf b.cfg u = partition.val → rel k'.sched u = 0 ∧ job k'.sched u ≠ 1 :=
  (restart_partition_ended h).2 (arun_onstack hb hbi hbb r).2

end P18
