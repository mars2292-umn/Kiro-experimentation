import Sched.EntryRun
import Sched.SafeLoop
import Sched.LoopInv
open Aeneas Aeneas.Std Result

/-! # A started Kernel stays started (2026-11-29)

`Kernel::settle` answers the Task `Sched::select` admits only when the
Kernel is started and not in its safe state. `Kernel::start` sets the
flag `started`; this file shows that no other function of `rsk-logic` an
entry calls writes it (`*_sk`: the flag of the state returned is the flag
of the state the function was called on), and so that a started Kernel
stays started over every item of an entry's path (`kw_started`,
`ksh_started`) and over every entry core of the linked Kernel
(`coreret_started`). Also: `settle` and the two acknowledgements keep the
safe-state flag too (`settle_flags`, `ack_stop_dma_flags`,
`ack_reinit_flags`, `kapplied_flags`), and `settle`'s answer is
`Sched::select`'s on a started Kernel not in its safe state
(`settle_sel`).

The statements are of the "if it returns" form; the chain tactic
`sk_close` follows a function's calls, as `tf_close` does in
`Sched/TotalFrame.lean`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

syntax "sk_call" : tactic
macro_rules | `(tactic| sk_call) => `(tactic| fail "no call")

/-- Registers a lemma `l : f .. = ok (.., k') → k'.started = k.started`. -/
macro "sk_reg " l:ident : command =>
  `(macro_rules | `(tactic| sk_call) => `(tactic| refine Eq.trans ($l (by assumption)) ?_))

/-- Closes `k'.started = k.started` after `peel`. -/
syntax "sk_close" : tactic
macro_rules
  | `(tactic| sk_close) => `(tactic| repeat (first
      | rfl
      | assumption
      | sk_call
      | dsimp only))

/-- `peel`, with the conditionals it leaves split by hand, each exit closed
by `sk_close`. -/
macro "sk_peel " h:ident : tactic =>
  `(tactic| (
      peel $h
      all_goals first
        | (sk_close; done)
        | (rcases ite_cases $h with ⟨_, $h⟩ | ⟨_, $h⟩ <;> peel $h <;> first
            | (sk_close; done)
            | (rcases ite_cases $h with ⟨_, $h⟩ | ⟨_, $h⟩ <;> peel $h <;> first
                | (sk_close; done)
                | (rcases ite_cases $h with ⟨_, $h⟩ | ⟨_, $h⟩ <;> peel $h <;>
                    (sk_close; done))))))

variable {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}

/-! ## The Kernel's functions, in the order of the file -/
set_option maxHeartbeats 16000000 in
theorem push_event_sk {kind : U8} {task : U8} {partition : U8} {prs : U64} {detail : U32} (h : logic.kernel.Kernel.push_event k cfg kind task partition prs detail = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.push_event at h
  sk_peel h

sk_reg push_event_sk

set_option maxHeartbeats 16000000 in
theorem record_event_sk {kind : U8} {t : U8} (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.record_event at h
  sk_peel h

sk_reg record_event_sk

set_option maxHeartbeats 16000000 in
theorem observe_sk {now : U64} (h : logic.kernel.Kernel.observe k cfg now = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.observe at h
  sk_peel h

sk_reg observe_sk

set_option maxHeartbeats 16000000 in
theorem arm_budget_sk {t : U8} (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.arm_budget at h
  sk_peel h

sk_reg arm_budget_sk

set_option maxHeartbeats 16000000 in
theorem dispatch_sk {t : U8} {preempted_cycles : U32} (h : logic.kernel.Kernel.dispatch k cfg t preempted_cycles = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.dispatch at h
  sk_peel h

sk_reg dispatch_sk

set_option maxHeartbeats 16000000 in
theorem end_mit_window_sk {t : U8} (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.end_mit_window at h
  sk_peel h

sk_reg end_mit_window_sk

set_option maxHeartbeats 16000000 in
theorem job_return_sk {elapsed_cycles : U32} (h : logic.kernel.Kernel.job_return k cfg elapsed_cycles = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.job_return at h
  sk_peel h

sk_reg job_return_sk

set_option maxHeartbeats 16000000 in
theorem svc_lock_sk {r : U8} {b : Bool} (h : logic.kernel.Kernel.svc_lock k cfg r = ok (b, k')) :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.svc_lock at h
  sk_peel h

sk_reg svc_lock_sk

set_option maxHeartbeats 16000000 in
theorem svc_unlock_sk {r : U8} {b : Bool} (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (b, k')) :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.svc_unlock at h
  sk_peel h

sk_reg svc_unlock_sk

set_option maxHeartbeats 16000000 in
theorem enter_safe_state_sk (h : logic.kernel.Kernel.enter_safe_state k cfg  = ok k') :
    k'.started = k.started := by
  have h := enter_safe_state_old h
  sk_peel h

sk_reg enter_safe_state_sk

set_option maxHeartbeats 4000000 in
theorem clear_partition_releases_loop_sk {partition : U8} {t : Usize}
    (h : logic.kernel.Kernel.clear_partition_releases_loop k cfg partition t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.clear_partition_releases_loop at h
  refine loop_inv _ (fun x => x.1.started = k.started) (fun r => r.started = k.started) ?_ ?_
    (k, t) k' rfl h
  · rintro ⟨k1, i1⟩ ⟨k2, i2⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.clear_partition_releases_loop.body at hb
    sk_peel hb
  · rintro ⟨k1, i1⟩ y hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.clear_partition_releases_loop.body at hb
    sk_peel hb

sk_reg clear_partition_releases_loop_sk

set_option maxHeartbeats 16000000 in
theorem clear_partition_releases_sk {partition : U8} (h : logic.kernel.Kernel.clear_partition_releases k cfg partition = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.clear_partition_releases at h
  sk_peel h

sk_reg clear_partition_releases_sk

set_option maxHeartbeats 16000000 in
theorem kill_at_sk {i : Usize} (h : logic.kernel.Kernel.kill_at k cfg i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.kill_at at h
  sk_peel h

sk_reg kill_at_sk

theorem kill_partition_jobs_sk {partition : U8}
    (h : logic.kernel.Kernel.kill_partition_jobs k cfg partition = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.kill_partition_jobs at h
  simp only [bind_eq_ok] at h
  obtain ⟨r, hr, h⟩ := h
  unfold logic.kernel.Kernel.kill_partition_jobs_loop at hr
  have key : r.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 = k.started := by
    refine loop_inv _ (fun x => x.1.started = k.started)
      (fun r => r.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.2.1 = k.started)
      ?_ ?_ (k, 0#usize) r rfl hr
    · rintro ⟨k1, i1⟩ ⟨k2, i2⟩ hinv hb
      dsimp only at hinv hb ⊢
      unfold logic.kernel.Kernel.kill_partition_jobs_loop.body at hb
      peel hb
      all_goals first
        | exact hinv
        | exact (kill_at_sk (by assumption)).trans hinv
    · rintro ⟨k1, i1⟩ y hinv hb
      dsimp only at hinv hb ⊢
      unfold logic.kernel.Kernel.kill_partition_jobs_loop.body at hb
      peel hb
      exact hinv
  obtain ⟨a, a1, a2, i, a3, i1, a4, a5, i2, t, s, b, l, a6, a7, a8, a9, b1, b2, i3, g⟩ := r
  dsimp only at key h
  have h := ok_inj h
  subst h
  exact key

sk_reg kill_partition_jobs_sk

set_option maxHeartbeats 16000000 in
theorem end_top_release_sk (h : logic.kernel.Kernel.end_top_release k cfg  = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.end_top_release at h
  sk_peel h

sk_reg end_top_release_sk

set_option maxHeartbeats 16000000 in
theorem end_top_sk (h : logic.kernel.Kernel.end_top k cfg  = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.end_top at h
  sk_peel h

sk_reg end_top_sk

set_option maxHeartbeats 16000000 in
theorem end_partition_jobs_sk {partition : U8} (h : logic.kernel.Kernel.end_partition_jobs k cfg partition = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.end_partition_jobs at h
  sk_peel h

sk_reg end_partition_jobs_sk

set_option maxHeartbeats 16000000 in
theorem stop_partition_sk {partition : U8} {cause : U8} (h : logic.kernel.Kernel.stop_partition k cfg partition cause = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.stop_partition at h
  sk_peel h

sk_reg stop_partition_sk

set_option maxHeartbeats 16000000 in
theorem restart_partition_sk {partition : U8} {cause : U8} (h : logic.kernel.Kernel.restart_partition k cfg partition cause = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.restart_partition at h
  sk_peel h

sk_reg restart_partition_sk

set_option maxHeartbeats 16000000 in
theorem apply_response_sk {partition : U8} {response : U8} {cause : U8} {t : U8} (h : logic.kernel.Kernel.apply_response k cfg partition response cause t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.apply_response at h
  sk_peel h

sk_reg apply_response_sk

set_option maxHeartbeats 16000000 in
theorem deadline_miss_sk {t : U8} {i : Usize} (h : logic.kernel.Kernel.deadline_miss k cfg t i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.deadline_miss at h
  sk_peel h

sk_reg deadline_miss_sk

set_option maxHeartbeats 16000000 in
theorem mit_violation_sk {t : U8} {partition : U8} {offender : U8} (h : logic.kernel.Kernel.mit_violation k cfg t partition offender = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.mit_violation at h
  sk_peel h

sk_reg mit_violation_sk

set_option maxHeartbeats 16000000 in
theorem intake_release_sk {t : U8} {source_partition : U8} {now : U64} {offender : U8} (h : logic.kernel.Kernel.intake_release k cfg t source_partition now offender = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.intake_release at h
  sk_peel h

sk_reg intake_release_sk

set_option maxHeartbeats 16000000 in
theorem intake_sk {t : U8} {source_partition : U8} {now : U64} {offender : U8} (h : logic.kernel.Kernel.intake k cfg t source_partition now offender = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.intake at h
  sk_peel h

sk_reg intake_sk

set_option maxHeartbeats 16000000 in
theorem budget_event_sk {t : U8} {i : Usize} (h : logic.kernel.Kernel.budget_event k cfg t i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.budget_event at h
  sk_peel h

sk_reg budget_event_sk

set_option maxHeartbeats 16000000 in
theorem deferred_release_sk {t : U8} {i : Usize} (h : logic.kernel.Kernel.deferred_release k cfg t i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.deferred_release at h
  sk_peel h

sk_reg deferred_release_sk

set_option maxHeartbeats 16000000 in
theorem periodic_release_sk {t : U8} {i : Usize} (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.periodic_release at h
  sk_peel h

sk_reg periodic_release_sk

set_option maxHeartbeats 16000000 in
theorem serve_slot_sk {i : Usize} (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.serve_slot at h
  sk_peel h

sk_reg serve_slot_sk

set_option maxHeartbeats 16000000 in
theorem fault_sk {kind : U8} {kernel : Bool} (h : logic.kernel.Kernel.fault k cfg kind kernel = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.fault at h
  sk_peel h

sk_reg fault_sk

set_option maxHeartbeats 16000000 in
theorem fault_of_sk {kind : U8} {t : U8} (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.fault_of at h
  sk_peel h

sk_reg fault_of_sk

set_option maxHeartbeats 16000000 in
theorem ack_reinit_sk {partition : U8} (h : logic.kernel.Kernel.ack_reinit k cfg partition = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.ack_reinit at h
  sk_peel h

sk_reg ack_reinit_sk

set_option maxHeartbeats 16000000 in
theorem ack_stop_dma_sk {partition : U8} (h : logic.kernel.Kernel.ack_stop_dma k cfg partition = ok k') :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.ack_stop_dma at h
  sk_peel h

sk_reg ack_stop_dma_sk

set_option maxHeartbeats 16000000 in
theorem settle_sk {r : Option U8 × Bool} (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) :
    k'.started = k.started := by
  unfold logic.kernel.Kernel.settle at h
  sk_peel h

sk_reg settle_sk

/-! ## The start -/

theorem start_loop_sk {t : Usize} {cfg' : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) : k'.started = k.started := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => x.1.started = k.started) (fun r => r.1.started = k.started) ?_ ?_
    (k, t) (k', cfg') rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    all_goals exact hinv
  · rintro ⟨st, c⟩ ⟨y, z⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    exact hinv

set_option maxHeartbeats 2000000 in
/-- `Kernel::start` leaves the Kernel started. -/
theorem start_started (h : logic.kernel.Kernel.start k cfg = ok k') : k'.started = true := by
  unfold logic.kernel.Kernel.start at h
  peel h
  all_goals rfl

/-! ## The safe-state flag through `settle` and the acknowledgements -/

set_option maxHeartbeats 4000000 in
theorem arm_budget_safe {t : U8} (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') :
    k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.arm_budget at h
  peel h
  all_goals rfl

set_option maxHeartbeats 16000000 in
theorem settle_flags {r : Option U8 × Bool}
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) :
    k'.started = k.started ∧ k'.safe_state = k.safe_state := by
  refine ⟨settle_sk h, ?_⟩
  unfold logic.kernel.Kernel.settle at h
  peel h
  all_goals first
    | rfl
    | exact arm_budget_safe (by assumption)

theorem ack_stop_dma_flags {partition : U8}
    (h : logic.kernel.Kernel.ack_stop_dma k cfg partition = ok k') :
    k'.started = k.started ∧ k'.safe_state = k.safe_state := by
  refine ⟨ack_stop_dma_sk h, ?_⟩
  unfold logic.kernel.Kernel.ack_stop_dma at h
  peel h
  all_goals rfl

theorem ack_reinit_flags {partition : U8}
    (h : logic.kernel.Kernel.ack_reinit k cfg partition = ok k') :
    k'.started = k.started ∧ k'.safe_state = k.safe_state := by
  refine ⟨ack_reinit_sk h, ?_⟩
  unfold logic.kernel.Kernel.ack_reinit at h
  peel h
  all_goals rfl

theorem kacks_flags (h : KAcks cfg k k') :
    k'.started = k.started ∧ k'.safe_state = k.safe_state := by
  induction h with
  | done k => exact ⟨rfl, rfl⟩
  | step k k1 k2 k' h1 h2 _ ih =>
    have e1 : k1.started = k.started ∧ k1.safe_state = k.safe_state := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact ⟨rfl, rfl⟩
      · exact ack_stop_dma_flags h
    have e2 : k2.started = k1.started ∧ k2.safe_state = k1.safe_state := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact ⟨rfl, rfl⟩
      · exact ack_reinit_flags h
    exact ⟨ih.1.trans (e2.1.trans e1.1), ih.2.trans (e2.2.trans e1.2)⟩

/-- **`apply_core`'s part keeps both flags.** -/
theorem kapplied_flags (h : KApplied cfg k k') :
    k'.started = k.started ∧ k'.safe_state = k.safe_state := by
  obtain ⟨r, k1, hs, ha⟩ := h
  have e1 := settle_flags hs
  have e2 := kacks_flags ha
  exact ⟨e2.1.trans e1.1, e2.2.trans e1.2⟩

set_option maxHeartbeats 16000000 in
/-- **`settle` answers the Task `Sched::select` admits**, on a started
Kernel that is not in its safe state. -/
theorem settle_sel {sel : Option U8} {q : Bool}
    (h : logic.kernel.Kernel.settle k cfg = ok ((sel, q), k'))
    (hsafe : k.safe_state = false) (hst : k.started = true) :
    logic.sched.Sched.select k.sched cfg = ok sel := by
  unfold logic.kernel.Kernel.settle at h
  simp only [hsafe, hst, Bool.false_eq_true, ↓reduceIte, bind_ok] at h
  peel h
  all_goals assumption

/-! ## Every item of an entry's path -/

theorem served_chain_sk (h : ServedChain cfg k k') : k'.started = k.started := by
  induction h with
  | done => rfl
  | serve k k1 k' i _ hs _ ih => exact ih.trans (serve_slot_sk hs)

/-- **A started Kernel stays started over each item of a path.** -/
theorem kw_started {cfg : logic.Config NT NR NP} {l : Lbl}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KW cfg l k k')
    (hs : k.started = true) : k'.started = true := by
  cases l with
  | start =>
    rcases h with rfl | ⟨_, h⟩
    · exact hs
    · exact start_started h
  | dispatch =>
    obtain ⟨k1, r, hd, hse⟩ := h
    rw [(settle_flags hse).1]
    rcases hd with rfl | ⟨_, t, pc, hd⟩
    · exact hs
    · rw [dispatch_sk hd]; exact hs
  | ret =>
    rcases h with rfl | ⟨_, ec, h⟩
    · exact hs
    · rw [job_return_sk h]; exact hs
  | lock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact hs
    · rw [svc_lock_sk h]; exact hs
  | unlock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact hs
    · rw [svc_unlock_sk h]; exact hs
  | intake =>
    rcases h with rfl | ⟨t, sp, now, off, k1, k2, hobs, hk2, hrel⟩
    · exact hs
    · have e2 : k2.started = k1.started := by
        rcases hk2 with rfl | ⟨sd, hd⟩
        · rfl
        · exact deadline_miss_sk hd
      rw [intake_release_sk hrel, e2, observe_sk hobs]; exact hs
  | timer =>
    obtain ⟨now, k0, hobs, h⟩ := h
    have e0 := observe_sk hobs
    rcases h with rfl | ⟨kc, hc, hch⟩
    · rw [e0]; exact hs
    · have ec : kc.started = k0.started := by
        rcases hc with rfl | ⟨t, rc, b, _, rfl⟩
        · rfl
        · rfl
      rw [served_chain_sk hch, ec, e0]; exact hs
  | fault =>
    obtain ⟨kind, kn, h⟩ := h
    rw [fault_sk h]; exact hs
  | fault_of =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact hs
    · rw [fault_of_sk h]; exact hs
  | record =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact hs
    · rw [record_event_sk h]; exact hs
  | apply => rw [(kapplied_flags h).1]; exact hs

/-- **A started Kernel stays started over a path.** -/
theorem ksh_started {cfg : logic.Config NT NR NP} {ls : List Lbl}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KSh cfg ls k k')
    (hs : k.started = true) : k'.started = true := by
  induction h with
  | nil k => exact hs
  | cons l ls k k1 k' h1 _ ih => exact ih (kw_started h1 hs)

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- **A started Kernel stays started over every entry core of the linked
Kernel.** -/
theorem coreret_started (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (h : CoreRet ki ai ti b b') (hs : b.kernel.started = true) : b'.kernel.started = true := by
  obtain ⟨_, ls, _, d⟩ := coreret_ksh (ai := ai) (ti := ti) hb h
  exact ksh_started d hs

end P18
