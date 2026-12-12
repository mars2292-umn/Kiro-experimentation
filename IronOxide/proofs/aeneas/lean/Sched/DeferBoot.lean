import Sched.BootEnabled
import Sched.NvicDefer
open Aeneas Aeneas.Std Result

/-! # Property 18 from the boot, the deferred entries charged (2026-12-03)

`property18_window_charged` (`Sched/NvicDefer.lean`) starts at a state
with the invariant of `Sched/NvicPending.lean` and the scheduler state
`Sched::new` returns. This file starts it at the state `boot_core`
returned with `true`, as `property18_window_from_reset`
(`Sched/BootEnabled.lean`) does for the uncharged statement. Handwritten;
no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, for the machine with
the window and the deferred entries charged**:
`property18_window_charged` (`Sched/NvicDefer.lean`) from the state
`boot_core` returned with `true`, with the scheduler state and the enable
bits the start entry finds proven (`boot_core_sched_new`, `boot_core_en`). -/
theorem property18_charged_from_reset [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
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
    (hl : Nv.LevelsOk b1.cfg) (hvec : Nv.VectorsOk b1.cfg vector group)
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
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecD ki ai ti tables hv pv group ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_charged (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FD hI h


end P18
