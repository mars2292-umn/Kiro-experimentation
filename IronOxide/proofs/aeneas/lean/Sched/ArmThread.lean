import Sched.StubExc

set_option linter.deprecated false

/-! # Armv7-M: the return to Thread mode, late arrival, tail-chaining (2026-12-01)

`Sched/ArmExc.lean` wrote the exception entry and the return to a handler
and left out the returns to Thread mode, late arrival and tail-chaining.
They are written here on the same machine state (a state in Thread mode is
one with IPSR zero; with CONTROL.SPSEL set its stack pointer is `psp`), and
what the Kernel takes of them is proven.

- `excReturnThread` (B1.5.8): the return with EXC_RETURN 0xFFFFFFFD or
  0xFFFFFFF9 (a basic frame on the process or the main stack), 0xFFFFFFED
  or 0xFFFFFFE9 (an extended frame).
- `thread_roundtrip`: **an exception taken from a Job and the return to it
  give the Job its context back**: R0 to R3, R12, LR, the PC, PSP (over
  the alignment word when there is one), the flags and IPSR, with
  CONTROL.SPSEL set, given that the handlers left PSP and the frame's
  eight words as the entry left them. For a Job with CONTROL.FPCA clear
  (a basic frame).
- `late_arrival` (B1.5.11): the frame, the stack pointers, LR and the
  registers an entry leaves do not depend on which exception is taken.
- `tailChain` (B1.5.12), `tailchain_handler`, `tailchain_thread`:
  **tail-chaining is the return followed by the entry**: the entry taken
  from the state the return gives, with the return address and xPSR of
  the frame returned over, is the state with the frame left in place, LR
  the EXC_RETURN value returned with, and the pending exception entered.
  For a return to a handler and for a return to a Job, with a basic frame.
  `ArmExc.lean` said the manual says so and did not prove it.

Not here: the round trip and tail-chaining over an extended frame (a Job
with CONTROL.FPCA set; the definition has it, the theorems do not); the
integrity checks of an exception return; derived exceptions; that the
frame the Kernel writes for the start of a Job (`WriteFrame`, a leaf) is
one `excReturnThread` accepts; and instructions executed in Thread mode
(the Applications' code). `tailChain` is written from the manual's
description, which gives no pseudocode for it; the theorems compare it
with `excEntry` after the return, which are transcriptions of the
pseudocode. Since 2026-12-02 the extended frame's round trip and
tail-chaining, the Job's first frame and the integrity checks are in
`Sched/ArmThreadExt.lean`. Handwritten; no `sorry`. -/

namespace Arm

/-- The exception return to Thread mode (B1.5.8, `ExceptionReturn` and
`PopStack`), with EXC_RETURN in the PC after `bx`: 0xFFFFFFFD (the frame
on the process stack) or 0xFFFFFFF9 (on the main stack), and 0xFFFFFFED or
0xFFFFFFE9 for an extended frame. No result for another value or an
unaligned frame pointer. R0 to R3, R12, LR and the PC come back from the
frame, the flags, ITSTATE and IPSR from the stacked xPSR; with an extended
frame S0 to S15 come back unless lazy state preservation is active, which
the return ends; the stack pointer the frame was on rises over the frame
and its alignment word (always for an extended frame, under CCR.STKALIGN
for a basic one); CONTROL.SPSEL is EXC_RETURN bit 2 and CONTROL.FPCA the
complement of bit 4; FAULTMASK is cleared unless the exception returned
from is the NMI. -/
def excReturnThread (stkalign : Bool) (a : St) : Option St :=
  let e := a.pc.toNat
  if ¬ (e = 0xFFFFFFFD ∨ e = 0xFFFFFFF9 ∨ e = 0xFFFFFFED ∨ e = 0xFFFFFFE9) then none
  else
    let onp : Bool := decide (e / 4 % 2 = 1)
    let ext : Bool := decide (e / 16 % 2 = 0)
    let fp := if onp then a.psp else a.sp
    if fp.toNat % 4 ≠ 0 then none
    else
      let w := fun (k : Nat) => rdw a.mem (fp + BitVec.ofNat 32 (4 * k))
      let xpsr := (w 7).toNat
      let nsp := (fp + BitVec.ofNat 32 (if ext then 104 else 32)) |||
        (if (ext ∨ stkalign) ∧ xpsr / 512 % 2 = 1 then 4#32 else 0#32)
      some { a with
        r := fun i =>
          if i = 0 then w 0 else if i = 1 then w 1 else if i = 2 then w 2 else if i = 3 then w 3
          else if i = 12 then w 4 else a.r i,
        lr := w 5,
        pc := BitVec.ofNat 32 ((w 6).toNat / 2 * 2),
        sp := if onp then a.sp else nsp,
        psp := if onp then nsp else a.psp,
        s := fun i => if ext ∧ a.lspact = false ∧ i < 16 then w (8 + i) else a.s i,
        -- `PopStack` (B1.5.8): FPSCR comes back with S0 to S15 (2026-12-10,
        -- when `St` got the register)
        fpscr := if ext ∧ a.lspact = false then w 24 else a.fpscr,
        lspact := if ext then false else a.lspact,
        n := decide (xpsr / 2147483648 % 2 = 1), z := decide (xpsr / 1073741824 % 2 = 1),
        c := decide (xpsr / 536870912 % 2 = 1), v := decide (xpsr / 268435456 % 2 = 1),
        it := BitVec.ofNat 8 ((xpsr / 1024 % 64) * 4 + xpsr / 33554432 % 4),
        ipsr := BitVec.ofNat 32 (xpsr % 512),
        control := BitVec.ofNat 32 (a.control.toNat % 2 + (if onp then 2 else 0) +
          (if ext then 4 else 0)),
        faultmask := if a.ipsr = 2#32 then a.faultmask else false }

end Arm

namespace Stub
open Arm

/-- The frame of an entry from Thread mode on the process stack with
CONTROL.FPCA clear: where it is, and whether it was re-aligned. -/
theorem thread_frame (x : ExcIn) (a : Arm.St) (hth : x.thread = true) (hsp : spselSet a = true)
    (hfp : fpcaSet a = false) (hal : a.psp.toNat % 4 = 0) (hroom : 36 ≤ a.psp.toNat) :
    ∃ q, (framePtr x a).toNat = 4 * q ∧
      ((frameAlign x a = false ∧ a.psp.toNat = 4 * q + 32) ∨
       (frameAlign x a = true ∧ x.stkalign = true ∧ a.psp.toNat = 4 * q + 36 ∧ q % 2 = 0)) := by
  have hlt := a.psp.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  have hsz : Arm.frameSize a = 32 := by unfold Arm.frameSize; rw [hfp]; rfl
  have hspi : spIn x a = a.psp := by unfold spIn; rw [hop]; rfl
  have e1 : (a.psp - BitVec.ofNat 32 32).toNat = a.psp.toNat - 32 :=
    toNat_sub_lit a.psp 32 (by omega)
  have hfa : forceAlign x a = x.stkalign := by unfold forceAlign; rw [hfp]; rfl
  unfold framePtr frameAlign
  rw [hspi, hsz, e1, hfa]
  dsimp only
  cases hs : x.stkalign
  · simp only [Bool.false_eq_true, ↓reduceIte]
    rw [ofNat_toNat_lt _ (by omega)]
    exact ⟨(a.psp.toNat - 32) / 4, by omega, Or.inl ⟨by simp, by omega⟩⟩
  · simp only [↓reduceIte]
    rw [ofNat_toNat_lt _ (by omega)]
    by_cases h8 : a.psp.toNat / 4 % 2 = 1
    · exact ⟨(a.psp.toNat - 32) / 8 * 2, by omega, Or.inr ⟨by simp [h8], trivial, by omega, by omega⟩⟩
    · exact ⟨(a.psp.toNat - 32) / 8 * 2, by omega, Or.inl ⟨by simp [h8], by omega⟩⟩

theorem xpsr_word_lt (n : Nat) (h : n < 4294967296) (f : Bool) :
    n / 1024 * 1024 + (if f then 512 else 0) + n % 512 < 4294967296 := by
  cases f <;> simp <;> omega

/-- The eight words of that frame, read back. -/
theorem thread_frame_words (x : ExcIn) (a : Arm.St) (hfp : fpcaSet a = false) {q : Nat}
    (hq : (framePtr x a).toNat = 4 * q) (hqr : 4 * q + 32 < 4294967296) (k : Nat) (hk : k < 8) :
    rdw (excEntry x a).mem (framePtr x a + BitVec.ofNat 32 (4 * k)) =
      [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
        BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
          x.xpsr.toNat % 512)][k]! := by
  have hwords : frameWords x a = [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
      BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
        x.xpsr.toNat % 512)] := by
    unfold frameWords; rw [hfp]; simp
  have hmem : (excEntry x a).mem = wrws a.mem (framePtr x a) (frameWords x a) := by
    simp only [excEntry]
  have ha : (framePtr x a + BitVec.ofNat 32 (4 * k)).toNat = 4 * (q + k) := by
    rw [toNat_add_lit _ _ (by omega), hq]; omega
  rw [rdw_wv _ _ (q + k) ha, hmem, wv_wrws _ _ _ q hq (by rw [hwords]; simp; omega) _ (by omega),
    hwords]
  rw [if_pos ⟨by omega, by simp; omega⟩]
  congr 1
  omega

set_option maxHeartbeats 4000000 in
/-- **An exception taken from a Job and the return to it give the Job its
context back.** A Job executes in Thread mode on the process stack with
CONTROL.FPCA clear; an exception is taken (`excEntry`); the handlers that
run leave PSP and the eight words of the frame as the entry left them and
return with the EXC_RETURN value the entry put in LR. Then the return
(`excReturnThread`) gives back R0 to R3, R12 and LR as they were, the PC
the return address stacked, PSP as it was (over the alignment word when
the frame was re-aligned), the flags and IPSR of the xPSR stacked, with
CONTROL.SPSEL set and CONTROL.FPCA clear; the other registers, the main
stack pointer and memory are what the handlers left. -/
theorem thread_roundtrip (x : ExcIn) (a b : Arm.St) (hth : x.thread = true)
    (hsp : spselSet a = true) (hfp : fpcaSet a = false) (hal : a.psp.toNat % 4 = 0)
    (hroom : 36 ≤ a.psp.toNat)
    (hpc : b.pc = (excEntry x a).lr) (hpsp : b.psp = (excEntry x a).psp)
    (hmem : ∀ k, k < 8 → rdw b.mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) =
      rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k))) :
    ∃ c, excReturnThread x.stkalign b = some c ∧
      (∀ i, i ≤ 3 ∨ i = 12 → c.r i = a.r i) ∧ (∀ i, ¬ (i ≤ 3 ∨ i = 12) → c.r i = b.r i) ∧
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
  have hw : ∀ k, k < 8 → rdw b.mem (b.psp + BitVec.ofNat 32 (4 * k)) =
      [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
        BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
          x.xpsr.toNat % 512)][k]! := by
    intro k hk
    rw [hpsp, hmem k hk, thread_frame_words x a hfp hq hqr k hk]
  have h0 := hw 0 (by omega); have h1 := hw 1 (by omega); have h2 := hw 2 (by omega)
  have h3 := hw 3 (by omega); have h4 := hw 4 (by omega); have h5 := hw 5 (by omega)
  have h6 := hw 6 (by omega); have h7 := hw 7 (by omega)
  simp only [List.getElem!_cons_zero, List.getElem!_cons_succ] at h0 h1 h2 h3 h4 h5 h6 h7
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
  refine ⟨_, rfl, ?_, ?_, ?_, ?_, ?_, rfl, ?_, ?_, ?_, ?_, ?_, ?_, ?_, rfl, rfl⟩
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

/-! ## Late arrival and tail-chaining -/

/-- **Late arrival** (B1.5.11): the frame an entry stacks, the stack
pointers, LR and every register do not depend on which exception is
taken; an entry whose exception is replaced by a later, higher-priority
one after the stacking differs in the handler's address, IPSR and whether
a HardFault or NMI is active, and in nothing else. -/
theorem late_arrival (x : ExcIn) (a : Arm.St) (vec num : W) (fatal : Bool) :
    excEntry { x with vec := vec, num := num, fatal := fatal } a =
      { excEntry x a with
        pc := BitVec.ofNat 32 (vec.toNat / 2 * 2), ipsr := num, hfnmi := a.hfnmi || fatal } := by
  simp only [excEntry, excReturn, onPsp, framePtr, spIn, forceAlign, frameWords, frameAlign]
  rfl

/-- A word stored where it was read leaves memory as it was. -/
theorem wrw_rdw_self (mem : W → BitVec 8) (p : W) (hp : p.toNat + 4 ≤ 4294967296) :
    wrw mem p (rdw mem p) = mem := by
  have e1 : (p + 1).toNat = p.toNat + 1 := toNat_add_lit p 1 (by omega)
  have e2 : (p + 2).toNat = p.toNat + 2 := toNat_add_lit p 2 (by omega)
  have e3 : (p + 3).toNat = p.toNat + 3 := toNat_add_lit p 3 (by omega)
  have b0 := (mem p).isLt
  have b1 := (mem (p + 1)).isLt
  have b2 := (mem (p + 2)).isLt
  have b3 := (mem (p + 3)).isLt
  have hv : (rdw mem p).toNat = (mem p).toNat + 256 * (mem (p + 1)).toNat +
      65536 * (mem (p + 2)).toNat + 16777216 * (mem (p + 3)).toNat := by
    unfold rdw
    exact ofNat_toNat_lt _ (by omega)
  funext y
  unfold wrw
  rw [hv]
  by_cases c0 : y = p
  · rw [if_pos c0, c0]; apply BitVec.eq_of_toNat_eq; rw [byte_ofNat]; omega
  · rw [if_neg c0]
    by_cases c1 : y = p + 1
    · rw [if_pos c1, c1]; apply BitVec.eq_of_toNat_eq; rw [byte_ofNat]; omega
    · rw [if_neg c1]
      by_cases c2 : y = p + 2
      · rw [if_pos c2, c2]; apply BitVec.eq_of_toNat_eq; rw [byte_ofNat]; omega
      · rw [if_neg c2]
        by_cases c3 : y = p + 3
        · rw [if_pos c3, c3]; apply BitVec.eq_of_toNat_eq; rw [byte_ofNat]; omega
        · rw [if_neg c3]

theorem st_eq (p q : Arm.St) (h1 : p.r = q.r) (h2 : p.sp = q.sp) (h3 : p.lr = q.lr)
    (h4 : p.pc = q.pc) (h5 : p.psp = q.psp) (h6 : p.n = q.n) (h7 : p.z = q.z) (h8 : p.c = q.c)
    (h9 : p.v = q.v) (h10 : p.it = q.it) (h11 : p.primask = q.primask)
    (h12 : p.faultmask = q.faultmask) (h13 : p.control = q.control) (h14 : p.ipsr = q.ipsr)
    (h15 : p.s = q.s) (h16 : p.mem = q.mem) (h17 : p.hfnmi = q.hfnmi)
    (h18 : p.lspact = q.lspact) (h19 : p.aspen = q.aspen) (h20 : p.fpscr = q.fpscr) : p = q := by
  cases p; cases q; simp_all

/-- Tail-chaining (B1.5.12) at an exception return made from the state `a`
(EXC_RETURN in the PC): the unstacking and the stacking are skipped. The
frame returned over stays where it is, with the stack pointers; LR is the
EXC_RETURN value returned with; the exception returned from is
deactivated (FAULTMASK cleared unless it is the NMI) and the pending
exception entered: its number in IPSR, its vector in the PC, ITSTATE,
CONTROL.FPCA and CONTROL.SPSEL cleared, R0 to R3, R12 and the flags
UNKNOWN. Written from the manual's description; the manual gives no
pseudocode for it. -/
def tailChain (x : ExcIn) (a : Arm.St) : Arm.St :=
  { a with
    r := fun i => if i ≤ 3 ∨ i = 12 then x.unk.r i else a.r i,
    lr := a.pc,
    pc := BitVec.ofNat 32 (x.vec.toNat / 2 * 2),
    n := x.unk.n, z := x.unk.z, c := x.unk.c, v := x.unk.v,
    it := 0#8,
    control := BitVec.ofNat 32 (a.control.toNat % 2),
    ipsr := x.num,
    faultmask := if a.ipsr = 2#32 then a.faultmask else false,
    hfnmi := a.hfnmi || x.fatal }

/-- Words stored where they were read leave memory as it was. -/
theorem wrws_rdw_self : ∀ (n : Nat) (mem : W → BitVec 8) (p : W), p.toNat + 4 * n < 4294967296 →
    wrws mem p ((List.range n).map (fun k => rdw mem (p + BitVec.ofNat 32 (4 * k)))) = mem := by
  intro n
  induction n with
  | zero => intro mem p _; rfl
  | succ n ih =>
    intro mem p hp
    rw [List.range_succ_eq_map, List.map_cons, List.map_map]
    simp only [wrws]
    have e0 : p + BitVec.ofNat 32 (4 * 0) = p := by simp
    rw [e0, wrw_rdw_self mem p (by omega)]
    have e4 : (p + 4).toNat = p.toNat + 4 := toNat_add_lit p 4 (by omega)
    have hf : ((fun k => rdw mem (p + BitVec.ofNat 32 (4 * k))) ∘ Nat.succ) =
        (fun k => rdw mem (p + 4 + BitVec.ofNat 32 (4 * k))) := by
      funext k
      show rdw mem (p + BitVec.ofNat 32 (4 * (k + 1))) = _
      congr 1
      rw [show 4 * (k + 1) = 4 + 4 * k by omega, BitVec.ofNat_add, ← BitVec.add_assoc]
      rfl
    rw [hf]
    exact ih mem (p + 4) (by omega)

set_option maxHeartbeats 4000000 in
/-- **Tail-chaining at a return to a handler is the return followed by the
entry.** A handler returns to the handler it preempted (`excReturnHandler`:
a basic frame on the main stack) and an exception is pending: taking it
from the state the return gives, with the return address and the xPSR the
frame held, leaves the machine in the state of `tailChain`. The frame is
stacked again where it was with the words it had, the stack pointer and
LR are those before the return. Premises: the frame is one an entry
stacks (its return address even; under CCR.STKALIGN at a multiple of 8,
without it bit 9 of its xPSR clear). -/
theorem tailchain_handler (x : ExcIn) (a b : Arm.St) (stk : Bool)
    (h : excReturnHandler stk a = some b) (hth : x.thread = false) (hstk : x.stkalign = stk)
    (hret : x.ret = b.pc) (hxp : x.xpsr = rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7)))
    (hroom : a.sp.toNat + 36 < 4294967296)
    (hev : (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 6))).toNat % 2 = 0)
    (hfr : (stk = true → a.sp.toNat % 8 = 0) ∧
      (stk = false → (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 0)) :
    excEntry x b = tailChain x a := by
  unfold excReturnHandler at h
  split at h
  · exact absurd h (by simp)
  rename_i hc
  have hpc : a.pc = 0xFFFFFFF1#32 := by by_contra c; exact hc (Or.inl c)
  have hal : a.sp.toNat % 4 = 0 := by by_contra c; exact hc (Or.inr c)
  have hb := (Option.some.inj h).symm
  have hbc : b.control = BitVec.ofNat 32 (a.control.toNat % 4) := by rw [hb]
  have hbs : b.sp = (a.sp + 32#32) ||| (if stk ∧ (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1 then 4#32 else 0#32) := by rw [hb]
  have hbm : b.mem = a.mem := by rw [hb]
  have hfs : fpcaSet b = false := by
    unfold fpcaSet; rw [hbc, ofNat_toNat_lt _ (by omega)]; simp
  have hop : onPsp x b = false := by unfold onPsp; rw [hth]; rfl
  have hsz : Arm.frameSize b = 32 := by unfold Arm.frameSize; rw [hfs]; rfl
  have hspi : spIn x b = b.sp := by unfold spIn; rw [hop]; rfl
  have hfa : forceAlign x b = stk := by unfold forceAlign; rw [hfs, hstk]; rfl
  have e32 : (a.sp + 32#32).toNat = a.sp.toNat + 32 := toNat_add_lit a.sp 32 (by omega)
  -- where the return leaves the stack pointer, and what the entry makes of it
  have hkey : framePtr x b = a.sp ∧
      frameAlign x b = decide ((rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1) := by
    unfold framePtr frameAlign
    rw [hspi, hsz, hfa, hbs]
    cases hs : stk
    · have h9 := hfr.2 hs
      simp only [Bool.false_eq_true, false_and, BitVec.or_zero, Bool.false_and, ↓reduceIte]
      refine ⟨?_, by first | (simp; done) | (simp; omega)⟩
      apply BitVec.eq_of_toNat_eq
      rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [e32]; omega)]; omega),
        toNat_sub_lit _ 32 (by rw [e32]; omega), e32]
      omega
    · have h8 := hfr.1 hs
      by_cases h9 : (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
      · have es : ((a.sp + 32#32) ||| 4#32).toNat = a.sp.toNat + 36 := by
          rw [Arm.or4_toNat _ (by rw [e32]; omega), e32]; omega
        simp only [true_and, h9, Bool.true_and, decide_true, ↓reduceIte]
        refine ⟨?_, by rw [es]; first | (simp; done) | (simp; omega)⟩
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [es]; omega)]; omega),
          toNat_sub_lit _ 32 (by rw [es]; omega), es]
        omega
      · simp only [true_and, h9, BitVec.or_zero, Bool.true_and, decide_false, ↓reduceIte]
        refine ⟨?_, by rw [e32]; first | (simp; done) | (simp; omega)⟩
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [e32]; omega)]; omega),
          toNat_sub_lit _ 32 (by rw [e32]; omega), e32]
        omega
  obtain ⟨hfp', hfal⟩ := hkey
  have hw7 := (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).isLt
  have hw6 := (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 6))).isLt
  have hmem : wrws b.mem (framePtr x b) (frameWords x b) = a.mem := by
    have hwords : frameWords x b = (List.range 8).map
        (fun k => rdw a.mem (a.sp + BitVec.ofNat 32 (4 * k))) := by
      unfold frameWords
      rw [hfs, hret, hxp, hfal, hb]
      simp only [Bool.false_eq_true, if_false, List.append_nil]
      show _ = [_, _, _, _, _, _, _, _]
      beta_reduce
      congr 1; congr 1; congr 1; congr 1; congr 1; congr 1
      congr 1
      · apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by omega)]
        exact Nat.div_mul_cancel (Nat.dvd_of_mod_eq_zero hev)
      · congr 1
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (xpsr_word_lt _ hw7 _)]
        by_cases c : (rdw a.mem (a.sp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
        · simp only [c, decide_true, if_true]; omega
        · simp only [c, decide_false, Bool.false_eq_true, if_false]; omega
    rw [hwords, hfp', hbm]
    exact wrws_rdw_self 8 a.mem a.sp (by omega)
  have hlr : excReturn x b = a.pc := by
    unfold excReturn
    rw [hfs, hth, hop, hpc]
    rfl
  apply st_eq
  all_goals simp only [excEntry, tailChain, hop, Bool.false_eq_true, if_false, hfs, false_and]
  all_goals first
    | exact hfp'
    | exact hlr
    | exact hmem
    | (rw [hb]; done)
    | (rw [hbc, ofNat_toNat_lt _ (by omega)]; congr 1; omega)
    | (funext i
       by_cases hi : i ≤ 3 ∨ i = 12
       · rw [if_pos hi, if_pos hi]
       · rw [if_neg hi, if_neg hi, hb]
         simp only [show i ≠ 0 by omega, show i ≠ 1 by omega, show i ≠ 2 by omega,
           show i ≠ 3 by omega, show i ≠ 12 by omega, if_false])

set_option maxHeartbeats 4000000 in
/-- **Tail-chaining at a return to a Job is the return followed by the
entry**: the same of `excReturnThread` with a basic frame on the process
stack (EXC_RETURN 0xFFFFFFFD). -/
theorem tailchain_thread (x : ExcIn) (a b : Arm.St) (stk : Bool)
    (h : excReturnThread stk a = some b) (hpc : a.pc = 0xFFFFFFFD#32) (hth : x.thread = true) (hstk : x.stkalign = stk)
    (hret : x.ret = b.pc) (hxp : x.xpsr = rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7)))
    (hroom : a.psp.toNat + 36 < 4294967296)
    (hev : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).toNat % 2 = 0)
    (hfr : (stk = true → a.psp.toNat % 8 = 0) ∧
      (stk = false → (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 0)) :
    excEntry x b = tailChain x a := by
  have hpcn : a.pc.toNat = 0xFFFFFFFD := by rw [hpc]; rfl
  unfold excReturnThread at h
  simp only [hpcn] at h
  simp (config := { decide := true }) only [↓reduceIte, false_and, false_or] at h
  split at h
  · exact absurd h (by simp)
  rename_i hc
  have hal : a.psp.toNat % 4 = 0 := by by_contra c; exact hc c
  have hb := (Option.some.inj h).symm
  have hbc : b.control = BitVec.ofNat 32 (a.control.toNat % 2 + 2 + 0) := by rw [hb]
  have hss : spselSet b = true := by
    unfold spselSet; rw [hbc, ofNat_toNat_lt _ (by omega)]; simp
  have hbs : b.psp = (a.psp + 32#32) ||| (if stk ∧ (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1 then 4#32 else 0#32) := by rw [hb]
  have hbm : b.mem = a.mem := by rw [hb]
  have hfs : fpcaSet b = false := by
    unfold fpcaSet; rw [hbc, ofNat_toNat_lt _ (by omega)]; simp; omega
  have hop : onPsp x b = true := by unfold onPsp; rw [hth, hss]; rfl
  have hsz : Arm.frameSize b = 32 := by unfold Arm.frameSize; rw [hfs]; rfl
  have hspi : spIn x b = b.psp := by unfold spIn; rw [hop]; rfl
  have hfa : forceAlign x b = stk := by unfold forceAlign; rw [hfs, hstk]; rfl
  have e32 : (a.psp + 32#32).toNat = a.psp.toNat + 32 := toNat_add_lit a.psp 32 (by omega)
  -- where the return leaves the stack pointer, and what the entry makes of it
  have hkey : framePtr x b = a.psp ∧
      frameAlign x b = decide ((rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1) := by
    unfold framePtr frameAlign
    rw [hspi, hsz, hfa, hbs]
    cases hs : stk
    · have h9 := hfr.2 hs
      simp only [Bool.false_eq_true, false_and, BitVec.or_zero, Bool.false_and, ↓reduceIte]
      refine ⟨?_, by first | (simp; done) | (simp; omega)⟩
      apply BitVec.eq_of_toNat_eq
      rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [e32]; omega)]; omega),
        toNat_sub_lit _ 32 (by rw [e32]; omega), e32]
      omega
    · have h8 := hfr.1 hs
      by_cases h9 : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
      · have es : ((a.psp + 32#32) ||| 4#32).toNat = a.psp.toNat + 36 := by
          rw [Arm.or4_toNat _ (by rw [e32]; omega), e32]; omega
        simp only [true_and, h9, Bool.true_and, decide_true, ↓reduceIte]
        refine ⟨?_, by rw [es]; first | (simp; done) | (simp; omega)⟩
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [es]; omega)]; omega),
          toNat_sub_lit _ 32 (by rw [es]; omega), es]
        omega
      · simp only [true_and, h9, BitVec.or_zero, Bool.true_and, decide_false, ↓reduceIte]
        refine ⟨?_, by rw [e32]; first | (simp; done) | (simp; omega)⟩
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by rw [toNat_sub_lit _ 32 (by rw [e32]; omega)]; omega),
          toNat_sub_lit _ 32 (by rw [e32]; omega), e32]
        omega
  obtain ⟨hfp', hfal⟩ := hkey
  have hw7 := (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).isLt
  have hw6 := (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 6))).isLt
  have hmem : wrws b.mem (framePtr x b) (frameWords x b) = a.mem := by
    have hwords : frameWords x b = (List.range 8).map
        (fun k => rdw a.mem (a.psp + BitVec.ofNat 32 (4 * k))) := by
      unfold frameWords
      rw [hfs, hret, hxp, hfal, hb]
      simp only [Bool.false_eq_true, if_false, List.append_nil]
      show _ = [_, _, _, _, _, _, _, _]
      beta_reduce
      congr 1; congr 1; congr 1; congr 1; congr 1; congr 1
      congr 1
      · apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (by omega)]
        exact Nat.div_mul_cancel (Nat.dvd_of_mod_eq_zero hev)
      · congr 1
        apply BitVec.eq_of_toNat_eq
        rw [ofNat_toNat_lt _ (xpsr_word_lt _ hw7 _)]
        by_cases c : (rdw a.mem (a.psp + BitVec.ofNat 32 (4 * 7))).toNat / 512 % 2 = 1
        · simp only [c, decide_true, if_true]; omega
        · simp only [c, decide_false, Bool.false_eq_true, if_false]; omega
    rw [hwords, hfp', hbm]
    exact wrws_rdw_self 8 a.mem a.psp (by omega)
  have hlr : excReturn x b = a.pc := by
    unfold excReturn
    rw [hfs, hth, hop, hpc]
    rfl
  apply st_eq
  all_goals simp only [excEntry, tailChain, hop, Bool.false_eq_true, if_false, if_true, hfs, false_and]
  all_goals first
    | exact hfp'
    | exact hlr
    | exact hmem
    | (rw [hb]; done)
    | (rw [hbc, ofNat_toNat_lt _ (by omega)]; congr 1; omega)
    | (funext i
       by_cases hi : i ≤ 3 ∨ i = 12
       · rw [if_pos hi, if_pos hi]
       · rw [if_neg hi, if_neg hi, hb]
         simp only [show i ≠ 0 by omega, show i ≠ 1 by omega, show i ≠ 2 by omega,
           show i ≠ 3 by omega, show i ≠ 12 by omega, if_false])

end Stub
