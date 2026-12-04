import Sched.ArchIrq
import Sched.ArchUnwindAll
import Sched.ArchSvcKeep
import Sched.ArchHwSvcCheck
open Aeneas Aeneas.Std Result

/-! # The entry invariant over a run of core calls (2026-11-29)

Each entry core of Kernel_Arch keeps the invariant of `Sched/ArchInv.lean`
on its own call (the `_keeps` theorems: `Sched/ArchKeep.lean`,
`ArchSvcKeep.lean`, `ArchIrq.lean`, `ArchUnwindAll.lean`,
`ArchHwSvcCheck.lean`), each from the hypothesis that the invariant holds
when the core is called. The runs of `Sched/KRun.lean` and
`Sched/EntryRun.lean` chain the Kernel's state from one entry to the next
and not Kernel_Arch's: that a core finds the invariant was a hypothesis of
every call. Here the calls are chained: a run is the start followed by
core calls, each on the state the call before left and for the unwind it
planned, and every state of a run has the invariant, for the unwind owed.
In Verus the same is `stub_model::theorem_arch_run`, which has the MPU
view too; the view is not in this file.

As there, what a run is made of is the trust base of the composition:
the cores run one at a time, nothing between two of them writes the
Kernel's memory, and the stubs call the unwind's core with the exception
number a core's plan names and an entry core only when none is owed. -/

namespace P18
open rsk_kernel

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {kv : K → Arch.KV} {okK : K → Prop}

/-- One call of an entry core, or of the unwind's core, that returned:
from a Kernel state, Kernel_Arch's state and the unwind owed (0 for an
entry core, the exception number handed to `rsk_unwind` for the unwind's)
to the states it left and the unwind its plan names. -/
inductive CoreCall (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) :
    K → arch.cm4.plan.ArchState → Nat → K → arch.cm4.plan.ArchState → Nat → Prop
  | timer {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
      (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok ((hop, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | fault {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
      {kind : U8} {in_kernel : Bool}
      (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok ((hop, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | stack_violation {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32}
      {safe : Bool} {ofj : U8}
      (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok ((hop, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | intake {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
      {n : U16} {task partition : U8} {psp exc_return : U32}
      (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return
        = ok ((hop, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | unbound {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
      {n : U16}
      (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok ((hop, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | svc_check {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {psp exc_return : U32}
      {r : Option (U32 × Bool)}
      (h : arch.cm4.entry.svc_check_core ki ai ti k hw tables s psp exc_return = ok (r, k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' (match r with | none => 0 | some x => x.1.val)
  | svc {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
      {frame frame' : Array U32 8#usize} {number : U8}
      (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
        = ok ((hop, safe), k', hw', s', frame')) :
      CoreCall ki ai ti k s 0 k' s' hop.val
  | irq {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
      {ipsr psp control exc_return : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
      (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control exc_return
        = ok ((plan, safe), k', hw', s')) :
      CoreCall ki ai ti k s 0 k' s' plan.hop.val
  | unwind {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {n p c e nx : U32}
      {hop : Nat} {safe : Bool} (hhop : hop ≠ 0)
      (hn : (UScalar.cast .U16 (n &&& 511#u32)).val = hop)
      (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n
        = ok ((((p, c, e, nx), safe), k', hw', s'))) :
      CoreCall ki ai ti k s hop k' s' nx.val

/-- **Every core keeps the invariant on its call**: called with it, for
the unwind owed, it leaves it, for the unwind planned. -/
theorem CoreCall.keeps [KSpecD ki kv okK] {k k' : K} {s s' : arch.cm4.plan.ArchState} {h0 h1 : Nat}
    (c : CoreCall ki ai ti k s h0 k' s' h1) (hok : okK k) (hai : AI kv k s h0) :
    okK k' ∧ AI kv k' s' h1 := by
  cases c with
  | timer h => exact timer_core_keeps hok hai h
  | fault h => exact fault_core_keeps hok hai h
  | stack_violation h => exact stack_violation_core_keeps hok hai h
  | intake h => exact intake_core_keeps hok hai h
  | unbound h => exact unbound_core_keeps hok hai h
  | svc_check h => exact svc_check_core_keeps hok hai h
  | svc h => exact svc_core_keeps hok hai h
  | irq h => exact irq_entry_core_keeps hok hai h
  | unwind hhop hn h => exact epilogue_core_keeps_all hok hai hhop hn h

/-- A run of core calls from the reset: a boot that passed its checks,
the start on the Kernel's and Kernel_Arch's states the boot left, then
calls, each on the state the one before left and for the unwind it
planned. -/
inductive ARun (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (kv : K → Arch.KV) (okK : K → Prop) :
    K → arch.cm4.plan.ArchState → Nat → Prop
  | start {k0 k k' : K} {hw0 hw hw1 hw' : A} {tables : T} {s0 s s' : arch.cm4.plan.ArchState}
      {safe : Bool}
      (hb : arch.cm4.entry.boot_core ki ai ti k0 hw0 tables s0 = ok (true, k, hw, s))
      (h : arch.cm4.entry.start_core ki ai ti k hw1 tables s = ok (safe, k', hw', s')) :
      ARun ki ai ti kv okK k' s' 0
  | call {k k' : K} {s s' : arch.cm4.plan.ArchState} {h0 h1 : Nat}
      (r : ARun ki ai ti kv okK k s h0) (c : CoreCall ki ai ti k s h0 k' s' h1) :
      ARun ki ai ti kv okK k' s' h1

/-- **The entry invariant across calls.** Every state of a run has the
Kernel's invariant and the entry invariant, for the unwind owed: each
core of a run is called with the precondition its `_keeps` theorem asks
for, which is therefore no assumption of the call, and the first of them
is the boot's own result (`boot_core_establishes`). -/
theorem arun_ai [KSpecD ki kv okK] [KBoot ki kv okK] {k : K} {s : arch.cm4.plan.ArchState} {hop : Nat}
    (r : ARun ki ai ti kv okK k s hop) : okK k ∧ AI kv k s hop := by
  induction r with
  | start hb h =>
    obtain ⟨hok, hai⟩ := boot_core_establishes (kv := kv) (okK := okK) hb
    exact start_core_keeps hok hai h
  | call _ c ih => exact c.keeps ih.1 ih.2

/-- So of the call after: whatever core is called next in a run finds
both. -/
theorem arun_next [KSpecD ki kv okK] [KBoot ki kv okK] {k k' : K} {s s' : arch.cm4.plan.ArchState} {h0 h1 : Nat}
    (r : ARun ki ai ti kv okK k s h0) (c : CoreCall ki ai ti k s h0 k' s' h1) :
    (okK k ∧ AI kv k s h0) ∧ (okK k' ∧ AI kv k' s' h1) :=
  ⟨arun_ai r, arun_ai (ARun.call r c)⟩

end P18
