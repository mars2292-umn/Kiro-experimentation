import Sched.ResetAll
import Sched.TablesAdapter
import Sched.SvcFrameApart
import Sched.WitnessesLast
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

/-- **`P18.StackTab` of the Kernel's adapter over this configuration's
generated `stack_bottom` and `stack_top`** (2026-12-06;
`Sched/SvcFrameApart.lean`): each Partition's stack region is the bottom
of its RAM interval, for a layout `l` of the Kernel's type with the
generated `LAYOUT`'s base and stack size per Partition (the table
translation has its own copy of the layout's types). -/
theorem stack_tab {NPk : Usize}
    {ti : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables S)}
    {sti : _root_.rsk_kernel.arch.SystemTables S} (ha : P18.IsSysTables ti sti)
    (hsb : sti.stack_bottom = Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom)
    (hst : sti.stack_top = Sys.Insts.Rsk_kernelArchSystemTables.stack_top)
    (tables : _root_.rsk_kernel.arch.cm4.SysTables S)
    {l : _root_.rsk_kernel.rsk_logic.logic.mpu.Layout NPk} (hn : NPk.val = NP.val)
    (hl : ∀ j pl, LAYOUT.partitions.val[j]? = some pl →
      (P18.plAt l.partitions j).ram.base.val = pl.ram.base.val ∧
      (P18.plAt l.partitions j).stack_size.val = pl.stack_size.val) :
    P18.StackTab ti tables l := by
  refine ⟨fun p b t hb ht h32 => ?_⟩
  rw [ha.stack_bottom] at hb
  rw [ha.stack_top] at ht
  unfold _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_bottom at hb
  unfold _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_top at ht
  rw [hsb] at hb
  rw [hst] at ht
  obtain ⟨hp, pl, hx, e1, e2⟩ := stack_region p b t hb ht h32
  obtain ⟨h1, h2⟩ := hl _ pl hx
  exact ⟨by omega, by omega, by omega⟩

/-- Every Partition's stack region in the generated `LAYOUT` lies apart
from the Kernel's RAM interval there. -/
theorem layout_stacks_apart : ∀ pl ∈ LAYOUT.partitions.val,
    pl.ram.base.val + pl.stack_size.val ≤ LAYOUT.kernel_ram.base.val ∨
    LAYOUT.kernel_ram.base.val + 2 ^ LAYOUT.kernel_ram.size_log2.val ≤ pl.ram.base.val := by
  unfold LAYOUT
  simp [Array.make]

/-- **`P18.StackApart` of the Kernel's adapter over this configuration's
generated stack accessors** (2026-12-06; `Sched/SvcFrameApart.lean`): each
Partition's stack region lies apart from the Kernel's RAM interval of the
generated `LAYOUT`, by that layout's own numbers. -/
theorem stack_apart
    {ti : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables S)}
    {sti : _root_.rsk_kernel.arch.SystemTables S} (ha : P18.IsSysTables ti sti)
    (hsb : sti.stack_bottom = Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom)
    (hst : sti.stack_top = Sys.Insts.Rsk_kernelArchSystemTables.stack_top)
    (tables : _root_.rsk_kernel.arch.cm4.SysTables S) :
    P18.StackApart ti tables LAYOUT.kernel_ram.base.val
      (LAYOUT.kernel_ram.base.val + 2 ^ LAYOUT.kernel_ram.size_log2.val) := by
  refine ⟨fun p b t hb ht h32 => ?_⟩
  rw [ha.stack_bottom] at hb
  rw [ha.stack_top] at ht
  unfold _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_bottom at hb
  unfold _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_top at ht
  rw [hsb] at hb
  rw [hst] at ht
  obtain ⟨_, pl, hx, e1, e2⟩ := stack_region p b t hb ht h32
  have := layout_stacks_apart pl (List.mem_of_getElem? hx)
  omega

/-- **The tables bind a dispatch vector to every Task of this
configuration** (`hdvt` of `P18.jr_sim`; 2026-12-11, from `tables_facts` by
`P18.dvt_of_facts`). -/
theorem tables_dvt {ti : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables S)}
    {sti : _root_.rsk_kernel.arch.SystemTables S} (ha : P18.IsSysTables ti sti) (hs : IsSys sti)
    (tables : _root_.rsk_kernel.arch.cm4.SysTables S) :
    ∀ u, u < NT.val → P18.DV ti tables (vectorOf u) :=
  P18.dvt_of_facts (tables_facts ha hs tables) (by rw [nt_eq]; scalar_tac)

/-- **A vector the tables bind to the Kernel is the time base's**
(2026-12-22, the premise `hK` of `P18.irq_kernel_calls`): of the Kernel's
adapter over this configuration's generated tables, from
`binding_kernel_timer`. So `irq_entry_core`'s branch for another
Kernel-bound vector is not taken with these tables. -/
theorem tables_kernel_timer {ti : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables S)}
    {sti : _root_.rsk_kernel.arch.SystemTables S} (ha : P18.IsSysTables ti sti) (hs : IsSys sti)
    (htv : sti.TIMER_VECTOR = Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR)
    (tables : _root_.rsk_kernel.arch.cm4.SysTables S) (n : U16)
    (h : ti.binding tables n = ok _root_.rsk_kernel.arch.cm4.entry.Binding.Kernel) :
    ti.timer_vector tables = ok n := by
  have eb : ti.binding tables n = Sys.Insts.Rsk_kernelArchSystemTables.binding n := by
    rw [ha.binding, ← hs.binding]
    rfl
  rw [eb] at h
  have hk := binding_kernel_timer n
  rw [h] at hk
  simp only [WP.spec_ok] at hk
  have hv := hk trivial
  rw [ha.timer_vector]
  unfold _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.timer_vector
  rw [htv, timer_vector_eq]
  congr 1
  scalar_tac

end hil_stimulus_system
