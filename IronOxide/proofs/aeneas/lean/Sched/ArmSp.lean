import Sched.Arm

/-! # Armv7-M: a value written to SP (2026-11-30)

What `Arm.spWr` (`Sched/Arm.lean`) does: bits 1 and 0 of SP ignore writes
(Armv7-M ARM B1.4.1). A change by a multiple of 4 is the change, from any
SP; from an SP that is a multiple of 4, which is every SP the processor
holds, the value written loses its bits 1 and 0. The rule was added to
the instructions that compute SP from an immediate after the comparison
of the semantics with QEMU (`proofs/aeneas/diff`) found them leaving SP
not a multiple of 4. -/

namespace Arm

theorem spWr_same (old v : W) (h : v.toNat % 4 = old.toNat % 4) : spWr old v = v := by
  unfold spWr
  apply BitVec.eq_of_toNat_eq
  rw [BitVec.toNat_ofNat]
  have := v.isLt
  omega

/-- A decrement by a multiple of 4 is written as it is. -/
theorem spWr_sub (old imm : W) (h : imm.toNat % 4 = 0) : spWr old (old - imm) = old - imm := by
  apply spWr_same
  rw [BitVec.toNat_sub]
  have := imm.isLt
  omega

/-- An increment by a multiple of 4 is written as it is. -/
theorem spWr_add (old imm : W) (h : imm.toNat % 4 = 0) : spWr old (old + imm) = old + imm := by
  apply spWr_same
  rw [BitVec.toNat_add]
  omega

/-- From an SP that is a multiple of 4, the value written with its bits 1
and 0 cleared. -/
theorem spWr_toNat (old v : W) (h : old.toNat % 4 = 0) : (spWr old v).toNat = v.toNat / 4 * 4 := by
  unfold spWr
  rw [BitVec.toNat_ofNat]
  have := v.isLt
  omega

/-- SP stays a multiple of 4 under a write. -/
theorem spWr_aligned (old v : W) (h : old.toNat % 4 = 0) : (spWr old v).toNat % 4 = 0 := by
  rw [spWr_toNat old v h]; omega

/-- A literal that is a multiple of 4, as a word. -/
theorem ofNat_mod4 (n : Nat) (h : n % 4 = 0) : (BitVec.ofNat 32 n).toNat % 4 = 0 := by
  rw [BitVec.toNat_ofNat]; omega

/-- **`sub sp, sp, #imm` with an immediate that is not a multiple of 4
lowers SP by the immediate rounded up**: from an SP that is a multiple of
4, by more than the immediate and by less than 4 more. (The Link_Checker
refuses such an instruction: the immediate is not its change.) -/
theorem eff_subsp_rounds (imm len : W) (s t : St) (h : eff (.subsp imm) len s = some t)
    (hs : s.sp.toNat % 4 = 0) (hi : imm.toNat % 4 ≠ 0) (hle : imm.toNat ≤ s.sp.toNat) :
    t.sp.toNat % 4 = 0 ∧ t.sp.toNat < s.sp.toNat - imm.toNat ∧
      s.sp.toNat - imm.toNat < t.sp.toNat + 4 := by
  simp only [eff, Option.some.injEq] at h
  subst h
  show (spWr s.sp (s.sp - imm)).toNat % 4 = 0 ∧ (spWr s.sp (s.sp - imm)).toNat < _ ∧
    _ < (spWr s.sp (s.sp - imm)).toNat + 4
  rw [spWr_toNat _ _ hs, BitVec.toNat_sub]
  have := s.sp.isLt
  have := imm.isLt
  omega

/-- Bit 2 ORed into a multiple of 4: the next address 4 modulo 8 at or
above it. -/
theorem or4_toNat (x : W) (h : x.toNat % 4 = 0) : (x ||| 4#32).toNat = x.toNat / 8 * 8 + 4 := by
  rw [BitVec.toNat_or]
  show x.toNat ||| 4 = _
  have e0 : ∀ k : Nat, 8 * k ||| 4 = 8 * k + 4 := fun k =>
    (Nat.two_pow_add_eq_or_of_lt (i := 3) (b := 4) (by norm_num) k).symm
  rcases (by omega : x.toNat = 8 * (x.toNat / 8) ∨ x.toNat = 8 * (x.toNat / 8) + 4) with e | e
  · rw [e, e0]; omega
  · rw [e, ← e0, Nat.or_assoc, Nat.or_self, e0]; omega

end Arm
