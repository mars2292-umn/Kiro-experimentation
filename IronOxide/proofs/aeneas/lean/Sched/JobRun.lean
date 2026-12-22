import Sched.CoreCalls
import Sched.SlotsApart
import Sched.StartSafe
open Aeneas Aeneas.Std Result ControlFlow

/-! # The Kernel's calls in the entries of one Job, from boot (2026-12-15)

`Sched/FollowsJob.lean` satisfies the `Follows*` structures with the calls
of a whole Job in the relation, and `Sched/CoreCalls.lean` names the call
each entry makes. Here the calls are shown to be the ones the relation
holds, for any configuration that meets `Rel0` (what `Config::validate`
gives, with every Deadline within the operating duration) and any Task
`t0` that is periodic with offset 0, has the highest Priority and may use
the Resource.

- `RL cfg t0 n k`: the Kernel state at time 0 before slot `n` is read:
  nothing runs, and each slot from `n` on that is due is the release slot
  of a Periodic_Task whose nominal instant is 0 and that holds no Release;
  the slot of `t0` is still to come, or its Release is pending.
- `timer_rel`: `timer_event` at time 0 on it is a sequence of periodic
  Releases, each made, in the relation of the phase `rel`, and leaves the
  Release of `t0` pending.

The state `Kernel::start` leaves is `RL` at slot 0 (`start_rl`,
`Sched/JobSteps.lean`); the calls of the dispatch, the lock, the unlock and
the Job's end are in `Sched/JobCalls.lean`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The quiet calls of `apply_core` -/

theorem kacks_jg {cfg : logic.Config NT NR NP} {t0 : U8} {ph : JPh}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KAcks cfg k k') :
    GPath (CHw cfg) (JG cfg t0 ph) k k' := by
  induction h with
  | done k => exact .done _
  | step k k1 k2 k' h1 h2 _ ih =>
    have p1 : GPath (CHw cfg) (JG cfg t0 ph) k k1 := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact .done _
      · exact .one (.inner _ _ (.ack_stop _ _ p h)) (Or.inl (.ack_stop _ _ p h))
    have p2 : GPath (CHw cfg) (JG cfg t0 ph) k1 k2 := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact .done _
      · exact .one (.inner _ _ (.ack_reinit _ _ p h)) (Or.inl (.ack_reinit _ _ p h))
    exact (p1.trans p2).trans ih

theorem kapplied_jg {cfg : logic.Config NT NR NP} {t0 : U8} {ph : JPh}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KApplied cfg k k') :
    GPath (CHw cfg) (JG cfg t0 ph) k k' := by
  obtain ⟨r, k1, hs, ha⟩ := h
  exact .step _ _ _ (.inner _ _ (.settle _ _ r hs)) (Or.inl (.settle _ _ r hs)) (kacks_jg ha)

/-- What the acknowledgements leave. -/
theorem kacks_rest {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KAcks cfg k k') :
    k'.slots = k.slots ∧ k'.timing = k.timing ∧ k'.stopped = k.stopped ∧ k'.now = k.now := by
  induction h with
  | done k => exact ⟨rfl, rfl, rfl, rfl⟩
  | step k k1 k2 k' h1 h2 _ ih =>
    have e1 : k1.slots = k.slots ∧ k1.timing = k.timing ∧ k1.stopped = k.stopped ∧ k1.now = k.now := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact ⟨rfl, rfl, rfl, rfl⟩
      · unfold logic.kernel.Kernel.ack_stop_dma at h
        peel h
        exact ⟨rfl, rfl, rfl, rfl⟩
    have e2 : k2.slots = k1.slots ∧ k2.timing = k1.timing ∧ k2.stopped = k1.stopped ∧
        k2.now = k1.now := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact ⟨rfl, rfl, rfl, rfl⟩
      · unfold logic.kernel.Kernel.ack_reinit at h
        peel h
        exact ⟨rfl, rfl, rfl, rfl⟩
    obtain ⟨a1, a2, a3, a4⟩ := e1
    obtain ⟨b1, b2, b3, b4⟩ := e2
    obtain ⟨c1, c2, c3, c4⟩ := ih
    exact ⟨c1.trans (b1.trans a1), c2.trans (b2.trans a2), c3.trans (b3.trans a3),
      c4.trans (b4.trans a4)⟩

/-- `settle` with no Job in progress leaves the Kernel as it is. -/
theorem settle_idle {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {r : Option U8 × Bool}
    (hd : k.sched.depth.val = 0) (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : k' = k := by
  have hd0 : k.sched.depth = 0#usize := by scalar_tac
  unfold logic.kernel.Kernel.settle at h
  simp only [hd0, ↓reduceIte, bind_eq_ok] at h
  peel h
  all_goals rfl

/-! ## The state before a slot is read -/

/-- What is asked of the configuration. -/
structure Rel0 (cfg : logic.Config NT NR NP) : Prop where
  nt : NT.val ≤ 255
  apart : SlotsApart cfg
  sc : 2 ≤ cfg.slot_count.val
  od : 0 < cfg.operating_duration.val
  task : ∀ (u : Nat) (tc : logic.TaskCfg), cfg.tasks.val[u]? = some tc →
    tc.kind = logic.KIND_PERIODIC →
    0 < tc.period.val ∧ 0 < tc.deadline.val ∧ tc.deadline.val ≤ cfg.operating_duration.val ∧
    rslot cfg u < cfg.slot_count.val - 2

/-- Task `u` is periodic. -/
def IsPer (cfg : logic.Config NT NR NP) (u : Nat) : Prop :=
  ∃ tc, cfg.tasks.val[u]? = some tc ∧ tc.kind = logic.KIND_PERIODIC

theorem IsPer.needs {cfg : logic.Config NT NR NP} {u : Nat} (h : IsPer cfg u) : needsRel cfg u := by
  obtain ⟨tc, h1, h2⟩ := h
  exact ⟨tc, h1, Or.inl h2⟩

/-- Slot `i` is armed for an instant not after `n`. -/
def Due (sl : logic.time.Slots NS) (n i : Nat) : Prop :=
  i < NS.val ∧ (slotAt sl i).armed = true ∧ (slotAt sl i).at.val ≤ n

/-- Nothing runs, at time 0. -/
structure Idle0 (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop where
  now : k.now.val = 0
  safe : k.safe_state = false
  stop : k.stopped = Array.repeat NP false
  dep : k.sched.depth.val = 0
  len : k.sched.lock_len.val = 0
  ceil : k.sched.ceiling.val = 0
  job : ∀ u, u < NT.val → job k.sched u = 0

/-- The Kernel state before slot `n` is read. -/
structure RL (cfg : logic.Config NT NR NP) (t0 : Nat) (n : Nat)
    (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop where
  idle : Idle0 k
  due : ∀ i, n ≤ i → Due k.slots 0 i → (slotAt k.slots i).kind = logic.time.SLOT_RELEASE ∧
    (slotAt k.slots i).task.val < NT.val ∧ rslot cfg (slotAt k.slots i).task.val = i ∧
    IsPer cfg (slotAt k.slots i).task.val ∧ nomOf k (slotAt k.slots i).task.val = 0 ∧
    rel k.sched (slotAt k.slots i).task.val = 0
  mine : rel k.sched t0 = 1 ∨ (n ≤ rslot cfg t0 ∧ Due k.slots 0 (rslot cfg t0))

/-- `advance_periodic`: the nominal instants of the other Tasks are as they
were, and the instant it returns is the Task's nominal instant and one
period. -/
theorem advance_next {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP}
    {t : U8} {o : Option U64}
    (h : logic.time.Timing.advance_periodic tm cfg t = ok (o, tm')) :
    (∀ u, u ≠ t.val → tm'.nominal.val[u]! = tm.nominal.val[u]!) ∧
    ∀ n, o = some n → ∃ tc, cfg.tasks.val[t.val]? = some tc ∧
      n.val = (tm.nominal.val[t.val]!).val + tc.period.val := by
  unfold logic.time.Timing.advance_periodic at h
  simp only [lift, bind_ok, bind_eq_ok] at h
  obtain ⟨tc, htc, n, hn, h⟩ := h
  obtain ⟨_, htc⟩ := index_ok' htc
  obtain ⟨_, hn'⟩ := index_ok hn
  rw [U8.cast_Usize_val_eq] at htc hn'
  rw [← hn']
  cases hadd : U64.checked_add n tc.period with
  | none =>
    rw [hadd] at h
    simp only at h
    have h := ok_inj h
    injection h with h1 h2
    subst h1; subst h2
    exact ⟨fun _ _ => rfl, fun n hn => by cases hn⟩
  | some next =>
    rw [hadd] at h
    simp only at h
    have hnext : next.val = n.val + tc.period.val := by
      have := U64.checked_add_bv_spec n tc.period
      rw [hadd] at this
      simp only at this
      scalar_tac
    have stay : ∀ (o : Option U64), (none, tm) = (o, tm') →
        (∀ u, u ≠ t.val → tm'.nominal.val[u]! = tm.nominal.val[u]!) ∧
        ∀ m, o = some m → ∃ tc, cfg.tasks.val[t.val]? = some tc ∧
          m.val = n.val + tc.period.val := by
      intro o h
      injection h with h1 h2
      subst h1; subst h2
      exact ⟨fun _ _ => rfl, fun n hn => by cases hn⟩
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨i3, hi3, h⟩ := h
      split at h
      · exact stay _ (ok_inj h)
      · simp only [bind_eq_ok] at h
        obtain ⟨i5, hi5, i6, hi6, a, ha, a1, ha1, h⟩ := h
        have h := ok_inj h
        injection h with h1 h2
        subst h1; subst h2
        obtain ⟨hb1, rfl⟩ := update_ok ha1
        refine ⟨fun u hu => ?_, fun n hn => ⟨tc, htc, ?_⟩⟩
        · dsimp only
          rw [get_set _ _ _ _ hb1, U8.cast_Usize_val_eq, ite_eq_right hu]
        · cases hn; exact hnext
    · exact stay _ (ok_inj h)

set_option maxHeartbeats 8000000 in
/-- **One periodic Release at time 0**, with what it leaves in the slots:
the release slot and the deadline slot of the Task are not due, the others
are as they were. -/
theorem release_at0 {cfg : logic.Config NT NR NP} (hc : Rel0 cfg)
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {t : U8} {i : Usize} (hi : Idle0 k)
    (hp : IsPer cfg t.val) (hn : nomOf k t.val = 0) (hr : rel k.sched t.val = 0)
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') :
    logic.sched.Sched.make_pending k.sched cfg t = ok k'.sched ∧ k'.now = k.now ∧
    k'.safe_state = k.safe_state ∧ k'.stopped = k.stopped ∧
    (∀ j, j ≠ i.val → j ≠ dslot cfg t.val → slotAt k'.slots j = slotAt k.slots j) ∧
    ¬ Due k'.slots 0 i.val ∧ ¬ Due k'.slots 0 (dslot cfg t.val) ∧
    ∀ w, w ≠ t.val → nomOf k' w = nomOf k w := by
  obtain ⟨tc0, htc0, hkind⟩ := hp
  obtain ⟨hper, hdl, hdo, _⟩ := hc.task _ _ htc0 hkind
  have htc : ∀ tc, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc → tc = tc0 := by
    intro tc h
    obtain ⟨_, h⟩ := index_ok' h
    rw [U8.cast_Usize_val_eq, htc0] at h
    exact (Option.some.inj h).symm
  have hnom : ∀ n, k.timing.nominal.index_usize (UScalar.cast .Usize t) = ok n → n.val = 0 := by
    intro n h
    obtain ⟨_, rfl⟩ := index_ok h
    rw [U8.cast_Usize_val_eq]; exact hn
  have hjob : ∀ j, k.sched.job.index_usize (UScalar.cast .Usize t) = ok j → j = logic.sched.JOB_NONE := by
    intro j h
    obtain ⟨hlt, rfl⟩ := index_ok h
    rw [U8.cast_Usize_val_eq] at hlt ⊢
    have := hi.job t.val hlt
    apply UScalar.eq_of_val_eq
    rw [job_none]
    exact this
  have hmp := periodic_release_made h
    (fun tc h => by rw [htc tc h]; exact hkind)
    (fun tc b _ hb => by
      rw [hi.stop] at hb
      obtain ⟨hlt, rfl⟩ := index_ok hb
      exact repeat_get _ _ _ hlt)
    (fun tc n d h1 h2 h3 => by
      have := htc tc h1; subst this
      have := hnom n h2
      have := u64_add_ok h3
      scalar_tac)
    hr hi.safe
  refine ⟨hmp, ?_⟩
  have kper : (logic.KIND_PERIODIC != logic.KIND_PERIODIC) = false := by simp
  have kjob : ¬ (logic.sched.JOB_NONE = logic.sched.JOB_RUNNING) := by
    rw [job_none, job_running]; decide
  unfold logic.kernel.Kernel.periodic_release at h
  simp only [lift, bind_ok, bind_eq_ok] at h
  obtain ⟨tc, h1, nom, h2, tc1, h3, h⟩ := h
  cases htc tc h1
  cases htc tc1 h3
  have hnom0 := hnom nom h2
  simp only [hkind, kper, Bool.false_eq_true, ↓reduceIte, bind_eq_ok] at h
  obtain ⟨tc2, h4, d, h5, b, h6, k1, hk1, p, h7, h⟩ := h
  cases htc tc2 h4
  have hdv := u64_add_ok h5
  have hb0 : b = false := by
    rw [hi.stop] at h6
    obtain ⟨hlt, rfl⟩ := index_ok h6
    exact repeat_get _ _ _ hlt
  have hle : d ≤ cfg.operating_duration := by scalar_tac
  subst hb0
  simp only [Bool.false_eq_true, hle, ↓reduceIte, bind_eq_ok] at hk1
  obtain ⟨r, hr1, hk1⟩ := hk1
  have hr0 : r = logic.sched.REL_NONE := by
    have := rel_of_index hr1
    rw [hr] at this
    apply UScalar.eq_of_val_eq
    rw [rel_none, ← this]; rfl
  subst hr0
  simp only [hi.safe, Bool.false_eq_true, ↓reduceIte, bind_eq_ok] at hk1
  obtain ⟨j, hj1, k2, hk2, s, hs, t1, ht1, tc3, h8, dl, h9, ds, h10, s1, hs1, hk1⟩ := hk1
  cases hjob j hj1
  cases htc tc3 h8
  simp only [kjob, ↓reduceIte] at hk2
  cases ok_inj hk2
  cases ok_inj hk1
  have hdlv := u64_add_ok h9
  obtain ⟨_, hds⟩ := index_ok h10
  rw [U8.cast_Usize_val_eq] at hds
  have hdsl : (UScalar.cast .Usize ds : Usize).val = dslot cfg t.val := by
    rw [U8.cast_Usize_val_eq, hds]; rfl
  have hap := hc.apart.own t.val (make_pending_ok hs).1
  have hrd := (hap.2 ⟨tc0, htc0, Or.inl hkind⟩).2.1
  have hnk : t1.nominal = k.timing.nominal := by
    unfold logic.time.Timing.periodic_due at ht1
    peel ht1
    rfl
  obtain ⟨o, tm'⟩ := p
  obtain ⟨hkeep, hnext⟩ := advance_next h7
  dsimp only at h hnext hkeep
  rw [hnk] at hkeep
  have hds1 := arm_at hs1
  rw [hdsl] at hds1
  cases o with
  | none =>
    simp only [Aeneas.Std.uncurry, bind_eq_ok] at h
    obtain ⟨s2, hs2, h⟩ := h
    cases ok_inj h
    have hs2 := disarm_at hs2
    refine ⟨rfl, rfl, rfl, fun j hj1 hj2 => ?_, ?_, ?_,
      fun w hw => congrArg UScalar.val (hkeep w hw)⟩
    · dsimp only
      rw [(hs2 j).2, ite_eq_right hj1, (hds1 j).2, ite_eq_right hj2]
    · rintro ⟨_, ha, _⟩
      dsimp only at ha
      rw [(hs2 i.val).2] at ha
      simp at ha
    · rintro ⟨_, ha, hat⟩
      dsimp only at ha hat
      rw [(hs2 _).2] at ha hat
      split at ha
      · simp at ha
      · rename_i e
        rw [ite_eq_right e, (hds1 _).2, ite_eq_left rfl] at hat
        dsimp only at hat
        omega
  | some next =>
    simp only [Aeneas.Std.uncurry, bind_eq_ok] at h
    obtain ⟨s2, hs2, h⟩ := h
    cases ok_inj h
    have hs2 := arm_at hs2
    obtain ⟨tc4, h11, hnv⟩ := hnext next rfl
    rw [htc0] at h11
    cases h11
    have hnx : 0 < next.val := by omega
    refine ⟨rfl, rfl, rfl, fun j hj1 hj2 => ?_, ?_, ?_,
      fun w hw => congrArg UScalar.val (hkeep w hw)⟩
    · dsimp only
      rw [(hs2 j).2, ite_eq_right hj1, (hds1 j).2, ite_eq_right hj2]
    · rintro ⟨_, ha, hat⟩
      dsimp only at hat
      rw [(hs2 i.val).2, ite_eq_left rfl] at hat
      dsimp only at hat
      omega
    · rintro ⟨_, ha, hat⟩
      dsimp only at hat
      rw [(hs2 _).2] at hat
      split at hat
      · dsimp only at hat; omega
      · rw [(hds1 _).2, ite_eq_left rfl] at hat
        dsimp only at hat
        omega

theorem le_zero {a b : U64} (h : b.val = 0) : a ≤ b ↔ a.val ≤ 0 := by
  constructor <;> intro _ <;> scalar_tac

theorem release_kind : logic.time.SLOT_RELEASE ≠ logic.time.SLOT_DEFER ∧
    logic.time.SLOT_RELEASE ≠ logic.time.SLOT_DEADLINE ∧
    logic.time.SLOT_RELEASE ≠ logic.time.SLOT_BUDGET ∧
    logic.time.SLOT_RELEASE ≠ logic.time.SLOT_END := by
  simp [logic.time.SLOT_RELEASE, logic.time.SLOT_DEFER, logic.time.SLOT_DEADLINE,
    logic.time.SLOT_BUDGET, logic.time.SLOT_END]

/-- One due slot served. -/
theorem serve_at0 {cfg : logic.Config NT NR NP} (hc : Rel0 cfg) {t0 : U8}
    (ht : t0.val < NT.val) (ht0 : IsPer cfg t0.val)
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {i : Usize}
    (hk : RL cfg t0.val i.val k) (hdue : Due k.slots 0 i.val)
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') :
    GPath (CHw cfg) (JG cfg t0 .rel) k k' ∧ RL cfg t0.val (i.val + 1) k' := by
  obtain ⟨hkd, hlt, hrs, hper, hnom, hrel⟩ := hk.due i.val (Nat.le_refl _) hdue
  have hsd : SlotDue k i := ⟨hdue.1, hdue.2.1, by
    have := hdue.2.2
    have := hk.idle.now
    show (slotAt k.slots i.val).at.val ≤ _
    omega⟩
  have hpr : logic.kernel.Kernel.periodic_release k cfg (slotAt k.slots i.val).task i = ok k' := by
    cases serve_slot_cases h with
    | release _ h => exact h
    | defer hk2 _ => exact absurd (hkd.symm.trans hk2) release_kind.1
    | deadline hk2 _ => exact absurd (hkd.symm.trans hk2) release_kind.2.1
    | budget hk2 _ => exact absurd (hkd.symm.trans hk2) release_kind.2.2.1
    | opend hk2 _ => exact absurd (hkd.symm.trans hk2) release_kind.2.2.2
    | quiet hk2 _ _ =>
      rcases hk2 with hk2 | hk2
      · exact absurd (hkd.symm.trans hk2) release_kind.2.1
      · exact absurd (hkd.symm.trans hk2) release_kind.2.2.1
    | kept _ hk2 _ => exact absurd hkd (hk2 hlt).1
  generalize hu : (slotAt k.slots i.val).task = u at *
  obtain ⟨hm, e1, e2, e3, hsl, hd1, hd2, hno⟩ := release_at0 hc hk.idle hper hnom hrel hpr
  refine ⟨.one (.inner _ _ (.served _ _ i hsd h)) (Or.inr ⟨u, i, hrel, hpr, hm⟩), ?_⟩
  obtain ⟨hult, hsc⟩ := make_pending_ok hm
  have hrl : ∀ w, rel k'.sched w = if w = u.val then 1 else rel k.sched w := by
    intro w
    rw [hsc]
    unfold rel
    dsimp only
    rw [get_set _ _ _ _ (by rw [U8.cast_Usize_val_eq]; exact hult), U8.cast_Usize_val_eq, rel_pending]
    split <;> rfl
  have hold : ∀ j, Due k'.slots 0 j → j ≠ i.val ∧ Due k.slots 0 j ∧
      slotAt k'.slots j = slotAt k.slots j := by
    intro j hj
    have n1 : j ≠ i.val := fun e => hd1 (e ▸ hj)
    have n2 : j ≠ dslot cfg u.val := fun e => hd2 (e ▸ hj)
    have e := hsl j n1 n2
    refine ⟨n1, ?_, e⟩
    unfold Due at hj ⊢
    rw [e] at hj
    exact hj
  refine ⟨⟨by rw [e1]; exact hk.idle.now, by rw [e2]; exact hk.idle.safe,
    by rw [e3]; exact hk.idle.stop, by rw [hsc]; exact hk.idle.dep,
    by rw [hsc]; exact hk.idle.len, by rw [hsc]; exact hk.idle.ceil,
    by rw [hsc]; exact hk.idle.job⟩, fun j hj hjd => ?_, ?_⟩
  · obtain ⟨n1, hjd', e⟩ := hold j hjd
    rw [e]
    obtain ⟨g1, g2, g3, g4, g5, g6⟩ := hk.due j (by omega) hjd'
    have hne : (slotAt k.slots j).task.val ≠ u.val := by
      intro e
      rw [e] at g3
      omega
    exact ⟨g1, g2, g3, g4, by rw [hno _ hne]; exact g5, by rw [hrl, ite_eq_right hne]; exact g6⟩
  · by_cases e : t0.val = u.val
    · left; rw [hrl, ite_eq_left e]
    · rcases hk.mine with h1 | ⟨h1, h2⟩
      · left; rw [hrl, ite_eq_right e]; exact h1
      · right
        have hd := (hc.apart.apart t0.val u.val ht hlt e).2.2.2 (hc.apart.own t0.val ht |>.2 ht0.needs).1
        rw [hrs] at hd
        refine ⟨by omega, ?_⟩
        unfold Due at h2 ⊢
        rw [hsl _ hd.2.2 hd.1]
        exact h2

theorem loop0_at0 {cfg : logic.Config NT NR NP} {t0 : Nat}
    {k : logic.kernel.Kernel NT NR NP NL NS NE} (hk : RL cfg t0 0 k)
    {r : logic.kernel.Kernel NT NR NP NL NS NE × logic.Config NT NR NP}
    (h : logic.kernel.Kernel.timer_event_loop0 k cfg 0#usize = ok r) : r = (k, cfg) := by
  unfold logic.kernel.Kernel.timer_event_loop0 at h
  refine loop_inv _ (fun x => x.1 = k) (fun r => r = (k, cfg)) ?_ ?_ (k, 0#usize) r rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hi hb
    dsimp only at hi hb ⊢
    subst hi
    unfold logic.kernel.Kernel.timer_event_loop0.body at hb
    split at hb
    · simp only [bind_eq_ok, lift, bind_ok] at hb
      obtain ⟨i, hi, sl, hsl, k1, hk1, t1, ht1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
      obtain ⟨hlt, hsl⟩ := index_ok hsl
      by_cases ha : sl.armed = true
      · by_cases hkd : sl.kind = logic.time.SLOT_DEADLINE
        · by_cases hat : sl.at ≤ st.now
          · exfalso
            have e : slotAt st.slots (UScalar.cast .Usize i : Usize).val = sl := hsl.symm
            have := (hk.due _ (Nat.zero_le _) ⟨hlt, by rw [e]; exact ha, by
              rw [e]
              exact (le_zero hk.idle.now).mp hat⟩).1
            rw [e, hkd] at this
            exact release_kind.2.1 this.symm
          · simp only [ha, hkd, hat, ↓reduceIte] at hk1
            exact (ok_inj hk1).symm
        · simp only [ha, hkd, ↓reduceIte] at hk1
          exact (ok_inj hk1).symm
      · simp only [ha, Bool.false_eq_true, ↓reduceIte] at hk1
        exact (ok_inj hk1).symm
    · have hb := ok_inj hb
      cases hb
  · rintro ⟨st, c⟩ y hi hb
    dsimp only at hi hb ⊢
    subst hi
    unfold logic.kernel.Kernel.timer_event_loop0.body at hb
    split at hb
    · simp only [bind_eq_ok, lift, bind_ok] at hb
      obtain ⟨i, hi, sl, hsl, k1, hk1, t1, ht1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
    · have hb := ok_inj hb
      cases hb
      rfl

theorem loop1_at0 {cfg : logic.Config NT NR NP} (hc : Rel0 cfg) {t0 : U8}
    (ht : t0.val < NT.val) (ht0 : IsPer cfg t0.val)
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (hk : RL cfg t0.val 0 k)
    (h : logic.kernel.Kernel.timer_event_loop1 k cfg 0#usize = ok k') :
    GPath (CHw cfg) (JG cfg t0 .rel) k k' ∧ RL cfg t0.val NS.val k' := by
  unfold logic.kernel.Kernel.timer_event_loop1 at h
  refine loop_inv _ (fun x => GPath (CHw cfg) (JG cfg t0 .rel) k x.1 ∧ RL cfg t0.val x.2.val x.1)
    (fun r => GPath (CHw cfg) (JG cfg t0 .rel) k r ∧ RL cfg t0.val NS.val r) ?_ ?_
    (k, 0#usize) k' ⟨.done _, hk⟩ h
  · rintro ⟨st, i⟩ ⟨st', i'⟩ ⟨hp, hi⟩ hb
    dsimp only at hp hi hb ⊢
    unfold logic.kernel.Kernel.timer_event_loop1.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨sl, hsl, k1, hk1, i1, hi1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
      obtain ⟨hlt, hsl⟩ := index_ok hsl
      have e : slotAt st.slots i.val = sl := hsl.symm
      have hi1 : i'.val = i.val + 1 := usize_add_ok hi1
      have skip : ¬ Due st.slots 0 i.val → st = st' →
          GPath (CHw cfg) (JG cfg t0 .rel) k st' ∧ RL cfg t0.val i'.val st' := by
        intro hnd hst
        subst hst
        refine ⟨hp, hi.idle, fun j hj hd => hi.due j (by omega) hd, ?_⟩
        rcases hi.mine with h1 | ⟨h1, h2⟩
        · exact Or.inl h1
        · refine Or.inr ⟨?_, h2⟩
          have : rslot cfg t0.val ≠ i.val := fun e => hnd (e ▸ h2)
          omega
      by_cases ha : sl.armed = true
      · by_cases hat : sl.at ≤ st.now
        · simp only [ha, hat, ↓reduceIte] at hk1
          obtain ⟨p2, hr⟩ := serve_at0 hc ht ht0 hi ⟨hlt, by rw [e]; exact ha, by
            rw [e]
            exact (le_zero hi.idle.now).mp hat⟩ hk1
          rw [hi1]
          exact ⟨hp.trans p2, hr⟩
        · simp only [ha, hat, ↓reduceIte] at hk1
          refine skip (fun hd => hat ?_) (ok_inj hk1)
          have := hd.2.2
          rw [e] at this
          exact (le_zero hi.idle.now).mpr this
      · simp only [ha, Bool.false_eq_true, ↓reduceIte] at hk1
        exact skip (fun hd => ha (by rw [← e]; exact hd.2.1)) (ok_inj hk1)
    · have hb := ok_inj hb
      cases hb
  · rintro ⟨st, i⟩ y ⟨hp, hi⟩ hb
    dsimp only at hp hi hb ⊢
    unfold logic.kernel.Kernel.timer_event_loop1.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨sl, hsl, k1, hk1, i1, hi1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
    · rename_i hge
      have hb := ok_inj hb
      cases hb
      refine ⟨hp, hi.idle, fun j hj hd => absurd hd.1 (by omega), ?_⟩
      rcases hi.mine with h1 | ⟨h1, h2⟩
      · exact Or.inl h1
      · exact absurd h2.1 (by scalar_tac)

/-- **`timer_event` at time 0**: a sequence of made periodic Releases, and
the Release of `t0` is pending after it. -/
theorem timer_rel {cfg : logic.Config NT NR NP} (hc : Rel0 cfg) {t0 : U8}
    (ht : t0.val < NT.val) (ht0 : IsPer cfg t0.val)
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {now : U64} {rc : U32} (hn : now.val = 0)
    (hk : RL cfg t0.val 0 k) (h : logic.kernel.Kernel.timer_event k cfg now rc = ok k') :
    GPath (CHw cfg) (JG cfg t0 .rel) k k' ∧ Idle0 k' ∧ rel k'.sched t0.val = 1 := by
  have hd : ¬ k.sched.depth > 0#usize := by
    have := hk.idle.dep
    scalar_tac
  unfold logic.kernel.Kernel.timer_event at h
  simp only [bind_eq_ok] at h
  obtain ⟨k1, ho, h⟩ := h
  have e : k1 = k := by
    unfold logic.kernel.Kernel.observe at ho
    have : ¬ now > k.now := by scalar_tac
    simp only [this, ↓reduceIte] at ho
    exact (ok_inj ho).symm
  subst e
  split at h
  · rename_i hs
    rw [hk.idle.safe] at hs
    cases hs
  simp only [bind_ok, bind_eq_ok, Aeneas.Std.uncurry] at h
  obtain ⟨r, hl0, hl1⟩ := h
  have e0 := loop0_at0 hk hl0
  subst e0
  obtain ⟨hp, hr⟩ := loop1_at0 hc ht ht0 hk hl1
  refine ⟨hp, hr.idle, ?_⟩
  rcases hr.mine with h1 | ⟨h1, h2⟩
  · exact h1
  · exact absurd h2.1 (by omega)

end P18
