import Sched.Stage
open Aeneas Aeneas.Std Result

/-!
# The run with a late dispatch (the 5.8a entry window)

`Sched/Run.lean`'s run dispatches only the eligible Task of highest
Priority. On the hardware a dispatch stub can be interrupted at its entry
instruction by a Kernel-level interrupt whose entry releases a Task of a
higher Priority; the stub's core then dispatches its own Task, still
eligible, on a state where another Task has the highest Priority (the
finding of 2026-11-29, `Sched/NvicPending.lean`).

This file adds that execution to the run and proves the bound of `stage4`
for it, under one more hypothesis: the blocking allowance `B` of the Task
under analysis is at least one dispatch (`P.Kd ≤ B`).

- `LSt`: a state of `Run.lean` and the Task of a dispatch stub that has
  been taken and whose core has not run yet (`late`).
- `LStep`: every transition of `Step` while no stub waits (`base`); a stub
  taken for the eligible Task of highest Priority, at one instant, with no
  Kernel section in progress (`take`); while the stub waits, only what a
  Kernel-level interrupt's entry does (`ev`: arrivals, the entries of event
  sources and their time, the Health_Monitor's responses; `EvStep`); the
  stub's core, which dispatches its Task if the eligibility test still
  accepts it, whatever else is eligible (`ldisp`).
- Not a transition: a stub whose Task the test no longer accepts when its
  core runs (a response inside the nested entry dropped its Release). Its
  time has no account here.

The argument: when the stub is taken its Task is the eligible Task of
highest Priority, so every level above it is quiet and the Kernel executes
nothing; from there to the stub's core only event entries run, so a window
of such a level that begins meanwhile still has its whole blocking
allowance `B + Kt` when the core dispatches (`full_step`), and the
dispatch, at most `Kd`, is taken from it (`level_ldisp_low`). No lock entry
blocks the level at that instant (the stub's Task is eligible, so the
System_Ceiling is below its Priority): the dispatch is the only blocking
of that window, and the allowance stays a maximum, not a sum.

The cases of `full_step`, `Wf.ldisp` and `level_ldisp` are those of
`level_step` and `Wf.step` (`Sched/Stage.lean`, `Sched/Run.lean`) for the
same transitions, with the allowance fixed.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv)

variable {NT NR NL NP NS NE : Usize}

/-- What a Kernel-level interrupt's entry does to the run: the transitions
of `Step` that are an arrival, an event source's entry, a unit of such an
entry's Kernel section, or a Health_Monitor response. -/
inductive EvStep (cfg : logic.Config NT NR NP) (P : Params) : St NT NR NL → St NT NR NL → Prop
  | jarrive (st : St NT NR NL) (t : Nat) (ht : t < NT.val)
      (hsp : ∀ r, st.jl t = some r → r + P.T t ≤ st.now) :
      EvStep cfg P st { st with
        jl := Function.update st.jl t (some st.now),
        jwait := Function.update st.jwait t true }
  | earrive (st : St NT NR NL) (q : Nat) (hq : q < P.NQ)
      (hsp : ∀ r, st.el q = some r → r + P.ET q ≤ st.now) :
      EvStep cfg P st { st with
        el := Function.update st.el q (some st.now),
        ewait := Function.update st.ewait q true }
  | erel (st : St NT NR NL) (q : Nat) (t : U8) (d c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true)
      (hrel : P.relOf q = some t.val) (hj : st.jwait t.val = true)
      (hd1 : 1 ≤ d) (hd2 : d ≤ P.C t.val) (hc : c ≤ P.EC q)
      (hs : logic.sched.Sched.make_pending st.s cfg t = ok s') :
      EvStep cfg P st { st with
        s := s', ewait := Function.update st.ewait q false,
        jwait := Function.update st.jwait t.val false,
        pend := Function.update st.pend t.val (st.pend t.val + d),
        ks := c, kp := NT.val + q }
  | eplain (st : St NT NR NL) (q c : Nat)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true) (hc : c ≤ P.EC q)
      (hdl : ∀ t, P.dlOf q = some t → ∃ a, st.jl t = some a ∧ a + P.D t ≤ st.now ∧
        (0 < st.pend t + st.run t ∨ st.jwait t = true)) :
      EvStep cfg P st { st with
        ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q }
  | edefer (st : St NT NR NL) (q : Nat) (t : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true)
      (hrel : P.relOf q = some t.val) (hc : c ≤ P.EC q)
      (hr0 : rel st.s t.val = 0)
      (hs : logic.sched.Sched.defer st.s cfg t = ok s') :
      EvStep cfg P st { st with
        s := s', ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q }
  | ktick (st : St NT NR NL) (hk : 0 < st.ks) (hj : JitterOk P st) :
      EvStep cfg P st { st with now := st.now + 1, ks := st.ks - 1 }
  | kend (st : St NT NR NL) (r : Usize) (s' : logic.sched.Sched NT NR NL)
      (hs : logic.sched.Sched.finish_top st.s cfg = ok (r, s')) :
      EvStep cfg P st { st with
        s := s', run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0 }
  | kkill (st : St NT NR NL) (p : Usize) (s' : logic.sched.Sched NT NR NL)
      (hp : p.val < st.s.depth.val)
      (hs : logic.sched.Sched.kill st.s cfg p = ok s') :
      EvStep cfg P st { st with
        s := s', run := Function.update st.run (stk st.s p.val) 0 }
  | kclear (st : St NT NR NL) (t : U8) (s' : logic.sched.Sched NT NR NL)
      (hs : logic.sched.Sched.clear_release st.s cfg t = ok s') :
      EvStep cfg P st { st with
        s := s', pend := Function.update st.pend t.val 0 }

theorem EvStep.step {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : EvStep cfg P st st') : Step cfg P st st' := by
  cases h with
  | jarrive t ht hsp => exact Step.jarrive st t ht hsp
  | earrive q hq hsp => exact Step.earrive st q hq hsp
  | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs =>
    exact Step.erel st q t d c s' hq hk hw hrel hj hd1 hd2 hc hs
  | eplain q c hq hk hw hc hdl => exact Step.eplain st q c hq hk hw hc hdl
  | edefer q t c s' hq hk hw hrel hc hr0 hs => exact Step.edefer st q t c s' hq hk hw hrel hc hr0 hs
  | ktick hk hj => exact Step.ktick st hk hj
  | kend r s' hs => exact Step.kend st r s' hs
  | kkill p s' hp hs => exact Step.kkill st p s' hp hs
  | kclear t s' hs => exact Step.kclear st t s' hs

/-- A state of the run and the Task of a dispatch stub taken and not yet
run. -/
structure LSt (NT NR NL : Usize) where
  st : St NT NR NL
  late : Option Nat

/-- One transition of the run with a late dispatch. -/
inductive LStep (cfg : logic.Config NT NR NP) (P : Params) : LSt NT NR NL → LSt NT NR NL → Prop
  | base (st st' : St NT NR NL) (h : Step cfg P st st') : LStep cfg P ⟨st, none⟩ ⟨st', none⟩
  | take (st : St NT NR NL) (t : Nat) (hk : st.ks = 0) (he : Elig cfg st.s t)
      (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t) :
      LStep cfg P ⟨st, none⟩ ⟨st, some t⟩
  | ev (st st' : St NT NR NL) (t : Nat) (h : EvStep cfg P st st') :
      LStep cfg P ⟨st, some t⟩ ⟨st', some t⟩
  | ldisp (st : St NT NR NL) (t : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hk : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
      (hs : logic.sched.Sched.start st.s cfg t = ok s') :
      LStep cfg P ⟨st, some t.val⟩ ⟨
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 }, none⟩

/-- The states the run with a late dispatch reaches from boot. -/
inductive LReach (cfg : logic.Config NT NR NP) (P : Params) : LSt NT NR NL → Prop
  | boot (s0 : logic.sched.Sched NT NR NL) (h : logic.sched.Sched.new NL cfg = ok s0) :
      LReach cfg P ⟨St.boot s0, none⟩
  | step (x x' : LSt NT NR NL) (h : LReach cfg P x) (hs : LStep cfg P x x') : LReach cfg P x'

/-- The states of `Run.lean` that run reaches, with or without a stub
waiting. -/
def LRch (cfg : logic.Config NT NR NP) (P : Params) (st : St NT NR NL) : Prop :=
  ∃ l, LReach cfg P ⟨st, l⟩

/-- Every run of `Run.lean` is one with a late dispatch (no stub is ever
taken apart from its core). -/
theorem Reach.lreach {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (h : Reach cfg P st) : LReach cfg P ⟨st, none⟩ := by
  induction h with
  | boot s0 h => exact LReach.boot s0 h
  | step st st' _ hs ih => exact LReach.step _ _ ih (LStep.base st st' hs)

/-- The structure invariant after a dispatch of an eligible Task, whatever
else is eligible (the dispatch case of `Wf.step`, which does not use that
the Task has the highest Priority). -/
theorem Wf.ldisp {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) (t : U8) (c : Nat) {s' : logic.sched.Sched NT NR NL}
    (hk0 : st.ks = 0) (he : Elig cfg st.s t.val)
    (hs : logic.sched.Sched.start st.s cfg t = ok s') :
    Wf cfg P
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } := by
  obtain ⟨_, hr1, hj0, hcl, htop⟩ := elig_views.mp he
  obtain ⟨ht, hdl, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, w.jwait_inv, w.ewait_inv, ?_, ?_⟩ <;>
    dsimp only
  · rw [hdep]; omega
  · intro p hp; rw [hstk]; rw [hdep] at hp
    by_cases h : p = st.s.depth.val
    · simp only [h, ite_true]; exact ht
    · simp only [h, ite_false]; exact w.stk_lt p (by omega)
  · intro p q hpq hq; rw [hstk, hstk]; rw [hdep] at hq
    have hp : p ≠ st.s.depth.val := by omega
    simp only [hp, ite_false]
    by_cases h : q = st.s.depth.val
    · simp only [h, ite_true]
      rcases htop with h0 | h1
      · omega
      · by_cases hp1 : p = st.s.depth.val - 1
        · rw [hp1]; exact h1
        · exact Nat.lt_trans (w.sorted p (st.s.depth.val - 1) (by omega) (by omega)) h1
    · simp only [h, ite_false]; exact w.sorted p q hpq (by omega)
  · intro k hk; rw [hjob, hdep]
    by_cases h : k = t.val
    · simp only [h, ite_true]
      constructor
      · intro _; exact ⟨st.s.depth.val, by omega, by rw [hstk]; simp⟩
      · intro _; omega
    · simp only [h, ite_false]
      rw [w.on_stack k hk]
      constructor
      · rintro ⟨p, hp, hpk⟩
        refine ⟨p, by omega, ?_⟩
        rw [hstk]; simp only [show p ≠ st.s.depth.val by omega, ite_false]; exact hpk
      · rintro ⟨p, hp, hpk⟩
        rw [hstk] at hpk
        by_cases hpd : p = st.s.depth.val
        · simp only [hpd, ite_true] at hpk; exact absurd hpk.symm h
        · simp only [hpd, ite_false] at hpk; exact ⟨p, by omega, hpk⟩
  · intro k hk; rw [hjob]
    by_cases h : k = t.val
    · subst h
      have := (w.pend_iff t.val ht).mpr hr1
      simp [Function.update]; exact this
    · rw [Function.update_of_ne h]; simp only [h, ite_false]; exact w.run_iff k hk
  · intro k hk; rw [hrl]
    by_cases h : k = t.val
    · subst h; simp [Function.update]
    · rw [Function.update_of_ne h]; simp only [h, ite_false]; exact w.pend_iff k hk
  · rw [hll, hlc]; exact w.ceil_is.same hlr
  · intro p hp; rw [hld, hdep]; rw [hll] at hp; have := w.ldep_lt p hp; omega
  · intro p q hpq hq; rw [hld, hld]; rw [hll] at hq; exact w.ldep_mono p q hpq hq
  · intro p q hp hq hpq; rw [hll] at hp; rw [hdep] at hq; rw [hld] at hpq
    rw [hlr, hstk]
    by_cases h : q = st.s.depth.val
    · simp only [h, ite_true]
      have := w.ceil_is.1 p hp
      omega
    · simp only [h, ite_false]; exact w.srp p q hp (by omega) hpq
  · intro p hp; rw [hll] at hp; rw [hld, hlr, hstk]
    have := w.ldep_lt p hp
    simp only [show ldep st.s p ≠ st.s.depth.val by omega, ite_false]
    exact w.allow_le p hp
  · intro k
    by_cases h : k = t.val
    · subst h; simp
    · rw [Function.update_of_ne h]; exact w.rb_le k
  · intro _; omega

theorem lreach_wf {cfg : logic.Config NT NR NP} {P : Params} {x : LSt NT NR NL}
    (hreach : LReach cfg P x) : Wf cfg P x.st := by
  induction hreach with
  | boot s0 h => exact Wf.boot h
  | step x x' _ hs ih =>
    cases hs with
    | base st st' h => exact ih.step h
    | take st t hk he hmax => exact ih
    | ev st st' t h => exact ih.step h.step
    | ldisp st t c s' hk he hc hs => exact Wf.ldisp ih t c hk he hs

/-- While a stub waits, a Kernel section in progress is on an event
source's account: none is in progress when the stub is taken, and only
event entries begin one from there on. -/
theorem lreach_src {cfg : logic.Config NT NR NP} {P : Params} {x : LSt NT NR NL}
    (hreach : LReach cfg P x) : x.late ≠ none → 0 < x.st.ks → NT.val ≤ x.st.kp := by
  induction hreach with
  | boot s0 h => intro h; exact absurd rfl h
  | step x x' _ hs ih =>
    cases hs with
    | base st st' h => intro h; exact absurd rfl h
    | take st t hk he hmax =>
      intro _ hk'
      dsimp only at hk'
      omega
    | ev st st' t h =>
      intro _
      have ih' := ih (by simp)
      dsimp only at ih' ⊢
      cases h with
      | jarrive t ht hsp => exact ih'
      | earrive q hq hsp => exact ih'
      | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs => intro _; dsimp only; omega
      | eplain q c hq hk hw hc hdl => intro _; dsimp only; omega
      | edefer q t c s' hq hk hw hrel hc hr0 hs => intro _; dsimp only; omega
      | ktick hk hj => intro _; exact ih' hk
      | kend r s' hs => exact ih'
      | kkill p s' hp hs => exact ih'
      | kclear t s' hs => exact ih'
    | ldisp st t c s' hk he hc hs => intro h; exact absurd rfl h

/-- The window invariant of Task `i`'s level with the blocking allowance
given: `LInv` with `β` fixed. -/
def LWin (cfg : logic.Config NT NR NP) (P : Params) (R i : Nat) (dead : Nat → Bool) (β : Nat)
    (st : St NT NR NL) : Prop :=
  Quiet cfg i st ∨ ∃ s0, s0 ≤ st.now ∧
    Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
      (lastOf st) (wkOf cfg P i dead st) ≤ R ∧
    (0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ s0 ≤ a + P.J i) ∧ Blk cfg P i st β

theorem LWin.inv {cfg : logic.Config NT NR NP} {P : Params} {R i β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : LWin cfg P R i dead β st) : LInv cfg P R i dead st := by
  rcases h with h | ⟨s0, a, b, c, d⟩
  · exact Or.inl h
  · exact Or.inr ⟨s0, β, a, b, c, d⟩

/-- A Kernel-level interrupt's entry keeps the window invariant with the
whole blocking allowance: none of its transitions takes blocking time. -/
theorem full_step {cfg : logic.Config NT NR NP} {P : Params} {i R B β : Nat} {dead : Nat → Bool}
    {Rch : St NT NR NL → Prop} (hβ : β = B + P.Kt)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, Rch st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st st' : St NT NR NL} (hreach : Rch st) (w : Wf cfg P st) (hnd : ND dead st)
    (hsrc : 0 < st.ks → NT.val ≤ st.kp)
    (hs : EvStep cfg P st st') (h : LWin cfg P R i dead β st) : LWin cfg P R i dead β st' := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  by_cases hq' : Quiet cfg i st'
  · exact Or.inl hq'
  have hex : (st.ks = 0 ∨ ¬ Quiet cfg i st) → ∃ s0, s0 ≤ st.now ∧ st.now < s0 + R ∧
      Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
        (lastOf st) (wkOf cfg P i dead st) ≤ R ∧
      (0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ s0 ≤ a + P.J i) ∧
      Blk cfg P i st β := by
    intro hor
    by_cases hQ : Quiet cfg i st
    · have hk : st.ks = 0 := by
        rcases hor with h | h
        · exact h
        · exact absurd hQ h
      obtain ⟨hphi, hblk⟩ := anchor w hR hT hB hFix hQ hk
      subst hβ
      exact ⟨st.now, Nat.le_refl _, by omega, hphi,
        fun hx => by have := hQ.1 i hil; omega, hblk⟩
    · rcases h with hq | ⟨s0, a, b, c', e⟩
      · exact absurd hq hQ
      · obtain ⟨x, hx, hpos⟩ := busy_wk w hnd hQ
        exact ⟨s0, a, Phi.busy_lt hx hpos b, b, c', e⟩
  cases hs with
  | jarrive t ht hsp =>
    have hnq : ¬ Quiet cfg i st := fun hQ => hq' hQ
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    refine Or.inr ⟨s0, hs0, ?_, ?_, hblk⟩
    · have hl : lastOf { st with
            jl := Function.update st.jl t (some st.now),
            jwait := Function.update st.jwait t true }
          = Function.update (lastOf st) t (some st.now) := by
        funext x
        unfold lastOf
        by_cases hxt : x = t
        · subst hxt; simp [ht]
        · rw [Function.update_of_ne hxt]
          by_cases hx : x < NT.val
          · simp only [hx, ite_true]; exact Function.update_of_ne hxt _ _
          · simp only [hx, ite_false]
      dsimp only
      rw [hl]
      refine Nat.le_trans (Phi.arrive (Finset.mem_range.mpr (by omega)) (hT t (by omega))
        ?_ ?_ ?_ hlt) hphi
      · unfold wkOf costOf
        simp only [ht, ite_true]
        by_cases hl : prio cfg i ≤ prio cfg t
        · simp only [hl, ite_true]
          unfold wkJ cred remJ ksOf
          simp only [Function.update_self, ite_true]
          omega
        · simp only [hl, ite_false]; omega
      · intro x _ hxt
        unfold wkOf wkJ wkS cred remJ ksOf
        simp only [Function.update_of_ne hxt]
      · intro r hr
        unfold lastOf at hr
        simp only [ht, ite_true] at hr
        unfold perOf; simp only [ht, ite_true]
        exact hsp r hr
    · dsimp only
      intro hx
      by_cases hit : i = t
      · subst hit; exact ⟨st.now, by simp, by omega⟩
      · rw [Function.update_of_ne hit]; exact hthird hx
  | earrive q hq hsp =>
    have hnq : ¬ Quiet cfg i st := fun hQ => hq' hQ
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    refine Or.inr ⟨s0, hs0, ?_, hthird, hblk⟩
    have hnlt : ¬ (NT.val + q < NT.val) := by omega
    have hl : lastOf { st with
          el := Function.update st.el q (some st.now),
          ewait := Function.update st.ewait q true }
        = Function.update (lastOf st) (NT.val + q) (some st.now) := by
      funext x
      unfold lastOf
      by_cases hxt : x = NT.val + q
      · subst hxt; simp
      · rw [Function.update_of_ne hxt]
        by_cases hx : x < NT.val
        · simp only [hx, ite_true]
        · simp only [hx, ite_false]; exact Function.update_of_ne (by omega) _ _
    dsimp only
    rw [hl]
    refine Nat.le_trans (Phi.arrive (Finset.mem_range.mpr (by omega)) (hT _ (by omega))
      ?_ ?_ ?_ hlt) hphi
    · unfold wkOf costOf
      simp only [hnlt, ite_false, Nat.add_sub_cancel_left]
      cases hd : dead q
      · simp only [Bool.false_eq_true, ite_false]
        unfold wkS ksOf
        simp only [Nat.add_sub_cancel_left, Function.update_self, ite_true]
        omega
      · simp
    · intro x _ hxt
      unfold wkOf wkJ wkS cred remJ ksOf
      by_cases hx : x < NT.val
      · simp only [hx, ite_true]
      · simp only [hx, ite_false]
        simp only [Function.update_of_ne (show x - NT.val ≠ q by omega)]
    · intro r hr
      unfold lastOf at hr
      simp only [hnlt, ite_false, Nat.add_sub_cancel_left] at hr
      unfold perOf; simp only [hnlt, ite_false, Nat.add_sub_cancel_left]
      exact hsp r hr
  | erel q t d c s' hq hk0 hw hrel hj hd1 hd2 hc hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := make_pending_views hs
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inl hk0)
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true => have := (hdead q hd).1; rw [this] at hrel; cases hrel
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
    · intro hx hl
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkJ
      rw [hk1]
      unfold cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, hj, ite_true, Bool.false_eq_true, ite_false]
        split <;> omega
      · simp only [Function.update_of_ne hxt, hxt, ite_false]
        omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · dsimp only
      intro hx
      by_cases hit : i = t.val
      · obtain ⟨a, ha, hja⟩ := w.jwait_inv t.val hj
        rw [hit]; exact ⟨a, ha, by omega⟩
      · rw [Function.update_of_ne hit] at hx; exact hthird hx
    · have hbl : ∀ p, blocking cfg i s' p ↔ blocking cfg i st.s p := by
        intro p; unfold blocking; rw [hll, hlr, hld, hstk]
      have hκ' : ksLow cfg i { st with
          s := s', ewait := Function.update st.ewait q false,
          jwait := Function.update st.jwait t.val false,
          pend := Function.update st.pend t.val (st.pend t.val + d),
          ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; rw [hld, hstk]; omega
      · rw [hκ']; omega
  | eplain q c hq hk0 hw hc hdl =>
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inl hk0)
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true =>
        obtain ⟨_, t, ht, hall⟩ := hdead q hd
        obtain ⟨a, ha, hle, hun⟩ := hdl t ht
        have := hall st hreach a ha hun
        omega
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, hthird, ?_⟩
    · intro hx hl
      unfold wkJ cred remJ ksOf
      dsimp only
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · have hκ' : ksLow cfg i { st with
          ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, hp⟩) (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; omega
      · rw [hκ']; omega
  | edefer q t c s' hq hk0 hw hrel hc hr0 hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := defer_views hs
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inl hk0)
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true => have := (hdead q hd).1; rw [this] at hrel; cases hrel
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, hthird, ?_⟩
    · intro hx hl
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [ite_true, show ¬ ((2 : Nat) = 1) by omega, ite_false]
        omega
      · simp only [hxt, ite_false]
        omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · have hbl : ∀ p, blocking cfg i s' p ↔ blocking cfg i st.s p := by
        intro p; unfold blocking; rw [hll, hlr, hld, hstk]
      have hκ' : ksLow cfg i { st with
          s := s', ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; rw [hld, hstk]; omega
      · rw [hκ']; omega
  | ktick hk0 hj =>
    have hnq : ¬ Quiet cfg i st := by
      intro hQ
      apply hq'
      refine ⟨hQ.1, ?_⟩
      rcases hQ.2 with h0 | hl
      · omega
      · exact Or.inr hl
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    have hkp := w.kp_lt hk0
    have hlow : ¬ lowJob cfg i st := fun h => by have := h.1; have := hsrc hk0; omega
    have hκ : ksLow cfg i st = 0 := ksLow_of_not_low hlow
    have hκ' : ksLow cfg i { st with now := st.now + 1, ks := st.ks - 1 } = 0 :=
      ksLow_of_not_low hlow
    refine Or.inr ⟨s0, by dsimp only; omega, ?_, hthird, ?_⟩
    · dsimp only
      refine Nat.le_trans (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
        (Or.inl ⟨⟨st.kp, Finset.mem_range.mpr hkp, ?_⟩, Nat.le_refl _⟩)) hphi
      · intro hx hl
        unfold wkJ cred remJ ksOf
        dsimp only
        by_cases hkx : st.kp = x
        · subst hkx; simp only [↓reduceIte]; omega
        · simp only [hkx, ↓reduceIte]; omega
      · intro hx hd
        unfold wkS ksOf
        dsimp only
        by_cases hkx : st.kp = x
        · subst hkx; simp only [↓reduceIte]; omega
        · simp only [hkx, ↓reduceIte]; omega
      · unfold wkOf
        by_cases hx : st.kp < NT.val
        · have hl : prio cfg i ≤ prio cfg st.kp := by
            by_contra hc; exact hlow ⟨hx, by omega⟩
          simp only [hx, ite_true, hl]
          unfold wkJ cred remJ ksOf
          dsimp only
          simp only [ite_true]
          omega
        · have hd := hnd hk0 (st.kp - NT.val) (by omega)
          simp only [hx, ite_false, hd, Bool.false_eq_true]
          unfold wkS ksOf
          dsimp only
          simp only [ite_true]
          omega
    · unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, hp⟩) (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ', hκ]; unfold bv; dsimp only; omega
      · rw [hκ']; omega
  | kend r s' hs =>
    obtain ⟨h1, h2, h3, hrel, hjob, hstk, hdep, hlr, hld, hn, hpop, hkeep, hcl⟩ :=
      finish_top_views hs
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s (st.s.depth.val - 1)) 0) k ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s (st.s.depth.val - 1)
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hnq : ¬ Quiet cfg i st := by
      intro hQ; apply hq'
      refine ⟨?_, hQ.2⟩
      intro k hk
      have := hQ.1 k hk
      have := hle k
      dsimp only
      omega
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    have hbl : ∀ q, blocking cfg i s' q ↔ (blocking cfg i st.s q ∧ q < s'.lock_len.val) := by
      intro q
      unfold blocking
      rw [hlr, hld, hstk]
      constructor
      · rintro ⟨hq, hcq, hp⟩; exact ⟨⟨by omega, hcq, hp⟩, hq⟩
      · rintro ⟨⟨_, hcq, hp⟩, hq⟩; exact ⟨hq, hcq, hp⟩
    have hκ' : ksLow cfg i { st with
        s := s', run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0 } = ksLow cfg i st := rfl
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrel, hjob]
      by_cases hxt : x = stk st.s (st.s.depth.val - 1)
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, ((hbl q).mp hq).1⟩)
        (fun p0 q hp0 hq hle' => (hbl p0).mpr ⟨hp0, by have := ((hbl q).mp hq).2; omega⟩)
        ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1
  | kkill p s' hp hs =>
    obtain ⟨ht, hrel, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := kill_views hs
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s p.val) 0) k
        ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s p.val
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hnq : ¬ Quiet cfg i st := by
      intro hQ; apply hq'
      refine ⟨?_, hQ.2⟩
      intro k hk
      have := hQ.1 k hk
      have := hle k
      dsimp only
      omega
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
      intro q; unfold blocking; rw [hll, hlr, hld, hstk]
    have hκ' : ksLow cfg i { st with
        s := s', run := Function.update st.run (stk st.s p.val) 0 } = ksLow cfg i st := rfl
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrel, hjob]
      by_cases hxt : x = stk st.s p.val
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((2 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, (hbl q).mp hq⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1
  | kclear t s' hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := clear_release_views hs
    have hle : ∀ k, (Function.update st.pend t.val 0) k + st.run k ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = t.val
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hnq : ¬ Quiet cfg i st := by
      intro hQ; apply hq'
      refine ⟨?_, hQ.2⟩
      intro k hk
      have := hQ.1 k hk
      have := hle k
      dsimp only
      omega
    obtain ⟨s0, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inr hnq)
    have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
      intro q; unfold blocking; rw [hll, hlr, hld, hstk]
    have hκ' : ksLow cfg i { st with
        s := s', pend := Function.update st.pend t.val 0 } = ksLow cfg i st := rfl
    refine Or.inr ⟨s0, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, (hbl q).mp hq⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1

/-- The window invariant after a dispatch of an eligible Task of the level
(the dispatch case of `level_step` for such a Task, which does not use that
the Task has the highest Priority). -/
theorem level_ldisp {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    {st : St NT NR NL} (w : Wf cfg P st) (hnd : ND dead st)
    (t : U8) (c : Nat) {s' : logic.sched.Sched NT NR NL}
    (hk0 : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
    (hs : logic.sched.Sched.start st.s cfg t = ok s')
    (hlv : prio cfg i ≤ prio cfg t.val)
    (h : LInv cfg P R i dead st) :
    LInv cfg P R i dead
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  by_cases hq' : Quiet cfg i
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 }
  · exact Or.inl hq'
  have hex : (st.ks = 0 ∨ ¬ Quiet cfg i st) → ∃ s0 β, s0 ≤ st.now ∧ st.now < s0 + R ∧
      Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
        (lastOf st) (wkOf cfg P i dead st) ≤ R ∧
      (0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ s0 ≤ a + P.J i) ∧
      Blk cfg P i st β := by
    intro hor
    by_cases hQ : Quiet cfg i st
    · have hk : st.ks = 0 := by
        rcases hor with h | h
        · exact h
        · exact absurd hQ h
      obtain ⟨hphi, hblk⟩ := anchor w hR hT hB hFix hQ hk
      exact ⟨st.now, B + P.Kt, Nat.le_refl _, by omega, hphi,
        fun hx => by have := hQ.1 i hil; omega, hblk⟩
    · rcases h with hq | ⟨s0, β, a, b, c', e⟩
      · exact absurd hq hQ
      · obtain ⟨x, hx, hpos⟩ := busy_wk w hnd hQ
        exact ⟨s0, β, a, Phi.busy_lt hx hpos b, b, c', e⟩
  have helig := he
  obtain ⟨htn, hr1, hj0, _, _⟩ := elig_views.mp helig
  obtain ⟨_, _, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
  have hrun : st.run t.val = 0 := by
    by_contra hcr
    have := (w.run_iff _ htn).mp (by omega)
    omega
  obtain ⟨s0, β, hs0, hlt, hphi, hthird, hblk⟩ := hex (Or.inl hk0)
  have hrem : ∀ k, (Function.update st.pend t.val 0) k
      + (Function.update st.run t.val (st.pend t.val)) k = st.pend k + st.run k := by
    intro k
    by_cases hkt : k = t.val
    · subst hkt; simp [hrun]
    · simp [Function.update_of_ne hkt]
  refine Or.inr ⟨s0, β, hs0,
    Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
  · intro hx hl
    have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
    unfold wkJ
    rw [hk1]
    unfold cred remJ ksOf
    dsimp only
    rw [hrl, hjob]
    by_cases hxt : x = t.val
    · subst hxt
      simp only [Function.update_self, hr1, hj0, hrun, ↓reduceIte,
        show ¬ ((0 : Nat) = 1) by omega]
      unfold Ojob
      omega
    · have hne' : ¬ (t.val = x) := fun e => hxt e.symm
      simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
      omega
  · intro hx hd
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (t.val = x) by omega, ↓reduceIte]
    omega
  · dsimp only
    intro hx
    rw [hrem] at hx
    exact hthird hx
  · have hstk' : ∀ q, q < st.s.lock_len.val → stk s' (ldep st.s q) = stk st.s (ldep st.s q) := by
      intro q hq
      rw [hstk]
      have := w.ldep_lt q hq
      simp only [show ldep st.s q ≠ st.s.depth.val by omega, ite_false]
    have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
      intro q; unfold blocking; rw [hll, hlr, hld]
      constructor
      · rintro ⟨hq, hcq, hp⟩; exact ⟨hq, hcq, by rw [← hstk' q hq]; exact hp⟩
      · rintro ⟨hq, hcq, hp⟩; exact ⟨hq, hcq, by rw [hstk' q hq]; exact hp⟩
    have hnt : ∀ q, q < st.s.lock_len.val → stk st.s (ldep st.s q) ≠ t.val := by
      intro q hq e
      have := (w.on_stack t.val htn).mpr ⟨ldep st.s q, w.ldep_lt q hq, e⟩
      exact this hj0
    have hκ' : ksLow cfg i { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } = 0 :=
      ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
    unfold Blk
    refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
      (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
    · intro p0 hp0 _
      rw [hκ']; unfold bv; dsimp only
      rw [hld, hstk' p0 hp0.1, Function.update_of_ne (hnt p0 hp0.1)]
      omega
    · rw [hκ']; omega

/-- **The late dispatch of a Task below the level.** With the whole
blocking allowance `β` left and `Kd ≤ β`, the dispatch's Kernel section is
taken from the allowance: no lock entry blocks the level (the dispatched
Task is eligible, so the System_Ceiling is below its Priority), and the
work owed on the level's accounts is as it was. -/
theorem level_ldisp_low {cfg : logic.Config NT NR NP} {P : Params} {i R β : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} (w : Wf cfg P st)
    (t : U8) (c : Nat) {s' : logic.sched.Sched NT NR NL}
    (hk0 : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
    (hs : logic.sched.Sched.start st.s cfg t = ok s')
    (hlow : prio cfg t.val < prio cfg i) (hKd : P.Kd ≤ β)
    (h : LWin cfg P R i dead β st) :
    LInv cfg P R i dead
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update st.rl t.val (P.S t.val),
        ru := Function.update st.ru t.val (P.S t.val),
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } := by
  obtain ⟨htn, hr1, hj0, hcl, htop⟩ := elig_views.mp he
  obtain ⟨_, _, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
  have hpr : ∀ k ∈ lvl cfg i, k ≠ t.val := by
    intro k hk e
    have := (mem_lvl.mp hk).2
    rw [e] at this
    omega
  rcases h with hQ | ⟨s0, hs0, hphi, hthird, hblk⟩
  · left
    refine ⟨?_, Or.inr ⟨htn, hlow⟩⟩
    intro k hk
    have hkt := hpr k hk
    dsimp only
    rw [Function.update_of_ne hkt, Function.update_of_ne hkt]
    exact hQ.1 k hk
  · right
    have hit : i ≠ t.val := by
      intro e
      rw [← e] at hlow
      omega
    refine ⟨s0, β, hs0,
      Nat.le_trans (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) hphi, ?_, ?_⟩
    · intro hx hl
      have hxt : x ≠ t.val := by
        intro e
        rw [e] at hl
        omega
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkJ
      rw [hk1]
      unfold cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      have hne' : ¬ (t.val = x) := fun e => hxt e.symm
      simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
      omega
    · intro hx hd
      unfold wkS ksOf
      dsimp only
      simp only [show ¬ (t.val = x) by omega, ↓reduceIte]
      omega
    · dsimp only
      intro hx
      rw [Function.update_of_ne hit, Function.update_of_ne hit] at hx
      exact hthird hx
    · have hnb : ∀ q, ¬ blocking cfg i s' q := by
        intro q hq
        unfold blocking at hq
        rw [hll, hlr] at hq
        have := w.ceil_is.1 q hq.1
        omega
      unfold Blk Blkf
      refine ⟨?_, fun p hp => absurd hp (hnb p)⟩
      unfold ksLow
      split <;> (try dsimp only) <;> omega

/-- The invariants in every state the run with a late dispatch reaches:
those of `reach_inv`, and, while a stub waits, the whole blocking allowance
in the window of every level above the stub's Task. -/
theorem lreach_inv {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, LRch cfg P st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {x : LSt NT NR NL} (hreach : LReach cfg P x) :
    Wf cfg P x.st ∧ LInv cfg P R i dead x.st ∧ ND dead x.st ∧
    (∀ t, x.late = some t → prio cfg t < prio cfg i → LWin cfg P R i dead (B + P.Kt) x.st) := by
  induction hreach with
  | boot s0 h =>
    exact ⟨Wf.boot h, Or.inl ⟨fun _ _ => rfl, Or.inl rfl⟩,
      fun hx => absurd hx (Nat.lt_irrefl 0), fun t ht => by cases ht⟩
  | step x x' hr hs ih =>
    obtain ⟨w, hl, hnd, hf⟩ := ih
    cases hs with
    | base st st' h =>
      exact ⟨w.step h, level_step hNT hprio hi hR hT hB hFix hdead ⟨_, hr⟩ w hnd h hl,
        ND.step hdead ⟨_, hr⟩ w hnd h, fun t ht => by cases ht⟩
    | take st t hk he hmax =>
      refine ⟨w, hl, hnd, ?_⟩
      intro t' ht' hlow
      cases ht'
      exact Or.inl ⟨low_disp w he hmax hlow, Or.inl hk⟩
    | ev st st' t h =>
      refine ⟨w.step h.step,
        level_step hNT hprio hi hR hT hB hFix hdead ⟨_, hr⟩ w hnd h.step hl,
        ND.step hdead ⟨_, hr⟩ w hnd h.step, ?_⟩
      intro t' ht' hlow
      cases ht'
      exact full_step rfl hi hR hT hB hFix hdead ⟨_, hr⟩ w hnd (lreach_src hr (by simp)) h
        (hf t rfl hlow)
    | ldisp st t c s' hk he hc hs =>
      refine ⟨Wf.ldisp w t c hk he hs, ?_, ?_, fun t ht => by cases ht⟩
      · by_cases hlv : prio cfg i ≤ prio cfg t.val
        · exact level_ldisp hi hR hT hB hFix w hnd t c hk he hc hs hlv hl
        · exact level_ldisp_low w t c hk he hc hs (by omega) (by omega)
            (hf t.val rfl (by omega))
      · intro _ q hq
        exfalso
        have := (start_views hs).1
        dsimp only at hq
        omega

/-- **The bound of `stage4` over the run with a late dispatch.** The
hypotheses are those of `stage4` and `P.Kd ≤ B`: the blocking allowance is
at least one dispatch. -/
theorem stage4L {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, LRch cfg P st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st : St NT NR NL} (hreach : LRch cfg P st) (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + P.J i + R := by
  obtain ⟨l, hr⟩ := hreach
  have hl : LInv cfg P R i dead st :=
    (lreach_inv hNT hprio hi hR hT hB hFix hKd hdead hr).2.1
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  rcases hl with hq | ⟨s0, β, hs0, hphi, hthird, _⟩
  · have := hq.1 i hil; omega
  · obtain ⟨a, ha, hsa⟩ := hthird hpos
    have hwk : 0 < wkOf cfg P i dead st i := by
      unfold wkOf
      simp only [hi, ite_true, Nat.le_refl]
      unfold wkJ
      omega
    have := Phi.busy_lt (Finset.mem_range.mpr (by omega)) hwk hphi
    exact ⟨a, ha, by omega⟩

/-- The structure invariant in every state of `LRch`. -/
theorem lrch_wf {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (hreach : LRch cfg P st) : Wf cfg P st := by
  obtain ⟨l, hr⟩ := hreach
  exact lreach_wf hr

end P18
