import Sched.Arm
import Sched.ArmSp
import Tools.LinkBits
import Tools.LinkThumbDefs

/-! # The Link_Checker's Thumb decoder against the Armv7-M semantics (2026-11-26)

The Link_Checker (`crates/rsk-link/src/thumb.rs`) reads from each
instruction of a linked binary what the stack analysis needs: by how much
the instruction moves the stack pointer, and where a branch goes. The
stubs' machine-code proof has a semantics of the instructions the stubs use
(`Sched/Arm.lean`). This file compares the two, in arithmetic:

- `D16` and `D32` (`Tools/LinkThumbDefs.lean`) say what the decoder answers
  for a halfword, or two, as functions of natural numbers
  (`Tools/LinkThumbProofs.lean` proves that the compiled decoder computes
  them);
- `d16_agrees` and `d32_agrees`: for every encoding the semantics'
  decoder accepts, the stack-pointer change the Link_Checker reads is the
  change the semantics' operation makes (`SpAgrees`), and the target it
  reads for a `bl`, a `b`, a conditional branch or a `cbz` is the address
  the semantics loads into the PC (`TargetAgrees`).

No encoding the semantics decodes is excepted (two were until the
Link_Checker's decoder was corrected on 2026-11-26).

Nothing here is about the compiled code; handwritten. -/

namespace LinkThumb

open Arm LinkBits

/-! ## The operations and the stack pointer -/

theorem setR_sp (s : St) (n : Nat) (v : W) (hn : n ≠ 13) : (setR s n v).sp = s.sp := by
  unfold setR
  rw [if_neg hn]
  split <;> rfl

theorem map_some {α β : Type} {f : α → β} {o : Option α} {b : β} (h : o.map f = some b) :
    ∃ a, o = some a ∧ f a = b := by
  cases o with
  | none => exact absurd h (by simp)
  | some a => exact ⟨a, rfl, by simpa using h⟩

theorem bind_some' {α β : Type} {o : Option α} {f : α → Option β} {b : β}
    (h : o.bind f = some b) : ∃ a, o = some a ∧ f a = some b := by
  cases o with
  | none => exact absurd h (by simp)
  | some a => exact ⟨a, rfl, by simpa using h⟩

/-- The two cases of a conditional that has a value. -/
theorem ite_some_cases {α : Type} {c : Prop} [Decidable c] {x y : Option α} {v : α}
    (h : (if c then x else y) = some v) : (c ∧ x = some v) ∨ (¬ c ∧ y = some v) := by
  by_cases hc : c
  · left; exact ⟨hc, by rwa [if_pos hc] at h⟩
  · right; exact ⟨hc, by rwa [if_neg hc] at h⟩

/-- Decides each conditional of the goal in turn, by arithmetic over the
hypotheses. -/
macro "eval_ifs" : tactic =>
  `(tactic| repeat (first | rw [if_pos (by omega)] | rw [if_neg (by omega)]))

theorem fpCheck_sp {s u : St} (h : fpCheck s = some u) : u.sp = s.sp := by
  unfold fpCheck at h
  split at h
  · exact absurd h (by simp)
  · have e := Option.some.inj h
    rw [← e]
    split <;> rfl

/-- An ordinary operation whose registers its form allows leaves SP. -/
theorem op_run_sp (o : Op) (s : St) (h : o.ok = true) : (o.run s).sp = s.sp := by
  cases o with
  | movw rd imm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | movt rd imm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | ld z rt rn off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | st z rt rn off => rfl
  | ext sg by' rd rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | addr rd rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | alu f sf rd rn src =>
    cases rd with
    | none =>
      simp only [Op.run]
      split <;> rfl
    | some d =>
      have hd : d ≠ 13 := by
        simp only [Op.ok, Bool.and_eq_true, decide_eq_true_eq] at h
        exact h.1.1.1
      simp only [Op.run]
      split <;> exact setR_sp _ _ _ hd
  | ld2 rt rt2 rn off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact (setR_sp _ _ _ h.2.2.1).trans (setR_sp _ _ _ h.1)
  | st2 rt rt2 rn off => rfl
  | ldx z signed rt rn rm sh =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | stx z rt rn rm sh => rfl
  | lds z rt rn off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | ldw z signed pre rt rn off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact (setR_sp _ _ _ h.1).trans (setR_sp _ _ _ h.2.2.1)
  | stw z pre rt rn off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.2.2.1
  | shr ty sf rd rn rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    simp only [Op.run]
    split <;> exact setR_sp _ _ _ h.1
  | extr signed byte rd rm rot rn =>
    simp only [Op.ok, Bool.and_eq_true, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1.1
  | bfx signed rd rn lsb width =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | bfi rd rn lsb width =>
    simp only [Op.ok, Bool.and_eq_true, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1.1
  | mla sub rd rn rm ra =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | div signed rd rn rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | mull signed rdlo rdhi rn rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact (setR_sp _ _ _ h.2.2.1).trans (setR_sp _ _ _ h.1)
  | adr rd off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | ldm rn regs wb =>
    simp only [Op.ok, decide_eq_true_eq] at h
    simp only [Op.run]
    split
    · exact setR_sp _ _ _ h.1
    · rfl
  | stm rn regs wb =>
    simp only [Op.ok, decide_eq_true_eq] at h
    simp only [Op.run]
    split
    · exact setR_sp _ _ _ h.1
    · rfl
  | clz rd rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | ub16 rd rm rot =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | mlal signed rdlo rdhi rn rm =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact (setR_sp _ _ _ h.2.2.1).trans (setR_sp _ _ _ h.1)
  | pkh tb rd rn rm sh =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1
  | hint => rfl
  | ldl rt off =>
    simp only [Op.ok, decide_eq_true_eq] at h
    exact setR_sp _ _ _ h.1

/-- The instructions of the semantics whose operation leaves SP. -/
def KeepsSp : Instr → Prop
  | .cps _ _ _ => True
  | .push _ => False
  | .pop _ => False
  | .tst _ _ => True
  | .it _ _ => True
  | .vpush _ _ => False
  | .vpop _ _ => False
  | .mrs rd _ => rd ≠ 13
  | .msr _ _ => True
  | .movr rd _ => rd ≠ 13
  | .movi rd _ => rd ≠ 13
  | .subsp _ => False
  | .addsp _ => False
  | .addrsp rd _ => rd ≠ 13
  | .strsp _ _ => True
  | .ldrsp rt _ => rt ≠ 13
  | .cmpi _ _ => True
  | .dsb => True
  | .isb => True
  | .b _ => True
  | .bcond _ _ => True
  | .cbz _ _ _ => True
  | .bl _ => True
  | .bx _ => True
  | .tb _ _ => True
  | .subspS _ => False
  | .addspS _ => False
  | .strpre _ _ => False
  | .ldrpost _ _ => False
  | .strdpre _ _ _ => False
  | .poppc _ => False
  | .ldrpc _ => False
  | .vmovd _ _ _ => True
  | .vmsr _ => True
  | .fpm _ => True
  | .op _ => True

theorem eff_keeps_sp (i : Instr) (len : W) (s t : St) (h : eff i len s = some t)
    (hk : KeepsSp i) : t.sp = s.sp := by
  cases i with
  | cps d fi ff =>
    unfold eff at h; (try dsimp only at h)
    split at h <;> (rw [← Option.some.inj h])
  | push regs => exact False.elim hk
  | pop regs => exact False.elim hk
  | tst rn imm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | it fc m =>
    unfold eff at h; (try dsimp only at h)
    exact absurd h (by simp)
  | vpush d regs => exact False.elim hk
  | vpop d regs => exact False.elim hk
  | mrs rd sysm =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨v, _, e⟩ := map_some h
    rw [← e]
    exact setR_sp s rd v hk
  | msr sysm rn =>
    unfold eff at h; (try dsimp only at h)
    split at h
    · rw [← Option.some.inj h]
    · split at h
      · rw [← Option.some.inj h]
      · exact absurd h (by simp)
  | movr rd rm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
    exact setR_sp s rd _ hk
  | movi rd imm =>
    unfold eff at h; (try dsimp only at h)
    split at h <;> (rw [← Option.some.inj h]; exact setR_sp s rd imm hk)
  | subsp imm => exact False.elim hk
  | addsp imm => exact False.elim hk
  | addrsp rd imm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
    exact setR_sp s rd _ hk
  | strsp rt imm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | ldrsp rt imm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
    exact setR_sp s rt _ hk
  | cmpi rn imm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | dsb =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | isb =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | b off =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | bcond c off =>
    unfold eff at h; (try dsimp only at h)
    exact absurd h (by simp)
  | cbz nz rn off =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | bl off =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | bx rm =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | tb rm half =>
    unfold eff at h; (try dsimp only at h)
    rw [← Option.some.inj h]
  | subspS imm => exact False.elim hk
  | addspS imm => exact False.elim hk
  | strpre rt imm => exact False.elim hk
  | ldrpost rt imm => exact False.elim hk
  | strdpre rt rt2 imm => exact False.elim hk
  | poppc regs => exact False.elim hk
  | ldrpc imm => exact False.elim hk
  | vmovd dm rt rt2 =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, hu, e⟩ := bind_some' h
    rw [← Option.some.inj e]
    show u.sp = s.sp
    exact fpCheck_sp hu
  | vmsr rt =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, hu, e⟩ := bind_some' h
    rw [← Option.some.inj e]
    show u.sp = s.sp
    exact fpCheck_sp hu
  | fpm m =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, hu, e⟩ := bind_some' h
    rcases ite_some_cases e with ⟨_, e⟩ | ⟨_, e⟩
    · rw [← Option.some.inj e]
      show (m.run u).sp = s.sp
      rw [← fpCheck_sp hu]
      cases m <;> rfl
    · exact absurd e (by simp)
  | op o =>
    unfold eff at h; (try dsimp only at h)
    rcases ite_some_cases h with ⟨c, h⟩ | ⟨_, h⟩
    · rw [← Option.some.inj h]
      exact op_run_sp o s (Bool.and_eq_true_iff.mp c).1
    · exact absurd h (by simp)

theorem eff_push_sp (regs : Nat) (len : W) (s t : St) (h : eff (.push regs) len s = some t) :
    t.sp = s.sp - BitVec.ofNat 32 (4 * (maskRegs regs).length) := by
  unfold eff at h; (try dsimp only at h)
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]

theorem eff_pop_sp (regs : Nat) (len : W) (s t : St) (h : eff (.pop regs) len s = some t) :
    t.sp = s.sp + BitVec.ofNat 32 (4 * (maskRegs regs).length) := by
  unfold eff at h; (try dsimp only at h)
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]

theorem eff_subsp_sp (imm : W) (len : W) (s t : St) (h : eff (.subsp imm) len s = some t) :
    t.sp = spWr s.sp (s.sp - imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

/-- With an immediate that is a multiple of 4 the change is the immediate. -/
theorem eff_subsp_sp4 (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.subsp imm) len s = some t) : t.sp = s.sp - imm := by
  rw [eff_subsp_sp imm len s t h, spWr_sub _ _ h4]

theorem eff_addsp_sp (imm : W) (len : W) (s t : St) (h : eff (.addsp imm) len s = some t) :
    t.sp = spWr s.sp (s.sp + imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

/-- With an immediate that is a multiple of 4 the change is the immediate. -/
theorem eff_addsp_sp4 (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.addsp imm) len s = some t) : t.sp = s.sp + imm := by
  rw [eff_addsp_sp imm len s t h, spWr_add _ _ h4]

theorem eff_subspS_sp (imm : W) (len : W) (s t : St) (h : eff (.subspS imm) len s = some t) :
    t.sp = spWr s.sp (s.sp - imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

/-- With an immediate that is a multiple of 4 the change is the immediate. -/
theorem eff_subspS_sp4 (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.subspS imm) len s = some t) : t.sp = s.sp - imm := by
  rw [eff_subspS_sp imm len s t h, spWr_sub _ _ h4]

theorem eff_addspS_sp (imm : W) (len : W) (s t : St) (h : eff (.addspS imm) len s = some t) :
    t.sp = spWr s.sp (s.sp + imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

/-- With an immediate that is a multiple of 4 the change is the immediate. -/
theorem eff_addspS_sp4 (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.addspS imm) len s = some t) : t.sp = s.sp + imm := by
  rw [eff_addspS_sp imm len s t h, spWr_add _ _ h4]

theorem eff_strpre_sp (rt : Nat) (imm : W) (len : W) (s t : St)
    (h : eff (.strpre rt imm) len s = some t) : t.sp = spWr s.sp (s.sp - imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

theorem eff_strpre_sp4 (rt : Nat) (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.strpre rt imm) len s = some t) : t.sp = s.sp - imm := by
  rw [eff_strpre_sp rt imm len s t h, spWr_sub _ _ h4]

theorem eff_ldrpost_sp (rt : Nat) (imm : W) (len : W) (s t : St)
    (h : eff (.ldrpost rt imm) len s = some t) : t.sp = spWr s.sp (s.sp + imm) := by
  unfold eff at h; (try dsimp only at h)
  rw [← Option.some.inj h]

theorem eff_ldrpost_sp4 (rt : Nat) (imm : W) (h4 : imm.toNat % 4 = 0) (len : W) (s t : St)
    (h : eff (.ldrpost rt imm) len s = some t) : t.sp = s.sp + imm := by
  rw [eff_ldrpost_sp rt imm len s t h, spWr_add _ _ h4]

theorem eff_strdpre_sp (rt rt2 : Nat) (imm : W) (len : W) (s t : St)
    (h : eff (.strdpre rt rt2 imm) len s = some t) : t.sp = s.sp - imm := by
  unfold eff at h; (try dsimp only at h)
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]

theorem eff_poppc_sp (regs : Nat) (len : W) (s t : St) (h : eff (.poppc regs) len s = some t) :
    t.sp = s.sp + BitVec.ofNat 32 (4 * ((maskRegs regs).length + 1)) := by
  unfold eff at h; (try dsimp only at h)
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]

theorem eff_ldrpc_sp (imm : W) (len : W) (s t : St) (h : eff (.ldrpc imm) len s = some t) :
    t.sp = spWr s.sp (s.sp + imm) := by
  unfold eff at h; (try dsimp only at h)
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]

theorem eff_vpush_sp (d regs : Nat) (len : W) (s t : St)
    (h : eff (.vpush d regs) len s = some t) : t.sp = s.sp - BitVec.ofNat 32 (4 * regs) := by
  unfold eff at h; (try dsimp only at h)
  obtain ⟨u, hf, h⟩ := bind_some' h
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]
    show u.sp - _ = s.sp - _
    rw [fpCheck_sp hf]

theorem eff_vpop_sp (d regs : Nat) (len : W) (s t : St)
    (h : eff (.vpop d regs) len s = some t) : t.sp = s.sp + BitVec.ofNat 32 (4 * regs) := by
  unfold eff at h; (try dsimp only at h)
  obtain ⟨u, hf, h⟩ := bind_some' h
  split at h
  · exact absurd h (by simp)
  · rw [← Option.some.inj h]
    show u.sp + _ = s.sp + _
    rw [fpCheck_sp hf]

/-- A reading that neither moves SP nor is a dynamic write agrees with
every instruction whose operation leaves SP. -/
theorem sp_plain (i : Instr) (hk : KeepsSp i) (e : AEff)
    (he : (∀ n, e ≠ .spDown n) ∧ (∀ n, e ≠ .spUp n)) : SpAgrees e i := by
  intro len s t h
  have hs := eff_keeps_sp i len s t h hk
  cases e with
  | spDown n => exact absurd rfl (he.1 n)
  | spUp n => exact absurd rfl (he.2 n)
  | spDynamic => exact True.intro
  | spUnread => exact True.intro
  | call _ => exact hs
  | branch _ => exact hs
  | cbranch _ => exact hs
  | ret =>
    show retSp i s t
    cases i <;> first | exact hs | exact False.elim hk
  | ibranch _ => exact hs
  | icall _ => exact hs
  | plain => exact hs

/-! ## Register lists -/

/-- The registers of a 16-bit `push`: the low byte's bits and LR. -/
theorem maskRegs_push16 (h : Nat) :
    (maskRegs ((h / 256 % 2) * 16384 + h % 256)).length = ones 16 (h % 256) + h / 256 % 2 := by
  unfold maskRegs
  rw [← ones_filter]
  have e0 : ((h / 256 % 2) * 16384 + h % 256) / 1 % 2 = h % 256 / 1 % 2 := by omega
  have e1 : ((h / 256 % 2) * 16384 + h % 256) / 2 % 2 = h % 256 / 2 % 2 := by omega
  have e2 : ((h / 256 % 2) * 16384 + h % 256) / 4 % 2 = h % 256 / 4 % 2 := by omega
  have e3 : ((h / 256 % 2) * 16384 + h % 256) / 8 % 2 = h % 256 / 8 % 2 := by omega
  have e4 : ((h / 256 % 2) * 16384 + h % 256) / 16 % 2 = h % 256 / 16 % 2 := by omega
  have e5 : ((h / 256 % 2) * 16384 + h % 256) / 32 % 2 = h % 256 / 32 % 2 := by omega
  have e6 : ((h / 256 % 2) * 16384 + h % 256) / 64 % 2 = h % 256 / 64 % 2 := by omega
  have e7 : ((h / 256 % 2) * 16384 + h % 256) / 128 % 2 = h % 256 / 128 % 2 := by omega
  have e8 : ((h / 256 % 2) * 16384 + h % 256) / 256 % 2 = 0 := by omega
  have e9 : ((h / 256 % 2) * 16384 + h % 256) / 512 % 2 = 0 := by omega
  have e10 : ((h / 256 % 2) * 16384 + h % 256) / 1024 % 2 = 0 := by omega
  have e11 : ((h / 256 % 2) * 16384 + h % 256) / 2048 % 2 = 0 := by omega
  have e12 : ((h / 256 % 2) * 16384 + h % 256) / 4096 % 2 = 0 := by omega
  have e13 : ((h / 256 % 2) * 16384 + h % 256) / 8192 % 2 = 0 := by omega
  have e14 : ((h / 256 % 2) * 16384 + h % 256) / 16384 % 2 = h / 256 % 2 := by omega
  have z8 : h % 256 / 256 % 2 = 0 := by omega
  have z9 : h % 256 / 512 % 2 = 0 := by omega
  have z10 : h % 256 / 1024 % 2 = 0 := by omega
  have z11 : h % 256 / 2048 % 2 = 0 := by omega
  have z12 : h % 256 / 4096 % 2 = 0 := by omega
  have z13 : h % 256 / 8192 % 2 = 0 := by omega
  have z14 : h % 256 / 16384 % 2 = 0 := by omega
  have z15 : h % 256 / 32768 % 2 = 0 := by omega
  norm_num [ones]
  omega

/-- The registers of a 32-bit `push` or `pop` whose bit 15 is clear. -/
theorem maskRegs_wide (b : Nat) (hb : b < 32768) : (maskRegs b).length = ones 16 b := by
  unfold maskRegs
  rw [← ones_filter]
  have z : b / 32768 % 2 = 0 := by omega
  norm_num [ones]
  omega

/-! ## Targets -/

/-- Two words are equal when their numbers are: the goal as arithmetic. -/
macro "bv_nat" : tactic =>
  `(tactic| (apply BitVec.eq_of_toNat_eq
             simp only [BitVec.toNat_add, BitVec.toNat_ofNat]
             (try norm_num)
             (try omega)))

theorem tgt_bv (pc : Nat) (imm : Int) (n : Nat) (hpc : pc < 1073741824)
    (hn : n < 4294967296) (himm : (n : Int) = imm ∨ (n : Int) = imm + 4294967296) :
    BitVec.ofNat 32 (tgt pc imm) = BitVec.ofNat 32 pc + 4#32 + BitVec.ofNat 32 n := by
  apply BitVec.eq_of_toNat_eq
  simp only [BitVec.toNat_add, BitVec.toNat_ofNat, tgt]
  (try norm_num)
  omega

/-! ## The 16-bit encodings -/

set_option maxHeartbeats 4000000 in
theorem d16_agrees (h pc : Nat) (hh : h < 65536) (hpc : pc < 1073741824) (i : Instr)
    (hd : decode16 h = some i) : SpAgrees (D16 h pc) i ∧ TargetAgrees (D16 h pc) i pc := by
  unfold decode16 at hd
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- cps
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- push
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .spDown (4 * (ones 16 (h % 256) + h / 256 % 2)) := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨?_, trivial⟩
    intro len s t ht
    have := eff_push_sp _ len s t ht
    rw [maskRegs_push16] at this
    exact this
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- it
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- mov
    dsimp only at hd
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- sub sp
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .spDown (h % 128 * 4) := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨fun len s t ht => eff_subsp_sp4 _ (ofNat_mod4 _ (by omega)) len s t ht, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- add sp
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .spUp (h % 128 * 4) := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨fun len s t ht => eff_addsp_sp4 _ (ofNat_mod4 _ (by omega)) len s t ht, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- addr sp
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- str
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- movs
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- cbz, cbnz
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .cbranch (pc + 4 + ((h / 512 % 2) * 64 + (h / 8 % 32) * 2)) := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    bv_nat
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- bcond
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .branch (tgt pc (off9 h)) := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    refine tgt_bv pc (off9 h) _ hpc ?_ ?_
    · split <;> omega
    · by_cases cs : h % 256 < 128
      · left; simp only [off9, if_pos cs]; omega
      · right; simp only [off9, if_neg cs]; omega
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- b
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .branch (tgt pc (off12 h)) := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    refine tgt_bv pc (off12 h) _ hpc ?_ ?_
    · split <;> omega
    · by_cases cs : h % 2048 < 1024
      · left; simp only [off12, if_pos cs]; omega
      · right; simp only [off12, if_neg cs]; omega
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- bx
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    by_cases hlr : h / 8 % 16 = 14
    · have hD : D16 h pc = .ret := by
        unfold D16
        eval_ifs
      rw [hD]
      refine ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, ?_⟩
      show (if h / 8 % 16 = 14 then AEff.ret = .ret else _)
      rw [if_pos hlr]
    · have hD : D16 h pc = .ibranch (h / 8 % 16) := by
        unfold D16
        eval_ifs
      rw [hD]
      refine ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, ?_⟩
      show (if h / 8 % 16 = 14 then _ else AEff.ibranch (h / 8 % 16) = .ibranch (h / 8 % 16))
      rw [if_neg hlr]
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- pop (T1, without the PC; 2026-11-27)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .spUp (4 * ones 16 (h % 256)) := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨?_, trivial⟩
    intro len s t ht
    have := eff_pop_sp _ len s t ht
    rw [maskRegs_wide _ (by omega)] at this
    exact this
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- pop with the PC (T1; 2026-11-27): read as a return
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .ret := by
      unfold D16
      eval_ifs
    rw [hD]
    refine ⟨?_, rfl⟩
    intro len s t ht
    exact eff_poppc_sp _ len s t ht
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- cmp with a byte (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- str (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- strb (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrb (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- strh (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrh (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- the extensions (2026-12-21): read as leaving SP
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- add of two registers (2026-12-21): read as leaving SP
    dsimp only at hd
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- the shifts by a constant and movs (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- add and sub of registers or three bits (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- add and sub of a byte (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- the data-processing forms (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- cmp of two registers (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- loads and stores with a register index (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- adr (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- stm (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldm (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- nop, wfi (2026-12-21, the fourth batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr from a literal (2026-12-21, the fourth batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have hD : D16 h pc = .plain := by
      unfold D16
      eval_ifs
    rw [hD]
    exact ⟨sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  exact absurd hd (by simp)

/-! ## The 32-bit encodings -/

/-- A byte rotated right by 8 to 31 places in 32 bits is the byte shifted
left by 32 minus the amount: what `thumb_expand_imm` computes. -/
theorem rot_shift (x r : Nat) (hx : x < 256) (h8 : 8 ≤ r) (hr : r < 32) :
    (BitVec.ofNat 32 x).rotateRight r = BitVec.ofNat 32 (x * 2 ^ (32 - r)) := by
  apply BitVec.eq_of_toNat_eq
  rw [BitVec.rotateRight_def]
  simp only [BitVec.toNat_or, BitVec.toNat_ushiftRight, BitVec.toNat_shiftLeft, BitVec.toNat_ofNat]
  have e1 : x % 2 ^ 32 = x := Nat.mod_eq_of_lt (by omega)
  have e2 : r % 32 = r := Nat.mod_eq_of_lt hr
  have e3 : x / 2 ^ r = 0 :=
    Nat.div_eq_of_lt (lt_of_lt_of_le hx (by
      calc 256 = 2 ^ 8 := by norm_num
        _ ≤ 2 ^ r := Nat.pow_le_pow_right (by omega) h8))
  rw [e1, e2, Nat.shiftRight_eq_div_pow, e3, Nat.zero_or, Nat.shiftLeft_eq]

/-- The decoder's expansion of a modified immediate is the manual's, where
the manual's has a value. -/
theorem expand12_agrees (n : Nat) (w : W) (h : expandImm n = some w) :
    BitVec.ofNat 32 (expand12 n) = w := by
  unfold expandImm at h
  unfold expand12
  by_cases c : n / 1024 % 4 = 0
  · rw [if_pos c] at h
    rw [if_pos c]
    by_cases c0 : n / 256 % 4 = 0
    · rw [if_pos c0] at h
      rw [if_pos c0]
      exact Option.some.inj h
    rw [if_neg c0] at h
    rw [if_neg c0]
    by_cases z : n % 256 = 0
    · rw [if_pos z] at h
      exact absurd h (by simp)
    rw [if_neg z] at h
    by_cases c1 : n / 256 % 4 = 1
    · rw [if_pos c1] at h
      rw [if_pos c1]
      exact Option.some.inj h
    rw [if_neg c1] at h
    rw [if_neg c1]
    by_cases c2 : n / 256 % 4 = 2
    · rw [if_pos c2] at h
      rw [if_pos c2]
      exact Option.some.inj h
    rw [if_neg c2] at h
    rw [if_neg c2]
    exact Option.some.inj h
  · rw [if_neg c] at h
    rw [if_neg c]
    rw [← Option.some.inj h]
    exact (rot_shift (128 + n % 128) (n / 128 % 32) (by omega) (by omega) (by omega)).symm

theorem imm12_eq (a b : Nat) : imm12 a b = imm12Of a b := rfl

/-- `Unread` of a first halfword 11110...: bit 15 of the second clear and
Rd = 13. -/
theorem unread_30 (a b : Nat) (h : a / 2048 = 30) :
    Unread a b ↔ (b / 4096 < 8 ∧ b / 256 % 16 = 13) := by
  unfold Unread
  rw [if_pos h]

/-- `Unread` of `ldr.w Rt, [sp, #imm12]`: the load to SP. -/
theorem unread_ldrsp (b : Nat) : Unread 0xF8DD b ↔ b / 4096 = 13 := by
  unfold Unread
  simp


-- One declaration with a case for each of the semantics' 32-bit forms:
-- the budget is per declaration.
set_option maxHeartbeats 4000000 in
theorem d32_agrees (a b pc : Nat) (ha : a < 65536) (hb : b < 65536) (hpc : pc < 1073741824)
    (i : Instr) (hd : decode32 a b = some i) :
    ∃ e, D32 a b pc = some e ∧ SpAgrees e i ∧ TargetAgrees e i pc := by
  unfold decode32 at hd
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- bl
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.call (tgt pc (off25 a b))) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    unfold brOff
    (try dsimp only)
    refine tgt_bv pc (off25 a b) _ hpc ?_ ?_
    · split_ifs <;> omega
    · unfold off25 raw25
      split_ifs <;> first | (left; omega) | (right; omega)
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- bw
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.branch (tgt pc (off25 a b))) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    unfold brOff
    (try dsimp only)
    refine tgt_bv pc (off25 a b) _ hpc ?_ ?_
    · split_ifs <;> omega
    · unfold off25 raw25
      split_ifs <;> first | (left; omega) | (right; omega)
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- push
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.spDown (4 * ones 16 b)) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, ?_, trivial⟩
    intro len s t ht
    have := eff_push_sp _ len s t ht
    rw [maskRegs_wide b (by omega)] at this
    exact this
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- pop
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.spUp (4 * ones 16 b)) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, ?_, trivial⟩
    intro len s t ht
    have := eff_pop_sp _ len s t ht
    rw [maskRegs_wide b (by omega)] at this
    exact this
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- tst: with a plain byte the old form; otherwise (the fourth batch of
    -- 2026-12-21) the data-processing form, read as leaving SP
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    rcases ite_some_cases hd with ⟨cp, hd⟩ | ⟨cnp, hd⟩
    · obtain ⟨imm, _, hd⟩ := bind_some' hd
      (try dsimp only at hd)
      rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
      · exact absurd hd (by simp)
      have e := Option.some.inj hd
      subst e
      exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
    · obtain ⟨o, _, e⟩ := map_some hd
      subst e
      exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- cmp: with a plain byte the old form; otherwise (the fourth batch of
    -- 2026-12-21) the data-processing form, read as leaving SP
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    rcases ite_some_cases hd with ⟨cp, hd⟩ | ⟨cnp, hd⟩
    · obtain ⟨imm, _, hd⟩ := bind_some' hd
      (try dsimp only at hd)
      rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
      · exact absurd hd (by simp)
      have e := Option.some.inj hd
      subst e
      exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
    · obtain ⟨o, _, e⟩ := map_some hd
      subst e
      exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vpush
    (try dsimp only at hd)
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.spDown (4 * (b % 256))) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, fun len s t ht => eff_vpush_sp _ _ len s t ht, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vpop
    (try dsimp only at hd)
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.spUp (4 * (b % 256))) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, fun len s t ht => eff_vpop_sp _ _ len s t ht, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- mrs
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- msr
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- dsb
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- isb
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [c, unread_ldrsp]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by show _ ≠ 13; omega) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- sub sp, sp, #const (T2)
    obtain ⟨w, hw, e⟩ := map_some hd
    subst e
    have ew := expand12_agrees (imm12 a b) w (by rw [imm12_eq]; exact hw)
    by_cases h4 : expand12 (imm12 a b) % 4 = 0
    · have hD : D32 a b pc = some (.spDown (expand12 (imm12 a b))) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      have q := eff_subsp_sp4 _ (by rw [← ew]; exact ofNat_mod4 _ h4) len s t ht
      show t.sp = s.sp - BitVec.ofNat 32 (expand12 (imm12 a b))
      rw [q, ew]
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- subw sp, sp, #imm12 (T3)
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    by_cases h4 : imm12 a b % 4 = 0
    · have hD : D32 a b pc = some (.spDown (imm12 a b)) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      exact eff_subsp_sp4 _ (ofNat_mod4 _ h4) len s t ht
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- add sp, sp, #const (T3)
    obtain ⟨w, hw, e⟩ := map_some hd
    subst e
    have ew := expand12_agrees (imm12 a b) w (by rw [imm12_eq]; exact hw)
    by_cases h4 : expand12 (imm12 a b) % 4 = 0
    · have hD : D32 a b pc = some (.spUp (expand12 (imm12 a b))) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      have q := eff_addsp_sp4 _ (by rw [← ew]; exact ofNat_mod4 _ h4) len s t ht
      show t.sp = s.sp + BitVec.ofNat 32 (expand12 (imm12 a b))
      rw [q, ew]
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- addw sp, sp, #imm12 (T4)
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    by_cases h4 : imm12 a b % 4 = 0
    · have hD : D32 a b pc = some (.spUp (imm12 a b)) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      exact eff_addsp_sp4 _ (ofNat_mod4 _ h4) len s t ht
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- subs sp, sp, #const (T2 with S; 2026-11-27)
    obtain ⟨w, hw, e⟩ := map_some hd
    subst e
    have ew := expand12_agrees (imm12 a b) w (by rw [imm12_eq]; exact hw)
    by_cases h4 : expand12 (imm12 a b) % 4 = 0
    · have hD : D32 a b pc = some (.spDown (expand12 (imm12 a b))) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      have q := eff_subspS_sp4 _ (by rw [← ew]; exact ofNat_mod4 _ h4) len s t ht
      show t.sp = s.sp - BitVec.ofNat 32 (expand12 (imm12 a b))
      rw [q, ew]
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- adds sp, sp, #const (T3 with S)
    obtain ⟨w, hw, e⟩ := map_some hd
    subst e
    have ew := expand12_agrees (imm12 a b) w (by rw [imm12_eq]; exact hw)
    by_cases h4 : expand12 (imm12 a b) % 4 = 0
    · have hD : D32 a b pc = some (.spUp (expand12 (imm12 a b))) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      have q := eff_addspS_sp4 _ (by rw [← ew]; exact ofNat_mod4 _ h4) len s t ht
      show t.sp = s.sp + BitVec.ofNat 32 (expand12 (imm12 a b))
      rw [q, ew]
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- str rt, [sp, #-imm8]!
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    by_cases h4 : b % 4 = 0
    · have hD : D32 a b pc = some (.spDown (b % 256)) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      exact eff_strpre_sp4 _ _ (ofNat_mod4 _ (by omega)) len s t ht
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr rt, [sp], #imm8
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    rcases ite_some_cases hd with ⟨c3, hd⟩ | ⟨c3, hd⟩
    · -- ldr pc, [sp], #imm8: read as a return
      have e := Option.some.inj hd
      subst e
      have hD : D32 a b pc = some .ret := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, rfl⟩
      intro len s t ht
      exact eff_ldrpc_sp _ len s t ht
    have e := Option.some.inj hd
    subst e
    by_cases h4 : b % 4 = 0
    · have hD : D32 a b pc = some (.spUp (b % 256)) := by
        unfold D32
        eval_ifs
      refine ⟨_, hD, ?_, trivial⟩
      intro len s t ht
      exact eff_ldrpost_sp4 _ _ (ofNat_mod4 _ (by omega)) len s t ht
    · have hD : D32 a b pc = some .spUnread := by
        unfold D32
        eval_ifs
      exact ⟨_, hD, fun _ _ _ _ => True.intro, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- strd rt, rt2, [sp, #-imm8*4]!
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some (.spDown (4 * (b % 256))) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, ?_, trivial⟩
    intro len s t ht
    have q := eff_strdpre_sp _ _ _ len s t ht
    show t.sp = s.sp - BitVec.ofNat 32 (4 * (b % 256))
    rw [q, Nat.mul_comm]
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- pop.w with the PC (T2): read as a return
    have e := Option.some.inj hd
    subst e
    have hD : D32 a b pc = some .ret := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, ?_, rfl⟩
    intro len s t ht
    exact eff_poppc_sp _ len s t ht
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vmov to a doubleword register (2026-12-10): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vmsr (2026-12-10): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- movw (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- movt (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldr.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrb.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrh.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- str.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- strb.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- strh.w (2026-12-21): read as leaving SP
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- data processing with a modified constant (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- addw, subw (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- data processing with a shifted register (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrd, strd (2026-12-21, the second batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- loads and stores with a negative offset (2026-12-21, the second batch): read as leaving SP
    have h15 : ¬ (b / 4096 = 15 ∨ a % 16 = 15) := by
      intro h15
      dsimp only at hd
      rw [if_pos h15] at hd
      cases hd
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- b<cond>.w (2026-12-21, the third batch): a branch to its target
    (try dsimp only at hd)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      rw [unread_30 a b (by omega)]
      omega
    have hD : D32 a b pc = some (.branch (tgt pc (off21 a b))) := by
      unfold D32
      eval_ifs
    refine ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, _, rfl, ?_⟩
    unfold brOff3
    (try dsimp only)
    refine tgt_bv pc (off21 a b) _ hpc ?_ ?_
    · omega
    · unfold off21 raw21
      split_ifs <;> first | (left; omega) | (right; omega)
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- loads and stores with a register index (2026-12-21, the third batch): read as leaving SP
    have h15 : ¬ (b / 4096 = 15 ∨ a % 16 = 15 ∨ b % 16 = 13 ∨ b % 16 = 15) := by
      intro h15
      dsimp only at hd
      rw [if_pos h15] at hd
      cases hd
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrsb, ldrsh with a register index (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrsb, ldrsh with an offset (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- ldrsb, ldrsh with a negative offset (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- loads and stores with writeback of a base register other than SP (2026-12-21, the third batch): read as leaving SP
    have h15 : ¬ (b / 4096 = 15 ∨ a % 16 = 15 ∨ b / 4096 = a % 16) := by
      intro h15
      dsimp only at hd
      rw [if_pos h15] at hd
      cases hd
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- shifts by a register (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- extensions with a rotation (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- sbfx, ubfx (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- bfi, bfc (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- mul, mla, mls (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- sdiv, udiv (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- smull, umull (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- stm, ldm on a base register other than SP (2026-12-21, the third batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- clz (2026-12-21, the fourth batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- uxtb16 (2026-12-21, the fourth batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- smlal, umlal (2026-12-21, the fourth batch): read as leaving SP
    have hi : ∃ o, i = .op o := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
        | (intro hd; obtain ⟨o, _, e⟩ := map_some hd; exact ⟨o, e.symm⟩)
    obtain ⟨o, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- tbb, tbh on the PC (2026-12-21, the fourth batch): read as leaving SP
    (try dsimp only at hd)
    rcases ite_some_cases hd with ⟨c2, hd⟩ | ⟨c2, hd⟩
    · exact absurd hd (by simp)
    have e := Option.some.inj hd
    subst e
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vldr (2026-12-22): read as leaving SP
    have hi : ∃ m, i = .fpm m := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
    obtain ⟨m, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vstr (2026-12-22): read as leaving SP
    have hi : ∃ m, i = .fpm m := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
    obtain ⟨m, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  rcases ite_some_cases hd with ⟨c, hd⟩ | ⟨cn, hd⟩
  · -- vmov with a constant (2026-12-22): read as leaving SP
    have hi : ∃ m, i = .fpm m := by
      revert hd
      (try dsimp only)
      repeat' split
      all_goals first
        | (intro hd; injection hd with e; exact ⟨_, e.symm⟩)
        | (intro hd; injection hd)
    obtain ⟨m, rfl⟩ := hi
    have nu : ¬ Unread a b := by
      unfold Unread
      eval_ifs
      omega
    have hD : D32 a b pc = some (.plain) := by
      unfold D32
      eval_ifs
    exact ⟨_, hD, sp_plain _ (by first | trivial | simp [KeepsSp]) _ ⟨fun _ => by simp, fun _ => by simp⟩, trivial⟩
  exact absurd hd (by simp)

end LinkThumb
