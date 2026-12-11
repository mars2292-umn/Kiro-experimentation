import Tab.Qemu.Witness
open Aeneas Aeneas.Std Result

/-! # Witnesses of `STabT` and `TabT`, on this configuration (2026-12-11)

`STabT` (`Sched/TablesAdapter.lean`) asks every member of a `SystemTables`
instance to return, and `systables_tabt` gives `TabT` of the Kernel's
adapter over such an instance. Neither had a closed instance: the crate's
own `impl SystemTables for Sys` is not translated as a whole.

Here a whole instance is built over the unit type, `stiT`:

- seven members are the generated ones: `binding`, `dispatch_vector`,
  `intake_vector`, `stack_top`, `stack_bottom`, `TIMER_VECTOR` and the line
  count (their returns: `Tab/Qemu/Proofs.lean`);
- the other sixteen are constants. `dma`, `signal` and `endpoint` are
  translated, and return (`dma_t`, `signal_t`, `endpoint_t`), but over the
  table translation's own copies of the Kernel's record types, so they do
  not fit a `SystemTables` of the Kernel's; `task_entry_address`
  (function-pointer casts) and `endpoint_storage` (a pointer cast) are not
  translated; and the eleven plain constants of the trait (the two
  checksums, `PRIORITY_BITS`, `CPUID`, `HFCLK_XTAL`, `FPU_NEEDED`,
  `FP_FLUSH_TO_ZERO`, `TICK_HZ` and the three counts) are fixed values,
  not this configuration's.

So the witness shows the two classes are satisfiable on the generated
accessors that walk the Tasks and the Partitions, the members whose
return is not immediate; it is not a statement about the sixteen members
filled in by hand. By hand, for this configuration only. No `sorry`. -/

namespace rsk_system

deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.DmaCfg
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.SignalCfg
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.EndpointCfg

/-- A whole `SystemTables` instance over the unit type: this
configuration's generated accessors, constants for the members the
translation leaves out. -/
def stiT : _root_.rsk_kernel.arch.SystemTables Unit :=
  { IRQ_COUNT := ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT,
    CONFIG_CHECKSUM := ok 0#u32,
    LAYOUT_CHECKSUM := ok 0#u32,
    TIMER_VECTOR := Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR,
    PRIORITY_BITS := ok 3#u8,
    CPUID := ok 0#u32,
    HFCLK_XTAL := ok false,
    FPU_NEEDED := ok false,
    FP_FLUSH_TO_ZERO := ok false,
    TICK_HZ := ok 1000000#u64,
    DMA_COUNT := ok 1#usize,
    SIGNAL_COUNT := ok 1#usize,
    ENDPOINT_COUNT := ok 5#usize,
    binding := Sys.Insts.Rsk_kernelArchSystemTables.binding,
    dispatch_vector := Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector,
    intake_vector := Sys.Insts.Rsk_kernelArchSystemTables.intake_vector,
    stack_top := Sys.Insts.Rsk_kernelArchSystemTables.stack_top,
    stack_bottom := Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom,
    dma := fun _ => ok default,
    signal := fun _ => ok default,
    endpoint := fun _ => ok default,
    endpoint_storage := ok (0#u32, 0#u32),
    task_entry_address := fun _ => ok 0#u32 }

/-- The Kernel's adapter over it, method by method. -/
def tiT : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables Unit) :=
  { (default : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables Unit)) with
    binding := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.binding stiT,
    dispatch_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dispatch_vector stiT,
    intake_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.intake_vector stiT,
    stack_top := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_top stiT,
    stack_bottom := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_bottom stiT,
    task_entry_address := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.task_entry_address stiT,
    irq_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.irq_count stiT,
    config_checksum := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.config_checksum stiT,
    layout_checksum := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.layout_checksum stiT,
    timer_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.timer_vector stiT,
    boot_expect := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.boot_expect stiT,
    fp_flush_to_zero := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.fp_flush_to_zero stiT,
    tick_hz := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.tick_hz stiT,
    dma_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dma_count stiT,
    dma := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dma stiT,
    endpoint_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint_count stiT,
    endpoint := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint stiT,
    endpoint_storage := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint_storage stiT,
    signal_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.signal_count stiT,
    signal := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.signal stiT }


theorem ok_t {α : Type} (x : α) : (ok x : Result α) ⦃ _ => True ⦄ := by
  simp only [WP.spec_ok]

/-- **`STabT` of a whole instance with this configuration's generated
accessors.** -/
theorem witness_STabT : P18.STabT stiT NT.val NP.val where
  irq_count := ok_t _
  config_checksum := ok_t _
  layout_checksum := ok_t _
  timer_vector := by
    show Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR ⦃ _ => True ⦄
    rw [timer_vector_eq]; exact ok_t _
  priority_bits := ok_t _
  cpuid := ok_t _
  hfclk_xtal := ok_t _
  fpu_needed := ok_t _
  fp_flush_to_zero := ok_t _
  tick_hz := ok_t _
  dma_count := ok_t _
  signal_count := ok_t _
  endpoint_count := ok_t _
  binding := fun n => binding_t n
  dispatch_vector := fun t _ => dispatch_vector_t t
  intake_vector := fun t _ => intake_vector_t t
  stack_top := fun p _ => stack_top_t p
  stack_bottom := fun p _ => stack_bottom_t p
  dma := fun _ => ok_t _
  signal := fun _ => ok_t _
  endpoint := fun _ => ok_t _
  endpoint_storage := ok_t _
  task_entry_address := fun _ => ok_t _

theorem witness_IsSysTablesT : P18.IsSysTables tiT stiT where
  binding := rfl
  dispatch_vector := rfl
  intake_vector := rfl
  stack_top := rfl
  stack_bottom := rfl
  task_entry_address := rfl
  irq_count := rfl
  config_checksum := rfl
  layout_checksum := rfl
  timer_vector := rfl
  boot_expect := rfl
  fp_flush_to_zero := rfl
  tick_hz := rfl
  dma_count := rfl
  dma := rfl
  endpoint_count := rfl
  endpoint := rfl
  endpoint_storage := rfl
  signal_count := rfl
  signal := rfl


/-- **`TabT` of the Kernel's adapter over that instance**
(`P18.systables_tabt`). -/
theorem witness_TabT : P18.TabT tiT NT.val NP.val :=
  haveI := witness_STabT
  P18.systables_tabt witness_IsSysTablesT

end rsk_system
