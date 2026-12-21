import Sched.PrioImage
import Sched.EntryCallsAll
open Aeneas Aeneas.Std Result

/-! # The Analyzer's Priorities are the binary's, for one execution (2026-12-20)

`property18_analyzed_from_reset` (`Sched/PrioImage.lean`) takes `FollowsHw`
and `FollowsDefer` with the relation that holds of every pair of Kernel
states. Those two hypotheses cannot hold of a configuration with a Task
(`Sched/FollowsFinding.lean`, `Sched/FollowsTime.lean`), so the theorem says
nothing of a system that runs (the audit of 2026-12-20, H5). It is kept as
it stands.

- `property18_analyzed_from_reset_c`: **the same statement for one
  execution whose steps are given by their calls**, the form the other
  theorems from the boot have (`Sched/EntryCallsAll.lean`): the two
  structures are taken at a relation `G n` that the execution's own steps
  satisfy (`StepOkL`), which a witness shows can hold
  (`Sched/FollowsWitness.lean`, `Sched/JobCalls.lean`). The Priorities are
  from the Analyzer's own comparison with the binary (`hprio_of_agree`), as
  in the theorem it restates; `hlen` is derived with them.

What is left of `himg` is what `Sched/PrioImage.lean` says. Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {h2 : A → HV2} {vector : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, with the Priorities
from the Analyzer's own comparison with the binary, for one execution**
whose steps are given by their calls. `property18_of_tables_c` without
`hlen` and `hprio`: `bytes` is the configuration image the Analyzer read
from the binary, its comparison answered `true`, and (`himg`) those bytes
begin with the image of the configuration the boot is called with. -/
theorem property18_analyzed_from_reset_c [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2]
    {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    {bytes : Slice U8}
    (hag : rsk_analyzer.image_v.priorities_agree tasks bytes = ok true)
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
    (himg : kImage kr.cfg <+: rsk_confcheck.bvs bytes.val)
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepS ki ai ti tables hv pv (groupOf h2 hw0))
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl : Nv.LevelsOk b1.cfg := hc ▸ boot_core_levels hbi hbb hboot
  have hcfg : b1.cfg = kr.cfg := hc.trans (boot_core_cfg hbi hbb hboot)
  obtain ⟨hlen, hprio⟩ := hprio_of_agree hNT (by rw [hcfg]; exact himg) hl tasks hag
  exact property18_of_tables_c (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hT hbi hbb hboot hstart F FD hI h

end P18
