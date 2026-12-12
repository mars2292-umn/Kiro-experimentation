import Sched.Stale
import Sched.Defer
open Aeneas Aeneas.Std Result

/-!
# The stale stub's run with the deferred dispatch vectors charged (2026-12-11)

`Sched/Stale.lean`'s run gives the stale stub, the second entry of a Job's
own vector and the stub entries over an owed unwind their time.
`Sched/Defer.lean`'s run gives the entry of a deferred dispatch vector its
time, over the run without them. This file joins the two: the run of
`Stale.lean` with the transition `defer` of `Defer.lean`, and the bound of
`stage4N` over it.

- `XSt`: a state of `NStep`'s run and the Tasks whose vector was deferred
  since the waiting stub was taken (`ds`).
- `XStep`: `base`, a transition of `NStep` (the set is emptied by a
  transition from a state with no stub waiting); `reset`, the set emptied
  while no stub waits (bookkeeping); `defer`: while a stub of Task `t`
  waits and no Kernel section is in progress, the vector of a Task `u` of
  a higher Priority with a pending Release, not deferred since the stub
  was taken, is deferred: a section of `c ≤ Kd` on the account of the
  event source `q0`, and **the pending Release's execution allowance falls
  by `c`** (the transition asks that it holds more than `c`; the
  parameters that put one dispatch into it are those of the link).
- `xreach_inv`, `stage4X`: the invariants of `nstep_inv` along this run,
  the blocking allowance of a level above a waiting stub's Task being
  `B + (Dl - m) * Kd`, `m` the Tasks below the level deferred since the
  stub was taken (`mlow`), and the bound.

How the two arguments meet. `Stale.lean`'s invariant is proven one
transition at a time for any blocking allowance the fixed point holds
(`nstep_inv`), so inside a window it is applied with what is left of the
allowance. A deferred entry of a Task of the level is paid by that Task's
pending Release (`SD.defer_lvl`, `LWin.defer_lvl`); for a level above it,
while a stub of a Task below the level waits, it comes out of the blocking
allowance (`SD.defer_low`, `LWin.defer_low`), and such entries are of
distinct Tasks below the level other than the stub's (`mlow_bound`).
`Defer.lean` keeps the Release's allowance in a ghost (`ph`) and proves
the bound on a virtual state; here the allowance is part of the pending
execution itself, as for `rdrop`, so no virtual state is needed.

Handwritten; the two `SD` lemmas are the bodies of `LWin.defer_lvl` and
`LWin.defer_low` with the debt carried. No `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv)

variable {NT NR NL NP NS NE : Usize}

/-- A Task whose vector the controller can take is one of the
configuration's: its Priority is not 0. -/
theorem tk_lt {cfg : logic.Config NT NR NP} {s : logic.sched.Sched NT NR NL} {t : Nat}
    (h : Tk cfg (prio cfg t) s) : t < NT.val := by
  by_contra hc
  have hlen : cfg.tasks.val.length = NT.val := cfg.tasks.property
  have hnone : cfg.tasks.val[t]? = none := List.getElem?_eq_none (by omega)
  have h0 : prio cfg t = 0 := by unfold prio; rw [hnone]
  have := h.1
  omega

/-- `LWin.defer_lvl` with a debt kept back. -/
theorem SD.defer_lvl {cfg : logic.Config NT NR NP} {P : Params} {R i δ β : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} {u c q0 : Nat}
    (hu : u < NT.val) (hlv : prio cfg i ≤ prio cfg u) (hk : st.ks = 0) (hc : c < st.pend u)
    (hq0 : q0 < P.NQ)
    (h : SD cfg P R i dead δ β st) : SD cfg P R i dead δ β (deferSt st u c q0) := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hks : ∀ x, ksOf st x = 0 := fun x => by simp [ksOf, hk]
  refine ⟨s0, hs0, Nat.le_trans (Nat.add_le_add_right (Phi.shift
    (fun k => if k = u then c else 0)
    (fun k => if k = NT.val + q0 then c else 0) ?_ ?_) δ) hphi, ?_, ?_⟩
  · intro k _
    unfold wkOf
    by_cases hkt : k < NT.val
    · have hne : k ≠ NT.val + q0 := by omega
      simp only [hkt, ite_true, hne, ite_false, Nat.add_zero]
      by_cases hl : prio cfg i ≤ prio cfg k
      · simp only [hl, ite_true]
        unfold wkJ
        rw [hks, ksOf_defer, if_neg hne]
        show Function.update st.pend u (st.pend u - c) k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0) + (if k = u then c else 0)
          ≤ st.pend k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0)
        by_cases hku : k = u
        · subst hku
          simp only [Function.update_self, ite_true]
          omega
        · simp only [Function.update_of_ne hku, hku, ite_false]
          omega
      · have hku : k ≠ u := by
          intro e; rw [e] at hl; exact hl hlv
        simp only [hl, ite_false, hku]
        exact Nat.le_refl _
    · have hku : k ≠ u := by omega
      simp only [hkt, ite_false, hku, Nat.add_zero]
      show (if dead (k - NT.val) then 0 else wkS P (deferSt st u c q0) k)
        ≤ (if dead (k - NT.val) then 0 else wkS P st k) + (if k = NT.val + q0 then c else 0)
      cases hd : dead (k - NT.val) with
      | true => simp
      | false =>
        simp only [Bool.false_eq_true, ite_false]
        unfold wkS
        rw [hks, ksOf_defer]
        show (if k = NT.val + q0 then c else 0)
            + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
          ≤ 0 + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
            + (if k = NT.val + q0 then c else 0)
        omega
  · rw [Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) u,
      Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) (NT.val + q0)]
    simp only [Finset.mem_range]
    rw [if_pos (by omega), if_pos (by omega)]
  · intro hp
    apply hthird
    have hle : (deferSt st u c q0).pend i ≤ st.pend i := by
      show Function.update st.pend u (st.pend u - c) i ≤ st.pend i
      by_cases hiu : i = u
      · subst hiu; simp only [Function.update_self]; omega
      · simp only [Function.update_of_ne hiu]; exact Nat.le_refl _
    have : 0 < (deferSt st u c q0).pend i + st.run i := hp
    omega
  · unfold Blk at hblk ⊢
    rw [ksLow_zero hk] at hblk
    rw [ksLow_defer]
    exact hblk

/-- `LWin.defer_low` with a debt kept back. -/
theorem SD.defer_low {cfg : logic.Config NT NR NP} {P : Params} {R i δ β β' : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} {u c q0 : Nat}
    (w : Wf cfg P st) (htk : Tk cfg (prio cfg i) st.s)
    (hlow : prio cfg u < prio cfg i) (hk : st.ks = 0)
    (hq0 : q0 < P.NQ) (hcb : β' + c ≤ β)
    (h : SD cfg P R i dead δ β st) : SD cfg P R i dead δ β' (deferSt st u c q0) := by
  obtain ⟨s0, hs0, hphi, hthird, _⟩ := h
  have hks : ∀ x, ksOf st x = 0 := fun x => by simp [ksOf, hk]
  have hiu : i ≠ u := by intro e; rw [e] at hlow; omega
  refine ⟨s0, hs0, Nat.le_trans (Nat.add_le_add_right (Phi.shift (fun _ => 0)
    (fun k => if k = NT.val + q0 then c else 0) ?_ ?_) δ) hphi, ?_, ?_⟩
  · intro k _
    unfold wkOf
    by_cases hkt : k < NT.val
    · have hne : k ≠ NT.val + q0 := by omega
      simp only [hkt, ite_true, hne, ite_false, Nat.add_zero]
      by_cases hl : prio cfg i ≤ prio cfg k
      · have hku : k ≠ u := by
          intro e; rw [e] at hl; omega
        simp only [hl, ite_true]
        unfold wkJ
        rw [hks, ksOf_defer, if_neg hne]
        show Function.update st.pend u (st.pend u - c) k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0)
          ≤ st.pend k + st.run k + cred P st k + 0
            + (if st.jwait k then P.C k + Ojob P k else 0)
        simp only [Function.update_of_ne hku]
        exact Nat.le_refl _
      · simp only [hl, ite_false]
        exact Nat.le_refl _
    · simp only [hkt, ite_false, Nat.add_zero]
      show (if dead (k - NT.val) then 0 else wkS P (deferSt st u c q0) k)
        ≤ (if dead (k - NT.val) then 0 else wkS P st k) + (if k = NT.val + q0 then c else 0)
      cases hd : dead (k - NT.val) with
      | true => simp
      | false =>
        simp only [Bool.false_eq_true, ite_false]
        unfold wkS
        rw [hks, ksOf_defer]
        show (if k = NT.val + q0 then c else 0)
            + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
          ≤ 0 + (if st.ewait (k - NT.val) then P.EC (k - NT.val) else 0)
            + (if k = NT.val + q0 then c else 0)
        omega
  · rw [Finset.sum_ite_eq' (Finset.range (NT.val + P.NQ)) (NT.val + q0)]
    simp only [Finset.mem_range, Finset.sum_const_zero]
    rw [if_pos (by omega)]
    omega
  · intro hp
    apply hthird
    have : (deferSt st u c q0).pend i = st.pend i := by
      show Function.update st.pend u (st.pend u - c) i = st.pend i
      simp only [Function.update_of_ne hiu]
    have hp' : 0 < (deferSt st u c q0).pend i + st.run i := hp
    omega
  · unfold Blk
    rw [ksLow_defer]
    refine ⟨Nat.zero_le _, ?_⟩
    intro p hp
    exfalso
    obtain ⟨hl, hc, _⟩ := hp
    have := w.ceil_is.1 p hl
    have := htk.1
    have hc' : prio cfg i ≤ ceil cfg (lres st.s p) := hc
    omega

/-- The structure invariant after a deferred entry. -/
theorem Wf.deferSt {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) {u c q0 : Nat} (hu : u < NT.val) (hc : c < st.pend u) (hq0 : q0 < P.NQ) :
    Wf cfg P (deferSt st u c q0) :=
  { depth_le := w.depth_le, stk_lt := w.stk_lt, sorted := w.sorted, on_stack := w.on_stack,
    run_iff := w.run_iff,
    pend_iff := fun k hk => by
      show 0 < Function.update st.pend u (st.pend u - c) k ↔ _
      by_cases e : k = u
      · rw [e, Function.update_self]
        have := w.pend_iff u hu
        constructor
        · intro _; exact this.mp (by omega)
        · intro _; omega
      · rw [Function.update_of_ne e]; exact w.pend_iff k hk,
    ceil_is := w.ceil_is, ldep_lt := w.ldep_lt,
    ldep_mono := w.ldep_mono, srp := w.srp, allow_le := w.allow_le, jwait_inv := w.jwait_inv,
    ewait_inv := w.ewait_inv, rb_le := w.rb_le,
    kp_lt := fun _ => by show NT.val + q0 < NT.val + P.NQ; omega }

/-! ## The run -/

/-- A state of the stale stub's run and the Tasks deferred since the
waiting stub was taken. -/
structure XSt (NT NR NL : Usize) where
  n : NSt NT NR NL
  ds : Finset Nat

/-- One transition of the joined run. -/
inductive XStep (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) :
    XSt NT NR NL → XSt NT NR NL → Prop
  | base (n n' : NSt NT NR NL) (ds : Finset Nat) (h : NStep cfg P n n') :
      XStep cfg P q0 ⟨n, ds⟩ ⟨n', if n.x.late = none then ∅ else ds⟩
  | reset (n : NSt NT NR NL) (ds : Finset Nat) (hl : n.x.late = none) :
      XStep cfg P q0 ⟨n, ds⟩ ⟨n, ∅⟩
  | defer (st : St NT NR NL) (t u c : Nat) (owe bud rep : Nat → Bool) (ds : Finset Nat)
      (hk : st.ks = 0) (hu : u < NT.val) (hpr : prio cfg t < prio cfg u)
      (hrel : rel st.s u = 1) (hnd : u ∉ ds) (hc : c ≤ P.Kd) (hpd : c < st.pend u) :
      XStep cfg P q0 ⟨⟨⟨st, some t⟩, owe, bud, rep⟩, ds⟩
        ⟨⟨⟨deferSt st u c q0, some t⟩, owe, bud, rep⟩, insert u ds⟩

/-- The states the joined run reaches from boot. -/
inductive XReach (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) : XSt NT NR NL → Prop
  | boot (s0 : logic.sched.Sched NT NR NL) (h : logic.sched.Sched.new NL cfg = ok s0) :
      XReach cfg P q0 ⟨⟨⟨St.boot s0, none⟩, fun _ => false, fun _ => false, fun _ => false⟩, ∅⟩
  | step (x x' : XSt NT NR NL) (h : XReach cfg P q0 x) (hs : XStep cfg P q0 x x') :
      XReach cfg P q0 x'

/-- The states of `Run.lean` that run reaches. -/
def XRch (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) (st : St NT NR NL) : Prop :=
  ∃ x, XReach cfg P q0 x ∧ x.n.x.st = st

/-- A transition of the stale stub's run keeps the waiting stub's Task. -/
theorem nstep_late {cfg : logic.Config NT NR NP} {P : Params} {n n' : NSt NT NR NL}
    (hs : NStep cfg P n n') {t t' : Nat} (h1 : n.x.late = some t) (h2 : n'.x.late = some t') :
    t' = t := by
  cases hs <;> simp_all

/-- The structure invariant of `nstep_wf`, and: the deferred Tasks are of
the configuration and above the waiting stub's Task. -/
theorem xreach_wf {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {x : XSt NT NR NL} (hreach : XReach cfg P q0 x) :
    (Wf cfg P x.n.x.st ∧ (∀ u, x.n.owe u = true → u < NT.val ∧ rel x.n.x.st.s u ≠ 1) ∧
      (∀ u, x.n.bud u = true → x.n.owe u = true) ∧
      (∀ u, x.n.rep u = true → x.n.owe u = true) ∧
      (∀ t, x.n.x.late = some t → Tk cfg (prio cfg t) x.n.x.st.s)) ∧
    (∀ t, x.n.x.late = some t → ∀ u ∈ x.ds, u < NT.val ∧ prio cfg t < prio cfg u) := by
  induction hreach with
  | boot s0 h =>
    refine ⟨⟨Wf.boot h, ?_, ?_, ?_, ?_⟩, ?_⟩
    · intro u hu; simp at hu
    · intro u hu; simp at hu
    · intro u hu; simp at hu
    · intro t ht; cases ht
    · intro t ht; cases ht
  | step x x' hr hs ih =>
    obtain ⟨hw, hds⟩ := ih
    cases hs with
    | base n n' ds h =>
      refine ⟨nstep_wf hw h, ?_⟩
      intro t' ht' u hu
      dsimp only at hu ht' hds
      by_cases hln : n.x.late = none
      · rw [if_pos hln] at hu; simp at hu
      · rw [if_neg hln] at hu
        obtain ⟨t, ht⟩ := Option.ne_none_iff_exists'.mp hln
        have e := nstep_late h ht ht'
        rw [e]
        exact hds t ht u hu
    | reset n ds hl =>
      exact ⟨hw, fun t ht u hu => by simp at hu⟩
    | defer st t u c owe bud rep ds hk hu hpr hrel hnd hc hpd =>
      obtain ⟨w, ho, hbo, hro, htk⟩ := hw
      dsimp only at w ho hbo hro htk hds ⊢
      refine ⟨⟨w.deferSt hu hpd hq0, ho, hbo, hro, htk⟩, ?_⟩
      intro t' ht' v hv
      cases ht'
      rcases Finset.mem_insert.mp hv with e | hv'
      · rw [e]; exact ⟨hu, hpr⟩
      · exact hds t rfl v hv'

set_option maxHeartbeats 1600000 in
/-- **The invariants of `nstep_inv` in every state of the joined run**:
while a stub of a Task below the level waits, with the blocking allowance
whole but for one dispatch for each deferred entry of a Task below the
level. -/
theorem xreach_inv {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}
    {i R B Dl : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + Dl * P.Kd + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hDl : ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card ≤ Dl + 1)
    (hq0 : q0 < P.NQ) (hd0 : dead q0 = false)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, XRch cfg P q0 st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {x : XSt NT NR NL} (hreach : XReach cfg P q0 x) :
    ND dead x.n.x.st ∧ LD cfg P R i dead (dbt cfg P i x.n.owe x.n.bud x.n.rep) x.n.x.st ∧
    (∀ t, x.n.x.late = some t → prio cfg t < prio cfg i →
      WD cfg P R i dead (B + (Dl - mlow cfg i x.ds) * P.Kd) (dbt cfg P i x.n.owe x.n.bud x.n.rep)
        x.n.x.st) := by
  have hFixm : ∀ m, B + (Dl - m) * P.Kd + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R := by
    intro m
    have := Nat.mul_le_mul_right P.Kd (Nat.sub_le Dl m)
    omega
  have hB' : ∀ m k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r →
      P.L k r ≤ B + m * P.Kd := by
    intro m k r h1 h2 h3
    have : P.L k r ≤ B := hB k r h1 h2 h3
    omega
  induction hreach with
  | boot s0 h =>
    refine ⟨fun hx => absurd hx (Nat.lt_irrefl 0), ?_, fun t ht => by cases ht⟩
    exact LD.of_linv (Or.inl ⟨fun _ _ => rfl, Or.inl rfl⟩) (by unfold dbt debt budg repg; simp)
  | step x x' hr hs ih =>
    obtain ⟨hwq, hdsin⟩ := xreach_wf hq0 hr
    cases hs with
    | base n n' ds h =>
      dsimp only at ih hwq hdsin ⊢
      by_cases hln : n.x.late = none
      · rw [if_pos hln]
        have e0 : mlow cfg i (∅ : Finset Nat) = 0 := by simp [mlow]
        rw [e0]
        exact nstep_inv (Rch := XRch cfg P q0) hNT hprio hi hR hT (hB' _) (hFixm 0) (by omega)
          hdead ⟨_, hr, rfl⟩ hwq
          ⟨ih.1, ih.2.1, fun t ht => by rw [hln] at ht; cases ht⟩ h
      · rw [if_neg hln]
        exact nstep_inv (Rch := XRch cfg P q0) hNT hprio hi hR hT (hB' _) (hFixm _) (by omega)
          hdead ⟨_, hr, rfl⟩ hwq ih h
    | reset n ds hl =>
      dsimp only at ih ⊢
      exact ⟨ih.1, ih.2.1, fun t ht => by rw [hl] at ht; cases ht⟩
    | defer st t u c owe bud rep ds hk hu hpr hrel hnd' hc hpd =>
      obtain ⟨hnd, hl, hf⟩ := ih
      obtain ⟨w, ho, hbo, hro, htk⟩ := hwq
      dsimp only at hnd hl hf w ho hbo hro htk hdsin ⊢
      have htn : t < NT.val := tk_lt (htk t rfl)
      -- the window of a level above the stub's Task after the entry
      have hwin : prio cfg t < prio cfg i →
          WD cfg P R i dead (B + (Dl - mlow cfg i (insert u ds)) * P.Kd) (dbt cfg P i owe bud rep)
            (deferSt st u c q0) := by
        intro hlow
        have hl0 : lowk (deferSt st u c q0) = 0 := by
          unfold lowk deferSt
          dsimp only
          rw [if_neg (by omega)]
        rw [mlow_insert hnd']
        by_cases hlv : prio cfg i ≤ prio cfg u
        · rw [if_neg (by omega), Nat.add_zero]
          rcases hf t rfl hlow with ⟨hd0', hw, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
          · refine Or.inl ⟨hd0', LWin.defer_lvl hu hlv hk hpd hq0 hw, fun _ hkp => ?_⟩
            exfalso
            have : NT.val + q0 < NT.val := hkp
            omega
          · exact Or.inr ⟨e1, β, he1, hde, SD.defer_lvl hu hlv hk hpd hq0 hsd, by
              rw [hl0]; omega⟩
        · rw [if_pos (by omega)]
          have hb := mlow_bound (Dl := Dl) (ds := insert u ds) htn hlow (by
            intro v hv
            rcases Finset.mem_insert.mp hv with e1 | hv'
            · rw [e1]; exact ⟨hu, hpr⟩
            · exact hdsin t rfl v hv') hDl
          rw [mlow_insert hnd', if_pos (by omega)] at hb
          have hmul : (Dl - mlow cfg i ds) * P.Kd
              = (Dl - (mlow cfg i ds + 1)) * P.Kd + P.Kd := by
            have : Dl - mlow cfg i ds = (Dl - (mlow cfg i ds + 1)) + 1 := by omega
            rw [this, Nat.add_mul, Nat.one_mul]
          have htki : Tk cfg (prio cfg i) st.s := (htk t rfl).mono (Nat.le_of_lt hlow)
          rcases hf t rfl hlow with ⟨hd0', hw, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
          · refine Or.inl ⟨hd0', ?_, fun _ hkp => ?_⟩
            · exact LWin.defer_low (B := B + (Dl - mlow cfg i ds) * P.Kd) rfl hi hR hT
                (hB' _) (hFixm _) w htki (by omega) hk hq0
                (by show B + (Dl - (mlow cfg i ds + 1)) * P.Kd + P.Kt + c
                      ≤ B + (Dl - mlow cfg i ds) * P.Kd + P.Kt
                    omega) hw
            · exfalso
              have : NT.val + q0 < NT.val := hkp
              omega
          · refine Or.inr ⟨e1, β - c, he1, hde,
              SD.defer_low w htki (by omega) hk hq0 (by omega) hsd, ?_⟩
            rw [hl0]
            omega
      refine ⟨?_, ?_, ?_⟩
      · intro _ q hq
        have : NT.val + q0 = NT.val + q := hq
        have : q = q0 := by omega
        rw [this]; exact hd0
      · by_cases hlv : prio cfg i ≤ prio cfg u
        · by_cases hd0' : dbt cfg P i owe bud rep = 0
          · refine LD.of_linv ?_ hd0'
            have key : ∀ β, LWin cfg P R i dead β st →
                LWin cfg P R i dead β (deferSt st u c q0) :=
              fun β h => LWin.defer_lvl hu hlv hk hpd hq0 h
            rcases hl.1 hd0' with hq | ⟨s0, β, a1, a2, a3, a4⟩
            · exact (key 0 (Or.inl hq)).inv
            · exact (key β (Or.inr ⟨s0, a1, a2, a3, a4⟩)).inv
          · obtain ⟨β, hsd⟩ := hl.2 (by omega)
            exact LD.of_sd (SD.defer_lvl hu hlv hk hpd hq0 hsd) (Nat.le_refl _)
        · rcases hwin (by omega) with ⟨hd0', hw, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
          · exact LD.of_linv hw.inv hd0'
          · exact LD.of_sd hsd hde
      · intro t' ht' hlow
        cases ht'
        exact hwin hlow

/-- The structure invariant in every state of `XRch`. -/
theorem xrch_wf {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {st : St NT NR NL} (hreach : XRch cfg P q0 st) : Wf cfg P st := by
  obtain ⟨x, hr, rfl⟩ := hreach
  exact (xreach_wf hq0 hr).1.1

/-- **The bound of `stage4N` over the joined run**: the stale stub, the
second entry, the stub entries over an owed unwind and the deferred
dispatch vectors charged. Beside the hypotheses of `stage4N`: the fixed
point holds with `Dl` dispatches more in the blocking allowance, the Tasks
below Task `i` number at most `Dl + 1`, and `q0` is an event source the
analysis counts. -/
theorem stage4X {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}
    {i R B Dl : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + Dl * P.Kd + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hDl : ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card ≤ Dl + 1)
    (hq0 : q0 < P.NQ) (hd0 : dead q0 = false)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, XRch cfg P q0 st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st : St NT NR NL} (hreach : XRch cfg P q0 st) (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + P.J i + R := by
  obtain ⟨x, hr, rfl⟩ := hreach
  have hl := (xreach_inv hNT hprio hi hR hT hB hFix hKd hDl hq0 hd0 hdead hr).2.1
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  have hwk : 0 < wkOf cfg P i dead x.n.x.st i := by
    unfold wkOf
    simp only [hi, ite_true, Nat.le_refl]
    unfold wkJ
    omega
  have hinv : LInv cfg P R i dead x.n.x.st := by
    by_cases hd0' : dbt cfg P i x.n.owe x.n.bud x.n.rep = 0
    · exact hl.1 hd0'
    · obtain ⟨β, hsd⟩ := hl.2 (by omega)
      exact hsd.linv
  rcases hinv with hq | ⟨s0, β, hs0, hphi, hthird, _⟩
  · have := hq.1 i hil; omega
  · obtain ⟨a, ha, hsa⟩ := hthird hpos
    have := Phi.busy_lt (Finset.mem_range.mpr (by omega)) hwk hphi
    exact ⟨a, ha, by omega⟩

end P18
