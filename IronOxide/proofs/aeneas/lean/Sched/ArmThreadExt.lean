import Sched.ArmThread

set_option linter.deprecated false

/-! # Armv7-M: the extended frame, a Job's first frame, the return's checks (2026-12-02)

What `Sched/ArmThread.lean` left out, on the same machine state.

- `thread_roundtrip_ext`: **an exception taken from a Job with a
  floating-point context (CONTROL.FPCA set: the extended frame, 26 words
  of which 25 are written) and the return to it give the Job its context
  back**, S0 to S15 with the rest, given that the handlers left PSP and
  the frame's first 24 words and that lazy state preservation is not
  active at the return (the Kernel configures eager stacking).
  `thread_frame_ext`, `thread_frame_words_ext`: where that frame is and
  what it holds.
- `tailchain_thread_ext`: **tail-chaining at a return to such a Job is the
  return followed by the entry**, S0 to S15 UNKNOWN after it.
- `first_frame_return`: **the frame the Kernel writes for the start of a
  Job is one the return accepts, and the return starts the Job** at its
  entry address, in Thread mode on the process stack, with the Job-end
  trampoline in LR.
- `Arm.excReturnChecked`: the return with the integrity checks of
  `ExceptionReturn` (B1.5.8): `retRefused` before the unstacking (the
  returning exception not active; a return to Thread mode when it is
  not the only active exception and CCR.NONBASETHRDENA is clear; another
  value of EXC_RETURN's low four bits) and `retMismatch` after it (the IPSR unstacked against the mode
  returned to). `checked_to`: a return the checks pass is the return
  without them. `thread_return_nested_invpc`,
  `handler_return_zero_ipsr_invpc`, `inactive_return_invpc`: the three
  refusals. `thread_roundtrip_checked`, `first_frame_checked`: **the
  round trip of a Job and the start of a Job pass the checks** when the
  exception returned from is the only active one.

What this is not. The checks were first written from the manual's
pseudocode as recalled, then compared with the text of DDI 0403E.b,
B1.5.8 (2026-12-02): one disagreement, corrected here (a return to
Handler mode was refused when the returning exception was the only
active one; the manual makes no such check). They are not in the
differential test against the emulators (`proofs/aeneas/diff`): a
transcription by hand, like the rest. How many exceptions are active is
an input (`RetIn`): `St` has no set of active exceptions, so that the
stubs' returns are made with the count the checks ask for is not proven
here (the interrupt controller's model, `Sched/Nvic.lean`, has the set;
the two are not joined). Not modelled still: the derived exceptions of
stacking and unstacking, lazy state preservation active at a return, the
return to a handler over an extended frame, FPSCR (not in `St`). That the
leaf of `WriteFrame` stores the eight words `first_frame_return` asks for
is read off `build_frame` (Kernel_Unsafe_Module). Handwritten; no
`sorry`. -/

namespace Stub
open Arm

/-- The frame of an entry from Thread mode on the process stack with
CONTROL.FPCA set: where it is (always 8-byte aligned), and whether it was
re-aligned. -/
theorem thread_frame_ext (x : ExcIn) (a : Arm.St) (hth : x.thread = true) (hsp : spselSet a = true)
    (hfp : fpcaSet a = true) (hal : a.psp.toNat % 4 = 0) (hroom : 108 ≤ a.psp.toNat) :
    ∃ q, (framePtr x a).toNat = 4 * q ∧ q % 2 = 0 ∧
      ((frameAlign x a = false ∧ a.psp.toNat = 4 * q + 104) ∨
       (frameAlign x a = true ∧ a.psp.toNat = 4 * q + 108)) := by
  have hlt := a.psp.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  have hsz : Arm.frameSize a = 104 := by unfold Arm.frameSize; rw [hfp]; rfl
  have hspi : spIn x a = a.psp := by unfold spIn; rw [hop]; rfl
  have e1 : (a.psp - BitVec.ofNat 32 104).toNat = a.psp.toNat - 104 :=
    toNat_sub_lit a.psp 104 (by omega)
  have hfa : forceAlign x a = true := by unfold forceAlign; rw [hfp]; rfl
  unfold framePtr frameAlign
  rw [hspi, hsz, e1, hfa]
  dsimp only
  simp only [↓reduceIte]
  rw [ofNat_toNat_lt _ (by omega)]
  by_cases h8 : a.psp.toNat / 4 % 2 = 1
  · exact ⟨(a.psp.toNat - 104) / 8 * 2, by omega, by omega, Or.inr ⟨by simp [h8], by omega⟩⟩
  · exact ⟨(a.psp.toNat - 104) / 8 * 2, by omega, by omega, Or.inl ⟨by simp [h8], by omega⟩⟩

/-- The first 24 words of that frame, read back: the eight of a basic
frame, then S0 to S15. -/
theorem thread_frame_words_ext (x : ExcIn) (a : Arm.St) (hfp : fpcaSet a = true) {q : Nat}
    (hq : (framePtr x a).toNat = 4 * q) (hqr : 4 * q + 104 < 4294967296) (k : Nat) (hk : k < 24) :
    rdw (excEntry x a).mem (framePtr x a + BitVec.ofNat 32 (4 * k)) =
      if k < 8 then
        [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
          BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
            x.xpsr.toNat % 512)][k]!
      else a.s (k - 8) := by
  have hwords : frameWords x a = [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
      BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
        x.xpsr.toNat % 512)] ++ ((List.range 16).map a.s ++ [x.fpscr]) := by
    unfold frameWords; rw [hfp]; simp
  have hmem : (excEntry x a).mem = wrws a.mem (framePtr x a) (frameWords x a) := by
    simp only [excEntry]
  have ha : (framePtr x a + BitVec.ofNat 32 (4 * k)).toNat = 4 * (q + k) := by
    rw [toNat_add_lit _ _ (by omega), hq]; omega
  rw [rdw_wv _ _ (q + k) ha, hmem, wv_wrws _ _ _ q hq (by rw [hwords]; simp; omega) _ (by omega),
    hwords]
  rw [if_pos ⟨by omega, by simp; omega⟩]
  have ek : q + k - q = k := by omega
  rw [ek]
  interval_cases k <;> simp [List.range_succ]

set_option maxHeartbeats 8000000 in
/-- **An exception taken from a Job with a floating-point context and the
return to it give the Job its context back.** The Job executes in Thread
mode on the process stack with CONTROL.FPCA set; an exception is taken
(`excEntry`: the extended frame); the handlers that run leave PSP and the
first 24 words of the frame as the entry left them, return with the
EXC_RETURN value the entry put in LR, and lazy state preservation is not
active at the return. Then the return gives back R0 to R3, R12, LR, the
PC, PSP (over the alignment word when there is one), the flags and IPSR
as in the basic case, **S0 to S15 as the Job had them**, with
CONTROL.SPSEL and CONTROL.FPCA set; S16 to S31, the other registers, the
main stack pointer and memory are what the handlers left. FPSCR is not in
the machine state: nothing is said of it. -/
theorem thread_roundtrip_ext (x : ExcIn) (a b : Arm.St) (hth : x.thread = true)
    (hsp : spselSet a = true) (hfp : fpcaSet a = true) (hal : a.psp.toNat % 4 = 0)
    (hroom : 108 ≤ a.psp.toNat)
    (hpc : b.pc = (excEntry x a).lr) (hpsp : b.psp = (excEntry x a).psp)
    (hl : b.lspact = false)
    (hmem : ∀ k, k < 24 → rdw b.mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) =
      rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k))) :
    ∃ c, excReturnThread x.stkalign b = some c ∧
      (∀ i, i ≤ 3 ∨ i = 12 → c.r i = a.r i) ∧ (∀ i, ¬ (i ≤ 3 ∨ i = 12) → c.r i = b.r i) ∧
      c.lr = a.lr ∧ c.pc = BitVec.ofNat 32 (x.ret.toNat / 2 * 2) ∧ c.psp = a.psp ∧
      c.sp = b.sp ∧ c.ipsr = BitVec.ofNat 32 (x.xpsr.toNat % 512) ∧
      c.n = decide (x.xpsr.toNat / 2147483648 % 2 = 1) ∧
      c.z = decide (x.xpsr.toNat / 1073741824 % 2 = 1) ∧
      c.c = decide (x.xpsr.toNat / 536870912 % 2 = 1) ∧
      c.v = decide (x.xpsr.toNat / 268435456 % 2 = 1) ∧
      spselSet c = true ∧ fpcaSet c = true ∧ c.mem = b.mem ∧
      (∀ i, i < 16 → c.s i = a.s i) ∧ (∀ i, ¬ i < 16 → c.s i = b.s i) ∧ c.lspact = false := by
  have hlt := a.psp.isLt
  have hxl := x.xpsr.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hqe, hcase⟩ := thread_frame_ext x a hth hsp hfp hal hroom
  have hqr : 4 * q + 104 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, h⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  have hlr : (excEntry x a).lr = 0xFFFFFFED#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  rw [hep] at hpsp hmem
  rw [hlr] at hpc
  have hw : ∀ k, k < 24 → rdw b.mem (b.psp + BitVec.ofNat 32 (4 * k)) =
      if k < 8 then
        [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
          BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
            x.xpsr.toNat % 512)][k]!
      else a.s (k - 8) := by
    intro k hk
    rw [hpsp, hmem k hk, thread_frame_words_ext x a hfp hq hqr k hk]
  have h0 := hw 0 (by omega); have h1 := hw 1 (by omega); have h2 := hw 2 (by omega)
  have h3 := hw 3 (by omega); have h4 := hw 4 (by omega); have h5 := hw 5 (by omega)
  have h6 := hw 6 (by omega); have h7 := hw 7 (by omega)
  simp only [List.getElem!_cons_zero, List.getElem!_cons_succ, show (0:Nat) < 8 by omega,
    show (1:Nat) < 8 by omega, show (2:Nat) < 8 by omega, show (3:Nat) < 8 by omega,
    show (4:Nat) < 8 by omega, show (5:Nat) < 8 by omega, show (6:Nat) < 8 by omega,
    show (7:Nat) < 8 by omega, if_true] at h0 h1 h2 h3 h4 h5 h6 h7
  have hx7 : (BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
      x.xpsr.toNat % 512)).toNat = x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
      x.xpsr.toNat % 512 := ofNat_toNat_lt _ (xpsr_word_lt _ hxl _)
  have hpcn : b.pc.toNat = 0xFFFFFFED := by rw [hpc]; rfl
  have hbal : b.psp.toNat % 4 = 0 := by rw [hpsp, hq]; omega
  have e104 : (b.psp + BitVec.ofNat 32 104).toNat = 4 * q + 104 := by
    rw [toNat_add_lit _ _ (by rw [hpsp, hq]; omega), hpsp, hq]
  unfold excReturnThread
  simp only [hpcn]
  simp (config := { decide := true }) only [↓reduceIte, hbal, hl]
  refine ⟨_, rfl, ?_, ?_, ?_, ?_, ?_, rfl, ?_, ?_, ?_, ?_, ?_, ?_, ?_, rfl, ?_, ?_, ?_⟩
  · intro i hi
    dsimp only
    rcases hi with hi | hi
    · interval_cases i <;> first | simpa using h0 | simpa using h1 | simpa using h2 | simpa using h3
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
    rcases hcase with ⟨hfa, hp⟩ | ⟨hfa, hp⟩
    · rw [hfa]
      rw [if_neg (fun h => by
        have h2 := h.2
        simp only [Bool.false_eq_true, if_false] at h2
        omega)]
      rw [BitVec.or_zero, e104, hp]
    · rw [hfa]
      rw [if_pos ⟨Or.inl trivial, by simp only [if_true]; omega⟩]
      rw [Arm.or4_toNat _ (by rw [e104]; omega), e104, hp]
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
    omega
  · unfold fpcaSet
    dsimp only
    rw [ofNat_toNat_lt _ (by omega)]
    simp
    omega
  · intro i hi
    dsimp only
    have h := hw (8 + i) (by omega)
    rw [if_neg (by omega), show 8 + i - 8 = i by omega] at h
    simp only [hi, true_and, if_true]
    exact h
  · intro i hi
    dsimp only
    simp only [hi, and_false, if_false]
  · rfl


/-! ## The first frame of a Job -/

set_option maxHeartbeats 4000000 in
/-- **The frame the Kernel writes for the start of a Job is one the
return accepts, and the return starts the Job.** The leaf of
`Action::WriteFrame` (`build_frame`) stores eight words at the frame
address: five zeros, the Job-end trampoline's address, the Task's entry
address with bit 0 clear, and an xPSR with only the Thumb bit. With PSP
at such a frame (a multiple of 4) and the
EXC_RETURN value 0xFFFFFFFD in the PC, `excReturnThread` returns: the PC
is the entry address, LR the trampoline, R0 to R3 and R12 zero, PSP above
the frame with no alignment word, IPSR zero (Thread mode), the flags and
ITSTATE clear, CONTROL.SPSEL set and CONTROL.FPCA clear. -/
theorem first_frame_return (stk : Bool) (b : Arm.St) (entry tramp : W)
    (hpc : b.pc = 0xFFFFFFFD#32) (hal : b.psp.toNat % 4 = 0) (hev : entry.toNat % 2 = 0)
    (hw : ∀ k, k < 8 → rdw b.mem (b.psp + BitVec.ofNat 32 (4 * k)) =
      [0#32, 0#32, 0#32, 0#32, 0#32, tramp, entry, 0x01000000#32][k]!) :
    ∃ c, excReturnThread stk b = some c ∧ c.pc = entry ∧ c.lr = tramp ∧
      (∀ i, i ≤ 3 ∨ i = 12 → c.r i = 0#32) ∧ c.psp = b.psp + 32#32 ∧ c.sp = b.sp ∧
      c.ipsr = 0#32 ∧ c.n = false ∧ c.z = false ∧ c.c = false ∧ c.v = false ∧ c.it = 0#8 ∧
      spselSet c = true ∧ fpcaSet c = false ∧ c.mem = b.mem := by
  have h0 := hw 0 (by omega); have h1 := hw 1 (by omega); have h2 := hw 2 (by omega)
  have h3 := hw 3 (by omega); have h4 := hw 4 (by omega); have h5 := hw 5 (by omega)
  have h6 := hw 6 (by omega); have h7 := hw 7 (by omega)
  simp only [List.getElem!_cons_zero, List.getElem!_cons_succ] at h0 h1 h2 h3 h4 h5 h6 h7
  have hx7 : (rdw b.mem (b.psp + BitVec.ofNat 32 (4 * 7))).toNat = 16777216 := by rw [h7]; rfl
  have hpcn : b.pc.toNat = 0xFFFFFFFD := by rw [hpc]; rfl
  unfold excReturnThread
  simp only [hpcn]
  simp (config := { decide := true }) only [↓reduceIte, false_and, false_or, hal]
  refine ⟨_, rfl, ?_, ?_, ?_, ?_, rfl, ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, rfl⟩
  · dsimp only
    rw [h6]
    apply BitVec.eq_of_toNat_eq
    rw [ofNat_toNat_lt _ (by have := entry.isLt; omega)]
    omega
  · exact h5
  · intro i hi
    dsimp only
    rcases hi with hi | hi
    · interval_cases i <;> first | simpa using h0 | simpa using h1 | simpa using h2 | simpa using h3
    · subst hi; simpa using h4
  · dsimp only
    rw [hx7]
    simp
  · dsimp only; rw [hx7]
  · dsimp only; rw [hx7]; rfl
  · dsimp only; rw [hx7]; rfl
  · dsimp only; rw [hx7]; rfl
  · dsimp only; rw [hx7]; rfl
  · dsimp only; rw [hx7]
  · unfold spselSet
    dsimp only
    rw [ofNat_toNat_lt _ (by omega)]
    simp
  · unfold fpcaSet
    dsimp only
    rw [ofNat_toNat_lt _ (by omega)]
    simp
    omega


/-! ## The integrity checks of an exception return -/

end Stub

namespace Arm

/-- What the integrity checks of an exception return read beside the
machine state of `St`: whether the exception whose number is in IPSR is
active, how many exceptions are active, and CCR.NONBASETHRDENA. -/
structure RetIn where
  active : Bool
  nested : Nat
  nonbase : Bool

/-- The result of an exception return with its checks: the state returned
to, a UsageFault with INVPC raised in its place, or a return this
transcription does not cover (an EXC_RETURN value or a frame pointer the
two functions refuse). -/
inductive Ret where
  | to (c : St)
  | invpc
  | other

/-- The checks made before the unstacking (B1.5.8, `ExceptionReturn`):
INVPC when the returning exception is not active; for a return to Thread
mode (EXC_RETURN bits 3 to 0 are 1001 or 1101) when it is not the only
active exception and CCR.NONBASETHRDENA is clear; for any value of the
four bits other than 0001, 1001 and 1101. A return to Handler mode (0001)
has no check on the count of active exceptions there (DDI 0403E.b,
B1-597); its check is `retMismatch`, after the unstacking. -/
def retRefused (i : RetIn) (a : St) : Bool :=
  !i.active ||
  (if a.pc.toNat % 16 = 1 then false
   else if a.pc.toNat % 16 = 9 ∨ a.pc.toNat % 16 = 13 then decide (i.nested ≠ 1) && !i.nonbase
   else true)

/-- The check made after the unstacking: INVPC when the IPSR unstacked
does not fit the mode returned to (zero on a return to Handler mode,
non-zero on a return to Thread mode). -/
def retMismatch (a c : St) : Bool :=
  if a.pc.toNat % 16 = 1 then decide (c.ipsr.toNat % 512 = 0)
  else decide (c.ipsr.toNat % 512 ≠ 0)

/-- The exception return with its integrity checks, over `excReturnHandler`
(`Sched/ArmExc.lean`) and `excReturnThread` (`Sched/ArmThread.lean`). -/
def excReturnChecked (i : RetIn) (stkalign : Bool) (a : St) : Ret :=
  if retRefused i a then .invpc
  else
    match (if a.pc.toNat % 16 = 1 then excReturnHandler stkalign a
           else excReturnThread stkalign a) with
    | none => .other
    | some c => if retMismatch a c then .invpc else .to c

/-- **A return the checks pass is the return without them.** -/
theorem checked_to {i : RetIn} {stk : Bool} {a c : St} (h : excReturnChecked i stk a = .to c) :
    (a.pc.toNat % 16 = 1 ∧ excReturnHandler stk a = some c ∧ c.ipsr.toNat % 512 ≠ 0 ∧
      i.active = true) ∨
    (a.pc.toNat % 16 ≠ 1 ∧ excReturnThread stk a = some c ∧ c.ipsr.toNat % 512 = 0 ∧
      i.active = true ∧ (i.nested = 1 ∨ i.nonbase = true)) := by
  unfold excReturnChecked at h
  split at h
  · cases h
  rename_i hr
  split at h
  · cases h
  rename_i c' hc
  split at h
  · cases h
  rename_i hm
  injection h with h
  subst h
  unfold retRefused at hr
  unfold retMismatch at hm
  by_cases h1 : a.pc.toNat % 16 = 1
  · rw [if_pos h1] at hc hm
    simp only [h1, if_true, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq, not_or,
      Bool.not_eq_false] at hr hm
    exact Or.inl ⟨h1, hc, hm, hr.1⟩
  · rw [if_neg h1] at hc hm
    simp only [h1, if_false, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq, not_or,
      Bool.not_eq_false, ne_eq, Decidable.not_not] at hr hm
    refine Or.inr ⟨h1, hc, hm, hr.1, ?_⟩
    have h2 := hr.2
    split at h2
    · simp only [Bool.and_eq_true, decide_eq_true_eq, Bool.not_eq_true', not_and,
        Bool.not_eq_false] at h2
      by_cases hn : i.nested = 1
      · exact Or.inl hn
      · exact Or.inr (h2 hn)
    · exact absurd rfl h2

/-- **A return to Thread mode while another exception is active raises
INVPC** (with CCR.NONBASETHRDENA clear, as the boot leaves it): the fault
of an exception return made with a handler still nested beneath. -/
theorem thread_return_nested_invpc (i : RetIn) (stk : Bool) (a : St)
    (hpc : a.pc.toNat % 16 = 9 ∨ a.pc.toNat % 16 = 13) (hn : i.nested ≠ 1)
    (hb : i.nonbase = false) : excReturnChecked i stk a = .invpc := by
  unfold excReturnChecked retRefused
  have h1 : ¬ a.pc.toNat % 16 = 1 := by omega
  simp [h1, hpc, hn, hb]

/-- **A return to Handler mode whose unstacked IPSR is zero raises
INVPC**: the one refusal of a return to Handler mode from an active
exception. The count of active exceptions is not read. -/
theorem handler_return_zero_ipsr_invpc (i : RetIn) (stk : Bool) (a c : St)
    (hpc : a.pc.toNat % 16 = 1) (hr : excReturnHandler stk a = some c)
    (hip : c.ipsr.toNat % 512 = 0) : excReturnChecked i stk a = .invpc := by
  unfold excReturnChecked retRefused retMismatch
  cases hact : i.active <;> simp [hpc, hr, hip]

/-- **A return from an exception that is not active raises INVPC.** -/
theorem inactive_return_invpc (i : RetIn) (stk : Bool) (a : St) (hi : i.active = false) :
    excReturnChecked i stk a = .invpc := by
  unfold excReturnChecked retRefused
  simp [hi]

/-- A return to Thread mode that the unchecked function makes passes the
checks when the returning exception is the only active one and the IPSR
unstacked is zero. -/
theorem thread_return_checked {i : RetIn} {stk : Bool} {a c : St}
    (hpc : a.pc.toNat % 16 = 9 ∨ a.pc.toNat % 16 = 13) (hr : excReturnThread stk a = some c)
    (ha : i.active = true) (hn : i.nested = 1) (hip : c.ipsr.toNat % 512 = 0) :
    excReturnChecked i stk a = .to c := by
  unfold excReturnChecked retRefused retMismatch
  have h1 : ¬ a.pc.toNat % 16 = 1 := by omega
  simp [h1, hpc, hn, ha, hr, hip]

/-- A return to Handler mode that the unchecked function makes passes the
checks when the IPSR unstacked is not zero, whatever the count of active
exceptions (the manual reads that count for a return to Thread mode
only). -/
theorem handler_return_checked {i : RetIn} {stk : Bool} {a c : St}
    (hpc : a.pc.toNat % 16 = 1) (hr : excReturnHandler stk a = some c)
    (ha : i.active = true) (hip : c.ipsr.toNat % 512 ≠ 0) :
    excReturnChecked i stk a = .to c := by
  unfold excReturnChecked retRefused retMismatch
  simp [hpc, ha, hr, hip]

end Arm

namespace Stub
open Arm

/-- **The round trip of a Job passes the checks**: an exception taken
from a Job in Thread mode (the xPSR stacked has IPSR zero) and returned
from when it is the only active exception. -/
theorem thread_roundtrip_checked (i : RetIn) (x : ExcIn) (a b : Arm.St) (hth : x.thread = true)
    (hsp : spselSet a = true) (hfp : fpcaSet a = false) (hal : a.psp.toNat % 4 = 0)
    (hroom : 36 ≤ a.psp.toNat)
    (hpc : b.pc = (excEntry x a).lr) (hpsp : b.psp = (excEntry x a).psp)
    (hmem : ∀ k, k < 8 → rdw b.mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) =
      rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)))
    (ha : i.active = true) (hn : i.nested = 1) (hx : x.xpsr.toNat % 512 = 0) :
    ∃ c, excReturnChecked i x.stkalign b = .to c ∧ excReturnThread x.stkalign b = some c := by
  obtain ⟨c, hc, _, _, _, _, _, _, hip, _⟩ :=
    thread_roundtrip x a b hth hsp hfp hal hroom hpc hpsp hmem
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  have hlr : (excEntry x a).lr = 0xFFFFFFFD#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  have hpcn : b.pc.toNat = 0xFFFFFFFD := by rw [hpc, hlr]; rfl
  refine ⟨c, thread_return_checked (Or.inr (by rw [hpcn])) hc ha hn ?_, hc⟩
  rw [hip, hx]
  rfl

/-- **The start of a Job passes the checks** when the dispatch's
exception is the only active one. -/
theorem first_frame_checked (i : RetIn) (stk : Bool) (b : Arm.St) (entry tramp : W)
    (hpc : b.pc = 0xFFFFFFFD#32) (hal : b.psp.toNat % 4 = 0) (hev : entry.toNat % 2 = 0)
    (hw : ∀ k, k < 8 → rdw b.mem (b.psp + BitVec.ofNat 32 (4 * k)) =
      [0#32, 0#32, 0#32, 0#32, 0#32, tramp, entry, 0x01000000#32][k]!)
    (ha : i.active = true) (hn : i.nested = 1) :
    ∃ c, excReturnChecked i stk b = .to c ∧ c.pc = entry ∧ c.ipsr = 0#32 := by
  obtain ⟨c, hc, hp, _, _, _, _, hip, _⟩ := first_frame_return stk b entry tramp hpc hal hev hw
  have hpcn : b.pc.toNat = 0xFFFFFFFD := by rw [hpc]; rfl
  exact ⟨c, thread_return_checked (Or.inr (by rw [hpcn])) hc ha hn (by rw [hip]; rfl), hp, hip⟩


/-! ## Tail-chaining over an extended frame -/

set_option maxHeartbeats 16000000 in
/-- **Tail-chaining at a return to a Job with a floating-point context is
the return followed by the entry**: `tailchain_thread` for an extended
frame on the process stack (EXC_RETURN 0xFFFFFFED), lazy state
preservation not active. The entry taken from the state the return gives,
with the return address, the xPSR and the FPSCR the frame held, is the
state of `tailChain` with S0 to S15 UNKNOWN (the return loads them from
the frame and the entry leaves them UNKNOWN once it has stacked them
again): the 25 words of the frame are stacked again where they were with
the values they had. Premises: the frame is one an entry stacks (its
return address even, at a multiple of 8). -/
theorem tailchain_thread_ext (x : ExcIn) (a b : Arm.St) (stk : Bool)
    (h : excReturnThread stk a = some b) (hpc : a.pc = 0xFFFFFFED#32) (hth : x.thread = true)
    (hl : a.lspact = false)
    (hret : x.ret = b.pc) (hxp : x.xpsr = rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7)))
    (hfps : x.fpscr = rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 24)))
    (hroom : a.psp.toNat + 108 < 4294967296)
    (hev : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).toNat % 2 = 0)
    (hfr : a.psp.toNat % 8 = 0) :
    excEntry x b = { tailChain x a with
      s := fun i => if i < 16 then x.unk.s i else a.s i, fpscr := x.unk.fpscr } := by
  have hpcn : a.pc.toNat = 0xFFFFFFED := by rw [hpc]; rfl
  unfold excReturnThread at h
  simp only [hpcn] at h
  simp (config := { decide := true }) only [↓reduceIte, hl] at h
  split at h
  · exact absurd h (by simp)
  have hb := (Option.some.inj h).symm
  have hbc : b.control = BitVec.ofNat 32 (a.control.toNat % 2 + 2 + 4) := by rw [hb]
  have hss : spselSet b = true := by
    unfold spselSet; rw [hbc, ofNat_toNat_lt _ (by omega)]; simp; omega
  have hfs : fpcaSet b = true := by
    unfold fpcaSet; rw [hbc, ofNat_toNat_lt _ (by omega)]; simp; omega
  have hbs : b.psp = (a.psp + 104#32) ||| (if (True ∨ stk = true) ∧ (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1 then 4#32 else 0#32) := by rw [hb]
  have hbm : b.mem = a.mem := by rw [hb]
  have hbl : b.lspact = false := by rw [hb]
  have hbS : ∀ i, i < 16 → b.s i = rdw a.mem (a.psp + BitVec.ofNat 32 (4 * (8 + i))) := by
    intro i hi; rw [hb]; simp [hi]
  have hbS' : ∀ i, ¬ i < 16 → b.s i = a.s i := by
    intro i hi; rw [hb]; simp [hi]
  have hop : onPsp x b = true := by unfold onPsp; rw [hth, hss]; rfl
  have hsz : Arm.frameSize b = 104 := by unfold Arm.frameSize; rw [hfs]; rfl
  have hspi : spIn x b = b.psp := by unfold spIn; rw [hop]; rfl
  have hfa : forceAlign x b = true := by unfold forceAlign; rw [hfs]; rfl
  have e104 : (a.psp + 104#32).toNat = a.psp.toNat + 104 := toNat_add_lit a.psp 104 (by omega)
  have hkey : framePtr x b = a.psp ∧
      frameAlign x b = decide ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1) := by
    unfold framePtr frameAlign
    rw [hspi, hsz, hfa, hbs]
    by_cases h9 : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
    · have es : ((a.psp + 104#32) ||| 4#32).toNat = a.psp.toNat + 108 := by
        rw [Arm.or4_toNat _ (by rw [e104]; omega), e104]; omega
      simp only [true_or, true_and, h9, Bool.true_and, decide_true, ↓reduceIte]
      refine ⟨?_, by rw [es]; first | (simp; done) | (simp; omega)⟩
      apply BitVec.eq_of_toNat_eq
      rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 104 (by rw [es]; omega)]; omega),
        toNat_sub_lit _ 104 (by rw [es]; omega), es]
      omega
    · simp only [true_or, true_and, h9, BitVec.or_zero, Bool.true_and, decide_false, ↓reduceIte]
      refine ⟨?_, by rw [e104]; first | (simp; done) | (simp; omega)⟩
      apply BitVec.eq_of_toNat_eq
      rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 104 (by rw [e104]; omega)]; omega),
        toNat_sub_lit _ 104 (by rw [e104]; omega), e104]
      omega
  obtain ⟨hfp', hfal⟩ := hkey
  have hw7 := (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).isLt
  have hw6 := (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).isLt
  have e6 : BitVec.ofNat 32 ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).toNat / 2 * 2) =
      rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6)) := by
    apply BitVec.eq_of_toNat_eq
    rw [ofNat_toNat_lt _ (by omega)]
    exact Nat.div_mul_cancel (Nat.dvd_of_mod_eq_zero hev)
  have e7 : BitVec.ofNat 32 ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 1024 * 1024 +
      (if decide ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1) = true
        then 512 else 0) +
      (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat % 512) =
      rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7)) := by
    apply BitVec.eq_of_toNat_eq
    rw [ofNat_toNat_lt _ (xpsr_word_lt _ hw7 _)]
    by_cases c : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
    · simp only [c, decide_true, if_true]; omega
    · simp only [c, decide_false, Bool.false_eq_true, if_false]; omega
  have hmem : wrws b.mem (framePtr x b) (frameWords x b) = a.mem := by
    have hwords : frameWords x b = (List.range 25).map
        (fun k => rdw a.mem (a.psp + BitVec.ofNat 32 (4 * k))) := by
      have hr : b.r = fun i =>
          if i = 0 then rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 0))
          else if i = 1 then rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 1))
          else if i = 2 then rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 2))
          else if i = 3 then rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 3))
          else if i = 12 then rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 4)) else a.r i := by rw [hb]
      have hblr : b.lr = rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 5)) := by rw [hb]
      have hbpc : b.pc = BitVec.ofNat 32 ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).toNat / 2 * 2) := by
        rw [hb]
      have hS : (List.range 16).map b.s = (List.range 16).map
          (fun i => rdw a.mem (a.psp + BitVec.ofNat 32 (4 * (8 + i)))) := by
        apply List.map_congr_left
        intro i hi
        exact hbS i (List.mem_range.mp hi)
      unfold frameWords
      rw [hfs, hret, hxp, hfal, hfps, hS, hr, hblr, hbpc, e6, e7]
      simp [List.range_succ]
    rw [hwords, hfp', hbm]
    exact wrws_rdw_self 25 a.mem a.psp (by omega)
  have hlr : excReturn x b = a.pc := by
    unfold excReturn
    rw [hfs, hth, hop, hpc]
    rfl
  apply st_eq
  all_goals simp only [excEntry, tailChain, hop, if_true, hfs, true_and]
  all_goals first
    | exact hfp'
    | rw [hbl, hl]
    | exact hlr
    | exact hmem
    | (rw [hb]; done)
    | (rw [hbc, ofNat_toNat_lt _ (by omega)]; congr 1; omega)
    | (funext i
       by_cases hi : i < 16
       · rw [if_pos hi, if_pos hi]
       · rw [if_neg hi, if_neg hi]; exact hbS' i hi)
    | (funext i
       by_cases hi : i ≤ 3 ∨ i = 12
       · rw [if_pos hi, if_pos hi]
       · rw [if_neg hi, if_neg hi, hb]
         simp only [show i ≠ 0 by omega, show i ≠ 1 by omega, show i ≠ 2 by omega,
           show i ≠ 3 by omega, show i ≠ 12 by omega, if_false])

end Stub
