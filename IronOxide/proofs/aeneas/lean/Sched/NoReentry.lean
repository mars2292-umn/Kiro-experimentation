import Sched.StubPaths
import Sched.StubExc
import Sched.ArchHwSvcCheck
import Sched.ArchHwBoot
import Sched.Nvic
open Aeneas Aeneas.Std Result

/-! # No reentry of the Kernel (2026-11-29)

Assumption A10 of the Verification_Plan (DD-02; the safety comments UJ-003
and UJ-004 of `KernelCell`): the Kernel's state is touched by one handler
at a time. Three things were proven apart: the masks along every path of
every stub (`Sched/StubMask.lean`, the `AlongRun` part of each path
theorem), that a Kernel-level handler is not preempted by a configurable
exception (`Nv.kernel_level_not_preempted`), and that the entry cores do
not touch PRIMASK (`Sched/ArchHw.lean`, the `_hq` theorems). This file
joins them.

- `Sec`: a **Kernel section**: an exception of the Kernel's level or of
  a fixed priority is active (`act ≤ 0`), or PRIMASK or FAULTMASK is set.
- `no_reentry`: **an exception taken in a Kernel section has a priority
  below 0**: it is a HardFault, an NMI or a reset, whose handlers end in
  the system safe state and do not return to what they interrupted.
  Every entry of the Kernel but those is an exception of configurable
  priority (the supervisor call, the three fault handlers, every
  interrupt line: 0 or more, B1.5.4), so none of them is taken.
- `nv_section`: `Sec` in the terms of the interrupt controller's model
  (`Nv.execPrio`): a Kernel-level exception among the active ones gives
  `act ≤ 0`, and the two models of the execution priority agree
  (`nv_agree`).
- The stubs, path by path (`<path>_noconf`): **every state of every
  path of the dispatch stub and of `rsk_unwind` after their first
  instruction, and every state of every path of the Kernel-level stubs
  entered at the Kernel's level, is one in which no exception of
  configurable priority is taken.** The first instruction of the dispatch
  stub is reached outside a section: nothing of the Kernel has been
  touched before it (the stub calls its Rust half thirteen instructions
  later, `irq_to_call_noconf`), and an entry taken there is the nested
  entry the model treats apart (Verification_Plan 5.8a). `rsk_unwind` is
  entered in a section, from a Kernel-level stub or from the dispatch
  stub with PRIMASK set (`unwind_entered_in_section`).
- The calls of the Rust halves are made in a section, and the halves keep
  it (`*_half_masked`): the dispatch stub's and `rsk_unwind`'s half
  (`irq_entry_core`, `epilogue_core`) leave PRIMASK set and no action of
  theirs clears it; the Kernel-level halves run with the Kernel-level
  exception active whatever the masks are.
- **FAULTMASK** (`irq_return_window`, `irq_dispatch_window`,
  `unwind_exit_window`, `window_only_nmi`, `return_clears_faultmask`):
  at the exception return of the dispatch stub and of `rsk_unwind`
  FAULTMASK is set and PRIMASK is clear, so that nothing of a priority
  of -1 or more is taken in the return window (only an NMI can be), and
  the return to a handler clears FAULTMASK.

What this takes as given, and does not prove: (1) that the machine's
masks during a Rust half are the hardware model's (`hv`), which is the
calling convention's and the trusted leaves' (the survey's row "Assembly
stubs, what is still assumed", item 2); (2) that the handlers of a
HardFault and of an NMI do not return (`hard_fault` has the type `!`);
`hard_fault` does read the Kernel's state, after which nothing of the
interrupted section runs again; (3) the boot, in Thread mode before
instant 0: `boot_core` runs with PRIMASK as the reset left it
(`boot_core_hq`) and enables the lines, so that it is not interrupted
rests on no enabled line being pending before the start sets PRIMASK,
which is a fact about the peripherals after a reset and is not stated
here. The start itself holds PRIMASK from its first action to its last
(`start_core_bracket`). -/

namespace Stub
open Arm

/-- A Kernel section: an exception of the Kernel's level (priority 0) or of
a fixed priority is active, or PRIMASK or FAULTMASK is set. -/
def Sec (act : Int) (a : Arm.St) : Prop := act ≤ 0 ∨ Msk a

/-- No exception of configurable priority (0 or more) is taken. -/
def NoConf (act : Int) (a : Arm.St) : Prop := ∀ p : Int, 0 ≤ p → ¬ preempts p act a

theorem execPriority_le (act : Int) (a : Arm.St) : execPriority act a ≤ act := by
  unfold execPriority
  omega

/-- In a Kernel section no exception of configurable priority is taken. -/
theorem sec_noconf {act : Int} {a : Arm.St} (h : Sec act a) : NoConf act a := by
  intro p hp
  rcases h with h | h
  · unfold preempts
    have := execPriority_le act a
    omega
  · exact masked_no_configurable h p act hp

/-- **No reentry of the Kernel (A10).** An exception taken in a Kernel
section has a priority below 0: a HardFault, an NMI or a reset, none of
which returns to the section. No supervisor call, no fault handler of
configurable priority and no interrupt line is taken. -/
theorem no_reentry {act : Int} {a : Arm.St} {p : Int} (hs : Sec act a) (ht : preempts p act a) :
    p < 0 := by
  by_contra hp
  exact sec_noconf hs p (by omega) ht

/-- With FAULTMASK set nothing of priority -1 or more is taken: only an
NMI can be. -/
theorem window_only_nmi {a : Arm.St} (hf : a.faultmask = true) (p act : Int) (hp : -1 ≤ p) :
    ¬ preempts p act a := by
  unfold preempts execPriority
  rw [hf]
  simp
  omega

/-- The return to a handler from an exception other than the NMI clears
FAULTMASK (B1.4.3). -/
theorem return_clears_faultmask {stk : Bool} {a a' : Arm.St}
    (h : Arm.excReturnHandler stk a = some a') (hn : a.ipsr ≠ 2#32) : a'.faultmask = false := by
  unfold Arm.excReturnHandler at h
  split at h
  · simp at h
  · simp only [Option.some.injEq] at h
    subst h
    simp [hn]

theorem AlongRun.imp {code : W → Option Nat} {P Q : Arm.St → Prop} (hpq : ∀ s, P s → Q s) :
    ∀ {n : Nat} {a : Arm.St}, AlongRun code P n a → AlongRun code Q n a := by
  intro n
  induction n with
  | zero => intro a h; exact hpq a h
  | succ n ih =>
    intro a h
    obtain ⟨hp, a', hst, hr⟩ := h
    exact ⟨hpq a hp, a', hst, ih hr⟩

/-- A run that is masked throughout takes no configurable exception. -/
theorem along_msk_noconf {code : W → Option Nat} (act : Int) {n : Nat} {a : Arm.St}
    (h : AlongRun code Msk n a) : AlongRun code (NoConf act) n a :=
  AlongRun.imp (fun _ hs => sec_noconf (Or.inr hs)) h

/-- A run at the Kernel's level takes no configurable exception, whatever
its masks are. -/
theorem along_eqm_noconf {code : W → Option Nat} {act : Int} (hk : act ≤ 0) {n : Nat}
    {a b : Arm.St} (h : AlongRun code (EqM b) n a) : AlongRun code (NoConf act) n a :=
  AlongRun.imp (fun _ _ => sec_noconf (Or.inl hk)) h

/-- A run that leaves the masks as a section's state has them stays in
the section. -/
theorem along_eqm_sec {code : W → Option Nat} {act : Int} {n : Nat} {a b : Arm.St}
    (hb : Sec act b) (h : AlongRun code (EqM b) n a) : AlongRun code (Sec act) n a := by
  refine AlongRun.imp (fun s hs => ?_) h
  rcases hb with hb | hb
  · exact Or.inl hb
  · refine Or.inr ?_
    unfold Msk at hb ⊢
    rw [hs.1, hs.2]
    exact hb

/-! ## The dispatch stub and `rsk_unwind`: masked after their first instruction -/

theorem irq_after_call_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M} (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 42#32) (hhi : a.sp.toNat + 24 < 4294967296) (hm : a.primask = true) :
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 6 a :=
  along_msk_noconf act (irq_after_call_run base c1 c2 u1 u2 hR hit hpc hhi hm).2

theorem irq_return_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 98#32) (hm : a.primask = true) :
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 4 a :=
  along_msk_noconf act (irq_return_run base c1 c2 u1 u2 hR hit hpc hm).2

theorem irq_to_call_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M} (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) (hsp : 128 ≤ a.sp.toNat) :
    ∃ a1, step (codeAt base (irqCode c1 c2 u1 u2)) a = some a1 ∧ AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 12 a1 := by
  obtain ⟨_, a1, hs, hr⟩ := irq_to_call_run base c1 c2 u1 u2 hR hit hpc hsp
  exact ⟨a1, hs, along_msk_noconf act hr⟩

theorem irq_dispatch_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M} (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32) (h4 : (a.r 0).toNat % 4 = 0) (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0) (hm : a.primask = true) :
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 7 a :=
  along_msk_noconf act (irq_dispatch_run base c1 c2 u1 u2 hR hit hpc h4 hv hm).2

theorem irq_restore_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M} (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 76#32) (hhi : a.sp.toNat + 104 < 4294967296) (hm : a.primask = true) :
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 7 a :=
  along_msk_noconf act (irq_restore_run base c1 c2 u1 u2 hR hit hpc hhi hm).2

theorem irq_to_unwind_noconf (act : Int) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 108#32) (hu : IsBw u1 u2) (hm : a.primask = true) :
    AlongRun (codeAt base (irqCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_msk_noconf act (irq_to_unwind_run base c1 c2 u1 u2 hR hit hpc hu hm).2

theorem unwind_entry_noconf (act : Int) (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) :
    ∃ a1, step (codeAt base (unwindCode c1 c2)) a = some a1 ∧ AlongRun (codeAt base (unwindCode c1 c2)) (NoConf act) 0 a1 := by
  obtain ⟨_, a1, hs, hr⟩ := unwind_entry_run base c1 c2 hR hit hpc
  exact ⟨a1, hs, along_msk_noconf act hr⟩

theorem unwind_to_call_noconf (act : Int) (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 2#32) (hsp : 16 ≤ a.sp.toNat) (hm : a.primask = true) :
    AlongRun (codeAt base (unwindCode c1 c2)) (NoConf act) 2 a :=
  along_msk_noconf act (unwind_to_call_run base c1 c2 hR hit hpc hsp hm).2

theorem unwind_after_call_noconf (act : Int) (base : W) (c1 c2 : Nat) {a : Arm.St} {m : M} (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 10#32) (hhi : a.sp.toNat + 120 < 4294967296) (h4 : m.mem (m.sp + 0) % 4 = 0) (hv : 0 ≤ m.mem (m.sp + 4) ∧ m.mem (m.sp + 4) < 8 ∧ m.mem (m.sp + 4) / 2 % 2 = 0) (hm : a.primask = true) :
    AlongRun (codeAt base (unwindCode c1 c2)) (NoConf act) 14 a :=
  along_msk_noconf act (unwind_after_call_run base c1 c2 hR hit hpc hhi h4 hv hm).2

theorem unwind_exit_noconf (act : Int) (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32) (hm : a.primask = true) :
    AlongRun (codeAt base (unwindCode c1 c2)) (NoConf act) 4 a :=
  along_msk_noconf act (unwind_exit_run base c1 c2 hR hit hpc hm).2

theorem unwind_again_noconf (act : Int) (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 64#32) (hm : a.primask = true) :
    AlongRun (codeAt base (unwindCode c1 c2)) (NoConf act) 2 a :=
  along_msk_noconf act (unwind_again_run base c1 c2 hR hit hpc hm).2


/-- **`rsk_unwind` is entered in a section and stays in one**: from a
Kernel-level stub (`act ≤ 0`) or from the dispatch stub with PRIMASK set,
its first instruction (`cpsid i`) is executed in the section, and the
state after it is masked. -/
theorem unwind_entered_in_section {act : Int} (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int}
    {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hs : Sec act a) :
    NoConf act a ∧ ∃ a1, step (codeAt base (unwindCode c1 c2)) a = some a1 ∧ Msk a1 := by
  obtain ⟨_, a1, hst, hr⟩ := unwind_entry_run base c1 c2 hR hit hpc
  exact ⟨sec_noconf hs, a1, hst, hr⟩

/-! ## The Kernel-level stubs: at the Kernel's level throughout -/

theorem svc_to_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M} (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) (hsp : 8 ≤ a.sp.toNat) :
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (NoConf act) 6 a :=
  along_eqm_noconf hk (svc_to_call_run base c1 c2 u1 u2 hR hit hpc hsp).2

theorem svc_after_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 22#32) (hhi : a.sp.toNat + 8 < 4294967296) :
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (svc_after_call_run base c1 c2 u1 u2 hR hit hpc hhi).2

theorem svc_return_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 32#32) :
    AlongRun (codeAt base (svcCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (svc_return_run base c1 c2 u1 u2 hR hit hpc).2

theorem mm_after_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 32#32) (hhi : a.sp.toNat + 8 < 4294967296) :
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (mm_after_call_run base c1 c2 u1 u2 hR hit hpc hhi).2

theorem mm_return_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 42#32) :
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (mm_return_run base c1 c2 u1 u2 hR hit hpc).2

theorem fault_after_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 18#32) (hhi : a.sp.toNat + 8 < 4294967296) :
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (fault_after_call_run base c1 c2 u1 u2 hR hit hpc hhi).2

theorem fault_return_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 28#32) :
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (NoConf act) 2 a :=
  along_eqm_noconf hk (fault_return_run base c1 c2 u1 u2 hR hit hpc).2

theorem fault_to_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M} (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) (hsp : 8 ≤ a.sp.toNat) :
    AlongRun (codeAt base (faultCode c1 c2 u1 u2)) (NoConf act) 5 a :=
  along_eqm_noconf hk (fault_to_call_run base c1 c2 u1 u2 hR hit hpc hsp).2

theorem mm_to_call_noconf {act : Int} (hk : act ≤ 0) (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M} (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32) (hsp : 8 ≤ a.sp.toNat) :
    AlongRun (codeAt base (mmCode c1 c2 u1 u2)) (NoConf act) 10 a :=
  along_eqm_noconf hk (mm_to_call_run base c1 c2 u1 u2 hR hit hpc hsp).2


/-! ## The calls of the Rust halves are made in a section -/

/-- The state at the dispatch stub's call of its Rust half has PRIMASK set
(the model state `irq_to_call m` has, and the masks are the model's). -/
theorem irq_call_masked (base : W) (c1 c2 u1 u2 : Nat) {a : Arm.St} {m : M}
    (hR : R 0 (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 0#32)
    (hsp : 128 ≤ a.sp.toNat) :
    ∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 13 a = some a' ∧ a'.primask = true := by
  obtain ⟨⟨a', hrun, _, _, hr⟩, _⟩ := irq_to_call_run base c1 c2 u1 u2 hR hit hpc hsp
  refine ⟨a', hrun, ?_⟩
  rw [← hr.primask]
  exact (irq_call m).1

/-! ## FAULTMASK: the return window -/

/-- **The dispatch stub's return as entered**: at the `bx lr` FAULTMASK is
set and PRIMASK is clear. -/
theorem irq_return_window (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {kr : Nat → Int}
    {a : Arm.St} {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 98#32)
    (hm : a.primask = true) :
    ∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 4 a = some a' ∧ a'.faultmask = true ∧
      a'.primask = false := by
  obtain ⟨⟨a', hrun, _, _, hr⟩, _⟩ := irq_return_run base c1 c2 u1 u2 hR hit hpc hm
  refine ⟨a', hrun, ?_, ?_⟩
  · rw [← hr.faultmask]; rfl
  · rw [← hr.primask]; rfl

/-- **The dispatch stub's return into a Job**: the same at the `bx r2`. -/
theorem irq_dispatch_window (base : W) (c1 c2 u1 u2 : Nat) {kc : Int} {a : Arm.St} {m : M}
    (hR : R kc (fun _ => 0) a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32)
    (h4 : (a.r 0).toNat % 4 = 0) (hv : (a.r 1).toNat < 8 ∧ (a.r 1).toNat / 2 % 2 = 0)
    (hm : a.primask = true) :
    ∃ a', run (codeAt base (irqCode c1 c2 u1 u2)) 7 a = some a' ∧ a'.faultmask = true ∧
      a'.primask = false := by
  obtain ⟨⟨a', hrun, _, _, hr⟩, _⟩ := irq_dispatch_run base c1 c2 u1 u2 hR hit hpc h4 hv hm
  refine ⟨a', hrun, ?_, ?_⟩
  · rw [← hr.faultmask]; rfl
  · rw [← hr.primask]; rfl

/-- **`rsk_unwind`'s return**: the same at its `bx r2`. -/
theorem unwind_exit_window (base : W) (c1 c2 : Nat) {kc : Int} {kr : Nat → Int} {a : Arm.St}
    {m : M} (hR : R kc kr a m) (hit : a.it = 0#8) (hpc : a.pc = base + 54#32)
    (hm : a.primask = true) :
    ∃ a', run (codeAt base (unwindCode c1 c2)) 4 a = some a' ∧ a'.faultmask = true ∧
      a'.primask = false := by
  obtain ⟨⟨a', hrun, _, _, hr⟩, _⟩ := unwind_exit_run base c1 c2 hR hit hpc hm
  refine ⟨a', hrun, ?_, ?_⟩
  · rw [← hr.faultmask]; rfl
  · rw [← hr.primask]; rfl

/-! ## The interrupt controller's model -/

/-- The two models of the execution priority agree: the stub proofs' on
the machine (`execPriority`, with FAULTMASK) and the interrupt
controller's (`Nv.execPrio`, HW-02), when FAULTMASK is clear. -/
theorem nv_agree (active : Finset Nat) (basepri : Nat) (a : Arm.St) (hf : a.faultmask = false) :
    execPriority ((P18.Nv.execPrio active basepri false : Nat) : Int) a
      = ((P18.Nv.execPrio active basepri a.primask : Nat) : Int) := by
  unfold execPriority P18.Nv.execPrio
  rw [hf]
  cases a.primask <;> simp <;> omega

/-- **A Kernel-level exception among the active ones makes a section**,
in the interrupt controller's terms. -/
theorem nv_section (active : Finset Nat) (basepri : Nat) (a : Arm.St)
    (ha : P18.Nv.encodeLevel 0 ∈ active) :
    Sec ((P18.Nv.execPrio active basepri false : Nat) : Int) a := by
  left
  have h := (P18.Nv.kernel_level_not_preempted active basepri false (fun _ => False) (fun _ => 0) 0 ha).1
  have e0 : P18.Nv.encodeLevel 0 = 0 := rfl
  rw [e0] at h
  omega

end Stub

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {hv : A → HV}

/-! ## The Rust halves keep the section -/

/-- PRIMASK is as it was and no action has cleared it. -/
def Masked (hv : A → HV) (hw' hw : A) : Prop :=
  (hv hw').primask = (hv hw).primask ∧ (hv hw').pcl = (hv hw).pcl

/-- **The dispatch stub's Rust half** (`irq_entry_core`), called with
PRIMASK set, returns with it set, and no action of it cleared it. -/
theorem irq_half_masked [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control exc_return
      = ok (x, k', hw', s')) : Masked hv hw' hw := by
  rcases irq_entry_core_hq (hv := hv) h with hq | ⟨hp, _⟩
  · exact ⟨hq.1, hq.2.1⟩
  · exact hp

/-- **`rsk_unwind`'s Rust half** (`epilogue_core`): the same. -/
theorem epilogue_half_masked [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    Masked hv hw' hw :=
  let hq := epilogue_core_hq (hv := hv) h
  ⟨hq.1, hq.2.1⟩

/-- The supervisor call's Rust halves (`svc_check_core`, `svc_core`), which
run at the Kernel's level, leave PRIMASK as they found it. -/
theorem svc_half_masked [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    Masked hv hw' hw :=
  let hq := svc_core_hq (hv := hv) h
  ⟨hq.1, hq.2.1⟩

theorem svc_check_half_masked [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {psp exc_return : U32} {r : Option (U32 × Bool)}
    (h : arch.cm4.entry.svc_check_core ki ai ti k hw tables s psp exc_return
      = ok (r, k', hw', s')) : Masked hv hw' hw :=
  let hq := svc_check_core_hq (hv := hv) h
  ⟨hq.1, hq.2.1⟩

/-- The fault handlers' Rust half (`fault_core`): the same. -/
theorem fault_half_masked [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) :
    Masked hv hw' hw :=
  let hq := fault_core_hq (hv := hv) h
  ⟨hq.1, hq.2.1⟩

/-- A half called with PRIMASK set and no clear on record returns so:
PRIMASK was set at every action between. -/
theorem Masked.held {hw hw' : A} (h : Masked hv hw' hw) (hp : (hv hw).primask = true)
    (hc : (hv hw).pcl = false) : (hv hw').primask = true ∧ (hv hw').pcl = false :=
  ⟨h.1.trans hp, h.2.trans hc⟩

end P18

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {hv : A → HV}

/-- **The start holds PRIMASK from its first action to its last.** Its
first action sets PRIMASK; the hardware state `h3` before its last step
has PRIMASK set with no clear since; and its last step is the clear, made
only when the start did not end in the safe state. So the Kernel is
touched by the start, in Thread mode, in a section. -/
theorem start_core_bracket [HSpec ai hv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    ∃ h1 h3 : A, ai.apply hw arch.cm4.entry.Action.PrimaskSet = ok h1 ∧ (hv h1).primask = true ∧
      (hv h3).primask = true ∧ (hv h3).pcl = (hv h1).pcl ∧
      (if safe = true then hw' = h3 else ai.apply h3 arch.cm4.entry.Action.PrimaskClear = ok hw') := by
  unfold arch.cm4.entry.start_core at h
  peel h
  · rename_i h1 e1 cy ecy k1 est h2 hsafe etr ecore
    have p1 : (hv h1).primask = true := by rw [HSpec.apply (hv := hv) e1]; rfl
    have hq := apply_core_hq (hv := hv) ecore
    have et : hv hw' = hv h2 := by rw [HSpec.apply (hv := hv) etr]; rfl
    refine ⟨h1, hw', e1, p1, ?_, ?_, ?_⟩
    · rw [et, hq.1]; exact p1
    · rw [et, hq.2.1]
    · rw [if_pos hsafe]
  · rename_i h1 e1 cy ecy k1 est h2 h3 etr hsafe ecl ecore
    have p1 : (hv h1).primask = true := by rw [HSpec.apply (hv := hv) e1]; rfl
    have hq := apply_core_hq (hv := hv) ecore
    have et : hv h3 = hv h2 := by rw [HSpec.apply (hv := hv) etr]; rfl
    refine ⟨h1, h3, e1, p1, ?_, ?_, ?_⟩
    · rw [et, hq.1]; exact p1
    · rw [et, hq.2.1]
    · rw [if_neg hsafe]; exact ecl

end P18
