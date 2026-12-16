import Hw.LinePend
open Aeneas Aeneas.Std Result

/-! # The read of a line's pending bit on the register model (2026-12-16)

`drivers::nvic_is_pending` is what the last step of a Kernel entry reads
the controller with (`entry::PendRead`, `hold_core`). The register model of
`Hw/Model.lean` answers every read with the last value written to the
address, which is not what the NVIC answers for its set and clear
registers; no driver read one until this one. `modelR` is that model with
the one read rule added (HW-05): **a word of ISPR reads as the pending
lines**. The driver reads nothing else, and writes nothing.

- `is_pending_spec`: the driver answers the line's pending bit (`linePend`),
  `false` for a number that names no line, and leaves the register file.

Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

/-- The register model with the read of the pending lines. -/
def modelR : drivers.Regs RegFile where
  read := fun s a => match word a.val ISPR with
    | some w => ok (s.pending w, s)
    | none => ok (s.mem a.val, s)
  write := model.write
  write_u8 := model.write_u8

/-- `a & (1 << k)` is nonzero exactly when bit `k` of `a` is set. -/
theorem and_bit {a m : U32} {k : Nat} (hk : k < 32) (hm : m.bv = 1#32 <<< k) :
    ((a &&& m) != 0#u32) = a.bv.getLsbD k := by
  have hand : (a &&& m).bv = a.bv &&& (1#32 <<< k) := by simp [hm]
  have hz : (a &&& m) = 0#u32 ↔ (a &&& m).bv = 0#32 :=
    ⟨fun e => by rw [e]; rfl, fun e => UScalar.eq_of_val_eq (by
      change (a &&& m).bv.toNat = _; rw [e]; rfl)⟩
  have hb : (a &&& m).bv = 0#32 ↔ a.bv.getLsbD k = false := by
    rw [hand]
    constructor
    · intro e
      have := congrArg (fun v => v.getLsbD k) e
      simpa [BitVec.getLsbD_and, bit_one_shl k k hk hk] using this
    · intro e
      apply BitVec.eq_of_getLsbD_eq
      intro j hj
      rw [BitVec.getLsbD_and, bit_one_shl k j hk hj]
      by_cases ej : j = k
      · subst ej; simp [e]
      · simp [ej]
  cases h : a.bv.getLsbD k
  · simpa using hz.mpr (hb.mpr h)
  · have hne : (a &&& m) ≠ 0#u32 := fun e => by
      rw [hb.mp (hz.mp e)] at h; exact absurd h (by decide)
    simpa using hne

theorem is_pending_spec {s s' : RegFile} {n : U16} {b : Bool}
    (h : drivers.nvic_is_pending modelR s n = ok (b, s')) :
    s' = s ∧ (IsLine n.val → b = linePend s n.val) ∧ (¬ IsLine n.val → b = false) := by
  unfold drivers.nvic_is_pending at h
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, h⟩ := h
  rcases irq_of_spec ho with ⟨rfl, hn⟩ | ⟨irq, rfl, h16, hv, hlt⟩
  · cases ok_inj h
    exact ⟨rfl, fun hl => by unfold IsLine at hl; omega, fun _ => rfl⟩
  · simp only [bind_eq_ok] at h
    obtain ⟨i, hi, i1, hi1, i2, hi2, ⟨i3, r1⟩, hr, h⟩ := h
    obtain ⟨i4, hi4, h⟩ := (bind_eq_ok _ _ _).mp h
    obtain ⟨i5, hi5, h⟩ := (bind_eq_ok _ _ _).mp h
    obtain ⟨i6, hi6, h⟩ := (bind_eq_ok _ _ _).mp h
    obtain ⟨ea, hw16, em⟩ := line_write rfl hlt hi hi1 hi2 hi4 hi5
    rw [a_ispr] at ea
    have hword : word i2.val ISPR = some (irq.val / 32) := by rw [ea]; exact word_hit ISPR _ hw16
    simp only [modelR, hword] at hr
    cases ok_inj hr
    cases ok_inj hi6
    cases ok_inj h
    refine ⟨rfl, fun _ => ?_, fun hl => absurd ⟨h16, by omega⟩ hl⟩
    rw [and_bit (Nat.mod_lt _ (by decide)) em]
    unfold linePend
    rw [← hv]

end Hw
