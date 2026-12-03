import Sched.ApplyHw
import Sched.CoreReal
import Hw.Total
open Aeneas Aeneas.Std Result

/-! # The hardware operations return on the register model (2026-12-01)

The entry cores' totality (`Sched/CoreTotal.lean`, `Sched/CoreReal.lean`)
is relative to `HwT`: every method of the hardware trait returns. The
register drivers were shown to return on their own (`Hw/Total.lean`), and
the two were not joined. Here they are, for the hardware as the Kernel has
it (`archM` of `Sched/ApplyHw.lean`: the compiled `apply_on` on the
register model, the leaves, and the trait's other methods):

- `model_regst`: the register model's reads and writes return.
- `apply_on_total`: **`apply_on` returns for every action**, over any
  register file whose accesses return and any leaves that return
  (`LeavesT`): each arm is one register driver or one leaf.
- `archm_hwt`: **`HwT` holds of `archM`**, given `LeavesT` and that the
  trait's other methods return (`RestT`).
- `*_core_archm`: the entry cores of the linked Kernel return on that
  hardware and keep the Kernel's invariant, with `HwT` no longer assumed.

What stays assumed is what is not Kernel code that a translation reaches:
`LeavesT` (on the Target each leaf is one instruction or one function of
the Kernel_Unsafe_Module: volatile accesses, which dereference raw
pointers) and `RestT` (the clearing of a pending supervisor call, the
discard of a stacking fault, the two copies and the four readings: the
same module). That the Target's `Cm4Hw` is `archM` is as in
`Sched/ApplyHw.lean`: its `apply` is this `apply_on` by a one-line body,
and the memory-mapped registers behave as the register file (HW-05).
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {L R : Type} {ri : arch.cm4.drivers.Regs R} {li : arch.cm4.apply.Leaves L}

/-- The register model's reads and writes return. -/
instance model_regst : Hw.RegsT Hw.model where
  read := fun r a => by simp only [Hw.model, WP.spec_ok]
  write := fun r a v => by simp only [Hw.model, WP.spec_ok]
  write_u8 := fun r a v => by simp only [Hw.model, WP.spec_ok]

/-- Every operation that is not a register driver returns. -/
class LeavesT (li : arch.cm4.apply.Leaves L) : Prop where
  write_basepri : ∀ (l : L) (a0 : Std.U8), li.write_basepri l a0 ⦃ _ => True ⦄
  primask_set : ∀ (l : L) , li.primask_set l  ⦃ _ => True ⦄
  primask_clear : ∀ (l : L) , li.primask_clear l  ⦃ _ => True ⦄
  barrier : ∀ (l : L) , li.barrier l  ⦃ _ => True ⦄
  timebase_arm : ∀ (l : L) (a0 : Std.U64), li.timebase_arm l a0 ⦃ _ => True ⦄
  timebase_rearm : ∀ (l : L) (a0 : Std.U64), li.timebase_rearm l a0 ⦃ _ => True ⦄
  timebase_cancel : ∀ (l : L) , li.timebase_cancel l  ⦃ _ => True ⦄
  timebase_ack : ∀ (l : L) , li.timebase_ack l  ⦃ _ => True ⦄
  timebase_init : ∀ (l : L) , li.timebase_init l  ⦃ _ => True ⦄
  mpu_load : ∀ (l : L) (a0 : rsk_logic.logic.mpu.View), li.mpu_load l a0 ⦃ _ => True ⦄
  fpu_set_access : ∀ (l : L) (a0 : Bool), li.fpu_set_access l a0 ⦃ _ => True ⦄
  write_frame : ∀ (l : L) (a0 : Std.U32) (a1 : Std.U32), li.write_frame l a0 a1 ⦃ _ => True ⦄
  clear_fault_status : ∀ (l : L) , li.clear_fault_status l  ⦃ _ => True ⦄
  dma_program : ∀ (l : L) (a0 : Std.U32) (a1 : Std.U32) (a2 : Std.U32) (a3 : Std.U32), li.dma_program l a0 a1 a2 a3 ⦃ _ => True ⦄
  dma_stop : ∀ (l : L) (a0 : Std.U32), li.dma_stop l a0 ⦃ _ => True ⦄
  dma_list_off : ∀ (l : L) (a0 : Std.U32), li.dma_list_off l a0 ⦃ _ => True ⦄
  dma_write : ∀ (l : L) (a0 : Std.U32) (a1 : Std.U32), li.dma_write l a0 a1 ⦃ _ => True ⦄
  ppi_disable_all : ∀ (l : L) , li.ppi_disable_all l  ⦃ _ => True ⦄
  partition_reinit : ∀ (l : L) (a0 : Std.U8), li.partition_reinit l a0 ⦃ _ => True ⦄
  watchdog_start : ∀ (l : L) (a0 : Std.U32), li.watchdog_start l a0 ⦃ _ => True ⦄
  watchdog_feed : ∀ (l : L) , li.watchdog_feed l  ⦃ _ => True ⦄
  copy_words : ∀ (l : L) (a0 : Std.U32) (a1 : Std.U32) (a2 : Std.U32), li.copy_words l a0 a1 a2 ⦃ _ => True ⦄
  trace : ∀ (l : L) (a0 : Std.U8) (a1 : Std.U32), li.trace l a0 a1 ⦃ _ => True ⦄

@[step] theorem leaf_write_basepri [LeavesT li] (l : L) (a0 : Std.U8) :
    li.write_basepri l a0 ⦃ _ => True ⦄ := LeavesT.write_basepri l a0
@[step] theorem leaf_primask_set [LeavesT li] (l : L)  :
    li.primask_set l  ⦃ _ => True ⦄ := LeavesT.primask_set l 
@[step] theorem leaf_primask_clear [LeavesT li] (l : L)  :
    li.primask_clear l  ⦃ _ => True ⦄ := LeavesT.primask_clear l 
@[step] theorem leaf_barrier [LeavesT li] (l : L)  :
    li.barrier l  ⦃ _ => True ⦄ := LeavesT.barrier l 
@[step] theorem leaf_timebase_arm [LeavesT li] (l : L) (a0 : Std.U64) :
    li.timebase_arm l a0 ⦃ _ => True ⦄ := LeavesT.timebase_arm l a0
@[step] theorem leaf_timebase_rearm [LeavesT li] (l : L) (a0 : Std.U64) :
    li.timebase_rearm l a0 ⦃ _ => True ⦄ := LeavesT.timebase_rearm l a0
@[step] theorem leaf_timebase_cancel [LeavesT li] (l : L)  :
    li.timebase_cancel l  ⦃ _ => True ⦄ := LeavesT.timebase_cancel l 
@[step] theorem leaf_timebase_ack [LeavesT li] (l : L)  :
    li.timebase_ack l  ⦃ _ => True ⦄ := LeavesT.timebase_ack l 
@[step] theorem leaf_timebase_init [LeavesT li] (l : L)  :
    li.timebase_init l  ⦃ _ => True ⦄ := LeavesT.timebase_init l 
@[step] theorem leaf_mpu_load [LeavesT li] (l : L) (a0 : rsk_logic.logic.mpu.View) :
    li.mpu_load l a0 ⦃ _ => True ⦄ := LeavesT.mpu_load l a0
@[step] theorem leaf_fpu_set_access [LeavesT li] (l : L) (a0 : Bool) :
    li.fpu_set_access l a0 ⦃ _ => True ⦄ := LeavesT.fpu_set_access l a0
@[step] theorem leaf_write_frame [LeavesT li] (l : L) (a0 : Std.U32) (a1 : Std.U32) :
    li.write_frame l a0 a1 ⦃ _ => True ⦄ := LeavesT.write_frame l a0 a1
@[step] theorem leaf_clear_fault_status [LeavesT li] (l : L)  :
    li.clear_fault_status l  ⦃ _ => True ⦄ := LeavesT.clear_fault_status l 
@[step] theorem leaf_dma_program [LeavesT li] (l : L) (a0 : Std.U32) (a1 : Std.U32) (a2 : Std.U32) (a3 : Std.U32) :
    li.dma_program l a0 a1 a2 a3 ⦃ _ => True ⦄ := LeavesT.dma_program l a0 a1 a2 a3
@[step] theorem leaf_dma_stop [LeavesT li] (l : L) (a0 : Std.U32) :
    li.dma_stop l a0 ⦃ _ => True ⦄ := LeavesT.dma_stop l a0
@[step] theorem leaf_dma_list_off [LeavesT li] (l : L) (a0 : Std.U32) :
    li.dma_list_off l a0 ⦃ _ => True ⦄ := LeavesT.dma_list_off l a0
@[step] theorem leaf_dma_write [LeavesT li] (l : L) (a0 : Std.U32) (a1 : Std.U32) :
    li.dma_write l a0 a1 ⦃ _ => True ⦄ := LeavesT.dma_write l a0 a1
@[step] theorem leaf_ppi_disable_all [LeavesT li] (l : L)  :
    li.ppi_disable_all l  ⦃ _ => True ⦄ := LeavesT.ppi_disable_all l 
@[step] theorem leaf_partition_reinit [LeavesT li] (l : L) (a0 : Std.U8) :
    li.partition_reinit l a0 ⦃ _ => True ⦄ := LeavesT.partition_reinit l a0
@[step] theorem leaf_watchdog_start [LeavesT li] (l : L) (a0 : Std.U32) :
    li.watchdog_start l a0 ⦃ _ => True ⦄ := LeavesT.watchdog_start l a0
@[step] theorem leaf_watchdog_feed [LeavesT li] (l : L)  :
    li.watchdog_feed l  ⦃ _ => True ⦄ := LeavesT.watchdog_feed l 
@[step] theorem leaf_copy_words [LeavesT li] (l : L) (a0 : Std.U32) (a1 : Std.U32) (a2 : Std.U32) :
    li.copy_words l a0 a1 a2 ⦃ _ => True ⦄ := LeavesT.copy_words l a0 a1 a2
@[step] theorem leaf_trace [LeavesT li] (l : L) (a0 : Std.U8) (a1 : Std.U32) :
    li.trace l a0 a1 ⦃ _ => True ⦄ := LeavesT.trace l a0 a1

/-- **`apply_on` returns for every action.** -/
theorem apply_on_total [Hw.RegsT ri] [LeavesT li] (r : R) (l : L) (a : arch.cm4.entry.Action) :
    arch.cm4.apply.apply_on ri li r l a ⦃ _ => True ⦄ := by
  unfold arch.cm4.apply.apply_on
  cases a <;> simp only [] <;> step*

/-! ## The hardware as the Kernel has it -/

/-- The trait's methods that are not `apply` return. -/
class RestT (rs : Rest L) : Prop where
  svc_clear_pending : ∀ r l, rs.svc_clear_pending r l ⦃ _ => True ⦄
  stacking_fault_discard : ∀ r l, rs.stacking_fault_discard r l ⦃ _ => True ⦄
  copy_in : ∀ r l a b c, rs.copy_in r l a b c ⦃ _ => True ⦄
  copy_out : ∀ r l a b c, rs.copy_out r l a b c ⦃ _ => True ⦄
  now : ∀ r l, rs.now r l ⦃ _ => True ⦄
  cycles : ∀ r l, rs.cycles r l ⦃ _ => True ⦄
  boot_checks : ∀ r l e, rs.boot_checks r l e ⦃ _ => True ⦄
  boot_info : ∀ r l, rs.boot_info r l ⦃ _ => True ⦄

variable {lv : L → LV} {rs : Rest L}

theorem mapply_total [LSpec li lv] [LeavesT li] (m : MA lv) (act : arch.cm4.entry.Action) :
    mapply li lv m act ⦃ _ => True ⦄ := by
  unfold mapply
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (apply_on_total (ri := Hw.model) (li := li) m.1.reg m.1.leaf act)
    exact absurd ⟨p, hp⟩ hn

theorem mkeep_total {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'}
    (ht : ∀ r l, f r l ⦃ _ => True ⦄) (m : MA lv) : mkeep lv f hf m ⦃ _ => True ⦄ := by
  unfold mkeep
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (ht m.1.reg m.1.leaf)
    exact absurd ⟨p, hp⟩ hn

theorem mkeepw_total {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'}
    (ht : ∀ r l, f r l ⦃ _ => True ⦄) (m : MA lv) : mkeepw lv f hf m ⦃ _ => True ⦄ := by
  unfold mkeepw
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (ht m.1.reg m.1.leaf)
    exact absurd ⟨p, hp⟩ hn

/-- **Every method of the hardware trait returns on the register model**:
`HwT`, the assumption of the entry cores' totality, for the hardware as
the Kernel has it. -/
instance archm_hwt [LSpec li lv] [RSpec rs lv] [LeavesT li] [RestT rs] : HwT (archM li rs lv) where
  apply := fun hw act => mapply_total hw act
  svc_clear_pending := fun hw =>
    mkeep_total (hf := RSpec.svc_clear_pending) RestT.svc_clear_pending hw
  stacking_fault_discard := fun hw =>
    mkeep_total (hf := RSpec.stacking_fault_discard) RestT.stacking_fault_discard hw
  copy_in := fun hw a b c =>
    mkeepw_total (hf := RSpec.copy_in) (fun r l => RestT.copy_in r l a b c) hw
  copy_out := fun hw a b c =>
    mkeepw_total (hf := RSpec.copy_out) (fun r l => RestT.copy_out r l a b c) hw
  now := fun hw => RestT.now hw.1.reg hw.1.leaf
  cycles := fun hw => RestT.cycles hw.1.reg hw.1.leaf
  boot_checks := fun hw e => RestT.boot_checks hw.1.reg hw.1.leaf e
  boot_info := fun hw => RestT.boot_info hw.1.reg hw.1.leaf

/-! ## The entry cores on that hardware -/

section cores
variable {NT NR NL NP NS NE : Usize} {T : Type} {ti : arch.cm4.entry.Tables T}
  {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  [LSpec li lv] [RSpec rs lv] [LeavesT li] [RestT rs] [TabT ti NT.val NP.val]

/-- **An SVC returns** on the linked Kernel and the register model, and
keeps the Kernel's invariant. -/
theorem svc_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE) (hw : MA lv)
    (tables : T) (state : arch.cm4.plan.ArchState) (frame : Array U32 8#usize) (number : U8)
    (hk : BX k) :
    arch.cm4.entry.svc_core ki (archM li rs lv) ti k hw tables state frame number
      ⦃ r => BX r.2.1 ⦄ := by
  have := bound_kopst_nh hb (nohist NT NR NP NL NS NE)
  exact svc_core_t k hw tables state frame number hk

/-- **An interrupt entry returns**, the same. -/
theorem irq_entry_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE)
    (hw : MA lv) (tables : T) (state : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
    (hk : BX k)
    (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val) :
    arch.cm4.entry.irq_entry_core ki (archM li rs lv) ti k hw tables state ipsr psp control er
      ⦃ r => BX r.2.1 ⦄ :=
  irq_entry_core_real hb k hw tables state ipsr psp control er hk hcp

/-- **The epilogue returns**, the same. -/
theorem epilogue_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE)
    (hw : MA lv) (tables : T) (state : arch.cm4.plan.ArchState) (n : U32) (hk : BX k) :
    arch.cm4.entry.epilogue_core ki (archM li rs lv) ti k hw tables state n ⦃ r => BX r.2.1 ⦄ :=
  epilogue_core_real hb k hw tables state n hk

/-- **A fault entry returns**, the same. -/
theorem fault_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE)
    (hw : MA lv) (tables : T) (state : arch.cm4.plan.ArchState) (kind : U8) (ink : Bool)
    (hk : BX k) :
    arch.cm4.entry.fault_core ki (archM li rs lv) ti k hw tables state kind ink
      ⦃ r => BX r.2.1 ⦄ :=
  fault_core_real hb k hw tables state kind ink hk

/-- **The start returns**, the same. -/
theorem start_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE)
    (hw : MA lv) (tables : T) (state : arch.cm4.plan.ArchState) (hk : BX k) :
    arch.cm4.entry.start_core ki (archM li rs lv) ti k hw tables state ⦃ r => BX r.2.1 ⦄ :=
  start_core_real hb k hw tables state hk

/-- **The boot returns**, and leaves the Kernel's invariant when it passes. -/
theorem boot_core_archm (hb : IsBoundT ki) (k : arch.bound.Bound NT NR NP NL NS NE)
    (hw : MA lv) (tables : T) (state : arch.cm4.plan.ArchState) :
    arch.cm4.entry.boot_core ki (archM li rs lv) ti k hw tables state
      ⦃ r => r.1 = true → BX r.2.1 ⦄ :=
  boot_core_real hb k hw tables state

end cores

end P18
