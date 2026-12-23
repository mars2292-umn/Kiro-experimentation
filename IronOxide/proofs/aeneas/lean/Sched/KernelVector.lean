import Sched.CoreCalls
open Aeneas Aeneas.Std Result ControlFlow

/-!
# A Kernel-bound vector's entry is the time base's (2026-12-22)

`irq_entry_core` has a branch for a vector the tables bind to the Kernel
that is not the time base's: it returns at once, with nothing acknowledged
(audit of 2026-12-20, a low item of the Kernel). Each table translation
proves that its generated `binding` answers `Kernel` for the timer vector
alone (`binding_kernel_timer`, `Tab/<Configuration>/Proofs.lean`,
2026-12-06), and since today states it of the Kernel's adapter
(`tables_kernel_timer`, `Tab/<Configuration>/Join.lean`): the premise `hK`
below. Here the consequence for the entry core:

- `irq_kernel_calls`: **with such tables, an interrupt entry from Thread
  mode on a Kernel-bound vector makes the time base's calls** (the clock
  reading, `timer_event`, `apply_core`): what `irq_timer_calls` concludes
  with the vector supposed the timer's. The other branch is not taken.

Not here: a clause of the Kernel's own `tables_wf` (Verus). That predicate
is what the boot check `vectors_ok` establishes, so a clause of it would
be a check added to the boot, which changes the Flight_Build binaries and
every table translation; the fact is proven of the generated tables
instead. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {tables : T}

/-- **The entry of a Kernel-bound vector is the time base's entry.** -/
theorem irq_kernel_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hK : ∀ n, ti.binding tables n = ok arch.cm4.entry.Binding.Kernel →
      ti.timer_vector tables = ok n)
    (her : (er &&& 8#u32) ≠ 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    ∃ hw0 now rc k1 hw1 hw2 s1 s2, ai.now hw0 = ok now ∧ ki.timer_event k now rc = ok k1 ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) :=
  irq_timer_calls her hb (hK _ hb) h

end P18
