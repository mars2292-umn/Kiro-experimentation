import Sched.Late
open Aeneas Aeneas.Std Result

/-! # One window per Release (2026-12-02)

`Sched/LateCount.lean` counts the dispatch vectors one entry window
defers. This file proves the step that count was missing, on the run with
a late dispatch (`Sched/Late.lean`): **while a Task has released work, no
window opens whose stub is of a Task of a lower Priority**. So the only
window of that kind a waiting Task sits through is one already open when
its Release arrived, and the run has one window at a time.

- `Work cfg i st`: the level of Task `i` (the Tasks of its Priority or a
  higher one) has released work: a pending Release or a Job in progress.
  A pending Release of `i` itself is the case of interest (`work_of_pend`).
- `take_above_work`: a stub is taken, where the level has released work,
  only for a Task of `i`'s Priority or a higher one. From `level_empty`:
  the `take` transition asks that the interrupt controller can take the
  vector (`Tk`) and that no eligible Task has a higher Priority.
- `LPath`: a stretch of the run in which the level has released work at
  every state a transition leaves, with the Tasks of the stubs taken in
  it, in order.
- `no_low_window_opens`: every stub taken in such a stretch is of a Task of
  `i`'s Priority or a higher one.
- `one_low_window`: **the windows the stretch meets whose stub is of a
  lower Priority than `i`'s are at most one**: the one open at its start,
  if any.

What this is not. It is a statement of the run of `Late.lean`, whose
`take` carries the controller's rule as a premise; that the machine's
window (`Sched/NvicLate.lean`) is such a `take` is `take_of_inv` there,
and this file does not restate the count on the machine. The deferral
entries of that one window are bounded in `LateCount.lean` under its own
assumptions; the two are joined by reading, not by a theorem. No
Analyzer term rests on this file. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP NL : Usize}

/-- The level of Task `i` has released work. -/
def Work (cfg : logic.Config NT NR NP) (i : Nat) (st : St NT NR NL) : Prop :=
  ∃ k ∈ lvl cfg i, 0 < st.pend k + st.run k

theorem work_of_pend {cfg : logic.Config NT NR NP} {i : Nat} {st : St NT NR NL}
    (hi : i < NT.val) (hp : 0 < st.pend i) : Work cfg i st :=
  ⟨i, mem_lvl.mpr ⟨hi, Nat.le_refl _⟩, by omega⟩

/-- **A stub taken where the level of `i` has released work is of a Task
of `i`'s Priority or a higher one.** -/
theorem take_above_work {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) {i t : Nat} (htk : Tk cfg (prio cfg t) st.s)
    (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t) (hw : Work cfg i st) :
    prio cfg i ≤ prio cfg t := by
  by_contra hlt
  obtain ⟨k, hk, hpos⟩ := hw
  have := level_empty w (i := i) (htk.mono (by omega))
    (fun u hu => by have := hmax u hu; omega) k hk
  omega

/-- The Task of the stub a transition takes, if it takes one. -/
def taken (x x' : LSt NT NR NL) : List Nat :=
  match x.late, x'.late with
  | none, some t => [t]
  | _, _ => []

/-- A stretch of the run in which the level of `i` has released work at
every state a transition leaves, with the Tasks of the stubs taken. -/
inductive LPath (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) (x0 : LSt NT NR NL) :
    List Nat → LSt NT NR NL → Prop
  | nil : LPath cfg P i x0 [] x0
  | snoc (l : List Nat) (x x' : LSt NT NR NL) (h : LPath cfg P i x0 l x)
      (hw : Work cfg i x.st) (hs : LtStep cfg P x x') :
      LPath cfg P i x0 (l ++ taken x x') x'

theorem LPath.reach {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {x0 x : LSt NT NR NL}
    {l : List Nat} (h : LPath cfg P i x0 l x) (h0 : LReach cfg P x0) : LReach cfg P x := by
  induction h with
  | nil => exact h0
  | snoc l x x' _ _ hs ih => exact LReach.step _ _ ih hs

/-- **No window of a lower Priority opens while the level has released
work.** -/
theorem no_low_window_opens {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    {x0 x : LSt NT NR NL} {l : List Nat} (h : LPath cfg P i x0 l x) (h0 : LReach cfg P x0) :
    ∀ t ∈ l, prio cfg i ≤ prio cfg t := by
  induction h with
  | nil => intro t ht; cases ht
  | snoc l x x' hp hw hs ih =>
    intro t ht
    rcases List.mem_append.mp ht with h1 | h1
    · exact ih t h1
    · have wf := lreach_wf (hp.reach h0)
      cases hs with
      | base st st' h => simp [taken] at h1
      | take st t' hk htk hmax =>
        simp only [taken, List.mem_singleton] at h1
        subst h1
        exact take_above_work wf htk hmax hw
      | ev st st' t' h => simp [taken] at h1
      | drop st t' => simp [taken] at h1
      | ldisp st t' c s' hk he hc hs => simp [taken] at h1

/-- The windows a stretch meets: the one open at its start, if any, and
those opened in it. -/
def windows (x0 : LSt NT NR NL) (l : List Nat) : List Nat := x0.late.toList ++ l

/-- **A waiting Task sits through at most one window whose stub is of a
lower Priority**: of the windows a stretch meets in which the level of
`i` has released work throughout, at most one has a stub of a Task of a
Priority below `i`'s, and it is the one open at the start. -/
theorem one_low_window {cfg : logic.Config NT NR NP} {P : Params} {i : Nat}
    {x0 x : LSt NT NR NL} {l : List Nat} (h : LPath cfg P i x0 l x) (h0 : LReach cfg P x0) :
    ((windows x0 l).filter (fun t => decide (prio cfg t < prio cfg i))).length ≤ 1 ∧
    (windows x0 l).filter (fun t => decide (prio cfg t < prio cfg i)) =
      x0.late.toList.filter (fun t => decide (prio cfg t < prio cfg i)) := by
  have hl : l.filter (fun t => decide (prio cfg t < prio cfg i)) = [] := by
    rw [List.filter_eq_nil_iff]
    intro t ht
    have := no_low_window_opens h h0 t ht
    simp only [decide_eq_true_eq]; omega
  have he : (windows x0 l).filter (fun t => decide (prio cfg t < prio cfg i)) =
      x0.late.toList.filter (fun t => decide (prio cfg t < prio cfg i)) := by
    unfold windows
    rw [List.filter_append, hl, List.append_nil]
  refine ⟨?_, he⟩
  rw [he]
  refine Nat.le_trans (List.length_filter_le _ _) ?_
  cases x0.late <;> simp

end P18
