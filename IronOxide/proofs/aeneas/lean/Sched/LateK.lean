import Sched.KRun
import Sched.LateLink
open Aeneas Aeneas.Std Result

/-!
# The late dispatch over the Kernel's own functions

`Sched/KRun.lean`'s run dispatches the Task `Sched::select` returns. This
file adds the execution of the 5.8a entry window to it (`KLStep`): a
dispatch stub taken for the Task `Sched::select` returns (`take`), entries
of Kernel-level interrupts while the stub waits (`ev`: any transition of
`KStep` before and after which the eligibility test accepts the stub's
Task, which leaves the event entries, their time and the Health_Monitor's
responses), and the stub's core (`ldisp`): `Kernel::dispatch` of the stub's
Task on a state where the eligibility test accepts it, whatever
`Sched::select` returns there. This is what the entry core does
(`irq_entry_core_task`, `Sched/DispatchTask.lean`: it dispatches the Task
its vector is bound to when `Sched::eligible` accepts it).

`klsim`: every such run is a run of `Sched/Late.lean`.
`property18L_kernel`: the bound of `property18_kernel` over it, with the
one hypothesis more of `property18L` (Δ_dispatch ≤ L_kernel).

The cases of `kstep_any` and `kstep_ev` are those of `ksim`
(`Sched/KRun.lean`), stated for any set of states closed under the run's
transitions.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `rsteps_reach` for any set of states closed under what an entry does. -/
theorem rsteps_reach_g {cfg : logic.Config NT NR NP} {P : Params} {R : St NT NR NL → Prop}
    (hE : ∀ st st', R st → EvStep cfg P st st' → R st') {m : St NT NR NL}
    (hm : R m) {s' : logic.sched.Sched NT NR NL} (h : RSteps cfg m.s s') :
    ∃ run' pend' : Nat → Nat,
      R { m with s := s', run := run', pend := pend' } ∧
      (∀ k, run' k = m.run k ∨ (k < NT.val ∧ run' k = 0)) ∧
      (∀ k, pend' k = m.pend k ∨ (k < NT.val ∧ pend' k = 0)) := by
  induction h with
  | refl => exact ⟨m.run, m.pend, hm, fun _ => Or.inl rfl, fun _ => Or.inl rfl⟩
  | @tail b c _ hbc ih =>
    obtain ⟨run1, pend1, hr1, hrun1, hpend1⟩ := ih
    cases hbc with
    | kend r hf =>
      obtain ⟨_, _, hlt, _⟩ := finish_top_views hf
      refine ⟨Function.update run1 (stk b (b.depth.val - 1)) 0, pend1,
        hE _ _ hr1 (EvStep.kend _ r c hf), ?_, hpend1⟩
      intro k
      by_cases hk : k = stk b (b.depth.val - 1)
      · right; rw [hk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hk]; exact hrun1 k
    | kkill p hp hk =>
      obtain ⟨hlt, _⟩ := kill_views hk
      refine ⟨Function.update run1 (stk b p.val) 0, pend1,
        hE _ _ hr1 (EvStep.kkill _ p c hp hk), ?_, hpend1⟩
      intro k
      by_cases hkk : k = stk b p.val
      · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hkk]; exact hrun1 k
    | kclear t hc =>
      obtain ⟨hlt, _⟩ := clear_release_views hc
      refine ⟨run1, Function.update pend1 t.val 0,
        hE _ _ hr1 (EvStep.kclear _ t c hc), hrun1, ?_⟩
      intro k
      by_cases hkk : k = t.val
      · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hkk]; exact hpend1 k

/-- `rsteps_norm` for such a set whose states have the structure invariant. -/
theorem rsteps_norm_g {cfg : logic.Config NT NR NP} {P : Params} {R : St NT NR NL → Prop}
    (hW : ∀ st, R st → Wf cfg P st)
    (hE : ∀ st st', R st → EvStep cfg P st st' → R st') {m : St NT NR NL}
    (hm : R m) {s' : logic.sched.Sched NT NR NL} (h : RSteps cfg m.s s') :
    R { m with s := s', run := normRun s' m.run, pend := normPend s' m.pend } := by
  obtain ⟨run', pend', hr, hrun, hpend⟩ := rsteps_reach_g hE hm h
  have w := hW _ hr
  have e1 : run' = normRun s' m.run := by
    funext k
    unfold normRun
    by_cases hc : k < NT.val ∧ job s' k ≠ 1
    · rw [ite_eq_left_of_eq_true _ _ (eq_true hc)]
      have := (w.run_iff k hc.1)
      dsimp only at this
      by_contra h0
      exact hc.2 (this.mp (by omega))
    · rw [ite_eq_right_of_eq_false _ _ (eq_false hc)]
      rcases hrun k with e | ⟨hk, e⟩
      · exact e
      · have hj : job s' k = 1 := by
          by_contra hj; exact hc ⟨hk, hj⟩
        have := (w.run_iff k hk).mpr hj
        dsimp only at this
        omega
  have e2 : pend' = normPend s' m.pend := by
    funext k
    unfold normPend
    by_cases hc : k < NT.val ∧ rel s' k ≠ 1
    · rw [ite_eq_left_of_eq_true _ _ (eq_true hc)]
      have := (w.pend_iff k hc.1)
      dsimp only at this
      by_contra h0
      exact hc.2 (this.mp (by omega))
    · rw [ite_eq_right_of_eq_false _ _ (eq_false hc)]
      rcases hpend k with e | ⟨hk, e⟩
      · exact e
      · have hj : rel s' k = 1 := by
          by_contra hj; exact hc ⟨hk, hj⟩
        have := (w.pend_iff k hk).mpr hj
        dsimp only at this
        omega
  rw [← e1, ← e2]
  exact hr

/-- One transition over the Kernel's functions, read through the scheduler
state and the accounts, stays in any set of states closed under `Step`
(the step of `ksim`). -/
theorem kstep_any {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {R : St NT NR NL → Prop} (hW : ∀ st, R st → Wf cfg P st)
    (hS : ∀ st st', R st → Step cfg P st st' → R st')
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) (ih : R x.st) : R y.st := by
  have hE : ∀ st st', R st → EvStep cfg P st st' → R st' := fun a b h e => hS a b h e.step
  have w := hW _ ih
  cases hs with
  | jarrive t ht hsp => exact hS _ _ ih (Step.jarrive x.st t ht hsp)
  | earrive q hq hsp => exact hS _ _ ih (Step.earrive x.st q hq hsp)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases periodic_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hS _ _ ih (Step.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hS _ _ ih (Step.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases intake_release_eff hs with ⟨hr0, hmp⟩ | ⟨s1, hr0, hdf, hrs⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hS _ _ ih (Step.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨_, h1⟩
        obtain ⟨_, hrv, _⟩ := defer_views hdf
        have h2 := hrv t.val
        simp only [ite_true] at h2
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hS _ _ ih (Step.edefer x.st q t c s1 hq hk hw hrel hc hr0 hdf)
      exact rsteps_norm_g hW hE h1 hrs
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hS _ _ ih (Step.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | dispatch t pc c k' hk hsel hc hs =>
    obtain ⟨he, hmax⟩ := select_some hNT hsel
    exact hS _ _ ih (Step.dispatch x.st t c k'.sched hk he hmax hc (dispatch_eff hs))
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    exact hS _ _ ih (Step.lock x.st (none_elig hNT w hsel) hk r a c k'.sched
      hrun hrl hc ha hal (svc_lock_eff hs))
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    exact hS _ _ ih (Step.unlock x.st (none_elig hNT w hsel) hk r c k'.sched
      hrun hru hc hal (svc_unlock_eff hs))
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact hS _ _ ih (Step.finish x.st (none_elig hNT w hsel) hk hj false c r k'.sched
      hd hr0 hr (fun h => by cases h) hc hal hf)
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact hS _ _ ih (Step.kend x.st r k'.sched hf)
  | resp partition response cause t k' hs =>
    exact rsteps_norm_g hW hE ih (apply_response_r hs)
  | faulted kind kn k' hs => exact rsteps_norm_g hW hE ih (fault_r hs)
  | faulted_of kind t k' hs => exact rsteps_norm_g hW hE ih (fault_of_r hs)
  | bserved t i k' hs =>
    exact rsteps_norm_g hW hE ih (budget_event_eff hs)
  | opend i k1 k' hcode h1 hs =>
    have hr := enter_safe_state_r hs
    rw [h1] at hr
    exact rsteps_norm_g hW hE ih hr
  | settle r k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [settle_sched hs]
    exact this
  | observed now k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [observe_sched hs]
    exact this
  | charged t rc b hs => exact ih
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact ih
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact ih
  | logged kind task partition prs detail k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [push_event_sched hs]
    exact this
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases deferred_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hS _ _ ih (Step.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 2 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hS _ _ ih (Step.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | deadline q c t i k' hq hk hw hc hdl hs =>
    have h1 := hS _ _ ih (Step.eplain x.st q c hq hk hw hc hdl)
    exact rsteps_norm_g hW hE h1 (deadline_miss_eff hs)
  | plain_h q c k' hq hk hw hc hnd i hcode hs =>
    have := hS _ _ ih (Step.eplain x.st q c hq hk hw hc
      (fun t' ht' => by rw [hnd] at ht'; cases ht'))
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    have hs : k'.sched = x.k.sched := by
      rcases hcode with e | ⟨kind, t, h⟩
      · rw [e]
      · exact record_event_sched h
    have := hS _ _ ih (Step.svc x.st (none_elig hNT w hsel) hk c hd hrun hre hal)
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    have hsel := hq harmed
    have := hS _ _ ih (Step.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    have hsel := hq harmed
    exact hS _ _ ih (Step.finish x.st (none_elig hNT w hsel) hk hj true c r k'.sched
      hd hr0 hr (fun _ => ⟨hstop, hrb⟩) hc hal hs)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    have hsel := hq harmed
    have h1 := hS _ _ ih (Step.finish x.st (none_elig hNT w hsel) hk hj true c r s1
      hd hr0 hr (fun _ => ⟨hstop, hrb⟩) hc hal hs)
    exact rsteps_norm_g hW hE h1 hrs
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    have hsel := hq harmed
    have h1 := hS _ _ ih (Step.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
    exact rsteps_norm_g hW hE h1 (budget_event_eff hcode)
  | ktick hk hj => exact hS _ _ ih (Step.ktick x.st hk hj)
  | idle hsel hk hj hd =>
    exact hS _ _ ih (Step.idle x.st (none_elig hNT w hsel) hk hj hd)
  | exec hsel hk hj hd hr hal =>
    exact hS _ _ ih (Step.exec x.st (none_elig hNT w hsel) hk hj hd hr hal)

/-- A transition over the Kernel's functions before and after which the
eligibility test accepts Task `tt` is what a Kernel-level interrupt's
entry does (`EvStep`): it stays in any set of states closed under those. A
dispatch leaves the Task dispatched on top of the stack, with a Priority at
least `tt`'s, or is `tt`'s own; a Job executes, locks, unlocks, calls an
Endpoint operation, ends or takes its Budget event's entry only when
`Sched::select` returns no Task. -/
theorem kstep_ev {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {R : St NT NR NL → Prop} (hW : ∀ st, R st → Wf cfg P st)
    (hE : ∀ st st', R st → EvStep cfg P st st' → R st')
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) {tt : Nat}
    (he : Elig cfg x.k.sched tt) (he' : Elig cfg y.k.sched tt) (ih : R x.st) : R y.st := by
  have w := hW _ ih
  cases hs with
  | jarrive t ht hsp => exact hE _ _ ih (EvStep.jarrive x.st t ht hsp)
  | earrive q hq hsp => exact hE _ _ ih (EvStep.earrive x.st q hq hsp)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases periodic_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hE _ _ ih (EvStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (EvStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases intake_release_eff hs with ⟨hr0, hmp⟩ | ⟨s1, hr0, hdf, hrs⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hE _ _ ih (EvStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨_, h1⟩
        obtain ⟨_, hrv, _⟩ := defer_views hdf
        have h2 := hrv t.val
        simp only [ite_true] at h2
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (EvStep.edefer x.st q t c s1 hq hk hw hrel hc hr0 hdf)
      exact rsteps_norm_g hW hE h1 hrs
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (EvStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | dispatch t pc c k' hk hsel hc hs =>
    exfalso
    obtain ⟨_, hmax⟩ := select_some hNT hsel
    have h1 := hmax tt he
    obtain ⟨_, _, _, _, hstk, hdep, _⟩ := start_views (dispatch_eff hs)
    obtain ⟨_, _, _, _, htop⟩ := elig_views.mp he'
    dsimp only at htop
    rw [hdep] at htop
    rcases htop with h0 | h2
    · omega
    · rw [Nat.add_sub_cancel, hstk] at h2
      simp only [ite_true] at h2
      omega
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    exact absurd he (none_elig hNT w hsel tt)
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    exact absurd he (none_elig hNT w hsel tt)
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    exact absurd he (none_elig hNT w hsel tt)
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact hE _ _ ih (EvStep.kend x.st r k'.sched hf)
  | resp partition response cause t k' hs =>
    exact rsteps_norm_g hW hE ih (apply_response_r hs)
  | faulted kind kn k' hs => exact rsteps_norm_g hW hE ih (fault_r hs)
  | faulted_of kind t k' hs => exact rsteps_norm_g hW hE ih (fault_of_r hs)
  | bserved t i k' hs =>
    exact rsteps_norm_g hW hE ih (budget_event_eff hs)
  | opend i k1 k' hcode h1 hs =>
    have hr := enter_safe_state_r hs
    rw [h1] at hr
    exact rsteps_norm_g hW hE ih hr
  | settle r k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [settle_sched hs]
    exact this
  | observed now k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [observe_sched hs]
    exact this
  | charged t rc b hs => exact ih
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact ih
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact ih
  | logged kind task partition prs detail k' hs =>
    have := ih
    dsimp only [KSt.st] at this ⊢
    rw [push_event_sched hs]
    exact this
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases deferred_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hE _ _ ih (EvStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 2 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (EvStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | deadline q c t i k' hq hk hw hc hdl hs =>
    have h1 := hE _ _ ih (EvStep.eplain x.st q c hq hk hw hc hdl)
    exact rsteps_norm_g hW hE h1 (deadline_miss_eff hs)
  | plain_h q c k' hq hk hw hc hnd i hcode hs =>
    have := hE _ _ ih (EvStep.eplain x.st q c hq hk hw hc
      (fun t' ht' => by rw [hnd] at ht'; cases ht'))
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    exact absurd he (none_elig hNT w hsel tt)
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    exact absurd he (none_elig hNT w (hq harmed) tt)
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact absurd he (none_elig hNT w (hq harmed) tt)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact absurd he (none_elig hNT w (hq harmed) tt)
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact absurd he (none_elig hNT w (hq harmed) tt)
  | ktick hk hj => exact hE _ _ ih (EvStep.ktick x.st hk hj)
  | idle hsel hk hj hd =>
    exact absurd he (none_elig hNT w hsel tt)
  | exec hsel hk hj hd hr hal =>
    exact absurd he (none_elig hNT w hsel tt)

/-- A state of the run over the Kernel's functions and the Task of a
dispatch stub taken and not yet run. -/
structure KLSt (NT NR NP NL NS NE : Usize) where
  x : KSt NT NR NP NL NS NE
  late : Option Nat

/-- One transition of the run over the Kernel's functions with a late
dispatch. -/
inductive KLStep (cfg : logic.Config NT NR NP) (P : Params) :
    KLSt NT NR NP NL NS NE → KLSt NT NR NP NL NS NE → Prop
  | base (x x' : KSt NT NR NP NL NS NE) (h : KStep cfg P x x') : KLStep cfg P ⟨x, none⟩ ⟨x', none⟩
  | take (x : KSt NT NR NP NL NS NE) (t : U8) (hk : x.ks = 0)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok (some t)) :
      KLStep cfg P ⟨x, none⟩ ⟨x, some t.val⟩
  | ev (x x' : KSt NT NR NP NL NS NE) (t : Nat) (h : KStep cfg P x x')
      (he : Elig cfg x.k.sched t) (he' : Elig cfg x'.k.sched t) :
      KLStep cfg P ⟨x, some t⟩ ⟨x', some t⟩
  | ldisp (x : KSt NT NR NP NL NS NE) (t : U8) (pc : U32) (c : Nat)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hk : x.ks = 0) (he : Elig cfg x.k.sched t.val) (hc : c ≤ P.Kd)
      (hs : logic.kernel.Kernel.dispatch x.k cfg t pc = ok k') :
      KLStep cfg P ⟨x, some t.val⟩ ⟨{ x with
        k := k', run := Function.update x.run t.val (x.pend t.val),
        pend := Function.update x.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x.rl t.val (P.S t.val),
        ru := Function.update x.ru t.val (P.S t.val),
        re := Function.update x.re t.val (P.EP t.val),
        rb := Function.update x.rb t.val 1 }, none⟩

/-- The states that run reaches from boot. -/
inductive KLReach (cfg : logic.Config NT NR NP) (P : Params) : KLSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) : KLReach cfg P ⟨KSt.boot k0, none⟩
  | step (y y' : KLSt NT NR NP NL NS NE) (h : KLReach cfg P y) (hs : KLStep cfg P y y') :
      KLReach cfg P y'

/-- Every run of `KRun.lean` is one of these. -/
theorem KReach.klreach {cfg : logic.Config NT NR NP} {P : Params} {x : KSt NT NR NP NL NS NE}
    (h : KReach cfg P x) : KLReach cfg P ⟨x, none⟩ := by
  induction h with
  | boot k0 h => exact KLReach.boot k0 h
  | step x y _ hs ih => exact KLReach.step _ _ ih (KLStep.base x y hs)

/-- Every state a run over the Kernel's functions with a late dispatch
reaches is, read through its scheduler state and accounts, a state of the
run of `Sched/Late.lean`. -/
theorem klsim {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {y : KLSt NT NR NP NL NS NE} (h : KLReach cfg P y) : LReach cfg P ⟨y.x.st, y.late⟩ := by
  induction h with
  | boot k0 h0 => exact LReach.boot _ h0
  | step y y' _ hs ih =>
    cases hs with
    | base x x' h =>
      exact kstep_any hNT (R := fun st => LReach cfg P ⟨st, none⟩) (fun _ h => lreach_wf h)
        (fun a b h s => LReach.step _ _ h (LStep.base a b s)) h ih
    | take x t hk hsel =>
      obtain ⟨he, hmax⟩ := select_some hNT hsel
      exact LReach.step _ _ ih (LStep.take x.st t.val hk he hmax)
    | ev x x' t h he he' =>
      exact kstep_ev hNT (R := fun st => LReach cfg P ⟨st, some t⟩) (fun _ h => lreach_wf h)
        (fun a b h s => LReach.step _ _ h (LStep.ev a b t s)) h he he' ih
    | ldisp x t pc c k' hk he hc hs =>
      exact LReach.step _ _ ih (LStep.ldisp x.st t c k'.sched hk he hc (dispatch_eff hs))

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the Kernel's functions with a late dispatch.** The
statement of `property18_kernel` for the run `KLStep`, which has the
execution of the 5.8a entry window; one hypothesis more, `hKd`:
Δ_dispatch is at most L_kernel. -/
theorem property18L_kernel {cfg : logic.Config NT NR NP}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio cfg k < prio cfg i →
      prio cfg i ≤ ceil cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KLSt NT NR NP NL NS NE}
    (hreach : KLReach cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18L tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio hbud
    hDT hKd hL i v hv hsched ⟨y.late, klsim hNT hreach⟩ hpos

end P18
