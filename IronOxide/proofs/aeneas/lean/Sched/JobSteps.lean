import Sched.JobRun
open Aeneas Aeneas.Std Result ControlFlow

/-! # The state at boot (2026-12-15)

Continues `Sched/JobRun.lean`: `Kernel::start` on the state `Kernel::init`
builds leaves the state at time 0 before the first slot is read
(`start_rl`). The calls after the timer's entry are in
`Sched/JobCalls.lean`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `Sched/Housekeeping.lean`'s `u8_sub_ok`; that file and
`Sched/NvicPending.lean` cannot be imported together (both name an `MS`). -/
theorem u8_sub_val {a b c : U8} (h : a - b = ok c) : b.val ≤ a.val ∧ c.val = a.val - b.val := by
  have := UScalar.sub_equiv a b
  simp_all

/-! ## The state the start leaves -/

/-- `Timing::new` starts each nominal instant at the Task's offset. -/
theorem new_loop_off {cfg : logic.Config NT NR NP} {a a' : Array U64 NT}
    (h : logic.time.Timing.new_loop cfg a 0#usize = ok a') :
    ∀ (u : Nat) (tc : logic.TaskCfg), cfg.tasks.val[u]? = some tc → a'.val[u]! = tc.offset := by
  unfold logic.time.Timing.new_loop at h
  refine loop_inv _ (fun x => ∀ (u : Nat) (tc : logic.TaskCfg), u < x.2.val → cfg.tasks.val[u]? = some tc →
      x.1.val[u]! = tc.offset)
    (fun r => ∀ (u : Nat) (tc : logic.TaskCfg), cfg.tasks.val[u]? = some tc → r.val[u]! = tc.offset) ?_ ?_ (a, 0#usize) a'
    (fun u tc hu _ => absurd hu (by simp)) h
  · rintro ⟨a0, t1⟩ ⟨a1, t2⟩ hi hb
    dsimp only at hi hb ⊢
    unfold logic.time.Timing.new_loop.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨tc, htc, a2, ha2, t3, ht3, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
      obtain ⟨hlt, rfl⟩ := update_ok ha2
      obtain ⟨_, e⟩ := index_ok' htc
      have ht3 := usize_add_ok ht3
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at ht3
      intro u tc' hu htc'
      rw [get_set _ _ _ _ hlt]
      split
      · rename_i e1
        rw [e1, e] at htc'
        cases htc'; rfl
      · exact hi u tc' (by omega) htc'
    · have hb := ok_inj hb
      cases hb
  · rintro ⟨a0, t1⟩ y hi hb
    dsimp only at hi hb ⊢
    unfold logic.time.Timing.new_loop.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨tc, htc, a2, ha2, t3, ht3, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
    · rename_i hge
      have hb := ok_inj hb
      cases hb
      intro u tc htc
      have hu : u < cfg.tasks.val.length := (List.getElem?_eq_some_iff.mp htc).1
      have hl : cfg.tasks.val.length = NT.val := cfg.tasks.property
      exact hi u tc (by scalar_tac) htc

/-- The state after the first `t` turns of the start's loop, against the
state `k0` it began on. -/
structure SLoop (cfg : logic.Config NT NR NP) (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
    (t : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop where
  keep : k.sched = k0.sched ∧ k.timing = k0.timing ∧ k.now = k0.now ∧ k.stopped = k0.stopped ∧
    k.safe_state = k0.safe_state
  due : ∀ i, i < NS.val → (slotAt k.slots i).armed = true → ∃ u, u < t ∧ u < NT.val ∧
    IsPer cfg u ∧ rslot cfg u = i ∧ (slotAt k.slots i).kind = logic.time.SLOT_RELEASE ∧
    (slotAt k.slots i).task.val = u ∧ (slotAt k.slots i).at.val = nomOf k0 u
  all : ∀ u, u < t → IsPer cfg u → rslot cfg u < NS.val ∧
    (slotAt k.slots (rslot cfg u)).armed = true ∧
    (slotAt k.slots (rslot cfg u)).at.val = nomOf k0 u

set_option maxHeartbeats 2000000 in
theorem start_loop_sl {cfg cfg' : logic.Config NT NR NP} (hc : Rel0 cfg)
    {k0 k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h0 : ∀ i, i < NS.val → (slotAt k0.slots i).armed = false)
    (h : logic.kernel.Kernel.start_loop k0 cfg 0#usize = ok (k', cfg')) :
    cfg' = cfg ∧ SLoop cfg k0 NT.val k' := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => SLoop cfg k0 x.2.val x.1)
    (fun r => r.2 = cfg ∧ SLoop cfg k0 NT.val r.1) ?_ ?_ (k0, 0#usize) (k', cfg')
    ⟨⟨rfl, rfl, rfl, rfl, rfl⟩, fun i hi ha => (by rw [h0 i hi] at ha; cases ha),
      fun u hu => absurd hu (by simp)⟩ h
  · rintro ⟨st, t⟩ ⟨st', t'⟩ hi hb
    dsimp only at hi hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    split at hb
    · rename_i hlt
      have hlt : t.val < NT.val := by scalar_tac
      simp only [bind_eq_ok] at hb
      obtain ⟨tc, htc, s1, hs1, t1, ht1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
      obtain ⟨_, htc⟩ := index_ok' htc
      have ht1 := usize_add_ok ht1
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at ht1
      by_cases hk : tc.kind = logic.KIND_PERIODIC
      · have hper : IsPer cfg t.val := ⟨tc, htc, hk⟩
        simp only [hk, ↓reduceIte, lift, bind_ok, bind_eq_ok] at hs1
        obtain ⟨i, hi0, nm, hnm, sl, hsl, hs1⟩ := hs1
        have hs1 := ok_inj hs1
        cases hs1
        obtain ⟨_, hi0⟩ := index_ok hi0
        obtain ⟨_, hnm⟩ := index_ok hnm
        have hri : (UScalar.cast .Usize i : Usize).val = rslot cfg t.val := by
          rw [U8.cast_Usize_val_eq, hi0]; rfl
        have hta : (UScalar.cast .U8 t : U8).val = t.val := by
          have := hc.nt
          scalar_tac
        have hnv : nm.val = nomOf k0 t.val := by
          rw [hnm, hi.keep.2.1]; rfl
        have ha := arm_at hsl
        rw [hri] at ha
        have hne : ∀ u, u < t.val → IsPer cfg u → rslot cfg u ≠ rslot cfg t.val := by
          intro u hu hpu
          have hun : u < NT.val := by omega
          exact ((hc.apart.apart u t.val hun hlt (by omega)).2.2.2
            (hc.apart.own u hun |>.2 hpu.needs).1).2.2
        refine ⟨hi.keep, fun j hj hja => ?_, fun u hu hpu => ?_⟩
        · dsimp only at hja ⊢
          by_cases e : j = rslot cfg t.val
          · rw [(ha j).2, ite_eq_left e]
            exact ⟨t.val, by omega, hlt, hper, e.symm, rfl, hta, hnv⟩
          · rw [(ha j).2, ite_eq_right e] at hja ⊢
            obtain ⟨u, g1, g2⟩ := hi.due j hj hja
            exact ⟨u, by omega, g2⟩
        · dsimp only
          by_cases e : u = t.val
          · subst e
            rw [(ha _).2, ite_eq_left rfl]
            exact ⟨(ha 0).1, rfl, hnv⟩
          · rw [(ha _).2, ite_eq_right (hne u (by omega) hpu)]
            exact hi.all u (by omega) hpu
      · simp only [hk, ↓reduceIte] at hs1
        cases ok_inj hs1
        refine ⟨hi.keep, fun j hj hja => ?_, fun u hu hpu => ?_⟩
        · obtain ⟨u, g1, g2⟩ := hi.due j hj hja
          exact ⟨u, by omega, g2⟩
        · refine hi.all u ?_ hpu
          have : u ≠ t.val := by
            rintro rfl
            obtain ⟨tc', h1, h2⟩ := hpu
            rw [htc] at h1
            cases h1
            exact hk h2
          omega
    · have hb := ok_inj hb
      cases hb
  · rintro ⟨st, t⟩ ⟨y, z⟩ hi hb
    dsimp only at hi hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    split at hb
    · simp only [bind_eq_ok] at hb
      obtain ⟨tc, htc, s1, hs1, t1, ht1, hb⟩ := hb
      have hb := ok_inj hb
      cases hb
    · rename_i hge
      have hge : NT.val ≤ t.val := by scalar_tac
      have hb := ok_inj hb
      cases hb
      refine ⟨rfl, hi.keep, fun j hj hja => ?_, fun u hu hpu => hi.all u (by omega) hpu⟩
      obtain ⟨u, g1, g2, g3⟩ := hi.due j hj hja
      exact ⟨u, g2, g2, g3⟩

theorem hk_period_pos {p : U64} (h : logic.kernel.HOUSEKEEPING_PERIOD = ok p) : 0 < p.val := by
  have ht : logic.kernel.HOUSEKEEPING_PERIOD ⦃ r => 0 < r.val ⦄ := by
    unfold logic.kernel.HOUSEKEEPING_PERIOD
    step as ⟨ r, hr ⟩
    scalar_tac
  obtain ⟨r, hr, hp⟩ := spec_returns ht
  rw [h] at hr
  cases ok_inj hr
  exact hp

/-- What `Kernel::init` builds: `Sched::new`'s state, time 0, no slot armed,
each nominal instant at its Task's offset. -/
theorem init_facts {cfg : logic.Config NT NR NP} {kold k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (hinit : logic.kernel.Kernel.init kold cfg = ok k0) :
    logic.sched.Sched.new NL cfg = ok k0.sched ∧ k0.now.val = 0 ∧
      (∀ i, i < NS.val → (slotAt k0.slots i).armed = false) ∧
      (∀ (u : Nat) (tc : logic.TaskCfg), cfg.tasks.val[u]? = some tc → nomOf k0 u = tc.offset.val) := by
  unfold logic.kernel.Kernel.init logic.time.Slots.new logic.time.Timing.new at hinit
  simp only [bind_eq_ok, bind_ok] at hinit
  obtain ⟨s, hs, tm, ⟨a9, ha9, htm⟩, bg, hbg, l, hl, g, hg, h⟩ := hinit
  cases ok_inj htm
  cases ok_inj h
  refine ⟨hs, rfl, fun i hi => ?_, fun u tc htc => ?_⟩
  · simp [slotAt, Array.repeat, hi]
  · exact congrArg UScalar.val (new_loop_off ha9 u tc htc)

/-- The state the start's loop ends in. -/
theorem start_sl {cfg : logic.Config NT NR NP} (hc : Rel0 cfg)
    {kold k0 k1 : logic.kernel.Kernel NT NR NP NL NS NE}
    (hinit : logic.kernel.Kernel.init kold cfg = ok k0)
    (hst : logic.kernel.Kernel.start k0 cfg = ok k1) : ∃ k, SLoop cfg k0 NT.val k := by
  unfold logic.kernel.Kernel.start at hst
  simp only [lift, bind_ok, bind_eq_ok, Aeneas.Std.uncurry] at hst
  obtain ⟨⟨ks, cfg1⟩, hloop, _⟩ := hst
  exact ⟨ks, (start_loop_sl hc (init_facts hinit).2.2.1 hloop).2⟩

set_option maxHeartbeats 4000000 in
/-- **The state `Kernel::start` leaves on `Kernel::init`'s state** is the
state at time 0 before the first slot is read. -/
theorem start_rl {cfg : logic.Config NT NR NP} (hc : Rel0 cfg) {t0 : U8}
    {tc0 : logic.TaskCfg} (htc0 : cfg.tasks.val[t0.val]? = some tc0)
    (hk0 : tc0.kind = logic.KIND_PERIODIC) (hof : tc0.offset.val = 0) (ht : t0.val < NT.val)
    {kold k0 k1 : logic.kernel.Kernel NT NR NP NL NS NE}
    (hinit : logic.kernel.Kernel.init kold cfg = ok k0)
    (hst : logic.kernel.Kernel.start k0 cfg = ok k1) : RL cfg t0.val 0 k1 := by
  have hstop := init_stopped hinit
  have hsafe := init_safe hinit
  have hnew := init_facts hinit
  obtain ⟨hsn, hnow, hsl0, hnom⟩ := hnew
  obtain ⟨hr, hj, hd, hce, hl⟩ := new_views hsn
  unfold logic.kernel.Kernel.start at hst
  simp only [lift, bind_ok, bind_eq_ok, Aeneas.Std.uncurry] at hst
  obtain ⟨⟨ks, cfg1⟩, hloop, hst⟩ := hst
  obtain ⟨hcf, hS⟩ := start_loop_sl hc hsl0 hloop
  subst hcf
  obtain ⟨i, hi, s2, hs2, i1, hi1, p, hp, at_, hat, s3, hs3, hst⟩ := hst
  cases ok_inj hst
  obtain ⟨_, hi⟩ := u8_sub_val hi
  obtain ⟨_, hi1⟩ := u8_sub_val hi1
  have v2 : (2#u8).val = 2 := rfl
  have v1 : (1#u8).val = 1 := rfl
  rw [v2] at hi
  rw [v1] at hi1
  have hpp := hk_period_pos hp
  have hatp : 0 < at_.val := by
    split at hat
    · cases ok_inj hat; exact hpp
    · cases ok_inj hat; exact hc.od
  have hs2 := arm_at hs2
  have hs3 := arm_at hs3
  rw [U8.cast_Usize_val_eq] at hs2 hs3
  obtain ⟨e1, e2, e3, e4, e5⟩ := hS.keep
  have hdue : ∀ j, Due s3 0 j → j ≠ i1.val ∧ j ≠ i.val ∧ slotAt s3 j = slotAt ks.slots j := by
    rintro j ⟨_, _, hj⟩
    rw [(hs3 j).2] at hj
    by_cases a1 : j = i1.val
    · rw [ite_eq_left a1] at hj; dsimp only at hj; omega
    · rw [ite_eq_right a1, (hs2 j).2] at hj
      by_cases a2 : j = i.val
      · rw [ite_eq_left a2] at hj; dsimp only at hj; have := hc.od; omega
      · exact ⟨a1, a2, by rw [(hs3 j).2, ite_eq_right a1, (hs2 j).2, ite_eq_right a2]⟩
  refine ⟨⟨by dsimp only; rw [e3]; exact hnow, by dsimp only; rw [e5]; exact hsafe,
    by dsimp only; rw [e4]; exact hstop, by dsimp only; rw [e1]; exact hd,
    by dsimp only; rw [e1]; exact hl, by dsimp only; rw [e1]; exact hce,
    by dsimp only; rw [e1]; exact hj⟩, fun j _ hjd => ?_, Or.inr ⟨Nat.zero_le _, ?_⟩⟩
  · dsimp only at hjd ⊢
    obtain ⟨_, _, e⟩ := hdue j hjd
    unfold Due at hjd
    rw [e] at hjd ⊢
    obtain ⟨u, g1, g2, g3, g4, g5, g6, g7⟩ := hS.due j hjd.1 hjd.2.1
    rw [g6]
    refine ⟨g5, g2, g4, g3, ?_, by rw [e1]; exact hr u g2⟩
    show nomOf ks u = 0
    unfold nomOf
    rw [e2]
    have := hjd.2.2
    rw [g7] at this
    unfold nomOf at this
    omega
  · dsimp only
    obtain ⟨g1, g2, g3⟩ := hS.all t0.val ht ⟨tc0, htc0, hk0⟩
    have hb := (hc.task _ _ htc0 hk0).2.2.2
    have hsc := hc.sc
    dsimp only at hi hi1
    have e : slotAt s3 (rslot cfg1 t0.val) = slotAt ks.slots (rslot cfg1 t0.val) := by
      have n1 : rslot cfg1 t0.val ≠ i1.val := by omega
      have n2 : rslot cfg1 t0.val ≠ i.val := by omega
      rw [(hs3 _).2, ite_eq_right n1, (hs2 _).2, ite_eq_right n2]
    refine ⟨g1, by rw [e]; exact g2, ?_⟩
    rw [e, g3, hnom _ _ htc0, hof]

end P18
