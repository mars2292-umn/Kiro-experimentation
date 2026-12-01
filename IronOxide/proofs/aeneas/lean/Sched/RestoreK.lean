import Sched.Restore
import Sched.Boot
open Aeneas Aeneas.Std Result

/-! # The ceiling restore over a stretch of the Kernel's run (2026-12-01)

`Sched/Restore.lean` proves `ceiling_restored` over the run of the
scheduler's functions and says what it leaves: the same for a stretch of
the run over the Kernel's functions (`Sched/KRun.lean`), one transition of
which can be several of the scheduler's. This file proves it.

- `Down`: the lock stack is no longer and the entries still there are as
  they were. A response (`RSteps`), an unlock and the end of a Job are so.
- `kstep_shape`: one transition of the Kernel's run leaves the lock stack
  `Down`, or is one granted lock. So inside a transition the lock stack
  never dips below its length at the end and grows again.
- `kstep_prefix`: no transition of the Kernel's run changes an entry of
  the lock stack that is there before it and after it.
- `KAbove`, `kabove_prefix`: along a stretch of the Kernel's run in which
  the lock stack has at least `n` entries after every transition, its
  first `n` entries stay as they were.
- `kceiling_restored`: **the System_Ceiling is restored by the matching
  unlock over the Kernel's run** (R8.2): the statement of
  `ceiling_restored` with `KReach` and `KAbove`.
- `kceiling_restored_svc`: the same with the lock and the unlock given as
  results of `Kernel::svc_lock` and `Kernel::svc_unlock`.
- `prio_pos_of_validate`, `kreach_deadlock_free_validated`: deadlock
  freedom over the Kernel's run took "every Task's Priority is positive"
  as a premise; `Config::validate` returning `true` gives it.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The lock stack is no longer, and its entries still there are as they
were. -/
def Down (s s' : logic.sched.Sched NT NR NL) : Prop :=
  s'.lock_len.val ≤ s.lock_len.val ∧ PrefixKept s s'

theorem down_refl (s : logic.sched.Sched NT NR NL) : Down s s :=
  ⟨Nat.le_refl _, prefix_refl s⟩

theorem down_eq {s s' : logic.sched.Sched NT NR NL} (h : s' = s) : Down s s' := by
  rw [h]; exact down_refl s

theorem down_trans {a b c : logic.sched.Sched NT NR NL} (h1 : Down a b) (h2 : Down b c) :
    Down a c := by
  refine ⟨Nat.le_trans h2.1 h1.1, fun p hp hpc => ?_⟩
  have hb : p < b.lock_len.val := Nat.lt_of_lt_of_le hpc h2.1
  rw [h2.2 p hb hpc, h1.2 p hp hb]

theorem down_same {s s' : logic.sched.Sched NT NR NL} (h : LockSame s' s) : Down s s' :=
  ⟨by rw [h.2.2.1], prefix_same h⟩

theorem down_unlock {s s' : logic.sched.Sched NT NR NL} {cfg : logic.Config NT NR NP} {r : U8}
    (h : logic.sched.Sched.unlock s cfg r = ok (true, s')) : Down s s' := by
  refine ⟨?_, prefix_unlock h⟩
  obtain ⟨_, _, _, _, _, hn, _⟩ := unlock_views h
  omega

theorem down_finish_top {s s' : logic.sched.Sched NT NR NL} {cfg : logic.Config NT NR NP}
    {r : Usize} (h : logic.sched.Sched.finish_top s cfg = ok (r, s')) : Down s s' := by
  refine ⟨?_, prefix_finish_top h⟩
  obtain ⟨_, _, _, _, _, _, _, _, _, hn, _⟩ := finish_top_views h
  exact hn

/-- A response leaves the lock stack `Down`. -/
theorem down_rsteps {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL}
    (h : RSteps cfg s s') : Down s s' := by
  induction h with
  | refl => exact down_refl _
  | tail _ hbc ih =>
    refine down_trans ih ?_
    cases hbc with
    | kend r hf => exact down_finish_top hf
    | kkill p hp hk => exact down_same (kill_views hk).2.2.2.2.2
    | kclear t hc => exact down_same (clear_release_views hc).2.2.2.2.2

/-- The Kernel of a state chosen by a condition between two with the same
Kernel. -/
theorem ite_k {c : Prop} [Decidable c] {a b : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (ha : a.k = k') (hb : b.k = k') :
    (if c then a else b).k = k' := by
  split <;> assumption

/-- **One transition of the Kernel's run leaves the lock stack no longer
with its remaining entries kept, or is one granted lock.** -/
theorem kstep_shape {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) :
    Down x.k.sched y.k.sched ∨
    ∃ r : U8, logic.sched.Sched.lock x.k.sched cfg r = ok (true, y.k.sched) := by
  cases hs with
  | jarrive t ht hsp => exact Or.inl (down_refl _)
  | earrive q hq hsp => exact Or.inl (down_refl _)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases periodic_release_eff hs with ⟨_, hmp⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2)
    · exact Or.inl (down_rsteps hrs)
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases intake_release_eff hs with ⟨_, hmp⟩ | ⟨s1, _, hdf, hrs⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2)
    · exact Or.inl (down_trans (down_same (defer_views hdf).2.2.2.2.2) (down_rsteps hrs))
    · exact Or.inl (down_rsteps hrs)
  | dispatch t pc c k' hk hsel hc hs =>
    exact Or.inl (down_same (start_views (dispatch_eff hs)).2.2.2.2.2.2)
  | lock hsel hk r a c k' hrun hrl hc ha hal hs => exact Or.inr ⟨r, svc_lock_eff hs⟩
  | unlock hsel hk r c k' hrun hru hc hal hs => exact Or.inl (down_unlock (svc_unlock_eff hs))
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact Or.inl (down_finish_top hf)
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact Or.inl (down_finish_top hf)
  | resp partition response cause t k' hs => exact Or.inl (down_rsteps (apply_response_r hs))
  | faulted kind kn k' hs => exact Or.inl (down_rsteps (fault_r hs))
  | faulted_of kind t k' hs => exact Or.inl (down_rsteps (fault_of_r hs))
  | bserved t i k' hs => exact Or.inl (down_rsteps (budget_event_eff hs))
  | opend i k1 k' hcode h1 hs =>
    have hr := enter_safe_state_r hs
    rw [h1] at hr
    exact Or.inl (down_rsteps hr)
  | settle r k' hs => exact Or.inl (down_eq (settle_sched hs))
  | observed now k' hs => exact Or.inl (down_eq (observe_sched hs))
  | charged t rc b hs => exact Or.inl (down_refl _)
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact Or.inl (down_refl _)
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact Or.inl (down_refl _)
  | logged kind task partition prs detail k' hs => exact Or.inl (down_eq (push_event_sched hs))
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases deferred_release_eff hs with ⟨_, hmp⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2)
    · exact Or.inl (down_rsteps hrs)
  | deadline q c t i k' hq hk hw hc hdl hs => exact Or.inl (down_rsteps (deadline_miss_eff hs))
  | plain_h q c k' hq hk hw hc hnd i hcode hs => exact Or.inl (down_eq hs)
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    rcases hcode with e | ⟨kind, t, h⟩
    · exact Or.inl (down_eq (by rw [e]))
    · exact Or.inl (down_eq (record_event_sched h))
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs => exact Or.inl (down_eq hs)
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact Or.inl (down_finish_top hs)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact Or.inl (down_trans (down_finish_top hs) (down_rsteps hrs))
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact Or.inl (down_rsteps (budget_event_eff hcode))
  | ktick hk hj => exact Or.inl (down_refl _)
  | idle hsel hk hj hd => exact Or.inl (down_refl _)
  | exec hsel hk hj hd hr hal => exact Or.inl (down_refl _)

/-- No transition of the Kernel's run changes an entry of the lock stack
that is there before it and after it. -/
theorem kstep_prefix {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) :
    PrefixKept x.k.sched y.k.sched := by
  rcases kstep_shape hs with h | ⟨r, h⟩
  · exact h.2
  · exact prefix_lock h

/-- A stretch of the Kernel's run from `a` to `b` in which the lock stack
has at least `n` entries after every transition. -/
inductive KAbove (cfg : logic.Config NT NR NP) (P : Params) (n : Nat) :
    KSt NT NR NP NL NS NE → KSt NT NR NP NL NS NE → Prop
  | refl (a : KSt NT NR NP NL NS NE) : KAbove cfg P n a a
  | tail (a b c : KSt NT NR NP NL NS NE) (h : KAbove cfg P n a b) (hs : KStep cfg P b c)
      (hn : n ≤ c.k.sched.lock_len.val) : KAbove cfg P n a c

/-- Along such a stretch the first `n` entries of the lock stack stay as
they were. -/
theorem kabove_prefix {cfg : logic.Config NT NR NP} {P : Params} {n : Nat}
    {a b : KSt NT NR NP NL NS NE}
    (h : KAbove cfg P n a b) (ha : n ≤ a.k.sched.lock_len.val) :
    n ≤ b.k.sched.lock_len.val ∧ ∀ p, p < n → lres b.k.sched p = lres a.k.sched p := by
  induction h with
  | refl => exact ⟨ha, fun _ _ => rfl⟩
  | tail b c _ hs hn ih =>
    obtain ⟨hb, hp⟩ := ih
    refine ⟨hn, fun p hpn => ?_⟩
    rw [kstep_prefix hs p (by omega) (by omega)]
    exact hp p hpn

/-- A state the Kernel's run reaches from a reached state is reached. -/
theorem kabove_reach {cfg : logic.Config NT NR NP} {P : Params} {n : Nat}
    {a b : KSt NT NR NP NL NS NE}
    (h : KAbove cfg P n a b) (ha : KReach cfg P a) : KReach cfg P b := by
  induction h with
  | refl => exact ha
  | tail b c _ hs _ ih => exact KReach.step _ _ ih hs

/-- **The System_Ceiling is restored by the matching unlock, over the run
of the Kernel's functions (R8.2).** In a state `a` the Kernel's run
reaches, a lock of Resource `r` is granted, leaving the scheduler state of
`b`. From `b` the Kernel's run goes on to `c`, the lock stack never shorter
after a transition than in `b`: entries of every kind may be taken, other
Jobs may start, lock, unlock, end, overrun or be ended by a response. In
`c` the lock stack is as long as in `b`, and an unlock is granted there.
Then the unlock is of `r`, and it leaves the System_Ceiling of `a`. -/
theorem kceiling_restored {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {a b c : KSt NT NR NP NL NS NE} {r r' : U8} {s3 : logic.sched.Sched NT NR NL}
    (ha : KReach cfg P a)
    (hlock : logic.sched.Sched.lock a.k.sched cfg r = ok (true, b.k.sched))
    (hrun : KAbove cfg P b.k.sched.lock_len.val b c)
    (hlen : c.k.sched.lock_len.val = b.k.sched.lock_len.val)
    (hunlock : logic.sched.Sched.unlock c.k.sched cfg r' = ok (true, s3)) :
    s3.ceiling.val = a.k.sched.ceiling.val ∧ r'.val = r.val := by
  obtain ⟨_, hp⟩ := kabove_prefix hrun (Nat.le_refl _)
  exact unlock_restores (reach_wf (ksim hNT ha)).ceil_is hlock hlen hp hunlock

/-- The same with the lock and the unlock as the Kernel's supervisor-call
functions return them. -/
theorem kceiling_restored_svc {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {a b c : KSt NT NR NP NL NS NE} {r r' : U8}
    {k3 : logic.kernel.Kernel NT NR NP NL NS NE}
    (ha : KReach cfg P a)
    (hlock : logic.kernel.Kernel.svc_lock a.k cfg r = ok (true, b.k))
    (hrun : KAbove cfg P b.k.sched.lock_len.val b c)
    (hlen : c.k.sched.lock_len.val = b.k.sched.lock_len.val)
    (hunlock : logic.kernel.Kernel.svc_unlock c.k cfg r' = ok (true, k3)) :
    k3.sched.ceiling.val = a.k.sched.ceiling.val ∧ r'.val = r.val :=
  kceiling_restored hNT ha (svc_lock_eff hlock) hrun hlen (svc_unlock_eff hunlock)

/-! ## Deadlock freedom from the validated configuration -/

/-- A configuration `Config::validate` accepts gives every Task a positive
Priority. -/
theorem prio_pos_of_validate {cfg : logic.Config NT NR NP}
    (hv : logic.Config.validate cfg = ok true) : ∀ k, k < NT.val → 0 < prio cfg k := by
  intro k hk
  have hl : k < cfg.tasks.val.length := by
    have := cfg.tasks.property
    omega
  have hs : cfg.tasks.val[k]? = some cfg.tasks.val[k] := List.getElem?_eq_getElem hl
  have := ((validate_ok hv).task k _ hs).1
  unfold prio
  rw [hs]
  exact this

/-- **Deadlock freedom in every state the Kernel's run reaches** (R8.5),
for a configuration the boot's validation accepted: nothing else is
assumed of the configuration. -/
theorem kreach_deadlock_free_validated {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) (hv : logic.Config.validate cfg = ok true)
    {x : KSt NT NR NP NL NS NE} (h : KReach cfg P x) :
    (∀ t, t < NT.val → rel x.k.sched t = 1 → ¬ Elig cfg x.k.sched t →
      job x.k.sched t ≠ 0 ∨ ∃ i, BlockedBy cfg x.k.sched t i) ∧
    (∀ t i, BlockedBy cfg x.k.sched t i →
      job x.k.sched (stk x.k.sched i) ≠ 0 ∧ ∀ j, ¬ BlockedBy cfg x.k.sched (stk x.k.sched i) j) :=
  kreach_deadlock_free hNT h (prio_pos_of_validate hv)

end P18
