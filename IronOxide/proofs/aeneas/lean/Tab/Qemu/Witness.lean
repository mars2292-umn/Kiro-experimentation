import Tab.Qemu.Join
open Aeneas Aeneas.Std Result

/-! # Witnesses of the table hypotheses, on this configuration (2026-12-03)

`tables_facts` (`Tab/Qemu/Join.lean`) holds of the Kernel's adapter over
any `SystemTables` instance with this configuration's generated members.
Here one such instance is exhibited (over the unit type: the generated
`binding`, `dispatch_vector`, `intake_vector` and line count; the crate's
own instance is not translated as a whole), with the adapter over it, so
that `IsSysTables`, `TablesFacts` and `TabOk` are stated with no
hypothesis: `witness_IsSysTables`, `witness_TablesFacts`, `witness_TabOk`.
By hand, for this configuration only (the other configurations' files are
generated from one template and have no such file). No `sorry`. -/

namespace rsk_system

deriving instance Inhabited for _root_.rsk_kernel.arch.SystemTables
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.entry.Tables

/-- A `SystemTables` instance over the unit type with this configuration's
generated `binding`, `dispatch_vector`, `intake_vector` and line count. -/
def stiW : _root_.rsk_kernel.arch.SystemTables Unit :=
  { (default : _root_.rsk_kernel.arch.SystemTables Unit) with
    binding := Sys.Insts.Rsk_kernelArchSystemTables.binding,
    dispatch_vector := Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector,
    intake_vector := Sys.Insts.Rsk_kernelArchSystemTables.intake_vector,
    IRQ_COUNT := ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT }

/-- The Kernel's adapter over it, method by method. -/
def tiW : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables Unit) :=
  { (default : _root_.rsk_kernel.arch.cm4.entry.Tables (_root_.rsk_kernel.arch.cm4.SysTables Unit)) with
    binding := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.binding stiW,
    dispatch_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dispatch_vector stiW,
    intake_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.intake_vector stiW,
    stack_top := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_top stiW,
    stack_bottom := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.stack_bottom stiW,
    task_entry_address := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.task_entry_address stiW,
    irq_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.irq_count stiW,
    config_checksum := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.config_checksum stiW,
    layout_checksum := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.layout_checksum stiW,
    timer_vector := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.timer_vector stiW,
    boot_expect := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.boot_expect stiW,
    fp_flush_to_zero := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.fp_flush_to_zero stiW,
    tick_hz := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.tick_hz stiW,
    dma_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dma_count stiW,
    dma := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.dma stiW,
    endpoint_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint_count stiW,
    endpoint := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint stiW,
    endpoint_storage := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.endpoint_storage stiW,
    signal_count := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.signal_count stiW,
    signal := _root_.rsk_kernel.arch.cm4.SysTables.Insts.Rsk_kernelArchCm4EntryTables.signal stiW }

theorem witness_IsSys : IsSys stiW := ⟨rfl, rfl, rfl, rfl⟩

theorem witness_IsSysTables : P18.IsSysTables tiW stiW where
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

/-- **`TablesFacts`, and with it `TabOk`, of the generated tables of this
configuration**: no hypothesis left. -/
theorem witness_TablesFacts (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    P18.TablesFacts tiW tables vectorOf NT.val Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT :=
  tables_facts witness_IsSysTables witness_IsSys tables

theorem witness_TabOk (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    P18.TabOk tiW tables vectorOf NT.val := (witness_TablesFacts tables).tab

end rsk_system
