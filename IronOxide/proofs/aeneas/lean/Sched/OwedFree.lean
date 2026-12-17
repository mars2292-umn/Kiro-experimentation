import Sched.OwedJoin
import Sched.BudgetHold
open Aeneas Aeneas.Std Result

/-!
# No stub entry of a dropped Release is free (2026-12-17)

The stale stub's run has a transition without time for the core of a stub
taken for an owed vector that returns with the vector pending again and
that no allowance of the dropped Release pays (`NStep.repend`,
`JR.wcoreR`). Here: where at most one entry over an owed unwind falls on
one Release (accepted by the user as an assumption, 2026-12-15), the
allowances always pay, so a run that takes what it can pay with time has no
such entry.

Why. The vector is pending again for one of two reasons.

- The stub pended it over an owed unwind. The assumption allows one such
  entry per Release. It takes the third allowance (`rept2`) of the dropped
  Release or, where the vector is owed by a dispatched Job, the dispatch
  that Job set aside (`ExtStep.sav`), out of the Δ_dispatch R29.3 charges
  with Δ_hm.
- The vector was pended inside the window. Only a Release of the Task does
  that, and with no Release pending at the core that Release was dropped in
  the same window, so both its allowances are unused: the entry takes the
  Budget event's (`rept`).

- `irq_thread_stale`: the core of a stub whose Task is not eligible and that
  finds no unwind owed pends no vector but the recorded ones.
- `jrc_free`: the invariant behind it (`FreeInv`) along a counted run that
  keeps to `Rule.full`, `nobev` and `taken`.
- `owed_never_free`: with at most one entry counted for a Release, none was
  taken without time after that Release ended or was dropped.
- `owed_pay_step`, `sav_pays`: what `Rule.full` asks of a run is there.
- `counts_le_owed`: the entries the assumption is about are entries over an
  owed unwind of the machine, or ones the core made over a pending Release.
- `JRB.counted`: every joint run with the last step of each entry is a
  counted run without a Budget event ahead of an owed dispatch (`nobev`).
- `no_free_entry`: both halves under the parameters the Analyzer's output is
  linked to.

Premises to name: Δ_dispatch ≤ Δ_timer (as `rept` asks), that the
controller clears a vector's pending bit when it takes it (`Rule.taken`), at
most one entry per Release, and the joint run itself. Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The core of a stale stub -/

section core
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D : Nat → Prop}

set_option maxHeartbeats 16000000 in
/-- The core of a dispatch vector whose Task is not eligible, with no unwind
owed, taken from Thread mode, changes nothing. -/
theorem dispatch_vector_core_stale {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind = 0#u32)
    (hel : ki.eligible k t ≠ ok true)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok (x, k', hw', s')) : hw' = hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | rfl
    | exact absurd hpu (ne_of_bne32 (by assumption))
    | (exfalso; simp_all)

set_option maxHeartbeats 16000000 in
/-- **The entry of such a vector pends no vector but the recorded ones.** -/
theorem irq_thread_stale [PSpec ai pv] {k k' : K} {hw hw' : A} {tables : T}
    (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32} {t : U8}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind = 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hel : ki.eligible k t ≠ ok true)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : NoPd D (Dfd s) pv hw' hw := by
  have key : ∀ {hw1 hw2 hw3 : A} {i1 : U32} {s1 s2 : arch.cm4.plan.ArchState} {n : U16} {t1 : U8}
      {y : arch.cm4.entry.DispatchPlan × Bool} {k1 : K},
      ai.apply hw (arch.cm4.entry.Action.Trace arch.cm4.entry.TR_IRQ i1) = ok hw1 →
      arch.cm4.entry.irq_entry_core_loop ai hw1 s 0#usize = ok (hw2, s1) →
      ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t1) →
      arch.cm4.entry.dispatch_vector_core ki ai ti k hw2 tables s1 n t1 psp control er
        = ok (y, k1, hw3, s2) → NoPd D (Dfd s) pv hw3 hw := by
    intro hw1 hw2 hw3 i1 s1 s2 n t1 y k1 h1 h2 h3 h4
    have e : t = t1 := by
      have := ok_inj (hb.symm.trans h3)
      injection this
    subst e
    rw [dispatch_vector_core_stale her ((irq_loop_frame h2).2.2.trans hpu) hel h4]
    exact (NoPd.apply h1 trivial).trans (irq_entry_core_loop_pf (ti := ti) (tables := tables) hint h2
      (fun _ h => h))
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf at hb key
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact absurd (not_bne32 (show ¬ ((er &&& 8#u32) != 0#u32) = true by assumption)) her
    | exact key (by assumption) (by assumption) (by assumption) (by assumption)
    | exact (bd_ne hb (by assumption) (fun e => by cases e)).elim

end core

/-! ## The allowances along a segment -/

section seg
variable {nb : Prop} {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
  {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE} {κ κ' : Cts}

/-- An owed vector has the third allowance, or an entry has been counted
for the Task's Release. -/
def RepInv (y : KNSt NT NR NP NL NS NE) (κ : Cts) : Prop :=
  ∀ u, y.owe u = true → y.rep u = true ∨ 1 ≤ κ.all u

/-- With at most one entry counted for a Release, none was free. -/
def IdleInv (κ : Cts) : Prop := ∀ u, κ.all u ≤ 1 → κ.idle u = 0

theorem SegC.repInv (h : SegC nb cfg P want G y κ y' κ') (h0 : RepInv y κ) : RepInv y' κ' := by
  induction h with
  | refl => exact h0
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    intro u hu
    dsimp only at hu ⊢
    unfold oweK at hu ⊢
    simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq] at hu ⊢
    have hng : ¬ x.pend u < x'.pend u := by
      intro hg
      rcases kstep_made hs u with h1 | h1 | h1
      · omega
      · omega
      · exact hu.2 h1.2.2
    have he : (κ1.rel x.pend x'.pend).all u = κ1.all u := by
      simp only [Cts.all, Cts.rel, hng, ↓reduceIte]
    rcases hu.1 with h1 | h1
    · rcases ih u h1 with h2 | h2
      · exact Or.inl ⟨Or.inl h2, hu.2⟩
      · exact Or.inr (by rw [he]; exact h2)
    · exact Or.inl ⟨Or.inr h1, hu.2⟩
  | ext y1 y2 κ1 _ hs _ ih =>
    cases hs with
    | arr => exact ih
    | bev => exact ih
    | sav x owe bud rep t ht hot hjob hrun =>
      intro u hu
      dsimp only
      by_cases e : u = t
      · subst e; exact Or.inl (Function.update_self ..)
      · rw [Function.update_of_ne e]; exact ih u hu

theorem SegC.idleInv (h : SegC nb cfg P want G y κ y' κ') (h0 : IdleInv κ) : IdleInv κ' := by
  induction h with
  | refl => exact h0
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    intro u hu
    by_cases hg : x.pend u < x'.pend u
    · simp only [Cts.rel, hg, ↓reduceIte]
    · simp only [Cts.all, Cts.rel, hg, ↓reduceIte] at hu ⊢
      exact ih u hu
  | ext y1 y2 κ1 _ hs _ ih => exact ih

/-- Where no Budget event is taken ahead of an owed vector, a vector `want`
marks whose Task had a Release pending, or had the Budget event's allowance,
has one of the two after a segment. -/
theorem SegC.bud (h : SegC nb cfg P want G y κ y' κ') (hnb : nb) {u : Nat}
    (hw : want u = true) (h0 : rel y.x.k.sched u = 1 ∨ y.bud u = true) :
    rel y'.x.k.sched u = 1 ∨ y'.bud u = true := by
  induction h with
  | refl => exact h0
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    dsimp only at ih ⊢
    by_cases hr : rel x'.k.sched u = 1
    · exact Or.inl hr
    · right
      unfold oweK
      simp only [Bool.and_eq_true, Bool.or_eq_true, decide_eq_true_eq]
      rcases ih with h1 | h1
      · exact ⟨Or.inr ⟨h1, hw⟩, hr⟩
      · exact ⟨Or.inl h1, hr⟩
  | ext y1 y2 κ1 _ hs hb ih =>
    rw [hs.knstep.2.2.2, hb hnb]
    exact ih

end seg

/-! What one entry adds to a Task's count. -/

theorem Cts.entry_all (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) (u : Nat) :
    κ.all u ≤ (κ.entry t a).all u := by
  simp only [Cts.all, Cts.entry]
  by_cases e : u = t
  · subst e; simp only [Function.update_self]; omega
  · simp only [Function.update_of_ne e]; exact Nat.le_refl _

theorem Cts.lost_all (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) (u : Nat) :
    κ.all u ≤ (κ.lost t a).all u := by
  simp only [Cts.all, Cts.lost]
  by_cases e : u = t
  · subst e; simp only [Function.update_self]; omega
  · simp only [Function.update_of_ne e]; exact Nat.le_refl _

theorem Cts.after_self (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) :
    (κ.after t a).all t = κ.all t + owes a := by
  simp only [Cts.all, Cts.after, Function.update_self]; omega

theorem Cts.after_all (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) (u : Nat) :
    κ.all u ≤ (κ.after t a).all u := by
  simp only [Cts.all, Cts.after]
  by_cases e : u = t
  · subst e; simp only [Function.update_self]; omega
  · simp only [Function.update_of_ne e]; exact Nat.le_refl _

theorem RepInv.mono {y y' : KNSt NT NR NP NL NS NE} {κ κ' : Cts} (h : RepInv y κ)
    (hc : ∀ u, κ.all u ≤ κ'.all u)
    (hy : ∀ u, y'.owe u = true → (y.owe u = true ∧ y'.rep u = y.rep u) ∨ y'.rep u = true ∨
      1 ≤ κ'.all u) : RepInv y' κ' := by
  intro u hu
  rcases hy u hu with ⟨h1, h2⟩ | h1 | h1
  · rcases h u h1 with h3 | h3
    · exact Or.inl (by rw [h2]; exact h3)
    · exact Or.inr (Nat.le_trans h3 (hc u))
  · exact Or.inl h1
  · exact Or.inr h1

theorem IdleInv.mono {κ κ' : Cts} (h : IdleInv κ) (hc : ∀ u, κ.all u ≤ κ'.all u)
    (hi : ∀ u, κ'.idle u = κ.idle u) : IdleInv κ' := fun u hu => by
  rw [hi u]; exact h u (Nat.le_trans (hc u) hu)

/-! ## Along the joint run -/

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The stub's own vector is outstanding beside the stub itself: pending
again, or on the record of deferred vectors. -/
def Again (pv : A → PV) (hw : A) (a : arch.cm4.plan.ArchState) (n : Nat) : Prop :=
  (pv hw).pend n = true ∨ Dfd a n

/-- What `jrc_free` proves of a state: `RepInv`, `IdleInv`, and inside a
window, where the stub's own vector is outstanding again (`Again`), its Task
has a Release pending or the unused allowance for a Budget event. -/
def FreeInv (pv : A → PV) (vector : Nat → Nat) (τ : MSL NT NR NP NL NS NE A)
    (y : KNSt NT NR NP NL NS NE) (κ : Cts) : Prop :=
  RepInv y κ ∧ IdleInv κ ∧
  (∀ n, τ.w = some n → τ.σ.safe = false → ∀ u, u < NT.val → vector u = n →
    Again pv τ.σ.hw τ.ast n → rel y.x.k.sched u = 1 ∨ y.bud u = true)

/-- A nested entry makes the waiting stub's own vector outstanding again
only for a Release that is pending when the entry returns. -/
theorem nest_again [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP}
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a st' : arch.cm4.plan.ArchState}
    {hw1 hw' : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {b' : arch.bound.Bound NT NR NP NL NS NE}
    (hWi : InvW ti tables hv pv vector σ a n)
    (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
    (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, false), b', hw', st'))
    (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
    (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    {u : Nat} (hu : u < NT.val) (hun : vector u = n) (h : Again pv hw' st' n) :
    Again pv σ.hw a n ∨ rel b'.kernel.sched u = 1 := by
  have hW' := invw_nest hb hNT htab hWi ht hm0 her he
  subst hun
  rcases h with hp | hp
  · have hnp := irq_entry_core_nested_pf (D := DV ti tables) (pv := pv)
      (O := fun v => v = (vecOf ipsr).val) (dv_intake htab) her he rfl
    rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hW'.st hW'.ns u hu hp with h0 | h0 | h0
    · exact Or.inl (Or.inl (hpt u hu h0))
    · left; left; rw [h0]; exact hpm
    · exact Or.inr h0
  · rcases irq_entry_core_nested_rec her he with ho | ⟨h1, _⟩
    · exact absurd (overflow_safe (pv := pv) hb hNT htab ho) (by decide)
    · rcases h1 _ hp with h0 | h0
      · exact Or.inl (Or.inr h0)
      · left; left; rw [h0]; exact hpm

/-- **What a stub's core returns, with no Release of its Task pending and
its vector pending again.** Either an unwind was owed, or the vector was
outstanding again before the core, and then the Budget event's allowance is
unused (`FreeInv`). -/
theorem core_again [PSpec ai pv] (hb : IsBoundT ki)
    {nb : Prop} (hnb : nb) {P : Params} (htab : TabOk ti tables vector NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a a' : arch.cm4.plan.ArchState}
    {y y1 : KNSt NT NR NP NL NS NE} {κ0 κ1 : Cts} {hw1 hw' : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {b' : arch.bound.Bound NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}
    (hkk : y.x.k = σ.b.kernel) {t : U8} (htn : t.val < NT.val) (hvt : vector t.val = n)
    (hwin : Again pv σ.hw a n → rel y.x.k.sched t.val = 1 ∨ y.bud t.val = true)
    (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a'))
    (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    (hrest : SegC nb cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
    (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
    (hpu : a.pending_unwind = 0#u32) : y1.bud t.val = true := by
  have h0 : rel y.x.k.sched t.val = 1 ∨ y.bud t.val = true := by
    by_cases hrel : rel y.x.k.sched t.val = 1
    · exact Or.inl hrel
    · refine hwin ?_
      have hel : ki.eligible σ.b t ≠ ok true := by
        intro h
        rw [hb.eligible] at h
        have := (elig_views.mp ((eligible_ok (matches_self σ.b) h).mp rfl)).2.1
        rw [← hkk] at this
        exact hrel this
      subst hvt
      rcases irq_thread_stale (D := DV ti tables) (pv := pv) (dv_intake htab) her hpu hbt hel he
        _ (hdvt _ htn) hp with h | h
      · exact Or.inl (hpe _ htn h)
      · exact Or.inr h
  rcases hrest.bud hnb (u := t.val)
    ((wantW_iff (pv := pv) (vector := vector) σ.hw a n t.val).mpr (Or.inr (Or.inr hvt))) h0
    with h | h
  · exact absurd h hr
  · exact h

theorem owes_pos {a : arch.cm4.plan.ArchState} (h : owes a ≠ 1) : a.pending_unwind = 0#u32 := by
  by_contra e
  exact h (by unfold owes; rw [ite_eq_right e])

section run
variable {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}

set_option maxHeartbeats 4000000 in
/-- **The invariant along a counted run** that takes with time what it can
pay (`full`), with no Budget event ahead of an owed dispatch (`nobev`) and
a controller that clears the pending bit of the vector it takes
(`taken`). The other hypotheses are those of `jr_sim`. -/
theorem jrc_free [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ) {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (hfull : ρ.full) (hnb : ρ.nobev) (htk : ρ.taken) (hKt : P.Kd ≤ P.Kt)
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    FreeInv pv vector τ y κ := by
  have J : ∀ {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts},
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ →
      JInv ti tables hv pv vector P q0 σ1 τ y :=
    fun h => jr_sim hb hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 h.jr
  -- what the steps of a stub's core share
  have pre : ∀ {σ : MS NT NR NP NL NS NE A} {n : Nat} {a a' : arch.cm4.plan.ArchState}
      {y y1 : KNSt NT NR NP NL NS NE} {κ0 κ1 : Cts} {hw1 hw' : A} {ipsr psp control er : U32}
      {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
      {b' : arch.bound.Bound NT NR NP NL NS NE} {t : U8},
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0 → σ.safe = false →
      EnvHw hv pv (DV ti tables) σ.hw hw1 → (vecOf ipsr).val = n → (er &&& 8#u32) ≠ 0#u32 →
      arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a') →
      (∀ u, u < NT.val → (pv hw1).pend (vector u) = true → (pv σ.hw).pend (vector u) = true) →
      SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1 →
      ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
      y.x.k = σ.b.kernel ∧ t.val < NT.val ∧ vector t.val = n ∧
        (rel y1.x.k.sched t.val ≠ 1 → y1.owe t.val = true) := by
    intro σ n a a' y y1 κ0 κ1 hw1 hw' ipsr psp control er plan safe b' t hj hs hev hip her he hpe
      hrest hbt'
    obtain ⟨hcf, hy, hkk, _, hw⟩ := J hj
    obtain ⟨m, t0, hmn, hbnd, hlate, hi, _⟩ := hw n rfl
    obtain ⟨hWi, hexw⟩ := hi hs
    obtain ⟨_, _, hex1, _, htn, hvt, _⟩ := wcore_pre hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn
      hbnd hlate hWi hexw hev hip her he hpe hrest.seg hbt'
    exact ⟨hkk, htn, hvt, fun hr => (hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hr⟩⟩
  have nowin : ∀ {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState}
      {y : KNSt NT NR NP NL NS NE} (n : Nat),
      (⟨σ, none, a⟩ : MSL NT NR NP NL NS NE A).w = some n → σ.safe = false →
      ∀ u, u < NT.val → vector u = n → Again pv σ.hw a n →
      rel y.x.k.sched u = 1 ∨ y.bud u = true := fun n e => by cases e
  -- a window's segment
  have win : ∀ {hw' : A} {a' : arch.cm4.plan.ArchState} {n : Nat} {y y' : KNSt NT NR NP NL NS NE}
      {κ0 κ1 : Cts} {G : KNSt NT NR NP NL NS NE → Prop} {u : Nat},
      SegC ρ.nobev σ1.b.cfg P (wantW pv vector hw' a' n) G y κ0 y' κ1 → vector u = n →
      (rel y.x.k.sched u = 1 ∨ y.bud u = true) → rel y'.x.k.sched u = 1 ∨ y'.bud u = true :=
    fun hseg e h0 => hseg.bud hnb ((wantW_iff _ _ _ _).mpr (Or.inr (Or.inr e))) h0
  -- a nested entry
  have nest : ∀ {σ : MS NT NR NP NL NS NE A} {n : Nat} {a st' : arch.cm4.plan.ArchState}
      {y y' : KNSt NT NR NP NL NS NE} {κ0 κ1 : Cts} {hw1 hw' : A} {ipsr psp control er : U32}
      {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
      {b' : arch.bound.Bound NT NR NP NL NS NE} {G : KNSt NT NR NP NL NS NE → Prop},
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0 → σ.safe = false →
      FreeInv pv vector ⟨σ, some n, a⟩ y κ0 →
      TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1 → (vecOf ipsr).val ≠ 0 →
      (er &&& 8#u32) = 0#u32 →
      arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st') →
      (pv σ.hw).pend (vecOf ipsr).val = true →
      (∀ u, u < NT.val → (pv hw1).pend (vector u) = true → (pv σ.hw).pend (vector u) = true) →
      SegC ρ.nobev σ1.b.cfg P (wantW pv vector hw' st' n) G y κ0 y' κ1 → y'.x.k = b'.kernel →
      safe = false → ∀ u, u < NT.val → vector u = n → Again pv hw' st' n →
      rel y'.x.k.sched u = 1 ∨ y'.bud u = true := by
    intro σ n a st' y y' κ0 κ1 hw1 hw' ipsr psp control er plan safe b' G hj hs ih ht hm0 her he
      hpm hpt hseg hk hs' u hu hun hag
    subst hs'
    obtain ⟨_, _, _, _, hw⟩ := J hj
    obtain ⟨_, _, _, _, _, hi, _⟩ := hw n rfl
    rcases nest_again hb hNT hvo htab hdvt (hi hs).1 ht hm0 her he hpm hpt hu hun hag with h0 | h0
    · exact win hseg hun (ih.2.2 n rfl hs u hu hun h0)
    · exact Or.inl (by rw [hk]; exact h0)
  induction h with
  | first a ha => exact ⟨(fun u hu => by cases hu), fun _ _ => rfl, fun n e => by cases e⟩
  | thr σ a a' y y' κ0 κ1 h hs hq hseg hk haa ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | env σ a a' y κ0 h hs hw1 he hfr haa ih => exact ⟨ih.1, ih.2.1, fun n e => by cases e⟩
  | svc σ a a' y y' κ0 κ1 h hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | fault σ a a' y y' κ0 κ1 h hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | epi σ a a' y y' κ0 κ1 h hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | obs σ a a' y y' κ0 κ1 h hs b' he hseg hk haa ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | irq σ a a' y y' κ0 κ1 h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg hk ih =>
    exact ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n e => by cases e⟩
  | wtake σ a a' y y1 κ0 κ1 h hs n hn0 hsel m t hmn hbnd hw1 ht hfr hcl haa hseg hk hks ih =>
    refine ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n' e _ u hu hun hag => ?_⟩
    have e' : n = n' := by injection e
    subst e' haa
    rcases hag with h0 | h0
    · exact absurd h0 (by dsimp only; rw [hcl htk]; decide)
    · exact absurd h0 (jr_rec h.jr rfl n)
  | wnest σ n a y y' κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg hk ih =>
    refine ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n' e hs' u hu hun hag => ?_⟩
    have e' : n = n' := by injection e
    subst e'
    exact nest h hs ih ht hm0 her he hpm hpt hseg hk hs' u hu hun hag
  | wdefer σ n a y y1 κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk' hseg hk hks c hc hrel hpd ih =>
    refine ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n' e hs' u hu hun hag => ?_⟩
    have e' : n = n' := by injection e
    subst e'
    exact nest h hs ih ht hm0 her he hpm hpt hseg hk hs' u hu hun hag
  | wobs σ n a y y' κ0 κ1 h hs b' he hseg hk ih =>
    refine ⟨hseg.repInv ih.1, hseg.idleInv ih.2.1, fun n' e _ u hu hun hag => ?_⟩
    have e' : n = n' := by injection e
    subst e'
    exact win hseg hun (ih.2.2 n rfl hs u hu hun hag)
  | wenv σ n a y κ0 h hs hw1 hev hfr hne ih =>
    refine ⟨ih.1, ih.2.1, fun n' e _ u hu hun hag => ?_⟩
    have e' : n = n' := by injection e
    subst e'
    refine ih.2.2 n rfl hs u hu hun ?_
    rcases hag with h0 | h0
    · exact Or.inl (by rw [← hun] at h0 ⊢; exact hfr u hu h0)
    · exact Or.inr h0
  | wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt' pc c k1 hc hel hdk sec hsec sv hsv hfd hpost hk ih =>
    have hR := hrest.repInv ih.1
    have hI : IdleInv (κ1.lost t.val a) :=
      (hrest.idleInv ih.2.1).mono (κ1.lost_all t.val a) (fun _ => rfl)
    refine ⟨hpost.repInv (hR.mono (κ1.lost_all t.val a) ?_), hpost.idleInv hI, fun n e => by cases e⟩
    intro u hu
    cases sec with
    | false =>
      cases sv with
      | true => exact absurd (hsv rfl).1 (by decide)
      | false => exact Or.inl ⟨hu, rfl⟩
    | true =>
      by_cases e : u = t.val
      · subst e
        cases sv with
        | true => exact Or.inr (Or.inl (Function.update_self ..))
        | false =>
          right; right
          by_contra h0
          exact absurd (hfd hfull rfl (by omega)) (by decide)
      · left
        cases sv with
        | true =>
          refine ⟨?_, Function.update_of_ne e ..⟩
          have hu' : Function.update y1.owe t.val true u = true := hu
          rwa [Function.update_of_ne e] at hu'
        | false =>
          refine ⟨?_, rfl⟩
          have hu' : Function.update y1.owe t.val true u = true := hu
          rwa [Function.update_of_ne e] at hu'
  | wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt' c hc hr hp hpost hk ih =>
    have hI : IdleInv (κ1.after t.val a) :=
      (hrest.idleInv ih.2.1).mono (κ1.after_all t.val a) (fun _ => rfl)
    refine ⟨hpost.repInv ((hrest.repInv ih.1).mono (κ1.after_all t.val a) ?_), hpost.idleInv hI,
      fun n e => by cases e⟩
    intro u hu
    dsimp only at hu ⊢
    by_cases e : u = t.val
    · subst e; rw [Function.update_self] at hu; cases hu
    · rw [Function.update_of_ne e] at hu ⊢
      exact Or.inl ⟨hu, rfl⟩
  | wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest t hbt' hr hst hfr hpost hk ih =>
    have hR := hrest.repInv ih.1
    have hI := hrest.idleInv ih.2.1
    by_cases hrel : rel y1.x.k.sched t.val = 1
    · simp only [hrel, ↓reduceIte] at hpost
      exact ⟨hpost.repInv (hR.mono (κ1.entry_all t.val a) (fun u hu => Or.inl ⟨hu, rfl⟩)),
        hpost.idleInv (hI.mono (κ1.entry_all t.val a) (fun _ => rfl)), fun n e => by cases e⟩
    · simp only [hrel, ↓reduceIte] at hpost
      refine ⟨hpost.repInv (hR.mono (κ1.after_all t.val a) (fun u hu => Or.inl ⟨hu, rfl⟩)),
        hpost.idleInv ?_, fun n e => by cases e⟩
      have hp : (pv hw').pend n = true := hr.resolve_left hrel
      obtain ⟨_, hn1, hn2⟩ := hfr hfull hrel
      obtain ⟨hkk, htn, hvt, hown⟩ := pre h hs hev hip her he hpe hrest hbt'
      intro u hu
      by_cases e : u = t.val
      · -- the entry itself: one of the two allowances pays it
        exfalso
        subst e
        have hall : κ1.all t.val + owes a ≤ 1 := by rw [← Cts.after_self]; exact hu
        by_cases ho : owes a = 1
        · rcases hR t.val (hown hrel) with h0 | h0
          · exact hn2 ⟨h0, hEP _⟩
          · omega
        · exact hn1 ⟨core_again hb hnb htab hdvt hkk htn hvt (ih.2.2 n rfl hs t.val htn hvt) her he
            hpe hrest hbt' hrel hp (owes_pos ho), hKt⟩
      · show Function.update κ1.idle t.val (κ1.idle t.val + 1) u = 0
        rw [Function.update_of_ne e]
        exact hI u (Nat.le_trans (κ1.after_all t.val a u) hu)
  | wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt' c hc hr hpd hpost hk ih =>
    exact ⟨hpost.repInv ((hrest.repInv ih.1).mono (κ1.entry_all t.val a)
        (fun u hu => Or.inl ⟨hu, rfl⟩)),
      hpost.idleInv ((hrest.idleInv ih.2.1).mono (κ1.entry_all t.val a) (fun _ => rfl)),
      fun n e => by cases e⟩
  | wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt' c hc hr hp hbd hkt hpost hk ih =>
    exact ⟨hpost.repInv ((hrest.repInv ih.1).mono (κ1.after_all t.val a)
        (fun u hu => Or.inl ⟨hu, rfl⟩)),
      hpost.idleInv ((hrest.idleInv ih.2.1).mono (κ1.after_all t.val a) (fun _ => rfl)),
      fun n e => by cases e⟩
  | wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt' c hc hr hp hrp hep hfq hpost hk ih =>
    obtain ⟨hkk, htn, hvt, hown⟩ := pre h hs hev hip her he hpe hrest hbt'
    -- the third allowance goes to an entry over an owed unwind
    have ho : owes a = 1 := by
      by_contra ho
      exact hfq hfull (by have := owes_le a; omega)
        ⟨core_again hb hnb htab hdvt hkk htn hvt (ih.2.2 n rfl hs t.val htn hvt) her he
          hpe hrest hbt' hr hp (owes_pos ho), hKt⟩
    refine ⟨hpost.repInv ((hrest.repInv ih.1).mono (κ1.after_all t.val a) ?_),
      hpost.idleInv ((hrest.idleInv ih.2.1).mono (κ1.after_all t.val a) (fun _ => rfl)),
      fun n e => by cases e⟩
    intro u hu
    by_cases e : u = t.val
    · subst e; right; right; rw [Cts.after_self, ho]; omega
    · exact Or.inl ⟨hu, Function.update_of_ne e ..⟩

/-- **No stub entry of a dropped Release is free.** With at most one entry
counted for the last Release of `t` (the assumption of 2026-12-15), none of
its stub's entries after that Release ended or was dropped took no time. -/
theorem owed_never_free [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ) {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (hfull : ρ.full) (hnb : ρ.nobev) (htk : ρ.taken) (hKt : P.Kd ≤ P.Kt)
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) (t : Nat)
    (hone : κ.all t ≤ 1) : κ.idle t = 0 :=
  (jrc_free hb hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 hfull hnb htk hKt h).2.1 t hone

/-- **The step with time is there.** At a stub's core that returns with its
vector pending again and no Release of its Task pending, with no Kernel
section in progress and the Kernel state the core left, and with at most one
entry counted for the Release, this one included, the run has a step that
takes the entry with any time up to `Kd`. So `full` asks of a run only a
step it has. -/
theorem owed_pay_step [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ) {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (hfull : ρ.full) (hnb : ρ.nobev) (htk : ρ.taken) (hKt : P.Kd ≤ P.Kt)
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a a' : arch.cm4.plan.ArchState}
    {y1 : KNSt NT NR NP NL NS NE} {κ1 : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ)
    (hs : σ.safe = false) {hw1 : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
    (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a'))
    (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ y1 κ1)
    (hks : y1.x.ks = 0) {t : U8}
    (hbt' : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true) (hk : y1.x.k = b'.kernel)
    (hone : κ1.all t.val + owes a ≤ 1) {c : Nat} (hc : c ≤ P.Kd) :
    ∃ y', y'.x = { y1.x with ks := c, kp := t.val } ∧
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y'
        (κ1.after t.val a) := by
  have hF := jrc_free hb hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 hfull hnb htk hKt h
  obtain ⟨hcf, hy, hkk, _, hw⟩ := jr_sim hb hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 h.jr
  obtain ⟨m, t0, hmn, hbnd, hlate, hi, _⟩ := hw n rfl
  obtain ⟨hWi, hexw⟩ := hi hs
  obtain ⟨_, _, hex1, _, htn, hvt, _⟩ := wcore_pre hb hNT hq0 hvo htab hbt hdvt hcf hy hkk hmn
    hbnd hlate hWi hexw hev hip her he hpe hrest.seg hbt'
  by_cases hbd : y1.bud t.val = true
  · exact ⟨_, rfl, .wcoreQ σ n a a' y y1 _ κ κ1 _ h hs hw1 ipsr psp control er plan safe b' hw' hev
      hip her he hpe hrest hks t hbt' c hc hr hp hbd hKt .refl hk⟩
  · have ho : owes a = 1 := by
      by_contra ho
      exact hbd (core_again hb hnb htab hdvt hkk htn hvt (hF.2.2 n rfl hs t.val htn hvt) her he hpe
        hrest hbt' hr hp (owes_pos ho))
    have hrp : y1.rep t.val = true := by
      rcases hrest.repInv hF.1 t.val ((hex1 t.val htn).mpr ⟨Or.inr (Or.inr hvt), hr⟩) with h0 | h0
      · exact h0
      · omega
    exact ⟨_, rfl, .wcoreQ2 σ n a a' y y1 _ κ κ1 _ h hs hw1 ipsr psp control er plan safe b' hw' hev
      hip her he hpe hrest hks t hbt' c hc hr hp hrp (hEP _) (fun _ _ h => hbd h.1) .refl hk⟩

/-- **The dispatch a Job sets aside is there** (`Rule.full`, `sv`): while no
entry has been counted for a pending Release whose demand holds its Job's
`e ≥ 1`, one `Kd` and what its deferred entries took, the Release holds more
than `Kd`, and the Job keeps its `e`. -/
theorem sav_pays {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) {t e : Nat}
    (ht : 0 < y.x.pend t) (he : 1 ≤ e) (hd : e + P.Kd + κ.dfr t ≤ κ.dem t) (h0 : κ.all t = 0) :
    P.Kd < y.x.pend t ∧ e ≤ y.x.pend t - P.Kd := by
  obtain ⟨h1, h2, _⟩ := jrc_good h
  have e1 := h1 t
  have e2 := h2 t ht
  unfold Cts.all at h0
  have e3 : κ.run t = 0 := by omega
  rw [e3] at e2
  omega

/-- **What the assumption is about is counted on the machine**: the entries
counted for a Release over an owed unwind, the Release pending or not, are
entries over an owed unwind of the machine's counted execution, at most the
entries inside a window whose response ended a Job. -/
theorem counts_le_owed (hb : IsBoundT ki) (hok : okB σ1.b)
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    ∃ (a0 : arch.cm4.plan.ArchState) (r o d : Nat),
      OExec ki ai ti tables hv pv group ⟨σ1, none, a0⟩ τ r o d ∧
      (∀ t, κ.own t + κ.aft t ≤ o) ∧
      (a0.pending_unwind = 0#u32 → ∀ t, κ.own t + κ.aft t ≤ r) := by
  obtain ⟨a0, r, o, d, _, hx, hm⟩ := jrc_oexec_all h
  exact ⟨a0, r, o, d, hx, hm, fun h0 t =>
    Nat.le_trans (hm t) (owed_le_responses hb hok rfl h0 hx)⟩

end run

/-- **Both halves, under the parameters the Analyzer's output is linked
to** (`runParams3`), in a run that takes with time what it can pay. Where at
most one entry is counted for the last Release of `t`, none of the entries
after it was free; and while it is pending, with the demand of its Job's
`e` with one Δ_dispatch and the deferral term, none before either, and the
`e` is left (`owed_one_paid_machine`). Δ_dispatch ≤ Δ_timer is a premise
about the Analyzer's inputs. -/
theorem no_free_entry {ρ : Rule} {σ1 : MS NT NR NP NL NS NE A}
    [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (tasks : List rsk_analyzer.terms.TaskIn)
    (sites : List rsk_analyzer.terms.Site) (p : rsk_analyzer.terms.Params)
    (windows : List rsk_analyzer.terms.Window) (L : Nat → Nat → Nat)
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (hst : ρ.strict) (hfull : ρ.full) (hnb : ρ.nobev) (htk : ρ.taken)
    (hdt : p.dispatch.val ≤ p.timer.val)
    (h : JRC ρ ki ai ti tables hv pv vector group (runParams3 NT.val tasks sites p windows L)
      (hkSrc NT.val) σ1 τ y κ)
    {t : Nat} (hone : κ.all t ≤ 1) :
    κ.idle t = 0 ∧
    ∀ (ta : rsk_analyzer.terms.TaskIn) (e : Nat), tasks[t]? = some ta → 1 ≤ e →
      e ≤ ta.budget.val → κ.dem t = e + p.dispatch.val + gOf tasks p t →
      κ.dfr t ≤ gOf tasks p t → 0 < y.x.pend t → κ.un t = 0 ∧ e ≤ y.x.pend t := by
  refine ⟨owed_never_free hb hNT ?_ hl hvo htab hbt hdvt
    (rp3_EP_ge NT.val tasks sites p windows L) h1 hi1 hpd1 hfull hnb htk hdt h t hone, ?_⟩
  · show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega
  · intro ta e hta he heb hd hg ht
    obtain ⟨_, h2, _, h4⟩ := owed_one_paid_machine tasks sites p windows L h hst hta he heb hd hg
      (by unfold Cts.all at hone; omega) ht
    exact ⟨h2, h4⟩

/-! ## The joint run with the last step of each entry -/

theorem SegN.counted {nb : Prop} {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
    {G G' : KNSt NT NR NP NL NS NE → Prop} (hG : ∀ z, G z → G' z) {y y' : KNSt NT NR NP NL NS NE}
    (h : SegN cfg P want G y y') (κ : Cts) : ∃ κ', SegC nb cfg P want G' y κ y' κ' := by
  induction h with
  | refl => exact ⟨_, .refl⟩
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    obtain ⟨κ1, h1⟩ := ih
    exact ⟨_, .k _ _ _ _ _ _ _ h1 hs hdp hlk (fun h => hG _ (hj h))⟩
  | arr x l owe bud rep _ t ht hsp ih =>
    obtain ⟨κ1, h1⟩ := ih
    exact ⟨_, .ext _ _ _ h1 (.arr x l owe bud rep t ht hsp) (fun _ => rfl)⟩
  | sav x owe bud rep _ t ht hot hjob hrun ih =>
    obtain ⟨κ1, h1⟩ := ih
    exact ⟨_, .ext _ _ _ h1 (.sav x owe bud rep t ht hot hjob hrun) (fun _ => rfl)⟩

section last
variable {bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE)}
  {pr : arch.cm4.entry.PendRead A} {cv : A → Option Nat}

/-- No Budget event ahead of an owed dispatch, and nothing else asked. -/
def Rule.last : Rule := ⟨False, False, True, False⟩

set_option maxHeartbeats 4000000 in
/-- **A joint run with the last step of each entry is a counted run without
a Budget event ahead of an owed dispatch**: `nobev` is what the Kernel's
last step gives, not an assumption beside it. The hypotheses are those of
`jrb_jr`. -/
theorem JRB.counted [HSpec pr.KernelArchInst hv] [PSpec pr.KernelArchInst pv]
    [CSpec pr.KernelArchInst cv] [PRead pr pv] (hbi : IsHoldT bi) (hNT : NT.val ≤ 256)
    {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {ph : Option (Bool × Bool)}
    {y : KNSt NT NR NP NL NS NE}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 τ ph y) :
    ∃ κ, JRC Rule.last bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y
      κ := by
  have B : ∀ {τ : MSL NT NR NP NL NS NE A} {ph : Option (Bool × Bool)}
      {y : KNSt NT NR NP NL NS NE}, JRB bi pr ti tables hv pv cv vector group P q0 σ1 τ ph y →
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y ∧
        C1 hv pv cv vector τ ph :=
    fun h => jrb_jr hbi hNT hq0 hl hvo htab hln hbt hdvt hEP h1 hi1 hpd1 h
  have J : ∀ {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE},
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y →
      JInv ti tables hv pv vector P q0 σ1 τ y :=
    fun h => jr_sim hbi.ops hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 h
  have owed : ∀ {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState}
      {y : KNSt NT NR NP NL NS NE},
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y →
      σ.safe = false → ∀ u, y.owe u = true → Tk σ1.b.cfg (prio σ1.b.cfg u) σ.b.kernel.sched →
      Waits hv pv vector σ1.b.cfg σ.hw := by
    intro σ a y hj hs u hu htk
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := J hj
    obtain ⟨_, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    obtain ⟨w, ho, _, _⟩ := KXR.wf hNT hq0 hy
    have hws : y.x.st.s = σ.b.kernel.sched := by show y.x.k.sched = _; rw [hkk]
    have hun := (ho u hu).1
    refine ⟨u, hun, ((hex u hun).mp hu).1, ?_⟩
    rw [thrExec_dispatch w hws hcf hl hi]
    exact (tk_iff_takes w hl hun).mp (by rw [hws]; exact htk)
  have idG : ∀ {G : KNSt NT NR NP NL NS NE → Prop} (z : KNSt NT NR NP NL NS NE), G z → G z :=
    fun _ h => h
  induction h with
  | first a ha => exact ⟨_, .first a ha⟩
  | thr σ a a' y y' _ hs hq hseg hk haa ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .thr σ a a' y y' κ0 κ1 h0 hs hq g1 hk haa⟩
  | env ph σ a a' y _ hs hw1 he hfr haa hcv ih =>
    obtain ⟨κ0, h0⟩ := ih
    exact ⟨_, .env σ a a' y κ0 h0 hs hw1 he hfr haa⟩
  | svc σ a a' y y' _ hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .svc σ a a' y y' κ0 κ1 h0 hs hq state st' frame frame' number r safe b' hw' he g1 hk hsa hsa'⟩
  | fault σ a a' y y' _ hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .fault σ a a' y y' κ0 κ1 h0 hs state st' kind ink r safe b' hw' he g1 hk hsa hsa'⟩
  | epi σ a a' y y' _ hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .epi σ a a' y y' κ0 κ1 h0 hs state st' n plan safe b' hw' he g1 hk hsa hsa'⟩
  | obs σ a a' y y' _ hs b' he hseg hk haa ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .obs σ a a' y y' κ0 κ1 h0 hs b' he g1 hk haa⟩
  | irq nw σ a a' y y' h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw'
      hip her he hpt hsa hsa' hseg hk hcv hdue rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨hj, hc⟩ := B h
    have hcf : σ.b.cfg = σ1.b.cfg := (J hj).1
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev)
      (gtmr_held (ti := ti) (tables := tables) (cv := cv) (hw := σ.hw) (ipsr := ipsr) hcf
        (fun u hu htk => (hc hs).1 rfl (Or.inr (by
          dsimp only; rw [hcf]; exact owed hj hs u hu htk)))
        (fun hbd u hu htk => hdue hbd (owed hj hs u hu htk))) κ0
    exact ⟨_, .irq σ a a' y y' κ0 κ1 h0 hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' g1 hk⟩
  | wtake σ a a' y y1 _ hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks hcv ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .wtake σ a a' y y1 κ0 κ1 h0 hs n hn0 hsel m t hmn hbnd hw1 ht hfr (fun f => f.elim) haa g1 hk hks⟩
  | wnest nw σ n a y y' h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hseg hk hcv hdue rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨hj, hc⟩ := B h
    have hcf : σ.b.cfg = σ1.b.cfg := (J hj).1
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev)
      (gtmr_held (cv := cv) (hw := σ.hw) hcf
        (fun u hu htk => (hc hs).1 rfl (Or.inl (by simp))) (fun hbd _ _ _ => hdue hbd)) κ0
    exact ⟨_, .wnest σ n a y y' κ0 κ1 h0 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne g1 hk⟩
  | wdefer σ n a y y1 _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .wdefer σ n a y y1 κ0 κ1 h0 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk g1 hk hks c hc hrel hpd⟩
  | wobs σ n a y y' _ hs b' he hseg hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted (nb := Rule.last.nobev) idG κ0
    exact ⟨_, .wobs σ n a y y' κ0 κ1 h0 hs b' he g1 hk⟩
  | wenv ph σ n a y _ hs hw1 hev hfr hne hcv ih =>
    obtain ⟨κ0, h0⟩ := ih
    exact ⟨_, .wenv σ n a y κ0 h0 hs hw1 hev hfr hne⟩
  | wcoreD σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' pc c k1 hc0 hel hdk sec hsec hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG (κ1.lost t.val a)
    exact ⟨_, .wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt' pc c k1 hc0 hel hdk sec hsec false (by simp) (fun f => f.elim) g2 hk⟩
  | wcoreS σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG (κ1.after t.val a)
    exact ⟨_, .wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt' c hc0 hr hp g2 hk⟩
  | wcoreR σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest t hbt' hr hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG
      (if rel y1.x.k.sched t.val = 1 then κ1.free t.val a else κ1.skip t.val a)
    exact ⟨_, .wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 t hbt' hr (fun f => f.elim) (fun f => f.elim) g2 hk⟩
  | wcoreP σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hpd hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG (κ1.charge t.val a)
    exact ⟨_, .wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt' c hc0 hr hpd g2 hk⟩
  | wcoreQ σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hbd hkt hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG (κ1.after t.val a)
    exact ⟨_, .wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt' c hc0 hr hp hbd hkt g2 hk⟩
  | wcoreQ2 σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hrp hep hpost hk hcv rr hrr ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted (nb := Rule.last.nobev) idG κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (nb := Rule.last.nobev) idG (κ1.after t.val a)
    exact ⟨_, .wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt' c hc0 hr hp hrp hep (fun f => f.elim) g2 hk⟩
  | hold nested rearm σ w a y h hs hw1 he ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨hj, _⟩ := B h
    have hJ := J hj
    have hcf : σ.b.cfg = σ1.b.cfg := hJ.1
    have ha1 : (hv σ.hw).basepri = bpB σ.b := by
      cases hw : w with
      | none => subst hw; exact ((hJ.2.2.2.1 rfl).2 hs).1.a1
      | some n =>
        subst hw
        obtain ⟨_, _, _, _, _, hW, _⟩ := hJ.2.2.2.2 n rfl
        exact (hW hs).1.a1
    obtain ⟨k1, k2, _, _⟩ := hold_core_spec (hv := hv) (pv := pv) (cv := cv) hbi rfl hNT htab hln
      (by rw [hcf]; exact hl) ha1 he
    have hev : EnvHw hv pv (DV ti tables) σ.hw hw1 :=
      ⟨by rw [k1], fun v _ => ⟨fun h => by rw [k2]; exact h, fun h => by rw [k2]; exact h⟩⟩
    cases w with
    | none => exact ⟨_, .env σ a a y κ0 h0 hs hw1 hev (fun u _ h => by rw [← k2]; exact h) rfl⟩
    | some n =>
      exact ⟨_, .wenv σ n a y κ0 h0 hs hw1 hev (fun u _ h => by rw [← k2]; exact h)
        (fun m _ h => by rw [← k2]; exact h)⟩

end last
end P18
