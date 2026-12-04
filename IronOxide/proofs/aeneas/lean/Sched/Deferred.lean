import Sched.PendCores
open Aeneas Aeneas.Std Result

/-! # The record of deferred dispatch vectors (2026-11-30)

A dispatch vector taken while another dispatch stub is at its entry
instruction (Verification_Plan 5.8a) is disabled in the interrupt
controller and recorded in `ArchState.deferred` (`dispatch_vector_core`
called with bit 3 of the return word clear); the next interrupt entry
taken from Thread mode enables and pends every recorded vector before
anything else (`irq_entry_core`'s loop).

- The `_df` family: every other function an interrupt entry calls leaves
  the record as it was.
- `Dfd`: an exception number is recorded.
- `irq_entry_core_loop_sets`: the loop leaves every recorded vector
  enabled and pending and clears no bit.
- `irq_entry_core_thread`: an interrupt entry taken from Thread mode, read
  from the hardware state its loop left.
- `irq_entry_core_nested`: an interrupt entry taken from Handler mode.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D : Nat → Prop} {tables : T}

/-- A call of a function already shown to keep the record. -/
syntax "df_call" : tactic
macro_rules | `(tactic| df_call) => `(tactic| fail "no call")

macro "df_reg " l:ident : command =>
  `(macro_rules | `(tactic| df_call) => `(tactic| refine Eq.trans ($l (by assumption)) ?_))

/-- Closes `s'.deferred = s.deferred` after `peel`. -/
syntax "df_close" : tactic
macro_rules
  | `(tactic| df_close) => `(tactic| repeat (first
      | rfl
      | assumption
      | df_call
      | dsimp only))

macro "df_core " h:ident : tactic => `(tactic| (all_goals first
    | (df_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (df_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (df_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (df_close; done))))))

theorem charge_point_df {hw : A} {s s' : arch.cm4.plan.ArchState} {x : U32}
    (h : arch.cm4.entry.charge_point ai hw s = ok (x, s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.charge_point at h
  peel h
  df_core h

df_reg charge_point_df

theorem clear_channels_loop_df {s s' : arch.cm4.plan.ArchState} {i base c : Usize}
    (h : arch.cm4.entry.clear_channels_loop i s base c = ok s') : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.clear_channels_loop at h
  refine loop_inv _ (fun x => x.1.deferred = s.deferred) (fun r => r.deferred = s.deferred)
    ?_ ?_ _ s' rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.clear_channels_loop.body at hb
    peel hb
    df_core hb
  · rintro ⟨st, c⟩ st' hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.clear_channels_loop.body at hb
    peel hb
    df_core hb

df_reg clear_channels_loop_df

theorem clear_channels_df {s s' : arch.cm4.plan.ArchState} {e : Usize}
    (h : arch.cm4.entry.clear_channels s e = ok s') : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.clear_channels at h
  peel h
  df_core h

df_reg clear_channels_df

theorem endpoint_reinit_loop0_loop0_df {s s' : arch.cm4.plan.ArchState} {p : U8} {e r : Usize}
    {cfg : arch.cm4.plan.EndpointCfg}
    (h : arch.cm4.entry.endpoint_reinit_loop0_loop0 s p e cfg r = ok s') :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit_loop0_loop0 at h
  refine loop_inv _ (fun x => x.1.deferred = s.deferred) (fun r => r.deferred = s.deferred)
    ?_ ?_ _ s' rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0_loop0.body at hb
    peel hb
    df_core hb
  · rintro ⟨st, c⟩ st' hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0_loop0.body at hb
    peel hb
    df_core hb

df_reg endpoint_reinit_loop0_loop0_df

theorem endpoint_reinit_loop0_df {s s' : arch.cm4.plan.ArchState} {p : U8} {n e : Usize}
    (h : arch.cm4.entry.endpoint_reinit_loop0 ti tables s p n e = ok s') :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit_loop0 at h
  refine loop_inv _ (fun x => x.1.deferred = s.deferred) (fun r => r.deferred = s.deferred)
    ?_ ?_ _ s' rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0.body at hb
    peel hb
    df_core hb
  · rintro ⟨st, c⟩ st' hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0.body at hb
    peel hb
    df_core hb

df_reg endpoint_reinit_loop0_df

theorem endpoint_reinit_df {s s' : arch.cm4.plan.ArchState} {p : U8}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit at h
  peel h
  df_core h

df_reg endpoint_reinit_df

theorem apply_core_loop1_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => x.2.2.1.deferred = s.deferred)
    (fun r => r.2.2.deferred = s.deferred) ?_ ?_ _ (k', hw', s') rfl h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    df_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    df_core hb

df_reg apply_core_loop1_df

/-- `apply_core` leaves the record of deferred vectors. -/
theorem apply_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  df_core h

df_reg apply_core_df

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_df {ofj : U8} {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  df_core h

df_reg stack_violation_core_df

set_option maxHeartbeats 8000000 in
theorem intake_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16}
    {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return
      = ok (x, k', hw', s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  df_core h

df_reg intake_core_df

set_option maxHeartbeats 8000000 in
theorem unbound_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16}
    {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  df_core h

df_reg unbound_core_df

set_option maxHeartbeats 8000000 in
theorem timer_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  df_core h

df_reg timer_core_df

/-! ## The record -/

/-- Exception number `v` is recorded as deferred. -/
def Dfd (s : arch.cm4.plan.ArchState) (v : Nat) : Prop :=
  v ≠ 0 ∧ ∃ j, j < 8 ∧ (s.deferred.val[j]!).val = v

theorem Dfd.of_eq {s s' : arch.cm4.plan.ArchState} {v : Nat} (h : Dfd s v)
    (e : s'.deferred = s.deferred) : Dfd s' v := by
  unfold Dfd at h ⊢
  rw [e]; exact h

/-- An `Enable` sets the enable bit of its exception number. -/
theorem en_apply [PSpec ai pv] {hw hw' : A} {v : U16}
    (h : ai.apply hw (arch.cm4.entry.Action.Enable v) = ok hw') : (pv hw').en v.val = true := by
  rw [PSpec.apply (pv := pv) h]
  simp [pstep, Function.update]

/-- **The loop of an interrupt entry taken from Thread mode** leaves every
recorded vector enabled and pending. -/
theorem irq_entry_core_loop_sets [PSpec ai pv] {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s 0#usize = ok (hw', s')) :
    ∀ v, Dfd s v → (pv hw').en v = true ∧ (pv hw').pend v = true := by
  have key : ∀ j, j < 8 → (s.deferred.val[j]!).val ≠ 0 →
      (pv hw').en (s.deferred.val[j]!).val = true ∧
      (pv hw').pend (s.deferred.val[j]!).val = true := by
    unfold arch.cm4.entry.irq_entry_core_loop at h
    refine loop_inv _
      (fun x => x.2.2.val ≤ 8 ∧
        (∀ j, x.2.2.val ≤ j → j < 8 → x.2.1.deferred.val[j]! = s.deferred.val[j]!) ∧
        ∀ j, j < x.2.2.val → (s.deferred.val[j]!).val ≠ 0 →
          (pv x.1).en (s.deferred.val[j]!).val = true ∧
          (pv x.1).pend (s.deferred.val[j]!).val = true)
      (fun r => ∀ j, j < 8 → (s.deferred.val[j]!).val ≠ 0 →
          (pv r.1).en (s.deferred.val[j]!).val = true ∧
          (pv r.1).pend (s.deferred.val[j]!).val = true)
      ?_ ?_ (hw, s, 0#usize) (hw', s')
      ⟨by scalar_tac, fun _ _ _ => rfl, fun j hj => absurd hj (by scalar_tac)⟩ h
    · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ ⟨h8, h2, h3⟩ hb
      dsimp only at h8 h2 h3 hb ⊢
      unfold arch.cm4.entry.irq_entry_core_loop.body at hb
      peel hb
      · rename_i hlt v hv hne hwa he a ha hp hc
        obtain ⟨_, hv⟩ := index_ok hv
        obtain ⟨hlen, rfl⟩ := update_ok ha
        have hc := usize_add_ok hc
        have h1 : (1#usize).val = 1 := rfl
        rw [h1] at hc
        have hk1 : PK (fun _ => True) pv hwa hw1 := PK.apply he (by simp [PkAct])
        have hk2 : PK (fun _ => True) pv hw2 hwa := PK.apply hp (by simp [PkAct])
        have hen : (pv hwa).en v.val = true := en_apply he
        have hpd : (pv hw2).pend v.val = true := pend_apply hp
        have hcl : c.val < 8 := by scalar_tac
        refine ⟨by omega, fun j hj1 hj2 => ?_, fun j hj hnz => ?_⟩
        · rw [get_set _ _ _ _ hlen, if_neg (by omega)]
          exact h2 j (by omega) hj2
        · by_cases e : j = c.val
          · have ev : s.deferred.val[j]! = v := by
              rw [hv, e]; exact (h2 c.val (Nat.le_refl _) hcl).symm
            rw [ev]
            exact ⟨(hk2 _ trivial).2 hen, hpd⟩
          · obtain ⟨a1, a2⟩ := h3 j (by omega) hnz
            exact ⟨(hk2 _ trivial).2 ((hk1 _ trivial).2 a1), (hk2 _ trivial).1 ((hk1 _ trivial).1 a2)⟩
      · rename_i hlt v hv hne hc
        obtain ⟨_, hv⟩ := index_ok hv
        have hc := usize_add_ok hc
        have h1 : (1#usize).val = 1 := rfl
        rw [h1] at hc
        have hcl : c.val < 8 := by scalar_tac
        have hv0 : v.val = 0 := by simpa using hne
        refine ⟨by omega, fun j hj1 hj2 => h2 j (by omega) hj2, fun j hj hnz => ?_⟩
        by_cases e : j = c.val
        · exfalso
          apply hnz
          rw [e, ← h2 c.val (Nat.le_refl _) hcl, ← hv]
          exact hv0
        · exact h3 j (by omega) hnz
    · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ ⟨h8, h2, h3⟩ hb
      dsimp only at h8 h2 h3 hb ⊢
      unfold arch.cm4.entry.irq_entry_core_loop.body at hb
      peel hb
      rename_i hge
      intro j hj hnz
      exact h3 j (by scalar_tac) hnz
  rintro v ⟨hv0, j, hj, hjv⟩
  have := key j hj (by rw [hjv]; exact hv0)
  rw [hjv] at this
  exact this

/-- The slot `dispatch_vector_core` finds for a vector it defers holds no
other vector, and the search leaves the state. -/
theorem dvc_loop1_spec {s s1 : arch.cm4.plan.ArchState} {n : U16} {slot : Usize}
    (h : arch.cm4.entry.dispatch_vector_core_loop1 s n 8#usize 0#usize = ok (s1, slot)) :
    s1 = s ∧ (slot.val < 8 → s.deferred.val[slot.val]! = 0#u16 ∨ s.deferred.val[slot.val]! = n) := by
  unfold arch.cm4.entry.dispatch_vector_core_loop1 at h
  refine loop_inv _
    (fun x => x.1 = s ∧ (x.2.1.val < 8 →
      s.deferred.val[x.2.1.val]! = 0#u16 ∨ s.deferred.val[x.2.1.val]! = n))
    (fun r => r.1 = s ∧ (r.2.val < 8 →
      s.deferred.val[r.2.val]! = 0#u16 ∨ s.deferred.val[r.2.val]! = n))
    ?_ ?_ (s, 8#usize, 0#usize) (s1, slot) ⟨rfl, fun h => absurd h (by scalar_tac)⟩ h
  · rintro ⟨st, sl, i⟩ ⟨st', sl', i'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    all_goals first
      | exact hinv
      | (obtain ⟨_, hv⟩ := index_ok ‹st.deferred.index_usize _ = ok _›
         refine ⟨hinv.1, fun _ => ?_⟩
         rw [← hinv.1, ← hv]
         first | (left; assumption) | (right; assumption))
  · rintro ⟨st, sl, i⟩ ⟨st', sl'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    exact hinv

/-- The entry of a dispatch vector that found the deferral record full:
a Kernel fault, then `apply_core`. -/
def Overflow (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (k k' : K) (safe : Bool) : Prop :=
  ∃ (k1 : K) (hwa hwb : A) (sa sb : arch.cm4.plan.ArchState),
    ki.fault k logic.log.EV_HARDFAULT true = ok k1 ∧
    arch.cm4.entry.apply_core ki ai ti k1 hwa tables sa = ok (safe, k', hwb, sb)

set_option maxHeartbeats 16000000 in
/-- **A dispatch vector taken from Handler mode is deferred**: the Kernel
state is as it was, the vector is disabled and recorded, no other enable
bit and no pending bit changes, and every vector recorded before is still
recorded; or the record was full. -/
theorem dispatch_vector_core_nested [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s'))
    (her : (er &&& 8#u32) = 0#u32) :
    Overflow ki ai ti tables k k' safe ∨
    (k' = k ∧ safe = false ∧ plan.hop = 0#u32 ∧ plan.psp = 0#u32 ∧
      (∀ v, Dfd s v → Dfd s' v) ∧ (n.val ≠ 0 → Dfd s' n.val) ∧
      (pv hw').pend = (pv hw).pend ∧ ∀ v, v ≠ n.val → (pv hw').en v = (pv hw).en v) := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | exact Or.inl ⟨_, _, _, _, _, by assumption, by assumption⟩
    | skip
  rename_i h1 hwa ha s1 slot hloop hlt a hupd hdis
  obtain ⟨rfl, hsl⟩ := dvc_loop1_spec hloop
  obtain ⟨hlen, rfl⟩ := update_ok hupd
  have e1 := PSpec.apply (pv := pv) ha
  have e2 := PSpec.apply (pv := pv) hdis
  have hs8 : slot.val < 8 := by scalar_tac
  refine Or.inr ⟨rfl, rfl, rfl, rfl, ?_, ?_, ?_, ?_⟩
  · rintro v ⟨hv0, j, hj, hjv⟩
    refine ⟨hv0, j, hj, ?_⟩
    dsimp only
    rw [get_set _ _ _ _ hlen]
    by_cases e : j = slot.val
    · rw [if_pos e]
      rcases hsl hs8 with h0 | hn
      · exfalso
        apply hv0
        rw [← hjv, e, h0]
        rfl
      · rw [← hjv, e, hn]
    · rw [if_neg e]; exact hjv
  · intro hn0
    refine ⟨hn0, slot.val, hs8, ?_⟩
    dsimp only
    rw [get_set _ _ _ _ hlen, if_pos rfl]
  · rw [e2, e1]; rfl
  · intro v hv
    rw [e2, e1]
    simp [pstep, Function.update, hv]

/-! ## The interrupt entry -/

/-- What an interrupt entry taken from Handler mode leaves, from the
hardware `hw2` and the record `s`: the record was full (`Overflow`); or the
Kernel state is as it was or the one an `apply_core` returned, every
vector recorded is still recorded, no pending bit of `D` is cleared, and
no enable bit of `D` but that of the entry's own number `n`, which is then
recorded; and where `n` is a dispatch vector's and the Kernel state is as
it was, `n` is recorded. -/
def NMid (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (D : Nat → Prop) (pv : A → PV) (tables : T)
    (k : K) (s : arch.cm4.plan.ArchState) (hw2 : A) (k1 : K) (hw3 : A)
    (s3 : arch.cm4.plan.ArchState) (safe : Bool) (n : U16) : Prop :=
  Overflow ki ai ti tables k k1 safe ∨
  ((k1 = k ∨ LastApply ki ai ti D pv tables safe k1 hw3) ∧ (∀ v, Dfd s v → Dfd s3 v) ∧
   (∀ v, D v → ((pv hw2).pend v = true → (pv hw3).pend v = true) ∧
     ((pv hw2).en v = true → (pv hw3).en v = true ∨ (v = n.val ∧ (n.val ≠ 0 → Dfd s3 v)))) ∧
   ∀ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) → n.val ≠ 0 → k1 = k →
     Dfd s3 n.val)

theorem nmid_of_pk {k k1 : K} {hw2 hw3 : A} {s s3 : arch.cm4.plan.ArchState} {safe : Bool}
    {n : U16} (hp : PK D pv hw3 hw2)
    (hk : k1 = k ∨ LastApply ki ai ti D pv tables safe k1 hw3)
    (hs : s3.deferred = s.deferred)
    (hnb : ∀ t, ti.binding tables n ≠ ok (arch.cm4.entry.Binding.Dispatch t)) :
    NMid ki ai ti D pv tables k s hw2 k1 hw3 s3 safe n :=
  Or.inr ⟨hk, fun _ h => h.of_eq hs, fun v hv => ⟨(hp v hv).1, fun h => Or.inl ((hp v hv).2 h)⟩,
    fun t ht => absurd ht (hnb t)⟩

theorem nmid_other {k : K} {hw2 : A} {s : arch.cm4.plan.ArchState} {n : U16}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Kernel) :
    NMid ki ai ti D pv tables k s hw2 k hw2 s false n :=
  nmid_of_pk (PK.refl _ _ _) (Or.inl rfl) rfl (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nmid_dispatch [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s3 : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw2 tables s n t psp control er
      = ok ((plan, safe), k1, hw3, s3))
    (her : (er &&& 8#u32) = 0#u32) : NMid ki ai ti D pv tables k s hw2 k1 hw3 s3 safe n := by
  rcases dispatch_vector_core_nested (pv := pv) h her with ho | ⟨e, _, _, _, h1, h2, h3, h4⟩
  · exact Or.inl ho
  · refine Or.inr ⟨Or.inl e, h1, fun v _ => ⟨fun hp => by rw [h3]; exact hp, fun he => ?_⟩,
      fun _ _ h0 _ => h2 h0⟩
    by_cases hv : v = n.val
    · exact Or.inr ⟨hv, fun h0 => hv ▸ h2 h0⟩
    · left; rw [h4 v hv]; exact he

theorem nirq_fin {k k1 : K} {hw hw2 hw3 hw' : A} {s s3 s' : arch.cm4.plan.ArchState}
    {safe : Bool} {n : U16}
    (hm : NMid ki ai ti D pv tables k s hw2 k1 hw3 s3 safe n) (hpre : PK D pv hw2 hw)
    (hpost : PK D pv hw' hw3) (hs : s'.deferred = s3.deferred) :
    NMid ki ai ti D pv tables k s hw k1 hw' s' safe n := by
  rcases hm with ho | ⟨hk, hd, hb, hown⟩
  · exact Or.inl ho
  · refine Or.inr ⟨hk.imp id (fun h => h.frame hpost), fun v h => (hd v h).of_eq hs,
      fun v hv => ⟨fun hp => (hpost v hv).1 ((hb v hv).1 ((hpre v hv).1 hp)), fun he => ?_⟩,
      fun t ht h0 hk1 => (hown t ht h0 hk1).of_eq hs⟩
    rcases (hb v hv).2 ((hpre v hv).2 he) with h1 | ⟨h1, h2⟩
    · exact Or.inl ((hpost v hv).2 h1)
    · exact Or.inr ⟨h1, fun h0 => (h2 h0).of_eq hs⟩

section cores
variable (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
include hint

theorem nmid_intake [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {r : U32}
    {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (hb : ti.binding tables n = ok (arch.cm4.entry.Binding.Intake task partition))
    (h : arch.cm4.entry.intake_core ki ai ti k hw2 tables s n task partition psp er
      = ok ((r, safe), k1, hw3, s')) :
    NMid ki ai ti D pv tables k s hw2 k1 hw3 s' safe n := by
  obtain ⟨hp, h1⟩ := intake_core_pends (D := D) (pv := pv) hint h
    (not_d_of_binding hD hb (fun t e => by cases e))
  exact nmid_of_pk hp (Or.inr h1) (intake_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nmid_unbound [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Unbound)
    (h : arch.cm4.entry.unbound_core ki ai ti k hw2 tables s n = ok ((r, safe), k1, hw3, s')) :
    NMid ki ai ti D pv tables k s hw2 k1 hw3 s' safe n := by
  obtain ⟨hp, h1⟩ := unbound_core_pends (D := D) (pv := pv) hint h
    (not_d_of_binding hD hb (fun t e => by cases e))
  exact nmid_of_pk hp (Or.inr h1) (unbound_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nmid_timer [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Kernel)
    (h : arch.cm4.entry.timer_core ki ai ti k hw2 tables s = ok ((r, safe), k1, hw3, s')) :
    NMid ki ai ti D pv tables k s hw2 k1 hw3 s' safe n := by
  obtain ⟨hp, h1⟩ := timer_core_pends (D := D) (pv := pv) hint h
  exact nmid_of_pk hp (Or.inr h1) (timer_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

set_option maxHeartbeats 64000000 in
/-- **An interrupt entry taken from Handler mode** (bit 3 of the return
word clear), read through the pending and enable bits and the record of
deferred vectors. -/
theorem irq_entry_core_nested [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    NMid ki ai ti D pv tables k s hw k' hw' s' safe (vecOf ipsr) := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals try simp only [Bool.not_eq_true] at *
  all_goals try subst_vars
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | exact nirq_fin (nmid_dispatch (by assumption) her) (by pk_close) (by pk_close) (by df_close)
    | exact nirq_fin (nmid_intake hint hD (by assumption) (by assumption)) (by pk_close)
        (by pk_close) (by df_close)
    | exact nirq_fin (nmid_timer hint (by assumption) (by assumption)) (by pk_close)
        (by pk_close) (by df_close)
    | exact nirq_fin (nmid_unbound hint hD (by assumption) (by assumption)) (by pk_close)
        (by pk_close) (by df_close)
    | exact nirq_fin (nmid_other (by assumption)) (by pk_close) (by pk_close) (by df_close)

set_option maxHeartbeats 16000000 in
/-- **An interrupt entry taken from Thread mode, read from the hardware
state its loop left**: the loop ran on the record the entry found, after
actions that clear no bit of `D`, and the rest of the entry is `IrqMid`
from the hardware the loop left. -/
theorem irq_entry_core_thread [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    ∃ (hw1 hw2 : A) (s1 : arch.cm4.plan.ArchState),
      arch.cm4.entry.irq_entry_core_loop ai hw1 s 0#usize = ok (hw2, s1) ∧ PK D pv hw1 hw ∧
      IrqMid ki ai ti D pv tables k hw2 k' hw' safe (vecOf ipsr) := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       apply ‹¬(er &&& 8#u32 != 0#u32) = true›
       simpa using her)
    | exact ⟨_, _, _, by assumption, by pk_close, mid_dispatch hint (by assumption) (by assumption) her⟩
    | exact ⟨_, _, _, by assumption, by pk_close, mid_intake hint hD (by assumption) (by assumption)⟩
    | exact ⟨_, _, _, by assumption, by pk_close, mid_timer hint (by assumption)⟩
    | exact ⟨_, _, _, by assumption, by pk_close, mid_unbound hint hD (by assumption) (by assumption)⟩
    | exact ⟨_, _, _, by assumption, by pk_close, mid_other (by assumption)⟩

end cores

end P18
