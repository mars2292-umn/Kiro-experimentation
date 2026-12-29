import Tab.Qemu.Witness
open Aeneas Aeneas.Std Result

/-! # Witnesses of `STabT` and `TabT`, on this configuration (2026-12-11)

`STabT` (`Sched/TablesAdapter.lean`) asks every member of a `SystemTables`
instance to return, and `systables_tabt` gives `TabT` of the Kernel's
adapter over such an instance. Neither had a closed instance: the crate's
own `impl SystemTables for Sys` is not translated as a whole.

Here a whole instance is built over the unit type, `stiT`:

- ten members are the generated ones: `binding`, `dispatch_vector`,
  `intake_vector`, `stack_top`, `stack_bottom`, `TIMER_VECTOR`, the line
  count, and (since 2026-12-16) `dma`, `signal` and `endpoint`, read into
  the Kernel's own record types (`toKDma`, `toKSignal`, `toKEndpoint`: the
  table translation has its own copies of the three). Their returns:
  `Tab/Qemu/Proofs.lean`;
- the eleven plain constants of the trait are this configuration's (since
  2026-12-16; until then they were fixed values): the two checksums,
  `PRIORITY_BITS`, `CPUID`, `HFCLK_XTAL`, `FPU_NEEDED`, `FP_FLUSH_TO_ZERO`
  and `TICK_HZ` copied by hand from the generated
  `apps/p1-demo/gen/system_manifest.rs` (the translation leaves them out),
  the three counts the generated `ND`, `NSIG` and `NEP`. That the two
  checksums are those of the generated tables is proven
  (`Tab/Qemu/WitnessBoot.lean`);
- two members are constants that say nothing of this configuration:
  `task_entry_address` (function-pointer casts) and `endpoint_storage` (a
  pointer cast) are addresses, and are not translated.

So the witness shows the two classes are satisfiable on the generated
accessors that walk the Tasks and the Partitions, the members whose
return is not immediate; it is not a statement about the members filled
in by hand. By hand, for this configuration only. No `sorry`. -/

namespace rsk_system

deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.DmaCfg
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.SignalCfg
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.EndpointCfg

/-- The table translation's record of a DMA channel as the Kernel's. -/
def toKDma (d : rsk_kernel.arch.cm4.plan.DmaCfg) : _root_.rsk_kernel.arch.cm4.plan.DmaCfg :=
  { partition := d.partition, ptr := d.ptr, maxcnt := d.maxcnt, stops := d.stops,
    lists := d.lists, shorts := d.shorts, pins := d.pins }

def toKSignal (s : rsk_kernel.arch.cm4.plan.SignalCfg) : _root_.rsk_kernel.arch.cm4.plan.SignalCfg :=
  { partition := s.partition, task := s.task }

def toKEndpoint (e : rsk_kernel.arch.cm4.plan.EndpointCfg) :
    _root_.rsk_kernel.arch.cm4.plan.EndpointCfg :=
  { capacity := e.capacity, payload := e.payload, roles := e.roles, tasks := e.tasks,
    partitions := e.partitions, release := e.release, storage := e.storage,
    validates := e.validates }

/-- A whole `SystemTables` instance over the unit type: this
configuration's generated accessors and constants; the two addresses the
translation leaves out are 0. -/
def stiT : _root_.rsk_kernel.arch.SystemTables Unit :=
  { IRQ_COUNT := ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT,
    CONFIG_CHECKSUM := ok 0x5d04f26b#u32,
    LAYOUT_CHECKSUM := ok 0xc63f4c0d#u32,
    TIMER_VECTOR := Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR,
    PRIORITY_BITS := ok 8#u8,
    CPUID := ok 0x410fc240#u32,
    HFCLK_XTAL := ok false,
    FPU_NEEDED := ok true,
    FP_FLUSH_TO_ZERO := ok false,
    TICK_HZ := ok 25000000#u64,
    DMA_COUNT := ok ND,
    SIGNAL_COUNT := ok NSIG,
    ENDPOINT_COUNT := ok NEP,
    binding := Sys.Insts.Rsk_kernelArchSystemTables.binding,
    dispatch_vector := Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector,
    intake_vector := Sys.Insts.Rsk_kernelArchSystemTables.intake_vector,
    stack_top := Sys.Insts.Rsk_kernelArchSystemTables.stack_top,
    stack_bottom := Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom,
    dma := fun i => do
      let d ← Sys.Insts.Rsk_kernelArchSystemTables.dma i
      ok (toKDma d),
    signal := fun i => do
      let d ← Sys.Insts.Rsk_kernelArchSystemTables.signal i
      ok (toKSignal d),
    endpoint := fun i => do
      let d ← Sys.Insts.Rsk_kernelArchSystemTables.endpoint i
      ok (toKEndpoint d),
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

theorem map_t {α β : Type} {x : Result α} (h : x ⦃ _ => True ⦄) (f : α → β) :
    (do let d ← x; ok (f d) : Result β) ⦃ _ => True ⦄ :=
  WP.spec_bind h fun _ _ => ok_t _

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
  dma := fun i => map_t (dma_t i) toKDma
  signal := fun i => map_t (signal_t i) toKSignal
  endpoint := fun i => map_t (endpoint_t i) toKEndpoint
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
