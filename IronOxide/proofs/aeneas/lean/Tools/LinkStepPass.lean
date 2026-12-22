import Tools.LinkFlowCert
import Tools.LinkArmPc
import Tools.LinkFlowTotal
open Aeneas Aeneas.Std Result

namespace rsk_link

open LinkThumb FlowP

/-! # One step of the machine follows the certificate (2026-11-27)

`Tools/LinkFlowCert.lean` bounds SP along a path of passages (`Pass`) whose
steps change SP as `SpStepC` says. This file derives both, for one step of
the machine of `Sched/Arm.lean`, from what is known of the instruction:

- `step_follows`: for an instruction of a list that satisfies `FlowL`
  (which the compiled `flow_ok` checks), whose halfwords (as the compiled
  `flow_v.halves` reads them) the semantics decodes to `instr`, and whose
  reading agrees with `instr` (`TargetAgrees`, which `decode16_arm` and
  `decode32_arm` prove of the compiled decoder's answer): one step
  executed at the instruction's address is a call or a return, or leaves
  the PC outside the body, or leaves it at an instruction `j` of the list
  with `Pass i j`. In particular an instruction that goes to the next
  address is not one the check took to stop (`fall_not_stops`): `udf` has
  no instruction in the semantics, a table branch is excluded (its step
  is `MRun.table`), a conditional branch
  has not the unconditional encodings, and nothing else is read as a
  transfer of control (`TargetAgrees`'s last clause, `NotCtl`).
- `step_spc`: such a step changes SP as `SpStepC` says, an increment
  outside an IT block being made.

Both ask that the IT state is clear at an instruction the list does not
mark (`hit`). That it is, along a run, is not derived (it needs the
processor's ITSTATE followed from each `it`, and that no branch is taken
inside an IT block but by its last instruction); nor is what a call
returns with. Handwritten; no `sorry`. -/

/-! ## Halfwords the semantics has no instruction for -/

/-- Decides each conditional of the goal in turn, by arithmetic. -/
macro "ifs" : tactic =>
  `(tactic| repeat (first | rw [if_neg (by omega)] | rw [if_pos (by omega)]))

theorem decode16_udf_none (h : Nat) (hh : h / 256 = 222) : Arm.decode16 h = none := by
  unfold Arm.decode16
  ifs

theorem decode16_tbb_none (h : Nat) (hh : h = 59615) : Arm.decode16 h = none := by
  unfold Arm.decode16
  ifs

/-- 1110 1000 1101 1111 is a table branch on the PC or nothing (until the
fourth batch of 2026-12-21 the semantics had no table branch and this
said `none`). -/
theorem decode32_tbb_of (a b : Nat) (ha : a = 59615) :
    Arm.decode32 a b = none ∨ ∃ rm half, Arm.decode32 a b = some (.tb rm half) := by
  unfold Arm.decode32
  ifs
  repeat' split
  all_goals first
    | exact Or.inl rfl
    | exact Or.inr ⟨_, _, rfl⟩
    | (exfalso; omega)

/-- A halfword 11100... is the unconditional branch. -/
theorem decode16_b_of (h : Nat) (hh : h / 2048 = 28) : ∃ off, Arm.decode16 h = some (.b off) := by
  unfold Arm.decode16
  ifs
  exact ⟨_, rfl⟩

/-- 11110... | 10x1... is the unconditional branch. -/
theorem decode32_b_of (a b : Nat) (ha : a / 2048 = 30) (hb : b / 16384 = 2) (hb2 : b / 4096 % 2 = 1) :
    ∃ off, Arm.decode32 a b = some (.b off) := by
  unfold Arm.decode32
  ifs
  exact ⟨_, rfl⟩

theorem and_FF00 (x : Nat) (hx : x < 65536) : x &&& 65280 = x / 256 * 256 := by mask16 hx

/-! ## An instruction that can go to the next address does not stop -/

/-- An instruction whose operation can leave the PC at the next address:
not `b`, `bl`, `bx`, a return that loads the PC from the stack or a table
branch. -/
def Falls (i : Arm.Instr) : Prop :=
  (∀ off, i ≠ .b off) ∧ (∀ off, i ≠ .bl off) ∧ (∀ rm, i ≠ .bx rm) ∧
  (∀ r, i ≠ .poppc r) ∧ (∀ m, i ≠ .ldrpc m) ∧ ∀ rm half, i ≠ .tb rm half

/-- What the reading of such an instruction is: no transfer of control,
or the branch of a conditional branch, or a `cbz`'s. -/
theorem falls_reading {i : Arm.Instr} {e : AEff} {pc : Nat} (hf : Falls i)
    (h : TargetAgrees e i pc) :
    NotCtl e ∨ ((∃ t, e = .branch t) ∧ ∃ c off, i = .bcond c off) ∨ ∃ t, e = .cbranch t := by
  obtain ⟨f1, f2, f3, f4, f5, f6⟩ := hf
  cases i
  case tb rm half => exact absurd rfl (f6 rm half)
  case b off => exact absurd rfl (f1 off)
  case bl off => exact absurd rfl (f2 off)
  case bx rm => exact absurd rfl (f3 rm)
  case poppc r => exact absurd rfl (f4 r)
  case ldrpc m => exact absurd rfl (f5 m)
  case bcond c off =>
    obtain ⟨t, ht, _⟩ := h
    exact Or.inr (Or.inl ⟨⟨t, ht⟩, c, off, rfl⟩)
  case cbz nz rn off =>
    obtain ⟨t, ht, _⟩ := h
    exact Or.inr (Or.inr ⟨t, ht⟩)
  all_goals exact Or.inl h

/-- The halfwords of instruction `x` are the ones the semantics decodes to
`instr`. -/
def Decodes (x : thumb.Insn) (h1 h2 : U32) (instr : Arm.Instr) : Prop :=
  (x.len.val = 2 ∧ Arm.decode16 h1.val = some instr) ∨
  (x.len.val = 4 ∧ Arm.decode32 h1.val h2.val = some instr)

theorem fall_not_stops {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {instr : Arm.Instr}
    (hdec : Decodes (insns[i]!) h1 h2 instr)
    (htg : TargetAgrees (absE (insns[i]!).effect) instr (insns[i]!).address.val)
    (hf : Falls instr) : ¬ Stops code base noreturn (insns[i]!) (cond[i]!) := by
  obtain ⟨hlt1, hlt2⟩ := halves_lt hh
  rintro ⟨_, g1, g2, hg, hhard⟩
  rw [hh] at hg
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
  have hr := falls_reading hf htg
  have hbr := (F.nodes i hi).2.2.2.2.2
  unfold BranchOk at hbr
  unfold flow_v.hard_of at hhard
  cases he : (insns[i]!).effect <;> rw [he] at hr hhard hbr <;> simp only [] at hhard hbr
  case Return =>
    rcases hr with h | ⟨⟨t, h⟩, _⟩ | ⟨t, h⟩ <;> simp [absE, NotCtl] at h
  case IndirectBranch r =>
    rcases hr with h | ⟨⟨t, h⟩, _⟩ | ⟨t, h⟩ <;> simp [absE, NotCtl] at h
  case Call c =>
    rcases hr with h | ⟨⟨t, h⟩, _⟩ | ⟨t, h⟩ <;> simp [absE, NotCtl] at h
  case Branch t =>
    rcases hr with h | ⟨_, c, off, hins⟩ | ⟨u, h⟩
    · simp [absE, NotCtl] at h
    · subst hins
      simp only [lift, bind_ok] at hhard
      rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
      · have hl2 : (insns[i]!).len = 2#u32 := by scalar_tac
        rw [if_pos hl2] at hhard
        have hb : (h1 &&& 63488#u32) = 57344#u32 := by simpa using FlowP.ok_inj hhard
        have hv : h1.val &&& 63488 = 57344 := by
          have := congrArg UScalar.val hb
          rw [and_val] at this
          exact this
        rw [and_F800 _ hlt1] at hv
        obtain ⟨o2, hb2⟩ := decode16_b_of h1.val (by omega)
        rw [hb2] at hd
        cases hd
      · have hl2 : ¬ (insns[i]!).len = 2#u32 := by scalar_tac
        rw [if_neg hl2] at hhard
        split at hhard
        · rename_i hb
          have hb' : (h2 &&& 53248#u32) = 36864#u32 := by simpa using FlowP.ok_inj hhard
          have hv : h1.val &&& 63488 = 61440 := by
            have := congrArg UScalar.val hb
            rw [and_val] at this
            exact this
          have hv' : h2.val &&& 53248 = 36864 := by
            have := congrArg UScalar.val hb'
            rw [and_val] at this
            exact this
          rw [and_F800 _ hlt1] at hv
          rw [and_D000 _ hlt2] at hv'
          obtain ⟨o2, hb2⟩ := decode32_b_of h1.val h2.val (by omega) (by omega) (by omega)
          rw [hb2] at hd
          cases hd
        · cases (FlowP.ok_inj hhard)
    · simp [absE] at h
  case SwitchTable =>
    obtain ⟨k1, k2, hk, hk1, _⟩ := hbr
    rw [hh] at hk
    obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hk)
    have hv : h1.val = 59615 := by rw [hk1]; rfl
    rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
    · rw [decode16_tbb_none _ hv] at hd; cases hd
    · rcases decode32_tbb_of h1.val h2.val hv with hn | ⟨rm, half, hs⟩
      · rw [hn] at hd; cases hd
      · rw [hs] at hd
        exact hf.2.2.2.2.2 rm half (Option.some.inj hd).symm
  case Other =>
    simp only [lift, bind_ok] at hhard
    split at hhard
    · rename_i hl2
      have hb : (h1 &&& 65280#u32) = 56832#u32 := by simpa using FlowP.ok_inj hhard
      have hv : h1.val &&& 65280 = 56832 := by
        have := congrArg UScalar.val hb
        rw [and_val] at this
        exact this
      rw [and_FF00 _ hlt1] at hv
      rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
      · rw [decode16_udf_none _ (by omega)] at hd; cases hd
      · rw [hl2] at hl; cases hl
    · cases (FlowP.ok_inj hhard)
  all_goals cases (FlowP.ok_inj hhard)

/-! ## The reading is the decoder's -/

theorem reads_abs {d : thumb.Decoded} {e : thumb.Effect} (h : ReadsL d e) : absE e = absD d := by
  cases d with
  | Is y => rw [show y = e from h]; rfl
  | Literal rt a =>
    rcases h with ⟨v, rfl⟩ | rfl <;> rfl

/-- **What the wrapper adds to the static decoding**: a pc-relative load
is read as a constant in its register or as nothing known, either of
which is the static decoding's reading (no SP change, no target). -/
theorem resolved_reads (rt : U8) (a : U32) (w : Option U32) (e : thumb.Effect)
    (h : thumb.resolved rt w = ok e) : ReadsL (.Literal rt a) e ∧ absE e = .plain := by
  unfold thumb.resolved at h
  cases w with
  | none => rw [← FlowP.ok_inj h]; exact ⟨Or.inr rfl, rfl⟩
  | some v => rw [← FlowP.ok_inj h]; exact ⟨Or.inl ⟨v, rfl⟩, rfl⟩

theorem cast16 (h : U32) (hh : h.val ≤ 65535) : (UScalar.cast .U16 h).val = h.val := by
  have e : (UScalar.cast .U16 h).val = h.val % 65536 := UScalar.cast_val_eq .U16 h
  rw [e]; omega

/-- **The reading the check accepted agrees with the instruction**: for an
instruction of a list that satisfies `FlowL` whose halfwords the semantics
decodes to `instr`, the stack-pointer change and the target stored for it
are the ones `instr` makes (`decode16_arm`, `decode32_arm`, for the
decoders' answer the check compared the stored effect with). -/
theorem decoded_agrees {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {instr : Arm.Instr} (hdec : Decodes (insns[i]!) h1 h2 instr) :
    SpAgrees (absE (insns[i]!).effect) instr ∧
      TargetAgrees (absE (insns[i]!).effect) instr (insns[i]!).address.val := by
  obtain ⟨hpc, g1, g2, dd, hg, hb1, hb2, hdd, hr⟩ := F.decoded i hi
  rw [hh] at hg
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
  rw [reads_abs hr]
  rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
  · have hl2 : (insns[i]!).len = 2#u32 := by scalar_tac
    rw [if_pos hl2] at hdd
    have hd' : Arm.decode16 (UScalar.cast .U16 h1).val = some instr := by
      rw [cast16 h1 hb1]; exact hd
    exact FlowP.of_spec
      (P := fun d => SpAgrees (absD d) instr ∧ TargetAgrees (absD d) instr (insns[i]!).address.val)
      (decode16_arm _ _ hpc instr hd') hdd
  · have hl2 : ¬ (insns[i]!).len = 2#u32 := by scalar_tac
    rw [if_neg hl2] at hdd
    have hd' : Arm.decode32 (UScalar.cast .U16 h1).val (UScalar.cast .U16 h2).val = some instr := by
      rw [cast16 h1 hb1, cast16 h2 hb2]; exact hd
    exact FlowP.of_spec
      (P := fun d => SpAgrees (absD d) instr ∧ TargetAgrees (absD d) instr (insns[i]!).address.val)
      (decode32_arm _ _ _ hpc instr hd') hdd

/-! ## One step of the machine and the certificate -/

/-- A call, or a return or indirect branch: where the certificate's
passages end (a call's return to the next address is taken from the
callee). -/
def CallOrRet (i : Arm.Instr) : Prop :=
  (∃ off, i = .bl off) ∨ (∃ rm, i = .bx rm) ∨ (∃ r, i = .poppc r) ∨ ∃ m, i = .ldrpc m

theorem pcafter_next {i : Arm.Instr} {len : Arm.W} {s t : Arm.St} (hc : ¬ CallOrRet i)
    (hb : ∀ off, i ≠ .b off) (hz : ∀ nz rn off, i ≠ .cbz nz rn off)
    (ht : ∀ rm half, i ≠ .tb rm half)
    (h : PcAfter i len s t) : t.pc = s.pc + len := by
  cases i
  case tb rm half => exact absurd rfl (ht rm half)
  case b off => exact absurd rfl (hb off)
  case cbz nz rn off => exact absurd rfl (hz nz rn off)
  case bl off => exact absurd (Or.inl ⟨off, rfl⟩) hc
  case bx rm => exact absurd (Or.inr (Or.inl ⟨rm, rfl⟩)) hc
  case poppc r => exact absurd (Or.inr (Or.inr (Or.inl ⟨r, rfl⟩))) hc
  case ldrpc m => exact absurd (Or.inr (Or.inr (Or.inr ⟨m, rfl⟩))) hc
  all_goals exact h

theorem falls_of {i : Arm.Instr} (hc : ¬ CallOrRet i) (hb : ∀ off, i ≠ .b off)
    (ht : ∀ rm half, i ≠ .tb rm half) : Falls i :=
  ⟨hb, fun off e => hc (Or.inl ⟨off, e⟩), fun rm e => hc (Or.inr (Or.inl ⟨rm, e⟩)),
    fun r e => hc (Or.inr (Or.inr (Or.inl ⟨r, e⟩))), fun m e => hc (Or.inr (Or.inr (Or.inr ⟨m, e⟩))),
    ht⟩

/-- **One step of the machine follows a passage of the certificate.** For
an instruction of a list that satisfies `FlowL`, whose halfwords the
semantics decodes to `instr` and whose reading agrees with `instr` (what
`decode16_arm` and `decode32_arm` give for the decoder's answer), executed
at its address with the IT state clear unless the instruction is marked:
the step is a call or a return, or leaves the PC outside the body, or
leaves it at an instruction `j` of the list with `Pass i j`. -/
theorem step_follows {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {instr : Arm.Instr}
    (hdec : Decodes (insns[i]!) h1 h2 instr)
    (hntb : ∀ rm half, instr ≠ .tb rm half)
    {s t : Arm.St} (hpc : s.pc = BitVec.ofNat 32 (insns[i]!).address.val)
    (hit : cond[i]! = false → s.it.toNat % 16 = 0)
    (hx : Arm.execI instr (BitVec.ofNat 32 (insns[i]!).len.val) s = some t) :
    CallOrRet instr ∨
    (∃ a, t.pc = BitVec.ofNat 32 a ∧ a < 4294967296 ∧ ¬ (base.val ≤ a ∧ a < base.val + code.val.length)) ∨
    ∃ j, Pass code base insns cond noreturn i j ∧ t.pc = BitVec.ofNat 32 (insns[j]!).address.val := by
  have htg := (decoded_agrees F hi hh hdec).2
  by_cases hcr : CallOrRet instr
  · exact Or.inl hcr
  right
  obtain ⟨⟨pl1, pl2, pl3, _⟩, _, _, _, hfall, hbr⟩ := F.nodes i hi
  have hfits := F.fits
  -- the next address
  have fallcase : ¬ Stops code base noreturn (insns[i]!) (cond[i]!) →
      t.pc = s.pc + BitVec.ofNat 32 (insns[i]!).len.val →
      (∃ a, t.pc = BitVec.ofNat 32 a ∧ a < 4294967296 ∧ ¬ (base.val ≤ a ∧ a < base.val + code.val.length)) ∨
      ∃ j, Pass code base insns cond noreturn i j ∧
        t.pc = BitVec.ofNat 32 (insns[j]!).address.val := by
    intro hns hn
    have hpcn : t.pc = BitVec.ofNat 32 ((insns[i]!).address.val + (insns[i]!).len.val) := by
      rw [hn, hpc, BitVec.ofNat_add]
    rcases hfall hns with ⟨j, hj, haj, _⟩ | ⟨_, hend⟩
    · exact Or.inr ⟨j, ⟨hi, hj, Or.inl ⟨hns, haj⟩⟩, by rw [hpcn, haj]⟩
    · exact Or.inl ⟨_, hpcn, by omega, by omega⟩
  -- the target of a branch
  have tgt : ∀ tt : Nat,
      (absE (insns[i]!).effect = .branch tt ∨ absE (insns[i]!).effect = .cbranch tt) →
      t.pc = BitVec.ofNat 32 tt →
      (∃ a, t.pc = BitVec.ofNat 32 a ∧ a < 4294967296 ∧ ¬ (base.val ≤ a ∧ a < base.val + code.val.length)) ∨
      ∃ j, Pass code base insns cond noreturn i j ∧
        t.pc = BitVec.ofNat 32 (insns[j]!).address.val := by
    intro tt hab hpt
    by_cases hin : base.val ≤ tt ∧ tt < base.val + code.val.length
    · right
      unfold BranchOk at hbr
      cases he : (insns[i]!).effect <;> rw [he] at hab hbr <;> simp [absE] at hab
      case Branch u =>
        simp only [] at hbr
        obtain ⟨j, hj, haj, _⟩ := hbr (by omega) (by omega)
        exact ⟨j, ⟨hi, hj, Or.inr (Or.inl ⟨u, Or.inl he, haj⟩)⟩, by rw [hpt, haj, hab]⟩
      case CompareBranch u =>
        simp only [] at hbr
        obtain ⟨j, hj, haj, _⟩ := hbr (by omega) (by omega)
        exact ⟨j, ⟨hi, hj, Or.inr (Or.inl ⟨u, Or.inr he, haj⟩)⟩, by rw [hpt, haj, hab]⟩
    · refine Or.inl ⟨tt, hpt, ?_, hin⟩
      cases he : (insns[i]!).effect <;> rw [he] at hab <;> simp [absE] at hab
      all_goals (first | scalar_tac | (rw [← hab]; scalar_tac) | (subst hab; scalar_tac))
  rcases execI_pc instr _ s t hx with ⟨hnext, hskip⟩ | hpa | ⟨c, off, hins, htk⟩
  · -- the next address: skipped by its condition, or `it`
    rcases hskip with h0 | ⟨fc, m, hins⟩
    · refine fallcase (fun hs => ?_) hnext
      exact h0 (hit hs.1)
    · refine fallcase ?_ hnext
      refine fall_not_stops F hi hh hdec htg (falls_of hcr ?_ hntb)
      intro off e; rw [hins] at e; cases e
  · by_cases hb : ∃ off, instr = .b off
    · obtain ⟨off, rfl⟩ := hb
      have ⟨tt, hab, hbv⟩ : ∃ tt, absE (insns[i]!).effect = .branch tt ∧
          BitVec.ofNat 32 tt = BitVec.ofNat 32 (insns[i]!).address.val + 4#32 + off := htg
      have hp : t.pc = s.pc + 4#32 + off := hpa
      exact tgt tt (Or.inl hab) (by rw [hp, hpc, hbv])
    · by_cases hz : ∃ nz rn off, instr = .cbz nz rn off
      · obtain ⟨nz, rn, off, rfl⟩ := hz
        have ⟨tt, hab, hbv⟩ : ∃ tt, absE (insns[i]!).effect = .cbranch tt ∧
            BitVec.ofNat 32 tt = BitVec.ofNat 32 (insns[i]!).address.val + 4#32 + off := htg
        have hp : t.pc = s.pc + 4#32 + off ∨ t.pc = s.pc + BitVec.ofNat 32 (insns[i]!).len.val := hpa
        rcases hp with hp | hp
        · exact tgt tt (Or.inr hab) (by rw [hp, hpc, hbv])
        · refine fallcase ?_ hp
          exact fall_not_stops F hi hh hdec htg (falls_of hcr (by intro o e; cases e) hntb)
      · have hb' : ∀ off, instr ≠ .b off := fun off e => hb ⟨off, e⟩
        have hz' : ∀ nz rn off, instr ≠ .cbz nz rn off := fun nz rn off e => hz ⟨nz, rn, off, e⟩
        refine fallcase ?_ (pcafter_next hcr hb' hz' hntb hpa)
        exact fall_not_stops F hi hh hdec htg (falls_of hcr hb' hntb)
  · -- a conditional branch
    subst hins
    have ⟨tt, hab, hbv⟩ : ∃ tt, absE (insns[i]!).effect = .branch tt ∧
        BitVec.ofNat 32 tt = BitVec.ofNat 32 (insns[i]!).address.val + 4#32 + off := htg
    rcases htk with hp | hp
    · exact tgt tt (Or.inl hab) (by rw [hp, hpc, hbv])
    · refine fallcase ?_ hp
      exact fall_not_stops F hi hh hdec htg (falls_of hcr (by intro o e; cases e) hntb)

/-- **And changes SP as the certificate's weights take it to**: `SpStepC`,
for an instruction other than `it`, a conditional branch and the two
returns that load the PC, with the IT state clear unless the instruction
is marked. -/
theorem step_spc {e : AEff} {instr : Arm.Instr} {c : Bool} {len : Arm.W} {s t : Arm.St}
    (hsp : SpAgrees e instr) (hn : NoPopPc instr)
    (h1 : ∀ fc m, instr ≠ .it fc m) (h2 : ∀ cc o, instr ≠ .bcond cc o)
    (hit : c = false → s.it.toNat % 16 = 0)
    (hx : Arm.execI instr len s = some t) : SpStepC e c s t := by
  refine ⟨sp_step e instr hsp hn len s t hx, fun hc n he => ?_⟩
  obtain ⟨u, hu, hs⟩ := execI_al instr len s t (hit hc) h1 h2 hx
  have := hsp len s u hu
  rw [he] at this
  exact hs.trans this

/-- `step_spc` for an instruction of the list: its reading is the
decoder's (`decoded_agrees`). -/
theorem step_spc_list {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {instr : Arm.Instr} (hdec : Decodes (insns[i]!) h1 h2 instr)
    (hn : NoPopPc instr) (hn1 : ∀ fc m, instr ≠ .it fc m) (hn2 : ∀ cc o, instr ≠ .bcond cc o)
    {len : Arm.W} {s t : Arm.St} (hit : cond[i]! = false → s.it.toNat % 16 = 0)
    (hx : Arm.execI instr len s = some t) :
    SpStepC (absE (insns[i]!).effect) (cond[i]!) s t :=
  step_spc (decoded_agrees F hi hh hdec).1 hn hn1 hn2 hit hx

end rsk_link
