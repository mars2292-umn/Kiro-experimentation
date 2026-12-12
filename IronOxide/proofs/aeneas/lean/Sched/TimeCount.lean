import Sched.Arrive
open Aeneas Aeneas.Std Result

/-! # The release counts on the code (2026-12-11)

`Sched/Time.lean` and `Sched/Arrive.lean` show that the nominal instants of
the Periodic_Tasks (`timing.nominal`) are left by every function of the
Kernel except `Timing::advance_periodic`. This file shows the same of the
release counts (`timing.k`), which that function reads: it advances a
nominal instant only while the count is below its maximum.

The lemmas are those of the two files with `timing.k` for
`timing.nominal`, produced from their text by substitution (each proof is
the same script: the function unfolded, its calls peeled, each call's
lemma applied).

Used by `Sched/FollowsPeriodic.lean`. No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

syntax "ck_step" : tactic
macro_rules | `(tactic| ck_step) => `(tactic| with_reducible rfl)

/-- Closes `k'.timing.k = k.timing.k` after `peel`. -/
syntax "ck_close" : tactic
macro_rules
  | `(tactic| ck_close) =>
    `(tactic| (repeat (first | ck_step | dsimp only)))

/-! ## The functions of `Timing` reached by a response -/

theorem try_unmask_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP}
    {t : U8} {now : U64} {je b : Bool}
    (h : logic.time.Timing.try_unmask tm cfg t now je = ok (b, tm')) :
    tm'.k = tm.k := by
  unfold logic.time.Timing.try_unmask at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (try_unmask_cnt (by assumption)).trans ?_)

theorem deferred_due_clamped_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8} {«at» : U64}
    (h : logic.time.Timing.deferred_due_clamped tm cfg t «at» = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.deferred_due_clamped at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (deferred_due_clamped_cnt (by assumption)).trans ?_)

theorem periodic_due_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8} {«at» : U64}
    (h : logic.time.Timing.periodic_due tm cfg t «at» = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.periodic_due at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (periodic_due_cnt (by assumption)).trans ?_)

theorem unmask_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.time.Timing.unmask tm cfg t = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.unmask at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (unmask_cnt (by assumption)).trans ?_)

theorem mask_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8} {now : U64}
    (h : logic.time.Timing.mask tm cfg t now = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.mask at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (mask_cnt (by assumption)).trans ?_)

theorem accept_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8} {now : U64}
    (h : logic.time.Timing.accept tm cfg t now = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.accept at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (accept_cnt (by assumption)).trans ?_)

theorem job_started_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.time.Timing.job_started tm cfg t = ok tm') : tm'.k = tm.k := by
  unfold logic.time.Timing.job_started at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (job_started_cnt (by assumption)).trans ?_)

/-! ## The Kernel functions without a loop -/

theorem push_event_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind task partition : U8} {prs : U64} {detail : U32}
    (h : logic.kernel.Kernel.push_event k cfg kind task partition prs detail = ok k') :
    k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.push_event at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (push_event_ck (by assumption)).trans ?_)

theorem arm_budget_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.arm_budget at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (arm_budget_ck (by assumption)).trans ?_)

theorem end_mit_window_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.end_mit_window at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (end_mit_window_ck (by assumption)).trans ?_)

theorem enter_safe_state_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.enter_safe_state k cfg = ok k') : k'.timing.k = k.timing.k := by
  have h := enter_safe_state_old h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (enter_safe_state_ck (by assumption)).trans ?_)

theorem kill_at_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {i : Usize}
    (h : logic.kernel.Kernel.kill_at k cfg i = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.kill_at at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (kill_at_ck (by assumption)).trans ?_)

theorem end_top_release_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.end_top_release k cfg = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.end_top_release at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (end_top_release_ck (by assumption)).trans ?_)

theorem end_top_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.end_top k cfg = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.end_top at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (end_top_ck (by assumption)).trans ?_)

/-! ## The loops of a Partition's stop and restart -/

/-- `kill_partition_jobs`' loop. -/
theorem kill_loop_ck {cfg : logic.Config NT NR NP} {partition : U8} :
    ∀ (n : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize) res,
      k.sched.depth.val - i.val = n →
      logic.kernel.Kernel.kill_partition_jobs_loop k cfg partition i = ok res →
      ∃ k2 : logic.kernel.Kernel NT NR NP NL NS NE, k2.timing.k = k.timing.k ∧
        res = (k2.sched.release, k2.sched.job, k2.sched.stack, k2.sched.depth,
          k2.sched.start_ceiling, k2.sched.ceiling, k2.sched.lock_res, k2.sched.lock_depth,
          k2.sched.lock_len, k2.timing, k2.slots, k2.budget, k2.log, k2.stopped,
          k2.mit_violations, k2.reinit_partition, k2.stop_dma, k2.safe_state, k2.started,
          k2.now, k2.history) := by
  intro n
  induction n with
  | zero =>
    intro k i res hn h
    unfold logic.kernel.Kernel.kill_partition_jobs_loop loop at h
    simp only [logic.kernel.Kernel.kill_partition_jobs_loop.body] at h
    have hlt : ¬ i < k.sched.depth := by scalar_tac
    simp only [hlt, ite_false, bind_ok] at h
    have h := ok_inj h
    exact ⟨k, rfl, h.symm⟩
  | succ n ih =>
    intro k i res hn h
    unfold logic.kernel.Kernel.kill_partition_jobs_loop loop at h
    simp only [logic.kernel.Kernel.kill_partition_jobs_loop.body] at h
    have hiv : i.val < k.sched.depth.val := by omega
    have hlt : i < k.sched.depth := by scalar_tac
    simp only [hlt, ite_true, lift, bind_ok, bind_eq_ok] at h
    obtain ⟨cf, ⟨u, hu, tc, htc, self1, hself1, i2, hi2, hcf⟩, hloop⟩ := h
    have hcf := ok_inj hcf
    subst hcf
    have hi2 := usize_add_ok hi2
    have h1 : (1#usize).val = 1 := rfl
    rw [h1] at hi2
    have hrec : logic.kernel.Kernel.kill_partition_jobs_loop self1 cfg partition i2 = ok res := by
      unfold logic.kernel.Kernel.kill_partition_jobs_loop
      simp only [logic.kernel.Kernel.kill_partition_jobs_loop.body, lift, bind_ok]
      exact hloop
    have hcase : self1.sched.depth = k.sched.depth ∧ self1.timing.k = k.timing.k := by
      peel hself1
      · exact ⟨(kill_at_r hiv (by assumption)).2, kill_at_ck (by assumption)⟩
      · exact ⟨rfl, rfl⟩
      · exact ⟨rfl, rfl⟩
    obtain ⟨hd, htk⟩ := hcase
    obtain ⟨k2, h2, e⟩ := ih self1 i2 res (by rw [hd]; omega) hrec
    exact ⟨k2, h2.trans htk, e⟩

theorem kill_partition_jobs_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition : U8}
    (h : logic.kernel.Kernel.kill_partition_jobs k cfg partition = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.kill_partition_jobs at h
  simp only [bind_eq_ok] at h
  obtain ⟨res, hres, h⟩ := h
  obtain ⟨k2, h2, e⟩ := kill_loop_ck _ _ _ res rfl hres
  subst e
  simp only [Aeneas.Std.uncurry] at h
  have h := ok_inj h
  subst h
  exact h2

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (kill_partition_jobs_ck (by assumption)).trans ?_)

/-- `clear_partition_releases`' loop. -/
theorem clear_loop_ck {cfg : logic.Config NT NR NP} {partition : U8} :
    ∀ (n : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) (t : Usize)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE),
      NT.val - t.val = n →
      logic.kernel.Kernel.clear_partition_releases_loop k cfg partition t = ok k' →
      k'.timing.k = k.timing.k := by
  intro n
  induction n with
  | zero =>
    intro k t k' hn h
    unfold logic.kernel.Kernel.clear_partition_releases_loop loop at h
    simp only [logic.kernel.Kernel.clear_partition_releases_loop.body] at h
    have hlt : ¬ t < NT := by scalar_tac
    simp only [hlt, ite_false, bind_ok] at h
    have h := ok_inj h
    subst h
    rfl
  | succ n ih =>
    intro k t k' hn h
    unfold logic.kernel.Kernel.clear_partition_releases_loop loop at h
    simp only [logic.kernel.Kernel.clear_partition_releases_loop.body] at h
    have hlt : t < NT := by scalar_tac
    simp only [hlt, ite_true, lift, bind_ok, bind_eq_ok] at h
    obtain ⟨cf, ⟨tc, htc, self1, hself1, t1, ht1, hcf⟩, hloop⟩ := h
    have hcf := ok_inj hcf
    subst hcf
    have ht1 := usize_add_ok ht1
    have h1 : (1#usize).val = 1 := rfl
    rw [h1] at ht1
    have hrec : logic.kernel.Kernel.clear_partition_releases_loop self1 cfg partition t1 = ok k' := by
      unfold logic.kernel.Kernel.clear_partition_releases_loop
      simp only [logic.kernel.Kernel.clear_partition_releases_loop.body, lift, bind_ok]
      exact hloop
    have hcase : self1.timing.k = k.timing.k := by
      peel hself1
      all_goals ck_close
    have h2 := ih self1 t1 k' (by omega) hrec
    exact h2.trans hcase

theorem clear_partition_releases_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition : U8}
    (h : logic.kernel.Kernel.clear_partition_releases k cfg partition = ok k') :
    k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.clear_partition_releases at h
  peel h
  rename_i k1 hk1 a ha
  have h2 := clear_loop_ck _ _ _ _ rfl hk1
  exact h2

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (clear_partition_releases_ck (by assumption)).trans ?_)

/-! ## The responses and the handlers of a slot -/

theorem end_partition_jobs_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition : U8}
    (h : logic.kernel.Kernel.end_partition_jobs k cfg partition = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.end_partition_jobs at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (end_partition_jobs_ck (by assumption)).trans ?_)

theorem stop_partition_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition cause : U8}
    (h : logic.kernel.Kernel.stop_partition k cfg partition cause = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.stop_partition at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (stop_partition_ck (by assumption)).trans ?_)

theorem restart_partition_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition cause : U8}
    (h : logic.kernel.Kernel.restart_partition k cfg partition cause = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.restart_partition at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (restart_partition_ck (by assumption)).trans ?_)

set_option maxHeartbeats 16000000 in
theorem apply_response_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition response cause t : U8}
    (h : logic.kernel.Kernel.apply_response k cfg partition response cause t = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.apply_response at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (apply_response_ck (by assumption)).trans ?_)

theorem deadline_miss_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.deadline_miss k cfg t i = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.deadline_miss at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (deadline_miss_ck (by assumption)).trans ?_)

theorem mit_violation_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t partition offender : U8}
    (h : logic.kernel.Kernel.mit_violation k cfg t partition offender = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.mit_violation at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (mit_violation_ck (by assumption)).trans ?_)

set_option maxHeartbeats 16000000 in
theorem budget_event_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.budget_event k cfg t i = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.budget_event at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (budget_event_ck (by assumption)).trans ?_)

theorem deferred_release_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.deferred_release k cfg t i = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.deferred_release at h
  peel h
  all_goals ck_close

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (deferred_release_ck (by assumption)).trans ?_)


/-! ## The remaining Kernel functions keep the reading and the nominal instants -/

theorem defer_cnt {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP}
    {t : U8} {now a : U64}
    (h : logic.time.Timing.defer tm cfg t now = ok (a, tm')) : tm'.k = tm.k := by
  unfold logic.time.Timing.defer at h
  peel h
  all_goals rfl

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (defer_cnt (by assumption)).trans ?_)

set_option maxHeartbeats 8000000 in
theorem dispatch_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {pc : U32}
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.dispatch at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem job_return_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {ec : U32}
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.job_return at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem svc_lock_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : U8} {b : Bool}
    (h : logic.kernel.Kernel.svc_lock k cfg r = ok (b, k')) : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.svc_lock at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem svc_unlock_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : U8} {b : Bool}
    (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (b, k')) : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.svc_unlock at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem settle_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : Option U8 × Bool}
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.settle at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem fault_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind : U8} {kn : Bool}
    (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.fault at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem fault_of_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind t : U8}
    (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.fault_of at h
  peel h
  all_goals ck_close

set_option maxHeartbeats 8000000 in
theorem record_event_ck {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind t : U8}
    (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') : k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.record_event at h
  peel h
  all_goals ck_close

theorem observe_cnt {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') :
    k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.observe at h
  split at h <;> (have h := ok_inj h; subst h; rfl)

macro_rules
  | `(tactic| ck_step) => `(tactic| refine (observe_cnt (by assumption)).trans ?_)

set_option maxHeartbeats 16000000 in
/-- `Kernel::intake_release` moves the reading (it observes the time base)
and leaves every nominal instant. -/
theorem intake_release_cnt {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') :
    k'.timing.k = k.timing.k := by
  unfold logic.kernel.Kernel.intake_release at h
  peel h
  all_goals (repeat ck_step)

end P18
