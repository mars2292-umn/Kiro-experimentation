import Sched.Late
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-!
# The run that charges a deferred dispatch vector (2026-12-03)

`Sched/Late.lean`'s run has the 5.8a entry window: a dispatch stub taken
and its core not yet run. On the hardware the dispatch vector of a Task of
a higher Priority can be taken inside that window; its core disables and
records the vector and returns (a deferred entry, Verification_Plan 5.8a),
and the vector is taken again after the stub's core. In `Late.lean` that
entry takes no time. Since 2026-12-02 the Analyzer has a term for it
(`spec_od`, `spec_oe`). This file adds the entry to the run with its time
and proves the bound of `stage4L` with that term.

- `DStep.defer`: while a stub of Task `t` waits and no Kernel section is
  in progress, the vector of a Task `u` of a higher Priority that has a
  pending Release and has not been deferred since the stub was taken is
  deferred. The entry takes `c ≤ Kd` units of Kernel time (one dispatch at
  most). The scheduler state does not change.
- `stage4D`: **the bound of `stage4L` over that run**, where the fixed
  point holds `g k` more for each Job of a Task `k` of the level (one
  dispatch when a Task of a lower Priority exists) and `Dl` dispatches
  more in the blocking allowance (the Tasks below the one under analysis,
  less one).

The argument. Each pending Release carries an allowance `ph` for one
deferred entry (a ghost of the run; no transition's condition reads it):
`g` when the Release is made pending, less what its deferred entry took,
none once the Release is dispatched or dropped. `fresh`: a pending Release
above the stub's Task that has not been deferred in this window was made
pending after the stub was taken (`level_empty`), so it has its whole
allowance, and a vector is deferred at most once for one Release.

The bound is proven on a virtual state (`virt`): the run's state with each
allowance added to the Release's pending execution, under the parameters
with `g` added to each Budget (`addG`). Every transition of the run is a
transition of `Sched/Run.lean` on the virtual state (`Step.to_virt`,
`WStep.to_virt`), after the allowance of a Release that leaves the pending
state is removed (`LWin.lower`), so `level_step` and `full_step`
(`Sched/Stage.lean`, `Sched/Late.lean`) apply as they are. A deferred
entry moves `c` units from the Release's allowance to a Kernel section on
an event source's account:

- for a level that holds the deferred Task, the owed work is unchanged
  (`LWin.defer_lvl`): the entry is paid by that Task's own term;
- for a level above it, while a stub of a Task below the level waits, the
  time comes out of the blocking allowance (`LWin.defer_low`). Those
  entries are of distinct Tasks below the level other than the stub's
  (`mlow_bound`), so `Dl` dispatches cover them.

What is assumed in the run's shape: a deferred entry begins with no Kernel
section in progress and takes at most one dispatch; its Kernel time runs
on the account of an event source the analysis counts (`q0`), to which
nothing is added. Not in the run: the entry of a dispatch vector whose
Task has no pending Release (a stale pending bit), which has no account,
as the stale stub has none. No statement of another file is changed.
Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv)

variable {NT NR NL NP NS NE : Usize}

/-! ## The virtual state -/

/-- The parameters with `g k` more Budget for Task `k`. -/
def addG (P : Params) (g : Nat → Nat) : Params := { P with C := fun k => P.C k + g k }

/-- The state with `ph u` more pending execution for Task `u`: the
allowance of its pending Release for one deferred entry, not yet used. -/
def virt (st : St NT NR NL) (ph : Nat → Nat) : St NT NR NL :=
  { st with pend := fun u => st.pend u + ph u }

/-- The allowances with those of the Tasks that have no pending Release
after the transition removed. -/
def phKeep (s' : logic.sched.Sched NT NR NL) (ph : Nat → Nat) : Nat → Nat :=
  fun u => if rel s' u = 1 then ph u else 0

/-- The allowances after a transition: a Release made pending is given
`g`, a Release that stays pending keeps what it has, and a Task without a
pending Release has none. -/
def phNext (g : Nat → Nat) (s s' : logic.sched.Sched NT NR NL) (ph : Nat → Nat) : Nat → Nat :=
  fun u => if rel s' u = 1 then (if rel s u = 1 then ph u else g u) else 0

theorem ph_same {g : Nat → Nat} {s s' : logic.sched.Sched NT NR NL} {ph : Nat → Nat}
    (hok : ∀ u, ph u ≠ 0 → rel s u = 1) (hrel : ∀ u, rel s' u = 1 ↔ rel s u = 1) :
    phKeep s' ph = ph ∧ phNext g s s' ph = ph := by
  constructor <;> funext u <;> simp only [phKeep, phNext]
  · split
    · rfl
    · rename_i h1
      by_contra h
      exact h1 ((hrel u).mpr (hok u (Ne.symm h)))
  · split
    · rename_i h1
      simp only [(hrel u).mp h1, ite_true]
    · rename_i h1
      by_contra h
      exact h1 ((hrel u).mpr (hok u (Ne.symm h)))

theorem phNext_ok {g : Nat → Nat} {s s' : logic.sched.Sched NT NR NL} {ph : Nat → Nat} :
    ∀ u, phNext g s s' ph u ≠ 0 → rel s' u = 1 := by
  intro u h
  unfold phNext at h
  by_contra hc
  simp only [hc, ite_false] at h
  exact h rfl

theorem phKeep_le (s' : logic.sched.Sched NT NR NL) (ph : Nat → Nat) (u : Nat) :
    phKeep s' ph u ≤ ph u := by
  unfold phKeep; split <;> omega

/-- The eligibility test reads the scheduler state only. -/
theorem same_iff {a b : Nat} (h : a = b) : (a = 1 ↔ b = 1) := by rw [h]

theorem eplain_virt {P : Params} {st : St NT NR NL} {ph : Nat → Nat} {q : Nat}
    (hdl : ∀ t, P.dlOf q = some t → ∃ a, st.jl t = some a ∧ a + P.D t ≤ st.now ∧
      (0 < st.pend t + st.run t ∨ st.jwait t = true)) :
    ∀ t, P.dlOf q = some t → ∃ a, (virt st ph).jl t = some a ∧ a + P.D t ≤ (virt st ph).now ∧
      (0 < (virt st ph).pend t + (virt st ph).run t ∨ (virt st ph).jwait t = true) := by
  intro t ht
  obtain ⟨a, h1, h2, h3⟩ := hdl t ht
  refine ⟨a, h1, h2, h3.imp (fun h => ?_) id⟩
  show 0 < st.pend t + ph t + st.run t
  omega

/-- The pending execution after a Release is made pending, in the virtual
state. -/
theorem virt_erel_pend {g : Nat → Nat} {s s' : logic.sched.Sched NT NR NL} {ph : Nat → Nat}
    (pend : Nat → Nat) (t d : Nat)
    (hok : ∀ u, ph u ≠ 0 → rel s u = 1)
    (hrl : ∀ k, rel s' k = if k = t then 1 else rel s k) :
    (fun u => Function.update pend t (pend t + d) u + phNext g s s' ph u)
      = Function.update (fun u => pend u + ph u) t
          (pend t + ph t + (d + (if rel s t = 1 then 0 else g t))) := by
  funext u
  by_cases hu : u = t
  · subst hu
    simp only [Function.update_self, phNext, hrl, ite_true]
    split
    · omega
    · rename_i h1
      have : ph u = 0 := by
        by_contra h; exact h1 (hok u h)
      omega
  · simp only [Function.update_of_ne hu, phNext, hrl, hu, ite_false]
    split
    · rfl
    · rename_i h1
      have : ph u = 0 := by
        by_contra h; exact h1 (hok u h)
      omega

/-- The pending execution after a Release leaves the pending state (a
dispatch or a dropped Release), in the virtual state. -/
theorem virt_clear_pend {g : Nat → Nat} {s s' : logic.sched.Sched NT NR NL} {ph : Nat → Nat}
    (pend : Nat → Nat) (t : Nat)
    (hrl : ∀ k, rel s' k = if k = t then 0 else rel s k) :
    (fun u => Function.update pend t 0 u + phNext g s s' ph u)
      = Function.update (fun u => pend u + phKeep s' ph u) t 0
    ∧ phKeep s' ph t = 0 := by
  constructor
  · funext u
    by_cases hu : u = t
    · subst hu
      simp [Function.update_self, phNext, hrl]
    · simp only [Function.update_of_ne hu, phNext, phKeep, hrl, hu, ite_false]
      split
      · rfl
      · rfl
  · simp [phKeep, hrl]

/-- Every transition of the run is one of the virtual state, from the state
with the allowances of the Releases that leave the pending state removed. -/
theorem Step.to_virt {cfg : logic.Config NT NR NP} {P : Params} (g : Nat → Nat)
    {st st' : St NT NR NL} {ph : Nat → Nat} (hok : ∀ u, ph u ≠ 0 → rel st.s u = 1)
    (h : Step cfg P st st') :
    Step cfg (addG P g) (virt st (phKeep st'.s ph)) (virt st' (phNext g st.s st'.s ph)) := by
  cases h with
  | jarrive t ht hsp =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.jarrive (P := addG P g) (virt st ph) t ht hsp
  | earrive q hq hsp =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.earrive (P := addG P g) (virt st ph) q hq hsp
  | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs =>
    obtain ⟨_, hrl, _⟩ := make_pending_views hs
    have e1 : phKeep s' ph = ph := by
      funext u
      by_cases h0 : ph u = 0
      · simp [phKeep, h0]
      · have h1 : rel s' u = 1 := by
          rw [hrl]
          by_cases hu : u = t.val
          · simp [hu]
          · simp only [hu, ite_false]; exact hok u h0
        simp [phKeep, h1]
    dsimp only
    rw [e1]
    have e := virt_erel_pend (g := g) st.pend t.val d hok hrl
    have hstep := Step.erel (P := addG P g) (virt st ph) q t
      (d + (if rel st.s t.val = 1 then 0 else g t.val)) c s' hq hk hw hrel hj (by omega)
      (by show _ ≤ P.C t.val + g t.val
          split <;> omega) hc hs
    unfold virt at hstep ⊢
    dsimp only at hstep ⊢
    rw [e]
    exact hstep
  | eplain q c hq hk hw hc hdl =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.eplain (P := addG P g) (virt st ph) q c hq hk hw hc (eplain_virt hdl)
  | edefer q t c s' hq hk hw hrel hc hr0 hs =>
    obtain ⟨_, hrl, _⟩ := defer_views hs
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => by
      rw [hrl]
      by_cases hu : u = t.val
      · simp only [hu, ite_true]; omega
      · simp only [hu, ite_false])
    dsimp only
    rw [e1, e2]
    exact Step.edefer (P := addG P g) (virt st ph) q t c s' hq hk hw hrel hc hr0 hs
  | ktick hk hj =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.ktick (P := addG P g) (virt st ph) hk hj
  | dispatch t c s' hk he hmax hc hs =>
    obtain ⟨_, _, hrl, _⟩ := start_views hs
    obtain ⟨e, e0⟩ := virt_clear_pend (g := g) (ph := ph) st.pend t.val hrl
    have hstep := Step.dispatch (P := addG P g) (virt st (phKeep s' ph)) t c s' hk he hmax hc hs
    unfold virt at hstep ⊢
    dsimp only at hstep ⊢
    rw [e]
    rw [e0, Nat.add_zero] at hstep
    exact hstep
  | lock hne hk r a c s' hrun hrl hc ha hal hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((lock_views hs).1.1 u))
    dsimp only
    rw [e1, e2]
    exact Step.lock (P := addG P g) (virt st ph) hne hk r a c s' hrun hrl hc ha hal hs
  | unlock hne hk r c s' hrun hru hc hal hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((unlock_views hs).1.1 u))
    dsimp only
    rw [e1, e2]
    exact Step.unlock (P := addG P g) (virt st ph) hne hk r c s' hrun hru hc hal hs
  | svc hne hk c hd hrun hre hal =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.svc (P := addG P g) (virt st ph) hne hk c hd hrun hre hal
  | bevent hne hk c hd hrun hrb hc =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.bevent (P := addG P g) (virt st ph) hne hk c hd hrun hrb hc
  | idle hne hk hj hd =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.idle (P := addG P g) (virt st ph) hne hk hj hd
  | exec hne hk hj hd hr hal =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact Step.exec (P := addG P g) (virt st ph) hne hk hj hd hr hal
  | finish hne hk hj ov c r s' hd hr0 hr hov hc hal hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((finish_top_views hs).2.2.2.1 u))
    dsimp only
    rw [e1, e2]
    exact Step.finish (P := addG P g) (virt st ph) hne hk hj ov c r s' hd hr0 hr hov hc hal hs
  | kend r s' hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((finish_top_views hs).2.2.2.1 u))
    dsimp only
    rw [e1, e2]
    exact Step.kend (P := addG P g) (virt st ph) r s' hs
  | kkill p s' hp hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((kill_views hs).2.1 u))
    dsimp only
    rw [e1, e2]
    exact Step.kkill (P := addG P g) (virt st ph) p s' hp hs
  | kclear t s' hs =>
    obtain ⟨_, hrl, _⟩ := clear_release_views hs
    obtain ⟨e, e0⟩ := virt_clear_pend (g := g) (ph := ph) st.pend t.val hrl
    have hstep := Step.kclear (P := addG P g) (virt st (phKeep s' ph)) t s' hs
    unfold virt at hstep ⊢
    dsimp only at hstep ⊢
    rw [e]
    exact hstep

/-- The same for the transitions while a stub waits. -/
theorem WStep.to_virt {cfg : logic.Config NT NR NP} {P : Params} (g : Nat → Nat)
    {st st' : St NT NR NL} {ph : Nat → Nat} (hok : ∀ u, ph u ≠ 0 → rel st.s u = 1)
    (h : WStep cfg P st st') :
    WStep cfg (addG P g) (virt st (phKeep st'.s ph)) (virt st' (phNext g st.s st'.s ph)) := by
  cases h with
  | jarrive t ht hsp =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.jarrive (P := addG P g) (virt st ph) t ht hsp
  | earrive q hq hsp =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.earrive (P := addG P g) (virt st ph) q hq hsp
  | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs =>
    obtain ⟨_, hrl, _⟩ := make_pending_views hs
    have e1 : phKeep s' ph = ph := by
      funext u
      by_cases h0 : ph u = 0
      · simp [phKeep, h0]
      · have h1 : rel s' u = 1 := by
          rw [hrl]
          by_cases hu : u = t.val
          · simp [hu]
          · simp only [hu, ite_false]; exact hok u h0
        simp [phKeep, h1]
    dsimp only
    rw [e1]
    have e := virt_erel_pend (g := g) st.pend t.val d hok hrl
    have hstep := WStep.erel (P := addG P g) (virt st ph) q t
      (d + (if rel st.s t.val = 1 then 0 else g t.val)) c s' hq hk hw hrel hj (by omega)
      (by show _ ≤ P.C t.val + g t.val
          split <;> omega) hc hs
    unfold virt at hstep ⊢
    dsimp only at hstep ⊢
    rw [e]
    exact hstep
  | eplain q c hq hk hw hc hdl =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.eplain (P := addG P g) (virt st ph) q c hq hk hw hc (eplain_virt hdl)
  | edefer q t c s' hq hk hw hrel hc hr0 hs =>
    obtain ⟨_, hrl, _⟩ := defer_views hs
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => by
      rw [hrl]
      by_cases hu : u = t.val
      · simp only [hu, ite_true]; omega
      · simp only [hu, ite_false])
    dsimp only
    rw [e1, e2]
    exact WStep.edefer (P := addG P g) (virt st ph) q t c s' hq hk hw hrel hc hr0 hs
  | ktick hk hj =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.ktick (P := addG P g) (virt st ph) hk hj
  | unlock hne hk r c s' hrun hru hc hal hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((unlock_views hs).1.1 u))
    dsimp only
    rw [e1, e2]
    exact WStep.unlock (P := addG P g) (virt st ph) hne hk r c s' hrun hru hc hal hs
  | svc hne hk c hd hrun hre hal =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.svc (P := addG P g) (virt st ph) hne hk c hd hrun hre hal
  | bevent hne hk c hd hrun hrb hc =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.bevent (P := addG P g) (virt st ph) hne hk c hd hrun hrb hc
  | idle hne hk hj hd =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.idle (P := addG P g) (virt st ph) hne hk hj hd
  | exec hne hk hj hd hr hal =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := st.s) (fun _ => Iff.rfl)
    dsimp only
    rw [e1, e2]
    exact WStep.exec (P := addG P g) (virt st ph) hne hk hj hd hr hal
  | finish hne hk hj ov c r s' hd hr0 hr hov hc hal hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((finish_top_views hs).2.2.2.1 u))
    dsimp only
    rw [e1, e2]
    exact WStep.finish (P := addG P g) (virt st ph) hne hk hj ov c r s' hd hr0 hr hov hc hal hs
  | kend r s' hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((finish_top_views hs).2.2.2.1 u))
    dsimp only
    rw [e1, e2]
    exact WStep.kend (P := addG P g) (virt st ph) r s' hs
  | kkill p s' hp hs =>
    obtain ⟨e1, e2⟩ := ph_same (g := g) hok (s' := s') (fun u => same_iff ((kill_views hs).2.1 u))
    dsimp only
    rw [e1, e2]
    exact WStep.kkill (P := addG P g) (virt st ph) p s' hp hs
  | kclear t s' hs =>
    obtain ⟨_, hrl, _⟩ := clear_release_views hs
    obtain ⟨e, e0⟩ := virt_clear_pend (g := g) (ph := ph) st.pend t.val hrl
    have hstep := WStep.kclear (P := addG P g) (virt st (phKeep s' ph)) t s' hs
    unfold virt at hstep ⊢
    dsimp only at hstep ⊢
    rw [e]
    exact hstep

/-! ## The invariants on the virtual state -/

/-- The structure invariant of the virtual state. -/
theorem Wf.to_virt {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) (g : Nat → Nat) {ph : Nat → Nat} (hok : ∀ u, ph u ≠ 0 → rel st.s u = 1) :
    Wf cfg (addG P g) (virt st ph) :=
  { depth_le := w.depth_le, stk_lt := w.stk_lt, sorted := w.sorted, on_stack := w.on_stack,
    run_iff := w.run_iff,
    pend_iff := fun k hk => by
      show 0 < st.pend k + ph k ↔ rel st.s k = 1
      constructor
      · intro h
        by_cases h0 : ph k = 0
        · exact (w.pend_iff k hk).mp (by omega)
        · exact hok k h0
      · intro h
        have := (w.pend_iff k hk).mpr h
        omega,
    ceil_is := w.ceil_is, ldep_lt := w.ldep_lt, ldep_mono := w.ldep_mono, srp := w.srp,
    allow_le := w.allow_le, jwait_inv := w.jwait_inv, ewait_inv := w.ewait_inv, rb_le := w.rb_le,
    kp_lt := w.kp_lt }

/-- The potential when the owed work moves between accounts and the
blocking allowance pays the difference. -/
theorem Phi.shift {T cost : Nat → Nat} {R : Nat} {A : Finset Nat} {s0 β β' now : Nat}
    {last : Nat → Option Nat} {wk wk' : Nat → Nat} (da db : Nat → Nat)
    (hk : ∀ k ∈ A, wk' k + da k ≤ wk k + db k)
    (hs : β' + ∑ k ∈ A, db k ≤ β + ∑ k ∈ A, da k) :
    Phi T cost R A s0 β' now last wk' ≤ Phi T cost R A s0 β now last wk := by
  have h : ∑ k ∈ A, (term T cost R s0 now last wk' k + da k)
      ≤ ∑ k ∈ A, (term T cost R s0 now last wk k + db k) := by
    apply Finset.sum_le_sum
    intro k hkA
    have := hk k hkA
    unfold term
    omega
  rw [Finset.sum_add_distrib, Finset.sum_add_distrib] at h
  unfold Phi
  omega

/-- The window invariant when pending execution is lowered and stays
positive where it was. -/
theorem LWin.lower {cfg : logic.Config NT NR NP} {P : Params} {R i β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {p2 : Nat → Nat} (hle : ∀ u, p2 u ≤ st.pend u)
    (h : LWin cfg P R i dead β st) : LWin cfg P R i dead β { st with pend := p2 } := by
  rcases h with hq | ⟨s0, hs0, hphi, hthird, hblk⟩
  · exact Or.inl ⟨fun k hk => by
      have := hq.1 k hk
      have := hle k
      show p2 k + st.run k = 0
      omega, hq.2⟩
  · refine Or.inr ⟨s0, hs0, Nat.le_trans (Phi.mono ?_ (fun _ _ => rfl)) hphi, ?_, hblk⟩
    · intro k _
      unfold wkOf
      split
      · split
        · have := hle k
          show p2 k + st.run k + cred P st k + ksOf st k
              + (if st.jwait k then P.C k + Ojob P k else 0)
            ≤ st.pend k + st.run k + cred P st k + ksOf st k
              + (if st.jwait k then P.C k + Ojob P k else 0)
          omega
        · exact Nat.le_refl _
      · exact Nat.le_refl _
    · intro hp
      have := hle i
      exact hthird (by
        have : 0 < p2 i + st.run i := hp
        omega)

theorem LInv.lower {cfg : logic.Config NT NR NP} {P : Params} {R i : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {p2 : Nat → Nat} (hle : ∀ u, p2 u ≤ st.pend u)
    (h : LInv cfg P R i dead st) : LInv cfg P R i dead { st with pend := p2 } := by
  rcases h with hq | ⟨s0, β, a, b, c, d⟩
  · exact (LWin.lower (β := 0) hle (Or.inl hq)).inv
  · exact (LWin.lower hle (Or.inr ⟨s0, a, b, c, d⟩)).inv

theorem Quiet.lower {cfg : logic.Config NT NR NP} {i : Nat} {st : St NT NR NL} {p2 : Nat → Nat}
    (hle : ∀ u, p2 u ≤ st.pend u) (hq : Quiet cfg i st) : Quiet cfg i { st with pend := p2 } :=
  ⟨fun k hk => by
    have := hq.1 k hk
    have := hle k
    show p2 k + st.run k = 0
    omega, hq.2⟩

/-! ## A deferred entry -/

/-- The state after a deferred entry of Task `u`'s dispatch vector, in the
virtual state: `c` units of the Release's allowance become a Kernel
section on the account of event source `q0`. -/
def deferSt (st : St NT NR NL) (u c q0 : Nat) : St NT NR NL :=
  { st with pend := Function.update st.pend u (st.pend u - c), ks := c, kp := NT.val + q0 }

theorem ksOf_defer (st : St NT NR NL) (u c q0 x : Nat) :
    ksOf (deferSt st u c q0) x = if x = NT.val + q0 then c else 0 := by
  unfold ksOf deferSt
  dsimp only
  split <;> split <;> first | rfl | omega

theorem ksLow_defer {cfg : logic.Config NT NR NP} {i : Nat} (st : St NT NR NL) (u c q0 : Nat) :
    ksLow cfg i (deferSt st u c q0) = 0 := by
  unfold ksLow lowJob deferSt
  dsimp only
  split
  · rename_i h; omega
  · rfl

/-- A deferred entry of a Task of the level: the time is taken from that
Task's own account, and the window invariant holds with the same blocking
allowance. -/
theorem LWin.defer_lvl {cfg : logic.Config NT NR NP} {P : Params} {R i β : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} {u c q0 : Nat}
    (hu : u < NT.val) (hlv : prio cfg i ≤ prio cfg u) (hk : st.ks = 0) (hc : c < st.pend u)
    (hq0 : q0 < P.NQ)
    (h : LWin cfg P R i dead β st) : LWin cfg P R i dead β (deferSt st u c q0) := by
  rcases h with hq | ⟨s0, hs0, hphi, hthird, hblk⟩
  · have := hq.1 u (mem_lvl.mpr ⟨hu, hlv⟩)
    omega
  · have hks : ∀ x, ksOf st x = 0 := fun x => by simp [ksOf, hk]
    refine Or.inr ⟨s0, hs0, Nat.le_trans (Phi.shift (fun k => if k = u then c else 0)
      (fun k => if k = NT.val + q0 then c else 0) ?_ ?_) hphi, ?_, ?_⟩
    · intro k _
      unfold wkOf
      by_cases hkt : k < NT.val
      · have hne : k ≠ NT.val + q0 := by omega
        simp only [hkt, ite_true, hne, ite_false, Nat.add_zero]
        by_cases hl : prio cfg i ≤ prio cfg k
        · simp only [hl, ite_true]
          unfold wkJ
          rw [hks, ksOf_defer, if_neg hne]
          show Function.update st.pend u (st.pend u - c) k + st.run k + cred P st k + 0
              + (if st.jwait k then P.C k + Ojob P k else 0) + (if k = u then c else 0)
            ≤ st.pend k + st.run k + cred P st k + 0
              + (if st.jwait k then P.C k + Ojob P k else 0)
          by_cases hku : k = u
          · subst hku
            simp only [Function.update_self, ite_true]
            omega
          · simp only [Function.update_of_ne hku, hku, ite_false]
            omega
        · have hku : k ≠ u := by
            intro e; rw [e] at hl; exact hl hlv
          simp only [hl, ite_false, hku]
          exact Nat.le_refl _
      · have hku : k ≠ u := by omega
        simp only [hkt, ite_false, hku, Nat.add_zero]
        show (if dead (k - NT.val) then 0 else wkS P (deferSt st u c q0) k)
          ≤ (if dead (k - NT.val) then 0 else wkS P st k) + (if k = NT.val + q0 then c else 0)
        cases hd : dead (k - NT.val) with
        | true => simp
        | false =>
          simp only [Bool.false_eq_true, ite_false]
          unfold wkS
          rw [hks, ksOf_defer]
          show (if k = NT.val + q0 then c else 0)
              + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
            ≤ 0 + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
              + (if k = NT.val + q0 then c else 0)
          omega
    · rw [Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) u,
        Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) (NT.val + q0)]
      simp only [Finset.mem_range]
      rw [if_pos (by omega), if_pos (by omega)]
    · intro hp
      apply hthird
      have hle : (deferSt st u c q0).pend i ≤ st.pend i := by
        show Function.update st.pend u (st.pend u - c) i ≤ st.pend i
        by_cases hiu : i = u
        · subst hiu; simp only [Function.update_self]; omega
        · simp only [Function.update_of_ne hiu]; exact Nat.le_refl _
      have : 0 < (deferSt st u c q0).pend i + st.run i := hp
      omega
    · unfold Blk at hblk ⊢
      rw [ksLow_zero hk] at hblk
      rw [ksLow_defer]
      exact hblk

/-- A deferred entry of a Task below the level, while a stub of a Task
below the level waits: the time is taken from the blocking allowance. -/
theorem LWin.defer_low {cfg : logic.Config NT NR NP} {P : Params} {R i B β β' : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} {u c q0 : Nat} (hβ : β = B + P.Kt)
    (hi : i < NT.val) (hR : 0 < R) (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (w : Wf cfg P st) (htk : Tk cfg (prio cfg i) st.s)
    (hlow : prio cfg u < prio cfg i) (hk : st.ks = 0)
    (hq0 : q0 < P.NQ) (hcb : β' + c ≤ β)
    (h : LWin cfg P R i dead β st) : LWin cfg P R i dead β' (deferSt st u c q0) := by
  have hks : ∀ x, ksOf st x = 0 := fun x => by simp [ksOf, hk]
  have hwin : ∃ s0, s0 ≤ st.now ∧
      Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
        (lastOf st) (wkOf cfg P i dead st) ≤ R ∧
      (0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ s0 ≤ a + P.J i) := by
    rcases h with hq | ⟨s0, hs0, hphi, hthird, _⟩
    · obtain ⟨hphi, _⟩ := anchor (dead := dead) w hR hT hB hFix hq hk
      refine ⟨st.now, Nat.le_refl _, by rw [hβ]; exact hphi, ?_⟩
      intro hp
      exfalso
      have := hq.1 i (mem_lvl.mpr ⟨hi, Nat.le_refl _⟩)
      omega
    · exact ⟨s0, hs0, hphi, hthird⟩
  obtain ⟨s0, hs0, hphi, hthird⟩ := hwin
  have hiu : i ≠ u := by intro e; rw [e] at hlow; omega
  refine Or.inr ⟨s0, hs0, Nat.le_trans (Phi.shift (fun _ => 0)
    (fun k => if k = NT.val + q0 then c else 0) ?_ ?_) hphi, ?_, ?_⟩
  · intro k _
    unfold wkOf
    by_cases hkt : k < NT.val
    · have hne : k ≠ NT.val + q0 := by omega
      simp only [hkt, ite_true, hne, ite_false, Nat.add_zero]
      by_cases hl : prio cfg i ≤ prio cfg k
      · have hku : k ≠ u := by
          intro e; rw [e] at hl; omega
        simp only [hl, ite_true]
        unfold wkJ
        rw [hks, ksOf_defer, if_neg hne]
        show Function.update st.pend u (st.pend u - c) k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0)
          ≤ st.pend k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0)
        simp only [Function.update_of_ne hku]
        exact Nat.le_refl _
      · simp only [hl, ite_false]
        exact Nat.le_refl _
    · simp only [hkt, ite_false, Nat.add_zero]
      show (if dead (k - NT.val) then 0 else wkS P (deferSt st u c q0) k)
        ≤ (if dead (k - NT.val) then 0 else wkS P st k) + (if k = NT.val + q0 then c else 0)
      cases hd : dead (k - NT.val) with
      | true => simp
      | false =>
        simp only [Bool.false_eq_true, ite_false]
        unfold wkS
        rw [hks, ksOf_defer]
        show (if k = NT.val + q0 then c else 0)
            + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
          ≤ 0 + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
            + (if k = NT.val + q0 then c else 0)
        omega
  · rw [Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) (NT.val + q0)]
    simp only [Finset.mem_range, Finset.sum_const_zero]
    rw [if_pos (by omega)]
    omega
  · intro hp
    apply hthird
    have : (deferSt st u c q0).pend i = st.pend i := by
      show Function.update st.pend u (st.pend u - c) i = st.pend i
      simp only [Function.update_of_ne hiu]
    have hp' : 0 < (deferSt st u c q0).pend i + st.run i := hp
    omega
  · unfold Blk
    rw [ksLow_defer]
    refine ⟨Nat.zero_le _, ?_⟩
    intro p hp
    exfalso
    obtain ⟨hl, hc, _⟩ := hp
    have := w.ceil_is.1 p hl
    have := htk.1
    have hc' : prio cfg i ≤ ceil cfg (lres st.s p) := hc
    omega

/-! ## The run -/

theorem rel_lt {s : logic.sched.Sched NT NR NL} {u : Nat} (h : rel s u = 1) : u < NT.val := by
  by_contra hn
  have hl : s.release.val.length = NT.val := by have := s.release.property; scalar_tac
  unfold rel at h
  have : s.release.val[u]! = default := by
    simp [getElem!_def, List.getElem?_eq_none (by omega : s.release.val.length ≤ u)]
  rw [this] at h
  simp at h

/-- A state of the run: a state of `Sched/Late.lean`'s run (the state and
the Task of a dispatch stub taken and not yet run), the allowance each
pending Release still has for one deferred entry (`ph`, a ghost), and the
Tasks whose dispatch vector has been deferred since the stub was taken
(`ds`). -/
structure DSt (NT NR NL : Usize) where
  st : St NT NR NL
  late : Option Nat
  ph : Nat → Nat
  ds : Finset Nat

/-- One transition of the run. Those of `LtStep` (`Sched/Late.lean`), with
the stub's Task one of the configuration's, and:

- `defer`: while a stub of Task `t` waits and no Kernel section is in
  progress, the dispatch vector of a Task `u` of a higher Priority that has
  a pending Release, not deferred since the stub was taken, is taken and
  deferred. The entry takes `c` units of Kernel time, at most one dispatch
  (`Kd`), on the account of event source `q0`; the scheduler state does
  not change.

`g u` is what the Budget of Task `u` in the analysis holds for that entry;
`ph` is bookkeeping and no transition's condition reads it. -/
inductive DStep (cfg : logic.Config NT NR NP) (P : Params) (g : Nat → Nat) (q0 : Nat) :
    DSt NT NR NL → DSt NT NR NL → Prop
  | base (st st' : St NT NR NL) (ph : Nat → Nat) (ds : Finset Nat) (h : Step cfg P st st') :
      DStep cfg P g q0 ⟨st, none, ph, ds⟩ ⟨st', none, phNext g st.s st'.s ph, ds⟩
  | take (st : St NT NR NL) (t : Nat) (ph : Nat → Nat) (ds : Finset Nat) (ht : t < NT.val)
      (hk : st.ks = 0) (htk : Tk cfg (prio cfg t) st.s)
      (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t) :
      DStep cfg P g q0 ⟨st, none, ph, ds⟩ ⟨st, some t, ph, ∅⟩
  | ev (st st' : St NT NR NL) (t : Nat) (ph : Nat → Nat) (ds : Finset Nat)
      (h : WStep cfg P st st') :
      DStep cfg P g q0 ⟨st, some t, ph, ds⟩ ⟨st', some t, phNext g st.s st'.s ph, ds⟩
  | defer (st : St NT NR NL) (t u c : Nat) (ph : Nat → Nat) (ds : Finset Nat)
      (hk : st.ks = 0) (hu : u < NT.val) (hpr : prio cfg t < prio cfg u)
      (hrel : rel st.s u = 1) (hnd : u ∉ ds) (hc : c ≤ P.Kd) :
      DStep cfg P g q0 ⟨st, some t, ph, ds⟩
        ⟨{ st with ks := c, kp := NT.val + q0 }, some t, Function.update ph u (ph u - c),
          insert u ds⟩
  | drop (st : St NT NR NL) (t : Nat) (ph : Nat → Nat) (ds : Finset Nat) :
      DStep cfg P g q0 ⟨st, some t, ph, ds⟩ ⟨st, none, ph, ds⟩
  | ldisp (st : St NT NR NL) (t : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (ph : Nat → Nat) (ds : Finset Nat)
      (hk : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
      (hs : logic.sched.Sched.start st.s cfg t = ok s') :
      DStep cfg P g q0 ⟨st, some t.val, ph, ds⟩ ⟨
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 }, none, phNext g st.s s' ph, ds⟩

/-- The states the run reaches from boot. -/
inductive DReach (cfg : logic.Config NT NR NP) (P : Params) (g : Nat → Nat) (q0 : Nat) :
    DSt NT NR NL → Prop
  | boot (s0 : logic.sched.Sched NT NR NL) (h : logic.sched.Sched.new NL cfg = ok s0) :
      DReach cfg P g q0 ⟨St.boot s0, none, fun _ => 0, ∅⟩
  | step (x x' : DSt NT NR NL) (h : DReach cfg P g q0 x) (hs : DStep cfg P g q0 x x') :
      DReach cfg P g q0 x'

/-- What holds of the run's own state in every reachable state. -/
structure DBasic (cfg : logic.Config NT NR NP) (P : Params) (g : Nat → Nat) (x : DSt NT NR NL) :
    Prop where
  wf : Wf cfg P x.st
  /-- Only a pending Release has an allowance. -/
  ok : ∀ u, x.ph u ≠ 0 → rel x.st.s u = 1
  lt : ∀ t, x.late = some t → t < NT.val
  tk : ∀ t, x.late = some t → Tk cfg (prio cfg t) x.st.s
  dsin : ∀ t, x.late = some t → ∀ u ∈ x.ds, u < NT.val ∧ prio cfg t < prio cfg u
  /-- While a stub waits, a pending Release above its Task whose vector
  has not been deferred since has its whole allowance: it was made pending
  after the stub was taken. -/
  fresh : ∀ t, x.late = some t → ∀ u, u < NT.val → prio cfg t < prio cfg u →
    rel x.st.s u = 1 → u ∉ x.ds → x.ph u = g u

theorem Wf.defer {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL} (w : Wf cfg P st)
    {c q0 : Nat} (hq0 : q0 < P.NQ) : Wf cfg P { st with ks := c, kp := NT.val + q0 } :=
  { depth_le := w.depth_le, stk_lt := w.stk_lt, sorted := w.sorted, on_stack := w.on_stack,
    run_iff := w.run_iff, pend_iff := w.pend_iff, ceil_is := w.ceil_is, ldep_lt := w.ldep_lt,
    ldep_mono := w.ldep_mono, srp := w.srp, allow_le := w.allow_le, jwait_inv := w.jwait_inv,
    ewait_inv := w.ewait_inv, rb_le := w.rb_le,
    kp_lt := fun _ => by show NT.val + q0 < NT.val + P.NQ; omega }

theorem dreach_basic {cfg : logic.Config NT NR NP} {P : Params} {g : Nat → Nat} {q0 : Nat}
    (hq0 : q0 < P.NQ) {x : DSt NT NR NL} (hreach : DReach cfg P g q0 x) : DBasic cfg P g x := by
  induction hreach with
  | boot s0 h =>
    exact ⟨Wf.boot h, (fun u hu => absurd rfl hu), (fun t ht => by cases ht), (fun t ht => by cases ht),
      (fun t ht => by cases ht), (fun t ht => by cases ht)⟩
  | step x x' _ hs ih =>
    cases hs with
    | base st st' ph ds h =>
      exact ⟨ih.wf.step h, phNext_ok, (fun t ht => by cases ht), (fun t ht => by cases ht),
        (fun t ht => by cases ht), (fun t ht => by cases ht)⟩
    | take st t ph ds ht hk htk hmax =>
      refine ⟨ih.wf, ih.ok, (fun t' ht' => by cases ht'; exact ht),
        (fun t' ht' => by cases ht'; exact htk), (fun t' ht' u hu => by simp at hu), ?_⟩
      intro t' ht' u hu hpr hr1 _
      cases ht'
      exfalso
      have h0 := level_empty ih.wf (i := u) (htk.mono (Nat.le_of_lt hpr))
        (fun k hk => Nat.lt_of_le_of_lt (hmax k hk) hpr) u (mem_lvl.mpr ⟨hu, Nat.le_refl _⟩)
      have := (ih.wf.pend_iff u hu).mpr hr1
      omega
    | ev st st' t ph ds h =>
      refine ⟨ih.wf.step h.step, phNext_ok, (fun t' ht' => by cases ht'; exact ih.lt t rfl),
        (fun t' ht' => by cases ht'; exact h.tk ih.wf (ih.tk t rfl)),
        (fun t' ht' => by cases ht'; exact ih.dsin t rfl), ?_⟩
      intro t' ht' u hu hpr hr1 hnd
      cases ht'
      show phNext g st.s st'.s ph u = g u
      unfold phNext
      simp only [hr1, ite_true]
      split
      · rename_i h1; exact ih.fresh t rfl u hu hpr h1 hnd
      · rfl
    | defer st t u c ph ds hk hu hpr hrel hnd hc =>
      refine ⟨ih.wf.defer hq0, ?_, (fun t' ht' => by cases ht'; exact ih.lt t rfl),
        (fun t' ht' => by cases ht'; exact ih.tk t rfl), ?_, ?_⟩
      · intro v hv
        by_cases hvu : v = u
        · rw [hvu]; exact hrel
        · have hv' : Function.update ph u (ph u - c) v ≠ 0 := hv
          rw [Function.update_of_ne hvu] at hv'
          exact ih.ok v hv'
      · intro t' ht' v hv
        cases ht'
        rcases Finset.mem_insert.mp hv with e | hv'
        · rw [e]; exact ⟨hu, hpr⟩
        · exact ih.dsin t rfl v hv'
      · intro t' ht' v hv hpv hr1 hnv
        cases ht'
        have hvu : v ≠ u := fun e => hnv (Finset.mem_insert.mpr (Or.inl e))
        have hnv' : v ∉ ds := fun e => hnv (Finset.mem_insert.mpr (Or.inr e))
        show Function.update ph u (ph u - c) v = g v
        rw [Function.update_of_ne hvu]
        exact ih.fresh t rfl v hv hpv hr1 hnv'
    | drop st t ph ds =>
      exact ⟨ih.wf, ih.ok, (fun t ht => by cases ht), (fun t ht => by cases ht),
        (fun t ht => by cases ht), (fun t ht => by cases ht)⟩
    | ldisp st t c s' ph ds hk he hc hs =>
      exact ⟨Wf.ldisp ih.wf t c hk he hs, phNext_ok, (fun t ht => by cases ht),
        (fun t ht => by cases ht), (fun t ht => by cases ht), (fun t ht => by cases ht)⟩

/-- A Release with an allowance has pending execution. -/
theorem DBasic.pos {cfg : logic.Config NT NR NP} {P : Params} {g : Nat → Nat} {x : DSt NT NR NL}
    (b : DBasic cfg P g x) {ph' : Nat → Nat} (hok : ∀ u, ph' u ≠ 0 → rel x.st.s u = 1) :
    ∀ u, ph' u ≠ 0 → 0 < x.st.pend u :=
  fun u h => (b.wf.pend_iff u (rel_lt (hok u h))).mpr (hok u h)

/-- The Tasks of `ds` below Task `i`'s Priority. -/
def mlow (cfg : logic.Config NT NR NP) (i : Nat) (ds : Finset Nat) : Nat :=
  (ds.filter (fun k => prio cfg k < prio cfg i)).card

/-- The deferred Tasks below the level are among the Tasks below it
other than the stub's. -/
theorem mlow_bound {cfg : logic.Config NT NR NP} {i t Dl : Nat} {ds : Finset Nat}
    (ht : t < NT.val) (hlow : prio cfg t < prio cfg i)
    (hds : ∀ u ∈ ds, u < NT.val ∧ prio cfg t < prio cfg u)
    (hDl : ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card ≤ Dl + 1) :
    mlow cfg i ds ≤ Dl := by
  have hsub : ds.filter (fun k => prio cfg k < prio cfg i)
      ⊆ ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).erase t := by
    intro k hk
    obtain ⟨hk1, hk2⟩ := Finset.mem_filter.mp hk
    obtain ⟨hkn, hkp⟩ := hds k hk1
    refine Finset.mem_erase.mpr ⟨fun e => by rw [e] at hkp; omega, ?_⟩
    exact Finset.mem_filter.mpr ⟨Finset.mem_range.mpr hkn, hk2⟩
  have hmem : t ∈ (Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i) :=
    Finset.mem_filter.mpr ⟨Finset.mem_range.mpr ht, hlow⟩
  have h1 := Finset.card_le_card hsub
  rw [Finset.card_erase_of_mem hmem] at h1
  unfold mlow
  omega

theorem mlow_insert {cfg : logic.Config NT NR NP} {i u : Nat} {ds : Finset Nat} (hnd : u ∉ ds) :
    mlow cfg i (insert u ds) = mlow cfg i ds + (if prio cfg u < prio cfg i then 1 else 0) := by
  unfold mlow
  rw [Finset.filter_insert]
  split
  · rw [Finset.card_insert_of_notMem (fun h => hnd (Finset.mem_filter.mp h).1)]
  · rfl

theorem virt_defer_eq (st : St NT NR NL) (ph : Nat → Nat) {u c : Nat} (q0 : Nat) (hc : c ≤ ph u) :
    virt { st with ks := c, kp := NT.val + q0 } (Function.update ph u (ph u - c))
      = deferSt (virt st ph) u c q0 := by
  have e : (fun v => st.pend v + Function.update ph u (ph u - c) v)
      = Function.update (fun v => st.pend v + ph v) u (st.pend u + ph u - c) := by
    funext v
    by_cases hv : v = u
    · subst hv; simp only [Function.update_self]; omega
    · simp only [Function.update_of_ne hv]
  unfold virt deferSt
  dsimp only
  rw [e]

/-! ## The window invariant in every reachable state -/

/-- The virtual states of the run: a reachable state with any allowances
that only pending Releases have. -/
def VRch (cfg : logic.Config NT NR NP) (P : Params) (g : Nat → Nat) (q0 : Nat)
    (v : St NT NR NL) : Prop :=
  ∃ x ph', DReach cfg P g q0 x ∧ (∀ u, ph' u ≠ 0 → rel x.st.s u = 1) ∧ v = virt x.st ph'

theorem phKeep_ok {s s' : logic.sched.Sched NT NR NL} {ph : Nat → Nat}
    (hok : ∀ u, ph u ≠ 0 → rel s u = 1) : ∀ u, phKeep s' ph u ≠ 0 → rel s u = 1 := by
  intro u h
  apply hok
  intro h0
  have := phKeep_le s' ph u
  omega

/-- The window invariant of Task `i`'s level in every reachable state, on
the virtual state; and, while a stub of a Task below the level waits, with
the blocking allowance whole but for one dispatch for each deferred entry
of a Task below the level. -/
theorem dreach_inv {cfg : logic.Config NT NR NP} {P : Params} {g : Nat → Nat} {q0 : Nat}
    {i R B Dl : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + Dl * P.Kd + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg (addG P g) i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hDl : ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card ≤ Dl + 1)
    (hg : ∀ t u, t < NT.val → u < NT.val → prio cfg t < prio cfg u → P.Kd ≤ g u)
    (hq0 : q0 < P.NQ) (hd0 : dead q0 = false)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ x : DSt NT NR NL, DReach cfg P g q0 x → ∀ a, x.st.jl t = some a →
        (0 < x.st.pend t + x.st.run t ∨ x.st.jwait t = true) → x.st.now < a + P.D t)
    {x : DSt NT NR NL} (hreach : DReach cfg P g q0 x) :
    LInv cfg (addG P g) R i dead (virt x.st x.ph) ∧ ND dead x.st ∧
    (∀ t, x.late = some t → prio cfg t < prio cfg i →
      LWin cfg (addG P g) R i dead (B + (Dl - mlow cfg i x.ds) * P.Kd + P.Kt) (virt x.st x.ph) ∧
      (0 < x.st.ks → x.st.kp < NT.val → Quiet cfg i (virt x.st x.ph))) := by
  have hT' : ∀ x, x < NT.val + (addG P g).NQ → 0 < perOf cfg (addG P g) x := hT
  have hFix' : B + Dl * P.Kd + (addG P g).Kt + ∑ x ∈ Finset.range (NT.val + (addG P g).NQ),
      costOf cfg (addG P g) i dead x
        * ceilDiv (R + jitOf cfg (addG P g) x) (perOf cfg (addG P g) x) ≤ R := hFix
  have hFixm : ∀ m, B + (Dl - m) * P.Kd + (addG P g).Kt
      + ∑ x ∈ Finset.range (NT.val + (addG P g).NQ),
        costOf cfg (addG P g) i dead x
          * ceilDiv (R + jitOf cfg (addG P g) x) (perOf cfg (addG P g) x) ≤ R := by
    intro m
    have := Nat.mul_le_mul_right P.Kd (Nat.sub_le Dl m)
    omega
  have hB' : ∀ m k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r →
      (addG P g).L k r ≤ B + m * P.Kd := by
    intro m k r h1 h2 h3
    have : P.L k r ≤ B := hB k r h1 h2 h3
    show P.L k r ≤ _
    omega
  have hdeadV : ∀ q, dead q = true → (addG P g).relOf q = none ∧ ∃ t, (addG P g).dlOf q = some t ∧
      ∀ st : St NT NR NL, VRch cfg P g q0 st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + (addG P g).D t := by
    intro q hq
    obtain ⟨h1, t, h2, h3⟩ := hdead q hq
    refine ⟨h1, t, h2, ?_⟩
    rintro st ⟨x, ph', hr, hok', rfl⟩ a ha hun
    refine h3 x hr a ha (hun.imp (fun hp => ?_) id)
    have hp' : 0 < x.st.pend t + ph' t + x.st.run t := hp
    by_cases h0 : ph' t = 0
    · omega
    · have := (dreach_basic hq0 hr).pos hok' t h0
      omega
  have hdeadR : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, (∃ x, DReach cfg P g q0 x ∧ x.st = st) → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t := by
    intro q hq
    obtain ⟨h1, t, h2, h3⟩ := hdead q hq
    refine ⟨h1, t, h2, ?_⟩
    rintro st ⟨x, hr, rfl⟩ a ha hun
    exact h3 x hr a ha hun
  induction hreach with
  | boot s0 h =>
    exact ⟨Or.inl ⟨fun _ _ => rfl, Or.inl rfl⟩, (fun hx => absurd hx (Nat.lt_irrefl 0)),
      (fun t ht => by cases ht)⟩
  | step x x' hr hs ih =>
    obtain ⟨hl, hnd, hf⟩ := ih
    have b := dreach_basic hq0 hr
    cases hs with
    | base st st' ph ds h =>
      have hokK := phKeep_ok (s' := st'.s) b.ok
      have wv := b.wf.to_virt g hokK
      have hlK : LInv cfg (addG P g) R i dead (virt st (phKeep st'.s ph)) :=
        LInv.lower (st := virt st ph) (p2 := fun u => st.pend u + phKeep st'.s ph u)
          (fun u => Nat.add_le_add_left (phKeep_le _ _ u) _) hl
      refine ⟨level_step (B := B + Dl * P.Kd) hNT hprio hi hR hT' (hB' Dl) hFix' hdeadV
          ⟨_, _, hr, hokK, rfl⟩ wv hnd (h.to_virt g b.ok) hlK,
        ND.step hdeadR ⟨_, hr, rfl⟩ b.wf hnd h, (fun t ht => by cases ht)⟩
    | take st t ph ds ht hk htk hmax =>
      refine ⟨hl, hnd, ?_⟩
      intro t' ht' hlow
      cases ht'
      refine ⟨Or.inl ⟨?_, Or.inl hk⟩, ?_⟩
      · intro k hkl
        have h0 : st.pend k + st.run k = 0 := level_empty b.wf (htk.mono (Nat.le_of_lt hlow))
          (fun k hk => Nat.lt_of_le_of_lt (hmax k hk) hlow) k hkl
        have hp0 : ph k = 0 := by
          by_contra hne
          have hp : 0 < st.pend k := b.pos b.ok k hne
          omega
        show st.pend k + ph k + st.run k = 0
        omega
      · intro h0
        have : 0 < st.ks := h0
        omega
    | ev st st' t ph ds h =>
      have hokK := phKeep_ok (s' := st'.s) b.ok
      have wv := b.wf.to_virt g hokK
      have hle : ∀ u, st.pend u + phKeep st'.s ph u ≤ (virt st ph).pend u :=
        fun u => Nat.add_le_add_left (phKeep_le _ _ u) _
      have hlK : LInv cfg (addG P g) R i dead (virt st (phKeep st'.s ph)) :=
        LInv.lower (st := virt st ph) (p2 := fun u => st.pend u + phKeep st'.s ph u) hle hl
      have hv := h.to_virt g b.ok
      refine ⟨level_step (B := B + Dl * P.Kd) hNT hprio hi hR hT' (hB' Dl) hFix' hdeadV
          ⟨_, _, hr, hokK, rfl⟩ wv hnd hv.step hlK,
        ND.step hdeadR ⟨_, hr, rfl⟩ b.wf hnd h.step, ?_⟩
      intro t' ht' hlow
      cases ht'
      obtain ⟨hw, hsrc⟩ := hf t rfl hlow
      have hwK : LWin cfg (addG P g) R i dead (B + (Dl - mlow cfg i ds) * P.Kd + P.Kt)
          (virt st (phKeep st'.s ph)) :=
        LWin.lower (st := virt st ph) (p2 := fun u => st.pend u + phKeep st'.s ph u) hle hw
      have hsrcK : 0 < st.ks → st.kp < NT.val → Quiet cfg i (virt st (phKeep st'.s ph)) :=
        fun a c => Quiet.lower (st := virt st ph)
          (p2 := fun u => st.pend u + phKeep st'.s ph u) hle (hsrc a c)
      have htk : Tk cfg (prio cfg i) (virt st (phKeep st'.s ph)).s :=
        (b.tk t rfl).mono (Nat.le_of_lt hlow)
      exact ⟨full_step (B := B + (Dl - mlow cfg i ds) * P.Kd) rfl hi hR hT'
          (hB' _) (hFixm _) hdeadV ⟨_, _, hr, hokK, rfl⟩ wv hnd htk hsrcK hv hwK,
        hv.src wv htk hsrcK⟩
    | defer st t u c ph ds hk hu hpr hrel hnd' hc =>
      have hfr := b.fresh t rfl u hu hpr hrel hnd'
      have hgu := hg t u (b.lt t rfl) hu hpr
      have hcp : c ≤ ph u := by
        have : ph u = g u := hfr
        omega
      have hpos : 0 < st.pend u := (b.wf.pend_iff u hu).mpr hrel
      have hcv : c < (virt st ph).pend u := by
        show c < st.pend u + ph u
        omega
      have e := virt_defer_eq st ph q0 hcp
      have wv := b.wf.to_virt g b.ok
      have hwin : ∀ t', some t = some t' → prio cfg t' < prio cfg i →
          LWin cfg (addG P g) R i dead (B + (Dl - mlow cfg i (insert u ds)) * P.Kd + P.Kt)
            (deferSt (virt st ph) u c q0) := by
        intro t' ht' hlow
        cases ht'
        obtain ⟨hw, _⟩ := hf t rfl hlow
        rw [mlow_insert hnd']
        by_cases hlv : prio cfg i ≤ prio cfg u
        · rw [if_neg (by omega), Nat.add_zero]
          exact LWin.defer_lvl hu hlv hk hcv hq0 hw
        · rw [if_pos (by omega)]
          have hb := mlow_bound (Dl := Dl) (ds := insert u ds) (b.lt t rfl) hlow (by
            intro v hv
            rcases Finset.mem_insert.mp hv with e1 | hv'
            · rw [e1]; exact ⟨hu, hpr⟩
            · exact b.dsin t rfl v hv') hDl
          rw [mlow_insert hnd', if_pos (by omega)] at hb
          have hmul : (Dl - mlow cfg i ds) * P.Kd
              = (Dl - (mlow cfg i ds + 1)) * P.Kd + P.Kd := by
            have : Dl - mlow cfg i ds = (Dl - (mlow cfg i ds + 1)) + 1 := by omega
            rw [this, Nat.add_mul, Nat.one_mul]
          exact LWin.defer_low (B := B + (Dl - mlow cfg i ds) * P.Kd) rfl hi hR hT'
            (hB' _) (hFixm _) wv ((b.tk t rfl).mono (Nat.le_of_lt hlow)) (by omega) hk hq0
            (by show B + (Dl - (mlow cfg i ds + 1)) * P.Kd + P.Kt + c
                  ≤ B + (Dl - mlow cfg i ds) * P.Kd + P.Kt
                omega) hw
      dsimp only
      rw [e]
      refine ⟨?_, ?_, ?_⟩
      · by_cases hlv : prio cfg i ≤ prio cfg u
        · have key : ∀ β, LWin cfg (addG P g) R i dead β (virt st ph) →
              LWin cfg (addG P g) R i dead β (deferSt (virt st ph) u c q0) :=
            fun β h => LWin.defer_lvl hu hlv hk hcv hq0 h
          rcases hl with hq | ⟨s0, β, a1, a2, a3, a4⟩
          · exact (key 0 (Or.inl hq)).inv
          · exact (key β (Or.inr ⟨s0, a1, a2, a3, a4⟩)).inv
        · exact (hwin t rfl (by omega)).inv
      · intro _ q hq
        have : NT.val + q0 = NT.val + q := hq
        have : q = q0 := by omega
        rw [this]; exact hd0
      · intro t' ht' hlow
        refine ⟨hwin t' ht' hlow, ?_⟩
        intro _ hkp
        exfalso
        have : NT.val + q0 < NT.val := hkp
        omega
    | drop st t ph ds => exact ⟨hl, hnd, (fun t ht => by cases ht)⟩
    | ldisp st t c s' ph ds hk he hc hs =>
      have hokK := phKeep_ok (s' := s') b.ok
      have wv := b.wf.to_virt g hokK
      have hle : ∀ u, st.pend u + phKeep s' ph u ≤ (virt st ph).pend u :=
        fun u => Nat.add_le_add_left (phKeep_le _ _ u) _
      obtain ⟨_, _, hrl, _⟩ := start_views hs
      obtain ⟨e, e0⟩ := virt_clear_pend (g := g) (ph := ph) st.pend t.val hrl
      refine ⟨?_, ?_, (fun t ht => by cases ht)⟩
      · have hL : LInv cfg (addG P g) R i dead
            { virt st (phKeep s' ph) with
              s := s',
              run := Function.update (virt st (phKeep s' ph)).run t.val
                ((virt st (phKeep s' ph)).pend t.val),
              pend := Function.update (virt st (phKeep s' ph)).pend t.val 0,
              ks := c, kp := t.val,
              rl := Function.update (virt st (phKeep s' ph)).rl t.val ((addG P g).S t.val),
              ru := Function.update (virt st (phKeep s' ph)).ru t.val ((addG P g).S t.val),
              re := Function.update (virt st (phKeep s' ph)).re t.val ((addG P g).EP t.val),
              rb := Function.update (virt st (phKeep s' ph)).rb t.val 1 } := by
          by_cases hlv : prio cfg i ≤ prio cfg t.val
          · exact level_ldisp (P := addG P g) (B := B + Dl * P.Kd) hi hR hT' (hB' Dl) hFix' wv hnd
              t c hk he hc hs hlv
              (LInv.lower (st := virt st ph) (p2 := fun u => st.pend u + phKeep s' ph u) hle hl)
          · exact level_ldisp_low (P := addG P g) wv t c hk he hc hs (by omega)
              (by show P.Kd ≤ B + (Dl - mlow cfg i ds) * P.Kd + P.Kt
                  omega)
              (LWin.lower (st := virt st ph) (p2 := fun u => st.pend u + phKeep s' ph u) hle
                (hf t.val rfl (by omega)).1)
        unfold virt at hL ⊢
        dsimp only at hL ⊢
        rw [e]
        rw [e0, Nat.add_zero] at hL
        exact hL
      · intro _ q hq
        exfalso
        have := (start_views hs).1
        dsimp only at hq
        omega

/-- **The bound of `stage4` over the run that charges a deferred dispatch
vector.** Beside the hypotheses of `stage4L`: the busy window's fixed
point holds with `g k` more for each Job of a Task `k` of the level and
with `Dl` dispatches more in the blocking allowance (`hFix`); `g u` is at
least one dispatch for a Task `u` above some Task (`hg`); the Tasks below
Task `i` number at most `Dl + 1` (`hDl`); and `q0` is an event source the
analysis counts. -/
theorem stage4D {cfg : logic.Config NT NR NP} {P : Params} {g : Nat → Nat} {q0 : Nat}
    {i R B Dl : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + Dl * P.Kd + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg (addG P g) i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hDl : ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card ≤ Dl + 1)
    (hg : ∀ t u, t < NT.val → u < NT.val → prio cfg t < prio cfg u → P.Kd ≤ g u)
    (hq0 : q0 < P.NQ) (hd0 : dead q0 = false)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ x : DSt NT NR NL, DReach cfg P g q0 x → ∀ a, x.st.jl t = some a →
        (0 < x.st.pend t + x.st.run t ∨ x.st.jwait t = true) → x.st.now < a + P.D t)
    {x : DSt NT NR NL} (hreach : DReach cfg P g q0 x) (hpos : 0 < x.st.pend i + x.st.run i) :
    ∃ a, x.st.jl i = some a ∧ x.st.now < a + P.J i + R := by
  have hl := (dreach_inv hNT hprio hi hR hT hB hFix hKd hDl hg hq0 hd0 hdead hreach).1
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  have hposv : 0 < (virt x.st x.ph).pend i + (virt x.st x.ph).run i := by
    show 0 < x.st.pend i + x.ph i + x.st.run i
    omega
  rcases hl with hq | ⟨s0, β, hs0, hphi, hthird, _⟩
  · have := hq.1 i hil; omega
  · obtain ⟨a, ha, hsa⟩ := hthird hposv
    have hwk : 0 < wkOf cfg (addG P g) i dead (virt x.st x.ph) i := by
      unfold wkOf
      simp only [hi, ite_true, Nat.le_refl]
      unfold wkJ
      omega
    have := Phi.busy_lt (Finset.mem_range.mpr (by show i < NT.val + P.NQ; omega)) hwk hphi
    have hsa' : s0 ≤ a + P.J i := hsa
    have hnow : (virt x.st x.ph).now = x.st.now := rfl
    exact ⟨a, ha, by omega⟩
end P18
