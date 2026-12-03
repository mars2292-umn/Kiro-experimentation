import Sched.ResetAll
import Sched.TablesAdapter
import Tab.Stimulus.Proofs
open Aeneas Aeneas.Std Result

/-! # The generated tables of `Stimulus` meet the Kernel's theorems (2026-12-03)

`Tab/Stimulus/Proofs.lean` proves, of this configuration's generated
accessors, what the Property 18 theorems ask of the tables. Until this
file those statements met the theorems' hypotheses by name only: a table
translation had its own copy of the Kernel's type `Binding`. Since
2026-12-03 `Tab/Stimulus/Tables.lean` uses the Kernel's (the copy is
removed from the translation and `Sched/Kernel.lean` imported), and this
file states the hypotheses themselves:

- `IsSys`: a `SystemTables` instance whose `binding`, `dispatch_vector`,
  `intake_vector` and `IRQ_COUNT` are the generated ones. The crate's own
  instance (over its unit type `Sys`) is such a one; it is not translated
  as a whole (`task_entry_address` casts function pointers), so the
  statement is of every instance with these four members, over any type.
- `tables_facts`: **`TablesFacts` of the Kernel's adapter over such an
  instance** (`Sched/ResetAll.lean`; `IsSysTables`, the adapter method by
  method, `Sched/TablesAdapter.lean`): `TabOk`, `hbt`, `hrange`, `hdvt`
  and `hasc` of `property18_selected_from_reset`, with the vector of a
  Task 16 more than its dispatch line (`vectorOf`).

Generated from one template for every configuration. No `sorry`. -/

namespace hil_stimulus_system

variable {S : Type}

/-- A `SystemTables` instance with this configuration's generated
`binding`, `dispatch_vector`, `intake_vector` and line count. -/
structure IsSys (sti : _root_.rsk_kernel.arch.SystemTables S) : Prop where
  binding : sti.binding = Sys.Insts.Rsk_kernelArchSystemTables.binding
  dispatch_vector : sti.dispatch_vector = Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector
  intake_vector : sti.intake_vector = Sys.Insts.Rsk_kernelArchSystemTables.intake_vector
  irq_count : sti.IRQ_COUNT = ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT

/-- The dispatch vector of Task `t`: 16 more than its dispatch line. -/
def vectorOf (t : Nat) : Nat :=
  if h : t < DISPATCH_IRQ.val.length then 16 + (DISPATCH_IRQ.val[t]).val else 0

/-- **The tables' premises of the Property 18 theorems hold of the
Kernel's adapter over this configuration's generated tables.** -/
theorem tables_facts {ti : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables S)}
    {sti : _root_.rsk_kernel.arch.SystemTables S} (ha : P18.IsSysTables ti sti) (hs : IsSys sti)
    (tables : _root_.rsk_kernel.arch.cm4.SysTables S) :
    P18.TablesFacts ti tables vectorOf NT.val Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT := by
  have hDl : DISPATCH_IRQ.val.length = NT.val := by
    have := DISPATCH_IRQ.property; rw [nt_eq]; scalar_tac
  have eb : ∀ n, ti.binding tables n = Sys.Insts.Rsk_kernelArchSystemTables.binding n := by
    intro n
    rw [ha.binding, ← hs.binding]
    rfl
  have ed : ∀ t, ti.dispatch_vector tables t
      = Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t := by
    intro t
    rw [ha.dispatch_vector, ← hs.dispatch_vector]
    rfl
  have ei : ∀ t, ti.intake_vector tables t
      = Sys.Insts.Rsk_kernelArchSystemTables.intake_vector t := by
    intro t
    rw [ha.intake_vector, ← hs.intake_vector]
    rfl
  have hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (_root_.rsk_kernel.arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val := by
    intro m t h
    rw [eb] at h
    have := binding_dispatch_lt m
    rw [h] at this
    simp only [WP.spec_ok] at this
    exact this t rfl
  refine ⟨⟨?_, ?_, ?_⟩, hbt, ?_, ?_, ?_, ?_⟩
  · intro n t h
    have ht := hbt n t h
    rw [eb] at h
    have hd := tabok_bind_vec n t h
    have hp := dispatch_vector_post t
    rw [hd] at hp
    simp only [WP.spec_ok] at hp
    unfold vectorOf
    simp only [show t.val < DISPATCH_IRQ.val.length by omega, _root_.dite_true]
    exact (hp (by omega)).symm
  · intro t v ht h
    rw [ed] at h
    rw [eb]
    exact tabok_vec_bind t v ht h
  · intro t v h u
    rw [ei] at h
    rw [eb]
    exact tabok_intake_bind t v h u
  · rw [ha.irq_count]
    show sti.IRQ_COUNT = _
    exact hs.irq_count
  · intro n t h
    rw [eb] at h
    exact binding_dispatch_range n t h
  · intro t _
    obtain ⟨v, hv, _⟩ := spec_ok_ex (dispatch_vector_t t)
    exact ⟨v, by rw [ed]; exact hv⟩
  · intro t u a b htu hu h1 h2
    rw [ed] at h1 h2
    exact dispatch_vector_ascending t u a b htu hu h1 h2

end hil_stimulus_system
