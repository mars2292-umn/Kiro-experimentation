import Sched.NvicCtl
open Aeneas Aeneas.Std Result

set_option linter.unusedVariables false

/-! # The set of active exceptions as part of the machine's state (2026-12-06)

`Sched/NvicCtl.lean`'s machine (`MStepC`) takes a nested entry against the
execution priority of a controller state bound in the step itself: any
`c` with nothing active, then the stub's exception taken. That exactly
the stub's exception is active at a nested selection was therefore the
step's shape and not a fact about the execution (the audit of 2026-12-05,
finding 107). Here the set is part of the state and the steps move it:

- `MSA`: the machine's state with the set of active exceptions.
- `MStepA`: the steps of `MStepC`, the set stepped as the controller
  steps it (`Ctl.take`: the exception taken is inserted; `Ctl.ret`: the
  one returned from is erased). A nested entry is selected against the
  execution priority of the set the state carries.
- `execa_active`: **in every state an execution reaches from a state with
  nothing active, nothing is active outside the window, and inside it the
  stub's exception is the one active exception.** The nested entry's
  exception is not the stub's because the controller selects no active
  exception (`take_selected_ne`), so its return leaves the stub's alone.
- `execa_execc`: every such execution is one of `MStepC`'s machine, so
  what is proven over `ExecC` (`property18_window_controller`,
  `Sched/ResetChecked.lean`) holds of it.

What this does not change: that the hardware's active set is the one the
state carries (the entry and the return are the transcribed `take` and
`ret`) stays the correspondence assumed of the hardware, with `TakeCtl`
and PRIMASK's value at a nested selection, which stays free. A whole
entry from Thread mode that returns to it (`plain`) leaves the set as it
found it: its take and return are one step. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The machine with the window and the set of active exceptions. -/
structure MSA (NT NR NP NL NS NE : Usize) (A : Type) where
  τ : MSL NT NR NP NL NS NE A
  act : Finset Nat

/-- One step of the machine: `MStepC`'s, with the set of active
exceptions stepped. -/
inductive MStepA (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MSA NT NR NP NL NS NE A → MSA NT NR NP NL NS NE A → Prop
  | plain (σ σ' : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (act : Finset Nat)
      (h : MStep ki ai ti tables hv pv group σ σ') :
      MStepA ki ai ti tables hv pv group ⟨⟨σ, none, a⟩, act⟩ ⟨⟨σ', none, a'⟩, act⟩
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (act : Finset Nat)
      (hs : σ.safe = false) (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hdv : DV ti tables n) (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) :
      MStepA ki ai ti tables hv pv group ⟨⟨σ, none, a⟩, act⟩
        ⟨⟨{ σ with hw := hw1 }, some n, a'⟩, insert n act⟩
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (act : Finset Nat) (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeCtl hv pv (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (primask : Bool)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group
        (Nv.execPrio (act.image group) (hv σ.hw).basepri primask) (vecOf ipsr).val) :
      MStepA ki ai ti tables hv pv group ⟨⟨σ, some n, a⟩, act⟩
        ⟨⟨⟨b', hw', safe⟩, some n, st'⟩, (insert (vecOf ipsr).val act).erase (vecOf ipsr).val⟩
  | wcore (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (act : Finset Nat) (hs : σ.safe = false) (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a')) :
      MStepA ki ai ti tables hv pv group ⟨⟨σ, some n, a⟩, act⟩
        ⟨⟨⟨b', hw', safe⟩, none, a'⟩, act.erase n⟩
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (act : Finset Nat) (hs : σ.safe = false) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStepA ki ai ti tables hv pv group ⟨⟨σ, some n, a⟩, act⟩
        ⟨⟨⟨b', σ.hw, false⟩, some n, a⟩, act⟩

/-- The states an execution of that machine reaches from `σ1` with no
exception active. -/
inductive ExecA (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSA NT NR NP NL NS NE A → Prop
  | first (a : arch.cm4.plan.ArchState) :
      ExecA ki ai ti tables hv pv group σ1 ⟨⟨σ1, none, a⟩, ∅⟩
  | step (x x' : MSA NT NR NP NL NS NE A) (h : ExecA ki ai ti tables hv pv group σ1 x)
      (hs : MStepA ki ai ti tables hv pv group x x') : ExecA ki ai ti tables hv pv group σ1 x'

/-- The controller selects no exception of the set it arbitrates
against (`take_selected_ne`, on the set alone). -/
theorem selected_not_active (group : Nat → Nat) (act : Finset Nat) (pending : Nat → Prop)
    (basepri : Nat) (primask : Bool) (v : Nat)
    (hsel : Nv.nvicSelects pending group (Nv.execPrio (act.image group) basepri primask) v) :
    v ∉ act :=
  take_selected_ne group ⟨fun _ => false, fun _ => false, act⟩ pending basepri primask v hsel

/-- **The active set over an execution**: nothing is active outside the
window; inside it the stub's exception is the one active exception. -/
theorem execa_active {σ1 : MS NT NR NP NL NS NE A} {x : MSA NT NR NP NL NS NE A}
    (h : ExecA ki ai ti tables hv pv group σ1 x) :
    (x.τ.w = none → x.act = ∅) ∧ (∀ n, x.τ.w = some n → x.act = {n}) := by
  induction h with
  | first a => exact ⟨fun _ => rfl, fun n hn => (by cases hn)⟩
  | step x x' _ hs ih =>
    cases hs with
    | plain σ σ' a a' act hm => exact ⟨fun _ => ih.1 rfl, fun n hn => (by cases hn)⟩
    | wtake σ a a' act hsf n hn0 hsel hdv hw1 ht =>
      refine ⟨fun hn => (by cases hn), fun m hm => ?_⟩
      have e : n = m := by simpa using hm
      subst e
      have h0 : act = ∅ := ih.1 rfl
      rw [h0]
      rfl
    | wnest σ n a act hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he primask hsel =>
      refine ⟨fun hn => (by cases hn), fun m hm => ?_⟩
      have e : n = m := by simpa using hm
      subst e
      have hne := selected_not_active group act _ _ _ _ hsel
      show (insert (vecOf ipsr).val act).erase (vecOf ipsr).val = {n}
      rw [Finset.erase_insert hne]
      exact ih.2 n rfl
    | wcore σ n a a' act hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      refine ⟨fun _ => ?_, fun m hm => (by cases hm)⟩
      have ha : act = {n} := ih.2 n rfl
      show act.erase n = ∅
      rw [ha]
      simp
    | wobs σ n a act hsf b' he =>
      refine ⟨fun hn => (by cases hn), fun m hm => ?_⟩
      have e : n = m := by simpa using hm
      subst e
      exact ih.2 n rfl

/-- **Every execution with the active set in the state is one of
`MStepC`'s machine**: the controller state a nested step of `MStepC` asks
for (nothing active, then the stub's exception taken) is the one the
state carries, by `execa_active`. -/
theorem execa_execc {σ1 : MS NT NR NP NL NS NE A} {x : MSA NT NR NP NL NS NE A}
    (h : ExecA ki ai ti tables hv pv group σ1 x) : ExecC ki ai ti tables hv pv group σ1 x.τ := by
  induction h with
  | first a => exact .first a
  | step x x' hx hs ih =>
    have hact := execa_active hx
    cases hs with
    | plain σ σ' a a' act hm => exact .step _ _ ih (.plain σ σ' a a' hm)
    | wtake σ a a' act hsf n hn0 hsel hdv hw1 ht =>
      exact .step _ _ ih (.wtake σ a a' hsf n hn0 hsel hdv hw1 ht)
    | wnest σ n a act hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he primask hsel =>
      have ha : act = {n} := hact.2 n rfl
      let c0 : Ctl := ⟨fun _ => false, fun _ => false, ∅⟩
      have e : (c0.take n).exec group (hv σ.hw).basepri primask
          = Nv.execPrio (act.image group) (hv σ.hw).basepri primask := by
        rw [ha]
        simp [Ctl.exec, Ctl.take, c0]
      rw [← e] at hsel
      exact .step _ _ ih (.wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her
        he c0 rfl primask hsel)
    | wcore σ n a a' act hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      exact .step _ _ ih (.wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her
        he)
    | wobs σ n a act hsf b' he => exact .step _ _ ih (.wobs σ n a hsf b' he)

end P18
