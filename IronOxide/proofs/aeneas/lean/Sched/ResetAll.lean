import Sched.DeferBoot
import Sched.NvicSelect
import Sched.LevelsVectors
open Aeneas Aeneas.Std Result

/-! # Property 18 from the boot, the configuration's premises derived (2026-12-03)

`property18_charged_from_reset` (`Sched/DeferBoot.lean`) still takes
`Nv.LevelsOk` and `Nv.VectorsOk` as premises, and its machine assumes of a
nested entry that the vector taken was enabled and of a higher Priority.
This file puts together `Sched/NvicSelect.lean` (nested entries by the
controller's selection) and `Sched/LevelsVectors.lean` (the two premises
from the boot) into one statement from the reset. What it still assumes
is listed at the theorem. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {h2 : A → HV2} {vector : Nat → Nat}

/-- **What the Property 18 theorems ask of the generated tables**, as one
statement: `TabOk`; a dispatch is bound to a Task of the configuration
(`bt`) and to one of the board's lines (`irq`, `range`); `dispatch_vector`
returns for a Task (`dvt`); the dispatch vectors ascend in Task order
(`asc`). -/
structure TablesFacts (ti : arch.cm4.entry.Tables T) (tables : T) (vector : Nat → Nat)
    (nt : Nat) (irqs : U16) : Prop where
  tab : TabOk ti tables vector nt
  bt : ∀ (m : U16) (t : U8),
    ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < nt
  irq : ti.irq_count tables = ok irqs
  range : ∀ (n : U16) (t : U8),
    ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
      16 ≤ n.val ∧ n.val < 16 + irqs.val
  dvt : ∀ t : U8, t.val < nt → ∃ v, ti.dispatch_vector tables t = ok v
  asc : ∀ (t u : U8) (a b : U16), t.val < u.val → u.val < nt →
    ti.dispatch_vector tables t = ok a → ti.dispatch_vector tables u = ok b → a.val < b.val

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, with no premise on
the levels, the vectors' priorities, or the enable bits.**
`property18_charged_from_reset` over the machine whose nested entries are
taken by the controller's selection (`MStepS`), with the controller's
group priorities those the hardware holds at the boot's return
(`groupOf`): `LevelsOk` and `VectorsOk` are derived (`boot_core_levels`,
`vectors_ok_of_boot`), as the scheduler state and the enable bits the
start finds are. Of the tables it asks `TabOk`, `hbt`, `hrange`, `hdvt`
and `hasc`, each proven of each generated configuration. -/
theorem property18_selected_from_reset [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : KSt NT NR NP NL NS NE → Prop}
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
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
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
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (hdvt : ∀ t : U8, t.val < NT.val → ∃ v, ti.dispatch_vector tables t = ok v)
    (hasc : ∀ (t u : U8) (a b : U16), t.val < u.val → u.val < NT.val →
      ti.dispatch_vector tables t = ok a → ti.dispatch_vector tables u = ok b → a.val < b.val)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecS ki ai ti tables hv pv (groupOf h2 hw0) ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl0 := boot_core_levels hbi hbb hboot
  have hl : Nv.LevelsOk b1.cfg := hc ▸ hl0
  have hvec : Nv.VectorsOk b1.cfg vector (groupOf h2 hw0) :=
    hc ▸ vectors_ok_of_boot hb hNT hboot hl0 htab hirq hrange hdvt hasc
  exact property18_window_selected (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs
    tss quiet L hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2
    (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FD hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **The same with the tables' premises as one bundle** (`TablesFacts`),
which `Tab/<Configuration>/Join.lean` proves of the adapter over the
generated tables of each configuration. -/
theorem property18_of_tables [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : KSt NT NR NP NL NS NE → Prop}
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
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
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
    (h : ExecS ki ai ti tables hv pv (groupOf h2 hw0) ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_selected_from_reset (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hT.tab hT.bt hbi hbb hboot hstart hT.irq
    hT.range hT.dvt hT.asc F FD hI h

end P18
