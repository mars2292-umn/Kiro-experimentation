import Sched.EntryRun
import Sched.FollowsFinding
open Aeneas Aeneas.Std Result

/-! # The hypothesis restated for one execution (2026-12-04)

`Follows*` asks the run of the model to follow every call the Kernel
accepts from every state of an invariant. `Sched/FollowsFinding.lean`
proves that no invariant can do that where a Job can enter a
Critical_Section twice: the Kernel grants what the model's accounts do not
allow. The hypothesis was meant to say that **this execution's** Tasks
stay within the model. This file states that, and Property 18 under it.

- `Along step cfg P b1 x1 b x`: an execution from the boundary `b1` to the
  boundary `b`, each boundary reached from the one before by `step`, and a
  run of the model from `x1` to `x` that passes through the Kernel state of
  every boundary in order: after each `step` the run has transitions to a
  state whose Kernel state is the new boundary's. `step` is any relation on
  the linked Kernel's states: an entry core returning (`ExecRun`, with
  `CoreRet`), or the boundaries of any of the machines of `Sched/Nvic*.lean`.
- `along_kreach`: from the boot state of the run, the state the run is in
  at a boundary is one `KRun.lean`'s run reaches, with that boundary's
  Kernel state.
- `property18_along`: **Property 18 at the boundary, for that run.** The
  hypotheses are `property18_kernel`'s and `Along` from the boot state; no
  invariant and no `Follows*`.
- `follows_along`: with `Follows I` and `I` at the first state, every
  execution of entry cores has such a run (`exec_follows`, boundary by
  boundary). So `property18_exec` is `property18_along` under a hypothesis
  that gives `Along` for every execution at once, which is the hypothesis
  the finding shows cannot hold.
- `along_first`: the hypothesis holds of the execution with no entry.

What this is and is not. Any hypothesis about one execution that the run
of the model can satisfy says that a run of the model follows that
execution; `Along` says exactly that, boundary by boundary, and nothing
about how. Under it Property 18 is `property18_kernel` at the run's
states: the theorem's content is the run-level proof, and the reading of
the entry cores (`Sched/Script.lean`, `Sched/EntryRun.lean`) is not used
by it. What `Follows*` had and this has not is locality: a field per
Kernel function, from which a following run was to be built call by call.
That construction is sound only for a hypothesis indexed by the position
in the execution; it is the way to prove `Along` for a given Application
from statements about its Tasks (at most `P.S` locks a Job, at most `P.C`
of execution), and is not built here. A non-trivial witness of `Along`
(an execution with an entry and the run that follows it) needs the entry
cores evaluated on a generated configuration and is not here either.

The run with a late dispatch and the run with deferred vectors charged
(`KLReach`, `KDReach`) have their own run-level theorems
(`property18L_kernel`, `property18D_kernel`), which are
statements of this form already: Property 18 at a state those runs reach.


Since 2026-12-11 (evening) the `Follows*` structures take a relation `G`
of the transitions asked of the run (`Sched/EntryRun.lean`). The
statements of this file are of the structures with every transition in
`G` (`fun _ _ => True`), which is what they were when this was written;
with a smaller relation the structures have witnesses
(`Sched/FollowsWitness.lean`).

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- An execution from `b1` to `b` by `step`, and a run of the model from
`x1` to `x` through the Kernel state of each boundary in order. -/
inductive Along (step : arch.bound.Bound NT NR NP NL NS NE →
      arch.bound.Bound NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (x1 : KSt NT NR NP NL NS NE) :
    arch.bound.Bound NT NR NP NL NS NE → KSt NT NR NP NL NS NE → Prop
  | first : Along step cfg P b1 x1 b1 x1
  | next (b b' : arch.bound.Bound NT NR NP NL NS NE) (x y : KSt NT NR NP NL NS NE)
      (h : Along step cfg P b1 x1 b x) (hs : step b b')
      (hr : KSteps cfg P x y) (hk : y.k = b'.kernel) : Along step cfg P b1 x1 b' y

section along
variable {step : arch.bound.Bound NT NR NP NL NS NE → arch.bound.Bound NT NR NP NL NS NE → Prop}
  {cfg : logic.Config NT NR NP} {P : Params}
  {b1 b : arch.bound.Bound NT NR NP NL NS NE} {x1 x : KSt NT NR NP NL NS NE}

/-- The run's transitions from its first state. -/
theorem Along.steps (h : Along step cfg P b1 x1 b x) : KSteps cfg P x1 x := by
  induction h with
  | first => exact .refl x1
  | next b b' x y _ _ hr _ ih => exact ih.trans hr

/-- The run's state at a boundary has that boundary's Kernel state. -/
theorem Along.kernel (hx : x1.k = b1.kernel) (h : Along step cfg P b1 x1 b x) :
    x.k = b.kernel := by
  cases h with
  | first => exact hx
  | next b b' x y _ _ _ hk => exact hk

/-- A weaker `step` is followed by the same run. -/
theorem Along.mono {step' : arch.bound.Bound NT NR NP NL NS NE →
      arch.bound.Bound NT NR NP NL NS NE → Prop}
    (hm : ∀ a a', step a a' → step' a a') (h : Along step cfg P b1 x1 b x) :
    Along step' cfg P b1 x1 b x := by
  induction h with
  | first => exact .first
  | next b b' x y _ hs hr hk ih => exact .next b b' x y ih (hm _ _ hs) hr hk

/-- **From the boot state of the run**, the run's state at a boundary is
one the run of `Sched/KRun.lean` reaches, with the boundary's Kernel
state. -/
theorem along_kreach (h1 : logic.sched.Sched.new NL cfg = ok b1.kernel.sched)
    (h : Along step cfg P b1 (KSt.boot b1.kernel) b x) :
    KReach cfg P x ∧ x.k = b.kernel :=
  ⟨h.steps.reach (KReach.boot b1.kernel h1), h.kernel rfl⟩

/-- The hypothesis holds of the execution with no entry. -/
theorem along_first : Along step cfg P b1 (KSt.boot b1.kernel) b1 (KSt.boot b1.kernel) :=
  .first

end along

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at a boundary of an execution a run of the model
follows.** As `property18_kernel`, for the run's state at the boundary
`b`: its Kernel state is `b.kernel`, and a Task the Analyzer reports
schedulable with bound `R` that has a Job pending or in progress in it was
released less than `R` before its instant. No invariant and no `Follows*`:
the hypothesis is `Along`, of this execution alone. -/
theorem property18_along
    {step : arch.bound.Bound NT NR NP NL NS NE → arch.bound.Bound NT NR NP NL NS NE → Prop}
    {b1 b : arch.bound.Bound NT NR NP NL NS NE} {x : KSt NT NR NP NL NS NE}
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
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (h : Along step b1.cfg (runParams NT.val tasks.val sites.val p windows.val L) b1
      (KSt.boot b1.kernel) b x) :
    x.k = b.kernel ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨hx, hk⟩ := along_kreach h1 h
  exact ⟨hk, fun hpos =>
    property18_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hL i v hv hsched hx hpos⟩

/-! ## Executions of entry cores -/

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- An execution of entry cores and a run of the model that follows it. -/
abbrev ExecRun (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T)
    (cfg : logic.Config NT NR NP) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (x1 : KSt NT NR NP NL NS NE) :
    arch.bound.Bound NT NR NP NL NS NE → KSt NT NR NP NL NS NE → Prop :=
  Along (CoreRet ki ai ti) cfg P b1 x1

/-- Its boundaries are an execution of `Sched/EntryRun.lean`. -/
theorem ExecRun.exec {cfg : logic.Config NT NR NP} {P : Params}
    {b1 b : arch.bound.Bound NT NR NP NL NS NE} {x1 x : KSt NT NR NP NL NS NE}
    (h : ExecRun ki ai ti cfg P b1 x1 b x) : Exec ki ai ti b1 b := by
  induction h with
  | first => exact .first
  | next b b' x y _ hs _ _ ih => exact .entry b b' ih hs

/-- **`Follows` gives such a run for every execution.** With `Follows I`
and `I` at the first state, quieted: every execution of entry cores from
`b1` is followed by a run of the model whose state at the last boundary
satisfies `I`. (The finding: for a configuration of non-periodic Tasks in
which a Job enters a Critical_Section twice, no `I` has `Follows I`.) -/
theorem follows_along {I : KSt NT NR NP NL NS NE → Prop} {P : Params}
    (hb : IsBoundT ki) {b1 b : arch.bound.Bound NT NR NP NL NS NE}
    (F : Follows I (fun _ _ => True) b1.cfg P) {x1 : KSt NT NR NP NL NS NE} (hI : I x1) (hx : x1.k = b1.kernel)
    (hq : Quieted b1.cfg b1.kernel) (h : Exec ki ai ti b1 b) :
    b.cfg = b1.cfg ∧ Quieted b.cfg b.kernel ∧
      ∃ x, ExecRun ki ai ti b1.cfg P b1 x1 b x ∧ I x := by
  induction h with
  | first => exact ⟨rfl, hq, x1, .first, hI⟩
  | entry b b' _ he ih =>
    obtain ⟨c, q, y, hy, hi⟩ := ih
    have hk : y.k = b.kernel := hy.kernel hx
    have F' : Follows I (fun _ _ => True) b.cfg P := c ▸ F
    obtain ⟨c', q', f'⟩ := entry_follows (ai := ai) (ti := ti) hb F' he eokd_true hi hk q
    rw [c] at f'
    obtain ⟨w, hs2, hk2, hw⟩ := f'
    exact ⟨c'.trans c, q', w, .next b b' y w hy he hs2 hk2, hw⟩

end P18
