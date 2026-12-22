import Tools.LinkItRun
open Aeneas Aeneas.Std Result

namespace rsk_link

open LinkThumb FlowP

theorem index_val {code : Slice U8} {i : Usize} {x : U8}
    (h : Slice.index_usize code i = ok x) :
    i.val < code.val.length ∧ x = code.val[i.val]! := by
  unfold Slice.index_usize at h
  split at h
  · simp at h
  · rename_i y hy
    simp only [Slice.getElem?_Usize_eq] at hy
    have := List.getElem?_eq_some_iff.mp hy
    obtain ⟨hl, he⟩ := this
    have hx : y = x := by simpa using h
    subst hx
    refine ⟨hl, ?_⟩
    rw [getElem!_pos code.val i.val hl]
    exact he.symm

theorem shl8 (b : U8) :
    (UScalar.cast .U32 b <<< 8#u32) ⦃ r => r.val = 256 * b.val ⦄ := by
  step*

theorem hw_val {code : Slice U8} {off : Usize} {h : U32} (hh : flow_v.hw code off = ok h) :
    off.val + 1 < code.val.length ∧
    h.val = (code.val[off.val]!).val + 256 * (code.val[off.val + 1]!).val := by
  unfold flow_v.hw at hh
  simp only [bind_eq_ok, lift, bind_ok] at hh
  obtain ⟨i, hi, i2, hi2, i3, hi3, i5, hi5, hh⟩ := hh
  have e2 := uadd hi2
  obtain ⟨l1, v1⟩ := index_val hi
  obtain ⟨l3, v3⟩ := index_val hi3
  have e5 := of_spec (shl8 i3) hi5
  have hv := ok_inj hh
  subst hv
  have o1 : (1#usize).val = 1 := rfl
  rw [e2, o1] at l3 v3
  refine ⟨l3, ?_⟩
  rw [← v1, ← v3]
  have b1 : i.val < 2 ^ 8 := by scalar_tac
  have c1 : (UScalar.cast .U32 i).val = i.val := U8.cast_U32_val_eq _
  have key := Nat.shiftLeft_add_eq_or_of_lt b1 i3.val
  rw [Nat.shiftLeft_eq] at key
  simp only [UScalar.val_or, c1, e5]
  rw [Nat.lor_comm, show 256 * i3.val = i3.val * 2 ^ 8 by omega, ← key]
  omega

theorem and_16 (x : Nat) (hx : x < 65536) : x &&& 16 = x / 16 % 2 * 16 := by mask16 hx

theorem decode32_tb_eq (a b : Nat) (ha : a = 59615) :
    Arm.decode32 a b = none ∨
    Arm.decode32 a b = some (.tb (b % 16) (decide (b / 16 % 2 = 1))) := by
  unfold Arm.decode32
  ifs
  repeat' split
  all_goals first
    | exact Or.inl rfl
    | exact Or.inr rfl
    | (exfalso; omega)

/-- The memory holds the body's bytes at the body's addresses. -/
def MemCode (code : Slice U8) (base : U32) (mem : Arm.W → BitVec 8) : Prop :=
  ∀ off, off < code.val.length →
    mem (BitVec.ofNat 32 (base.val + off)) = BitVec.ofNat 8 (code.val[off]!).val

/-- **A table branch lands on an instruction of the list** (2026-12-22;
audit of 2026-12-20, M5, limit 3). The instruction at `i` is `tbb` or
`tbh` on the PC, executed by the semantics with its condition passed.
Two things are supposed, and they replace the landing that `MRun.table`
supposed whole: the memory holds the body's bytes (`MemCode`), and the
index register selects an entry of the table: the entry's address is
below the table's end (`hidx`) and the entry is not the byte that fills a
`tbb` table to a halfword (`hpad`). The PC the step leaves is then the
address of an instruction `j` of the list, the target of that entry, with
everything `MRun.table` asks of it. -/
theorem table_lands {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {rm : Nat} {half : Bool} (hdec : Decodes (insns[i]!) h1 h2 (.tb rm half))
    (heffS : (insns[i]!).effect = .SwitchTable) {s t : Arm.St}
    (hpc : s.pc = BitVec.ofNat 32 (insns[i]!).address.val)
    (hc : Arm.condHolds (Arm.curCond s) s = true)
    (hx : Arm.execI (.tb rm half) (BitVec.ofNat 32 (insns[i]!).len.val) s = some t)
    (hm : MemCode code base s.mem)
    (hidx : (insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1)
      < limOf insns i (base.val + code.val.length))
    (hpad : ∀ e, EntryAt code base half
        ((insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1)) e →
      ¬ (half = false ∧
        (insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1) + 1
          = limOf insns i (base.val + code.val.length) ∧
        (insns[i]!).address.val + 4 + 2 * e < limOf insns i (base.val + code.val.length))) :
    ∃ j pos e, j < insns.length ∧ t.pc = BitVec.ofNat 32 (insns[j]!).address.val ∧
      (insns[i]!).address.val + 4 ≤ pos ∧
      pos < limOf insns i (base.val + code.val.length) ∧
      (pos - (insns[i]!).address.val - 4) % (if (h2 &&& 16#u32 != 0#u32) = true then 2 else 1) = 0 ∧
      EntryAt code base (h2 &&& 16#u32 != 0#u32) pos e ∧
      (insns[j]!).address.val = (insns[i]!).address.val + 4 + 2 * e := by
  obtain ⟨_, _, _, _, _, hbr⟩ := F.nodes i hi
  unfold BranchOk at hbr
  rw [heffS] at hbr
  simp only at hbr
  obtain ⟨g1, g2, hg, hg1, hlo, hlim, _, hall⟩ := hbr
  rw [hh] at hg
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
  obtain ⟨_, h2lt⟩ := halves_lt hh
  have h1v : h1.val = 59615 := by rw [hg1]; rfl
  -- the instruction's operands are the halfword's fields
  have hops : rm = h2.val % 16 ∧ half = decide (h2.val / 16 % 2 = 1) := by
    rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
    · rw [decode16_tbb_none h1.val h1v] at hd
      cases hd
    · rcases decode32_tb_eq h1.val h2.val h1v with hn | hs
      · rw [hn] at hd; cases hd
      · rw [hs] at hd
        injection hd with hd
        injection hd with e1 e2
        exact ⟨e1.symm, e2.symm⟩
  have hw : (h2 &&& 16#u32 != 0#u32) = half := by
    rw [hops.2]
    have a16 := and_16 h2.val h2lt
    have v : (h2 &&& 16#u32).val = h2.val &&& 16 := by simp [UScalar.val_and]
    by_cases hb : h2.val / 16 % 2 = 1
    · rw [decide_eq_true hb]
      exact (bne0 _).mpr (by rw [v, a16]; omega)
    · rw [decide_eq_false hb]
      have : ¬ ((h2 &&& 16#u32 != 0#u32) = true) := by
        rw [bne0, v, a16]; omega
      exact Bool.eq_false_iff.mpr this
  rw [hw] at hall ⊢
  have aI : (insns[i]!).address.val < 4294967296 := by scalar_tac
  have hfit := F.fits
  -- the entry the index selects
  have hsel := hall ((insns[i]!).address.val + 4 +
      (Arm.getR s rm).toNat * (if half = true then 2 else 1)) (by omega) hidx
    (by cases half <;> simp <;> omega)
  obtain ⟨e, hE, hs⟩ := hsel
  rcases hs with hp | ⟨hin, j, hj, haj, _⟩
  · exact absurd ⟨hp.1, hp.2.1, hp.2.2⟩ (hpad e hE)
  refine ⟨j, _, e, hj, ?_, by omega, hidx, by cases half <;> simp <;> omega, hE, haj⟩
  -- what the instruction reads is that entry
  unfold Arm.execI at hx
  simp only [hc, ite_true, Arm.eff, Option.map_some] at hx
  have ht := Option.some.inj hx
  rw [← ht, haj]
  simp only
  obtain ⟨off, ho, hEv⟩ := hE
  have fin : ∀ v : Arm.W, v.toNat = e →
      s.pc + 4#32 + v <<< 1 = BitVec.ofNat 32 ((insns[i]!).address.val + 4 + 2 * e) := by
    intro v hv
    apply BitVec.eq_of_toNat_eq
    rw [hpc]
    simp only [BitVec.toNat_add, BitVec.toNat_ofNat, BitVec.toNat_shiftLeft, Nat.shiftLeft_eq, hv]
    omega
  cases half
  · simp only [Bool.false_eq_true, if_false, Nat.mul_one] at ho hEv hidx ⊢
    obtain ⟨b, hb, hbe⟩ := hEv
    obtain ⟨hl, hbv⟩ := index_val hb
    have ha : s.pc + 4#32 + Arm.getR s rm = BitVec.ofNat 32 (base.val + off.val) := by
      apply BitVec.eq_of_toNat_eq
      rw [hpc]
      simp only [BitVec.toNat_add, BitVec.toNat_ofNat]
      omega
    rw [ha]
    apply fin
    have bl : b.val < 256 := by scalar_tac
    simp only [Arm.rdn, hm off.val hl, ← hbv, BitVec.toNat_ofNat]
    omega
  · simp only [if_true] at ho hEv hidx ⊢
    obtain ⟨h, hhw, hhe⟩ := hEv
    obtain ⟨hl, hv⟩ := hw_val hhw
    have ha : s.pc + 4#32 + Arm.getR s rm <<< 1 = BitVec.ofNat 32 (base.val + off.val) := by
      apply BitVec.eq_of_toNat_eq
      rw [hpc]
      simp only [BitVec.toNat_add, BitVec.toNat_ofNat, BitVec.toNat_shiftLeft, Nat.shiftLeft_eq]
      omega
    have ha1 : BitVec.ofNat 32 (base.val + off.val) + 1 = BitVec.ofNat 32 (base.val + (off.val + 1)) := by
      apply BitVec.eq_of_toNat_eq
      have o1 : (1 : Arm.W).toNat = 1 := rfl
      simp only [BitVec.toNat_add, BitVec.toNat_ofNat, o1, Nat.reducePow]
      omega
    rw [ha]
    apply fin
    have b0 : (code.val[off.val]!).val < 256 := by scalar_tac
    have b1 : (code.val[off.val + 1]!).val < 256 := by scalar_tac
    simp only [Arm.rdn, ha1, hm off.val (by omega), hm (off.val + 1) hl, BitVec.toNat_ofNat]
    omega

/-- **A table branch that is taken, on a memory that holds the body's
bytes and with an index that selects an entry of its table, is a step of a
machine run** (`MRun.table` with its landing proven and not supposed). -/
theorem mrun_table_mem {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {top : Nat} {i k : Nat}
    (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {rm : Nat} {half : Bool} (hdec : Decodes (insns[i]!) h1 h2 (.tb rm half))
    (heffS : (insns[i]!).effect = .SwitchTable) {s t u : Arm.St}
    (hpc : s.pc = BitVec.ofNat 32 (insns[i]!).address.val)
    (hc : Arm.condHolds (Arm.curCond s) s = true)
    (hx : Arm.execI (.tb rm half) (BitVec.ofNat 32 (insns[i]!).len.val) s = some t)
    (hm : MemCode code base s.mem)
    (hidx : (insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1)
      < limOf insns i (base.val + code.val.length))
    (hpad : ∀ e, EntryAt code base half
        ((insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1)) e →
      ¬ (half = false ∧
        (insns[i]!).address.val + 4 + (Arm.getR s rm).toNat * (if half = true then 2 else 1) + 1
          = limOf insns i (base.val + code.val.length) ∧
        (insns[i]!).address.val + 4 + 2 * e < limOf insns i (base.val + code.val.length)))
    (hrest : ∀ j, j < insns.length → t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      MRun code base insns noreturn top j t k u) :
    MRun code base insns noreturn top i s k u := by
  obtain ⟨j, pos, e, hj, htpc, hlo, hhi, hal, hE, haj⟩ :=
    table_lands F hi hh hdec heffS hpc hc hx hm hidx hpad
  exact .table hi hj hh hdec heffS hpc hx htpc hlo hhi hal hE haj (hrest j hj htpc)

end rsk_link
