import Sched.ArchBound
import Sched.Boot
import Sched.SelectAfter
import Sched.BoundAll
open Aeneas Aeneas.Std Result

/-! # The Kernel-side classes hold of the linked Kernel (2026-12-02)

The entry cores' statements over the hardware trait (`Sched/ArchHw*.lean`)
and over the level records are proven for any implementation of
`KernelOps` that meets a contract: `KSpec` and `KSpecD` (the preemption
stack), `KBoot` (`validate` and `init`), `KBp` (the BASEPRI the state
calls for). Each is proven of a trait instance whose methods are the
extracted ones (`bound_kspec` over `IsBound`, `bound_kboot` over
`IsBoundBoot`, `bound_kbp` over `IsBoundT`): three structures of
equations, each a hypothesis.

Aeneas extracts the methods of `impl KernelOps for Bound`, and no record
of them. This file writes the record and discharges the three hypotheses:

- `linked ki0`: any instance with the thirty-six methods the proofs name
  replaced by the extracted ones (the other methods, which no entry core
  statement reads, are `ki0`'s).
- `linked_isboundt`, `linked_isbound`, `linked_isboundboot`: it satisfies
  the three structures, by `rfl`.
- `linked_kspecd`, `linked_kboot`, `linked_kbp`: **so `KSpecD` (with
  `KSpec`), `KBoot` and `KBp` hold of it, with no hypothesis.**

Read, not proven: that the instance rustc links for `Bound` is this
record (Aeneas translates each method from the crate as rustc compiles
it; the record is assembled by the compiler). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The trait instance of the linked Kernel: the extracted methods. -/
def linked (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE) :=
  { ki0 with
    depth := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.depth,
    top := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top,
    job_info := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_info,
    stack_at := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.stack_at,
    is_killed := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.is_killed,
    eligible := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.eligible,
    basepri_now := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now,
    next_compare := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.next_compare,
    source_masked := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.source_masked,
    partition_stopped := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.partition_stopped,
    partition_view := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.partition_view,
    dma_permitted := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dma_permitted,
    in_ro_window := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.in_ro_window,
    message_permitted := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.message_permitted,
    safe_state := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.safe_state,
    task_count := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.task_count,
    partition_count := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.partition_count,
    config_checksum := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.config_checksum,
    layout_checksum := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.layout_checksum,
    start := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start,
    dispatch := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch,
    job_return := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return,
    svc_lock := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock,
    svc_unlock := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock,
    settle := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle,
    intake := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.intake,
    timer_event := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event,
    observe := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe,
    fault := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault,
    fault_of := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of,
    record_event := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.record_event,
    take_reinit := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit,
    take_stop_dma := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma,
    boot_failed := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_failed,
    boot_info := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info,
    validate := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.validate,
    init := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.init }

theorem linked_isboundt (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    IsBoundT (linked ki0) where
  depth := rfl
  top := rfl
  job_info := rfl
  stack_at := rfl
  is_killed := rfl
  eligible := rfl
  basepri_now := rfl
  next_compare := rfl
  source_masked := rfl
  partition_stopped := rfl
  partition_view := rfl
  dma_permitted := rfl
  in_ro_window := rfl
  message_permitted := rfl
  safe_state := rfl
  task_count := rfl
  partition_count := rfl
  config_checksum := rfl
  layout_checksum := rfl
  start := rfl
  dispatch := rfl
  job_return := rfl
  svc_lock := rfl
  svc_unlock := rfl
  settle := rfl
  intake := rfl
  timer_event := rfl
  fault := rfl
  fault_of := rfl
  record_event := rfl
  take_reinit := rfl
  take_stop_dma := rfl
  boot_failed := rfl
  boot_info := rfl
  validate := rfl
  init := rfl
  observe := rfl

theorem linked_isbound (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    IsBound (linked ki0) where
  start := rfl
  job_info := rfl
  depth := rfl
  dispatch := rfl
  job_return := rfl
  svc_lock := rfl
  svc_unlock := rfl
  settle := rfl
  intake := rfl
  timer_event := rfl
  fault := rfl
  take_reinit := rfl
  take_stop_dma := rfl
  record_event := rfl
  fault_of := rfl
  top := rfl
  boot_failed := rfl
  boot_info := rfl

theorem linked_isboundboot (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    IsBoundBoot (linked ki0) where
  validate := rfl
  init := rfl

/-- **The preemption-stack contract holds of the linked Kernel.** -/
theorem linked_kspecd (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    KSpecD (linked ki0) kvB okB := bound_kspec (linked_isbound ki0)

theorem linked_kspec (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    KSpec (linked ki0) kvB okB := (linked_kspecd ki0).toKSpec

/-- **The boot contract holds of the linked Kernel.** -/
theorem linked_kboot (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    KBoot (linked ki0) kvB okB := bound_kboot (linked_isboundboot ki0)

/-- **The BASEPRI contract holds of the linked Kernel.** -/
theorem linked_kbp (ki0 : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    KBp (linked ki0) bpB := bound_kbp (linked_isboundt ki0)

end P18
