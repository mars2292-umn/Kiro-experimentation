import Tools.LinkCallRun
import Tools.WitnessFlow
open Aeneas Aeneas.Std Result

/-! # A closed instance of the run of a function (2026-12-22)

`mret_returns` (`Tools/LinkCallRun.lean`) supposes of every body that the
compiled check accepts it (`Body.Ok`) and that it is balanced at its exits
(`MBalanced`), and is about runs `MRet`. Here all three hold of the body
of `Tools/WitnessFlow.lean`, the one instruction `bx lr` at address 256:
`witness_body_ok`, `witness_balanced`, and `witness_mret`, a run of it
from a state with the IT state clear, whose exit is the `bx lr` executed
by the semantics; LR is 513 there, and the function has returned at 512
(`Returned`, the return's rule for bit 0, audit of 2026-12-22, M7).
`witness_returns` is the theorem applied to that run. The body makes no
call; `Tools/WitnessCall.lean` has a run of two functions with one.
Handwritten; no `sorry`. -/

namespace rsk_link

open LinkThumb FlowP

/-- The program of one function, the witness body. -/
def wProg : Unit → Body := fun _ =>
  { code := wCode, base := 256#u32, insns := wInsns.val, cond := wCond.val, noreturn := wNo,
    d := wD.val, frame := 0#u32 }

theorem witness_body_ok : ∀ f, (wProg f).Ok := fun _ => witness_FlowL

theorem witness_balanced : ∀ f, MBalanced (wProg f) := by
  intro f k h1 h2 instr hk _ _ _
  have k0 : k = 0 := by
    have : (wProg f).insns.length = 1 := rfl
    omega
  subst k0
  have : ((wProg f).d[0]!).val = 0 := rfl
  rw [this]
  exact Int.natCast_nonneg _

/-- A state at the body's first instruction, the IT state clear. -/
def wS : Arm.St :=
  { r := fun _ => 0#32, sp := 4096#32, lr := 513#32, pc := 256#32, psp := 0#32,
    n := false, z := false, c := false, v := false, it := 0#8, primask := false,
    faultmask := false, control := 0#32, ipsr := 0#32, s := fun _ => 0#32, fpscr := 0#32,
    mem := fun _ => 0#8, hfnmi := false, lspact := false, aspen := true }

theorem witness_mret : ∃ t, MRet wProg 8192 1 () wS t := by
  refine ⟨{ wS with pc := 512#32 }, rfl, 0, wS, { wS with pc := 513#32 }, .nil 0 wS,
    ⟨by decide, 18288#u32, 0#u32, .bx 14, w_halves,
      Or.inl ⟨rfl, rfl⟩, Or.inl ⟨14, rfl⟩, rfl, rfl, by decide⟩,
    { wS with pc := 512#32 }, Or.inl ⟨by decide, ?_⟩, Or.inl rfl⟩
  simp

theorem witness_returns : ∃ t, MRet wProg 8192 1 () wS t ∧ wS.sp.toNat ≤ t.sp.toNat := by
  obtain ⟨t, h⟩ := witness_mret
  exact ⟨t, h, mret_returns (by decide) witness_body_ok witness_balanced 1 () wS t h⟩

end rsk_link
