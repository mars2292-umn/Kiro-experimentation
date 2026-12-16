import Sched.StaleLink2
open Aeneas Aeneas.Std Result

/-!
# The owed unwinds of a Release, paid in the run (2026-12-15)

The stale stub's run (`Sched/Stale.lean`) charges a stub entry over an
owed unwind to the pending Release of the stub's Task (`rdrop`). Here the
run carries, per Task, the demand its last Release was given and the
number of such entries charged to it since.

- `NCnt`: the run with that count; the same states (`NCnt.reach`,
  `NReach.counted`).
- `ncnt_inv`: a pending Release holds its demand but one `Kd` for each
  entry counted.
- `owed_paid`: a Release whose demand holds its Job's need and `m` times
  `Kd` pays each of the first `m` entries in full, and the need is left:
  the untimed transition `drop` is not needed for them.
- `owed_first_paid`: under `runParams2`, the parameters the Analyzer's
  output is linked to, `m = 1`: R29.3's one Δ_dispatch per Job pays one
  such entry per Release. A second for the same Release is not covered.

The count here (entries charged to a Release) and that of
`Sched/OwedRun.lean` (entries on the machine) are joined on one joint run
in `Sched/OwedJoin.lean` (2026-12-16). Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP : Usize} {cfg : logic.Config NT NR NP} {P : Params}

/-- The step gives Task `t` a pending Release. -/
def RelAt (n n' : NSt NT NR NL) (t : Nat) : Prop := n.x.st.pend t = 0 ∧ 0 < n'.x.st.pend t

/-- The step is the timed core of `t`'s stub over an owed unwind. -/
def OwedAt (n n' : NSt NT NR NL) (t : Nat) : Prop :=
  n.x.late = some t ∧ 0 < n'.x.st.pend t ∧ n'.x.st.pend t < n.x.st.pend t

open Classical in
/-- **The stale stub's run with the count of the owed unwinds.** `dem t` is
the execution demand of `t`'s last Release, `cnt t` the timed stub
entries over an owed unwind since. -/
inductive NCnt (cfg : logic.Config NT NR NP) (P : Params) :
    NSt NT NR NL → (Nat → Nat) → (Nat → Nat) → Prop
  | boot (s0 : logic.sched.Sched NT NR NL) (h : logic.sched.Sched.new NL cfg = ok s0) :
      NCnt cfg P ⟨⟨St.boot s0, none⟩, fun _ => false, fun _ => false, fun _ => false⟩
        (fun _ => 0) (fun _ => 0)
  | step (n n' : NSt NT NR NL) (dem cnt : Nat → Nat) (h : NCnt cfg P n dem cnt)
      (hs : NStep cfg P n n') :
      NCnt cfg P n' (fun t => if RelAt n n' t then n'.x.st.pend t else dem t)
        (fun t => if RelAt n n' t then 0 else if OwedAt n n' t then cnt t + 1 else cnt t)

/-- Forgetting the count gives the run. -/
theorem NCnt.reach {n : NSt NT NR NL} {dem cnt : Nat → Nat} (h : NCnt cfg P n dem cnt) :
    NReach cfg P n := by
  induction h with
  | boot s0 h => exact .boot s0 h
  | step n n' _ _ _ hs ih => exact .step _ _ ih hs

/-- Every state of the run is one of the counted run. -/
theorem NReach.counted {n : NSt NT NR NL} (h : NReach cfg P n) :
    ∃ dem cnt, NCnt cfg P n dem cnt := by
  induction h with
  | boot s0 h => exact ⟨_, _, .boot s0 h⟩
  | step n n' _ hs ih =>
    obtain ⟨dem, cnt, hc⟩ := ih
    exact ⟨_, _, .step _ _ _ _ hc hs⟩

theorem evtr_pend {st st' : St NT NR NL} (h : EvTr cfg P st st') (t : Nat) :
    st.pend t ≤ st'.pend t ∨ st'.pend t = 0 := by
  cases h with
  | erel q u d c s' hq hk hw hrel hj hd1 hd2 hc hs =>
    left
    dsimp only
    by_cases e : t = u.val
    · rw [e, Function.update_self]; omega
    · rw [Function.update_of_ne e]
  | kclear u s' hs =>
    dsimp only
    by_cases e : t = u.val
    · right; rw [e, Function.update_self]
    · left; rw [Function.update_of_ne e]
  | _ => exact Or.inl (Nat.le_refl _)

theorem jtr_pend {st st' : St NT NR NL} (h : JTr cfg P st st') (t : Nat) :
    st'.pend t = st.pend t := by
  cases h <;> rfl

/-- **What a step does to a Task's pending allowance**: it does not fall,
or it is gone (dropped, or handed to the dispatched Job), or the entry of
the Task's stub over an owed unwind took one `Kd` of it. -/
theorem nstep_pend {n n' : NSt NT NR NL} (hs : NStep cfg P n n') (t : Nat) :
    n.x.st.pend t ≤ n'.x.st.pend t ∨ n'.x.st.pend t = 0 ∨
      (n.x.late = some t ∧ n'.x.st.pend t + P.Kd = n.x.st.pend t) := by
  have up : ∀ (st : St NT NR NL) (u v : Nat), v = 0 →
      st.pend t ≤ Function.update st.pend u v t ∨ Function.update st.pend u v t = 0 := by
    intro st u v hv
    by_cases e : t = u
    · right; rw [e, Function.update_self]; exact hv
    · left; rw [Function.update_of_ne e]
  cases hs with
  | evt st st' owe bud rep h => exact (evtr_pend h t).imp id Or.inl
  | wevt st st' u owe bud rep h => exact (evtr_pend h t).imp id Or.inl
  | job st st' owe bud rep h hg => exact Or.inl (Nat.le_of_eq (jtr_pend h t).symm)
  | wjob st st' u owe bud rep h hw hg => exact Or.inl (Nat.le_of_eq (jtr_pend h t).symm)
  | dsp st st' u owe bud rep h hmax hg =>
    cases h with
    | dispatch u c s' hk he hc hs => exact (up st u.val 0 rfl).imp id Or.inl
  | clr st l owe bud rep u s' hs hr => exact (up st u.val 0 rfl).imp id Or.inl
  | ldisp st u c s' owe bud rep hk he hc hs => exact (up st u.val 0 rfl).imp id Or.inl
  | rdrop st u c owe bud rep hk he hc hpd =>
    dsimp only
    by_cases e : t = u
    · right; right
      subst e
      rw [Function.update_self]
      exact ⟨rfl, by omega⟩
    · left; rw [Function.update_of_ne e]
  | _ => exact Or.inl (Nat.le_refl _)

/-- **The account of the owed unwinds.** A pending Release still holds its
demand but one `Kd` for each owed unwind's entry since. -/
theorem ncnt_inv {n : NSt NT NR NL} {dem cnt : Nat → Nat} (h : NCnt cfg P n dem cnt) (t : Nat)
    (ht : 0 < n.x.st.pend t) : dem t ≤ n.x.st.pend t + cnt t * P.Kd := by
  induction h with
  | boot s0 h => exact Nat.zero_le _
  | step n n' dem cnt _ hs ih =>
    dsimp only
    by_cases h1 : RelAt n n' t
    · rw [if_pos h1, if_pos h1]; omega
    · rw [if_neg h1, if_neg h1]
      have hp : 0 < n.x.st.pend t := by
        by_contra hz
        exact h1 ⟨by omega, ht⟩
      have hi := ih hp
      by_cases h2 : OwedAt n n' t
      · rw [if_pos h2, Nat.succ_mul]
        rcases nstep_pend hs t with e | e | ⟨_, e⟩
        · exact absurd h2.2.2 (by omega)
        · omega
        · omega
      · rw [if_neg h2]
        rcases nstep_pend hs t with e | e | ⟨el, e⟩
        · omega
        · omega
        · have : ¬ n'.x.st.pend t < n.x.st.pend t := fun hlt => h2 ⟨el, ht, hlt⟩
          omega

/-- **An owed unwind's entry within the count is paid.** A Release whose
demand holds `e ≥ 1` for its Job and one `Kd` for each of `m` owed
unwinds pays the entry of its Task's stub, with any time up to `Kd`, while
fewer than `m` have been paid: the run has the timed step, and the Job
keeps at least its `e`. -/
theorem owed_paid {st : St NT NR NL} {t : Nat} {owe bud rep : Nat → Bool}
    {dem cnt : Nat → Nat} (h : NCnt cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩ dem cnt)
    (hk : st.ks = 0) (he : Elig cfg st.s t) {e m : Nat} (he1 : 1 ≤ e)
    (hdem : e + m * P.Kd ≤ dem t) (hc : cnt t < m) (hp : 0 < st.pend t) {c : Nat}
    (hcK : c ≤ P.Kd) :
    NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩
      ⟨⟨{ st with pend := Function.update st.pend t (st.pend t - P.Kd), ks := c, kp := t },
        none⟩, owe, bud, rep⟩ ∧
    e + (m - (cnt t + 1)) * P.Kd ≤ st.pend t - P.Kd := by
  have hi : dem t ≤ st.pend t + cnt t * P.Kd := ncnt_inv h t hp
  obtain ⟨j, hj⟩ : ∃ j, m = cnt t + 1 + j := ⟨m - (cnt t + 1), by omega⟩
  have hm : m * P.Kd = cnt t * P.Kd + P.Kd + j * P.Kd := by rw [hj]; ring
  have hj' : m - (cnt t + 1) = j := by omega
  rw [hj']
  have hj0 : 0 ≤ j * P.Kd := Nat.zero_le _
  exact ⟨NStep.rdrop st t c owe bud rep hk he hcK (by omega), by omega⟩

/-- **R29.3's one Δ_dispatch per Job pays one owed unwind per Release**:
with the parameters the Analyzer's output is linked to (`runParams2`), a
demand of the Job's own `e`, at most its Budget, and one Δ_dispatch is a
demand a Release may have, and the first owed unwind's entry of that
Release is paid from it. -/
theorem owed_first_paid (tasks : List rsk_analyzer.terms.TaskIn)
    (sites : List rsk_analyzer.terms.Site) (p : rsk_analyzer.terms.Params)
    (windows : List rsk_analyzer.terms.Window) (L : Nat → Nat → Nat)
    {ti : rsk_analyzer.terms.TaskIn} {t : Nat} (hti : tasks[t]? = some ti)
    {e : Nat} (he1 : 1 ≤ e) (heb : e ≤ ti.budget.val) :
    e + p.dispatch.val ≤ (runParams2 NT.val tasks sites p windows L).C t ∧
    ∀ {st : St NT NR NL} {owe bud rep : Nat → Bool} {dem cnt : Nat → Nat},
      NCnt cfg (runParams2 NT.val tasks sites p windows L) ⟨⟨st, some t⟩, owe, bud, rep⟩ dem cnt →
      st.ks = 0 → Elig cfg st.s t → dem t = e + p.dispatch.val → cnt t = 0 → 0 < st.pend t →
      ∀ c, c ≤ p.dispatch.val →
        NStep cfg (runParams2 NT.val tasks sites p windows L) ⟨⟨st, some t⟩, owe, bud, rep⟩
          ⟨⟨{ st with
              pend := Function.update st.pend t (st.pend t - p.dispatch.val), ks := c, kp := t },
            none⟩, owe, bud, rep⟩ ∧
        e ≤ st.pend t - p.dispatch.val := by
  refine ⟨by rw [rp2_C _ _ _ _ _ _ hti]; omega, ?_⟩
  intro st owe bud rep dem cnt h hk he hd hc0 hp c hc
  have hK : (runParams2 NT.val tasks sites p windows L).Kd = p.dispatch.val := rfl
  obtain ⟨h1, h2⟩ := owed_paid h hk he he1 (m := 1) (by rw [hK, hd]; omega) (by omega) hp
    (c := c) (by rw [hK]; exact hc)
  rw [hK] at h1 h2
  exact ⟨h1, by omega⟩

end P18
