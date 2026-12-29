import Sched.ArchSvcKeep
import Hw.Model
open Aeneas Aeneas.Std Result

/-! # A pin selection connects only a pin the Partition declares (2026-12-29)

The audit of 2026-12-22 (H7; R15.8, R17.8). The Kernel's register-write
service (`dma_write_core`, the supervisor call a Partition makes to write a
register of one of its EasyDMA-capable peripherals, whose window its view
maps read-only) wrote any value to a pin-selection register. The owner of
an SPIM could therefore connect its clock or its data output to any pin of
the Target, a pin another Partition drives included. Since this date every
channel record carries the pins its Partition declares (`DmaCfg::pins`, two
words: bit `v % 32` of word `v / 32` for the pin-selection value `v`), and
the service asks `dma_pin_ok` before it writes.

This file states the rule of the compiled functions:

- `dma_pin_ok_iff`: **`dma_pin_ok` answers `true` exactly when the offset
  is none of the pin-selection registers (0x508 to 0x514) or the value is
  `PinDeclared`: bit 31 set (the signal disconnected), or below 64 with its
  bit set in the record's words.** Both directions: the rule refuses
  nothing else.
- `dma_write_core_pin`: **a register write the service accepts over a
  pin-selection register has a `PinDeclared` value for the pins of the
  channel record the tables return.**
- `dma_write_core_refused`: a refused write returns the hardware it was
  given (no register is written).
- `dma_write_core_undeclared`: the two together, in the direction the
  requirement is written: a pin-selection write whose value is not
  `PinDeclared` for the channel's record is refused and the hardware is as
  it was.

Taken as given: nothing. Not here: that the record's words are the pins
the declaration lists (the Generator: `emit.rs`, compared by its read-back
with a second derivation; the `DMA` literals of `Tab/<Configuration>/
Tables.lean` are those words); that offsets 0x508 to 0x514 are the
pin-selection registers of the peripheral (the product specification, for
the SPIM class, the only class the Kernel mediates); and the pins a
Partition reaches through a window of its own (the GPIO block, the
GPIOTE), which the Kernel does not mediate. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel
open Hw (u32_div32_ok u32_rem32_ok u32_shl_ok)

/-- What the Kernel accepts in a pin-selection register of a channel whose
record holds `pins`: a value that disconnects the signal, or the number of
a pin whose bit is set in the record. -/
def PinDeclared (pins : Array U32 2#usize) (value : U32) : Prop :=
  2147483648 ≤ value.val ∨
    (value.val < 64 ∧ ∃ w : U32, pins.val[value.val / 32]? = some w ∧
      w.bv.getLsbD (value.val % 32) = true)

/-- The mask of one bit meets a word exactly in that bit. -/
theorem and_one_shl_eq_zero (w : BitVec 32) (b : Nat) (hb : b < 32) :
    w &&& (1#32 <<< b) = 0#32 ↔ w.getLsbD b = false := by
  constructor
  · intro h
    have h1 := congrArg (fun x => x.getLsbD b) h
    simpa [hb] using h1
  · intro h
    apply BitVec.eq_of_getLsbD_eq
    intro i hi
    by_cases hib : i = b
    · subst hib
      simp [h]
    · by_cases hlt : i < b
      · simp [hlt]
      · have hne : i - b ≠ 0 := by omega
        simp [hne]

/-- **The pin rule, exactly.** -/
theorem dma_pin_ok_iff {pins : Array U32 2#usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_pin_ok pins offset value = ok b) :
    b = true ↔ (1288 ≤ offset.val → offset.val ≤ 1300 → PinDeclared pins value) := by
  unfold arch.cm4.entry.dma_pin_ok at h
  simp only [arch.cm4.entry.DMA_PSEL_FIRST, arch.cm4.entry.DMA_PSEL_LAST,
    arch.cm4.entry.DMA_PSEL_DISCONNECT] at h
  rcases ite_cases h with ⟨c, h⟩ | ⟨c, h⟩
  · cases ok_inj h
    exact ⟨fun _ hlo _ => absurd hlo (by scalar_tac), fun _ => rfl⟩
  rcases ite_cases h with ⟨c1, h⟩ | ⟨c1, h⟩
  · cases ok_inj h
    exact ⟨fun _ _ hhi => absurd hhi (by scalar_tac), fun _ => rfl⟩
  rcases ite_cases h with ⟨c2, h⟩ | ⟨c2, h⟩
  · cases ok_inj h
    exact ⟨fun _ _ _ => Or.inl (by scalar_tac), fun _ => rfl⟩
  rcases ite_cases h with ⟨c3, h⟩ | ⟨c3, h⟩
  · cases ok_inj h
    refine ⟨fun hf => (by cases hf), fun hp => ?_⟩
    rcases hp (by scalar_tac) (by scalar_tac) with hd | ⟨hd, _⟩
    · exact absurd hd (by scalar_tac)
    · exact absurd hd (by scalar_tac)
  · simp only [bind_eq_ok, lift, bind_ok] at h
    obtain ⟨i, hi, bit, hbit, i1, hi1, i2, hi2, h⟩ := h
    have e1 := u32_div32_ok hi
    have e2 := u32_rem32_ok hbit
    obtain ⟨hb32, e3⟩ := u32_shl_ok hi2
    have hv : value.val < 64 := by scalar_tac
    have ec : (UScalar.cast .Usize i : Usize).val = value.val / 32 := by
      rw [← e1]; scalar_tac
    have hidx : pins.val[value.val / 32]? = some i1 := by
      have hlen : (UScalar.cast .Usize i : Usize).val < pins.length := by
        rw [ec]; scalar_tac
      have hs := Array.index_usize_spec pins (UScalar.cast .Usize i) hlen
      rw [hi1] at hs
      simp only [WP.spec_ok] at hs
      rw [← ec, hs]
      simp at hlen
      simp [hlen]
    have hbit1 : i2.bv = 1#32 <<< (value.val % 32) := by rw [← e2]; exact e3
    have hz := and_one_shl_eq_zero i1.bv (value.val % 32) (by omega)
    have hand : (i1 &&& i2 = 0#u32) ↔ i1.bv.getLsbD (value.val % 32) = false := by
      refine Iff.trans (UScalar.eq_equiv_bv_eq _ _) ?_
      refine Iff.trans ?_ hz
      rw [← hbit1]
      exact Iff.rfl
    have hb := ok_inj h
    constructor
    · intro ht
      refine fun _ _ => Or.inr ⟨hv, i1, hidx, ?_⟩
      by_contra hn
      have hf : i1.bv.getLsbD (value.val % 32) = false := by simpa using hn
      have h0 := hand.mpr hf
      rw [← hb, h0] at ht
      simp at ht
    · intro hp
      rcases hp (by scalar_tac) (by scalar_tac) with hd | ⟨_, w, hw, hwb⟩
      · exact absurd hd (by scalar_tac)
      · rw [hidx] at hw
        cases hw
        rw [← hb]
        simp only [bne_iff_ne, ne_eq]
        intro h0
        rw [hand.mp h0] at hwb
        cases hwb

set_option maxHeartbeats 4000000 in
/-- **An accepted write to a pin-selection register connects a declared
pin or disconnects the signal.** -/
theorem dma_write_core_pin {K A T : Type} {ki : arch.bound.KernelOps K}
    {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
    {k k' : K} {hw hw' : A} {tables : T} {i : Usize} {offset value : U32}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (true, k', hw'))
    (hlo : 1288 ≤ offset.val) (hhi : offset.val ≤ 1300) :
    ∃ d, ti.dma tables i = ok d ∧ PinDeclared d.pins value := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  all_goals
    refine ⟨_, by assumption, ?_⟩
    exact (dma_pin_ok_iff (by assumption)).mp rfl hlo hhi

set_option maxHeartbeats 4000000 in
/-- A refused register write writes no register. -/
theorem dma_write_core_refused {K A T : Type} {ki : arch.bound.KernelOps K}
    {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
    {k k' : K} {hw hw' : A} {tables : T} {i : Usize} {offset value : U32}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (false, k', hw')) :
    hw' = hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  all_goals first
    | rfl
    | contradiction

/-- **A pin selection that connects a pin the Partition does not declare is
refused before any register is written** (R17.8). -/
theorem dma_write_core_undeclared {K A T : Type} {ki : arch.bound.KernelOps K}
    {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
    {k k' : K} {hw hw' : A} {tables : T} {i : Usize} {offset value : U32} {b : Bool}
    {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw'))
    (hd : ti.dma tables i = ok d) (hlo : 1288 ≤ offset.val) (hhi : offset.val ≤ 1300)
    (hn : ¬ PinDeclared d.pins value) : b = false ∧ hw' = hw := by
  cases b with
  | false => exact ⟨rfl, dma_write_core_refused h⟩
  | true =>
    obtain ⟨d', hd', hp⟩ := dma_write_core_pin h hlo hhi
    rw [hd] at hd'
    cases ok_inj hd'
    exact absurd hp hn

end P18
