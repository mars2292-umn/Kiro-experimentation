import Sched.LevelsVectors
open Aeneas Aeneas.Std Result

/-! # The boot keeps the configuration (2026-12-15)

`init_info_cfg` (`Sched/LevelsVectors.lean`) for the whole of `boot_core`:
what the Kernel schedules by after the boot is the configuration its static
was written with. Used by `Sched/PrioImage.lean`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP NL NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T}

set_option maxHeartbeats 4000000 in
/-- **A boot that passes its checks keeps the configuration.** -/
theorem boot_core_cfg (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s')) :
    k'.cfg = k.cfg := by
  unfold arch.cm4.entry.boot_core at h
  peel h
  all_goals exact init_info_cfg hbi hbb (by assumption) (by assumption)

end P18
