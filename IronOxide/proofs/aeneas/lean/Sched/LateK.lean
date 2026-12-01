import Sched.KRun
import Sched.LateLink
open Aeneas Aeneas.Std Result

/-!
# The late dispatch over the Kernel's own functions

`Sched/KRun.lean`'s run dispatches the Task `Sched::select` returns. This
file adds the execution of the 5.8a entry window to it (`KLStep`):

- `take`: a dispatch stub taken for Task `t` with no Kernel section in
  progress, where the interrupt controller can take `t`'s vector (`Tk`)
  and no eligible Task has a higher Priority;
- `ev`: while the stub waits, any transition of `KStep` that starts no Job
  and takes no Resource (the stack and the lock stack do not grow): the
  entries of Kernel-level interrupts and everything they call;
- `ldisp`: the stub's core, `Kernel::dispatch` of the stub's Task on a
  state where the eligibility test accepts it, whatever `Sched::select`
  returns there. This is what the entry core does (`irq_entry_core_task`,
  `Sched/DispatchTask.lean`: it dispatches the Task its vector is bound to
  when `Sched::eligible` accepts it);
- `drop`: the stub's core where it dispatches nothing.

`klsim`: every such run is a run of `Sched/Late.lean`.
`property18L_kernel`: the bound of `property18_kernel` over it, with the
one hypothesis more of `property18L` (Δ_dispatch ≤ L_kernel).

The cases of `kstep_any` and `kstep_w` are those of `ksim`
(`Sched/KRun.lean`), stated for any set of states closed under the run's
transitions.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `rsteps_reach` for any set of states closed under what an entry does. -/
theorem rsteps_reach_g {cfg : logic.Config NT NR NP} {P : Params} {R : St NT NR NL → Prop}
    (hE : ∀ st st', R st → WStep cfg P st st' → R st') {m : St NT NR NL}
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
        hE _ _ hr1 (WStep.kend _ r c hf), ?_, hpend1⟩
      intro k
      by_cases hk : k = stk b (b.depth.val - 1)
      · right; rw [hk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hk]; exact hrun1 k
    | kkill p hp hk =>
      obtain ⟨hlt, _⟩ := kill_views hk
      refine ⟨Function.update run1 (stk b p.val) 0, pend1,
        hE _ _ hr1 (WStep.kkill _ p c hp hk), ?_, hpend1⟩
      intro k
      by_cases hkk : k = stk b p.val
      · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hkk]; exact hrun1 k
    | kclear t hc =>
      obtain ⟨hlt, _⟩ := clear_release_views hc
      refine ⟨run1, Function.update pend1 t.val 0,
        hE _ _ hr1 (WStep.kclear _ t c hc), hrun1, ?_⟩
      intro k
      by_cases hkk : k = t.val
      · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hkk]; exact hpend1 k

/-- `rsteps_norm` for such a set whose states have the structure invariant. -/
theorem rsteps_norm_g {cfg : logic.Config NT NR NP} {P : Params} {R : St NT NR NL → Prop}
    (hW : ∀ st, R st → Wf cfg P st)
    (hE : ∀ st st', R st → WStep cfg P st st' → R st') {m : St NT NR NL}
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
  have hE : ∀ st st', R st → WStep cfg P st st' → R st' := fun a b h e => hS a b h e.step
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

/-- A transition over the Kernel's functions after which the stack and the
lock stack are no longer than before is no dispatch and no lock: read
through the scheduler state and the accounts it is a transition of `WStep`
(or several), and stays in any set of states closed under those. -/
theorem kstep_w {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {R : St NT NR NL → Prop} (hW : ∀ st, R st → Wf cfg P st)
    (hE : ∀ st st', R st → WStep cfg P st st' → R st')
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y)
    (hdp : y.k.sched.depth.val ≤ x.k.sched.depth.val)
    (hlk : y.k.sched.lock_len.val ≤ x.k.sched.lock_len.val) (ih : R x.st) : R y.st := by
  have w := hW _ ih
  cases hs with
  | jarrive t ht hsp => exact hE _ _ ih (WStep.jarrive x.st t ht hsp)
  | earrive q hq hsp => exact hE _ _ ih (WStep.earrive x.st q hq hsp)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases periodic_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hE _ _ ih (WStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (WStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases intake_release_eff hs with ⟨hr0, hmp⟩ | ⟨s1, hr0, hdf, hrs⟩ | hrs
    · have hr1 : rel k'.sched t.val = 1 := by
        obtain ⟨_, hrv, _⟩ := make_pending_views hmp
        rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact hE _ _ ih (WStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨_, h1⟩
        obtain ⟨_, hrv, _⟩ := defer_views hdf
        have h2 := hrv t.val
        simp only [ite_true] at h2
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (WStep.edefer x.st q t c s1 hq hk hw hrel hc hr0 hdf)
      exact rsteps_norm_g hW hE h1 hrs
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (WStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | dispatch t pc c k' hk hsel hc hs =>
    exfalso
    obtain ⟨_, _, _, _, _, hdep, _⟩ := start_views (dispatch_eff hs)
    dsimp only at hdp
    omega
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    exfalso
    obtain ⟨_, _, _, hll, _⟩ := lock_views (svc_lock_eff hs)
    dsimp only at hlk
    omega
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    exact hE _ _ ih (WStep.unlock x.st (none_elig hNT w hsel) hk r c k'.sched
      hrun hru hc hal (svc_unlock_eff hs))
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact hE _ _ ih (WStep.finish x.st (none_elig hNT w hsel) hk hj false c r k'.sched
      hd hr0 hr (fun h => by cases h) hc hal hf)
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact hE _ _ ih (WStep.kend x.st r k'.sched hf)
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
      exact hE _ _ ih (WStep.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp)
    · have hnm : ¬ (rel x.k.sched t.val = 2 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ ih (WStep.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      exact rsteps_norm_g hW hE h1 hrs
  | deadline q c t i k' hq hk hw hc hdl hs =>
    have h1 := hE _ _ ih (WStep.eplain x.st q c hq hk hw hc hdl)
    exact rsteps_norm_g hW hE h1 (deadline_miss_eff hs)
  | plain_h q c k' hq hk hw hc hnd i hcode hs =>
    have := hE _ _ ih (WStep.eplain x.st q c hq hk hw hc
      (fun t' ht' => by rw [hnd] at ht'; cases ht'))
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    have hs : k'.sched = x.k.sched := by
      rcases hcode with e | ⟨kind, t, h⟩
      · rw [e]
      · exact record_event_sched h
    have := hE _ _ ih (WStep.svc x.st (none_elig hNT w hsel) hk c hd hrun hre hal)
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    have hsel := hq harmed
    have := hE _ _ ih (WStep.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
    dsimp only [KSt.st]
    rw [hs]
    exact this
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    have hsel := hq harmed
    exact hE _ _ ih (WStep.finish x.st (none_elig hNT w hsel) hk hj true c r k'.sched
      hd hr0 hr (fun _ => ⟨hstop, hrb⟩) hc hal hs)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    have hsel := hq harmed
    have h1 := hE _ _ ih (WStep.finish x.st (none_elig hNT w hsel) hk hj true c r s1
      hd hr0 hr (fun _ => ⟨hstop, hrb⟩) hc hal hs)
    exact rsteps_norm_g hW hE h1 hrs
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    have hsel := hq harmed
    have h1 := hE _ _ ih (WStep.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
    exact rsteps_norm_g hW hE h1 (budget_event_eff hcode)
  | ktick hk hj => exact hE _ _ ih (WStep.ktick x.st hk hj)
  | idle hsel hk hj hd =>
    exact hE _ _ ih (WStep.idle x.st (none_elig hNT w hsel) hk hj hd)
  | exec hsel hk hj hd hr hal =>
    exact hE _ _ ih (WStep.exec x.st (none_elig hNT w hsel) hk hj hd hr hal)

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
  | take (x : KSt NT NR NP NL NS NE) (t : Nat) (hk : x.ks = 0)
      (htk : Tk cfg (prio cfg t) x.k.sched)
      (hmax : ∀ u, Elig cfg x.k.sched u → prio cfg u ≤ prio cfg t) :
      KLStep cfg P ⟨x, none⟩ ⟨x, some t⟩
  | ev (x x' : KSt NT NR NP NL NS NE) (t : Nat) (h : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val) :
      KLStep cfg P ⟨x, some t⟩ ⟨x', some t⟩
  | drop (x : KSt NT NR NP NL NS NE) (t : Nat) : KLStep cfg P ⟨x, some t⟩ ⟨x, none⟩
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

/-- A stub taken for the Task `Sched::select` returns is taken as `take`
asks. -/
theorem tk_of_select {cfg : logic.Config NT NR NP} (hNT : NT.val ≤ 256)
    {s : logic.sched.Sched NT NR NL} {t : U8}
    (hsel : logic.sched.Sched.select s cfg = ok (some t)) :
    Tk cfg (prio cfg t.val) s ∧ ∀ u, Elig cfg s u → prio cfg u ≤ prio cfg t.val := by
  obtain ⟨he, hmax⟩ := select_some hNT hsel
  obtain ⟨_, _, _, hc, htop⟩ := elig_views.mp he
  exact ⟨⟨hc, htop⟩, hmax⟩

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
        (fun a b h s => LReach.step _ _ h (LtStep.base a b s)) h ih
    | take x t hk htk hmax => exact LReach.step _ _ ih (LtStep.take x.st t hk htk hmax)
    | ev x x' t h hdp hlk =>
      exact kstep_w hNT (R := fun st => LReach cfg P ⟨st, some t⟩) (fun _ h => lreach_wf h)
        (fun a b h s => LReach.step _ _ h (LtStep.ev a b t s)) h hdp hlk ih
    | drop x t => exact LReach.step _ _ ih (LtStep.drop x.st t)
    | ldisp x t pc c k' hk he hc hs =>
      exact LReach.step _ _ ih (LtStep.ldisp x.st t c k'.sched hk he hc (dispatch_eff hs))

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
