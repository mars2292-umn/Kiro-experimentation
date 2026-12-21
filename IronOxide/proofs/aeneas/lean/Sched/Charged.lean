import Sched.Link
open Aeneas Aeneas.Std Result

/-!
# The run's bound on a Kernel entry is that of the whole entry (2026-12-20)

The audit of 2026-12-20 (H4). `runParams` takes the run's bounds on the
Kernel's sections from the parameters the Analyzer analysed with: a
dispatch at most `p.dispatch`, a timer entry at most `p.timer`, and so on.
Until this date those were the Kernel_Timing_Parameters as the records give
them, each the largest execution of the entry's Rust half between its two
charge points. A real entry is longer: the exception's stacking and
unstacking and the assembly stub on either side (Δ_entry) and, in a set
with an FPU-using Task, the stacking of the floating-point context
(Δ_fp_save + Δ_fp_restore). Where the entry interrupts a Job of the
analysed Priority or above, that time is on the Job's account; where it
interrupts a lower Job or the idle activity while the analysed Job waits,
nothing in the run spent it, and the premise "the section costs at most
`Kd`" could not hold of the entry as it is on the machine.

Since this date the Analyzer makes the analysis with the parameters
`front_v::charged` returns (Verus: `charged_ok`): every parameter that
bounds one entry is the record's plus that overhead. The theorems of
`Sched/Link.lean` and after are about whatever parameters the analysis was
given, so none changes. This file states what the run's bounds then are.

- `Charged raw fpu p`: `p` is `raw` with the overhead on every entry
  parameter, as `charged_ok` of `crates/rsk-analyzer/src/front_v.rs` says
  it (copied by hand; nothing ties the two texts).
- `charged_Kd` … `charged_hk`: with it, the run's bound on each kind of
  section is the record's value plus the overhead.

A closed instance: `Tab/Qemu/WitnessAnalysis.lean` (`charged_Q`).

Not covered: that the overhead of a real entry is at most Δ_entry and the
floating-point pair (the rig measures them); that `prepare` hands the
analysis the charged parameters (Verus, `front_v::run`). No `sorry`.
-/

namespace P18
open rsk_analyzer.terms (TaskIn Site Window)

/-- What a Kernel entry takes outside its Rust half. -/
def entryOverhead (raw : rsk_analyzer.terms.Params) (fpu : Bool) : Nat :=
  raw.entry.val + (if fpu then raw.fp_save.val + raw.fp_restore.val else 0)

/-- `p` is `raw` with the whole entry charged (`front_v::charged_ok`). -/
structure Charged (raw : rsk_analyzer.terms.Params) (fpu : Bool)
    (p : rsk_analyzer.terms.Params) : Prop where
  dispatch : p.dispatch.val = raw.dispatch.val + entryOverhead raw fpu
  complete : p.complete.val = raw.complete.val + entryOverhead raw fpu
  timer : p.timer.val = raw.timer.val + entryOverhead raw fpu
  lock_in : p.lock_in.val = raw.lock_in.val + entryOverhead raw fpu
  lock_out : p.lock_out.val = raw.lock_out.val + entryOverhead raw fpu
  detect : p.detect.val = raw.detect.val + entryOverhead raw fpu
  irq : p.irq.val = raw.irq.val + entryOverhead raw fpu
  send : p.send.val = raw.send.val + entryOverhead raw fpu
  recv : p.recv.val = raw.recv.val + entryOverhead raw fpu
  restart : p.restart.val = raw.restart.val + entryOverhead raw fpu
  stop : p.stop.val = raw.stop.val + entryOverhead raw fpu
  l_kernel : p.l_kernel.val = raw.l_kernel.val + entryOverhead raw fpu
  release : p.release = raw.release
  wake : p.wake = raw.wake
  fp_save : p.fp_save = raw.fp_save
  fp_restore : p.fp_restore = raw.fp_restore
  enforce : p.enforce = raw.enforce
  hm : p.hm = raw.hm
  stamp : p.stamp = raw.stamp
  entry : p.entry = raw.entry
  j_rel : p.j_rel = raw.j_rel
  hk_period : p.hk_period = raw.hk_period

variable {n : Nat} {tasks : List TaskIn} {sites : List Site}
  {raw p : rsk_analyzer.terms.Params} {fpu : Bool} {windows : List Window} {L : Nat → Nat → Nat}

/-- A dispatch in the run: at most Δ_dispatch and the entry's overhead. -/
theorem charged_Kd (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kd = raw.dispatch.val + entryOverhead raw fpu :=
  h.dispatch

/-- A Job end. -/
theorem charged_Kc (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kc = raw.complete.val + entryOverhead raw fpu :=
  h.complete

/-- A lock. -/
theorem charged_Kin (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kin = raw.lock_in.val + entryOverhead raw fpu :=
  h.lock_in

/-- An unlock. -/
theorem charged_Kout (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kout = raw.lock_out.val + entryOverhead raw fpu :=
  h.lock_out

/-- The timer entry of a Budget event. -/
theorem charged_Kt (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kt = raw.timer.val + entryOverhead raw fpu :=
  h.timer

/-- The entry that ends an overrunning Job: one entry, charged once. -/
theorem charged_Kov (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).Kov
      = raw.detect.val + raw.enforce.val + entryOverhead raw fpu := by
  show p.detect.val + p.enforce.val = _
  rw [h.detect, h.enforce]; omega

/-- The housekeeping event's entry. -/
theorem charged_hk (h : Charged raw fpu p) :
    (runParams n tasks sites p windows L).EC (n + (n + (n + n)))
      = raw.timer.val + entryOverhead raw fpu := by
  rw [rp_EC_hk, h.timer]

/-- The entry of a Task's event: a timer entry or an intake with the
overhead, nothing for an event the Task has not. -/
theorem charged_evCost (h : Charged raw fpu p) (t : TaskIn) (e : Nat) :
    evCost t p e = 0 ∨ evCost t p e = raw.timer.val + entryOverhead raw fpu
      ∨ evCost t p e = raw.irq.val + entryOverhead raw fpu := by
  unfold evCost
  rw [h.timer, h.irq]
  split_ifs <;> simp

end P18
