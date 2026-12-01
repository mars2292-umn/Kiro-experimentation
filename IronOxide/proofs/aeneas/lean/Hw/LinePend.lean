import Hw.Lines
open Aeneas Aeneas.Std Result

/-! # The interrupt lines' pending bits in the register model (2026-12-01)

`Hw/Lines.lean` reads a line's enable bit and priority byte off the
register file and proves that the drivers `Cm4Hw::apply` calls change them
as the hardware model's step says. This file does the same for a line's
pending bit (`linePend`), which the model of `Sched/PendModel.lean` steps
(`pstep`):

- `set_pending_pend` (`Action::Pend`), `clear_pending_pend`
  (`Action::ClearPending`): for a number that names a line, the line's
  pending bit is set, or cleared, and every other line's is as it was; no
  line's enable bit changes (`set_pending_lines`, `clear_pending_lines`).
- `enable_pend`, `disable_pend`, `set_priority_pend`: the three other
  drivers of the lines leave every pending bit.
- `not_a_line_pend`: for a number that names no line the two drivers
  change nothing.

What the hardware itself does to a pending bit (an exception entry clears
it, a peripheral's event sets it) is no driver's and is not here.
Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

/-- Whether line `x` is pending: its bit of the pending lines. -/
def linePend (s : RegFile) (x : Nat) : Bool :=
  (s.pending ((x - 16) / 32)).bv.getLsbD ((x - 16) % 32)

/-- `Action::Pend` on the lines' pending bits. -/
theorem set_pending_pend {s s' : RegFile} {n : U16}
    (h : drivers.nvic_set_pending model s n = ok s') (hn : IsLine n.val) :
    ∀ x, IsLine x → linePend s' x = (if x = n.val then true else linePend s x) := by
  intro x hx
  unfold IsLine at hn hx
  rcases nvic_set_pending_spec h with ⟨_, hbad⟩ | ⟨mask, h16, hlt, hm, rfl⟩
  · omega
  · unfold linePend
    dsimp only
    by_cases hw : (x - 16) / 32 = (n.val - 16) / 32
    · rw [hw, Function.update_self,
        or_mask_bit hm (Nat.mod_lt _ (by decide)) (Nat.mod_lt _ (by decide))]
      by_cases hb : (x - 16) % 32 = (n.val - 16) % 32
      · have e : x = n.val := by omega
        simp [e]
      · have e : x ≠ n.val := fun e => hb (by rw [e])
        simp [hb, e]
    · have e : x ≠ n.val := fun e => hw (by rw [e])
      rw [Function.update_of_ne hw]
      simp [e]

/-- `Action::ClearPending` on the lines' pending bits. -/
theorem clear_pending_pend {s s' : RegFile} {n : U16}
    (h : drivers.nvic_clear_pending model s n = ok s') (hn : IsLine n.val) :
    ∀ x, IsLine x → linePend s' x = (if x = n.val then false else linePend s x) := by
  intro x hx
  unfold IsLine at hn hx
  rcases nvic_clear_pending_spec h with ⟨_, hbad⟩ | ⟨mask, h16, hlt, hm, rfl⟩
  · omega
  · unfold linePend
    dsimp only
    by_cases hw : (x - 16) / 32 = (n.val - 16) / 32
    · rw [hw, Function.update_self,
        andn_mask_bit hm (Nat.mod_lt _ (by decide)) (Nat.mod_lt _ (by decide))]
      by_cases hb : (x - 16) % 32 = (n.val - 16) % 32
      · have e : x = n.val := by omega
        simp [e]
      · have e : x ≠ n.val := fun e => hb (by rw [e])
        simp [hb, e]
    · have e : x ≠ n.val := fun e => hw (by rw [e])
      rw [Function.update_of_ne hw]
      simp [e]

/-- `Action::Enable` leaves every line's pending bit. -/
theorem enable_pend {s s' : RegFile} {n : U16} (h : drivers.nvic_enable model s n = ok s') :
    ∀ x, linePend s' x = linePend s x := by
  intro x
  rcases nvic_enable_spec h with ⟨rfl, _⟩ | ⟨mask, _, _, _, rfl⟩ <;> rfl

/-- `Action::Disable` leaves every line's pending bit. -/
theorem disable_pend {s s' : RegFile} {n : U16} (h : drivers.nvic_disable model s n = ok s') :
    ∀ x, linePend s' x = linePend s x := by
  intro x
  rcases nvic_disable_spec h with ⟨rfl, _⟩ | ⟨mask, _, _, _, rfl⟩ <;> rfl

/-- `Action::SetPriority` leaves every line's pending bit. -/
theorem set_priority_pend {s s' : RegFile} {n : U16} {p : U8}
    (h : drivers.nvic_set_priority model s n p = ok s') :
    ∀ x, linePend s' x = linePend s x := by
  intro x
  rcases nvic_set_priority_spec h with ⟨rfl, _⟩ | ⟨_, _, rfl⟩ <;> rfl

/-- For a number that names no line the two drivers of the pending bits
change nothing. -/
theorem not_a_line_pend {s s' : RegFile} {n : U16} (hn : ¬ IsLine n.val) :
    (drivers.nvic_set_pending model s n = ok s' → s' = s) ∧
    (drivers.nvic_clear_pending model s n = ok s' → s' = s) := by
  unfold IsLine at hn
  refine ⟨fun h => ?_, fun h => ?_⟩
  · rcases nvic_set_pending_spec h with ⟨e, _⟩ | ⟨_, _, _, _, _⟩
    · exact e
    · omega
  · rcases nvic_clear_pending_spec h with ⟨e, _⟩ | ⟨_, _, _, _, _⟩
    · exact e
    · omega

end Hw
