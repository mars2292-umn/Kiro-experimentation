import Sched.NvicCtl
open Aeneas Aeneas.Std Result

/-! # The processor with its interrupt controller: one machine state (2026-12-03)

`Sched/NvicCtl.lean` gives the controller a state with the set of active
exceptions, and joins it to the return's integrity checks at theorems
(`retIn_single`, `retIn_nested`). Here the set is part of the machine
state: `MSt` is the processor's state (`Arm.St`) with the controller's
(`P18.Ctl`), the exception entry activates the exception it takes
(`MSt.entry`: `excEntry` with `Ctl.take` of the number written to IPSR),
and the return reads its checks' inputs from the state itself
(`MSt.ret`: `excReturnChecked` on `Ctl.retIn` of the number in IPSR, then
`Ctl.ret`). No count of active exceptions is an input any more.

- `entry_ipsr`, `entry_active`: the entry leaves the taken number in IPSR
  and active.
- `roundtrip_thread`: **an exception taken from a Job with no exception
  active, and returned from by a handler that leaves the frame and the
  return word, passes the checks, gives the Job its context back and
  leaves no exception active.**
- `first_frame_start`: the start of a Job from the dispatch's exception,
  the only active one, passes the checks and leaves none active.
- `nested_thread_return_faults`: a return to Thread mode from an entry
  nested in another raises INVPC (5.8a), on the machine state.

The entry and return on `Arm.St` are those of `Sched/ArmExc.lean`,
`Sched/ArmThread.lean` and `Sched/ArmThreadExt.lean`, unchanged.
Handwritten; no `sorry`. -/

namespace Stub
open Arm P18

/-- The processor with its interrupt controller. -/
structure MSt where
  cpu : Arm.St
  ctl : Ctl

/-- The exception number in IPSR. -/
def MSt.num (m : MSt) : Nat := m.cpu.ipsr.toNat % 512

/-- The exception entry on the machine: the processor's entry, and the
exception taken becomes active with its pending bit cleared. -/
def MSt.entry (x : ExcIn) (m : MSt) : MSt :=
  ⟨excEntry x m.cpu, m.ctl.take (x.num.toNat % 512)⟩

/-- The result of a return on the machine. -/
inductive MRet where
  | to (m : MSt)
  | invpc
  | other

/-- The exception return on the machine: the checks read whether the
exception in IPSR is active and how many are from the controller's state;
a return they pass deactivates it. -/
def MSt.ret (nonbase stkalign : Bool) (m : MSt) : MRet :=
  match excReturnChecked (m.ctl.retIn m.num nonbase) stkalign m.cpu with
  | .to c => .to ⟨c, m.ctl.ret m.num⟩
  | .invpc => .invpc
  | .other => .other

theorem entry_ipsr (x : ExcIn) (m : MSt) : (MSt.entry x m).num = x.num.toNat % 512 := rfl

theorem entry_active (x : ExcIn) (m : MSt) : x.num.toNat % 512 ∈ (MSt.entry x m).ctl.active :=
  take_active _ _

/-- **The round trip of a Job on the machine**: taken from Thread mode
with no exception active; the handler `b` keeps the return word, the
process stack pointer, the frame, IPSR and the controller's state. -/
theorem roundtrip_thread (nb : Bool) (x : ExcIn) (m b : MSt) (hth : x.thread = true)
    (hnone : m.ctl.active = ∅)
    (hsp : spselSet m.cpu = true) (hfp : fpcaSet m.cpu = false) (hal : m.cpu.psp.toNat % 4 = 0)
    (hroom : 36 ≤ m.cpu.psp.toNat)
    (hpc : b.cpu.pc = (excEntry x m.cpu).lr) (hpsp : b.cpu.psp = (excEntry x m.cpu).psp)
    (hmem : ∀ k, k < 8 → rdw b.cpu.mem ((excEntry x m.cpu).psp + BitVec.ofNat 32 (4 * k)) =
      rdw (excEntry x m.cpu).mem ((excEntry x m.cpu).psp + BitVec.ofNat 32 (4 * k)))
    (hip : b.cpu.ipsr = (excEntry x m.cpu).ipsr) (hctl : b.ctl = (MSt.entry x m).ctl)
    (hx : x.xpsr.toNat % 512 = 0) :
    ∃ c, MSt.ret nb x.stkalign b
        = .to ⟨c, (m.ctl.take (x.num.toNat % 512)).ret (x.num.toNat % 512)⟩ ∧
      excReturnThread x.stkalign b.cpu = some c ∧
      ((m.ctl.take (x.num.toNat % 512)).ret (x.num.toNat % 512)).active = ∅ := by
  have hnum : b.num = x.num.toNat % 512 := by unfold MSt.num; rw [hip]; rfl
  obtain ⟨h1, h2⟩ := retIn_single m.ctl (x.num.toNat % 512) nb hnone
  have hi : b.ctl.retIn b.num nb = (m.ctl.take (x.num.toNat % 512)).retIn (x.num.toNat % 512) nb := by
    rw [hnum, hctl]; rfl
  obtain ⟨c, hc, hr⟩ := thread_roundtrip_checked (b.ctl.retIn b.num nb) x m.cpu b.cpu hth hsp hfp
    hal hroom hpc hpsp hmem (by rw [hi]; exact h1) (by rw [hi]; exact h2) hx
  refine ⟨c, ?_, hr, ?_⟩
  · unfold MSt.ret
    rw [hc, hnum, hctl]
    rfl
  · rw [ret_take _ _ (by rw [hnone]; simp), hnone]

/-- **The start of a Job on the machine**: the dispatch's exception is the
one in IPSR and the only active one; the return to the frame the Kernel
built passes the checks, starts the Job at its entry, and leaves no
exception active. -/
theorem first_frame_start (nb stk : Bool) (b : MSt) (entry tramp : W)
    (hact : b.ctl.active = {b.num})
    (hpc : b.cpu.pc = 0xFFFFFFFD#32) (hal : b.cpu.psp.toNat % 4 = 0) (hev : entry.toNat % 2 = 0)
    (hw : ∀ k, k < 8 → rdw b.cpu.mem (b.cpu.psp + BitVec.ofNat 32 (4 * k)) =
      [0#32, 0#32, 0#32, 0#32, 0#32, tramp, entry, 0x01000000#32][k]!) :
    ∃ c, MSt.ret nb stk b = .to ⟨c, b.ctl.ret b.num⟩ ∧ c.pc = entry ∧ c.ipsr = 0#32 ∧
      (b.ctl.ret b.num).active = ∅ := by
  obtain ⟨c, hc, h1, h2⟩ := first_frame_checked (b.ctl.retIn b.num nb) stk b.cpu entry tramp hpc hal
    hev hw (by simp [Ctl.retIn, hact]) (by simp [Ctl.retIn, hact])
  refine ⟨c, ?_, h1, h2, by simp [Ctl.ret, hact]⟩
  unfold MSt.ret
  rw [hc]

/-- **A return to Thread mode from an entry nested in another raises
INVPC** (5.8a, CCR.NONBASETHRDENA clear): `m` has no exception active,
`x` is taken, then `y` of another number; the handler of `y` keeps IPSR
and the controller's state and returns with a Thread-mode return word. -/
theorem nested_thread_return_faults (stk : Bool) (x y : ExcIn) (m b : MSt)
    (hnone : m.ctl.active = ∅) (hne : y.num.toNat % 512 ≠ x.num.toNat % 512)
    (hip : b.cpu.ipsr = y.num) (hctl : b.ctl = (MSt.entry y (MSt.entry x m)).ctl)
    (hpc : b.cpu.pc.toNat % 16 = 9 ∨ b.cpu.pc.toNat % 16 = 13) :
    MSt.ret false stk b = .invpc := by
  have hnum : b.num = y.num.toNat % 512 := by unfold MSt.num; rw [hip]
  unfold MSt.ret
  rw [hnum, hctl]
  show (match excReturnChecked (((m.ctl.take _).take _).retIn _ false) stk b.cpu with
    | .to c => _ | .invpc => _ | .other => _) = _
  rw [nested_thread_return_invpc m.ctl _ _ hnone hne stk b.cpu hpc]

end Stub
