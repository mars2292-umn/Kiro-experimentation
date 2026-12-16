import Sched.NvicLate
import Sched.LateWindow
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-! # One window per Release, on the machine (2026-12-03)

`Sched/LateWindow.lean` proves on the run with a late dispatch that while
a Task's level has released work no window opens whose stub is of a Task
of a lower Priority. Its `take` carries the controller's rule as a
premise, and the count of `Sched/LateCount.lean` was joined to it by
reading. This file proves the statement of the machine with the window
(`Sched/NvicLate.lean`, `MStepL`), where a window opens by the
controller's own selection among the pending, enabled vectors:

- `wtake_above_work`: **at a state of an execution where no stub waits, a
  dispatch vector the controller selects against Thread mode's execution
  priority is bound to a Task of the Priority of `i` or a higher one,
  when the level of `i` has released work** (in every state of the run
  that has the machine's Kernel state: `WorkM`). From `take_of_inv` (the
  machine's invariant makes the selection a `take` of the run) and
  `take_above_work`.
- `WPath`: a stretch of the execution in which the level has released
  work at every state a step leaves, with the exception numbers of the
  windows opened in it, in order.
- `no_low_window_opens_machine`: every window opened in such a stretch is
  of a Task of `i`'s Priority or a higher one.
- `one_low_window_machine`: **of the windows the stretch meets, the only
  one that can be of a Task of a lower Priority is the one open at its
  start.**

With `Sched/LateCount.lean`'s count for one window this is the count
Δ_dispatch × L_i per Release, now with both halves on the machine. The
premises are those of `execl_klreach`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The level of Task `i` has released work in every state of the run
that has the Kernel state `k`. -/
def WorkM (cfg : logic.Config NT NR NP) (P : Params) (i : Nat)
    (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∀ y : KLSt NT NR NP NL NS NE, KLReach cfg P y → y.x.k = k → Work cfg i y.x.st

/-- The window's exception number is bound to a Task of `i`'s Priority or
a higher one. -/
def AboveW (ti : arch.cm4.entry.Tables T) (tables : T) (cfg : logic.Config NT NR NP) (i n : Nat) :
    Prop :=
  ∃ (m : U16) (t : U8), m.val = n ∧
    ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ prio cfg i ≤ prio cfg t.val

/-- **A window opened where the level of `i` has released work is of a
Task of `i`'s Priority or a higher one.** -/
theorem wtake_above_work [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg P)
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecL ki ai ti tables hv pv group σ1 τ)
    (hw0 : τ.w = none) (hsf : τ.σ.safe = false) {n : Nat}
    (hsel : Nv.nvicSelects (PE pv τ.σ.hw) group (thrExec hv τ.σ.hw) n)
    (hdv : DV ti tables n) {i : Nat} (hw : WorkM σ1.b.cfg P i τ.σ.b.kernel) :
    AboveW ti tables σ1.b.cfg i n := by
  obtain ⟨c, _, y, hy, hk, _, hnone, _⟩ :=
    execl_klreach hb hNT hl hvo htab hbt h1 hi1 F FL hI h
  obtain ⟨_, hinv⟩ := hnone hw0
  have hi := hinv hsf
  obtain ⟨m, t, hmn, hbnd⟩ := hdv
  have htn : t.val < NT.val := hbt m t hbnd
  have hvt : vector t.val = n := (htab.bind_vec m t hbnd).trans hmn
  have wf : Wf σ1.b.cfg P y.x.st := lreach_wf (klsim hNT hy)
  have hws : y.x.st.s = τ.σ.b.kernel.sched := by rw [← hk]
  obtain ⟨htk, hmax⟩ := take_of_inv (group := group) hNT wf hws c hl hvo hi htn (hvt ▸ hsel)
  exact ⟨m, t, hmn, hbnd, take_above_work wf htk hmax (hw y hy hk)⟩

/-- The exception number of the window a step opens, if it opens one. -/
def takenM (τ τ' : MSL NT NR NP NL NS NE A) : List Nat :=
  match τ.w, τ'.w with
  | none, some n => [n]
  | _, _ => []

/-- A stretch of an execution in which the level of `i` has released work
at every state a step leaves (while it has not ended in the safe state),
with the windows opened in it. -/
inductive WPath (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (cfg : logic.Config NT NR NP) (P : Params)
    (i : Nat) (τ0 : MSL NT NR NP NL NS NE A) : List Nat → MSL NT NR NP NL NS NE A → Prop
  | nil : WPath ki ai ti tables hv pv group cfg P i τ0 [] τ0
  | snoc (l : List Nat) (τ τ' : MSL NT NR NP NL NS NE A)
      (h : WPath ki ai ti tables hv pv group cfg P i τ0 l τ)
      (hw : WorkM cfg P i τ.σ.b.kernel)
      (hs : MStepL ki ai ti tables hv pv group τ τ') :
      WPath ki ai ti tables hv pv group cfg P i τ0 (l ++ takenM τ τ') τ'

theorem WPath.exec {σ1 : MS NT NR NP NL NS NE A} {cfg : logic.Config NT NR NP} {P : Params}
    {i : Nat} {τ0 τ : MSL NT NR NP NL NS NE A} {l : List Nat}
    (h : WPath ki ai ti tables hv pv group cfg P i τ0 l τ)
    (h0 : ExecL ki ai ti tables hv pv group σ1 τ0) : ExecL ki ai ti tables hv pv group σ1 τ := by
  induction h with
  | nil => exact h0
  | snoc l τ τ' _ _ hs ih => exact ExecL.step _ _ ih hs

/-- **No window of a lower Priority opens on the machine while the level
has released work.** -/
theorem no_low_window_opens_machine [HSpec ai hv] [PSpec ai pv]
    {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ0 τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg P)
    (hI : I (KSt.boot σ1.b.kernel))
    (h0 : ExecL ki ai ti tables hv pv group σ1 τ0) {i : Nat} {l : List Nat}
    (h : WPath ki ai ti tables hv pv group σ1.b.cfg P i τ0 l τ) :
    ∀ n ∈ l, AboveW ti tables σ1.b.cfg i n := by
  induction h with
  | nil => intro n hn; cases hn
  | snoc l τ τ' hp hw hs ih =>
    intro n hn
    rcases List.mem_append.mp hn with hn1 | hn1
    · exact ih n hn1
    · have hex := hp.exec h0
      cases hs with
      | plain σ σ' a a' hm => simp [takenM] at hn1
      | wtake σ a a' hsf n' hn0 hsel hdv hw1 ht =>
        simp only [takenM, List.mem_singleton] at hn1
        subst hn1
        exact wtake_above_work hb hNT hl hvo htab hbt h1 hi1 F FL hI hex rfl hsf hsel hdv hw
      | wnest σ n' a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he =>
        simp [takenM] at hn1
      | wcore σ n' a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
        simp [takenM] at hn1
      | wobs σ n' a hsf b' he =>
        simp [takenM] at hn1
      | wenv σ n' a hsf hw1 hev =>
        simp [takenM] at hn1

/-- **A waiting Task sits through at most one window of a lower Priority,
on the machine**: of the windows a stretch meets in which the level of
`i` has released work throughout (the one open at its start and those
opened in it), every one but the one open at the start is of a Task of
`i`'s Priority or a higher one. -/
theorem one_low_window_machine [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ0 τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg P)
    (hI : I (KSt.boot σ1.b.kernel))
    (h0 : ExecL ki ai ti tables hv pv group σ1 τ0) {i : Nat} {l : List Nat}
    (h : WPath ki ai ti tables hv pv group σ1.b.cfg P i τ0 l τ) :
    ∀ n ∈ τ0.w.toList ++ l, τ0.w = some n ∨ AboveW ti tables σ1.b.cfg i n := by
  intro n hn
  rcases List.mem_append.mp hn with hm | hm
  · left
    cases hw : τ0.w with
    | none => rw [hw] at hm; cases hm
    | some k => rw [hw] at hm; simp at hm; rw [hm]
  · exact Or.inr (no_low_window_opens_machine hb hNT hl hvo htab hbt h1 hi1 F FL hI h0 h n hm)

end P18
