/-
  The Link_Checker's test for a write of the PC the decoders read no branch
  from (2026-12-04; the audit's item on a PC counterpart of `sp_unread`).
  `graph::pc_write_unread` as compiled returns for every halfword pair and
  decides `PcUnread16` and `PcUnread32`, the instruction classes written
  out below from the encoding diagrams of the Armv7-M manual. Handwritten,
  line by line over `Tools/LinkPcUnread.lean`.

  - `PcUnread16`: `mov pc, Rm` and `add pc, Rm` (0100 0110 1 Rm 111 and
    0100 0100 1 Rm 111: Rd = 15).
  - `PcUnread32`: a word load to the PC (`ldr.w pc, [..]`: 1111 1000 x101
    nnnn with Rt = 15, the immediate, register and literal forms) and a
    load multiple with the PC in its list (`ldmia`/`ldmdb`: 1110 100x
    x0W1 nnnn, bit 15 of the list set).
  - `pc_write_unread16_spec`, `pc_write_unread32_spec`: the compiled
    function decides them.
  - `pc_unread16_not_modelled`: the instruction semantics of
    `Sched/Arm.lean` has no instruction for a halfword of `PcUnread16`
    (its decoder answers `none`): the forms the Link_Checker refuses are
    outside what the simulation of the stubs covers, and none of the
    semantics' own instructions is among them.

  What is not here: that every Armv7-M instruction that writes the PC
  otherwise than by going to the next instruction is a branch the decoders
  read or one of these classes. `Sched/Arm.lean` models the instructions
  the Kernel's stubs use, not the instruction set; the statement needs the
  semantics of every encoding (data processing with Rd = 15 in the 32-bit
  forms is UNPREDICTABLE or not a PC write in Thumb, which is an argument
  from the manual, not a proof here). One observation from the proof: the
  source's second test for a word load (`first & 0xFF70 == 0xF8D0`) can
  never hold, since the mask clears bit 7; the first test covers both
  forms, so nothing is missed.
-/
import Aeneas
import Tools.LinkPcUnread
import Tools.LinkThumbProofs
import Sched.Arm
open Aeneas Aeneas.Std Result

set_option maxHeartbeats 1000000

namespace rsk_link

/-- `mov pc, Rm` or `add pc, Rm`. -/
def PcUnread16 (a : Nat) : Prop :=
  (a / 256 = 70 ∨ a / 256 = 68) ∧ a / 128 % 2 = 1 ∧ a % 8 = 7

/-- A word load to the PC, or a load multiple with the PC in its list. -/
def PcUnread32 (a b : Nat) : Prop :=
  (a / 256 = 248 ∧ a / 16 % 8 = 5 ∧ b / 4096 = 15) ∨
  (((a / 256 = 232 ∧ a / 128 % 2 = 1) ∨ (a / 256 = 233 ∧ a / 128 % 2 = 0)) ∧
    a / 64 % 2 = 0 ∧ a / 16 % 2 = 1 ∧ b / 32768 = 1)

instance (a : Nat) : Decidable (PcUnread16 a) := by unfold PcUnread16; infer_instance
instance (a b : Nat) : Decidable (PcUnread32 a b) := by unfold PcUnread32; infer_instance

theorem and_FF70 (x : Nat) (hx : x < 65536) : x &&& 65392 = x / 256 * 256 + x / 16 % 8 * 16 := by
  mask16 hx
theorem and_FFD0 (x : Nat) (hx : x < 65536) :
    x &&& 65488 = x / 64 * 64 + x / 16 % 2 * 16 := by mask16 hx
theorem and_8000 (x : Nat) (hx : x < 65536) : x &&& 32768 = x / 32768 * 32768 := by mask16 hx

theorem u16_lt (x : U16) : x.val < 65536 := by scalar_tac

theorem u16_eq (x : U16) (n : Nat) (h : n < 65536 := by norm_num) :
    x = UScalar.ofNat n (by scalar_tac) ↔ x.val = n := by
  constructor
  · intro e; rw [e]; rfl
  · intro e; exact (UScalar.eq_equiv _ _).2 e

/-- **The 16-bit forms.** -/
theorem pc_write_unread16_spec (a : U16) :
    graph.pc_write_unread a none ⦃ r => r = decide (PcUnread16 a.val) ⦄ := by
  unfold graph.pc_write_unread
  have la := u16_lt a
  simp only
  step as ⟨ i, hi, _ ⟩
  have vi : i.val = a.val / 128 * 128 + a.val % 8 := by
    rw [hi, UScalar.val_and]; exact and_FF87 _ la
  by_cases c : i = 18055#u16
  · rw [if_pos c]
    have e : i.val = 18055 := congrArg UScalar.val c
    simp only [WP.spec_ok]
    symm
    rw [decide_eq_true_eq]
    unfold PcUnread16
    omega
  · rw [if_neg c]
    have ne : i.val ≠ 18055 := fun e => c ((UScalar.eq_equiv _ _).2 e)
    step as ⟨ i1, hi1, _ ⟩
    have vi1 : i1.val = a.val / 128 * 128 + a.val % 8 := by
      rw [hi1, UScalar.val_and]; exact and_FF87 _ la
    try simp only [WP.spec_ok]
    apply Bool.eq_iff_iff.mpr
    rw [decide_eq_true_eq, decide_eq_true_eq]
    unfold PcUnread16
    constructor
    · intro e
      have : i1.val = 17543 := congrArg UScalar.val e
      omega
    · intro h
      exact (UScalar.eq_equiv _ _).2 (by show i1.val = 17543; omega)

/-- **The instruction semantics has no instruction for these halfwords.** -/
theorem pc_unread16_not_modelled (a : Nat) (h : PcUnread16 a) : Arm.decode16 a = none := by
  unfold PcUnread16 at h
  obtain ⟨h1, h2, h3⟩ := h
  rcases h1 with h1 | h1
  · have lo : 18048 ≤ a := by omega
    have hi : a < 18176 := by omega
    interval_cases a <;> first | (exfalso; omega) | rfl
  · have lo : 17536 ≤ a := by omega
    have hi : a < 17664 := by omega
    interval_cases a <;> first | (exfalso; omega) | rfl

/-- The word-load half of the 32-bit test. -/
theorem pcu_load (a b i : U16) (hi : i.val = (a &&& 65392#u16).val) :
    (
      if i = 63568#u16
      then do
           let i1 ← b >>> 12#i32
           ok (i1 = 15#u16)
      else
        do
        let i1 ← lift (a &&& 65392#u16)
        if i1 = 63696#u16
        then let i2 ← b >>> 12#i32
             ok (i2 = 15#u16)
        else ok false : Result Bool)
      ⦃ r => r = decide (a.val / 256 = 248 ∧ a.val / 16 % 8 = 5 ∧ b.val / 4096 = 15) ⦄ := by
  have la := u16_lt a
  have lb := u16_lt b
  have vi : i.val = a.val / 256 * 256 + a.val / 16 % 8 * 16 := by
    rw [hi, UScalar.val_and]; exact and_FF70 _ la
  by_cases c : i = 63568#u16
  · rw [if_pos c]
    have e : i.val = 63568 := congrArg UScalar.val c
    step as ⟨ s1, hs1, _ ⟩
    have vs : s1.val = b.val / 4096 := by rw [hs1]; exact Nat.shiftRight_eq_div_pow _ _
    apply Bool.eq_iff_iff.mpr
    simp only [decide_eq_true_eq]
    constructor
    · intro h
      have : s1.val = 15 := congrArg UScalar.val h
      omega
    · intro h
      exact (UScalar.eq_equiv _ _).2 (by show s1.val = 15; omega)
  · rw [if_neg c]
    have ne : i.val ≠ 63568 := fun e => c ((UScalar.eq_equiv _ _).2 e)
    step as ⟨ i1, hi1, _ ⟩
    have vi1 : i1.val = a.val / 256 * 256 + a.val / 16 % 8 * 16 := by
      rw [hi1, UScalar.val_and]; exact and_FF70 _ la
    have n2 : ¬ i1 = 63696#u16 := by
      intro h
      have : i1.val = 63696 := congrArg UScalar.val h
      omega
    rw [if_neg n2]
    try simp only [WP.spec_ok]
    symm
    rw [decide_eq_false_iff_not]
    omega

/-- The load-multiple half of the 32-bit test. -/
theorem pcu_multiple (a b i1 : U16) (hi : i1.val = (a &&& 65488#u16).val) :
    (
      if i1 = 59536#u16
      then do
           let i2 ← lift (b &&& 32768#u16)
           ok (i2 != 0#u16)
      else
        do
        let i2 ← lift (a &&& 65488#u16)
        if i2 = 59664#u16
        then let i3 ← lift (b &&& 32768#u16)
             ok (i3 != 0#u16)
        else ok false : Result Bool)
      ⦃ r => r = decide ((((a.val / 256 = 232 ∧ a.val / 128 % 2 = 1) ∨
          (a.val / 256 = 233 ∧ a.val / 128 % 2 = 0)) ∧
        a.val / 64 % 2 = 0 ∧ a.val / 16 % 2 = 1 ∧ b.val / 32768 = 1)) ⦄ := by
  have la := u16_lt a
  have lb := u16_lt b
  have bit : ∀ x : U16, x.val = b.val / 32768 * 32768 →
      ((x != 0#u16) = true ↔ b.val / 32768 = 1) := by
    intro x hx
    rw [bne_iff_ne]
    constructor
    · intro h
      have : x.val ≠ 0 := fun e => h ((UScalar.eq_equiv _ _).2 e)
      omega
    · intro h e
      have : x.val = 0 := congrArg UScalar.val e
      omega
  have vi : i1.val = a.val / 64 * 64 + a.val / 16 % 2 * 16 := by
    rw [hi, UScalar.val_and]; exact and_FFD0 _ la
  by_cases c : i1 = 59536#u16
  · rw [if_pos c]
    have e : i1.val = 59536 := congrArg UScalar.val c
    step as ⟨ m, hm, _ ⟩
    have vm : m.val = b.val / 32768 * 32768 := by
      rw [hm, UScalar.val_and]; exact and_8000 _ lb
    apply Bool.eq_iff_iff.mpr
    rw [bit m vm]
    simp only [decide_eq_true_eq]
    omega
  · rw [if_neg c]
    have ne : i1.val ≠ 59536 := fun e => c ((UScalar.eq_equiv _ _).2 e)
    step as ⟨ i2, hi2, _ ⟩
    have vi2 : i2.val = a.val / 64 * 64 + a.val / 16 % 2 * 16 := by
      rw [hi2, UScalar.val_and]; exact and_FFD0 _ la
    by_cases c2 : i2 = 59664#u16
    · rw [if_pos c2]
      have e2 : i2.val = 59664 := congrArg UScalar.val c2
      step as ⟨ m, hm, _ ⟩
      have vm : m.val = b.val / 32768 * 32768 := by
        rw [hm, UScalar.val_and]; exact and_8000 _ lb
      apply Bool.eq_iff_iff.mpr
      rw [bit m vm]
      simp only [decide_eq_true_eq]
      omega
    · rw [if_neg c2]
      have ne2 : i2.val ≠ 59664 := fun e => c2 ((UScalar.eq_equiv _ _).2 e)
      try simp only [WP.spec_ok]
      symm
      rw [decide_eq_false_iff_not]
      omega

/-- **The 32-bit forms.** -/
theorem pc_write_unread32_spec (a b : U16) :
    graph.pc_write_unread a (some b) ⦃ r => r = decide (PcUnread32 a.val b.val) ⦄ := by
  unfold graph.pc_write_unread
  simp only
  step as ⟨ i, hi, _ ⟩
  step with (pcu_load a b i hi) as ⟨ load, hload ⟩
  step as ⟨ i1, hi1, _ ⟩
  step with (pcu_multiple a b i1 hi1) as ⟨ multiple, hmult ⟩
  unfold PcUnread32
  split
  · rename_i hl
    try simp only [WP.spec_ok]
    rw [hload, decide_eq_true_eq] at hl
    symm
    rw [decide_eq_true_eq]
    exact Or.inl hl
  · rename_i hl
    try simp only [WP.spec_ok]
    rw [hload, decide_eq_true_eq] at hl
    rw [hmult]
    apply Bool.eq_iff_iff.mpr
    rw [decide_eq_true_eq, decide_eq_true_eq]
    constructor
    · intro h; exact Or.inr h
    · intro h
      rcases h with h | h
      · exact absurd h hl
      · exact h

#print axioms pc_write_unread32_spec
#print axioms pc_write_unread16_spec
#print axioms pc_unread16_not_modelled

end rsk_link
