import Sched.StubMask

/-! # The stubs' machine code against the stub model (2026-11-26)

For each path of each assembly stub (`unsafe_module/stubs.rs`): the machine
of `Sched/Arm.lean`, run on the stub's machine code (`Sched/StubCode.lean`)
from a state that is the model state `m` (`R`, `Sched/StubRefine.lean`),
returns, and the state it reaches is the model state the path's function
of `Sched/StubModel.lean` gives (`<path>_run`), with the program counter
at the instruction the path's control line names. The control lines of
the model (`-- ctl:`) are steps of the machine here: `bl` (`<stub>_bl`),
`cbz`, `bne`, `b`, `bx`.

The first form of these theorems carried a difference between the machine
and the model: a floating-point instruction (`vpusheq`, `vpopeq`)
executed in a handler with CONTROL.FPCA clear sets FPCA (B1.5.7, with
FPCCR.ASPEN set), which the model's `vpush` and `vpop` did not show. The
two stub models now set it (`fpca`), and the theorems are exact: the
machine state reached is the model state, with no excess.

Each theorem also says that no exception of configurable priority can be
taken between two instructions of its path (`AlongRun`, `Msk`, `EqM`;
`Sched/StubMask.lean`): every state of a path of the dispatch stub and of
`rsk_unwind` after their first instruction has PRIMASK or FAULTMASK set,
up to and including the exception return, and the Kernel-level stubs
leave both masks as they found them.

Assumed here, as in the model: AAPCS for the Rust halves (what entry and
return do is `Sched/StubExc.lean`); the theorems start after an entry or
a call and stop at a call or an exception return. The proofs of the paths
were written by a script from the list of each path's instructions and
are checked here; the script is not kept. -/

namespace Stub
open Arm


theorem irq_after_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 42#32)
    (hhi : a.sp.toNat + 24 < 4294967296) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 6 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.r 0 = 0#32 then base + 160#32 else base + 54#32) ∧
      R kc (fun _ => 0) a' (irq_after_call m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 6 a := by
  have q0 : a.pc = base + 42#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_ldr_sp r0 t0 (rd := 0) (n := 8) (by omega) (by omega) (by decide)
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f42 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 44#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_ldr_sp r1 t1 (rd := 1) (n := 12) (by omega) (by omega) (by decide)
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f44 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 46#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_ldr_sp r2 t2 (rd := 2) (n := 16) (by omega) (by omega) (by decide)
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f46 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 48#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_ldr_sp r3 t3 (rd := 3) (n := 20) (by omega) (by omega) (by decide)
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact irq_f48 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 50#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_add_sp r4 t4 (n := 24) (by omega) (by decide)
  have st5 : step (codeAt base (irqCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact irq_f50 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 52#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  have st6 : step (codeAt base (irqCode c1 c2 u1 u2)) a5 = some _ :=
    step_of (by rw [q5]; exact irq_f52 base c1 c2 u1 u2) (exec_cbz t5 (by omega) _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.last (Or.inl wp5))))))))⟩
  refine ⟨_, ((run_succ _ 5 _ _ st1).trans ((run_succ _ 4 _ _ st2).trans ((run_succ _ 3 _ _ st3).trans ((run_succ _ 2 _ _ st4).trans ((run_succ _ 1 _ _ st5).trans ((run_succ _ 0 _ _ st6).trans rfl)))))), rfl, ?_, ?_⟩
  · show (if a5.r 0 = 0#32 then a5.pc + 4#32 + _ else a5.pc + 2#32) = _
    rw [q5]; pcn
  · refine (r5.kcongr rfl ?_).pcit _ _
    intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

set_option maxHeartbeats 4000000 in
theorem irq_clear_run (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 25 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 138#32 ∧ R 0 (fun _ => 0) a' (irq_clear m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 25 a := by
  have q0 : a.pc = base + 54#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_movs_zero r0 t0 (rd := 4) (by omega)
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f54 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 56#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_movs_zero r1 t1 (rd := 5) (by omega)
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f56 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 58#32 := by rw [p2, q1]; pcn
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_movs_zero r2 t2 (rd := 6) (by omega)
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f58 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 60#32 := by rw [p3, q2]; pcn
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_movs_zero r3 t3 (rd := 7) (by omega)
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact irq_f60 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 62#32 := by rw [p4, q3]; pcn
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_mov r4 t4 (rd := 8) (rs := 4) (by omega) (by omega)
  have st5 : step (codeAt base (irqCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact irq_f62 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 64#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_mov r5 t5 (rd := 9) (rs := 4) (by omega) (by omega)
  have st6 : step (codeAt base (irqCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact irq_f64 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 66#32 := by rw [p6, q5]; pcn
  have mk6 := execI_masks e6 (by intros; simp)
  have wp6 : a6.primask = true := by rw [mk6.1]; exact wp5
  obtain ⟨a7, e7, p7, t7, s7, r7⟩ := sim_mov r6 t6 (rd := 10) (rs := 4) (by omega) (by omega)
  have st7 : step (codeAt base (irqCode c1 c2 u1 u2)) a6 = some a7 :=
    step_of (by rw [q6]; exact irq_f66 base c1 c2 u1 u2) e7
  have q7 : a7.pc = base + 68#32 := by rw [p7, q6]; pcn
  have mk7 := execI_masks e7 (by intros; simp)
  have wp7 : a7.primask = true := by rw [mk7.1]; exact wp6
  obtain ⟨a8, e8, p8, t8, s8, r8⟩ := sim_mov r7 t7 (rd := 11) (rs := 4) (by omega) (by omega)
  have st8 : step (codeAt base (irqCode c1 c2 u1 u2)) a7 = some a8 :=
    step_of (by rw [q7]; exact irq_f68 base c1 c2 u1 u2) e8
  have q8 : a8.pc = base + 70#32 := by rw [p8, q7]; pcn
  have mk8 := execI_masks e8 (by intros; simp)
  have wp8 : a8.primask = true := by rw [mk8.1]; exact wp7
  obtain ⟨a9, e9, p9, t9, s9, r9⟩ := sim_vmov_d r8 t8 (d := 0) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st9 : step (codeAt base (irqCode c1 c2 u1 u2)) a8 = some a9 :=
    step_of (by rw [q8]; exact irq_f70 base c1 c2 u1 u2) e9
  have q9 : a9.pc = base + 74#32 := by rw [p9, q8]; pcn
  have mk9 := execI_masks e9 (by intros; simp)
  have wp9 : a9.primask = true := by rw [mk9.1]; exact wp8
  obtain ⟨a10, e10, p10, t10, s10, r10⟩ := sim_vmov_d r9 t9 (d := 1) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st10 : step (codeAt base (irqCode c1 c2 u1 u2)) a9 = some a10 :=
    step_of (by rw [q9]; exact irq_f74 base c1 c2 u1 u2) e10
  have q10 : a10.pc = base + 78#32 := by rw [p10, q9]; pcn
  have mk10 := execI_masks e10 (by intros; simp)
  have wp10 : a10.primask = true := by rw [mk10.1]; exact wp9
  obtain ⟨a11, e11, p11, t11, s11, r11⟩ := sim_vmov_d r10 t10 (d := 2) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st11 : step (codeAt base (irqCode c1 c2 u1 u2)) a10 = some a11 :=
    step_of (by rw [q10]; exact irq_f78 base c1 c2 u1 u2) e11
  have q11 : a11.pc = base + 82#32 := by rw [p11, q10]; pcn
  have mk11 := execI_masks e11 (by intros; simp)
  have wp11 : a11.primask = true := by rw [mk11.1]; exact wp10
  obtain ⟨a12, e12, p12, t12, s12, r12⟩ := sim_vmov_d r11 t11 (d := 3) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st12 : step (codeAt base (irqCode c1 c2 u1 u2)) a11 = some a12 :=
    step_of (by rw [q11]; exact irq_f82 base c1 c2 u1 u2) e12
  have q12 : a12.pc = base + 86#32 := by rw [p12, q11]; pcn
  have mk12 := execI_masks e12 (by intros; simp)
  have wp12 : a12.primask = true := by rw [mk12.1]; exact wp11
  obtain ⟨a13, e13, p13, t13, s13, r13⟩ := sim_vmov_d r12 t12 (d := 4) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st13 : step (codeAt base (irqCode c1 c2 u1 u2)) a12 = some a13 :=
    step_of (by rw [q12]; exact irq_f86 base c1 c2 u1 u2) e13
  have q13 : a13.pc = base + 90#32 := by rw [p13, q12]; pcn
  have mk13 := execI_masks e13 (by intros; simp)
  have wp13 : a13.primask = true := by rw [mk13.1]; exact wp12
  obtain ⟨a14, e14, p14, t14, s14, r14⟩ := sim_vmov_d r13 t13 (d := 5) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st14 : step (codeAt base (irqCode c1 c2 u1 u2)) a13 = some a14 :=
    step_of (by rw [q13]; exact irq_f90 base c1 c2 u1 u2) e14
  have q14 : a14.pc = base + 94#32 := by rw [p14, q13]; pcn
  have mk14 := execI_masks e14 (by intros; simp)
  have wp14 : a14.primask = true := by rw [mk14.1]; exact wp13
  obtain ⟨a15, e15, p15, t15, s15, r15⟩ := sim_vmov_d r14 t14 (d := 6) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st15 : step (codeAt base (irqCode c1 c2 u1 u2)) a14 = some a15 :=
    step_of (by rw [q14]; exact irq_f94 base c1 c2 u1 u2) e15
  have q15 : a15.pc = base + 98#32 := by rw [p15, q14]; pcn
  have mk15 := execI_masks e15 (by intros; simp)
  have wp15 : a15.primask = true := by rw [mk15.1]; exact wp14
  obtain ⟨a16, e16, p16, t16, s16, r16⟩ := sim_vmov_d r15 t15 (d := 7) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st16 : step (codeAt base (irqCode c1 c2 u1 u2)) a15 = some a16 :=
    step_of (by rw [q15]; exact irq_f98 base c1 c2 u1 u2) e16
  have q16 : a16.pc = base + 102#32 := by rw [p16, q15]; pcn
  have mk16 := execI_masks e16 (by intros; simp)
  have wp16 : a16.primask = true := by rw [mk16.1]; exact wp15
  obtain ⟨a17, e17, p17, t17, s17, r17⟩ := sim_vmov_d r16 t16 (d := 8) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st17 : step (codeAt base (irqCode c1 c2 u1 u2)) a16 = some a17 :=
    step_of (by rw [q16]; exact irq_f102 base c1 c2 u1 u2) e17
  have q17 : a17.pc = base + 106#32 := by rw [p17, q16]; pcn
  have mk17 := execI_masks e17 (by intros; simp)
  have wp17 : a17.primask = true := by rw [mk17.1]; exact wp16
  obtain ⟨a18, e18, p18, t18, s18, r18⟩ := sim_vmov_d r17 t17 (d := 9) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st18 : step (codeAt base (irqCode c1 c2 u1 u2)) a17 = some a18 :=
    step_of (by rw [q17]; exact irq_f106 base c1 c2 u1 u2) e18
  have q18 : a18.pc = base + 110#32 := by rw [p18, q17]; pcn
  have mk18 := execI_masks e18 (by intros; simp)
  have wp18 : a18.primask = true := by rw [mk18.1]; exact wp17
  obtain ⟨a19, e19, p19, t19, s19, r19⟩ := sim_vmov_d r18 t18 (d := 10) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st19 : step (codeAt base (irqCode c1 c2 u1 u2)) a18 = some a19 :=
    step_of (by rw [q18]; exact irq_f110 base c1 c2 u1 u2) e19
  have q19 : a19.pc = base + 114#32 := by rw [p19, q18]; pcn
  have mk19 := execI_masks e19 (by intros; simp)
  have wp19 : a19.primask = true := by rw [mk19.1]; exact wp18
  obtain ⟨a20, e20, p20, t20, s20, r20⟩ := sim_vmov_d r19 t19 (d := 11) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st20 : step (codeAt base (irqCode c1 c2 u1 u2)) a19 = some a20 :=
    step_of (by rw [q19]; exact irq_f114 base c1 c2 u1 u2) e20
  have q20 : a20.pc = base + 118#32 := by rw [p20, q19]; pcn
  have mk20 := execI_masks e20 (by intros; simp)
  have wp20 : a20.primask = true := by rw [mk20.1]; exact wp19
  obtain ⟨a21, e21, p21, t21, s21, r21⟩ := sim_vmov_d r20 t20 (d := 12) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st21 : step (codeAt base (irqCode c1 c2 u1 u2)) a20 = some a21 :=
    step_of (by rw [q20]; exact irq_f118 base c1 c2 u1 u2) e21
  have q21 : a21.pc = base + 122#32 := by rw [p21, q20]; pcn
  have mk21 := execI_masks e21 (by intros; simp)
  have wp21 : a21.primask = true := by rw [mk21.1]; exact wp20
  obtain ⟨a22, e22, p22, t22, s22, r22⟩ := sim_vmov_d r21 t21 (d := 13) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st22 : step (codeAt base (irqCode c1 c2 u1 u2)) a21 = some a22 :=
    step_of (by rw [q21]; exact irq_f122 base c1 c2 u1 u2) e22
  have q22 : a22.pc = base + 126#32 := by rw [p22, q21]; pcn
  have mk22 := execI_masks e22 (by intros; simp)
  have wp22 : a22.primask = true := by rw [mk22.1]; exact wp21
  obtain ⟨a23, e23, p23, t23, s23, r23⟩ := sim_vmov_d r22 t22 (d := 14) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st23 : step (codeAt base (irqCode c1 c2 u1 u2)) a22 = some a23 :=
    step_of (by rw [q22]; exact irq_f126 base c1 c2 u1 u2) e23
  have q23 : a23.pc = base + 130#32 := by rw [p23, q22]; pcn
  have mk23 := execI_masks e23 (by intros; simp)
  have wp23 : a23.primask = true := by rw [mk23.1]; exact wp22
  obtain ⟨a24, e24, p24, t24, s24, r24⟩ := sim_vmov_d r23 t23 (d := 15) (rt := 4) (rt2 := 4) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st24 : step (codeAt base (irqCode c1 c2 u1 u2)) a23 = some a24 :=
    step_of (by rw [q23]; exact irq_f130 base c1 c2 u1 u2) e24
  have q24 : a24.pc = base + 134#32 := by rw [p24, q23]; pcn
  have mk24 := execI_masks e24 (by intros; simp)
  have wp24 : a24.primask = true := by rw [mk24.1]; exact wp23
  obtain ⟨a25, e25, p25, t25, s25, r25⟩ := sim_vmsr r24 t24 (rt := 4) (by omega) (by simp [kset]) (by simp [vmov_r, i_mov, i_movs, setr])
  have st25 : step (codeAt base (irqCode c1 c2 u1 u2)) a24 = some a25 :=
    step_of (by rw [q24]; exact irq_f134 base c1 c2 u1 u2) e25
  have q25 : a25.pc = base + 138#32 := by rw [p25, q24]; pcn
  have mk25 := execI_masks e25 (by intros; simp)
  have wp25 : a25.primask = true := by rw [mk25.1]; exact wp24
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inl wp6) st7 (AlongRun.cons (Or.inl wp7) st8 (AlongRun.cons (Or.inl wp8) st9 (AlongRun.cons (Or.inl wp9) st10 (AlongRun.cons (Or.inl wp10) st11 (AlongRun.cons (Or.inl wp11) st12 (AlongRun.cons (Or.inl wp12) st13 (AlongRun.cons (Or.inl wp13) st14 (AlongRun.cons (Or.inl wp14) st15 (AlongRun.cons (Or.inl wp15) st16 (AlongRun.cons (Or.inl wp16) st17 (AlongRun.cons (Or.inl wp17) st18 (AlongRun.cons (Or.inl wp18) st19 (AlongRun.cons (Or.inl wp19) st20 (AlongRun.cons (Or.inl wp20) st21 (AlongRun.cons (Or.inl wp21) st22 (AlongRun.cons (Or.inl wp22) st23 (AlongRun.cons (Or.inl wp23) st24 (AlongRun.cons (Or.inl wp24) st25 (AlongRun.last (Or.inl wp25)))))))))))))))))))))))))))⟩
  refine ⟨a25, ((run_succ _ 24 _ _ st1).trans ((run_succ _ 23 _ _ st2).trans ((run_succ _ 22 _ _ st3).trans ((run_succ _ 21 _ _ st4).trans ((run_succ _ 20 _ _ st5).trans ((run_succ _ 19 _ _ st6).trans ((run_succ _ 18 _ _ st7).trans ((run_succ _ 17 _ _ st8).trans ((run_succ _ 16 _ _ st9).trans ((run_succ _ 15 _ _ st10).trans ((run_succ _ 14 _ _ st11).trans ((run_succ _ 13 _ _ st12).trans ((run_succ _ 12 _ _ st13).trans ((run_succ _ 11 _ _ st14).trans ((run_succ _ 10 _ _ st15).trans ((run_succ _ 9 _ _ st16).trans ((run_succ _ 8 _ _ st17).trans ((run_succ _ 7 _ _ st18).trans ((run_succ _ 6 _ _ st19).trans ((run_succ _ 5 _ _ st20).trans ((run_succ _ 4 _ _ st21).trans ((run_succ _ 3 _ _ st22).trans ((run_succ _ 2 _ _ st23).trans ((run_succ _ 1 _ _ st24).trans ((run_succ _ 0 _ _ st25).trans rfl))))))))))))))))))))))))), t25, q25, ?_⟩
  refine r25.kcongr rfl ?_
  intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem irq_return_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 182#32) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 4 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.lr ∧ R kc kr a' (irq_return m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 4 a := by
  have q0 : a.pc = base + 182#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_dsb r0 t0
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f182 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 186#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_cpsid_f r1 t1
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f186 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 188#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_cpsid_f t1 r1.hf e2
  have wf2 : a2.faultmask = true := mk2.1
  have wp2 : a2.primask = true := by rw [mk2.2]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_cpsie_i r2 t2
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f188 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 190#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_cpsie_i t2 e3
  have wf3 : a3.faultmask = true := by rw [mk3]; exact wf2
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some _ :=
    step_of (by rw [q3]; exact irq_f190 base c1 c2 u1 u2) (exec_bx_lr t3)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inr wf3) st4 (AlongRun.last (Or.inr wf3))))))⟩
  refine ⟨_, ((run_succ _ 3 _ _ st1).trans ((run_succ _ 2 _ _ st2).trans ((run_succ _ 1 _ _ st3).trans ((run_succ _ 0 _ _ st4).trans rfl)))), rfl, ?_, r3.pcit _ _⟩
  show a3.lr = a.lr
  have l1 : m.lr = ((a3.lr.toNat : Nat) : Int) := r3.lr
  have l0 := hR.lr
  apply BitVec.eq_of_toNat_eq
  omega

theorem irq_to_call_run (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hsp : 128 ≤ a.sp.toNat) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 13 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 38#32 ∧ R 0 (fun _ => 0) a' (irq_to_call m)) ∧
    ∃ a1, step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 ∧ AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 12 a1 := by
  have q0 : a.pc = base + 0#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_cpsid_i r0 t0
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f0 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 2#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_cpsid_i t0 e1
  have wp1 : a1.primask = true := mk1.1
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_push_a r1 t1 (by omega) (fun _ _ _ => rfl) _
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f2 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 6#32 := by rw [p2, q1]; pcn
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_tst_lr r2 t2 (mask := 16) (by decide)
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f6 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 10#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, z4, r4⟩ := sim_it r3 0 8
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact irq_f10 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 12#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have t4' : a4.it = 8#8 := t4.trans (by decide)
  clear t4
  have t4 := t4'
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_vpush_eq r4 t4 (by omega)
  have st5 : step (codeAt base (irqCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact irq_f12 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 16#32 := by rw [p5, q4]; pcn
  have s5' : a4.sp.toNat - 64 ≤ a5.sp.toNat ∧ a5.sp.toNat ≤ a4.sp.toNat := by
    rw [s5]; split_ifs <;> omega
  clear s5
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_mrs_ipsr r5 t5 (rd := 0) (by omega)
  have st6 : step (codeAt base (irqCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact irq_f16 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 20#32 := by rw [p6, q5]; pcn
  have s6' : a6.sp.toNat = a5.sp.toNat := by rw [s6]
  have mk6 := execI_masks e6 (by intros; simp)
  have wp6 : a6.primask = true := by rw [mk6.1]; exact wp5
  obtain ⟨a7, e7, p7, t7, s7, r7⟩ := sim_mrs_psp r6 t6 (rd := 1) (by omega)
  have st7 : step (codeAt base (irqCode c1 c2 u1 u2)) a6 = some a7 :=
    step_of (by rw [q6]; exact irq_f20 base c1 c2 u1 u2) e7
  have q7 : a7.pc = base + 24#32 := by rw [p7, q6]; pcn
  have s7' : a7.sp.toNat = a6.sp.toNat := by rw [s7]
  have mk7 := execI_masks e7 (by intros; simp)
  have wp7 : a7.primask = true := by rw [mk7.1]; exact wp6
  obtain ⟨a8, e8, p8, t8, s8, r8⟩ := sim_mrs_control r7 t7 (rd := 2) (by omega)
  have st8 : step (codeAt base (irqCode c1 c2 u1 u2)) a7 = some a8 :=
    step_of (by rw [q7]; exact irq_f24 base c1 c2 u1 u2) e8
  have q8 : a8.pc = base + 28#32 := by rw [p8, q7]; pcn
  have s8' : a8.sp.toNat = a7.sp.toNat := by rw [s8]
  have mk8 := execI_masks e8 (by intros; simp)
  have wp8 : a8.primask = true := by rw [mk8.1]; exact wp7
  obtain ⟨a9, e9, p9, t9, s9, r9⟩ := sim_mov_r_lr r8 t8 (rd := 3) (by omega)
  have st9 : step (codeAt base (irqCode c1 c2 u1 u2)) a8 = some a9 :=
    step_of (by rw [q8]; exact irq_f28 base c1 c2 u1 u2) e9
  have q9 : a9.pc = base + 30#32 := by rw [p9, q8]; pcn
  have s9' : a9.sp.toNat = a8.sp.toNat := by rw [s9]
  have mk9 := execI_masks e9 (by intros; simp)
  have wp9 : a9.primask = true := by rw [mk9.1]; exact wp8
  obtain ⟨a10, e10, p10, t10, s10, r10⟩ := sim_mov_r_lr r9 t9 (rd := 8) (by omega)
  have st10 : step (codeAt base (irqCode c1 c2 u1 u2)) a9 = some a10 :=
    step_of (by rw [q9]; exact irq_f30 base c1 c2 u1 u2) e10
  have q10 : a10.pc = base + 32#32 := by rw [p10, q9]; pcn
  have s10' : a10.sp.toNat = a9.sp.toNat := by rw [s10]
  have mk10 := execI_masks e10 (by intros; simp)
  have wp10 : a10.primask = true := by rw [mk10.1]; exact wp9
  obtain ⟨a11, e11, p11, t11, s11, r11⟩ := sim_sub_sp r10 t10 (n := 24) (by omega) (by decide)
  have st11 : step (codeAt base (irqCode c1 c2 u1 u2)) a10 = some a11 :=
    step_of (by rw [q10]; exact irq_f32 base c1 c2 u1 u2) e11
  have q11 : a11.pc = base + 34#32 := by rw [p11, q10]; pcn
  have mk11 := execI_masks e11 (by intros; simp)
  have wp11 : a11.primask = true := by rw [mk11.1]; exact wp10
  obtain ⟨a12, e12, p12, t12, s12, r12⟩ := sim_add_r_sp r11 t11 (rd := 4) (n := 8) (by omega) (by omega)
  have st12 : step (codeAt base (irqCode c1 c2 u1 u2)) a11 = some a12 :=
    step_of (by rw [q11]; exact irq_f34 base c1 c2 u1 u2) e12
  have q12 : a12.pc = base + 36#32 := by rw [p12, q11]; pcn
  have s12' : a12.sp.toNat = a11.sp.toNat := by rw [s12]
  have mk12 := execI_masks e12 (by intros; simp)
  have wp12 : a12.primask = true := by rw [mk12.1]; exact wp11
  obtain ⟨a13, e13, p13, t13, s13, r13⟩ := sim_str_sp r12 t12 (rs := 4) (n := 0) (by omega) (by simp [kset]) (by omega) (by decide)
  have st13 : step (codeAt base (irqCode c1 c2 u1 u2)) a12 = some a13 :=
    step_of (by rw [q12]; exact irq_f36 base c1 c2 u1 u2) e13
  have q13 : a13.pc = base + 38#32 := by rw [p13, q12]; pcn
  have s13' : a13.sp.toNat = a12.sp.toNat := by rw [s13]
  have mk13 := execI_masks e13 (by intros; simp)
  have wp13 : a13.primask = true := by rw [mk13.1]; exact wp12
  refine ⟨?_, a1, st1, (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inl wp6) st7 (AlongRun.cons (Or.inl wp7) st8 (AlongRun.cons (Or.inl wp8) st9 (AlongRun.cons (Or.inl wp9) st10 (AlongRun.cons (Or.inl wp10) st11 (AlongRun.cons (Or.inl wp11) st12 (AlongRun.cons (Or.inl wp12) st13 (AlongRun.last (Or.inl wp13))))))))))))))⟩
  refine ⟨a13, ((run_succ _ 12 _ _ st1).trans ((run_succ _ 11 _ _ st2).trans ((run_succ _ 10 _ _ st3).trans ((run_succ _ 9 _ _ st4).trans ((run_succ _ 8 _ _ st5).trans ((run_succ _ 7 _ _ st6).trans ((run_succ _ 6 _ _ st7).trans ((run_succ _ 5 _ _ st8).trans ((run_succ _ 4 _ _ st9).trans ((run_succ _ 3 _ _ st10).trans ((run_succ _ 2 _ _ st11).trans ((run_succ _ 1 _ _ st12).trans ((run_succ _ 0 _ _ st13).trans rfl))))))))))))), t13, q13, ?_⟩
  · refine r13.kcongr rfl ?_
    · intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp_all) | (split_ifs <;> simp_all [kset, kpop])

theorem irq_dispatch_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 138#32)
    (h4 : (a.r 0).toNat % 4 = 0) (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 7 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.r 2 ∧ R 0 (fun _ => 0) a' (irq_dispatch m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 7 a := by
  have q0 : a.pc = base + 138#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_msr_psp r0 t0 (rs := 0) (by omega) rfl h4
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f138 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 142#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  have w1 : m.r 1 + 0 = (((a1.r 1).toNat : Nat) : Int) := r1.r 1 (by omega)
  have w0 : m.r 1 + 0 = (((a.r 1).toNat : Nat) : Int) := hR.r 1 (by omega)
  have hv1 : (a1.r 1).toNat < 8 ∧ (a1.r 1).toNat / 2 % 2 = 0 := ⟨by omega, by omega⟩
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_msr_control r1 t1 (rs := 1) (by omega) hv1
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f142 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 146#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_isb r2 t2
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f146 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 150#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_dsb r3 t3
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact irq_f150 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 154#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_cpsid_f r4 t4
  have st5 : step (codeAt base (irqCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact irq_f154 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 156#32 := by rw [p5, q4]; pcn
  have s5' : a5.sp.toNat = a4.sp.toNat := by rw [s5]
  have mk5 := execI_cpsid_f t4 r4.hf e5
  have wf5 : a5.faultmask = true := mk5.1
  have wp5 : a5.primask = true := by rw [mk5.2]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_cpsie_i r5 t5
  have st6 : step (codeAt base (irqCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact irq_f156 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 158#32 := by rw [p6, q5]; pcn
  have s6' : a6.sp.toNat = a5.sp.toNat := by rw [s6]
  have mk6 := execI_cpsie_i t5 e6
  have wf6 : a6.faultmask = true := by rw [mk6]; exact wf5
  have st7 : step (codeAt base (irqCode c1 c2 u1 u2)) a6 = some _ :=
    step_of (by rw [q6]; exact irq_f158 base c1 c2 u1 u2) (exec_bx_r t6 (by omega))
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inr wf6) st7 (AlongRun.last (Or.inr wf6)))))))))⟩
  refine ⟨_, ((run_succ _ 6 _ _ st1).trans ((run_succ _ 5 _ _ st2).trans ((run_succ _ 4 _ _ st3).trans ((run_succ _ 3 _ _ st4).trans ((run_succ _ 2 _ _ st5).trans ((run_succ _ 1 _ _ st6).trans ((run_succ _ 0 _ _ st7).trans rfl))))))), rfl, ?_, ?_⟩
  · show a6.r 2 = a.r 2
    have l1 : m.r 2 + _ = (((a6.r 2).toNat : Nat) : Int) := r6.r 2 (by omega)
    have l0 := hR.r 2 (by omega)
    apply BitVec.eq_of_toNat_eq
    omega
  · exact r6.pcit _ _

theorem irq_restore_run (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 160#32)
    (hhi : a.sp.toNat + 104 < 4294967296) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 7 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.z = false then base + 192#32 else base + 182#32) ∧
      R 0 (fun _ => 0) a' (irq_restore m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 7 a := by
  have q0 : a.pc = base + 160#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_mov r0 t0 (rd := 12) (rs := 3) (by omega) (by omega)
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f160 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 162#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_tst_r r1 t1 (rn := 8) (mask := 16) (by omega) (by simp [kset]) (by decide)
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact irq_f162 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 166#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, z3, r3⟩ := sim_it r2 0 8
  have st3 : step (codeAt base (irqCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact irq_f166 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 168#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have t3' : a3.it = 8#8 := t3.trans (by decide)
  clear t3
  have t3 := t3'
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_vpop_eq r3 t3 (by omega)
  have st4 : step (codeAt base (irqCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact irq_f168 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 172#32 := by rw [p4, q3]; pcn
  have s4' : a3.sp.toNat ≤ a4.sp.toNat ∧ a4.sp.toNat ≤ a3.sp.toNat + 64 := by
    rw [s4]; split_ifs <;> omega
  clear s4
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_pop_a r4 t4 (by omega) _
  have st5 : step (codeAt base (irqCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact irq_f172 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 176#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_cmp_zero r5 t5 (rn := 12) (by omega) (by simp [kpop, kset])
  have st6 : step (codeAt base (irqCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact irq_f176 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 180#32 := by rw [p6, q5]; pcn
  have s6' : a6.sp.toNat = a5.sp.toNat := by rw [s6]
  have mk6 := execI_masks e6 (by intros; simp)
  have wp6 : a6.primask = true := by rw [mk6.1]; exact wp5
  have st7 : step (codeAt base (irqCode c1 c2 u1 u2)) a6 = some _ :=
    step_of (by rw [q6]; exact irq_f180 base c1 c2 u1 u2) (exec_bne t6 _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inl wp6) st7 (AlongRun.last (Or.inl wp6)))))))))⟩
  refine ⟨_, ((run_succ _ 6 _ _ st1).trans ((run_succ _ 5 _ _ st2).trans ((run_succ _ 4 _ _ st3).trans ((run_succ _ 3 _ _ st4).trans ((run_succ _ 2 _ _ st5).trans ((run_succ _ 1 _ _ st6).trans ((run_succ _ 0 _ _ st7).trans rfl))))))), t6, ?_, ?_⟩
  · show (if a6.z = false then a6.pc + 4#32 + _ else a6.pc + 2#32) = _
    rw [q6]; pcn
  · refine (r6.kcongr rfl ?_).pc _
    · intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem irq_to_unwind_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 192#32)
    (hu : IsBw u1 u2) (hm : a.primask = true) :
    (∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + (198#32 + brOff u1 u2) ∧ R kc (kset kr 0 (kr 12)) a' (irq_to_unwind m)) ∧
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) Msk 2 a := by
  have q0 : a.pc = base + 192#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_mov r0 t0 (rd := 0) (rs := 12) (by omega) (by omega)
  have st1 : step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact irq_f192 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 194#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  have st2 : step (codeAt base (irqCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact irq_f194 base c1 c2 u1 u2 hu) (exec_b t1 _ _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.last (Or.inl wp1))))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show a1.pc + 4#32 + _ = _
  rw [q1]; pcn

theorem unwind_entry_run (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 1 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 2#32 ∧ R kc kr a' (unwind_entry m)) ∧
    ∃ a1, step (codeAt base (unwindCode c1 c2)) a = some a1 ∧ AlongRun (codeAt base (unwindCode c1 c2)) Msk 0 a1 := by
  have q0 : a.pc = base + 0#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_cpsid_i r0 t0
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f0 base c1 c2) e1
  have q1 : a1.pc = base + 2#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_cpsid_i t0 e1
  have wp1 : a1.primask = true := mk1.1
  refine ⟨?_, a1, st1, (AlongRun.last (Or.inl wp1))⟩
  exact ⟨a1, ((run_succ _ 0 _ _ st1).trans rfl), t1, q1, r1⟩

theorem unwind_to_call_run (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 2#32)
    (hsp : 16 ≤ a.sp.toNat) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 6#32 ∧ R kc (kset kr 1 0) a' (unwind_to_call m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 2 a := by
  have q0 : a.pc = base + 2#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_sub_sp r0 t0 (n := 16) (by omega) (by decide)
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f2 base c1 c2) e1
  have q1 : a1.pc = base + 4#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_mov_r_sp r1 t1 (rd := 1) (by omega)
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some a2 :=
    step_of (by rw [q1]; exact unwind_f4 base c1 c2) e2
  have q2 : a2.pc = base + 6#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.last (Or.inl wp2))))⟩
  exact ⟨a2, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), t2, q2, r2⟩

theorem unwind_after_call_run (base : W) (c1 c2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 10#32)
    (hhi : a.sp.toNat + 120 < 4294967296) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 9 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.z then base + 104#32 else base + 34#32) ∧
      R 0 (fun _ => 0) a' (unwind_after_call m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 9 a := by
  have q0 : a.pc = base + 10#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_ldr_sp r0 t0 (rd := 0) (n := 0) (by omega) (by omega) (by decide)
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f10 base c1 c2) e1
  have q1 : a1.pc = base + 12#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_ldr_sp r1 t1 (rd := 1) (n := 4) (by omega) (by omega) (by decide)
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some a2 :=
    step_of (by rw [q1]; exact unwind_f12 base c1 c2) e2
  have q2 : a2.pc = base + 14#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_ldr_sp r2 t2 (rd := 2) (n := 8) (by omega) (by omega) (by decide)
  have st3 : step (codeAt base (unwindCode c1 c2)) a2 = some a3 :=
    step_of (by rw [q2]; exact unwind_f14 base c1 c2) e3
  have q3 : a3.pc = base + 16#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_ldr_sp r3 t3 (rd := 12) (n := 12) (by omega) (by omega) (by decide)
  have st4 : step (codeAt base (unwindCode c1 c2)) a3 = some a4 :=
    step_of (by rw [q3]; exact unwind_f16 base c1 c2) e4
  have q4 : a4.pc = base + 20#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_add_sp r4 t4 (n := 16) (by omega) (by decide)
  have st5 : step (codeAt base (unwindCode c1 c2)) a4 = some a5 :=
    step_of (by rw [q4]; exact unwind_f20 base c1 c2) e5
  have q5 : a5.pc = base + 22#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_tst_r r5 t5 (rn := 2) (mask := 16) (by omega) (by simp [kset]) (by decide)
  have st6 : step (codeAt base (unwindCode c1 c2)) a5 = some a6 :=
    step_of (by rw [q5]; exact unwind_f22 base c1 c2) e6
  have q6 : a6.pc = base + 26#32 := by rw [p6, q5]; pcn
  have s6' : a6.sp.toNat = a5.sp.toNat := by rw [s6]
  have mk6 := execI_masks e6 (by intros; simp)
  have wp6 : a6.primask = true := by rw [mk6.1]; exact wp5
  obtain ⟨a7, e7, p7, t7, s7, z7, r7⟩ := sim_it r6 0 8
  have st7 : step (codeAt base (unwindCode c1 c2)) a6 = some a7 :=
    step_of (by rw [q6]; exact unwind_f26 base c1 c2) e7
  have q7 : a7.pc = base + 28#32 := by rw [p7, q6]; pcn
  have s7' : a7.sp.toNat = a6.sp.toNat := by rw [s7]
  have t7' : a7.it = 8#8 := t7.trans (by decide)
  clear t7
  have t7 := t7'
  have mk7 := execI_masks e7 (by intros; simp)
  have wp7 : a7.primask = true := by rw [mk7.1]; exact wp6
  obtain ⟨a8, e8, p8, t8, s8, r8⟩ := sim_vpop_eq r7 t7 (by omega)
  have st8 : step (codeAt base (unwindCode c1 c2)) a7 = some a8 :=
    step_of (by rw [q7]; exact unwind_f28 base c1 c2) e8
  have q8 : a8.pc = base + 32#32 := by rw [p8, q7]; pcn
  have s8' : a7.sp.toNat ≤ a8.sp.toNat ∧ a8.sp.toNat ≤ a7.sp.toNat + 64 := by
    rw [s8]; split_ifs <;> omega
  clear s8
  have mk8 := execI_masks e8 (by intros; simp)
  have wp8 : a8.primask = true := by rw [mk8.1]; exact wp7
  have st9 : step (codeAt base (unwindCode c1 c2)) a8 = some _ :=
    step_of (by rw [q8]; exact unwind_f32 base c1 c2) (exec_beq t8 _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inl wp6) st7 (AlongRun.cons (Or.inl wp7) st8 (AlongRun.cons (Or.inl wp8) st9 (AlongRun.last (Or.inl wp8)))))))))))⟩
  refine ⟨_, ((run_succ _ 8 _ _ st1).trans ((run_succ _ 7 _ _ st2).trans ((run_succ _ 6 _ _ st3).trans ((run_succ _ 5 _ _ st4).trans ((run_succ _ 4 _ _ st5).trans ((run_succ _ 3 _ _ st6).trans ((run_succ _ 2 _ _ st7).trans ((run_succ _ 1 _ _ st8).trans ((run_succ _ 0 _ _ st9).trans rfl))))))))), t8, ?_, ?_⟩
  · show (if a8.z then a8.pc + 4#32 + _ else a8.pc + 2#32) = _
    rw [q8]; pcn
  · refine (r8.kcongr rfl ?_).pc _
    intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

set_option maxHeartbeats 4000000 in
theorem unwind_clear_run (base : W) (c1 c2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 34#32) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 18 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 104#32 ∧ R 0 (fun _ => 0) a' (unwind_clear m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 18 a := by
  have q0 : a.pc = base + 34#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_movs_zero r0 t0 (rd := 3) (by omega)
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f34 base c1 c2) e1
  have q1 : a1.pc = base + 36#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_vmov_d r1 t1 (d := 0) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some a2 :=
    step_of (by rw [q1]; exact unwind_f36 base c1 c2) e2
  have q2 : a2.pc = base + 40#32 := by rw [p2, q1]; pcn
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_vmov_d r2 t2 (d := 1) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st3 : step (codeAt base (unwindCode c1 c2)) a2 = some a3 :=
    step_of (by rw [q2]; exact unwind_f40 base c1 c2) e3
  have q3 : a3.pc = base + 44#32 := by rw [p3, q2]; pcn
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_vmov_d r3 t3 (d := 2) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st4 : step (codeAt base (unwindCode c1 c2)) a3 = some a4 :=
    step_of (by rw [q3]; exact unwind_f44 base c1 c2) e4
  have q4 : a4.pc = base + 48#32 := by rw [p4, q3]; pcn
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_vmov_d r4 t4 (d := 3) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st5 : step (codeAt base (unwindCode c1 c2)) a4 = some a5 :=
    step_of (by rw [q4]; exact unwind_f48 base c1 c2) e5
  have q5 : a5.pc = base + 52#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_vmov_d r5 t5 (d := 4) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st6 : step (codeAt base (unwindCode c1 c2)) a5 = some a6 :=
    step_of (by rw [q5]; exact unwind_f52 base c1 c2) e6
  have q6 : a6.pc = base + 56#32 := by rw [p6, q5]; pcn
  have mk6 := execI_masks e6 (by intros; simp)
  have wp6 : a6.primask = true := by rw [mk6.1]; exact wp5
  obtain ⟨a7, e7, p7, t7, s7, r7⟩ := sim_vmov_d r6 t6 (d := 5) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st7 : step (codeAt base (unwindCode c1 c2)) a6 = some a7 :=
    step_of (by rw [q6]; exact unwind_f56 base c1 c2) e7
  have q7 : a7.pc = base + 60#32 := by rw [p7, q6]; pcn
  have mk7 := execI_masks e7 (by intros; simp)
  have wp7 : a7.primask = true := by rw [mk7.1]; exact wp6
  obtain ⟨a8, e8, p8, t8, s8, r8⟩ := sim_vmov_d r7 t7 (d := 6) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st8 : step (codeAt base (unwindCode c1 c2)) a7 = some a8 :=
    step_of (by rw [q7]; exact unwind_f60 base c1 c2) e8
  have q8 : a8.pc = base + 64#32 := by rw [p8, q7]; pcn
  have mk8 := execI_masks e8 (by intros; simp)
  have wp8 : a8.primask = true := by rw [mk8.1]; exact wp7
  obtain ⟨a9, e9, p9, t9, s9, r9⟩ := sim_vmov_d r8 t8 (d := 7) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st9 : step (codeAt base (unwindCode c1 c2)) a8 = some a9 :=
    step_of (by rw [q8]; exact unwind_f64 base c1 c2) e9
  have q9 : a9.pc = base + 68#32 := by rw [p9, q8]; pcn
  have mk9 := execI_masks e9 (by intros; simp)
  have wp9 : a9.primask = true := by rw [mk9.1]; exact wp8
  obtain ⟨a10, e10, p10, t10, s10, r10⟩ := sim_vmov_d r9 t9 (d := 8) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st10 : step (codeAt base (unwindCode c1 c2)) a9 = some a10 :=
    step_of (by rw [q9]; exact unwind_f68 base c1 c2) e10
  have q10 : a10.pc = base + 72#32 := by rw [p10, q9]; pcn
  have mk10 := execI_masks e10 (by intros; simp)
  have wp10 : a10.primask = true := by rw [mk10.1]; exact wp9
  obtain ⟨a11, e11, p11, t11, s11, r11⟩ := sim_vmov_d r10 t10 (d := 9) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st11 : step (codeAt base (unwindCode c1 c2)) a10 = some a11 :=
    step_of (by rw [q10]; exact unwind_f72 base c1 c2) e11
  have q11 : a11.pc = base + 76#32 := by rw [p11, q10]; pcn
  have mk11 := execI_masks e11 (by intros; simp)
  have wp11 : a11.primask = true := by rw [mk11.1]; exact wp10
  obtain ⟨a12, e12, p12, t12, s12, r12⟩ := sim_vmov_d r11 t11 (d := 10) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st12 : step (codeAt base (unwindCode c1 c2)) a11 = some a12 :=
    step_of (by rw [q11]; exact unwind_f76 base c1 c2) e12
  have q12 : a12.pc = base + 80#32 := by rw [p12, q11]; pcn
  have mk12 := execI_masks e12 (by intros; simp)
  have wp12 : a12.primask = true := by rw [mk12.1]; exact wp11
  obtain ⟨a13, e13, p13, t13, s13, r13⟩ := sim_vmov_d r12 t12 (d := 11) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st13 : step (codeAt base (unwindCode c1 c2)) a12 = some a13 :=
    step_of (by rw [q12]; exact unwind_f80 base c1 c2) e13
  have q13 : a13.pc = base + 84#32 := by rw [p13, q12]; pcn
  have mk13 := execI_masks e13 (by intros; simp)
  have wp13 : a13.primask = true := by rw [mk13.1]; exact wp12
  obtain ⟨a14, e14, p14, t14, s14, r14⟩ := sim_vmov_d r13 t13 (d := 12) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st14 : step (codeAt base (unwindCode c1 c2)) a13 = some a14 :=
    step_of (by rw [q13]; exact unwind_f84 base c1 c2) e14
  have q14 : a14.pc = base + 88#32 := by rw [p14, q13]; pcn
  have mk14 := execI_masks e14 (by intros; simp)
  have wp14 : a14.primask = true := by rw [mk14.1]; exact wp13
  obtain ⟨a15, e15, p15, t15, s15, r15⟩ := sim_vmov_d r14 t14 (d := 13) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st15 : step (codeAt base (unwindCode c1 c2)) a14 = some a15 :=
    step_of (by rw [q14]; exact unwind_f88 base c1 c2) e15
  have q15 : a15.pc = base + 92#32 := by rw [p15, q14]; pcn
  have mk15 := execI_masks e15 (by intros; simp)
  have wp15 : a15.primask = true := by rw [mk15.1]; exact wp14
  obtain ⟨a16, e16, p16, t16, s16, r16⟩ := sim_vmov_d r15 t15 (d := 14) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st16 : step (codeAt base (unwindCode c1 c2)) a15 = some a16 :=
    step_of (by rw [q15]; exact unwind_f92 base c1 c2) e16
  have q16 : a16.pc = base + 96#32 := by rw [p16, q15]; pcn
  have mk16 := execI_masks e16 (by intros; simp)
  have wp16 : a16.primask = true := by rw [mk16.1]; exact wp15
  obtain ⟨a17, e17, p17, t17, s17, r17⟩ := sim_vmov_d r16 t16 (d := 15) (rt := 3) (rt2 := 3) (by omega) (by omega) (by simp [kset]) (by simp [kset])
  have st17 : step (codeAt base (unwindCode c1 c2)) a16 = some a17 :=
    step_of (by rw [q16]; exact unwind_f96 base c1 c2) e17
  have q17 : a17.pc = base + 100#32 := by rw [p17, q16]; pcn
  have mk17 := execI_masks e17 (by intros; simp)
  have wp17 : a17.primask = true := by rw [mk17.1]; exact wp16
  obtain ⟨a18, e18, p18, t18, s18, r18⟩ := sim_vmsr r17 t17 (rt := 3) (by omega) (by simp [kset]) (by simp [vmov_r, i_movs, setr])
  have st18 : step (codeAt base (unwindCode c1 c2)) a17 = some a18 :=
    step_of (by rw [q17]; exact unwind_f100 base c1 c2) e18
  have q18 : a18.pc = base + 104#32 := by rw [p18, q17]; pcn
  have mk18 := execI_masks e18 (by intros; simp)
  have wp18 : a18.primask = true := by rw [mk18.1]; exact wp17
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.cons (Or.inl wp6) st7 (AlongRun.cons (Or.inl wp7) st8 (AlongRun.cons (Or.inl wp8) st9 (AlongRun.cons (Or.inl wp9) st10 (AlongRun.cons (Or.inl wp10) st11 (AlongRun.cons (Or.inl wp11) st12 (AlongRun.cons (Or.inl wp12) st13 (AlongRun.cons (Or.inl wp13) st14 (AlongRun.cons (Or.inl wp14) st15 (AlongRun.cons (Or.inl wp15) st16 (AlongRun.cons (Or.inl wp16) st17 (AlongRun.cons (Or.inl wp17) st18 (AlongRun.last (Or.inl wp18))))))))))))))))))))⟩
  refine ⟨a18, ((run_succ _ 17 _ _ st1).trans ((run_succ _ 16 _ _ st2).trans ((run_succ _ 15 _ _ st3).trans ((run_succ _ 14 _ _ st4).trans ((run_succ _ 13 _ _ st5).trans ((run_succ _ 12 _ _ st6).trans ((run_succ _ 11 _ _ st7).trans ((run_succ _ 10 _ _ st8).trans ((run_succ _ 9 _ _ st9).trans ((run_succ _ 8 _ _ st10).trans ((run_succ _ 7 _ _ st11).trans ((run_succ _ 6 _ _ st12).trans ((run_succ _ 5 _ _ st13).trans ((run_succ _ 4 _ _ st14).trans ((run_succ _ 3 _ _ st15).trans ((run_succ _ 2 _ _ st16).trans ((run_succ _ 1 _ _ st17).trans ((run_succ _ 0 _ _ st18).trans rfl)))))))))))))))))), t18, q18, ?_⟩
  refine r18.kcongr rfl ?_
  intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem unwind_rest_run (base : W) (c1 c2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 104#32)
    (hhi : a.sp.toNat + 40 < 4294967296) (h4 : (a.r 0).toNat % 4 = 0)
    (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 6 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.z = false then base + 136#32 else base + 126#32) ∧
      R 0 (fun _ => 0) a' (unwind_rest m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 6 a := by
  have q0 : a.pc = base + 104#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_pop_a r0 t0 (by omega) _
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f104 base c1 c2) e1
  have q1 : a1.pc = base + 108#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  have k0 : kpop (fun _ => (0 : Int)) 0 = 0 := by simp [kpop]
  have k1 : kpop (fun _ => (0 : Int)) 1 = 0 := by simp [kpop]
  have x0 : (a1.r 0).toNat = (a.r 0).toNat := by
    have y1 := r1.r 0 (by omega)
    have y0 := hR.r 0 (by omega)
    have e : (i_pop_r3_r11_lr m).r 0 = m.r 0 := by simp [i_pop_r3_r11_lr]
    rw [e, k0] at y1
    omega
  have x1 : (a1.r 1).toNat = (a.r 1).toNat := by
    have y1 := r1.r 1 (by omega)
    have y0 := hR.r 1 (by omega)
    have e : (i_pop_r3_r11_lr m).r 1 = m.r 1 := by simp [i_pop_r3_r11_lr]
    rw [e, k1] at y1
    omega
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_msr_psp r1 t1 (rs := 0) (by omega) k0 (by omega)
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some a2 :=
    step_of (by rw [q1]; exact unwind_f108 base c1 c2) e2
  have q2 : a2.pc = base + 112#32 := by rw [p2, q1]; pcn
  have mk2 := execI_masks e2 (by intros; simp)
  have wp2 : a2.primask = true := by rw [mk2.1]; exact wp1
  have x2 : (a2.r 1).toNat = (a1.r 1).toNat := by
    have y2 := r2.r 1 (by omega)
    have y1 := r1.r 1 (by omega)
    have e : (((a2.r 1).toNat : Nat) : Int) = (((a1.r 1).toNat : Nat) : Int) := by
      rw [← y2, ← y1]; rfl
    omega
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_msr_control r2 t2 (rs := 1) (by omega) ⟨by omega, by omega⟩
  have st3 : step (codeAt base (unwindCode c1 c2)) a2 = some a3 :=
    step_of (by rw [q2]; exact unwind_f112 base c1 c2) e3
  have q3 : a3.pc = base + 116#32 := by rw [p3, q2]; pcn
  have mk3 := execI_masks e3 (by intros; simp)
  have wp3 : a3.primask = true := by rw [mk3.1]; exact wp2
  obtain ⟨a4, e4, p4, t4, s4, r4⟩ := sim_isb r3 t3
  have st4 : step (codeAt base (unwindCode c1 c2)) a3 = some a4 :=
    step_of (by rw [q3]; exact unwind_f116 base c1 c2) e4
  have q4 : a4.pc = base + 120#32 := by rw [p4, q3]; pcn
  have mk4 := execI_masks e4 (by intros; simp)
  have wp4 : a4.primask = true := by rw [mk4.1]; exact wp3
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_cmp_zero r4 t4 (rn := 12) (by omega) (by simp [kpop])
  have st5 : step (codeAt base (unwindCode c1 c2)) a4 = some a5 :=
    step_of (by rw [q4]; exact unwind_f120 base c1 c2) e5
  have q5 : a5.pc = base + 124#32 := by rw [p5, q4]; pcn
  have mk5 := execI_masks e5 (by intros; simp)
  have wp5 : a5.primask = true := by rw [mk5.1]; exact wp4
  have st6 : step (codeAt base (unwindCode c1 c2)) a5 = some _ :=
    step_of (by rw [q5]; exact unwind_f124 base c1 c2) (exec_bne t5 _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inl wp3) st4 (AlongRun.cons (Or.inl wp4) st5 (AlongRun.cons (Or.inl wp5) st6 (AlongRun.last (Or.inl wp5))))))))⟩
  refine ⟨_, ((run_succ _ 5 _ _ st1).trans ((run_succ _ 4 _ _ st2).trans ((run_succ _ 3 _ _ st3).trans ((run_succ _ 2 _ _ st4).trans ((run_succ _ 1 _ _ st5).trans ((run_succ _ 0 _ _ st6).trans rfl)))))), t5, ?_, ?_⟩
  · show (if a5.z = false then a5.pc + 4#32 + _ else a5.pc + 2#32) = _
    rw [q5]; pcn
  · refine (r5.kcongr k1 ?_).pc _
    intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem unwind_exit_run (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 126#32) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 4 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.r 2 ∧ R kc kr a' (unwind_exit m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 4 a := by
  have q0 : a.pc = base + 126#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_dsb r0 t0
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f126 base c1 c2) e1
  have q1 : a1.pc = base + 130#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_cpsid_f r1 t1
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some a2 :=
    step_of (by rw [q1]; exact unwind_f130 base c1 c2) e2
  have q2 : a2.pc = base + 132#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_cpsid_f t1 r1.hf e2
  have wf2 : a2.faultmask = true := mk2.1
  have wp2 : a2.primask = true := by rw [mk2.2]; exact wp1
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_cpsie_i r2 t2
  have st3 : step (codeAt base (unwindCode c1 c2)) a2 = some a3 :=
    step_of (by rw [q2]; exact unwind_f132 base c1 c2) e3
  have q3 : a3.pc = base + 134#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_cpsie_i t2 e3
  have wf3 : a3.faultmask = true := by rw [mk3]; exact wf2
  have st4 : step (codeAt base (unwindCode c1 c2)) a3 = some _ :=
    step_of (by rw [q3]; exact unwind_f134 base c1 c2) (exec_bx_r t3 (by omega))
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.cons (Or.inl wp2) st3 (AlongRun.cons (Or.inr wf3) st4 (AlongRun.last (Or.inr wf3))))))⟩
  refine ⟨_, ((run_succ _ 3 _ _ st1).trans ((run_succ _ 2 _ _ st2).trans ((run_succ _ 1 _ _ st3).trans ((run_succ _ 0 _ _ st4).trans rfl)))), rfl, ?_, r3.pcit _ _⟩
  · show a3.r 2 = a.r 2
    have l1 : m.r 2 + _ = (((a3.r 2).toNat : Nat) : Int) := r3.r 2 (by omega)
    have l0 := hR.r 2 (by omega)
    apply BitVec.eq_of_toNat_eq
    omega

theorem unwind_again_run (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 136#32) (hm : a.primask = true) :
    (∃ a', run (codeAt base (unwindCode c1 c2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 2#32 ∧ R kc (kset kr 0 (kr 12)) a' (unwind_again m)) ∧
    AlongRun (codeAt base (unwindCode c1 c2)) Msk 2 a := by
  have q0 : a.pc = base + 136#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have wp0 : a.primask = true := hm
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_mov r0 t0 (rd := 0) (rs := 12) (by omega) (by omega)
  have st1 : step (codeAt base (unwindCode c1 c2)) a = some a1 :=
    step_of (by rw [q0]; exact unwind_f136 base c1 c2) e1
  have q1 : a1.pc = base + 138#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have wp1 : a1.primask = true := by rw [mk1.1]; exact wp0
  have st2 : step (codeAt base (unwindCode c1 c2)) a1 = some _ :=
    step_of (by rw [q1]; exact unwind_f138 base c1 c2) (exec_b t1 _ _)
  refine ⟨?_, (AlongRun.cons (Or.inl wp0) st1 (AlongRun.cons (Or.inl wp1) st2 (AlongRun.last (Or.inl wp1))))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show a1.pc + 4#32 + _ = _
  rw [q1]; pcn

theorem svc_to_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hsp : 8 ≤ a.sp.toNat) :
    (∃ a', run (codeAt base (svcCode c1 c2 u1 u2)) 6 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 18#32 ∧ R kc (fun _ => 0) a' (svc_to_call m)) ∧
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (EqM a) 6 a := by
  have q0 : a.pc = base + 0#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_tst_lr r0 t0 (mask := 4) (by decide)
  have st1 : step (codeAt base (svcCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact svc_f0 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 4#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  obtain ⟨a2, e2, p2, t2, s2, z2, r2⟩ := sim_it r1 0 12
  have st2 : step (codeAt base (svcCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact svc_f4 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 6#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have t2' : a2.it = 12#8 := t2.trans (by decide)
  clear t2
  have t2 := t2'
  have mk2 := execI_masks e2 (by intros; simp)
  have we2 : EqM a a2 := ⟨mk2.1.trans we1.1, mk2.2.trans we1.2⟩
  obtain ⟨a3, e3, p3, t3, s3, z3, r3⟩ := sim_mrs_msp_eq r2 t2 (rd := 0) (by omega)
  have st3 : step (codeAt base (svcCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact svc_f6 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 10#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have we3 : EqM a a3 := ⟨mk3.1.trans we2.1, mk3.2.trans we2.2⟩
  obtain ⟨a4, e4, p4, t4, s4, z4, r4⟩ := sim_mrs_psp_ne r3 t3 (by decide) (by decide) (by decide : itAdvance 24#8 = 0#8) (rd := 0) (by omega)
  have st4 : step (codeAt base (svcCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact svc_f10 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 14#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have mk4 := execI_masks e4 (by intros; simp)
  have we4 : EqM a a4 := ⟨mk4.1.trans we3.1, mk4.2.trans we3.2⟩
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_mov_r_lr r4 t4 (rd := 1) (by omega)
  have st5 : step (codeAt base (svcCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact svc_f14 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 16#32 := by rw [p5, q4]; pcn
  have s5' : a5.sp.toNat = a4.sp.toNat := by rw [s5]
  have mk5 := execI_masks e5 (by intros; simp)
  have we5 : EqM a a5 := ⟨mk5.1.trans we4.1, mk5.2.trans we4.2⟩
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_push_b r5 t5 (by omega) (by simp only [kset]; split_ifs <;> rfl) _
  have st6 : step (codeAt base (svcCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact svc_f16 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 18#32 := by rw [p6, q5]; pcn
  have mk6 := execI_masks e6 (by intros; simp)
  have we6 : EqM a a6 := ⟨mk6.1.trans we5.1, mk6.2.trans we5.2⟩
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.cons we2 st3 (AlongRun.cons we3 st4 (AlongRun.cons we4 st5 (AlongRun.cons we5 st6 (AlongRun.last we6)))))))⟩
  refine ⟨a6, ((run_succ _ 5 _ _ st1).trans ((run_succ _ 4 _ _ st2).trans ((run_succ _ 3 _ _ st3).trans ((run_succ _ 2 _ _ st4).trans ((run_succ _ 1 _ _ st5).trans ((run_succ _ 0 _ _ st6).trans rfl)))))), t6, q6, r6.kcongr rfl ?_⟩
  intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem svc_after_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 22#32)
    (hhi : a.sp.toNat + 8 < 4294967296) :
    (∃ a', run (codeAt base (svcCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.r 0 = 0#32 then base + 32#32 else base + 28#32) ∧
      R kc (kset kr 4 0) a' (kentry_after_call m)) ∧
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 22#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_pop_b r0 t0 (by omega) _
  have st1 : step (codeAt base (svcCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact svc_f22 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 26#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (svcCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact svc_f26 base c1 c2 u1 u2) (exec_cbz t1 (by omega) _)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show (if a1.r 0 = 0#32 then a1.pc + 4#32 + _ else a1.pc + 2#32) = _
  rw [q1]; pcn

theorem svc_return_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 32#32) :
    (∃ a', run (codeAt base (svcCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.lr ∧ R kc kr a' (kentry_return m)) ∧
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 32#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_dsb r0 t0
  have st1 : step (codeAt base (svcCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact svc_f32 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 36#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (svcCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact svc_f36 base c1 c2 u1 u2) (exec_bx_lr t1)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show a1.lr = a.lr
  have l1 : m.lr = ((a1.lr.toNat : Nat) : Int) := r1.lr
  have l0 := hR.lr
  apply BitVec.eq_of_toNat_eq
  omega

theorem svc_to_unwind_step (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 28#32) (hu : IsBw u1 u2) :
    step (codeAt base (svcCode c1 c2 u1 u2)) a = some { a with pc := base + (32#32 + brOff u1 u2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact svc_f28 base c1 c2 u1 u2 hu) (exec_b hit _ _)
  rw [e, hpc]
  pcn

theorem mm_after_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 32#32)
    (hhi : a.sp.toNat + 8 < 4294967296) :
    (∃ a', run (codeAt base (mmCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.r 0 = 0#32 then base + 42#32 else base + 38#32) ∧
      R kc (kset kr 4 0) a' (kentry_after_call m)) ∧
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 32#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_pop_b r0 t0 (by omega) _
  have st1 : step (codeAt base (mmCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact mm_f32 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 36#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (mmCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact mm_f36 base c1 c2 u1 u2) (exec_cbz t1 (by omega) _)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show (if a1.r 0 = 0#32 then a1.pc + 4#32 + _ else a1.pc + 2#32) = _
  rw [q1]; pcn

theorem mm_return_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 42#32) :
    (∃ a', run (codeAt base (mmCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.lr ∧ R kc kr a' (kentry_return m)) ∧
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 42#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_dsb r0 t0
  have st1 : step (codeAt base (mmCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact mm_f42 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 46#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (mmCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact mm_f46 base c1 c2 u1 u2) (exec_bx_lr t1)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show a1.lr = a.lr
  have l1 : m.lr = ((a1.lr.toNat : Nat) : Int) := r1.lr
  have l0 := hR.lr
  apply BitVec.eq_of_toNat_eq
  omega

theorem mm_to_unwind_step (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 38#32) (hu : IsBw u1 u2) :
    step (codeAt base (mmCode c1 c2 u1 u2)) a = some { a with pc := base + (42#32 + brOff u1 u2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact mm_f38 base c1 c2 u1 u2 hu) (exec_b hit _ _)
  rw [e, hpc]
  pcn

theorem fault_after_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 18#32)
    (hhi : a.sp.toNat + 8 < 4294967296) :
    (∃ a', run (codeAt base (faultCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = (if a'.r 0 = 0#32 then base + 28#32 else base + 24#32) ∧
      R kc (kset kr 4 0) a' (kentry_after_call m)) ∧
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 18#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_pop_b r0 t0 (by omega) _
  have st1 : step (codeAt base (faultCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact fault_f18 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 22#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (faultCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact fault_f22 base c1 c2 u1 u2) (exec_cbz t1 (by omega) _)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show (if a1.r 0 = 0#32 then a1.pc + 4#32 + _ else a1.pc + 2#32) = _
  rw [q1]; pcn

theorem fault_return_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M}
    (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 28#32) :
    (∃ a', run (codeAt base (faultCode c1 c2 u1 u2)) 2 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = a.lr ∧ R kc kr a' (kentry_return m)) ∧
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (EqM a) 2 a := by
  have q0 : a.pc = base + 28#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_dsb r0 t0
  have st1 : step (codeAt base (faultCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact fault_f28 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 32#32 := by rw [p1, q0]; pcn
  have s1' : a1.sp.toNat = a.sp.toNat := by rw [s1]
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  have st2 : step (codeAt base (faultCode c1 c2 u1 u2)) a1 = some _ :=
    step_of (by rw [q1]; exact fault_f32 base c1 c2 u1 u2) (exec_bx_lr t1)
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.last we1)))⟩
  refine ⟨_, ((run_succ _ 1 _ _ st1).trans ((run_succ _ 0 _ _ st2).trans rfl)), rfl, ?_, r1.pcit _ _⟩
  show a1.lr = a.lr
  have l1 : m.lr = ((a1.lr.toNat : Nat) : Int) := r1.lr
  have l0 := hR.lr
  apply BitVec.eq_of_toNat_eq
  omega

theorem fault_to_unwind_step (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 24#32) (hu : IsBw u1 u2) :
    step (codeAt base (faultCode c1 c2 u1 u2)) a = some { a with pc := base + (28#32 + brOff u1 u2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact fault_f24 base c1 c2 u1 u2 hu) (exec_b hit _ _)
  rw [e, hpc]
  pcn

theorem fault_to_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hsp : 8 ≤ a.sp.toNat) :
    (∃ a', run (codeAt base (faultCode c1 c2 u1 u2)) 5 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 14#32 ∧ R kc (fun _ => 0) a' (fault_to_call m)) ∧
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (EqM a) 5 a := by
  have q0 : a.pc = base + 0#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_push_b r0 t0 (by omega) rfl _
  have st1 : step (codeAt base (faultCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact fault_f0 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 2#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_mrs_primask r1 t1 (rd := 0) (by omega)
  have st2 : step (codeAt base (faultCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact fault_f2 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 6#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have we2 : EqM a a2 := ⟨mk2.1.trans we1.1, mk2.2.trans we1.2⟩
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_tst_lr r2 t2 (mask := 8) (by decide)
  have st3 : step (codeAt base (faultCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact fault_f6 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 10#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have we3 : EqM a a3 := ⟨mk3.1.trans we2.1, mk3.2.trans we2.2⟩
  obtain ⟨a4, e4, p4, t4, s4, z4, r4⟩ := sim_it r3 0 8
  have st4 : step (codeAt base (faultCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact fault_f10 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 12#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have t4' : a4.it = 8#8 := t4.trans (by decide)
  clear t4
  have t4 := t4'
  have mk4 := execI_masks e4 (by intros; simp)
  have we4 : EqM a a4 := ⟨mk4.1.trans we3.1, mk4.2.trans we3.2⟩
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_mov_imm_eq r4 t4 (rd := 0) (n := 1) (by omega) (by decide)
  have st5 : step (codeAt base (faultCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact fault_f12 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 14#32 := by rw [p5, q4]; pcn
  have s5' : a5.sp.toNat = a4.sp.toNat := by rw [s5]
  have mk5 := execI_masks e5 (by intros; simp)
  have we5 : EqM a a5 := ⟨mk5.1.trans we4.1, mk5.2.trans we4.2⟩
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.cons we2 st3 (AlongRun.cons we3 st4 (AlongRun.cons we4 st5 (AlongRun.last we5))))))⟩
  refine ⟨a5, ((run_succ _ 4 _ _ st1).trans ((run_succ _ 3 _ _ st2).trans ((run_succ _ 2 _ _ st3).trans ((run_succ _ 1 _ _ st4).trans ((run_succ _ 0 _ _ st5).trans rfl))))), t5, q5, r5.kcongr rfl ?_⟩
  intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

theorem mm_to_call_run (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hsp : 8 ≤ a.sp.toNat) :
    (∃ a', run (codeAt base (mmCode c1 c2 u1 u2)) 10 a = some a' ∧ a'.it = 0#8 ∧
      a'.pc = base + 28#32 ∧ R kc (fun _ => 0) a' (mm_to_call m)) ∧
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (EqM a) 10 a := by
  have q0 : a.pc = base + 0#32 := hpc
  have t0 : a.it = 0#8 := hit
  have r0 := hR
  have we0 : EqM a a := ⟨rfl, rfl⟩
  obtain ⟨a1, e1, p1, t1, s1, r1⟩ := sim_push_b r0 t0 (by omega) rfl _
  have st1 : step (codeAt base (mmCode c1 c2 u1 u2)) a = some a1 :=
    step_of (by rw [q0]; exact mm_f0 base c1 c2 u1 u2) e1
  have q1 : a1.pc = base + 2#32 := by rw [p1, q0]; pcn
  have mk1 := execI_masks e1 (by intros; simp)
  have we1 : EqM a a1 := ⟨mk1.1.trans we0.1, mk1.2.trans we0.2⟩
  obtain ⟨a2, e2, p2, t2, s2, r2⟩ := sim_mrs_primask r1 t1 (rd := 0) (by omega)
  have st2 : step (codeAt base (mmCode c1 c2 u1 u2)) a1 = some a2 :=
    step_of (by rw [q1]; exact mm_f2 base c1 c2 u1 u2) e2
  have q2 : a2.pc = base + 6#32 := by rw [p2, q1]; pcn
  have s2' : a2.sp.toNat = a1.sp.toNat := by rw [s2]
  have mk2 := execI_masks e2 (by intros; simp)
  have we2 : EqM a a2 := ⟨mk2.1.trans we1.1, mk2.2.trans we1.2⟩
  obtain ⟨a3, e3, p3, t3, s3, r3⟩ := sim_tst_lr r2 t2 (mask := 8) (by decide)
  have st3 : step (codeAt base (mmCode c1 c2 u1 u2)) a2 = some a3 :=
    step_of (by rw [q2]; exact mm_f6 base c1 c2 u1 u2) e3
  have q3 : a3.pc = base + 10#32 := by rw [p3, q2]; pcn
  have s3' : a3.sp.toNat = a2.sp.toNat := by rw [s3]
  have mk3 := execI_masks e3 (by intros; simp)
  have we3 : EqM a a3 := ⟨mk3.1.trans we2.1, mk3.2.trans we2.2⟩
  obtain ⟨a4, e4, p4, t4, s4, z4, r4⟩ := sim_it r3 0 8
  have st4 : step (codeAt base (mmCode c1 c2 u1 u2)) a3 = some a4 :=
    step_of (by rw [q3]; exact mm_f10 base c1 c2 u1 u2) e4
  have q4 : a4.pc = base + 12#32 := by rw [p4, q3]; pcn
  have s4' : a4.sp.toNat = a3.sp.toNat := by rw [s4]
  have t4' : a4.it = 8#8 := t4.trans (by decide)
  clear t4
  have t4 := t4'
  have mk4 := execI_masks e4 (by intros; simp)
  have we4 : EqM a a4 := ⟨mk4.1.trans we3.1, mk4.2.trans we3.2⟩
  obtain ⟨a5, e5, p5, t5, s5, r5⟩ := sim_mov_imm_eq r4 t4 (rd := 0) (n := 1) (by omega) (by decide)
  have st5 : step (codeAt base (mmCode c1 c2 u1 u2)) a4 = some a5 :=
    step_of (by rw [q4]; exact mm_f12 base c1 c2 u1 u2) e5
  have q5 : a5.pc = base + 14#32 := by rw [p5, q4]; pcn
  have s5' : a5.sp.toNat = a4.sp.toNat := by rw [s5]
  have mk5 := execI_masks e5 (by intros; simp)
  have we5 : EqM a a5 := ⟨mk5.1.trans we4.1, mk5.2.trans we4.2⟩
  obtain ⟨a6, e6, p6, t6, s6, r6⟩ := sim_tst_lr r5 t5 (mask := 4) (by decide)
  have st6 : step (codeAt base (mmCode c1 c2 u1 u2)) a5 = some a6 :=
    step_of (by rw [q5]; exact mm_f14 base c1 c2 u1 u2) e6
  have q6 : a6.pc = base + 18#32 := by rw [p6, q5]; pcn
  have s6' : a6.sp.toNat = a5.sp.toNat := by rw [s6]
  have mk6 := execI_masks e6 (by intros; simp)
  have we6 : EqM a a6 := ⟨mk6.1.trans we5.1, mk6.2.trans we5.2⟩
  obtain ⟨a7, e7, p7, t7, s7, z7, r7⟩ := sim_it r6 1 4
  have st7 : step (codeAt base (mmCode c1 c2 u1 u2)) a6 = some a7 :=
    step_of (by rw [q6]; exact mm_f18 base c1 c2 u1 u2) e7
  have q7 : a7.pc = base + 20#32 := by rw [p7, q6]; pcn
  have s7' : a7.sp.toNat = a6.sp.toNat := by rw [s7]
  have t7' : a7.it = 20#8 := t7.trans (by decide)
  clear t7
  have t7 := t7'
  have mk7 := execI_masks e7 (by intros; simp)
  have we7 : EqM a a7 := ⟨mk7.1.trans we6.1, mk7.2.trans we6.2⟩
  obtain ⟨a8, e8, p8, t8, s8, z8, r8⟩ := sim_mrs_psp_ne r7 t7 (by decide) (by decide) (by decide : itAdvance 20#8 = 8#8) (rd := 1) (by omega)
  have st8 : step (codeAt base (mmCode c1 c2 u1 u2)) a7 = some a8 :=
    step_of (by rw [q7]; exact mm_f20 base c1 c2 u1 u2) e8
  have q8 : a8.pc = base + 24#32 := by rw [p8, q7]; pcn
  have s8' : a8.sp.toNat = a7.sp.toNat := by rw [s8]
  have mk8 := execI_masks e8 (by intros; simp)
  have we8 : EqM a a8 := ⟨mk8.1.trans we7.1, mk8.2.trans we7.2⟩
  obtain ⟨a9, e9, p9, t9, s9, r9⟩ := sim_add_r_sp_eq r8 t8 (rd := 1) (n := 8) (by omega) (by omega)
  have st9 : step (codeAt base (mmCode c1 c2 u1 u2)) a8 = some a9 :=
    step_of (by rw [q8]; exact mm_f24 base c1 c2 u1 u2) e9
  have q9 : a9.pc = base + 26#32 := by rw [p9, q8]; pcn
  have s9' : a9.sp.toNat = a8.sp.toNat := by rw [s9]
  have mk9 := execI_masks e9 (by intros; simp)
  have we9 : EqM a a9 := ⟨mk9.1.trans we8.1, mk9.2.trans we8.2⟩
  obtain ⟨a10, e10, p10, t10, s10, r10⟩ := sim_mov_r_lr r9 t9 (rd := 2) (by omega)
  have st10 : step (codeAt base (mmCode c1 c2 u1 u2)) a9 = some a10 :=
    step_of (by rw [q9]; exact mm_f26 base c1 c2 u1 u2) e10
  have q10 : a10.pc = base + 28#32 := by rw [p10, q9]; pcn
  have s10' : a10.sp.toNat = a9.sp.toNat := by rw [s10]
  have mk10 := execI_masks e10 (by intros; simp)
  have we10 : EqM a a10 := ⟨mk10.1.trans we9.1, mk10.2.trans we9.2⟩
  refine ⟨?_, (AlongRun.cons we0 st1 (AlongRun.cons we1 st2 (AlongRun.cons we2 st3 (AlongRun.cons we3 st4 (AlongRun.cons we4 st5 (AlongRun.cons we5 st6 (AlongRun.cons we6 st7 (AlongRun.cons we7 st8 (AlongRun.cons we8 st9 (AlongRun.cons we9 st10 (AlongRun.last we10)))))))))))⟩
  refine ⟨a10, ((run_succ _ 9 _ _ st1).trans ((run_succ _ 8 _ _ st2).trans ((run_succ _ 7 _ _ st3).trans ((run_succ _ 6 _ _ st4).trans ((run_succ _ 5 _ _ st5).trans ((run_succ _ 4 _ _ st6).trans ((run_succ _ 3 _ _ st7).trans ((run_succ _ 2 _ _ st8).trans ((run_succ _ 1 _ _ st9).trans ((run_succ _ 0 _ _ st10).trans rfl)))))))))), t10, q10, r10.kcongr rfl ?_⟩
  intro i hi; first | (simp only [kset, kpop]; split_ifs <;> first | rfl | omega | simp) | (split_ifs <;> simp [kset, kpop])

/-- The `bl` of the stub: LR gets the return address with bit 0 set, and
the PC the target the two halfwords encode. -/
theorem irq_bl (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 38#32) (hc : IsBl c1 c2) :
    step (codeAt base (irqCode c1 c2 u1 u2)) a = some { a with
      lr := (base + 42#32) ||| 1#32, pc := base + (42#32 + brOff c1 c2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact irq_f38 base c1 c2 u1 u2 hc) (exec_bl hit _)
  rw [e, hpc]
  pcn

/-- The `bl` of the stub: LR gets the return address with bit 0 set, and
the PC the target the two halfwords encode. -/
theorem svc_bl (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 18#32) (hc : IsBl c1 c2) :
    step (codeAt base (svcCode c1 c2 u1 u2)) a = some { a with
      lr := (base + 22#32) ||| 1#32, pc := base + (22#32 + brOff c1 c2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact svc_f18 base c1 c2 u1 u2 hc) (exec_bl hit _)
  rw [e, hpc]
  pcn

/-- The `bl` of the stub: LR gets the return address with bit 0 set, and
the PC the target the two halfwords encode. -/
theorem unwind_bl (base : W) (c1 c2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 6#32) (hc : IsBl c1 c2) :
    step (codeAt base (unwindCode c1 c2)) a = some { a with
      lr := (base + 10#32) ||| 1#32, pc := base + (10#32 + brOff c1 c2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact unwind_f6 base c1 c2 hc) (exec_bl hit _)
  rw [e, hpc]
  pcn

/-- The `bl` of the stub: LR gets the return address with bit 0 set, and
the PC the target the two halfwords encode. -/
theorem mm_bl (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 28#32) (hc : IsBl c1 c2) :
    step (codeAt base (mmCode c1 c2 u1 u2)) a = some { a with
      lr := (base + 32#32) ||| 1#32, pc := base + (32#32 + brOff c1 c2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact mm_f28 base c1 c2 u1 u2 hc) (exec_bl hit _)
  rw [e, hpc]
  pcn

/-- The `bl` of the stub: LR gets the return address with bit 0 set, and
the PC the target the two halfwords encode. -/
theorem fault_bl (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} (hit : a.it = 0#8)
    (hpc : a.pc = base + 14#32) (hc : IsBl c1 c2) :
    step (codeAt base (faultCode c1 c2 u1 u2)) a = some { a with
      lr := (base + 18#32) ||| 1#32, pc := base + (18#32 + brOff c1 c2), it := 0#8 } := by
  have e := step_of (a := a) (by rw [hpc]; exact fault_f14 base c1 c2 u1 u2 hc) (exec_bl hit _)
  rw [e, hpc]
  pcn

end Stub
