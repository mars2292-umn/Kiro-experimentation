import Sched.ArchHw
import Sched.Script
open Aeneas Aeneas.Std Result

/-! # The interrupt controller's pending and enable bits, as the Kernel writes them (2026-11-29)

`Sched/ArchHw.lean` reads BASEPRI, PRIMASK and the watchdog's feed off the
hardware model the Kernel's actions step (`HV`, `hstep`, `HSpec`), and
`Sched/ArchHwBoot.lean` the lines' priorities and enable bits. Verus's
`entry::HwModel` also has the set of pending exception numbers
(`Action::Pend` inserts, `Action::ClearPending` removes) and the set of
enabled ones; no Lean statement read the first. This file restates the two
sets for the statements of `Sched/PendCores.lean` and
`Sched/NvicPending.lean`:

- `PV`, `pstep`: the pending bit and the enable bit of each exception
  number, stepped by the four actions that write them as `entry::step`
  steps `HwModel.pending` and `HwModel.enabled`.
- `PSpec`: the contract of the `KernelArch` trait for those bits, of the
  same form as `HSpec`: an action steps the model, the trait's four other
  methods that return the hardware leave it. (What the hardware itself
  does to the bits, an exception entry and a peripheral's event, is not an
  action of the Kernel: it is the execution's, `Sched/NvicPending.lean`.)
- `PK D pv hw' hw`: from `hw` to `hw'` no bit of an exception number in
  `D` was cleared: one that was pending is pending, one that was enabled
  is enabled. `PkAct D`: an action that clears none.
- `LastApply`: the Kernel state is the one a call of `apply_core` returned,
  with the safe-state answer that call gave, and no bit of `D` was cleared
  since.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- The pending bit and the enable bit of each exception number
(`entry::HwModel`'s `pending` and `enabled`). -/
structure PV where
  pend : Nat → Bool
  en : Nat → Bool

/-- The model's step for one action (`entry::step`, these two fields). -/
def pstep (h : PV) : arch.cm4.entry.Action → PV
  | .Pend v => { h with pend := Function.update h.pend v.val true }
  | .ClearPending v => { h with pend := Function.update h.pend v.val false }
  | .Enable v => { h with en := Function.update h.en v.val true }
  | .Disable v => { h with en := Function.update h.en v.val false }
  | _ => h

/-- The contract of the `KernelArch` trait for the pending and enable
bits: an action steps the model, and the other methods that return the
hardware leave it. -/
class PSpec (ai : arch.cm4.entry.KernelArch A) (pv : A → PV) : Prop where
  apply : ∀ {hw act hw'}, ai.apply hw act = ok hw' → pv hw' = pstep (pv hw) act
  svc_clear_pending : ∀ {hw hw'}, ai.svc_clear_pending hw = ok hw' → pv hw' = pv hw
  stacking_fault_discard : ∀ {hw hw'}, ai.stacking_fault_discard hw = ok hw' → pv hw' = pv hw
  copy_in : ∀ {hw a b c x hw'}, ai.copy_in hw a b c = ok (x, hw') → pv hw' = pv hw
  copy_out : ∀ {hw a b c x hw'}, ai.copy_out hw a b c = ok (x, hw') → pv hw' = pv hw

/-- An action that clears neither the pending bit nor the enable bit of an
exception number in `D`. -/
def PkAct (D : Nat → Prop) : arch.cm4.entry.Action → Prop
  | .ClearPending v => ¬ D v.val
  | .Disable v => ¬ D v.val
  | _ => True

variable {pv : A → PV} {D : Nat → Prop}

/-- From `hw` to `hw'` no pending bit and no enable bit of an exception
number in `D` was cleared. -/
def PK (D : Nat → Prop) (pv : A → PV) (hw' hw : A) : Prop :=
  ∀ v, D v → ((pv hw).pend v = true → (pv hw').pend v = true) ∧
    ((pv hw).en v = true → (pv hw').en v = true)

theorem PK.refl (D : Nat → Prop) (pv : A → PV) (hw : A) : PK D pv hw hw :=
  fun _ _ => ⟨id, id⟩

theorem PK.trans {a b c : A} (h1 : PK D pv b a) (h2 : PK D pv c b) : PK D pv c a :=
  fun v hv => ⟨fun h => (h2 v hv).1 ((h1 v hv).1 h), fun h => (h2 v hv).2 ((h1 v hv).2 h)⟩

theorem PK.of_eq {hw hw' : A} (h : pv hw' = pv hw) : PK D pv hw' hw := by
  intro v _; rw [h]; exact ⟨id, id⟩

theorem PK.apply [PSpec ai pv] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (hq : PkAct D act) : PK D pv hw' hw := by
  have e := PSpec.apply (pv := pv) h
  intro v hv
  rw [e]
  cases act <;> simp only [pstep, PkAct] at hq ⊢ <;> first
    | exact ⟨id, id⟩
    | (refine ⟨fun hp => ?_, id⟩
       rw [Function.update_apply]
       split <;> first | rfl | exact hp)
    | (refine ⟨id, fun hp => ?_⟩
       rw [Function.update_apply]
       split <;> first | rfl | exact hp)
    | (refine ⟨fun hp => ?_, id⟩
       rw [Function.update_apply]
       split
       · rename_i e; exact absurd (e ▸ hv) hq
       · exact hp)
    | (refine ⟨id, fun hp => ?_⟩
       rw [Function.update_apply]
       split
       · rename_i e; exact absurd (e ▸ hv) hq
       · exact hp)

/-- A `Pend` sets the pending bit of its exception number. -/
theorem pend_apply [PSpec ai pv] {hw hw' : A} {v : U16}
    (h : ai.apply hw (arch.cm4.entry.Action.Pend v) = ok hw') : (pv hw').pend v.val = true := by
  rw [PSpec.apply (pv := pv) h]
  simp [pstep, Function.update]

/-- The Kernel state `k'` is the one a call of `apply_core` returned, with
the safe-state answer `safe`, and no bit of `D` was cleared since. -/
def LastApply (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (D : Nat → Prop) (pv : A → PV) (tables : T)
    (safe : Bool) (k' : K) (hw' : A) : Prop :=
  ∃ (ka : K) (hwa hwb : A) (sa sb : arch.cm4.plan.ArchState),
    arch.cm4.entry.apply_core ki ai ti ka hwa tables sa = ok (safe, k', hwb, sb) ∧
    PK D pv hw' hwb

theorem LastApply.frame {tables : T} {safe : Bool} {k' : K} {hw1 hw' : A}
    (h : LastApply ki ai ti D pv tables safe k' hw1) (hp : PK D pv hw' hw1) :
    LastApply ki ai ti D pv tables safe k' hw' := by
  obtain ⟨ka, hwa, hwb, sa, sb, ha, hk⟩ := h
  exact ⟨ka, hwa, hwb, sa, sb, ha, hk.trans hp⟩

end P18
