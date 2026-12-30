import Sched.JobSteps
open Aeneas Aeneas.Std Result ControlFlow

/-! # The dispatch, the lock, the unlock and the Job's end (2026-12-15)

`disp_calls`, `lock_calls`, `unlock_calls`, `end_calls`: what the linked Kernel does in the four
entries after the timer's, for any configuration in which `t0` has the
highest Priority and may use the Resource. Each is a sequence of calls in
the relation of its phase, and leaves the state the next entry needs
(`Top1`). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `t0` has a Priority of its own, above every other Task's. -/
structure Highest (cfg : logic.Config NT NR NP) (t0 : Nat) : Prop where
  lt : t0 < NT.val
  pos : 0 < prio cfg t0
  top : ∀ u, u < NT.val → u ≠ t0 → prio cfg u < prio cfg t0

/-- The Job of `t0` runs, alone, on a started Kernel not in its safe
state. -/
structure Top1 (t0 : U8) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop where
  st : k.started = true
  safe : k.safe_state = false
  dep : k.sched.depth.val = 1
  top : stk k.sched 0 = t0.val

section
variable {cfg : logic.Config NT NR NP} {t0 : U8}

/-- With the Task of the highest Priority on top no Task is selected. -/
theorem top1_select (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {s : logic.sched.Sched NT NR NL} (hd : s.depth.val = 1) (ht : stk s 0 = t0.val) :
    logic.sched.Sched.select s cfg = ok none := by
  have hlt := hh.lt
  obtain ⟨o, ho⟩ := select_returns s cfg (by omega)
    (fun p hp => by rw [show p = 0 by omega, ht]; exact hlt) hNT
  cases o with
  | none => exact ho
  | some t =>
    exfalso
    obtain ⟨hlt', _, _, _, h⟩ := elig_views.mp (select_srp hNT ho).1
    rw [hd] at h
    simp only [Nat.sub_self, ht] at h
    by_cases e : t.val = t0.val
    · rw [e] at h; omega
    · have := hh.top t.val hlt' e; omega

/-- With nothing running the pending Task of the highest Priority is
selected. -/
theorem idle0_select (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {k : logic.kernel.Kernel NT NR NP NL NS NE} (hi : Idle0 k) (hr : rel k.sched t0.val = 1) :
    Elig cfg k.sched t0.val ∧ logic.sched.Sched.select k.sched cfg = ok (some t0) := by
  have hel : Elig cfg k.sched t0.val := elig_views.mpr
    ⟨hh.lt, hr, hi.job _ hh.lt, by rw [hi.ceil]; exact hh.pos, Or.inl hi.dep⟩
  refine ⟨hel, ?_⟩
  obtain ⟨o, ho⟩ := select_returns k.sched cfg (by rw [hi.dep]; omega)
    (fun p hp => absurd hp (by rw [hi.dep]; omega)) hNT
  cases o with
  | none =>
    exact absurd hel (select_none hNT ho (fun u hu hj => absurd (hi.job u hu) hj) _)
  | some t =>
    obtain ⟨he, hmax, _⟩ := select_srp hNT ho
    obtain ⟨hlt, _⟩ := elig_views.mp he
    have h1 := hmax t0.val hh.lt hr
    have e : t = t0 := by
      apply UScalar.eq_of_val_eq
      by_contra e
      have := hh.top t.val hlt e
      omega
    rw [ho, e]

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}

theorem bound_eligible (hb : IsBoundT ki) {b : arch.bound.Bound NT NR NP NL NS NE}
    (hc : b.cfg = cfg) (hh : Highest cfg t0.val) (hd : b.kernel.sched.depth.val = 0)
    (he : Elig cfg b.kernel.sched t0.val) :
    ki.eligible b t0 = ok true := by
  subst hc
  rw [hb.eligible]
  have ht : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.eligible b t0 ⦃ _ => True ⦄ := by
    have hlt := hh.lt
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.eligible
    simp only [lift, bind_ok]
    split
    · exact (WP.spec_ok _).mpr trivial
    · have hlr : t0.val < b.kernel.sched.release.val.length := by
        have := b.kernel.sched.release.property; omega
      have hlj : t0.val < b.kernel.sched.job.val.length := by
        have := b.kernel.sched.job.property; omega
      have hlc : t0.val < b.cfg.tasks.val.length := by
        have := b.cfg.tasks.property; omega
      step as ⟨ tc, htc ⟩
      step as ⟨ i3, hi3 ⟩
      split
      · step as ⟨ i5, hi5 ⟩
        split
        · split
          · split
            · simp
            · rename_i h0; exact absurd (by scalar_tac) h0
          · simp
        · exact (WP.spec_ok _).mpr trivial
      · exact (WP.spec_ok _).mpr trivial
  obtain ⟨e, h, _⟩ := spec_returns ht
  rw [h, (eligible_ok (matches_self b) h).mpr he]

/-- **The dispatch**: the linked `dispatch` of `t0` is `Kernel::dispatch`
of the Task `Sched::select` returns, then `settle`. -/
theorem disp_calls (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {b b1 : arch.bound.Bound NT NR NP NL NS NE} {pc : U32} (hc : b.cfg = cfg)
    (hst : b.kernel.started = true) (hi : Idle0 b.kernel) (hr : rel b.kernel.sched t0.val = 1)
    (h : ki.dispatch b t0 pc = ok b1) :
    (∃ k1, logic.kernel.Kernel.dispatch b.kernel cfg t0 pc = ok k1 ∧
      JG cfg t0 .disp b.kernel k1 ∧ GPath (CHw cfg) (JG cfg t0 .disp) k1 b1.kernel) ∧
    GPath (CHw cfg) (JG cfg t0 .disp) b.kernel b1.kernel ∧
    Top1 t0 b1.kernel ∧ b1.kernel.sched.lock_len.val = 0 ∧ b1.cfg = cfg := by
  subst hc
  obtain ⟨hel, hsel⟩ := idle0_select hNT hh hi hr
  have he := bound_eligible hb rfl hh hi.dep hel
  rw [hb.eligible] at he
  rw [hb.dispatch] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch at h
  simp only [hst, he, bind_ok, ↓reduceIte, bind_eq_ok] at h
  obtain ⟨k1, hk, ⟨r, k2⟩, hs, h⟩ := h
  have h := ok_inj h; subst h
  have g1 : JG b.cfg t0 .disp b.kernel k1 := Or.inr ⟨pc, hi.dep, hsel, hk⟩
  have p2 : GPath (CHw b.cfg) (JG b.cfg t0 .disp) k1 k2 :=
    .one (.inner _ _ (.settle _ _ r hs)) (Or.inl (.settle _ _ r hs))
  obtain ⟨e1, e2, e3⟩ := stk_start (dispatch_eff hk)
  have es := settle_sched hs
  have ef := settle_flags hs
  refine ⟨⟨k1, hk, g1, p2⟩, .step _ _ _ (.dispatch _ _ t0 pc hst hsel hk) g1 p2,
    ⟨?_, ?_, ?_, ?_⟩, ?_, rfl⟩
  · dsimp only; rw [ef.1, dispatch_sk hk]; exact hst
  · dsimp only; rw [ef.2, dispatch_safe hk]; exact hi.safe
  · dsimp only; rw [es, e1, hi.dep]
  · dsimp only; rw [es]; rw [hi.dep] at e2; exact e2
  · dsimp only; rw [es, e3]; exact hi.len

/-- The depth changes in the dispatch. -/
theorem disp_depth (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {b b1 : arch.bound.Bound NT NR NP NL NS NE} {pc : U32} (hc : b.cfg = cfg)
    (hst : b.kernel.started = true) (hi : Idle0 b.kernel) (hr : rel b.kernel.sched t0.val = 1)
    (h : ki.dispatch b t0 pc = ok b1) {d1 d2 : Usize} (h1 : ki.depth b = ok d1)
    (h2 : ki.depth b1 = ok d2) : d2 ≠ d1 := by
  obtain ⟨_, _, ht, _, _⟩ := disp_calls hb hNT hh hc hst hi hr h
  rw [hb.depth] at h1 h2
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.depth at h1 h2
  have := ht.dep
  have := hi.dep
  have h1 := ok_inj h1
  have h2 := ok_inj h2
  subst h1; subst h2
  intro e
  have e := congrArg UScalar.val e
  scalar_tac

/-- The flags and the stack are kept by `apply_core`. -/
theorem top1_applied {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (ht : Top1 t0 k)
    (h : KApplied cfg k k') : Top1 t0 k' := by
  have hf := kapplied_flags h
  have hs := kapplied_sched h
  exact ⟨by rw [hf.1]; exact ht.st, by rw [hf.2]; exact ht.safe, by rw [hs]; exact ht.dep,
    by rw [hs]; exact ht.top⟩

/-- **The lock**: of a Resource the Task may use, with none held, it is
granted; and the `apply_core` after it (since 2026-12-29; the audit of
2026-12-22, H4). -/
theorem lock_calls (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {b b1 b2 : arch.bound.Bound NT NR NP NL NS NE} {r : U8} {v : Bool} {a : Array Bool NR}
    (hc : b.cfg = cfg) (hNL : 0 < NL.val) (hrn : r.val < NR.val)
    (ha : cfg.access.val[t0.val]? = some a) (har : a.val[r.val]! = true)
    (ht : Top1 t0 b.kernel) (hl : b.kernel.sched.lock_len.val = 0)
    (h : ki.svc_lock b r = ok (v, b1)) (hap : Applied ki b1 b2) :
    GPath (CHw cfg) (JG cfg t0 .lock) b.kernel b2.kernel ∧ Top1 t0 b2.kernel ∧
    b2.kernel.sched.lock_len.val = 1 ∧ lres b2.kernel.sched 0 = r.val ∧
    ldep b2.kernel.sched 0 = 0 ∧ b2.cfg = cfg := by
  subst hc
  have hsel := top1_select hNT hh ht.dep ht.top
  rw [hb.svc_lock] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock at h
  have hd0 : ¬ b.kernel.sched.depth = 0#usize := by
    intro e; have := ht.dep; rw [e] at this; simp at this
  have hrg : ¬ (UScalar.cast .Usize r : Usize) ≥ NR := by
    have : (UScalar.cast .Usize r : Usize).val = r.val := U8.cast_Usize_val_eq r
    scalar_tac
  simp only [hd0, ↓reduceIte, lift, bind_ok, hrg, bind_eq_ok] at h
  obtain ⟨⟨v1, k⟩, hk, h⟩ := h
  have h := ok_inj h; cases h
  have hv : v = true := by
    have he := svc_lock_eff hk
    have hl0 : b.kernel.sched.lock_len = 0#usize := by scalar_tac
    simp only [logic.sched.Sched.lock, lift, bind_ok, bind_eq_ok] at he
    obtain ⟨d, hd, t, htt, a', ha', w, hw, he⟩ := he
    obtain ⟨_, hd2⟩ := usize_sub_ok hd
    have h1 : (1#usize).val = 1 := rfl
    rw [h1, ht.dep] at hd2
    obtain ⟨_, htt⟩ := index_ok htt
    have et : t.val = t0.val := by
      rw [← ht.top, htt, hd2]; rfl
    obtain ⟨_, ha'⟩ := index_ok' ha'
    rw [U8.cast_Usize_val_eq, et, ha] at ha'
    cases ha'
    obtain ⟨_, hw⟩ := index_ok hw
    rw [U8.cast_Usize_val_eq, har] at hw
    subst hw
    have hre : logic.sched.Sched.lock_loop b.kernel.sched.lock_res 0#usize r 0#usize false
        = ok false := by
      unfold logic.sched.Sched.lock_loop
      rw [loop.eq_def]
      simp [logic.sched.Sched.lock_loop.body]
    have hnl : ¬ (0#usize : Usize) ≥ NL := by scalar_tac
    rw [hl0] at he
    simp only [↓reduceIte, hre, bind_ok, Bool.false_eq_true, hnl] at he
    peel he
    all_goals exact (Prod.mk.inj (ok_inj he)).1.symm
  subst hv
  have hs := svc_lock_eff hk
  obtain ⟨_, _, n, d, c, hn, hd, _, e⟩ := lock_ok hs
  have hl' := hl
  obtain ⟨hcf, hka⟩ := applied_kapplied hb hap
  have t1 : Top1 t0 k := by
    refine ⟨?_, ?_, ?_, ?_⟩
    · rw [svc_lock_sk hk]; exact ht.st
    · rw [svc_lock_safe hk]; exact ht.safe
    · rw [e]; exact ht.dep
    · rw [e]; exact ht.top
  refine ⟨.step _ _ _ (.lock _ _ r true hsel hk) (Or.inr ⟨r, hl, hsel, hk⟩) (kapplied_jg hka),
    top1_applied t1 hka, ?_, ?_, ?_, hcf⟩
  · rw [kapplied_sched hka]; dsimp only; rw [e]; dsimp only; omega
  · rw [kapplied_sched hka]; dsimp only; rw [e]; unfold lres; dsimp only
    rw [get_set _ _ _ _ (by scalar_tac), ite_eq_left hl.symm]
  · rw [kapplied_sched hka]; dsimp only; rw [e]; unfold ldep; dsimp only
    rw [get_set _ _ _ _ (by scalar_tac), ite_eq_left hl.symm, hd, ht.dep]

/-- `apply_core` with nothing running leaves nothing running. -/
theorem idle0_applied {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (hi : Idle0 k)
    (h : KApplied cfg k k') : Idle0 k' := by
  have hf := kapplied_flags h
  have hs := kapplied_sched h
  obtain ⟨r, k1, hse, ha⟩ := h
  have e := settle_idle hi.dep hse
  subst e
  obtain ⟨_, _, e3, e4⟩ := kacks_rest ha
  exact ⟨by rw [e4]; exact hi.now, by rw [hf.2]; exact hi.safe, by rw [e3]; exact hi.stop,
    by rw [hs]; exact hi.dep, by rw [hs]; exact hi.len, by rw [hs]; exact hi.ceil,
    by rw [hs]; exact hi.job⟩

/-- `apply_core` leaves the state before the timer's entry one. -/
theorem rl_applied {n t : Nat} {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (hi : RL cfg t n k)
    (h : KApplied cfg k k') : RL cfg t n k' := by
  have h0 := idle0_applied hi.idle h
  have hs := kapplied_sched h
  obtain ⟨r, k1, hse, ha⟩ := h
  have e := settle_idle hi.idle.dep hse
  subst e
  obtain ⟨e1, e2, _, _⟩ := kacks_rest ha
  refine ⟨h0, fun i h1 h2 => ?_, ?_⟩
  · unfold nomOf; rw [e1, e2, hs]; rw [e1] at h2; exact hi.due i h1 h2
  · rw [e1, hs]; exact hi.mine

/-- **The unlock** of the Resource held, and the `apply_core` after it. -/
theorem unlock_calls (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {b b1 b2 : arch.bound.Bound NT NR NP NL NS NE} {r : U8} {v : Bool}
    (hc : b.cfg = cfg) (ht : Top1 t0 b.kernel) (hl : b.kernel.sched.lock_len.val = 1)
    (hr : lres b.kernel.sched 0 = r.val) (hd : ldep b.kernel.sched 0 = 0)
    (h : ki.svc_unlock b r = ok (v, b1)) (hap : Applied ki b1 b2) :
    GPath (CHw cfg) (JG cfg t0 .unlock) b.kernel b2.kernel ∧ Top1 t0 b2.kernel ∧
    b2.kernel.sched.lock_len.val = 0 ∧ b2.cfg = cfg := by
  subst hc
  have hsel := top1_select hNT hh ht.dep ht.top
  rw [hb.svc_unlock] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock at h
  have hd0 : ¬ b.kernel.sched.depth = 0#usize := by
    intro e; have := ht.dep; rw [e] at this; simp at this
  simp only [hd0, ↓reduceIte, bind_eq_ok] at h
  obtain ⟨⟨v1, k⟩, hk, h⟩ := h
  have h := ok_inj h; cases h
  have hv : v = true := by
    have he := svc_unlock_eff hk
    simp only [logic.sched.Sched.unlock] at he
    have h1 : (1#usize).val = 1 := rfl
    split at he
    · rename_i e; rw [e] at hl; simp at hl
    simp only [bind_eq_ok] at he
    obtain ⟨n, hn, i, hi, he⟩ := he
    obtain ⟨_, hn2⟩ := usize_sub_ok hn
    rw [h1, hl] at hn2
    obtain ⟨_, hi⟩ := index_ok hi
    have ei : i = r := by
      apply UScalar.eq_of_val_eq
      rw [← hr, hi, hn2]; rfl
    subst ei
    simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, bind_eq_ok] at he
    obtain ⟨i1, hi1, i2, hi2, he⟩ := he
    obtain ⟨_, hi1⟩ := index_ok hi1
    obtain ⟨_, hi2⟩ := usize_sub_ok hi2
    rw [h1, ht.dep] at hi2
    have e2 : i1 = i2 := by
      apply UScalar.eq_of_val_eq
      rw [hi2, hi1, hn2]; exact hd
    subst e2
    simp only [bne_self_eq_false, Bool.false_eq_true, ↓reduceIte, bind_eq_ok] at he
    obtain ⟨c, _, he⟩ := he
    exact (Prod.mk.inj (ok_inj he)).1.symm
  subst hv
  obtain ⟨_, _, _, _, n, c, hn, _, e⟩ := unlock_ok (svc_unlock_eff hk)
  obtain ⟨hcf, hka⟩ := applied_kapplied hb hap
  have t1 : Top1 t0 k := by
    refine ⟨?_, ?_, ?_, ?_⟩
    · rw [svc_unlock_sk hk]; exact ht.st
    · rw [svc_unlock_safe hk]; exact ht.safe
    · rw [e]; exact ht.dep
    · rw [e]; exact ht.top
  refine ⟨.step _ _ _ (.unlock _ _ r true hsel hk) (Or.inr ⟨r, hsel, hk⟩) (kapplied_jg hka),
    top1_applied t1 hka, ?_, hcf⟩
  rw [kapplied_sched hka]; dsimp only; rw [e]; dsimp only; omega

theorem end_mit_window_safe {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {t : U8}
    (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') : k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.end_mit_window at h
  peel h
  all_goals rfl

set_option maxHeartbeats 8000000 in
theorem job_return_safe {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {ec : U32}
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.job_return at h
  peel h
  all_goals
    try rw [arm_budget_safe h]
    try (have he := end_mit_window_safe (by assumption); dsimp only at he; rw [he])
    try dsimp only
    try (have hp := push_event_safe (by assumption); dsimp only at hp; rw [hp])

/-- **The Job's end**, and the `apply_core` after it. -/
theorem end_calls (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hh : Highest cfg t0.val)
    {b b1 b2 : arch.bound.Bound NT NR NP NL NS NE} {ec : U32}
    (hc : b.cfg = cfg) (ht : Top1 t0 b.kernel)
    (h : ki.job_return b ec = ok b1) (hap : Applied ki b1 b2) :
    GPath (CHw cfg) (JG cfg t0 .fin) b.kernel b2.kernel ∧
    b2.kernel.sched.depth.val = 0 ∧ b2.kernel.safe_state = false ∧ b2.cfg = cfg := by
  subst hc
  have hsel := top1_select hNT hh ht.dep ht.top
  have hd : b.kernel.sched.depth > 0#usize := by have := ht.dep; scalar_tac
  rw [hb.job_return] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return at h
  simp only [hd, ↓reduceIte, bind_eq_ok] at h
  obtain ⟨k, hk, h⟩ := h
  have h := ok_inj h; subst h
  obtain ⟨hcf, hka⟩ := applied_kapplied hb hap
  obtain ⟨r, hf⟩ := job_return_eff hk
  obtain ⟨_, _, _, d, n, c, hd', _, _, _, _, e⟩ := finish_top_ok hf
  refine ⟨.step _ _ _ (.inner _ _ (.ret _ _ ec hd hk)) (Or.inr ⟨ec, by have := ht.dep; omega, hsel, hk⟩)
    (kapplied_jg hka), ?_, ?_, hcf⟩
  · rw [kapplied_sched hka]; dsimp only; rw [e]; dsimp only; have := ht.dep; omega
  · rw [(kapplied_flags hka).2]; dsimp only; rw [job_return_safe hk]; exact ht.safe

/-- **The timer's entry at time 0**, with the `apply_core` after it. -/
theorem timer_calls (hb : IsBoundT ki) (hr0 : Rel0 cfg) (ht : t0.val < NT.val)
    (ht0 : IsPer cfg t0.val) {b b1 b2 : arch.bound.Bound NT NR NP NL NS NE} {now : U64} {rc : U32}
    (hc : b.cfg = cfg) (hn : now.val = 0) (hk : RL cfg t0.val 0 b.kernel)
    (h : ki.timer_event b now rc = ok b1) (hap : Applied ki b1 b2) :
    GPath (CHw cfg) (JG cfg t0 .rel) b.kernel b2.kernel ∧ Idle0 b2.kernel ∧
    rel b2.kernel.sched t0.val = 1 ∧ b2.cfg = cfg := by
  subst hc
  rw [hb.timer_event] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event at h
  have hno : ¬ now > b.cfg.operating_duration := by scalar_tac
  simp only [hno, ↓reduceIte, bind_ok, bind_eq_ok] at h
  obtain ⟨k, hk1, h⟩ := h
  have h := ok_inj h; subst h
  obtain ⟨p, hi, hr⟩ := timer_rel hr0 ht ht0 hn hk hk1
  obtain ⟨hcf, hka⟩ := applied_kapplied hb hap
  exact ⟨p.trans (kapplied_jg hka), idle0_applied hi hka, by rw [kapplied_sched hka]; exact hr, hcf⟩

/-- `apply_core` returns the Kernel's flag of the safe state. -/
theorem apply_core_flag {A T : Type} {ai : arch.cm4.entry.KernelArch A}
    {ti : arch.cm4.entry.Tables T} {tables : T} (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti b hw tables s = ok (safe, b', hw', s')) :
    safe = b'.kernel.safe_state := by
  have hs : ki.safe_state b' = ok safe := by
    unfold arch.cm4.entry.apply_core at h
    peel h
    all_goals assumption
  rw [hb.safe_state] at hs
  exact (ok_inj hs).symm

end

end P18
