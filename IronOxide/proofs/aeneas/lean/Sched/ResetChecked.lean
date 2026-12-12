import Sched.ResetAll
import Sched.NvicCtl
import Sched.PrioJoin
import Sched.VecPrio
open Aeneas Aeneas.Std Result

/-! # Property 18 from the boot, the Priorities from the Config_Checker's answer (2026-12-03)

`property18_of_tables` (`Sched/ResetAll.lean`) with two of its premises
replaced:

- `hprio` (the Analyzer's Priorities are the Kernel's, and positive) by
  the Config_Checker's answer on the configuration image
  (`Sched/PrioJoin.lean`, `hprio_of_checked`): the compiled `image_is`
  returned `true` for the image's bytes against its expected tables, the
  bytes are the image of the Kernel's configuration (`himg`), and the
  Analyzer's Tasks carry the expected tables' Priorities (`hm`).
- the machine's nested entries by the controller with its set of active
  exceptions (`Sched/NvicCtl.lean`, `ExecC`): no premise on the enable
  bits after a nested exception entry, or on which exceptions are active.

`start_group`: the start writes no line's priority, so the group
priorities the controller arbitrates by (`groupOf h2 hw0`, the boot's)
are those the hardware holds when the start returns
(`Sched/VecPrio.lean`; every other entry core keeps them as well).
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {h2 : A → HV2} {vector : Nat → Nat}

/-- **The group priorities after the start are the boot's.** -/
theorem start_group [HSpec2 ai h2] {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    groupOf h2 hw' = groupOf h2 hw :=
  groupOf_kept (start_core_prk h)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, with the Priorities
from the Config_Checker's answer and nested entries on the controller's
active set.** Assumed beside what `property18_of_tables` lists: `himg` and
`hm` (see `Sched/PrioJoin.lean`), and that the hardware's exception entry
is the controller's (`TakeCtl`, in `ExecC`). -/
theorem property18_checked_from_reset [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    {expected : rsk_confcheck.image_v.Tables} {bytes : Slice U8}
    (hwf : expected.tasks.val.length ≤ 255)
    (hck : rsk_confcheck.image_v.image_is bytes expected = ok true)
    (himg : kImage b1.cfg = rsk_confcheck.bvs bytes.val)
    (hm : ∀ (k : Nat) (t : TaskIn) (c : rsk_confcheck.image_v.TaskCfg),
      tasks.val[k]? = some t → expected.tasks.val[k]? = some c →
      c.priority.val = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {irqs : U16} (hT : TablesFacts ti tables vector NT.val irqs)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecC ki ai ti tables hv pv (groupOf h2 hw0) ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl : Nv.LevelsOk b1.cfg := hc ▸ boot_core_levels hbi hbb hboot
  exact property18_of_tables (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl (hprio_of_checked hNT hwf hck himg hl tasks hlen hm) hbud hDT hKd hL i v
    hvd hsched hT hbi hbb hboot hstart F FD hI (execc_execs h)

end P18
