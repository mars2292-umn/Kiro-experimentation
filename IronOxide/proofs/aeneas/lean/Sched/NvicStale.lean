import Sched.NvicLate
import Sched.StaleK
import Sched.FollowsExec
open Aeneas Aeneas.Std Result

/-!
# The controller's rule for an owed vector, at the pending-bit machine (2026-12-10)

The run in which a stale dispatch stub takes time (`Sched/Stale.lean`,
`Sched/StaleK.lean`) carries three premises about the interrupt
controller, each a guard of a transition: no Job executes while an owed
vector can be taken (`Held`, on `base` and `ev`), the vector taken is one
no owed vector outranks (`take`), and a Task is dispatched only when no
takeable owed vector outranks it (`disp`). The run does not hold the
pending bits, so there they are premises. This file proves them of a
state of the pending-bit machine (`Sched/NvicPending.lean`), where a
vector is owed only if its pending bit and its enable bit are set
(`OwedM`):

- `tk_iff_takes`: the run's "the controller can take the vector of a Task
  of this Priority" (`Tk`) is the controller's rule (`Nv.nvicTakes`) for
  that Task's vector against the execution priority of Thread mode under
  the BASEPRI the Kernel's state calls for.
- `held_of_quiet`: **`Held`**, at a state where the invariant holds and no
  pending enabled exception has a group priority above the execution
  priority of Thread mode. That condition is the one under which Thread
  mode executes an instruction (the machine states it for the supervisor
  call, `MStep.svc`).
- `take_owed_of_inv`: **the guard of `take`**, at a state where the
  controller selects the dispatch vector of a Task: every owed vector is
  of a Task of at most that Task's Priority.
- `disp_owed_of_inv`: **the guard of `disp`**, at the same state, for the
  Task whose vector the controller selects.

And the run restated for one execution, as `Sched/FollowsExec.lean` does
for the run of `Sched/KRun.lean`:

- `AlongN`: an execution by any step relation on the linked Kernel's
  states, and a run of `KNStep` that passes through the Kernel state of
  each boundary in order.
- `property18N_along`: **Property 18 at a boundary of such an execution**,
  the stale stub's time charged.

**What this is not.** It is not the lift of the stale stub's run to the
machine: no theorem here says that an execution of the machine is
followed by a run of `KNStep`. **That theorem is `jr_sim` of
`Sched/NvicStaleRun.lean` (the same night), which uses the three lemmas
of this file; of the three things listed below as missing, the first two
are done there and the third stays assumed.** As written before it:

1. The machine's step for Thread mode (`MStep.env`) carries no condition;
   a Job's instruction executes there whatever is pending. `Held` needs
   the condition `MStep.svc` has (`hq`), on every step in which a Job
   executes. That is a change of the machine's definition, and of the
   theorems over it.
2. Which vectors are owed after a transition is free in the run (`want`).
   On the machine it is the pending bit, and what sets it is the cores'
   `Pend` actions: `Sched/PendCores.lean` proves which bit is pending
   when a core returns and that no core clears one, not that a core sets
   no other. That frame (a core pends only the vector of the Task
   `settle` answered, or its own number over an owed unwind) is not
   proven.
3. At most one Budget event ahead of one owed vector (`bev`) stays
   assumed; with (1) it would follow from the controller taking the owed
   vector before a second Job starts. (2026-12-16: the Kernel's last step
   of an entry removes the event itself, `Sched/BudgetHold.lean`.)

Assumed here: what `Sched/NvicPending.lean` assumes of the tables and the
levels (`Nv.LevelsOk`, `Nv.VectorsOk`), and the invariant `Inv` at the
state. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {A T : Type} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- A vector the machine owes: the dispatch vector of a Task of the
configuration, pending and enabled, whose Task has no Release pending. -/
def OwedM (pv : A → PV) (vector : Nat → Nat) (σ : MS NT NR NP NL NS NE A) (u : Nat) : Prop :=
  u < NT.val ∧ PE pv σ.hw (vector u) ∧ rel σ.b.kernel.sched u ≠ 1

/-- **`Tk` is the controller's rule.** For a Task of the configuration,
the System_Ceiling and the Priority of the Job on top of the stack are
below its Priority exactly when the controller takes an exception of its
vector's group priority against the execution priority of Thread mode. -/
theorem tk_iff_takes {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) (hl : Nv.LevelsOk cfg) {u : Nat} (hu : u < NT.val) :
    Tk cfg (prio cfg u) st.s ↔
      Nv.nvicTakes (Nv.encodeLevel (prio cfg u)) (Nv.dispatchExec cfg st.s) := by
  obtain ⟨hp1, hp7⟩ := hl.1 u hu
  unfold Nv.dispatchExec
  rw [Nv.takes_iff_above hp1 hp7 (Nv.jobLevel_le w hl) (Nv.ceiling_le w hl)]
  unfold Tk Nv.jobLevel
  by_cases hd : st.s.depth.val = 0
  · simp only [hd, if_true, true_or, and_true]
    constructor
    · intro h; exact ⟨h, by omega⟩
    · intro h; exact h.1
  · simp only [hd, if_false, false_or]

/-- The execution priority of Thread mode on the machine is the one the
scheduler state calls for. -/
theorem thrExec_dispatch {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (w : Wf cfg P st) (hs : st.s = σ.b.kernel.sched)
    (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg) (hi : Inv ti tables hv pv vector σ) :
    thrExec hv σ.hw = Nv.dispatchExec cfg st.s := by
  have e := bpB_dispatchExec w hc hs hl
  unfold thrExec
  rw [hi.a1, e, ← hs]

/-- **`Held`, derived.** At a state of the machine where the invariant
holds and no pending enabled exception has a group priority above the
execution priority of Thread mode, no owed vector can be taken. -/
theorem held_of_quiet {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (w : Wf cfg P st) (hs : st.s = σ.b.kernel.sched)
    (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg) (hvo : Nv.VectorsOk cfg vector group)
    (hi : Inv ti tables hv pv vector σ)
    (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
    {owe : Nat → Bool} (hown : ∀ u, owe u = true → OwedM pv vector σ u) :
    Held cfg owe st.s := by
  intro u hu htk
  obtain ⟨hun, hpe, _⟩ := hown u hu
  refine hq _ hpe ?_
  rw [thrExec_dispatch w hs hc hl hi, hvo.2 u hun]
  exact (tk_iff_takes w hl hun).mp htk

/-- **The guard of `take`, derived.** At a state where the invariant holds
and the controller selects the dispatch vector of Task `t`, every owed
vector is of a Task of at most `t`'s Priority. -/
theorem take_owed_of_inv {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (w : Wf cfg P st) (hs : st.s = σ.b.kernel.sched)
    (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg) (hvo : Nv.VectorsOk cfg vector group)
    (hi : Inv ti tables hv pv vector σ) {t : Nat} (ht : t < NT.val)
    (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) (vector t))
    {owe : Nat → Bool} (hown : ∀ u, owe u = true → OwedM pv vector σ u) :
    ∀ u, owe u = true → prio cfg u ≤ prio cfg t := by
  intro u hu
  obtain ⟨hun, hpe, _⟩ := hown u hu
  obtain ⟨_, htk, hbest⟩ := hsel
  rw [thrExec_dispatch w hs hc hl hi] at htk hbest
  rw [hvo.2 t ht] at htk
  have htt : Tk cfg (prio cfg t) st.s := (tk_iff_takes w hl ht).mpr htk
  obtain ⟨ht1, ht7⟩ := hl.1 t ht
  obtain ⟨hu1, hu7⟩ := hl.1 u hun
  by_cases hku : Tk cfg (prio cfg u) st.s
  · have hb := hbest (vector u) hpe (by rw [hvo.2 u hun]; exact (tk_iff_takes w hl hun).mp hku)
    rw [hvo.2 t ht, hvo.2 u hun] at hb
    by_contra hlt
    have hlt' : prio cfg t < prio cfg u := by omega
    have h1 := (Nv.encode_lt hu1 hu7 ht1 ht7).mpr hlt'
    rcases hb with hb | ⟨hb, _⟩ <;> omega
  · by_contra hlt
    exact hku (htt.mono (by omega))

/-- **The guard of `disp`, derived**: at the same state, a takeable owed
vector is of a Task of at most the Priority of the Task whose vector the
controller selects. -/
theorem disp_owed_of_inv {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (w : Wf cfg P st) (hs : st.s = σ.b.kernel.sched)
    (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg) (hvo : Nv.VectorsOk cfg vector group)
    (hi : Inv ti tables hv pv vector σ) {t : Nat} (ht : t < NT.val)
    (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) (vector t))
    {owe : Nat → Bool} (hown : ∀ u, owe u = true → OwedM pv vector σ u) :
    ∀ u, owe u = true → Tk cfg (prio cfg u) st.s → prio cfg u ≤ prio cfg t :=
  fun u hu _ => take_owed_of_inv w hs hc hl hvo hi ht hsel hown u hu

/-! ## The run for one execution -/

/-- Transitions of the run over the Kernel's functions with the stale
stub's time. -/
inductive KNSteps (cfg : logic.Config NT NR NP) (P : Params) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | refl (y : KNSt NT NR NP NL NS NE) : KNSteps cfg P y y
  | step (x y z : KNSt NT NR NP NL NS NE) (h : KNSteps cfg P x y) (hs : KNStep cfg P y z) :
      KNSteps cfg P x z

theorem KNSteps.reach {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KNSt NT NR NP NL NS NE} (h : KNSteps cfg P x y) (hx : KNReach cfg P x) :
    KNReach cfg P y := by
  induction h with
  | refl => exact hx
  | step y z _ hs ih => exact KNReach.step _ _ ih hs

/-- An execution from `b1` to `b` by `step`, and a run with the stale
stub's time from `y1` to `y` through the Kernel state of each boundary in
order (`Along` of `Sched/FollowsExec.lean`, for `KNStep`). -/
inductive AlongN (step : arch.bound.Bound NT NR NP NL NS NE →
      arch.bound.Bound NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (y1 : KNSt NT NR NP NL NS NE) :
    arch.bound.Bound NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | first : AlongN step cfg P b1 y1 b1 y1
  | next (b b' : arch.bound.Bound NT NR NP NL NS NE) (x y : KNSt NT NR NP NL NS NE)
      (h : AlongN step cfg P b1 y1 b x) (hs : step b b')
      (hr : KNSteps cfg P x y) (hk : y.x.k = b'.kernel) : AlongN step cfg P b1 y1 b' y

section along
variable {step : arch.bound.Bound NT NR NP NL NS NE → arch.bound.Bound NT NR NP NL NS NE → Prop}
  {cfg : logic.Config NT NR NP} {P : Params}
  {b1 b : arch.bound.Bound NT NR NP NL NS NE} {y1 y : KNSt NT NR NP NL NS NE}

theorem AlongN.steps (h : AlongN step cfg P b1 y1 b y) : KNSteps cfg P y1 y := by
  induction h with
  | first => exact .refl y1
  | next b b' x y _ _ hr _ ih =>
    clear * - ih hr
    induction hr with
    | refl => exact ih
    | step y z _ hs ih2 => exact .step _ _ _ ih2 hs

theorem AlongN.kernel (hx : y1.x.k = b1.kernel) (h : AlongN step cfg P b1 y1 b y) :
    y.x.k = b.kernel := by
  cases h with
  | first => exact hx
  | next b b' x y _ _ _ hk => exact hk

/-- The first state of the run: the boot state, no stub waiting, nothing
owed. -/
def KNSt.boot (k : logic.kernel.Kernel NT NR NP NL NS NE) : KNSt NT NR NP NL NS NE :=
  ⟨KSt.boot k, none, fun _ => false, fun _ => false, fun _ => false⟩

/-- From the boot state, the run's state at a boundary is one the run
reaches, with the boundary's Kernel state. -/
theorem alongn_knreach (h1 : logic.sched.Sched.new NL cfg = ok b1.kernel.sched)
    (h : AlongN step cfg P b1 (KNSt.boot b1.kernel) b y) :
    KNReach cfg P y ∧ y.x.k = b.kernel :=
  ⟨h.steps.reach (KNReach.boot b1.kernel h1), h.kernel rfl⟩

/-- The hypothesis holds of the execution with no entry. -/
theorem alongn_first : AlongN step cfg P b1 (KNSt.boot b1.kernel) b1 (KNSt.boot b1.kernel) :=
  .first

end along

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at a boundary of an execution that a run with the stale
stub's time follows.** As `property18N_kernel`, for the run's state at the
boundary `b`. No invariant and no hypothesis over every state: `AlongN`,
of this execution alone. -/
theorem property18N_along
    {step : arch.bound.Bound NT NR NP NL NS NE → arch.bound.Bound NT NR NP NL NS NE → Prop}
    {b1 b : arch.bound.Bound NT NR NP NL NS NE} {y : KNSt NT NR NP NL NS NE}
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
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (h : AlongN step b1.cfg (runParams NT.val tasks.val sites.val p windows.val L) b1
      (KNSt.boot b1.kernel) b y) :
    y.x.k = b.kernel ∧
      (0 < y.x.pend i + y.x.run i → ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val) := by
  obtain ⟨hy, hk⟩ := alongn_knreach h1 h
  exact ⟨hk, fun hpos =>
    property18N_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hv hsched hy hpos⟩

end P18
