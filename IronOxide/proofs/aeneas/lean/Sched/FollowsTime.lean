import Sched.FollowsFinding
import Sched.NvicDefer
open Aeneas Aeneas.Std Result

/-! # `Follows*` holds of no invariant where the Kernel makes an overlapping Release (2026-12-11)

`Sched/FollowsFinding.lean` proves that the `lock` field of `Follows*`
cannot hold where a Job locks twice. This file proves a second reason,
which uses no `lock` and no `unlock` field: **time**. So a restriction of
the `lock` field alone would not make the structures satisfiable.

The Kernel's clock is an argument of its functions: `Kernel::observe` and
`Kernel::intake_release` take any reading, and a release slot is served
when the reading says it is due. A Release is made pending whether or not
the Task's previous Job has completed (`periodic_release`: R9.7, "the
Release waits"; `intake_release`: the acceptance looks at the last
Release's instant alone). The run of the model cannot follow that: under
the hypotheses of Property 18 a schedulable Task's Job is complete before
the Task's next arrival, and a Release is made only of an arrival.

- `Timely cfg P i`: Property 18's conclusion for Task `i` with a bound
  within the Task's period, as a statement about the run of
  `Sched/Run.lean`. `timely_of_analysis` derives it from the Analyzer's
  verdict, with the hypotheses of `property18`.
- `reach_no_overlap`: in a run with `Timely`, no state has both a pending
  Job and a Job in progress of Task `i`, and no arrival of `i` waits while
  either exists. By induction on the run; the arrival is the case that
  uses `Timely`.
- `kreach_no_overlap`: so no state the run over the Kernel's functions
  reaches has a Kernel state in which Task `i` has a Release pending and a
  Job in progress.
- `fol_no_overlap`: so from a state that run reaches, the run does not
  follow a call whose result is such a Kernel state, whatever `I` is.
- `follows_rest_time_unsat`, `follows_none_time_unsat`: **no `I` with
  `FollowsRest` (or `FollowsNone`) holds of a state the run reaches from
  whose Kernel state, with a Job of Task `t` in progress, `Kernel::intake_release`
  makes a Release of `t` pending**. `intake_made_job` reads from the code
  as extracted that the Job is still in progress after it. The same for a
  served slot (`_served`), which is how a Periodic_Task's Release is made;
  there the Kernel state after is a hypothesis.
- `follows_hw_time_unsat`: the same from the boot state with `FollowsHw`:
  the Kernel starts, takes an intake of Task `t`, dispatches it, and accepts
  a second intake of `t` (its time reading a minimum inter-arrival time
  after the first) before the Job has returned.

- The other six: `follows_time_unsat` and `follows_sel_time_unsat`
  (`Follows` and `FollowsSel` extend `FollowsRest`), `follows_hw_time_unsat`
  (`FollowsHw` extends `FollowsNone`), `follows_win_time_unsat` (the same
  `intake` field, followed by transitions that are the run's,
  `KWSteps.ksteps`), `follows_late_time_unsat` and
  `follows_defer_time_unsat` (each has the one before as a field). All
  eight are stated of a state the run of `Sched/KRun.lean` reaches; the
  states of the runs with a late dispatch or with deferred vectors charged
  (`KLReach`, `KDReach`) that are not states of that run are not covered.

The hypotheses about the Kernel are results of its own functions, stated
(as in `Sched/FollowsFinding.lean`): that the calls return, and that the
second intake leaves the Release pending, which is the Kernel's acceptance
of an event a minimum inter-arrival time after the last by its own
reading. They are not exhibited on a generated configuration.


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

/-- Property 18's conclusion for Task `i`, with a bound within the Task's
period: while a Job of `i` is pending or in progress, the instant is less
than a period after the Task's last arrival. -/
def Timely (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) : Prop :=
  ∀ st : St NT NR NL, Reach cfg P st → 0 < st.pend i + st.run i →
    ∃ a, st.jl i = some a ∧ st.now < a + P.T i

/-- **In a run with `Timely`, no arrival of the Task waits while a Job of
it is pending or in progress, and it never has both.** -/
theorem reach_no_overlap {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    (hT : Timely (NL := NL) cfg P i) {st : St NT NR NL} (h : Reach cfg P st) :
    (st.jwait i = true → st.pend i = 0 ∧ st.run i = 0) ∧ ¬ (0 < st.pend i ∧ 0 < st.run i) := by
  induction h with
  | boot s0 h0 =>
    refine ⟨fun hj => ?_, fun hp => ?_⟩
    · cases hj
    · exact absurd hp.1 (Nat.lt_irrefl 0)
  | step st st' hr hs ih =>
    obtain ⟨ihw, iho⟩ := ih
    cases hs with
    | jarrive t ht hsp =>
      refine ⟨fun hj => ?_, iho⟩
      dsimp only at hj ⊢
      by_cases e : i = t
      · subst e
        by_contra hne
        obtain ⟨a, ha, hlt⟩ := hT st hr (by omega)
        have := hsp a ha
        omega
      · rw [Function.update_of_ne e] at hj
        exact ihw hj
    | earrive q hq hsp => exact ⟨ihw, iho⟩
    | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs =>
      dsimp only
      by_cases e : i = t.val
      · subst e
        refine ⟨fun h => ?_, fun hp => ?_⟩
        · rw [Function.update_self] at h; cases h
        · have := (ihw hj).2; omega
      · rw [Function.update_of_ne e, Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | eplain q c hq hk hw hc hdl => exact ⟨ihw, iho⟩
    | edefer q t c s' hq hk hw hrel hc hr0 hs => exact ⟨ihw, iho⟩
    | ktick hk hj => exact ⟨ihw, iho⟩
    | dispatch t c s' hk he hmax hc hs =>
      dsimp only
      by_cases e : i = t.val
      · subst e
        rw [Function.update_self, Function.update_self]
        exact ⟨fun h => ⟨rfl, (ihw h).1⟩, fun hp => by omega⟩
      · rw [Function.update_of_ne e, Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | lock hne hk r a c s' hrun hrl hc ha hal hs =>
      dsimp only
      by_cases e : i = stk st.s (st.s.depth.val - 1)
      · rw [← e, Function.update_self]
        exact ⟨fun h => by have := ihw h; omega, fun hp => iho ⟨hp.1, by omega⟩⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | unlock hne hk r c s' hrun hru hc hal hs =>
      dsimp only
      by_cases e : i = stk st.s (st.s.depth.val - 1)
      · rw [← e, Function.update_self]
        exact ⟨fun h => by have := ihw h; omega, fun hp => iho ⟨hp.1, by omega⟩⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | svc hne hk c hd hrun hre hal => exact ⟨ihw, iho⟩
    | bevent hne hk c hd hrun hrb hc => exact ⟨ihw, iho⟩
    | idle hne hk hj hd => exact ⟨ihw, iho⟩
    | exec hne hk hj hd hr hal =>
      dsimp only
      by_cases e : i = stk st.s (st.s.depth.val - 1)
      · rw [← e, Function.update_self]
        exact ⟨fun h => by have := ihw h; omega, fun hp => iho ⟨hp.1, by omega⟩⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | finish hne hk hj ov c r s' hd hr0 hr hov hc hal hs =>
      dsimp only
      by_cases e : i = stk st.s (st.s.depth.val - 1)
      · rw [← e, Function.update_self]
        exact ⟨fun h => ⟨(ihw h).1, rfl⟩, fun hp => by omega⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | kend r s' hs =>
      dsimp only
      by_cases e : i = stk st.s (st.s.depth.val - 1)
      · rw [← e, Function.update_self]
        exact ⟨fun h => ⟨(ihw h).1, rfl⟩, fun hp => by omega⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | kkill p s' hp hs =>
      dsimp only
      by_cases e : i = stk st.s p.val
      · rw [← e, Function.update_self]
        exact ⟨fun h => ⟨(ihw h).1, rfl⟩, fun hp => by omega⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩
    | kclear t s' hs =>
      dsimp only
      by_cases e : i = t.val
      · subst e
        rw [Function.update_self]
        exact ⟨fun h => ⟨rfl, (ihw h).2⟩, fun hp => by omega⟩
      · rw [Function.update_of_ne e]
        exact ⟨ihw, iho⟩

/-- **No state the run over the Kernel's functions reaches has a Kernel
state in which the Task has a Release pending and a Job in progress.** -/
theorem kreach_no_overlap {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    (hNT : NT.val ≤ 256) (hi : i < NT.val) (hT : Timely (NL := NL) cfg P i)
    {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x) :
    ¬ (rel x.k.sched i = 1 ∧ job x.k.sched i = 1) := by
  intro ⟨hr, hj⟩
  have hreach := ksim hNT h
  have w := reach_wf hreach
  exact (reach_no_overlap hT hreach).2 ⟨(w.pend_iff i hi).mpr hr, (w.run_iff i hi).mpr hj⟩

/-- **The run does not follow a call that returns such a Kernel state**,
from any state it reaches and for any `I`. -/
theorem fol_no_overlap {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    (hNT : NT.val ≤ 256) (hi : i < NT.val) (hT : Timely (NL := NL) cfg P i)
    {x : KSt NT NR NP NL NS NE} (hx : KReach cfg P x)
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hf : Fol I cfg P x k')
    (hr : rel k'.sched i = 1) (hj : job k'.sched i = 1) : False := by
  obtain ⟨y, hs, hk, _⟩ := hf
  subst hk
  exact kreach_no_overlap hNT hi hT (hs.reach hx) ⟨hr, hj⟩

/-- **The Kernel makes the Release whether or not the Task's Job is in
progress** (`Kernel::intake_release` as extracted): an intake that leaves a
Release of the Task pending where none was leaves every Job as it was. -/
theorem intake_made_job {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k')
    (hr0 : rel k.sched t.val ≠ 1) (hr : rel k'.sched t.val = 1) :
    t.val < NT.val ∧ ∀ u, job k'.sched u = job k.sched u := by
  rcases intake_release_eff h with ⟨_, hm⟩ | ⟨s1, _, hd, hrs⟩ | hrs
  · obtain ⟨ht, _, hj, _⟩ := make_pending_views hm
    exact ⟨ht, hj⟩
  · exfalso
    obtain ⟨_, hr1, _⟩ := defer_views hd
    have h2 : rel s1 t.val = 2 := by rw [hr1]; simp
    rcases rsteps_rel hrs t.val with e | e <;> omega
  · exfalso
    rcases rsteps_rel hrs t.val with e | e <;> omega

/-- **`FollowsRest` holds of no invariant at a state the run reaches in
which a Job of Task `t` is in progress and from which the Kernel accepts
an intake of `t`.**
No `lock` or `unlock` field is used. -/
theorem follows_rest_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsRest I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False := by
  obtain ⟨ht, hj⟩ := intake_made_job hin hr0 hr
  exact fol_no_overlap hNT ht hT hx (F.intake x t sp now off k' hI trivial hin) hr
    (by rw [hj]; exact hjob)

/-- The same for a served slot: a Periodic_Task's release slot, served
while the Task's Job is in progress. -/
theorem follows_rest_time_unsat_served {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    (hNT : NT.val ≤ 256) (hi : i < NT.val) (hT : Timely (NL := NL) cfg P i)
    (F : FollowsRest I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {s : Usize} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hdue : SlotDue x.k s)
    (hsv : logic.kernel.Kernel.serve_slot x.k cfg s = ok k')
    (hr : rel k'.sched i = 1) (hj : job k'.sched i = 1) : False :=
  fol_no_overlap hNT hi hT hx (F.served x false s k' hI trivial (fun e => by cases e) hdue hsv) hr hj

/-- **`FollowsNone` holds of no invariant at such a state.** -/
theorem follows_none_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsNone I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False := by
  obtain ⟨ht, hj⟩ := intake_made_job hin hr0 hr
  exact fol_no_overlap hNT ht hT hx (F.intake x t sp now off k' hI trivial hin) hr
    (by rw [hj]; exact hjob)

/-- The same for a served slot. -/
theorem follows_none_time_unsat_served {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    (hNT : NT.val ≤ 256) (hi : i < NT.val) (hT : Timely (NL := NL) cfg P i)
    (F : FollowsNone I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {s : Usize} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hdue : SlotDue x.k s)
    (hsv : logic.kernel.Kernel.serve_slot x.k cfg s = ok k')
    (hr : rel k'.sched i = 1) (hj : job k'.sched i = 1) : False :=
  fol_no_overlap hNT hi hT hx (F.served x false s k' hI trivial (fun e => by cases e) hdue hsv) hr hj

/-- **From the start of an execution.** With `FollowsHw` and an invariant
that holds of the boot state of the run: if the Kernel starts, accepts an
intake of Task `t`, dispatches `t` (which `Sched::select` returns), and
accepts a second intake of `t`, leaving its Release pending (each a result
of the Kernel's own function), there is a contradiction: the Job has not
returned.
The hypotheses about the Kernel are those of an execution in which the
time reading of the second intake is a minimum inter-arrival time after
the first while the first Job has not returned. -/
theorem follows_hw_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsHw I (fun _ _ => True) cfg P)
    {k0 ka kb kc kd : logic.kernel.Kernel NT NR NP NL NS NE}
    {sp off sp' off' : U8} {now now' : U64} {pc : U32}
    (h0 : logic.sched.Sched.new NL cfg = ok k0.sched)
    (hI : I (KSt.boot k0))
    (hns : k0.started = false)
    (hstart : logic.kernel.Kernel.start k0 cfg = ok ka)
    (hin : logic.kernel.Kernel.intake_release ka cfg t sp now off = ok kb)
    (hst : kb.started = true)
    (hsel : logic.sched.Sched.select kb.sched cfg = ok (some t))
    (hdisp : logic.kernel.Kernel.dispatch kb cfg t pc = ok kc)
    (hin' : logic.kernel.Kernel.intake_release kc cfg t sp' now' off' = ok kd)
    (hr : rel kd.sched t.val = 1) : False := by
  have hb : KReach cfg P (KSt.boot k0) := KReach.boot k0 h0
  obtain ⟨xa, sa, ea, Ia⟩ := F.start (KSt.boot k0) ka hI trivial hns hstart
  obtain ⟨xb, sb, eb, Ib⟩ := F.intake xa t sp now off kb Ia trivial (by rw [ea]; exact hin)
  obtain ⟨xc, sc, ec, Ic⟩ := F.dispatch xb t pc kc Ib trivial (by rw [eb]; exact hst)
    (by rw [eb]; exact hsel) (by rw [eb]; exact hdisp)
  have hxc : KReach cfg P xc := sc.reach (sb.reach (sa.reach hb))
  obtain ⟨_, _, hrc, hjc, _⟩ := start_views (dispatch_eff hdisp)
  exact follows_none_time_unsat hNT hT F.toFollowsNone xc hxc Ic
    (by rw [ec, hjc]; simp) (by rw [ec, hrc]; simp) (by rw [ec]; exact hin') hr

/-- Transitions that grow no stack are transitions of the run. -/
theorem KWSteps.ksteps {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (h : KWSteps cfg P x y) : KSteps cfg P x y := by
  induction h with
  | refl => exact .refl _
  | step y z _ hs _ _ ih => exact .step _ _ _ ih hs

/-- **`FollowsWin` holds of no invariant at such a state** (the fields of
a nested entry: the same intake). -/
theorem follows_win_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsWin I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False := by
  obtain ⟨ht, hj⟩ := intake_made_job hin hr0 hr
  obtain ⟨y, hs, hk, hy⟩ := F.intake x t sp now off k' hI trivial hin
  exact fol_no_overlap hNT ht hT hx ⟨y, hs.ksteps, hk, hy⟩ hr (by rw [hj]; exact hjob)

/-- `FollowsLate` has `FollowsWin` as a field, -/
theorem follows_late_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsLate I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False :=
  follows_win_time_unsat hNT hT F.win x hx hI hjob hr0 hin hr

/-- and `FollowsDefer` has `FollowsLate`. -/
theorem follows_defer_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8} {q0 : Nat}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsDefer I (fun _ _ => True) cfg P q0)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False :=
  follows_late_time_unsat hNT hT F.late x hx hI hjob hr0 hin hr

/-- `Follows` extends `FollowsRest`, -/
theorem follows_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : Follows I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False :=
  follows_rest_time_unsat hNT hT F.toFollowsRest x hx hI hjob hr0 hin hr

/-- and so does `FollowsSel`. -/
theorem follows_sel_time_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params} {t : U8}
    (hNT : NT.val ≤ 256) (hT : Timely (NL := NL) cfg P t.val)
    (F : FollowsSel I (fun _ _ => True) cfg P)
    (x : KSt NT NR NP NL NS NE) (hx : KReach cfg P x) (hI : I x)
    {sp off : U8} {now : U64} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hjob : job x.k.sched t.val = 1) (hr0 : rel x.k.sched t.val ≠ 1)
    (hin : logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k')
    (hr : rel k'.sched t.val = 1) : False :=
  follows_rest_time_unsat hNT hT F.toFollowsRest x hx hI hjob hr0 hin hr

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`Timely` from the Analyzer's verdict.** With the hypotheses of
`property18`: a Task the Analyzer reports schedulable is `Timely` in the
run with the parameters of the Analyzer's inputs (its bound is within its
deadline, which is within its period). -/
theorem timely_of_analysis {cfg : logic.Config NT NR NP}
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
    (hprio : ∀ k t, tasks.val[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio cfg k < prio cfg i →
      prio cfg i ≤ ceil cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true) :
    Timely (NL := NL) cfg (runParams NT.val tasks.val sites.val p windows.val L) i := by
  intro st hreach hpos
  obtain ⟨a, ha, hlt⟩ := property18 tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hL i v hv hsched hreach hpos
  refine ⟨a, ha, ?_⟩
  have hsz : 2 * tasks.val.length + 1 ≤ Usize.max := by
    rw [hlen]; scalar_tac
  have hspec := rsk_analyzer.analyse_all_spec tasks sites p any_fpu windows hsz hsok hwl
  rw [hall] at hspec
  simp only [WP.spec_ok] at hspec
  obtain ⟨hdl, hder, hql, ⟨hvl, htl, its, hil, hits, hverd⟩, hqok⟩ := hspec ds vs tss quiet rfl
  have hi : i < tasks.val.length := by
    have := (List.getElem?_eq_some_iff.mp hv).1; omega
  obtain ⟨ti, hti⟩ : ∃ ti, tasks.val[i]? = some ti := ⟨_, List.getElem?_eq_getElem hi⟩
  obtain ⟨wi, hwi⟩ : ∃ wi, windows.val[i]? = some wi :=
    ⟨_, List.getElem?_eq_getElem (by omega)⟩
  obtain ⟨iti, hiti⟩ : ∃ iti, its[i]? = some iti := ⟨_, List.getElem?_eq_getElem (by omega)⟩
  obtain ⟨ts, hts⟩ : ∃ ts, tss.val[i]? = some ts := ⟨_, List.getElem?_eq_getElem (by omega)⟩
  obtain ⟨_, hvo⟩ := hverd i v ti wi iti ts hv hts hti hwi hiti
  obtain ⟨_, _, _, hrd⟩ := hvo.2.1 hsched
  have hD := hDT wi (List.mem_of_getElem? hwi)
  have hTi : (runParams NT.val tasks.val sites.val p windows.val L).T i
      = if wi.period.val = 0 then 1 else wi.period.val := by
    show perAt windows.val i = _
    unfold perAt
    rw [hwi]
  rw [hTi]
  split_ifs <;> omega

end P18
