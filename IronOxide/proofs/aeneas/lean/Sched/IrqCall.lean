import Sched.SvcCall
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # An interrupt taken from a Job and returned from as entered, on the machine (2026-12-05)

`rsk_irq_entry` (the dispatch vectors' and the intakes' stub) pushes the
level's register record, calls its Rust half, and, when the plan is to
return as entered, pops the record and returns from the exception. The
stub model proves the pops give back what the pushes saved
(`irq_restore_spec`), and the stub's machine code steps the model
(`Sched/StubPaths.lean`). This file composes them with the exception
entry and return on the machine state, for an interrupt taken from a Job:

- `irq_tail_mem`: the stub's instructions after the call write no memory.
- `irq_return_machine`: **an interrupt taken from a Job whose Rust half
  answers "return as entered" resumes the Job with its whole context**:
  R0 to R12, LR, the return address, the process stack pointer and S16 to
  S31. The stub's thirteen instructions reach the call with R0 the
  exception number, R1 the process stack pointer and R3 the EXC_RETURN;
  after the call, seventeen instructions reach the exception return.

The Rust half is a premise in two parts: the state it returns refines the
stub model's call (`call_out4`: AAPCS, the plan written through the
out-pointer, here the plan 0, 0), and it leaves the eight words of the
Job's exception frame (the model's call says nothing of memory below the
main stack pointer, where a Partition's stack may lie). For a Job with
CONTROL.FPCA clear. The dispatch path (a new Job's frame) and the unwind
are not composed here. Handwritten; no `sorry`. -/

namespace Stub
open Arm

/-- The stub's instructions after the call write no memory. -/
theorem irq_tail_mem (t : M) : (irq_return (irq_restore (irq_after_call t))).mem = t.mem := by
  simp only [irq_return, irq_restore, irq_after_call, i_dsb, i_cpsid_f, i_cpsie_i, i_cmp_imm,
    i_pop_r3_r11_lr, i_vpop_eq, i_tst_r, i_mov, i_ldr_sp, i_add_sp, setr, vpop]
  split_ifs <;> rfl

set_option maxHeartbeats 8000000 in
/-- **An interrupt taken from a Job, returned from as entered.** -/
theorem irq_return_machine (base : W) (c1 c2 u1 u2 : Nat) (x : ExcIn) (a : Arm.St)
    (hth : x.thread = true) (hsp : spselSet a = true) (hfp : fpcaSet a = false)
    (hal : a.psp.toNat % 4 = 0) (hroom : 36 ≤ a.psp.toNat)
    (hvec : BitVec.ofNat 32 (x.vec.toNat / 2 * 2) = base + 0#32)
    (hmal : a.sp.toNat % 4 = 0) (hm128 : 128 ≤ a.sp.toNat)
    (hmhi : a.sp.toNat + 64 < 4294967296)
    (hf : a.hfnmi = false) (hfat : x.fatal = false) (hl : a.lspact = false) (ha : a.aspen = true) :
    ∃ a13, run (codeAt base (irqCode c1 c2 u1 u2)) 13 (excEntry x a) = some a13 ∧
      a13.it = 0#8 ∧ a13.pc = base + 38#32 ∧ a13.r 0 = x.num ∧ a13.r 1 = (excEntry x a).psp ∧
      a13.r 3 = 0xFFFFFFFD#32 ∧
      ∀ (b : Arm.St) (h : M) (p1 p2 : Int),
        b.it = 0#8 → b.pc = base + 42#32 →
        R 0 (fun _ => 0) b (call_out4 (irq_to_call (mOf (excEntry x a))) h
          ((irq_to_call (mOf (excEntry x a))).mem (irq_to_call (mOf (excEntry x a))).sp)
          0 p1 p2 0) →
        (∀ k, k < 8 → rdw b.mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k)) =
          rdw (excEntry x a).mem ((excEntry x a).psp + BitVec.ofNat 32 (4 * k))) →
        ∃ b3 c, run (codeAt base (irqCode c1 c2 u1 u2)) 17 b = some b3 ∧
          excReturnThread x.stkalign b3 = some c ∧
          (∀ i, i ≤ 12 → c.r i = a.r i) ∧ c.lr = a.lr ∧
          c.pc = BitVec.ofNat 32 (x.ret.toNat / 2 * 2) ∧ c.psp = a.psp ∧
          (∀ i, i < 16 → c.s (16 + i) = a.s (16 + i)) ∧
          spselSet c = true ∧ fpcaSet c = false := by
  have hlt := a.psp.isLt
  have hslt := a.sp.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hcase⟩ := thread_frame x a hth hsp hfp hal hroom
  have hqr : 4 * q + 32 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, _, h, _⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  have hesp : (excEntry x a).sp = a.sp := by simp [excEntry, hop]
  have hlr : (excEntry x a).lr = 0xFFFFFFFD#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  have hctl : (excEntry x a).control.toNat < 8 ∧ (excEntry x a).control.toNat / 2 % 2 = 0 := by
    show (BitVec.ofNat 32 (a.control.toNat % 2)).toNat < 8 ∧
      (BitVec.ofNat 32 (a.control.toNat % 2)).toNat / 2 % 2 = 0
    have : (BitVec.ofNat 32 (a.control.toNat % 2)).toNat = a.control.toNat % 2 := by
      simp only [BitVec.toNat_ofNat]; omega
    rw [this]; omega
  have hhf : (excEntry x a).hfnmi = false := by
    show (a.hfnmi || x.fatal) = false
    rw [hf, hfat]; rfl
  generalize ha0 : excEntry x a = a0 at *
  have hR0 := r_mOf a0 (by rw [hesp]; exact hmal) hhf (by rw [← ha0]; exact hl)
    (by rw [← ha0]; exact ha) hctl
  have hpc0 : a0.pc = base + 0#32 := by rw [← ha0]; exact hvec
  have hit0 : a0.it = 0#8 := by rw [← ha0]; rfl
  obtain ⟨⟨a13, hrun, hit13, hpc13, hR13⟩, _⟩ :=
    irq_to_call_run base c1 c2 u1 u2 hR0 hit0 hpc0 (by rw [hesp]; exact hm128)
  obtain ⟨ic1, ic2, ic3, ic4, ic5, ic6, ic7⟩ := irq_call (mOf a0)
  have hb16 : hasBit (mOf a0).lr 16 = true := by
    show hasBit ((a0.lr.toNat : Nat) : Int) 16 = true
    rw [hlr, hasBit_nat _ _ (by decide)]
    decide
  have e0 := hR13.r 0 (by omega)
  have e1 := hR13.r 1 (by omega)
  have e3 := hR13.r 3 (by omega)
  rw [ic2] at e0
  rw [ic3] at e1
  rw [ic5] at e3
  have hnum : a0.ipsr = x.num := by rw [← ha0]; rfl
  refine ⟨a13, hrun, hit13, hpc13,
    BitVec.eq_of_toNat_eq (by rw [← hnum]; simp [mOf] at e0; omega),
    BitVec.eq_of_toNat_eq (by simp [mOf] at e1; omega),
    BitVec.eq_of_toNat_eq (by rw [← hlr]; simp [mOf] at e3; omega), ?_⟩
  intro b h p1 p2 bit bpc hRb bfr
  generalize hm0 : mOf a0 = m0 at *
  -- the model state at the call's return
  have hbm : b.primask = true := by
    rw [← hRb.primask]
    show (call_out4 (irq_to_call m0) h _ 0 p1 p2 0).primask = true
    simp only [call_out4, wr, call]
    exact ic1
  have hfs : frameSize (entryFrame m0 0) = 40 := by
    unfold frameSize entryFrame
    simp [hb16]
  have hbsp : (b.sp.toNat : Int) = (a0.sp.toNat : Int) - 64 := by
    rw [← hRb.sp]
    show (call_out4 (irq_to_call m0) h _ 0 p1 p2 0).sp = _
    simp only [call_out4, wr, call]
    rw [ic7, hfs, ← hm0]
    simp only [mOf]
    omega
  have ha0sp : a0.sp.toNat = a.sp.toNat := by rw [hesp]
  obtain ⟨⟨b6, hrun6, hit6, hpc6, hR6⟩, _⟩ :=
    irq_after_call_run base c1 c2 u1 u2 hRb bit bpc (by omega) hbm
  have hcalled : irq_after_call (call_out4 (irq_to_call m0) h
      ((irq_to_call m0).mem (irq_to_call m0).sp) 0 p1 p2 0) = irq_called m0 h 0 p1 p2 0 := rfl
  rw [hcalled] at hR6
  obtain ⟨d1, _, _, _, _, d6, _, _, _, d10, _, _, _⟩ :=
    irq_called_spec m0 h 0 p1 p2 0 0 (Int.le_refl 0)
  have hb60 : b6.r 0 = 0#32 := by
    have e := hR6.r 0 (by omega)
    rw [d1] at e
    exact BitVec.eq_of_toNat_eq (by simp at e; simpa using e.symm)
  rw [if_pos hb60] at hpc6
  have hb6m : b6.primask = true := by rw [← hR6.primask]; exact d10
  have hb6sp : (b6.sp.toNat : Int) = (a0.sp.toNat : Int) - 40 := by
    rw [← hR6.sp, d6, hfs, ← hm0]; simp [mOf]
  obtain ⟨⟨b13, hrun13, hit13', hpc13', hR13'⟩, _⟩ :=
    irq_restore_run base c1 c2 u1 u2 hR6 hit6 hpc6 (by omega) hb6m
  obtain ⟨s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11⟩ := irq_restore_spec m0 h 0 p1 p2 0
  have hz13 : b13.z = true := by rw [← hR13'.z, s8]; rfl
  rw [hz13] at hpc13'
  simp only [Bool.true_eq_false, if_false] at hpc13'
  have hb13m : b13.primask = true := by rw [← hR13'.primask]; exact s9
  obtain ⟨⟨b17, hrun17, hit17, hpc17, hR17⟩, _⟩ :=
    irq_return_run base c1 c2 u1 u2 hR13' hit13' hpc13' hb13m
  have hlr13 : b13.lr = a0.lr := by
    have e := hR13'.lr
    rw [s2, ← hm0] at e
    exact BitVec.eq_of_toNat_eq (by simp [mOf] at e; omega)
  -- the state at the exception return
  have hpsp17 : b17.psp = a0.psp := by
    have e := hR17.psp
    have : (irq_return (irq_restore (irq_called m0 h 0 p1 p2 0))).psp = m0.psp := s4
    rw [this, ← hm0] at e
    exact BitVec.eq_of_toNat_eq (by simp [mOf] at e; omega)
  have hr17 : ∀ i, 4 ≤ i → i ≤ 11 → b17.r i = a0.r i := by
    intro i h4 h11
    have e := hR17.r i (by omega)
    have : (irq_return (irq_restore (irq_called m0 h 0 p1 p2 0))).r i = m0.r i := s6 i (by omega) h11
    rw [this, ← hm0] at e
    exact BitVec.eq_of_toNat_eq (by simp [mOf] at e; omega)
  have hs17 : ∀ i, i < 16 → b17.s (16 + i) = a0.s (16 + i) := by
    intro i hi
    have e := hR17.fp i hi
    have : (irq_return (irq_restore (irq_called m0 h 0 p1 p2 0))).fp i = m0.fp i := s3 i
    rw [this, ← hm0] at e
    exact BitVec.eq_of_toNat_eq (by simp [mOf] at e; omega)
  have hmem17 : ∀ k, k < 1073741824 → wv b17.mem k = wv b.mem k := by
    intro k hk
    have e17 := hR17.mem k hk
    have eb := hRb.mem k hk
    have : (irq_return (irq_restore (irq_called m0 h 0 p1 p2 0))).mem =
        (call_out4 (irq_to_call m0) h ((irq_to_call m0).mem (irq_to_call m0).sp) 0 p1 p2 0).mem :=
      irq_tail_mem _
    rw [this, eb] at e17
    exact BitVec.eq_of_toNat_eq (by omega)
  have hw : ∀ (mem : W → BitVec 8) (k : Nat), k < 8 →
      rdw mem (a0.psp + BitVec.ofNat 32 (4 * k)) = wv mem (q + k) := by
    intro mem k hk
    refine rdw_wv mem _ (q + k) ?_
    rw [hep, BitVec.toNat_add, hq, BitVec.toNat_ofNat]
    omega
  have hmem : ∀ k, k < 8 → rdw b17.mem (a0.psp + BitVec.ofNat 32 (4 * k)) =
      rdw a0.mem (a0.psp + BitVec.ofNat 32 (4 * k)) := by
    intro k hk
    rw [hw b17.mem k hk, hmem17 _ (by omega), ← hw b.mem k hk]
    exact bfr k hk
  subst ha0
  obtain ⟨c, hc, c1', c2', c3, c4, c5, _, _, _, _, _, _, c12, c13, _, c15⟩ :=
    thread_roundtrip x a b17 hth hsp hfp hal hroom (by rw [hpc17, hlr13]) hpsp17 hmem
  refine ⟨b17, c, ?_, hc, fun i hi => ?_, c3, c4, c5, fun i hi => ?_, c12, c13⟩
  · rw [show (17 : Nat) = 6 + (7 + 4) from rfl, run_add _ 6 (7 + 4) b b6 hrun6,
      run_add _ 7 4 b6 b13 hrun13]
    exact hrun17
  · by_cases hi' : i ≤ 3 ∨ i = 12
    · exact c1' i hi'
    · rw [c2' i hi', hr17 i (by omega) (by omega)]
      show (if i ≤ 3 ∨ i = 12 then x.unk.r i else a.r i) = a.r i
      rw [if_neg hi']
  · rw [c15, hs17 i hi]
    show (if fpcaSet a ∧ 16 + i < 16 then x.unk.s (16 + i) else a.s (16 + i)) = _
    rw [if_neg (by omega)]

end Stub
