import Tools.LinkThumbSpec

/-! # Where one instruction leaves the PC (2026-11-27)

For the instructions of `Sched/Arm.lean`: an instruction whose operation
is done leaves the PC at the next address, or, for `b`, `bl` and a taken
`cbz`, at its address plus 4 plus its offset; `bx` and the two returns
that load the PC from the stack leave it wherever the value they load
says (`eff_pc`). One step of an instruction (`execI`), whose condition may
fail, does that or goes to the next address (`execI_pc`). Used by
`Tools/LinkStepPass.lean`. Handwritten; no `sorry`. -/

namespace LinkThumb

open Arm

/-- Where the operation of `i` at `s` leaves the PC. -/
def PcAfter (i : Instr) (len : W) (s t : St) : Prop :=
  match i with
  | .b off => t.pc = s.pc + 4#32 + off
  | .bl off => t.pc = s.pc + 4#32 + off
  | .cbz _ _ off => t.pc = s.pc + 4#32 + off ∨ t.pc = s.pc + len
  | .bx _ => True
  | .tb _ _ => True
  | .poppc _ => True
  | .ldrpc _ => True
  | _ => t.pc = s.pc + len

theorem eff_pc (i : Instr) (len : W) (s t : St) (h : eff i len s = some t) :
    PcAfter i len s t := by
  cases i with
  | it fc m => unfold eff at h; exact absurd h (by simp)
  | bcond c off => unfold eff at h; exact absurd h (by simp)
  | bx rm => exact True.intro
  | tb rm half => exact True.intro
  | poppc r => exact True.intro
  | ldrpc m => exact True.intro
  | vpush d regs =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, _, h⟩ := bind_some' h
    split at h
    · exact absurd h (by simp)
    · show t.pc = s.pc + len
      rw [← Option.some.inj h]
  | vpop d regs =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, _, h⟩ := bind_some' h
    split at h
    · exact absurd h (by simp)
    · show t.pc = s.pc + len
      rw [← Option.some.inj h]
  | mrs rd sysm =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨v, _, e⟩ := map_some h
    show t.pc = s.pc + len
    rw [← e]
  | cbz nz rn off =>
    unfold eff at h; (try dsimp only at h)
    show t.pc = s.pc + 4#32 + off ∨ t.pc = s.pc + len
    rw [← Option.some.inj h]
    dsimp only
    split
    · left; rfl
    · right; rfl
  | b off =>
    unfold eff at h; (try dsimp only at h)
    show t.pc = s.pc + 4#32 + off
    rw [← Option.some.inj h]
  | bl off =>
    unfold eff at h; (try dsimp only at h)
    show t.pc = s.pc + 4#32 + off
    rw [← Option.some.inj h]
  | vmovd dm rt rt2 =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, _, h⟩ := bind_some' h
    show t.pc = s.pc + len
    rw [← Option.some.inj h]
  | vmsr rt =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, _, h⟩ := bind_some' h
    show t.pc = s.pc + len
    rw [← Option.some.inj h]
  | fpm m =>
    unfold eff at h; (try dsimp only at h)
    obtain ⟨u, _, h⟩ := bind_some' h
    rcases ite_some_cases h with ⟨_, h⟩ | ⟨_, h⟩
    · show t.pc = s.pc + len
      rw [← Option.some.inj h]
    · exact absurd h (by simp)
  | _ =>
    unfold eff at h; (try dsimp only at h)
    show t.pc = s.pc + len
    first
      | (rw [← Option.some.inj h])
      | (split at h <;> first
          | (rw [← Option.some.inj h])
          | (cases h)
          | (split at h <;> first
              | (rw [← Option.some.inj h])
              | (cases h)))

/-- One step of `i` at `s`: the next address, the instruction being `it`
or skipped by the condition of an IT block; or the operation's PC; or, for
a conditional branch, its target or the next address. -/
theorem execI_pc (i : Instr) (len : W) (s t : St) (hx : execI i len s = some t) :
    (t.pc = s.pc + len ∧ (s.it.toNat % 16 ≠ 0 ∨ ∃ fc m, i = .it fc m)) ∨ PcAfter i len s t ∨
    ∃ c off, i = .bcond c off ∧ (t.pc = s.pc + 4#32 + off ∨ t.pc = s.pc + len) := by
  have gen : (if condHolds (curCond s) s = true
        then (eff i len s).map (fun u => { u with it := itAdvance s.it })
        else some { s with pc := s.pc + len, it := itAdvance s.it }) = some t →
      (t.pc = s.pc + len ∧ s.it.toNat % 16 ≠ 0) ∨ PcAfter i len s t := by
    intro h
    rcases ite_some_cases h with ⟨_, h⟩ | ⟨hc, h⟩
    · right
      obtain ⟨u, hu, e⟩ := map_some h
      have hp := eff_pc i len s u hu
      rw [← e]
      cases i <;> exact hp
    · left
      refine ⟨by rw [← Option.some.inj h], fun h0 => hc ?_⟩
      simp [curCond, h0, condHolds]
  unfold execI at hx
  cases i
  case it fc m =>
    dsimp only at hx
    left; exact ⟨by rw [← Option.some.inj hx], Or.inr ⟨fc, m, rfl⟩⟩
  case bcond c off =>
    dsimp only at hx
    rcases ite_some_cases hx with ⟨_, hx⟩ | ⟨_, hx⟩
    · cases hx
    · right; right
      refine ⟨c, off, rfl, ?_⟩
      rw [← Option.some.inj hx]
      dsimp only
      split
      · left; rfl
      · right; rfl
  all_goals
    (try dsimp only at hx)
    rcases gen hx with k | k
    · exact Or.inl ⟨k.1, Or.inl k.2⟩
    · exact Or.inr (Or.inl k)

/-- Outside an IT block an instruction other than `it` and a conditional
branch is executed: its step is its operation. -/
theorem execI_al (i : Instr) (len : W) (s t : St) (h0 : s.it.toNat % 16 = 0)
    (h1 : ∀ fc m, i ≠ .it fc m) (h2 : ∀ c o, i ≠ .bcond c o) (hx : execI i len s = some t) :
    ∃ u, eff i len s = some u ∧ t.sp = u.sp := by
  have hc : condHolds (curCond s) s = true := by simp [curCond, h0, condHolds]
  unfold execI at hx
  cases i
  case it fc m => exact absurd rfl (h1 fc m)
  case bcond c o => exact absurd rfl (h2 c o)
  all_goals
    (try dsimp only at hx)
    rw [if_pos hc] at hx
    obtain ⟨u, hu, e⟩ := map_some hx
    exact ⟨u, hu, by rw [← e]⟩

end LinkThumb
