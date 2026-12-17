import Sched.NvicStale
import Sched.StaleLink2
import Sched.NoPendLast
import Sched.DeferRec
import Sched.StaleDeferK
import Sched.NoEnable
open Aeneas Aeneas.Std Result

/-!
# The stale stub's run follows the pending-bit machine (2026-12-10)

`Sched/NvicStale.lean` proves the three guards of the stale stub's run
(`Sched/StaleK.lean`) of one state of the pending-bit machine. This file
joins the run to executions of that machine.

**The joint run (`JR`).** An execution of the machine with the entry
window (`Sched/NvicLate.lean`), and beside each of its steps the
transitions of the Kernel's functions that the model takes for it (`Seg`),
as `Along` of `Sched/FollowsExec.lean` gives a run for one execution. What
`JR` does not contain:

- the controller's guards of `KNStep` (`Held` on a Job's transition in
  Thread mode or at a supervisor call, the three premises of `take`);
- the owed vectors: they are computed, the vector of Task `u` being owed
  after a step exactly where the `oweK` of the run gives it with `want u`
  the pending bit the machine holds after that step;
- that the stale stub's core runs for an owed vector (`ho` of `stale` and
  of `repend`): which of `stale`, `repend`, `drop` the run takes at the
  end of a window is decided by the owed vectors and the pending bit.

**Proven (`jr_sim`).** Every state of a joint run is one the run of
`KNStep` reaches (`KNReach`), with the machine's Kernel state; where no
stub waits, **the vector of a Task is owed exactly when its pending bit is
set and the Task has no Release pending** (`ExP`); in a window, exactly
when it is pending, recorded as deferred, or the waiting stub's own, and
the Task has no Release pending (`ExW`). From these: `Held` wherever
Thread mode executes (`held_of_quiet`), the guards of `take`
(`take_of_inv`, `take_owed_of_inv`), and at the end of a window a core
that dispatches nothing finds its vector owed or its Task eligible. The
second entry of a dispatched Job's own vector (pended again inside its
stub's window) is the transition `sec`: owed from the dispatch on, paid
by the Job's own account, and taken later as a stale entry with its time.

`property18N_machine`: Property 18 at every state of a joint run, with
the Analyzer's output and `runParams2` (`Sched/StaleLink2.lean`).

**Proven of the Kernel's code, used by `jr_sim`.** Which pending bits an
entry sets is not a premise: `Sched/NoPendLast.lean` proves of every entry
core that it pends no dispatch vector but that of the Task `settle`
answered in the `apply_core` that returns its Kernel state (so nothing
changes the Kernel's state after the selection is pended), its own number,
and, from Thread mode, the recorded vectors; `self_rel` reads that for the
linked Kernel as "a Task with a Release pending in the returned state";
`Sched/DeferRec.lean` proves that an entry taken from Handler mode records
no vector but its own. The unwind's fault paths pend a selection and then
take a HardFault attributed to the Kernel: they end in the safe state
(`selh_safe`), where nothing more is claimed.

**Assumed.**
- The model's side, per execution: `JR` itself (which transitions of the
  Kernel's functions accompany each step, and their times), as `Along`.
- The Budget event ahead of an owed vector: a Job's transition inside a
  Kernel entry other than a supervisor call (a Budget event) is admitted
  where no owed vector can be taken (`GHeld`), or as `KNStep.bev` with
  its premises (one event per owed vector). Not derived here; since
  2026-12-16 `Sched/BudgetHold.lean` states Property 18 without it, for
  executions in which each entry has its last step (`entry::hold_core`).
  For that step `JR` has had since that day the step `wenv`: the hardware
  changes while a stub waits.
- For a deferred entry with its time (`wdefer`): the vector was enabled
  when the controller took it (`hen`), and its group priority is more
  urgent than the waiting stub's (`htk`, the controller's rule; that its
  Task's Priority is above the stub's Task's is derived from it since
  2026-12-11, where `Sched/NvicDefer.lean` assumes it). For every nested
  entry: the exception entry sets no enable bit of a dispatch vector
  (`hne`).
- Of the hardware, beside what `Sched/NvicLate.lean` assumes: the
  peripherals and an exception entry set the pending bit of no dispatch
  vector (`hfr` of `env` and `wtake`, `hpt` of `irq` and `wnest`, `hpe` of
  the `wcore` steps: a dispatch vector is pended by the Kernel only), and
  an exception taken inside a window was pending (`hpm`).
- Of the record of deferred vectors: none is on record at the first
  state (`first`). The joint run carries the record through every step
  (an entry's core is called on the record the last one left), and that
  none is on record wherever no stub waits is then proven (`jr_rec`).
- That the tables bind a dispatch vector to every Task (`hdvt`), and that
  no dispatch vector is pending for a Task without a Release at the first
  state (`hpd1`).

**The stub entry over an owed unwind** (the user's decision of 2026-12-10,
form D): the core of a stub whose Task's Release is still pending and
that dispatches nothing is the step `wcoreP`, the transition `rdrop` of
the run: a section of at most `Kd` on the Task's account, paid from the
pending Release's execution allowance, which holds one `Kd` for it in
`runParams2` (the Analyzer's Δ_dispatch that goes with Δ_hm, R29.3).

**The deferred dispatch vectors** (2026-12-11): the run beside the
execution is the joined run of `Sched/StaleDeferK.lean` (`KXReach`; `KXR`
is a state of it with some set of deferred Tasks). A dispatch vector taken
from Handler mode while a stub waits, whose Task has a Release pending
that can pay, is the step `wdefer`, the transition `KXStep.defer`. That a
vector is deferred at most once in a window is derived, as in
`Sched/NvicDefer.lean`: a deferred vector is disabled when its entry
returns and no entry inside the window enables one (`NoEnable.lean`), and
a vector is taken only while enabled (`hen`). `property18N_machine` is
stated with `runParams3`.

**Not charged in this run:** a deferred vector whose Release's allowance
cannot pay (the step `wnest`, without time); such a core where the Release's allowance
cannot pay (a second one for the same Release, `wcoreR` with `drop`), and
the core of a stub taken for an owed vector that returns with the vector
pending again where the dropped Release's allowances for it are spent
(`repend`; with the Budget-event allowance unused and `Kd ≤ Kt` it is the
timed step `wcoreQ`, `rept`, since 2026-12-11; with the third allowance
unused it is `wcoreQ2`, `rept2`, since 2026-12-12) take no time, as in
`Sched/Late.lean` (since 2026-12-17 `Sched/OwedFree.lean` proves that the
last kind does not occur after a Release for which at most one entry over
an owed unwind is counted, in a run that takes with time what it can pay); a deferred dispatch vector's entry takes none here
(the run of `Sched/Defer.lean` charges it; the two runs are not joined).

Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## Segments of the run -/

/-- The transitions of `KNStep` a segment takes as they are: the
arrival of a Job, a Budget event ahead of an owed vector, and the dispatch
a Job with an owed vector sets aside (`sav`, 2026-12-17). -/
inductive ExtStep (cfg : logic.Config NT NR NP) (P : Params) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | arr (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (t : Nat)
      (ht : t < NT.val) (hsp : ∀ r, x.jl t = some r → r + P.T t ≤ x.now) :
      ExtStep cfg P ⟨x, l, owe, bud, rep⟩ ⟨{ x with
        jl := Function.update x.jl t (some x.now),
        jwait := Function.update x.jwait t true }, l, owe, bud, rep⟩
  | bev (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (u : Nat)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hrun : 0 < x.run x.top) (hrb : 0 < x.rb x.top) (hc : c ≤ P.Kt)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k')
      (hs : k'.sched = x.k.sched)
      (hb : bud u = true) (htk : Tk cfg (prio cfg u) x.k.sched)
      (hmx : ∀ v, owe v = true → Tk cfg (prio cfg v) x.k.sched → prio cfg v ≤ prio cfg u) :
      ExtStep cfg P ⟨x, l, owe, bud, rep⟩ ⟨{ x with
        k := k', ks := c, kp := x.top,
        rb := Function.update x.rb x.top (x.rb x.top - 1) }, l, owe, Function.update bud u false, rep⟩
  | sav (x : KSt NT NR NP NL NS NE) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hot : owe t = true) (hjob : job x.k.sched t = 1) (hrun : P.Kd < x.run t) :
      ExtStep cfg P ⟨x, none, owe, bud, rep⟩
        ⟨{ x with run := Function.update x.run t (x.run t - P.Kd) }, none,
          owe, bud, Function.update rep t true⟩

theorem ExtStep.knstep {cfg : logic.Config NT NR NP} {P : Params}
    {y y' : KNSt NT NR NP NL NS NE} (h : ExtStep cfg P y y') :
    KNStep cfg P y y' ∧ y'.late = y.late ∧ y'.owe = y.owe ∧ y'.x.k.sched = y.x.k.sched := by
  cases h with
  | arr x l owe bud rep t ht hsp => exact ⟨KNStep.arr x l owe bud rep t ht hsp, rfl, rfl, rfl⟩
  | bev x l owe bud rep u hq harmed hk c k' hd hrun hrb hc t i hcode hs hb htk hmx =>
    exact ⟨KNStep.bev x l owe bud rep u hq harmed hk c k' hd hrun hrb hc t i hcode hs hb htk hmx,
      rfl, rfl, hs⟩
  | sav x owe bud rep t ht hot hjob hrun =>
    exact ⟨KNStep.sav x owe bud rep t ht hot hjob hrun, rfl, rfl, rfl⟩

/-- **The transitions of the Kernel's functions between two boundaries of
an execution.** A transition of `KStep` that starts no Job, the owed
vectors after it read with `want`; one in which a Job executes, calls the
Kernel or takes its Budget event is admitted where `G` holds. No guard of
the interrupt controller is a premise. -/
inductive Seg (cfg : logic.Config NT NR NP) (P : Params) (want : Nat → Bool)
    (G : KNSt NT NR NP NL NS NE → Prop) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | refl (y : KNSt NT NR NP NL NS NE) : Seg cfg P want G y y
  | k (y : KNSt NT NR NP NL NS NE) (x x' : KSt NT NR NP NL NS NE) (l : Option Nat)
      (owe bud rep : Nat → Bool) (h : Seg cfg P want G y ⟨x, l, owe, bud, rep⟩) (hs : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : l ≠ none → x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val)
      (hj : KJob cfg P x x' → G ⟨x, l, owe, bud, rep⟩) :
      Seg cfg P want G y ⟨x', l, oweK owe want x.k.sched x'.k.sched,
        oweK bud want x.k.sched x'.k.sched, oweK rep want x.k.sched x'.k.sched⟩
  | ext (y y1 y2 : KNSt NT NR NP NL NS NE) (h : Seg cfg P want G y y1)
      (hs : ExtStep cfg P y1 y2) : Seg cfg P want G y y2

section seg
variable {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
  {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE}

theorem Seg.late (h : Seg cfg P want G y y') : y'.late = y.late := by
  induction h with
  | refl => rfl
  | k x x' l owe bud rep _ hs hdp hlk hj ih => exact ih
  | ext y1 y2 _ hs ih => exact hs.knstep.2.1.trans ih

/-- Two segments in a row are one. -/
theorem Seg.trans {y'' : KNSt NT NR NP NL NS NE} (h : Seg cfg P want G y y')
    (h' : Seg cfg P want G y' y'') : Seg cfg P want G y y'' := by
  induction h' with
  | refl => exact h
  | k x x' l owe bud rep _ hs hdp hlk hj ih => exact .k _ _ _ _ _ _ _ ih hs hdp hlk hj
  | ext y1 y2 _ hs ih => exact .ext _ _ _ ih hs

/-- **A segment is transitions of the stale stub's run**, where the Job's
transitions it admits are ones during which no owed vector can be taken. -/
theorem Seg.steps (hG : ∀ z, G z → Held cfg z.owe z.x.k.sched) (h : Seg cfg P want G y y') :
    KNSteps cfg P y y' := by
  induction h with
  | refl => exact .refl _
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    cases l with
    | none =>
      exact .step _ _ _ ih (KNStep.base x x' owe bud rep want hs hdp (fun h => hG _ (hj h)))
    | some t =>
      exact .step _ _ _ ih
        (KNStep.ev x x' t owe bud rep want hs hdp (hlk (by simp)) (fun h => hG _ (hj h)))
  | ext y1 y2 _ hs ih => exact .step _ _ _ ih hs.knstep.1

/-- A vector owed after a segment was owed before it or is one `want`
marks. -/
theorem Seg.sound (h : Seg cfg P want G y y') :
    ∀ u, y'.owe u = true → y.owe u = true ∨ want u = true := by
  induction h with
  | refl => exact fun u hu => Or.inl hu
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    intro u hu
    dsimp only at hu ih
    unfold oweK at hu
    simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at hu
    rcases hu.1 with h1 | h1
    · exact ih u h1
    · exact Or.inr h1.2
  | ext y1 y2 _ hs ih =>
    intro u hu
    rw [hs.knstep.2.2.1] at hu
    exact ih u hu

/-- A vector `want` marks whose Task had a Release pending or whose entry
was owed before a segment has one of the two after it. -/
theorem Seg.complete (h : Seg cfg P want G y y') :
    ∀ u, want u = true → rel y.x.k.sched u = 1 ∨ y.owe u = true →
      rel y'.x.k.sched u = 1 ∨ y'.owe u = true := by
  induction h with
  | refl => exact fun u _ h => h
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    intro u hw h0
    have h1 := ih u hw h0
    dsimp only at h1 ⊢
    by_cases hr : rel x'.k.sched u = 1
    · exact Or.inl hr
    · right
      unfold oweK
      simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq]
      refine ⟨?_, hr⟩
      rcases h1 with h1 | h1
      · exact Or.inr ⟨h1, hw⟩
      · exact Or.inl h1
  | ext y1 y2 _ hs ih =>
    intro u hw h0
    rw [hs.knstep.2.2.2, hs.knstep.2.2.1]
    exact ih u hw h0

/-- **The owed vectors after a segment are the pended vectors of the
Tasks without a pending Release**, where they were before it (`hex`), the
segment's `want` is the pended set after it, an owed vector stays pended
(`hkeep`) and a vector newly pended is of a Task with a Release pending
at the segment's end (`hfr`). -/
theorem Seg.exact {Pd Pd' : Nat → Prop} (h : Seg cfg P want G y y')
    (hw : ∀ u, want u = true ↔ Pd' u)
    (hex : ∀ u, u < NT.val → (y.owe u = true ↔ (Pd u ∧ rel y.x.k.sched u ≠ 1)))
    (hkeep : ∀ u, u < NT.val → y.owe u = true → Pd' u)
    (hfr : ∀ u, u < NT.val → Pd' u → Pd u ∨ rel y'.x.k.sched u = 1)
    (hok' : OweOk y'.owe y'.x.k.sched) :
    ∀ u, u < NT.val → (y'.owe u = true ↔ (Pd' u ∧ rel y'.x.k.sched u ≠ 1)) := by
  intro u hu
  constructor
  · intro ho
    refine ⟨?_, (hok' u ho).2⟩
    rcases h.sound u ho with h0 | h0
    · exact hkeep u hu h0
    · exact (hw u).mp h0
  · rintro ⟨hp, hr⟩
    have hpd : Pd u := by
      rcases hfr u hu hp with h0 | h0
      · exact h0
      · exact absurd h0 hr
    have h0 : rel y.x.k.sched u = 1 ∨ y.owe u = true := by
      by_cases hr0 : rel y.x.k.sched u = 1
      · exact Or.inl hr0
      · exact Or.inr ((hex u hu).mpr ⟨hpd, hr0⟩)
    rcases h.complete u ((hw u).mpr hp) h0 with h1 | h1
    · exact absurd h1 hr
    · exact h1

end seg

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-! ## The owed vectors and the pending bits -/

/-- **Outside a window: the vector of a Task is owed exactly when its
pending bit is set and the Task has no Release pending.** -/
def ExP (pv : A → PV) (vector : Nat → Nat) (hw : A) (y : KNSt NT NR NP NL NS NE) : Prop :=
  ∀ u, u < NT.val →
    (y.owe u = true ↔ ((pv hw).pend (vector u) = true ∧ rel y.x.k.sched u ≠ 1))

/-- A vector's entry is outstanding inside the window of the stub of
exception number `n`: pending, recorded as deferred, or the stub's own. -/
def PdW (pv : A → PV) (vector : Nat → Nat) (hw : A) (a : arch.cm4.plan.ArchState) (n : Nat)
    (u : Nat) : Prop :=
  (pv hw).pend (vector u) = true ∨ Dfd a (vector u) ∨ vector u = n

/-- **Inside a window**: owed exactly when outstanding (`PdW`) with no
Release pending. -/
def ExW (pv : A → PV) (vector : Nat → Nat) (hw : A) (a : arch.cm4.plan.ArchState) (n : Nat)
    (y : KNSt NT NR NP NL NS NE) : Prop :=
  ∀ u, u < NT.val → (y.owe u = true ↔ (PdW pv vector hw a n u ∧ rel y.x.k.sched u ≠ 1))

/-- `want` outside a window: the pending bit of the Task's vector. -/
def wantP (pv : A → PV) (vector : Nat → Nat) (hw : A) : Nat → Bool :=
  fun u => (pv hw).pend (vector u)

open Classical in
/-- `want` inside a window. -/
noncomputable def wantW (pv : A → PV) (vector : Nat → Nat) (hw : A)
    (a : arch.cm4.plan.ArchState) (n : Nat) : Nat → Bool :=
  fun u => decide (PdW pv vector hw a n u)

theorem wantW_iff (hw : A) (a : arch.cm4.plan.ArchState) (n u : Nat) :
    wantW pv vector hw a n u = true ↔ PdW pv vector hw a n u := by
  unfold wantW
  simp

/-- A Job's transition in Thread mode or at a supervisor call: taken on
the scheduler state and with the owed vectors of the boundary before it. -/
def GThr (s0 : logic.sched.Sched NT NR NL) (owe0 : Nat → Bool) :
    KNSt NT NR NP NL NS NE → Prop :=
  fun z => z.x.k.sched = s0 ∧ z.owe = owe0

/-- A Job's transition inside another Kernel entry (a Budget event):
admitted where no owed vector can be taken. Assumed. -/
def GHeld (cfg : logic.Config NT NR NP) : KNSt NT NR NP NL NS NE → Prop :=
  fun z => Held cfg z.owe z.x.k.sched

/-- No dispatch vector's pending bit is set between `hw` and `hw'` but
that of a Task with a Release pending in `k'`. -/
def PdFr (pv : A → PV) (vector : Nat → Nat) (hw hw' : A)
    (k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∀ u, u < NT.val → (pv hw').pend (vector u) = true →
    (pv hw).pend (vector u) = true ∨ rel k'.sched u = 1

/-- The run's state after the dispatch of Task `t` (`KNStep.ldisp`). -/
def dispSt (P : Params) (x : KSt NT NR NP NL NS NE) (t : U8) (c : Nat)
    (k1 : logic.kernel.Kernel NT NR NP NL NS NE) : KSt NT NR NP NL NS NE :=
  { x with
    k := k1, run := Function.update x.run t.val (x.pend t.val),
    pend := Function.update x.pend t.val 0,
    ks := c, kp := t.val,
    rl := Function.update x.rl t.val (P.S t.val),
    ru := Function.update x.ru t.val (P.S t.val),
    re := Function.update x.re t.val (P.EP t.val),
    rb := Function.update x.rb t.val 1 }

/-! ## The joint run -/

/-- **An execution of the machine with the entry window and the model's
run beside it.** Each constructor is a step of `MStepL` (the plain steps
of `MStep` one by one; an interrupt entry outside a window is of no
dispatch vector: a dispatch stub's entry is `wtake` and one of the
`wcore` steps), with the transitions of the Kernel's functions the model
takes for it. -/
inductive JR (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (vector group : Nat → Nat) (P : Params) (q0 : Nat)
    (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → KNSt NT NR NP NL NS NE → Prop
  | first (a : arch.cm4.plan.ArchState) (ha : ∀ v, ¬ Dfd a v) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ1, none, a⟩ (KNSt.boot σ1.b.kernel)
  /-- Thread mode executes: no pending enabled exception outranks it. -/
  | thr (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (hseg : Seg σ1.b.cfg P (wantP pv vector σ.hw) (GThr σ.b.kernel.sched y.owe) y y')
      (hk : y'.x.k = σ.b.kernel) (haa : a' = a) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a'⟩ y'
  /-- The peripherals change the hardware. -/
  | env (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (he : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (haa : a' = a) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, none, a'⟩ y
  | svc (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (state st' : arch.cm4.plan.ArchState) (frame frame' : Array U32 8#usize) (number : U8)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.svc_core ki ai ti σ.b σ.hw tables state frame number
        = ok ((r, safe), b', hw', st', frame'))
      (hseg : Seg σ1.b.cfg P (wantP pv vector hw') (GThr σ.b.kernel.sched y.owe) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  | fault (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (kind : U8) (ink : Bool)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.fault_core ki ai ti σ.b σ.hw tables state kind ink
        = ok ((r, safe), b', hw', st'))
      (hseg : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  | epi (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (n : U32)
      (plan : U32 × U32 × U32 × U32) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.epilogue_core ki ai ti σ.b σ.hw tables state n
        = ok ((plan, safe), b', hw', st'))
      (hseg : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  | obs (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b')
      (hseg : Seg σ1.b.cfg P (wantP pv vector σ.hw) (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (haa : a' = a) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, none, a'⟩ y'
  /-- An interrupt entry of no dispatch vector, taken from Thread mode. -/
  | irq (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hnd : ¬ DV ti tables n)
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (state st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables state ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hsa : state = a) (hsa' : a' = st')
      (hseg : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  /-- The controller takes the dispatch vector of Task `t` from Thread
  mode; the Kernel section in progress ends first. -/
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (m : U16) (t : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (haa : a' = a)
      (hseg : Seg σ1.b.cfg P (wantP pv vector σ.hw) (fun _ => False) y y1)
      (hk : y1.x.k = σ.b.kernel) (hks : y1.x.ks = 0) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a'⟩
        ⟨y1.x, some t.val, y1.owe, y1.bud, y1.rep⟩
  /-- An interrupt entry taken from Handler mode while a stub waits. -/
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hseg : Seg σ1.b.cfg P (wantW pv vector hw' st' n) (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩ y'
  /-- A dispatch vector taken from Handler mode while a stub waits, and
  deferred, with its time (`KXStep.defer`): the vector was enabled when
  taken (`hen`), its group priority is more urgent than the waiting
  stub's, which is active (`htk`: the controller's rule for a nested
  exception, HW-05), and its Task has a Release pending, whose execution
  allowance pays the section. -/
  | wdefer (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hen : (pv σ.hw).en (vecOf ipsr).val = true)
      (m : U16) (t u : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hbu : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch u))
      (htk : Nv.nvicTakes (group (vecOf ipsr).val) (group n))
      (hseg : Seg σ1.b.cfg P (wantW pv vector hw' st' n) (GHeld σ1.b.cfg) y y1)
      (hk : y1.x.k = b'.kernel) (hks : y1.x.ks = 0)
      (c : Nat) (hc : c ≤ P.Kd) (hrel : rel y1.x.k.sched u.val = 1)
      (hpd : c < y1.x.pend u.val) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩
        ⟨{ y1.x with
            pend := Function.update y1.x.pend u.val (y1.x.pend u.val - c),
            ks := c, kp := NT.val + q0 }, y1.late, y1.owe, y1.bud, y1.rep⟩
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b')
      (hseg : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, some n, a⟩ y'
  /-- The hardware changes while a stub waits (2026-12-16): time passes, the
  peripherals run, the last step of a nested entry writes the compare. No
  bit of a dispatch vector is set or cleared. -/
  | wenv (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a⟩ y
  /-- The stub's core dispatches its Task. `sec`: its own vector is
  pending when the core returns (pended again inside the window); the
  vector is owed from here on, on the Job's account. -/
  | wcoreD (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (pc : U32) (c : Nat) (k1 : logic.kernel.Kernel NT NR NP NL NS NE) (hc : c ≤ P.Kd)
      (hel : Elig σ1.b.cfg y1.x.k.sched t.val)
      (hdk : logic.kernel.Kernel.dispatch y1.x.k σ1.b.cfg t pc = ok k1)
      (sec : Bool) (hsec : (pv hw').pend n = sec)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        (if sec then
          ⟨{ dispSt P y1.x t c k1 with
              re := Function.update (dispSt P y1.x t c k1).re t.val
                ((dispSt P y1.x t c k1).re t.val - P.Kd) }, none,
            Function.update y1.owe t.val true, y1.bud, y1.rep⟩
         else ⟨dispSt P y1.x t c k1, none, y1.owe, y1.bud, y1.rep⟩) y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  /-- The stub's core dispatches nothing, its Task has no Release
  pending, and its vector is not pending when it returns: the stale
  entry, with its time. -/
  | wcoreS (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = false)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, Function.update y1.owe t.val false,
          Function.update y1.bud t.val false, Function.update y1.rep t.val false⟩ y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  /-- The stub's core dispatches nothing and returns with its own vector
  pending again, or with its Task's Release still pending: no time. -/
  | wcoreR (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (hr : rel y1.x.k.sched t.val = 1 ∨ (pv hw').pend n = true)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨y1.x, none, y1.owe, y1.bud, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'

  /-- The stub's core dispatches nothing while its Task's Release is still
  pending (it pends its own vector again over an owed unwind), with its
  time: a section of at most `Kd` on the Task's account, paid from the
  pending Release's execution allowance (`KNStep.rdrop`). -/
  | wcoreP (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val = 1) (hpd : P.Kd < y1.x.pend t.val)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with
            pend := Function.update y1.x.pend t.val (y1.x.pend t.val - P.Kd),
            ks := c, kp := t.val }, none, y1.owe, y1.bud, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'

  /-- The core of a stub taken for an owed vector returns with the vector
  pending again, with its time (`KNStep.rept`): the dropped Release's
  allowance for one Budget event is unused and `Kd ≤ Kt`. -/
  | wcoreQ (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hbd : y1.bud t.val = true) (hkt : P.Kd ≤ P.Kt)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe,
          Function.update y1.bud t.val false, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
  /-- The core of a stub taken for an owed vector returns with the vector
  pending again, with its time, paid from the dropped Release's third
  allowance (`KNStep.rept2`, since 2026-12-12): that allowance is unused and
  the Task's Endpoint allowance holds a dispatch. -/
  | wcoreQ2 (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : Seg σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hrp : y1.rep t.val = true) (hep : P.Kd ≤ P.EP t.val)
      (hpost : Seg σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe, y1.bud,
          Function.update y1.rep t.val false⟩ y')
      (hk : y'.x.k = b'.kernel) :
      JR ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'

/-! ## The simulation -/

/-- A state the joined run over the Kernel's functions reaches, with
some set of deferred Tasks. -/
def KXR (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) (y : KNSt NT NR NP NL NS NE) :
    Prop :=
  ∃ ds, KXReach cfg P q0 ⟨y, ds⟩

section kxr
variable {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}

theorem KXR.kn {y y' : KNSt NT NR NP NL NS NE} (h : KXR cfg P q0 y) (s : KNStep cfg P y y') :
    KXR cfg P q0 y' := by
  obtain ⟨ds, hx⟩ := h
  exact ⟨_, KXReach.step _ _ hx (KXStep.base y y' ds s)⟩

theorem KXR.boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
    (h : logic.sched.Sched.new NL cfg = ok k0.sched) : KXR cfg P q0 (KNSt.boot k0) :=
  ⟨∅, KXReach.boot k0 h⟩

theorem KXReach.wf (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {y : KNSt NT NR NP NL NS NE}
    {ds : Finset Nat} (h : KXReach cfg P q0 ⟨y, ds⟩) :
    Wf cfg P y.x.st ∧ OweOk y.owe y.x.k.sched ∧ (∀ u, y.bud u = true → y.owe u = true) ∧
    (∀ u, y.rep u = true → y.owe u = true) ∧
    (∀ t, y.late = some t → Tk cfg (prio cfg t) y.x.k.sched) :=
  (xreach_wf hq0 (kxsim hNT hq0 h)).1

theorem KXR.wf (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {y : KNSt NT NR NP NL NS NE}
    (h : KXR cfg P q0 y) :
    Wf cfg P y.x.st ∧ OweOk y.owe y.x.k.sched ∧ (∀ u, y.bud u = true → y.owe u = true) ∧
    (∀ u, y.rep u = true → y.owe u = true) ∧
    (∀ t, y.late = some t → Tk cfg (prio cfg t) y.x.k.sched) := by
  obtain ⟨ds, hx⟩ := h
  exact hx.wf hNT hq0

theorem KNSteps.kxr {y y' : KNSt NT NR NP NL NS NE} (h : KNSteps cfg P y y')
    (hy : KXR cfg P q0 y) : KXR cfg P q0 y' := by
  induction h with
  | refl => exact hy
  | step y z _ hs ih => exact ih.kn hs

/-- A segment while a stub waits keeps the set of deferred Tasks. -/
theorem Seg.kx {want : Nat → Bool} {G : KNSt NT NR NP NL NS NE → Prop}
    {y y' : KNSt NT NR NP NL NS NE} {ds : Finset Nat}
    (hG : ∀ z, G z → Held cfg z.owe z.x.k.sched) (h : Seg cfg P want G y y')
    (hy : KXReach cfg P q0 ⟨y, ds⟩) (hl : y.late ≠ none) : KXReach cfg P q0 ⟨y', ds⟩ := by
  induction h with
  | refl => exact hy
  | k x x' l owe bud rep hseg hs hdp hlk hj ih =>
    have hll : l ≠ none := by
      have := hseg.late
      dsimp only at this
      rw [this]; exact hl
    obtain ⟨t, rfl⟩ := Option.ne_none_iff_exists'.mp hll
    have := KXReach.step _ _ ih
      (KXStep.base _ _ ds (KNStep.ev x x' t owe bud rep want hs hdp (hlk (by simp))
        (fun h => hG _ (hj h))))
    rwa [if_neg (by simp)] at this
  | ext y1 y2 hseg hs ih =>
    have hll : y1.late ≠ none := by rw [hseg.late]; exact hl
    have := KXReach.step _ _ ih (KXStep.base _ _ ds hs.knstep.1)
    rwa [if_neg hll] at this

end kxr

/-- What `jr_sim` proves of a state of a joint run. -/
def JInv (ti : arch.cm4.entry.Tables T) (tables : T) (hv : A → HV) (pv : A → PV)
    (vector : Nat → Nat) (P : Params) (q0 : Nat) (σ1 : MS NT NR NP NL NS NE A)
    (τ : MSL NT NR NP NL NS NE A) (y : KNSt NT NR NP NL NS NE) : Prop :=
  τ.σ.b.cfg = σ1.b.cfg ∧ KXR σ1.b.cfg P q0 y ∧ y.x.k = τ.σ.b.kernel ∧
  (τ.w = none → y.late = none ∧
    (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ ∧ ExP pv vector τ.σ.hw y)) ∧
  (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
    ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
    (τ.σ.safe = false →
      InvW ti tables hv pv vector τ.σ τ.ast n ∧ ExW pv vector τ.σ.hw τ.ast n y) ∧
    ∃ ds, KXReach σ1.b.cfg P q0 ⟨y, ds⟩ ∧
      (τ.σ.safe = false → ∀ u ∈ ds, u < NT.val ∧ (pv τ.σ.hw).en (vector u) = false))

theorem vec_inj {cfg : logic.Config NT NR NP} (hvo : Nv.VectorsOk cfg vector group) {u t : Nat}
    (hu : u < NT.val) (ht : t < NT.val) (e : vector u = vector t) : u = t := by
  rcases Nat.lt_trichotomy u t with h | h | h
  · have := hvo.1 _ _ h ht; omega
  · exact h
  · have := hvo.1 _ _ h hu; omega

/-- A Task whose vector the controller can take has no Job on the stack. -/
theorem tk_job0 {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL} (w : Wf cfg P st)
    {t : Nat} (ht : t < NT.val) (htk : Tk cfg (prio cfg t) st.s) : job st.s t = 0 := by
  by_contra hne
  obtain ⟨p, hp, hpt⟩ := (w.on_stack t ht).mp hne
  rcases htk.2 with h0 | h0
  · omega
  · by_cases e : p = st.s.depth.val - 1
    · rw [← e, hpt] at h0; omega
    · have := w.sorted p (st.s.depth.val - 1) (by omega) (by omega)
      rw [hpt] at this; omega

/-- **For the linked Kernel, a vector `apply_core` pended is that of a
Task with a Release pending in the Kernel state it returned**, where that
state is started and not the safe state: `settle` answered the Task
`Sched::select` admits, and the acknowledgements after it leave the
scheduler state. -/
theorem self_rel (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {cfg : logic.Config NT NR NP}
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    {b' : arch.bound.Bound NT NR NP NL NS NE}
    (hst : b'.kernel.started = true) (hns : b'.kernel.safe_state = false)
    {u : Nat} (hu : u < NT.val) (h : SelF ki ai ti tables b' (vector u)) :
    rel b'.kernel.sched u = 1 := by
  obtain ⟨ka, hwa, hwb, sa, sb, sf, t, q, k1, w, happ, hset, hvec, hw⟩ := h
  obtain ⟨hcfg, r, kk, hsetk, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, kk, hsetk, hacks⟩
  have hsch : b'.kernel.sched = ka.kernel.sched := kapplied_sched ⟨r, kk, hsetk, hacks⟩
  rw [hb.settle] at hset
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at hset
  simp only [bind_eq_ok] at hset
  obtain ⟨⟨x, k1'⟩, hk1, hset⟩ := hset
  have hset := ok_inj hset
  have ex : x = (some t, q) := congrArg Prod.fst hset
  subst ex
  have hsel := settle_sel hk1 (hfl.2 ▸ hns) (hfl.1 ▸ hst)
  obtain ⟨hel, _⟩ := select_some hNT hsel
  have htn : t.val < NT.val := hel.1
  have hbd := htab.vec_bind t w htn hvec
  have hvt : vector t.val = w.val := htab.bind_vec w t hbd
  have e : u = t.val := vec_inj hvo hu htn (hw.symm.trans hvt.symm)
  rw [hsch, e]
  exact (elig_views.mp hel).2.1

/-- The unwind's fault paths end in the safe state. -/
theorem selh_safe (hb : IsBoundT ki) {b' : arch.bound.Bound NT NR NP NL NS NE} {v : Nat}
    (h : SelH ki ai ti tables b' v) : b'.kernel.safe_state = true := by
  obtain ⟨km, k2, hw, hw', s, s', sf, _, hf, happ⟩ := h
  obtain ⟨hcfg, r, kk, hsetk, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, kk, hsetk, hacks⟩
  rw [hfl.2]
  rw [hb.fault] at hf
  exact fault_kernel_safe (bound_fault hf).1

/-- **The frame of an entry of the linked Kernel**: a dispatch vector
pending after it was pending before, or is in `O`, or is the vector of a
Task with a Release pending in the Kernel state the entry returned. -/
theorem frame_of (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {cfg : logic.Config NT NR NP}
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {O : Nat → Prop}
    (hnp : NoPd (DV ti tables) (SelO ki ai ti tables b' O) pv hw' hw)
    (hst : b'.kernel.started = true) (hns : b'.kernel.safe_state = false) :
    ∀ u, u < NT.val → (pv hw').pend (vector u) = true →
      (pv hw).pend (vector u) = true ∨ O (vector u) ∨ rel b'.kernel.sched u = 1 := by
  intro u hu hp
  rcases hnp _ (hdvt u hu) hp with h0 | h0 | h0
  · exact Or.inl h0
  · exact Or.inr (Or.inl h0)
  · exact Or.inr (Or.inr (self_rel hb hNT hvo htab hst hns hu h0))

section sim
variable {P : Params} {cfg : logic.Config NT NR NP} {q0 : Nat}

/-- A segment that ends outside a window, from a state whose owed vectors
are those of `Pd`. -/
theorem seg_exq (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {hw' : A} {Pd : Nat → Prop}
    {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE}
    (hy : KXR cfg P q0 y) (hG : ∀ z, G z → Held cfg z.owe z.x.k.sched)
    (hseg : Seg cfg P (wantP pv vector hw') G y y')
    (hex : ∀ u, u < NT.val → (y.owe u = true ↔ (Pd u ∧ rel y.x.k.sched u ≠ 1)))
    (hkeep : ∀ u, u < NT.val → y.owe u = true → (pv hw').pend (vector u) = true) :
    KXR cfg P q0 y' ∧
    ((∀ u, u < NT.val → (pv hw').pend (vector u) = true → Pd u ∨ rel y'.x.k.sched u = 1) →
      ExP pv vector hw' y') := by
  have hr' := (hseg.steps hG).kxr hy
  exact ⟨hr', fun hfr => hseg.exact (Pd := Pd)
    (Pd' := fun u => (pv hw').pend (vector u) = true)
    (fun u => Iff.rfl) hex hkeep hfr (KXR.wf hNT hq0 hr').2.1⟩

/-- `seg_exq` with the frame under a condition. -/
theorem seg_exh (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {hw' : A} {Pd : Nat → Prop} {C : Prop}
    {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE}
    (hy : KXR cfg P q0 y) (hG : ∀ z, G z → Held cfg z.owe z.x.k.sched)
    (hseg : Seg cfg P (wantP pv vector hw') G y y')
    (hex : ∀ u, u < NT.val → (y.owe u = true ↔ (Pd u ∧ rel y.x.k.sched u ≠ 1)))
    (hkeep : ∀ u, u < NT.val → y.owe u = true → (pv hw').pend (vector u) = true)
    (hfr : C → ∀ u, u < NT.val → (pv hw').pend (vector u) = true →
      Pd u ∨ rel y'.x.k.sched u = 1) :
    KXR cfg P q0 y' ∧ (C → ExP pv vector hw' y') := by
  obtain ⟨hr', hexf⟩ := seg_exq (pv := pv) (vector := vector) hNT hq0 hy hG hseg hex hkeep
  exact ⟨hr', fun hc => hexf (hfr hc)⟩

/-- A segment inside a window. -/
theorem seg_exw (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {hw hw' : A} {a a' : arch.cm4.plan.ArchState} {n : Nat}
    {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE}
    (hy : KXR cfg P q0 y) (hG : ∀ z, G z → Held cfg z.owe z.x.k.sched)
    (hseg : Seg cfg P (wantW pv vector hw' a' n) G y y') (hex : ExW pv vector hw a n y)
    (hkeep : ∀ u, u < NT.val → y.owe u = true → PdW pv vector hw' a' n u)
    (hfr : ∀ u, u < NT.val → PdW pv vector hw' a' n u →
      PdW pv vector hw a n u ∨ rel y'.x.k.sched u = 1) :
    KXR cfg P q0 y' ∧ ExW pv vector hw' a' n y' := by
  have hr' := (hseg.steps hG).kxr hy
  exact ⟨hr', hseg.exact (Pd := PdW pv vector hw a n) (Pd' := PdW pv vector hw' a' n)
    (fun u => wantW_iff hw' a' n u) hex hkeep hfr
    (KXR.wf hNT hq0 hr').2.1⟩

/-- **The stub's core clears no pending bit of a dispatch vector and
pends every recorded one.** -/
theorem core_keeps [PSpec ai pv] (htab : TabOk ti tables vector NT.val)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw1 hw' : A}
    {a a' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hev : EnvHw hv pv (DV ti tables) hw hw1) (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti b hw1 tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a')) :
    (∀ v, DV ti tables v → (pv hw).pend v = true → (pv hw').pend v = true) ∧
    (∀ v, DV ti tables v → Dfd a v → (pv hw').pend v = true) := by
  obtain ⟨hwa, hwb, s1, hloop, hpre, hmid⟩ :=
    irq_entry_core_thread (D := DV ti tables) (pv := pv) (dv_intake htab)
      (fun m hm => dv_bound m hm) her he
  have hsets := irq_entry_core_loop_sets (pv := pv) hloop
  have hlpk : PK (DV ti tables) pv hwb hwa :=
    irq_entry_core_loop_pk (D := DV ti tables) (pv := pv) (dv_intake htab) hloop
  have hto : PK (DV ti tables) pv hwb hw := (PK.trans hev.2 hpre).trans hlpk
  exact ⟨fun v hd h => (hmid.1 v hd).1 ((hto v hd).1 h),
    fun v hd h => (hmid.1 v hd).1 (hsets v h).2⟩

/-- What the three steps of a stub's core share: the Kernel section in
progress ends, the run's state before the core. -/
theorem wcore_pre [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a a' : arch.cm4.plan.ArchState}
    {y y1 : KNSt NT NR NP NL NS NE} {hw1 hw' : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {b' : arch.bound.Bound NT NR NP NL NS NE}
    (hc : σ.b.cfg = cfg) (hy : KXR cfg P q0 y) (hkk : y.x.k = σ.b.kernel)
    {m : U16} {t0 : U8} (hmn : m.val = n)
    (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t0))
    (hlate : y.late = some t0.val)
    (hWi : InvW ti tables hv pv vector σ a n) (hexw : ExW pv vector σ.hw a n y)
    (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
    (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a'))
    (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    (hrest : Seg cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
    {t : U8} (hbt' : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t)) :
    b'.cfg = cfg ∧ KXR cfg P q0 y1 ∧ ExW pv vector σ.hw a n y1 ∧ y1.late = some t.val ∧
    t.val < NT.val ∧ vector t.val = n ∧
    (∀ u, u < NT.val → PdW pv vector σ.hw a n u → u ≠ t.val →
      (pv hw').pend (vector u) = true) ∧
    (safe = false → Inv ti tables hv pv vector ⟨b', hw', safe⟩) ∧
    (safe = false → ∀ u, u < NT.val → (pv hw').pend (vector u) = true →
      PdW pv vector σ.hw a n u ∨ rel b'.kernel.sched u = 1) := by
  have hmv : m = vecOf ipsr := by scalar_tac
  subst hmv
  have htt : t0 = t := by
    rw [hbnd] at hbt'
    have e := ok_inj hbt'
    injection e
  subst htt
  have htn := hbt _ t0 hbnd
  have hvt : vector t0.val = n := (htab.bind_vec _ t0 hbnd).trans hmn
  obtain ⟨hr1, hex1⟩ := seg_exw (pv := pv) (vector := vector) hNT hq0 hy (fun z hz => hz.elim) hrest
    hexw (fun u hu ho => ((hexw u hu).mp ho).1) (fun u hu hp => Or.inl hp)
  obtain ⟨hK1, hK2⟩ := core_keeps (pv := pv) htab hev her he
  have hcr : CoreRet ki ai ti σ.b b' :=
    Or.inr (Or.inl ⟨hw1, hw', tables, a, a', ipsr, psp, control, er, _, he⟩)
  obtain ⟨w, _, _, _⟩ := KXR.wf hNT hq0 hy
  have hinv : safe = false → Inv ti tables hv pv vector ⟨b', hw', safe⟩ := by
    intro hs'
    subst hs'
    exact inv_core hb hNT hvo htab w (by show y.x.k.sched = _; rw [hkk]) hc hWi hev hip her he
  refine ⟨(coreret_ksh hb hcr).1.trans hc, hr1, hex1, hrest.late.trans hlate, htn, hvt, ?_,
    hinv, ?_⟩
  · intro u hu hp hne
    rcases hp with hp | hp | hp
    · exact hK1 _ (hdvt u hu) hp
    · exact hK2 _ (hdvt u hu) hp
    · exact absurd (vec_inj hvo hu htn (hp.trans hvt.symm)) hne
  · intro hs' u hu hp
    have hi' := hinv hs'
    have hnp := irq_entry_core_thread_pf (D := DV ti tables) (pv := pv)
      (O := fun v => v = n ∨ Dfd a v) (dv_intake htab) her he (Or.inl hip) (fun v h => Or.inr h)
    rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hi'.st hi'.ns u hu hp with
      h0 | (h0 | h0) | h0
    · exact Or.inl (Or.inl (hpe u hu h0))
    · exact Or.inl (Or.inr (Or.inr h0))
    · exact Or.inl (Or.inr (Or.inl h0))
    · exact Or.inr h0

/-- **A nested entry inside a window**, not ended in the safe state: the
window's invariant holds after it, and the owed vectors after the
transitions the model takes for it are again the outstanding ones
(`ExW`). -/
theorem wnest_ex [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a st' : arch.cm4.plan.ArchState}
    {y y' : KNSt NT NR NP NL NS NE} {hw1 hw' : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {b' : arch.bound.Bound NT NR NP NL NS NE}
    {G : KNSt NT NR NP NL NS NE → Prop}
    (hWi : InvW ti tables hv pv vector σ a n) (hexw : ExW pv vector σ.hw a n y)
    (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
    (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, false), b', hw', st'))
    (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
    (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    (hseg : Seg cfg P (wantW pv vector hw' st' n) G y y')
    (hk : y'.x.k = b'.kernel) (hok' : OweOk y'.owe y'.x.k.sched) :
    InvW ti tables hv pv vector ⟨b', hw', false⟩ st' n ∧ ExW pv vector hw' st' n y' := by
  have hW' := invw_nest hb hNT htab hWi ht hm0 her he
  refine ⟨hW', ?_⟩
  have hfr : PdFr pv vector σ.hw hw' b'.kernel := by
    intro u hu hp
    have hnp := irq_entry_core_nested_pf (D := DV ti tables) (pv := pv)
      (O := fun v => v = (vecOf ipsr).val) (dv_intake htab) her he rfl
    rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hW'.st hW'.ns u hu hp with
      h0 | h0 | h0
    · exact Or.inl (hpt u hu h0)
    · left; rw [h0]; exact hpm
    · exact Or.inr h0
  have hrd : (∀ u, u < NT.val → Dfd st' (vector u) →
        Dfd a (vector u) ∨ vector u = (vecOf ipsr).val) ∧
      (∀ u, u < NT.val → vector u = (vecOf ipsr).val →
        Dfd st' (vector u) ∨ (pv hw').pend (vector u) = true) := by
    rcases irq_entry_core_nested_rec her he with ho | ⟨h1, h2⟩
    · exact absurd (overflow_safe (pv := pv) hb hNT htab ho) (by decide)
    · refine ⟨fun u _ h => h1 _ h, fun u hu e => ?_⟩
      obtain ⟨t', ht'⟩ := dv_bound (vecOf ipsr) (e ▸ hdvt u hu)
      exact Or.inl (e ▸ h2 t' ht' hm0)
  obtain ⟨hrec, hdf⟩ := hrd
  rcases irq_entry_core_nested (D := DV ti tables) (pv := pv) (dv_intake htab)
    (fun m hm => dv_bound m hm) her he with ho | ⟨_, hd, hbits, _⟩
  · exact absurd (overflow_safe (pv := pv) hb hNT htab ho) (by decide)
  · refine hseg.exact (Pd := PdW pv vector σ.hw a n) (Pd' := PdW pv vector hw' st' n)
      (fun u => wantW_iff hw' st' n u) hexw ?_ ?_ hok'
    · intro u hu ho
      rcases ((hexw u hu).mp ho).1 with hp | hp | hp
      · by_cases e : vector u = (vecOf ipsr).val
        · rcases hdf u hu e with h0 | h0
          · exact Or.inr (Or.inl h0)
          · exact Or.inl h0
        · exact Or.inl ((hbits _ (hdvt u hu)).1 ((ht.2 _ (hdvt u hu)).1 e hp))
      · exact Or.inr (Or.inl (hd _ hp))
      · exact Or.inr (Or.inr hp)
    · intro u hu hp
      rcases hp with hp | hp | hp
      · rcases hfr u hu hp with h0 | h0
        · exact Or.inl (Or.inl h0)
        · exact Or.inr (by rw [hk]; exact h0)
      · rcases hrec u hu hp with h0 | h0
        · exact Or.inl (Or.inr (Or.inl h0))
        · exact Or.inl (Or.inl (by rw [h0]; exact hpm))
      · exact Or.inl (Or.inr (Or.inr hp))

/-- **No vector is on the record of deferred vectors where no stub
waits**: the entries taken from Thread mode that are no interrupt entry
leave the record, and an interrupt entry taken from Thread mode leaves it
empty (`Sched/DeferRec.lean`). -/
theorem jr_rec {P : Params} {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
    {y : KNSt NT NR NP NL NS NE} (h : JR ki ai ti tables hv pv vector group P q0 σ1 τ y) :
    τ.w = none → ∀ v, ¬ Dfd τ.ast v := by
  induction h with
  | first a ha => exact fun _ => ha
  | thr σ a a' y y' hjr hs hq hseg hk haa ih =>
    intro _; subst haa; exact ih rfl
  | env σ a a' y hjr hs hw1 he hfr haa ih =>
    intro _; subst haa; exact ih rfl
  | svc σ a a' y y' hjr hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa'
      ih =>
    intro _ v hv
    subst hsa; subst hsa'
    exact ih rfl v (hv.of_eq (svc_core_df he).symm)
  | fault σ a a' y y' hjr hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    intro _ v hv
    subst hsa; subst hsa'
    exact ih rfl v (hv.of_eq (fault_core_df he).symm)
  | epi σ a a' y y' hjr hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    intro _ v hv
    subst hsa; subst hsa'
    exact ih rfl v (hv.of_eq (epilogue_core_df he).symm)
  | obs σ a a' y y' hjr hs b' he hseg hk haa ih =>
    intro _; subst haa; exact ih rfl
  | irq σ a a' y y' hjr hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw'
      hip her he hpt hsa hsa' hseg hk ih =>
    intro _
    subst hsa'
    exact irq_entry_core_thread_clear her he
  | wtake σ a a' y y1 hjr hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks ih =>
    intro hw; cases hw
  | wnest σ n a y y' hjr hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hseg hk ih =>
    intro hw; cases hw
  | wdefer σ n a y y1 hjr hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    intro hw; cases hw
  | wobs σ n a y y' hjr hs b' he hseg hk ih =>
    intro hw; cases hw
  | wenv σ n a y hjr hs hw1 hev hfr hne ih =>
    intro hw; cases hw
  | wcoreD σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' pc c k1 hc0 hel hdk sec hsec hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he
  | wcoreS σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he
  | wcoreR σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest t hbt' hr hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he
  | wcoreP σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hpd hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he
  | wcoreQ σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hbd hkt hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he
  | wcoreQ2 σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hrp hep hpost hk ih =>
    intro _
    exact irq_entry_core_thread_clear her he

set_option maxHeartbeats 4000000 in
/-- **The stale stub's run follows every joint run, and the owed vectors
are the pending bits.** At every state of a joint run from `σ1`: the
configuration is `σ1`'s; the run's state is one `KNStep` reaches and has
the machine's Kernel state; where no stub waits the invariant of
`Sched/NvicPending.lean` holds and the owed vectors are `ExP`; where one
waits, the run has its Task waiting, the window's invariant holds and the
owed vectors are `ExW` (the invariants unless the last entry ended in the
safe state). -/
theorem jr_sim [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JR ki ai ti tables hv pv vector group P q0 σ1 τ y) :
    JInv ti tables hv pv vector P q0 σ1 τ y := by
  -- the guard of a Job's transition in Thread mode or at a supervisor call
  have thrG : ∀ {σ : MS NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE},
      σ.b.cfg = σ1.b.cfg → KXR σ1.b.cfg P q0 y → y.x.k = σ.b.kernel →
      Inv ti tables hv pv vector σ → ExP pv vector σ.hw y →
      (∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw)) →
      ∀ z : KNSt NT NR NP NL NS NE,
        GThr σ.b.kernel.sched y.owe z → Held σ1.b.cfg z.owe z.x.k.sched := by
    intro σ y hc hy hkk hi hex hq z hz
    obtain ⟨e1, e2⟩ := hz
    rw [e1, e2]
    obtain ⟨w, ho, _, _⟩ := KXR.wf hNT hq0 hy
    have hws : y.x.st.s = σ.b.kernel.sched := by show y.x.k.sched = _; rw [hkk]
    have hh := held_of_quiet w hws hc hl hvo hi hq (owe := y.owe) (fun u hu =>
      ⟨(ho u hu).1, ⟨((hex u (ho u hu).1).mp hu).1, hi.en _ (hdvt u (ho u hu).1)⟩,
        by rw [← hkk]; exact ((hex u (ho u hu).1).mp hu).2⟩)
    rw [hws] at hh
    exact hh
  -- a plain step of the machine with its segment
  have plain : ∀ {σ σ' : MS NT NR NP NL NS NE A} {y y' : KNSt NT NR NP NL NS NE}
      {G : KNSt NT NR NP NL NS NE → Prop} (a' : arch.cm4.plan.ArchState),
      σ.b.cfg = σ1.b.cfg → KXR σ1.b.cfg P q0 y → y.x.k = σ.b.kernel → y.late = none →
      Inv ti tables hv pv vector σ → ExP pv vector σ.hw y →
      MStep ki ai ti tables hv pv group σ σ' →
      (∀ u, u < NT.val → (pv σ.hw).pend (vector u) = true →
        (pv σ'.hw).pend (vector u) = true) →
      (σ'.b.kernel.started = true → σ'.b.kernel.safe_state = false →
        PdFr pv vector σ.hw σ'.hw σ'.b.kernel) →
      (∀ z, G z → Held σ1.b.cfg z.owe z.x.k.sched) →
      Seg σ1.b.cfg P (wantP pv vector σ'.hw) G y y' → y'.x.k = σ'.b.kernel →
      JInv ti tables hv pv vector P q0 σ1 ⟨σ', none, a'⟩ y' := by
    intro σ σ' y y' G a' hc hy hkk hlate hi hex hm hkeep hfr hG hseg hk'
    obtain ⟨hr', hexf⟩ := seg_exq (pv := pv) (vector := vector) hNT hq0 hy hG hseg hex
      (fun u hu ho => hkeep u hu ((hex u hu).mp ho).1)
    obtain ⟨w, _, _, _⟩ := KXR.wf hNT hq0 hy
    obtain ⟨w', _, _, _⟩ := KXR.wf hNT hq0 hr'
    have hc' : σ'.b.cfg = σ1.b.cfg := by
      rcases mstep_coreret hm with e | hcr
      · rw [e]; exact hc
      · exact (coreret_ksh hb hcr).1.trans hc
    refine ⟨hc', hr', hk', fun _ => ⟨hseg.late.trans hlate, fun hs' => ?_⟩,
      fun n hn => by cases hn⟩
    have hi' := mstep_inv hb hNT hl hvo htab w (by show y.x.k.sched = _; rw [hkk]) hc w'
      (by show y'.x.k.sched = _; rw [hk']) hi hm hs'
    exact ⟨hi', hexf (fun u hu hp => by rw [hk']; exact hfr hi'.st hi'.ns u hu hp)⟩
  induction h with
  | first a _ =>
    refine ⟨rfl, KXR.boot σ1.b.kernel h1, rfl, fun _ => ⟨rfl, fun _ => ⟨hi1, ?_⟩⟩,
      fun n hn => by cases hn⟩
    intro u hu
    constructor
    · intro ho; simp [KNSt.boot] at ho
    · rintro ⟨hp, hr⟩
      exact absurd (hpd1 u hu hp) hr
  | thr σ a a' y y' hjr hs hq hseg hk _ ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    obtain ⟨hr', hexf⟩ := seg_exq (pv := pv) (vector := vector) hNT hq0 hy
      (thrG hcf hy hkk hi hex hq) hseg hex (fun u hu ho => ((hex u hu).mp ho).1)
    exact ⟨hcf, hr', hk, fun _ => ⟨hseg.late.trans hlate,
      fun _ => ⟨hi, hexf (fun u hu hp => Or.inl hp)⟩⟩, fun n hn => by cases hn⟩
  | env σ a a' y hjr hs hw1 he hfr _ ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    exact plain (G := fun (_ : KNSt NT NR NP NL NS NE) => False) a' hcf hy hkk hlate hi hex (MStep.env σ hw1 hs he)
      (fun u hu hp => (he.2 _ (hdvt u hu)).1 hp) (fun _ _ u hu hp => Or.inl (hfr u hu hp))
      (fun z hz => hz.elim) (Seg.refl y) hkk
  | svc σ a a' y y' hjr hs hq state st' frame frame' number r safe b' hw' he hseg hk _ _
      ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    have hpk := (svc_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) he).1
    exact plain a' hcf hy hkk hlate hi hex
      (MStep.svc σ hs hq state st' frame frame' number r safe b' hw' he)
      (fun u hu hp => (hpk _ (hdvt u hu)).1 hp)
      (fun hst hns u hu hp => by
        have hnp := svc_core_pf (D := DV ti tables) (pv := pv) (O := fun _ => False)
          (dv_intake htab) he
        rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hst hns u hu hp with h0 | h0 | h0
        · exact Or.inl h0
        · exact h0.elim
        · exact Or.inr h0)
      (thrG hcf hy hkk hi hex hq) hseg hk
  | fault σ a a' y y' hjr hs state st' kind ink r safe b' hw' he hseg hk _ _ ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    have hpk := fault_core_pk (D := DV ti tables) (pv := pv) (dv_intake htab) he
    exact plain a' hcf hy hkk hlate hi hex
      (MStep.fault σ hs state st' kind ink r safe b' hw' he)
      (fun u hu hp => (hpk _ (hdvt u hu)).1 hp)
      (fun hst hns u hu hp => by
        have hnp := fault_core_pf (D := DV ti tables) (pv := pv) (O := fun _ => False)
          (dv_intake htab) he
        rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hst hns u hu hp with h0 | h0 | h0
        · exact Or.inl h0
        · exact h0.elim
        · exact Or.inr h0)
      (fun z hz => hz) hseg hk
  | epi σ a a' y y' hjr hs state st' n plan safe b' hw' he hseg hk _ _ ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    have hpk := epilogue_core_pk (D := DV ti tables) (pv := pv) (dv_intake htab) he
    exact plain a' hcf hy hkk hlate hi hex
      (MStep.epi σ hs state st' n plan safe b' hw' he)
      (fun u hu hp => (hpk _ (hdvt u hu)).1 hp)
      (fun hst hns u hu hp => by
        have hnp := epilogue_core_pf (D := DV ti tables) (pv := pv) (O := fun _ => False)
          (dv_intake htab) he
        rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hst hns u hu hp with
          h0 | (h0 | h0) | h0
        · exact Or.inl h0
        · exact h0.elim
        · have := selh_safe hb h0
          rw [hns] at this
          cases this
        · exact Or.inr h0)
      (fun z hz => hz) hseg hk
  | obs σ a a' y y' hjr hs b' he hseg hk _ ih =>
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    exact plain a' hcf hy hkk hlate hi hex (MStep.obs σ hs b' he)
      (fun u hu hp => hp) (fun _ _ u hu hp => Or.inl hp) (fun z hz => hz) hseg hk
  | irq σ a a' y y' hjr hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw'
      hip her he hpt hsa _ hseg hk ih =>
    have hst0 : ∀ v, ¬ Dfd state v := by
      rw [hsa]; exact jr_rec hjr rfl
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    have hpk := (irq_entry_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab)
      (fun m hm => dv_bound m hm) her he).1
    exact plain a' hcf hy hkk hlate hi hex
      (MStep.irq σ hs n hn0 hsel hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he)
      (fun u hu hp => (hpk _ (hdvt u hu)).1
        ((ht.2 _ (hdvt u hu)).1 (fun e => hnd (e ▸ hdvt u hu)) hp))
      (fun hst hns u hu hp => by
        have hnp := irq_entry_core_thread_pf (D := DV ti tables) (pv := pv)
          (O := fun v => v = n ∨ Dfd state v) (dv_intake htab) her he (Or.inl hip)
          (fun v h => Or.inr h)
        rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hst hns u hu hp with
          h0 | (h0 | h0) | h0
        · exact Or.inl (hpt u hu h0)
        · exact absurd (h0 ▸ hdvt u hu) hnd
        · exact absurd h0 (hst0 _)
        · exact Or.inr h0)
      (fun z hz => hz) hseg hk
  | wtake σ a a' y y1 hjr hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks ih =>
    have ha : ∀ v, ¬ Dfd a' v := by
      rw [haa]; exact jr_rec hjr rfl
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := ih
    obtain ⟨hlate, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    obtain ⟨hr1, hexf⟩ := seg_exq (pv := pv) (vector := vector) hNT hq0 hy (fun z hz => hz.elim)
      hseg hex (fun u hu ho => ((hex u hu).mp ho).1)
    have hex1 := hexf (fun u hu hp => Or.inl hp)
    have hl1 : y1.late = none := hseg.late.trans hlate
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hk hks hex1 hr1 hi hex hcf
    subst hl1
    obtain ⟨w1, ho1, _, _⟩ := KXR.wf hNT hq0 hr1
    have hws : x1.st.s = σ.b.kernel.sched := by show x1.k.sched = _; rw [hk]
    have htn := hbt m t hbnd
    have hvt : vector t.val = n := (htab.bind_vec m t hbnd).trans hmn
    have hsel' : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) (vector t.val) := by
      rw [hvt]; exact hsel
    obtain ⟨htk, hmax⟩ := take_of_inv (group := group) hNT w1 hws hcf hl hvo hi htn hsel'
    have hownM : ∀ u, o1 u = true → OwedM pv vector σ u := fun u hu =>
      ⟨(ho1 u hu).1, ⟨((hex1 u (ho1 u hu).1).mp hu).1, hi.en _ (hdvt u (ho1 u hu).1)⟩,
        by rw [← hk]; exact ((hex1 u (ho1 u hu).1).mp hu).2⟩
    have hown := take_owed_of_inv w1 hws hcf hl hvo hi htn hsel' hownM
    obtain ⟨ds0, hx1⟩ := hr1
    have hx2 : KXReach σ1.b.cfg P q0 ⟨⟨x1, some t.val, o1, b1, r1⟩, ∅⟩ := by
      have := KXReach.step _ _ hx1
        (KXStep.base _ _ ds0 (KNStep.take x1 t.val o1 b1 r1 hks htk hmax hown))
      rwa [if_pos rfl] at this
    refine ⟨hcf, ⟨∅, hx2⟩, hk, (fun hn => by cases hn), fun n' hn' => ?_⟩
    cases hn'
    refine ⟨m, t, hmn, hbnd, rfl, fun _ => ⟨invw_take hi ht hn0, ?_⟩, ∅, hx2,
      fun _ u hu => by simp at hu⟩
    intro u hu
    constructor
    · intro ho
      obtain ⟨hp, hr⟩ := (hex1 u hu).mp ho
      refine ⟨?_, hr⟩
      by_cases e : vector u = n
      · exact Or.inr (Or.inr e)
      · exact Or.inl ((ht.2 _ (hdvt u hu)).1 e hp)
    · rintro ⟨hp, hr⟩
      refine (hex1 u hu).mpr ⟨?_, hr⟩
      rcases hp with hp | hp | hp
      · exact hfr u hu hp
      · exact absurd hp (ha _)
      · rw [hp]; exact hsel.1.1
  | wnest σ n a y y' hjr hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hseg hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t, hmn, hbnd, hlate, hW, ds, hx, hoff⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, st', ipsr, psp, control, er, _, he⟩)
    have hx' := hseg.kx (fun z hz => hz) hx (by rw [hlate]; simp)
    refine ⟨(coreret_ksh hb hcr).1.trans hcf, ⟨ds, hx'⟩, hk, (fun hn => by cases hn),
      fun n' hn' => ?_⟩
    cases hn'
    refine ⟨m, t, hmn, hbnd, hseg.late.trans hlate, fun hs' => ?_, ds, hx', fun _ u hu => ?_⟩
    · dsimp only at hs'
      subst hs'
      exact wnest_ex hb hNT hvo htab hdvt hWi hexw ht hm0 her he hpm hpt hseg hk
        (hx'.wf hNT hq0).2.1
    · obtain ⟨hun, e3⟩ := hoff hs u hu
      exact ⟨hun, off_kept (irq_entry_core_nested_ne (D := DV ti tables) (pv := pv)
        (dv_intake htab) her he) (hdvt u hun) (off_kept (fun m hm => hne m hm) (hdvt u hun) e3)⟩
  | wdefer σ n a y y1 hjr hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m0, t0, hmn0, hbnd0, hlate, hW, ds, hx, hoff⟩ := hsome n rfl
    have hmm : m0 = m := by scalar_tac
    subst hmm
    have htt : t0 = t := by
      rw [hbnd0] at hbnd
      have e := ok_inj hbnd
      injection e
    subst htt
    obtain ⟨hWi, hexw⟩ := hW hs
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, st', ipsr, psp, control, er, _, he⟩)
    have hx1 := hseg.kx (fun z hz => hz) hx (by rw [hlate]; simp)
    have hl1 : y1.late = some t0.val := hseg.late.trans hlate
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hk hks hrel hpd hx1 hseg ⊢
    subst hl1
    have hun : u.val < NT.val := hbt _ u hbu
    have hvu : vector u.val = (vecOf ipsr).val := htab.bind_vec _ u hbu
    have htn0 : t0.val < NT.val := hbt _ t0 hbnd0
    -- the Task is above the waiting stub's: the controller took its vector
    -- over the active stub (2026-12-11, derived; it was a premise)
    have hpr : prio σ1.b.cfg t0.val < prio σ1.b.cfg u.val := by
      have hvt : vector t0.val = n := (htab.bind_vec _ t0 hbnd0).trans hmn0
      obtain ⟨ht1, ht7⟩ := hl.1 t0.val htn0
      obtain ⟨hu1, hu7⟩ := hl.1 u.val hun
      have hg : Nv.encodeLevel (prio σ1.b.cfg u.val)
          < Nv.encodeLevel (prio σ1.b.cfg t0.val) := by
        rw [← hvo.2 u.val hun, ← hvo.2 t0.val htn0, hvu, hvt]
        exact htk
      exact (Nv.encode_lt hu1 hu7 ht1 ht7).mp hg
    have hnotin : u.val ∉ ds := by
      intro hin
      have := (hoff hs u.val hin).2
      rw [hvu, hen] at this
      cases this
    have hx2 := KXReach.step _ _ hx1
      (KXStep.defer x1 t0.val u.val c o1 b1 r1 ds hks hun hpr hrel hnotin hc hpd)
    refine ⟨(coreret_ksh hb hcr).1.trans hcf, ⟨_, hx2⟩, hk, (fun hn => by cases hn),
      fun n' hn' => ?_⟩
    cases hn'
    refine ⟨m0, t0, hmn0, hbnd0, rfl, fun hs' => ?_, insert u.val ds, hx2, fun hs' w hw => ?_⟩
    · dsimp only at hs'
      subst hs'
      obtain ⟨hW', hex1⟩ := wnest_ex (y' := ⟨x1, some t0.val, o1, b1, r1⟩) hb hNT hvo htab hdvt
        hWi hexw ht hm0 her he hpm hpt hseg hk (hx1.wf hNT hq0).2.1
      exact ⟨hW', hex1⟩
    · dsimp only at hs' ⊢
      rcases Finset.mem_insert.mp hw with e | hw'
      · rw [e]
        refine ⟨hun, ?_⟩
        rcases irq_entry_core_nested_off (D := DV ti tables) (pv := pv) (dv_intake htab) her hbu
          ⟨vecOf ipsr, u, rfl, hbu⟩ he with ho | hf
        · have := overflow_safe (pv := pv) hb hNT htab ho
          rw [hs'] at this
          cases this
        · rw [hvu]; exact hf
      · obtain ⟨hwn, e3⟩ := hoff hs w hw'
        exact ⟨hwn, off_kept (irq_entry_core_nested_ne (D := DV ti tables) (pv := pv)
          (dv_intake htab) her he) (hdvt w hwn)
          (off_kept (fun m hm => hne m hm) (hdvt w hwn) e3)⟩
  | wobs σ n a y y' hjr hs b' he hseg hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hc2, _⟩ := bobserve_k ho
    obtain ⟨hr', hex'⟩ := seg_exw (pv := pv) (vector := vector) hNT hq0 hy (fun z hz => hz) hseg
      hexw (fun u hu ho => ((hexw u hu).mp ho).1) (fun u hu hp => Or.inl hp)
    obtain ⟨ds, hx, hoff⟩ := hDS
    have hx' := hseg.kx (fun z hz => hz) hx (by rw [hlate]; simp)
    refine ⟨hc2.trans hcf, hr', hk, (fun hn => by cases hn), fun n' hn' => ?_⟩
    cases hn'
    exact ⟨m, t, hmn, hbnd, hseg.late.trans hlate, fun _ => ⟨obs_invw hWi ho, hex'⟩, ds, hx',
      fun _ => hoff hs⟩
  | wenv σ n a y hjr hs hw1 hev hfr hne ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨ds, hx, hoff⟩ := hDS
    refine ⟨hcf, hy, hkk, (fun hn => by cases hn), fun n' hn' => ?_⟩
    cases hn'
    refine ⟨m, t, hmn, hbnd, hlate, fun _ => ⟨env_invw hWi hev, fun u hu => ?_⟩, ds, hx,
      fun _ u hu => ⟨(hoff hs u hu).1, off_kept (fun m hm => hne m hm)
        (hdvt u (hoff hs u hu).1) (hoff hs u hu).2⟩⟩
    rw [hexw u hu]
    have e : (pv hw1).pend (vector u) = true ↔ (pv σ.hw).pend (vector u) = true :=
      ⟨hfr u hu, (hev.2 _ (hdvt u hu)).1⟩
    unfold PdW
    dsimp only
    rw [e]
  | wcoreD σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' pc c k1 hc0 hel hdk sec hsec hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hks hex1 hr1 hel hdk hpost
    subst hl1
    obtain ⟨w1, ho1, _, _⟩ := KXR.wf hNT hq0 hr1
    obtain ⟨_, _, hrl, hjb, _⟩ := start_views (dispatch_eff hdk)
    have hrt : rel x1.k.sched t.val = 1 := (elig_views.mp hel).2.1
    have hot : o1 t.val = false := OweOk.off ho1 hrt
    have hrD : KXR σ1.b.cfg P q0 ⟨dispSt P x1 t c k1, none, o1, b1, r1⟩ :=
      KXR.kn hr1 (KNStep.ldisp x1 t pc c k1 o1 b1 r1 hks hel hc0 hdk)
    cases sec with
    | false =>
      simp only [Bool.false_eq_true, ↓reduceIte] at hpost
      suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
        obtain ⟨hr', hexf⟩ := hq
        exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
          fun n hn => by cases hn⟩
      refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrD (fun z hz => hz) hpost
        (Pd := fun u => PdW pv vector σ.hw a n u ∧ u ≠ t.val) ?_ ?_ ?_
      · intro u hu
        show (o1 u = true ↔ ((PdW pv vector σ.hw a n u ∧ u ≠ t.val) ∧ rel k1.sched u ≠ 1))
        rw [hrl u]
        by_cases e : u = t.val
        · rw [e, hot]; simp
        · simp only [e, ite_false]
          constructor
          · intro ho
            obtain ⟨hp, hr⟩ := (hex1 u hu).mp ho
            exact ⟨⟨hp, e⟩, hr⟩
          · rintro ⟨⟨hp, _⟩, hr⟩
            exact (hex1 u hu).mpr ⟨hp, hr⟩
      · intro u hu ho
        have ho0 : o1 u = true := ho
        have hne : u ≠ t.val := by
          intro e; rw [e, hot] at ho0; cases ho0
        exact hkp u hu ((hex1 u hu).mp ho0).1 hne
      · intro hs' u hu hp
        rcases hfr hs' u hu hp with h0 | h0
        · left
          refine ⟨h0, fun e => ?_⟩
          rw [e, hvt, hsec] at hp
          cases hp
        · right; rw [hk]; exact h0
    | true =>
      simp only [↓reduceIte] at hpost
      have hrS := KXR.kn hrD (KNStep.sec (dispSt P x1 t c k1) o1 b1 r1 t.val htn hot
        (by show rel k1.sched t.val ≠ 1; rw [hrl]; simp)
        (by show job k1.sched t.val = 1; rw [hjb]; simp)
        (by show P.Kd ≤ Function.update x1.re t.val (P.EP t.val) t.val
            rw [Function.update_self]; exact hEP _))
      suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
        obtain ⟨hr', hexf⟩ := hq
        exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
          fun n hn => by cases hn⟩
      refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrS (fun z hz => hz) hpost
        (Pd := PdW pv vector σ.hw a n) ?_ ?_ ?_
      · intro u hu
        show (Function.update o1 t.val true u = true ↔
          (PdW pv vector σ.hw a n u ∧ rel k1.sched u ≠ 1))
        rw [hrl u]
        by_cases e : u = t.val
        · rw [e]
          simp only [Function.update_self, ite_true]
          exact ⟨fun _ => ⟨Or.inr (Or.inr hvt), by omega⟩, fun _ => trivial⟩
        · rw [Function.update_of_ne e]
          simp only [e, ite_false]
          exact hex1 u hu
      · intro u hu ho
        by_cases e : u = t.val
        · rw [e, hvt]; exact hsec
        · have ho' : o1 u = true := by
            have : Function.update o1 t.val true u = true := ho
            rwa [Function.update_of_ne e] at this
          exact hkp u hu ((hex1 u hu).mp ho').1 e
      · intro hs' u hu hp
        rcases hfr hs' u hu hp with h0 | h0
        · exact Or.inl h0
        · right; rw [hk]; exact h0
  | wcoreS σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hks hex1 hr1 hr hpost
    subst hl1
    have hot : o1 t.val = true := (hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hr⟩
    have hrS := KXR.kn hr1 (KNStep.stale x1 t.val c o1 b1 r1 hks hot hc0)
    suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
      obtain ⟨hr', hexf⟩ := hq
      exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
        fun n hn => by cases hn⟩
    refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrS (fun z hz => hz) hpost
      (Pd := fun u => PdW pv vector σ.hw a n u ∧ u ≠ t.val) ?_ ?_ ?_
    · intro u hu
      show (Function.update o1 t.val false u = true ↔
        ((PdW pv vector σ.hw a n u ∧ u ≠ t.val) ∧ rel x1.k.sched u ≠ 1))
      by_cases e : u = t.val
      · rw [e]; simp
      · rw [Function.update_of_ne e]
        constructor
        · intro ho
          obtain ⟨hp0, hr0⟩ := (hex1 u hu).mp ho
          exact ⟨⟨hp0, e⟩, hr0⟩
        · rintro ⟨⟨hp0, _⟩, hr0⟩
          exact (hex1 u hu).mpr ⟨hp0, hr0⟩
    · intro u hu ho
      have ho0 : Function.update o1 t.val false u = true := ho
      by_cases e : u = t.val
      · rw [e] at ho0; simp at ho0
      · rw [Function.update_of_ne e] at ho0
        exact hkp u hu ((hex1 u hu).mp ho0).1 e
    · intro hs' u hu hp0
      rcases hfr hs' u hu hp0 with h0 | h0
      · left
        refine ⟨h0, fun e => ?_⟩
        rw [e, hvt, hp] at hp0
        cases hp0
      · right; rw [hk]; exact h0
  | wcoreR σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest t hbt' hr hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hex1 hr1 hr hpost
    subst hl1
    obtain ⟨w1, ho1, _, _, htk1⟩ := KXR.wf hNT hq0 hr1
    have hrE : KXR σ1.b.cfg P q0 ⟨x1, none, o1, b1, r1⟩ := by
      by_cases ho : o1 t.val = true
      · exact KXR.kn hr1 (KNStep.repend x1 t.val o1 b1 r1 ho)
      · have hrel : rel x1.k.sched t.val = 1 := by
          by_contra hne
          exact ho ((hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hne⟩)
        have htk := htk1 t.val rfl
        have hj0 : job x1.k.sched t.val = 0 := tk_job0 w1 htn htk
        exact KXR.kn hr1
          (KNStep.drop x1 t.val o1 b1 r1 (elig_views.mpr ⟨htn, hrel, hj0, htk.1, htk.2⟩))
    suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
      obtain ⟨hr', hexf⟩ := hq
      exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
        fun n hn => by cases hn⟩
    refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrE (fun z hz => hz) hpost
      (Pd := PdW pv vector σ.hw a n) hex1 ?_ ?_
    · intro u hu ho
      have ho0 : o1 u = true := ho
      by_cases e : u = t.val
      · rcases hr with h0 | h0
        · rw [e] at ho0
          exact absurd h0 ((hex1 t.val htn).mp ho0).2
        · rw [e, hvt]; exact h0
      · exact hkp u hu ((hex1 u hu).mp ho0).1 e
    · intro hs' u hu hp0
      rcases hfr hs' u hu hp0 with h0 | h0
      · exact Or.inl h0
      · right; rw [hk]; exact h0
  | wcoreP σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hpd hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hks hex1 hr1 hr hpd hpost
    subst hl1
    obtain ⟨w1, ho1, _, _, htk1⟩ := KXR.wf hNT hq0 hr1
    have htk := htk1 t.val rfl
    have hj0 : job x1.k.sched t.val = 0 := tk_job0 w1 htn htk
    have hot : o1 t.val = false := OweOk.off ho1 hr
    have hrE := KXR.kn hr1
      (KNStep.rdrop x1 t.val c o1 b1 r1 hks (elig_views.mpr ⟨htn, hr, hj0, htk.1, htk.2⟩) hc0 hpd)
    suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
      obtain ⟨hr', hexf⟩ := hq
      exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
        fun n hn => by cases hn⟩
    refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrE (fun z hz => hz) hpost
      (Pd := PdW pv vector σ.hw a n) hex1 ?_ ?_
    · intro u hu ho
      have ho0 : o1 u = true := ho
      have hne : u ≠ t.val := by
        intro e; rw [e, hot] at ho0; cases ho0
      exact hkp u hu ((hex1 u hu).mp ho0).1 hne
    · intro hs' u hu hp0
      rcases hfr hs' u hu hp0 with h0 | h0
      · exact Or.inl h0
      · right; rw [hk]; exact h0

  | wcoreQ σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hbd hkt hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hks hex1 hr1 hr hbd hpost
    subst hl1
    have hot : o1 t.val = true := (hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hr⟩
    have hrE := KXR.kn hr1 (KNStep.rept x1 t.val c o1 b1 r1 hks hot hbd hkt hc0)
    suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
      obtain ⟨hr', hexf⟩ := hq
      exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
        fun n hn => by cases hn⟩
    refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrE (fun z hz => hz) hpost
      (Pd := PdW pv vector σ.hw a n) hex1 ?_ ?_
    · intro u hu ho
      have ho0 : o1 u = true := ho
      by_cases e : u = t.val
      · rw [e, hvt]; exact hp
      · exact hkp u hu ((hex1 u hu).mp ho0).1 e
    · intro hs' u hu hp0
      rcases hfr hs' u hu hp0 with h0 | h0
      · exact Or.inl h0
      · right; rw [hk]; exact h0
  | wcoreQ2 σ n a a' y y1 y' hjr hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hrp hep hpost hk ih =>
    obtain ⟨hcf, hy, hkk, _, hsome⟩ := ih
    obtain ⟨m, t0, hmn, hbnd, hlate, hW, hDS⟩ := hsome n rfl
    obtain ⟨hWi, hexw⟩ := hW hs
    obtain ⟨hc', hr1, hex1, hl1, htn, hvt, hkp, hinv, hfr⟩ :=
      wcore_pre (pv := pv) hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn hbnd hlate hWi hexw hev hip
        her he hpe hrest hbt'
    obtain ⟨x1, l1, o1, b1, r1⟩ := y1
    dsimp only at hl1 hks hex1 hr1 hr hrp hpost
    subst hl1
    have hot : o1 t.val = true := (hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hr⟩
    have hrE := KXR.kn hr1 (KNStep.rept2 x1 t.val c o1 b1 r1 hks hot hrp hep hc0)
    suffices hq : KXR σ1.b.cfg P q0 y' ∧ (safe = false → ExP pv vector hw' y') by
      obtain ⟨hr', hexf⟩ := hq
      exact ⟨hc', hr', hk, fun _ => ⟨hpost.late, fun hs' => ⟨hinv hs', hexf hs'⟩⟩,
        fun n hn => by cases hn⟩
    refine seg_exh (pv := pv) (vector := vector) hNT hq0 hrE (fun z hz => hz) hpost
      (Pd := PdW pv vector σ.hw a n) hex1 ?_ ?_
    · intro u hu ho
      have ho0 : o1 u = true := ho
      by_cases e : u = t.val
      · rw [e, hvt]; exact hp
      · exact hkp u hu ((hex1 u hu).mp ho0).1 e
    · intro hs' u hu hp0
      rcases hfr hs' u hu hp0 with h0 | h0
      · exact Or.inl h0
      · right; rw [hk]; exact h0
end sim

/-! ## Property 18 -/

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of a joint run of the pending-bit
machine, the stale stub's time and the second entry's charged.** The
statement of `property18N_kernel`, with `runParams3` (since 2026-12-11:
the deferred dispatch vectors charged as well), for the run beside
an execution of the machine: none of the interrupt controller's guards
and no premise about which vectors are owed. -/
theorem property18N_machine [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE}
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
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JR ki ai ti tables hv pv vector group
      (runParams3 NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) σ1 τ y) :
    y.x.k = τ.σ.b.kernel ∧
      (0 < y.x.pend i + y.x.run i → ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val) := by
  have hq0 : hkSrc NT.val < (runParams3 NT.val tasks.val sites.val p windows.val L).NQ := by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega
  obtain ⟨_, ⟨dsy, hy⟩, hk, _⟩ := jr_sim hb hNT hq0 hl hvec htab hbt hdvt
    (rp2_EP_ge NT.val tasks.val sites.val p windows.val L) h1 hi1 hpd1 h
  exact ⟨hk, fun hpos =>
    property18X tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched ⟨_, kxsim hNT hq0 hy, rfl⟩ hpos⟩

end P18
