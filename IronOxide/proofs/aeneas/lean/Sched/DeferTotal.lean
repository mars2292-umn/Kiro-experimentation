import Sched.LateCount
import Sched.LateWindowM
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-! # The deferrals a waiting Task is charged for, over all the windows of a stretch (2026-12-05)

`Sched/LateCount.lean` bounds the deferrals of one window that a waiting
Task `i` is not already charged for by the number of Tasks of a lower
Priority (`window_deferrals`). `Sched/LateWindowM.lean` proves that a
window opened while the level of `i` has released work is of a Task of
`i`'s Priority or a higher one (`one_low_window_machine`). The two met by
reading. This file states the step between them and the total:

- `chargeable`: the dispatch vectors deferred in a window that are `i`'s
  own or of a Task of a Priority below `i`'s: the ones the Analyzer's term
  Δ_dispatch × L_i pays for.
- `chargeable_none`: **a window whose stub is of a Task of `i`'s Priority
  or a higher one defers no such vector**, since every vector taken
  inside it is of a Task of a Priority above the stub's Task's.
- `opened_charges_nothing`: the same for a window opened on the machine
  in a stretch where the level of `i` has released work
  (`no_low_window_opens_machine`), with the vectors labelled by the
  tables' bindings.
- `stretch_total`: **over all the windows of a stretch, the one open at
  its start and those opened in it, the chargeable deferrals are at most
  the Tasks of a Priority below `i`'s**, given `window_deferrals`' bound
  for the first.

What is still joined by hand: that the lists of deferred vectors given to
`stretch_total` are those of the stretch's windows (each a `WRun` of
`Sched/LateCount.lean`); the stretch (`WPath`) records which windows open,
not the entries inside them. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

/-- The deferred vectors of a window that Task `i` is charged for. -/
def chargeable (task prio : Nat → Nat) (i : Nat) (l : List Nat) : List Nat :=
  l.filter (fun v => decide (task v = i ∨ prio (task v) < prio i))

/-- **A window of a stub of `i`'s Priority or above defers nothing `i` is
charged for.** -/
theorem chargeable_none (task prio : Nat → Nat) (i stub : Nat) (l : List Nat)
    (hs : prio i ≤ prio stub) (habove : ∀ v ∈ l, prio stub < prio (task v)) :
    chargeable task prio i l = [] := by
  unfold chargeable
  rw [List.filter_eq_nil_iff]
  intro v hv
  have := habove v hv
  simp only [decide_eq_true_eq, not_or]
  exact ⟨fun e => by rw [e] at this; omega, by omega⟩

/-- **The chargeable deferrals of all the windows of a stretch.** `w0` is
the window open at its start, if any, with `window_deferrals`' bound;
`ws` are the windows opened in it, each of a stub of `i`'s Priority or a
higher one. -/
theorem stretch_total (task prio : Nat → Nat) (i bound : Nat) (w0 : Option (List Nat))
    (ws : List (Nat × List Nat))
    (h0 : ∀ l, w0 = some l → (chargeable task prio i l).length ≤ bound)
    (hrest : ∀ p ∈ ws, prio i ≤ prio p.1 ∧ ∀ v ∈ p.2, prio p.1 < prio (task v)) :
    ((w0.toList ++ ws.map Prod.snd).map (fun l => (chargeable task prio i l).length)).sum ≤ bound := by
  have hz : ((ws.map Prod.snd).map (fun l => (chargeable task prio i l).length)).sum = 0 := by
    apply List.sum_eq_zero
    intro x hx
    obtain ⟨l, hl, rfl⟩ := List.mem_map.mp hx
    obtain ⟨p, hp, rfl⟩ := List.mem_map.mp hl
    obtain ⟨a, b⟩ := hrest p hp
    rw [chargeable_none task prio i p.1 p.2 a b]
    rfl
  rw [List.map_append, List.sum_append, hz, Nat.add_zero]
  cases w0 with
  | none => simp
  | some l => simpa using h0 l rfl

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- **A window opened on the machine while the level of `i` has released
work defers nothing `i` is charged for.** `n` is the window's exception
number (`AboveW`, from `no_low_window_opens_machine`), `l` the dispatch
vectors taken inside it, each bound to a Task of a Priority above the
Task `n` is bound to (`nest_above`, `Sched/NvicSelect.lean`). -/
theorem opened_charges_nothing {cfg : logic.Config NT NR NP} {i n : Nat}
    (hab : AboveW ti tables cfg i n) (task : Nat → Nat) (l : List Nat)
    (habove : ∀ (m : U16) (s : U8), m.val = n →
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch s) →
      ∀ v ∈ l, prio cfg s.val < prio cfg (task v)) :
    chargeable task (prio cfg) i l = [] := by
  obtain ⟨m, t, hm, hb, hp⟩ := hab
  exact chargeable_none task (prio cfg) i t.val l hp (habove m t hm hb)

end P18
