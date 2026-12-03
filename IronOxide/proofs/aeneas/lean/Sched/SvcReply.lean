import Sched.ArmThread

set_option linter.deprecated false

/-! # A supervisor call of a Job on the exception model (2026-12-02)

The Partition API's ten call specifications (`k_lock` to `k_read` in
`crates/rsk/src/lib.rs`) are trusted: each says a call issued the
supervisor call with its register values and returned what the Kernel's
handler left in the reply word. That is the join of three things proven
apart: the exception model, the stub and the handler. This file proves
the exception model's part, on the machine state of `Sched/Arm.lean`.

- `svc_request_words`: **the frame the handler is given holds the Job's
  request words**: after the entry from a Job, the four words at PSP are
  the Job's R0 to R3 as they were at the call. (`svc_stub`,
  `Sched/StubModel.lean`, and the stubs' machine code, `Sched/StubPaths.lean`:
  the stub hands the Rust half that PSP.)
- `svc_reply_roundtrip`: **the Job resumes with R0 the first word of its
  frame as the handler left it, and with the rest of its context back**:
  R1 to R3, R12, LR, the return address, PSP, the flags and IPSR, given
  that the handlers left PSP and the frame's other seven words as the
  entry left them and returned with the entry's EXC_RETURN value.
  `thread_roundtrip` with the first word free: the reply word.

What this is not. It is not composed with the stub's run or with
`svc_core`: that the handler reads the request from this frame and writes
only its first word is `svc_served` (Verus) and the entry cores' frame
leaves, which have no model on this machine state (trusted leaves). So
the ten call specifications stay trusted as one statement; this removes
from them what the exception entry and return do. For a Job with
CONTROL.FPCA clear (a basic frame). Handwritten; no `sorry`. -/

namespace Stub
open Arm

/-- **The frame the handler is given holds the Job's request words.** -/
theorem svc_request_words (x : ExcIn) (a : Arm.St) (hth : x.thread = true)
    (hsp : spselSet a = true) (hfp : fpcaSet a = false) (hal : a.psp.toNat % 4 = 0)
    (hroom : 36 ≤ a.psp.toNat) (k : Nat) (hk : k < 4) :
    rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) = a.r k := by
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hcase⟩ := thread_frame x a hth hsp hfp hal hroom
  have hlt := a.psp.isLt
  have hqr : 4 * q + 32 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, _, h, _⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  rw [hep, thread_frame_words x a hfp hq hqr k (by omega)]
  interval_cases k <;> rfl

set_option maxHeartbeats 4000000 in
/-- **The Job resumes with R0 the first word of its frame as the handler
left it, and with the rest of its context back.** -/
theorem svc_reply_roundtrip (x : ExcIn) (a b : Arm.St) (hth : x.thread = true)
    (hsp : spselSet a = true) (hfp : fpcaSet a = false) (hal : a.psp.toNat % 4 = 0)
    (hroom : 36 ≤ a.psp.toNat)
    (hpc : b.pc = (excEntry x a).lr) (hpsp : b.psp = (excEntry x a).psp)
    (hmem : ∀ k, 1 ≤ k → k < 8 → rdw b.mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) =
      rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k))) :
    ∃ c, excReturnThread x.stkalign b = some c ∧
      c.r 0 = rdw b.mem (excEntry x a).psp ∧
      (∀ i, (1 ≤ i ∧ i ≤ 3) ∨ i = 12 → c.r i = a.r i) ∧ (∀ i, ¬ (i ≤ 3 ∨ i = 12) → c.r i = b.r i) ∧
      c.lr = a.lr ∧ c.pc = BitVec.ofNat 32 (x.ret.toNat / 2 * 2) ∧ c.psp = a.psp ∧
      c.sp = b.sp ∧ c.ipsr = BitVec.ofNat 32 (x.xpsr.toNat % 512) ∧
      c.n = decide (x.xpsr.toNat / 2147483648 % 2 = 1) ∧
      c.z = decide (x.xpsr.toNat / 1073741824 % 2 = 1) ∧
      c.c = decide (x.xpsr.toNat / 536870912 % 2 = 1) ∧
      c.v = decide (x.xpsr.toNat / 268435456 % 2 = 1) ∧
      spselSet c = true ∧ fpcaSet c = false ∧ c.mem = b.mem ∧ c.s = b.s := by
  have hlt := a.psp.isLt
  have hxl := x.xpsr.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hcase⟩ := thread_frame x a hth hsp hfp hal hroom
  have hqr : 4 * q + 32 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, _, h, _⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  have hlr : (excEntry x a).lr = 0xFFFFFFFD#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  rw [hep] at hpsp hmem
  rw [hlr] at hpc
  have hw : ∀ k, 1 ≤ k → k < 8 → rdw b.mem (b.psp + BitVec.ofNat 32 (4 * k)) =
      [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
        BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
          x.xpsr.toNat % 512)][k]! := by
    intro k hk1 hk
    rw [hpsp, hmem k hk1 hk, thread_frame_words x a hfp hq hqr k hk]
  have h1 := hw 1 (by omega) (by omega); have h2 := hw 2 (by omega) (by omega)
  have h3 := hw 3 (by omega) (by omega); have h4 := hw 4 (by omega) (by omega)
  have h5 := hw 5 (by omega) (by omega); have h6 := hw 6 (by omega) (by omega)
  have h7 := hw 7 (by omega) (by omega)
  simp only [List.getElem!_cons_zero, List.getElem!_cons_succ] at h1 h2 h3 h4 h5 h6 h7
  have hx7 : (BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
      x.xpsr.toNat % 512)).toNat = x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
      x.xpsr.toNat % 512 := ofNat_toNat_lt _ (xpsr_word_lt _ hxl _)
  have hpcn : b.pc.toNat = 0xFFFFFFFD := by rw [hpc]; rfl
  have hbal : b.psp.toNat % 4 = 0 := by rw [hpsp, hq]; omega
  have e32 : (b.psp + BitVec.ofNat 32 32).toNat = 4 * q + 32 := by
    rw [toNat_add_lit _ _ (by rw [hpsp, hq]; omega), hpsp, hq]
  unfold excReturnThread
  simp only [hpcn]
  simp (config := { decide := true }) only [↓reduceIte, false_and, false_or, hbal]
  refine ⟨_, rfl, ?_, ?_, ?_, ?_, ?_, ?_, rfl, ?_, ?_, ?_, ?_, ?_, ?_, ?_, rfl, rfl⟩
  · dsimp only
    rw [hep, ← hpsp]
    simp
  · intro i hi
    dsimp only
    rcases hi with ⟨hi1, hi3⟩ | hi
    · interval_cases i <;> first | simpa using h1 | simpa using h2 | simpa using h3
    · subst hi; simpa using h4
  · intro i hi
    dsimp only
    simp only [show i ≠ 0 by omega, show i ≠ 1 by omega, show i ≠ 2 by omega,
      show i ≠ 3 by omega, show i ≠ 12 by omega, if_false]
  · exact h5
  · dsimp only; rw [h6]
  · dsimp only
    rw [h7, hx7]
    apply BitVec.eq_of_toNat_eq
    rcases hcase with ⟨hfa, hp⟩ | ⟨hfa, hst, hp, hev⟩
    · rw [hfa]
      have : ¬ (x.stkalign = true ∧ (x.xpsr.toNat / 1024 * 1024 + (if false = true then 512 else 0) +
          x.xpsr.toNat % 512) / 512 % 2 = 1) := by
        simp only [Bool.false_eq_true, if_false]; omega
      rw [if_neg this, BitVec.or_zero, e32, hp]
    · rw [hfa]
      have : (x.stkalign = true ∧ (x.xpsr.toNat / 1024 * 1024 + (if true = true then 512 else 0) +
          x.xpsr.toNat % 512) / 512 % 2 = 1) := by
        simp only [if_true]; exact ⟨hst, by omega⟩
      rw [if_pos this, Arm.or4_toNat _ (by rw [e32]; omega), e32, hp]
      omega
  · dsimp only; rw [h7, hx7]; congr 1; split <;> omega
  · dsimp only; rw [h7, hx7]; congr 1; apply propext; split <;> omega
  · dsimp only; rw [h7, hx7]; congr 1; apply propext; split <;> omega
  · dsimp only; rw [h7, hx7]; congr 1; apply propext; split <;> omega
  · dsimp only; rw [h7, hx7]; congr 1; apply propext; split <;> omega
  · unfold spselSet
    dsimp only
    rw [ofNat_toNat_lt _ (by omega)]
    simp
  · unfold fpcaSet
    dsimp only
    rw [ofNat_toNat_lt _ (by omega)]
    simp
    omega

end Stub
