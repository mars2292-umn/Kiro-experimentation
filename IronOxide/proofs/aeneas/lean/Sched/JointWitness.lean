import Sched.OwedFree
import Sched.StaleStart
open Aeneas Aeneas.Std Result

/-!
# The joint runs with the last step and with the counts have instances (2026-12-22)

`jr_witness` (`Sched/StaleStart.lean`) shows that the joint run `JR` has an
instance. The two relations built on it since had none written down (audit
of 2026-12-20, a low item): `JRB` (`Sched/BudgetHold.lean`, the run with
each entry's last step) and `JRC` (`Sched/OwedJoin.lean`, the run with the
counts of the entries taken without time). Here, as for `JR`:

- `jrb_witness`: from any first state at which no pending enabled exception
  outranks Thread mode, a `JRB` with a Thread-mode step exists.
- `jrc_witness`: the same of `JRC`, under every `Rule`, with the counts all
  zero.

What it is not. **Neither is a run in which a Job executes**, and no such
instance of `JR`, `JRB` or `JRC` exists in this tree. A run with a Job
needs an entry constructor (`irq`, then `hold`; `wtake`, `wcoreD`), and
each asks, of a concrete machine state, for the interrupt controller's
selection (`Nv.nvicSelects`), the hardware's change at the exception entry
(`TakeHw`), the entry core's and the last step's results, and beside them
the model's own transitions one by one (`SegN`, each `KStep` with its
guard). The executions with a Job that the tree does hold
(`Tab/Qemu/WitnessJob.lean`, `WitnessTiming.lean`) are sequences of entry
calls, whose model runs the general theorems build; none is stated at the
controller's level. The theorems about `JRB` and `JRC` are about every
such run, so they say nothing false if there were none with a Job; that
there is one is what stays unshown. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize} {A T : Type}
variable {ti : arch.cm4.entry.Tables T} {tables : T} {hv : A → HV} {pv : A → PV}
  {vector group : Nat → Nat}

/-- **A joint run with the last step exists**: the first state and a step
of Thread mode with no transition of the model beside it. -/
theorem jrb_witness {bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE)}
    {pr : arch.cm4.entry.PendRead A} {cv : A → Option Nat}
    {P : Params} {q0 : Nat} (σ1 : MS NT NR NP NL NS NE A) (a : arch.cm4.plan.ArchState)
    (ha : ∀ v, ¬ Dfd a v) (hs : σ1.safe = false)
    (hq : ∀ m, PE pv σ1.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ1.hw)) :
    JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ1, none, a⟩ none
      (KNSt.boot σ1.b.kernel) :=
  JRB.thr σ1 a a _ _ (JRB.first a ha) hs hq (SegN.refl _) rfl rfl

/-- **A counted joint run exists**, under every rule: the same two steps,
every count zero. -/
theorem jrc_witness {ρ : Rule} {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    {ai : arch.cm4.entry.KernelArch A}
    {P : Params} {q0 : Nat} (σ1 : MS NT NR NP NL NS NE A) (a : arch.cm4.plan.ArchState)
    (ha : ∀ v, ¬ Dfd a v) (hs : σ1.safe = false)
    (hq : ∀ m, PE pv σ1.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ1.hw)) :
    JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ1, none, a⟩ (KNSt.boot σ1.b.kernel)
      Cts.zero :=
  JRC.thr σ1 a a _ _ Cts.zero Cts.zero (JRC.first a ha) hs hq SegC.refl rfl rfl

end P18
