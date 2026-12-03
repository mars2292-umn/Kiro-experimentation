import Sched.NvicLate
import Sched.NoEnable
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-! # How many dispatch vectors one entry window defers (2026-12-02)

A dispatch vector taken while another dispatch stub is at its entry
instruction is deferred (Verification_Plan 5.8a): its core disables and
records it and returns, and the entry has no Analyzer term. This file
counts those entries in one window of `Sched/NvicLate.lean`'s machine.

- `WRun`: the nested entries of one window, in order, with the exception
  numbers of the dispatch vectors among them. Each is a `wnest` step of the
  machine (`wrun_execl`) with the two statements about the hardware that
  `wnest` does not make: the controller took a dispatch vector only when
  its enable bit was set, and the exception entry set no enable bit of a
  dispatch vector.
- `deferred_once`: **no dispatch vector is deferred twice in one window**:
  the numbers are pairwise distinct, and while the Kernel is not in the
  safe state each stays disabled. A deferred vector is disabled when its
  entry returns (`irq_entry_core_nested_off`) and no entry taken from
  Handler mode enables a dispatch vector (`irq_entry_core_nested_ne`).
- `deferral_count`: the count the Analyzer's term would rest on, as a
  statement about Tasks: of pairwise distinct Tasks, each of a Priority
  above the stub's Task's, those that are Task `i` or of a Priority below
  `i`'s are at most as many as the Tasks of a Priority below `i`'s.
- `window_deferrals`: the two together, for a labelling of the dispatch
  vectors by Tasks that is one to one.

**Assumed**, beside what `NvicLate.lean` assumes: the two hardware
statements above (HW-05); in `window_deferrals` that the dispatch vectors
are one per Task and that a vector taken inside the window is of a Task of
a Priority above the stub's Task's (the controller's priority rule with
A3; not derived here). **Not proven**: that a Task waits through at most
one window per Release in which its own vector or one of a lower Priority
is deferred (argued in the plan: after the window its vector is taken
before any of a lower Priority), and the time of an entry. No Analyzer
term rests on this file yet. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The nested entries of a window whose stub has exception number `n`,
from the state and record `σ0`, `a0`, with the dispatch vectors taken, in
order. -/
inductive WRun (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (σ0 : MS NT NR NP NL NS NE A) (a0 : arch.cm4.plan.ArchState) :
    List Nat → MS NT NR NP NL NS NE A → arch.cm4.plan.ArchState → Prop
  | nil : WRun ki ai ti tables hv pv σ0 a0 [] σ0 a0
  | nest (l : List Nat) (σ : MS NT NR NP NL NS NE A) (a : arch.cm4.plan.ArchState)
      (h : WRun ki ai ti tables hv pv σ0 a0 l σ a)
      (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (l' : List Nat)
      (hl : (DV ti tables (vecOf ipsr).val ∧ (pv σ.hw).en (vecOf ipsr).val = true ∧
              l' = l ++ [(vecOf ipsr).val]) ∨
            (¬ DV ti tables (vecOf ipsr).val ∧ l' = l)) :
      WRun ki ai ti tables hv pv σ0 a0 l' ⟨b', hw', safe⟩ st'

/-- The nested entries are steps of the machine with the window. -/
theorem wrun_execl {σ1 σ0 σ : MS NT NR NP NL NS NE A} {a0 a : arch.cm4.plan.ArchState}
    {l : List Nat} {n : Nat}
    (h : WRun ki ai ti tables hv pv σ0 a0 l σ a)
    (h0 : ExecL ki ai ti tables hv pv group σ1 ⟨σ0, some n, a0⟩) :
    ExecL ki ai ti tables hv pv group σ1 ⟨σ, some n, a⟩ := by
  induction h with
  | nil => exact h0
  | nest l σ a _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he _ _ _ ih =>
    exact .step _ _ ih (.wnest σ n a hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he)

/-- **No dispatch vector is deferred twice in one window.** The numbers
of the dispatch vectors taken inside it are pairwise distinct, each is a
dispatch vector's, and while the Kernel is not in the safe state each is
disabled. -/
theorem deferred_once [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {σ0 σ : MS NT NR NP NL NS NE A} {a0 a : arch.cm4.plan.ArchState} {l : List Nat}
    (h : WRun ki ai ti tables hv pv σ0 a0 l σ a) :
    l.Nodup ∧ (∀ v ∈ l, DV ti tables v) ∧
    (σ.safe = false → ∀ v ∈ l, (pv σ.hw).en v = false) := by
  induction h with
  | nil => exact ⟨List.nodup_nil, fun _ h => absurd h (by simp), fun _ _ h => absurd h (by simp)⟩
  | nest l σ a _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hne l' hl ih =>
    obtain ⟨hnd, hdv, hoff⟩ := ih
    have hoff := hoff hs
    have hint := dv_intake htab
    have hkeep : ∀ v ∈ l, (pv hw').en v = false := fun v hv' =>
      off_kept (irq_entry_core_nested_ne (D := DV ti tables) (pv := pv) hint her he) (hdv v hv')
        (off_kept (fun m hm => hne m hm) (hdv v hv') (hoff v hv'))
    rcases hl with ⟨hd, hen, rfl⟩ | ⟨_, rfl⟩
    · refine ⟨?_, ?_, fun hsf => ?_⟩
      · rw [List.nodup_append]
        refine ⟨hnd, List.nodup_singleton _, fun x hx y hy => ?_⟩
        rw [List.mem_singleton] at hy
        subst hy
        intro e
        subst e
        have := hoff _ hx
        rw [hen] at this
        cases this
      · intro v hv'
        rcases List.mem_append.mp hv' with h | h
        · exact hdv v h
        · rw [List.mem_singleton] at h; exact h ▸ hd
      · intro v hv'
        rcases List.mem_append.mp hv' with h | h
        · exact hkeep v h
        · rw [List.mem_singleton] at h
          subst h
          obtain ⟨t, hbt⟩ := dv_bound (vecOf ipsr) hd
          rcases irq_entry_core_nested_off (D := DV ti tables) (pv := pv) hint her hbt hd he
            with ho | hf
          · have := overflow_safe (pv := pv) hb hNT htab ho
            dsimp only at hsf
            rw [this] at hsf
            cases hsf
          · exact hf
    · exact ⟨hnd, hdv, fun _ => hkeep⟩

/-- **The count.** Of pairwise distinct Tasks below `N`, each of a
Priority above the Task `stub`'s, those that are Task `i` or of a Priority
below `i`'s are at most as many as the Tasks of a Priority below `i`'s. -/
theorem deferral_count (prio : Nat → Nat) (N stub i : Nat) (ts : List Nat) (hnd : ts.Nodup)
    (hlt : ∀ u ∈ ts, u < N) (habove : ∀ u ∈ ts, prio stub < prio u) (hs : stub < N) :
    (ts.filter (fun u => decide (u = i ∨ prio u < prio i))).length ≤
      ((List.range N).filter (fun u => decide (prio u < prio i))).length := by
  let f : Nat → Nat := fun u => if u = i then stub else u
  have hlen : (ts.filter (fun u => decide (u = i ∨ prio u < prio i))).length =
      ((ts.filter (fun u => decide (u = i ∨ prio u < prio i))).map f).length := by
    rw [List.length_map]
  rw [hlen]
  apply List.Subperm.length_le
  apply List.Nodup.subperm
  · rw [List.nodup_map_iff_inj_on (hnd.filter _)]
    intro x hx y hy hxy
    have hx' := (List.mem_filter.mp hx).1
    have hy' := (List.mem_filter.mp hy).1
    simp only [f] at hxy
    by_cases ex : x = i <;> by_cases ey : y = i
    · rw [ex, ey]
    · rw [if_pos ex, if_neg ey] at hxy
      have := habove y hy'
      rw [← hxy] at this
      exact absurd this (Nat.lt_irrefl _)
    · rw [if_neg ex, if_pos ey] at hxy
      have := habove x hx'
      rw [hxy] at this
      exact absurd this (Nat.lt_irrefl _)
    · rw [if_neg ex, if_neg ey] at hxy
      exact hxy
  · intro y hy
    obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hy
    obtain ⟨hx', hp⟩ := List.mem_filter.mp hx
    simp only [decide_eq_true_eq] at hp
    rw [List.mem_filter, List.mem_range, decide_eq_true_eq]
    simp only [f]
    by_cases ex : x = i
    · rw [if_pos ex]
      exact ⟨hs, ex ▸ habove x hx'⟩
    · rw [if_neg ex]
      exact ⟨hlt x hx', hp.resolve_left ex⟩

/-- **The deferrals of one window that a waiting Task `i` is not already
charged for**: with the dispatch vectors labelled by their Tasks, one to
one, and every vector taken inside the window of a Task of a Priority
above the stub's Task's, the vectors deferred that are `i`'s own or of a
Task of a Priority below `i`'s are at most as many as the Tasks of a
Priority below `i`'s. -/
theorem window_deferrals [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {σ0 σ : MS NT NR NP NL NS NE A} {a0 a : arch.cm4.plan.ArchState} {l : List Nat}
    (h : WRun ki ai ti tables hv pv σ0 a0 l σ a)
    (task prio : Nat → Nat) (stub i : Nat) (hs : stub < NT.val)
    (hinj : ∀ v ∈ l, ∀ w ∈ l, task v = task w → v = w)
    (hlt : ∀ v ∈ l, task v < NT.val)
    (habove : ∀ v ∈ l, prio stub < prio (task v)) :
    (l.filter (fun v => decide (task v = i ∨ prio (task v) < prio i))).length ≤
      ((List.range NT.val).filter (fun u => decide (prio u < prio i))).length := by
  obtain ⟨hnd, _, _⟩ := deferred_once (hv := hv) hb hNT htab h
  have hnd' : (l.map task).Nodup := by
    rw [List.nodup_map_iff_inj_on hnd]
    exact fun x hx y hy e => hinj x hx y hy e
  have key := deferral_count prio NT.val stub i (l.map task) hnd'
    (fun u hu => by obtain ⟨v, hv', rfl⟩ := List.mem_map.mp hu; exact hlt v hv')
    (fun u hu => by obtain ⟨v, hv', rfl⟩ := List.mem_map.mp hu; exact habove v hv') hs
  rw [List.filter_map, List.length_map] at key
  exact key

end P18
