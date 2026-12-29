import Sched.MpuHw
import Sched.ApplyHw
import Hw.Shcsr
import Hw.Total
open Aeneas Aeneas.Std Result

/-! # One register file for the hardware trait, with the timer compare and the MPU (2026-12-15)

`Sched/ApplyHw.lean` proves the contract of the hardware trait for
`apply_on` on the register model, with the time base and the MPU load
among the operations that are no register drivers (`Leaves`): what those
do to a register was outside the statement. On the Target both are
register drivers on the same memory-mapped registers: `timer0::arm`,
`rearm`, `cancel` and `ack` (nRF52840 TIMER0) and, since this date,
`mpu::mpu_load`. This file joins them.

- `One`: the hardware: one register file with the MPU's bank
  (`Sched/MpuHw.lean`), the time base's extension and the operations left.
- `one_apply`: one action on it. The five actions above run the compiled
  drivers on that register file, as `apply::Target` does; every other
  action is the compiled `apply_on` on it.
- `*_kept`: the compiled drivers run on the register file with the bank
  are the drivers on the register file, and leave the bank.
- `one_agree`: **the hardware model stays in agreement with the hardware**
  (`Agree`: BASEPRI, PRIMASK, every line's enable bit and priority) under
  every action, the timer's and the MPU's among them.
- `TV`, `tstep`, `Shows`: what the Kernel's actions say of the compare and
  of the view: the last instant armed or the cancelling, and the last view
  loaded. `Shows`: the compare register holds the instant's low word and
  the compare interrupt is enabled, or, after a cancel, disabled; and the
  eight region register pairs decode to the view.
- `one_shows`: **every action keeps `Shows`**: the arm, rearm and load
  establish it, and no other action changes the compare register, the
  compare interrupt or a region register.
- `one_arm_due`: after an arm or a rearm the time read after the writes is
  before the instant, or the time base's interrupt is pending: no due
  instant waits for the counter to wrap.
- `archOne`, `archOne_hspec`, `archOne_hspec2`, `archOne_tspec`: the
  hardware as an implementation of `KernelArch`, which **meets the
  trait's contract for all three**; so every statement over `HSpec` and
  `HSpec2` holds of it, and `one_holds` reads the registers off the model.

Taken as given: `LSpec` for the operations left; the QEMU board's time base
is other code (the CMSDK timers) and is not this one; `Action::TimebaseInit`
is no driver, and after it the model says nothing of the compare; that the
memory-mapped registers are this register file (HW-05, HW-09, HW-12); and
that `apply::Target` calls the five drivers on them (one call each, read).
Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

/-- A register write of the two files. -/
theorem mfile_write {m m' : MFile} {a v : U32} (h : mfile.write m a v = ok m')
    (ha : a.val < RNR ∨ RASR < a.val) : m' = ⟨m.rf.write a v, m.bank⟩ := by
  have h := ok_inj h
  rw [← h, bank_other _ _ ha]

/-- The compiled driver `d` on the register file with the bank is the
driver on the register file, and leaves the bank. -/
def Kept (m m' : MFile) (x : Result RegFile) : Prop := x = ok m'.rf ∧ m'.bank = m.bank

/-- The four line drivers, by their register array. -/
theorem line_kept {base : U32} (hb : base.val + 64 ≤ RNR) {m m' : MFile} {n : U16}
    (h : (do
      let o ← drivers.irq_of n
      match o with
      | none => ok m
      | some irq =>
        let i ← irq / 32#u32
        let i1 ← 4#u32 * i
        let i2 ← base + i1
        let i3 ← irq % 32#u32
        let i4 ← 1#u32 <<< i3
        mfile.write m i2 i4) = ok m') :
    Kept m m' (do
      let o ← drivers.irq_of n
      match o with
      | none => ok m.rf
      | some irq =>
        let i ← irq / 32#u32
        let i1 ← 4#u32 * i
        let i2 ← base + i1
        let i3 ← irq % 32#u32
        let i4 ← 1#u32 <<< i3
        model.write m.rf i2 i4) := by
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, h⟩ := h
  rcases irq_of_spec ho with ⟨rfl, _⟩ | ⟨irq, rfl, _, _, hlt⟩
  · cases ok_inj h
    exact ⟨by rw [ho]; simp only [bind_ok], rfl⟩
  · simp only [bind_eq_ok] at h
    obtain ⟨i, hi, i1, hi1, i2, hi2, i3, hi3, i4, hi4, h⟩ := h
    obtain ⟨ea, hw16, _⟩ := line_write rfl hlt hi hi1 hi2 hi3 hi4
    have := mfile_write h (Or.inl (by omega))
    subst this
    refine ⟨?_, rfl⟩
    rw [ho]
    simp only [bind_ok, hi, hi1, hi2, hi3, hi4]
    rfl

theorem enable_kept {m m' : MFile} {n : U16} (h : nvic_enable mfile m n = ok m') :
    Kept m m' (nvic_enable model m.rf n) :=
  line_kept (base := addr.NVIC_ISER) (by rw [a_iser]; decide) h
theorem disable_kept {m m' : MFile} {n : U16} (h : nvic_disable mfile m n = ok m') :
    Kept m m' (nvic_disable model m.rf n) :=
  line_kept (base := addr.NVIC_ICER) (by rw [a_icer]; decide) h
theorem pend_kept {m m' : MFile} {n : U16} (h : nvic_set_pending mfile m n = ok m') :
    Kept m m' (nvic_set_pending model m.rf n) :=
  line_kept (base := addr.NVIC_ISPR) (by rw [a_ispr]; decide) h
theorem clear_kept {m m' : MFile} {n : U16} (h : nvic_clear_pending mfile m n = ok m') :
    Kept m m' (nvic_clear_pending model m.rf n) :=
  line_kept (base := addr.NVIC_ICPR) (by rw [a_icpr]; decide) h

theorem prio_kept {m m' : MFile} {n : U16} {p : U8} (h : nvic_set_priority mfile m n p = ok m') :
    Kept m m' (nvic_set_priority model m.rf n p) := by
  unfold nvic_set_priority at h ⊢
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, h⟩ := h
  rw [ho]
  cases o with
  | none => cases ok_inj h; exact ⟨by simp only [bind_ok], rfl⟩
  | some irq =>
    simp only [bind_eq_ok] at h
    obtain ⟨i, hi, h⟩ := h
    cases ok_inj h
    exact ⟨by simp only [bind_ok, hi]; rfl, rfl⟩

/-! ## The drivers with constant addresses -/

theorem const_kept (m : MFile) {a : U32} (v : U32) {k : Nat} (hk : a.val = k)
    (hp : k < RNR ∨ RASR < k) : mfile.write m a v = ok ⟨m.rf.write a v, m.bank⟩ := by
  show ok (MFile.mk _ _) = _
  rw [bank_other _ _ (by omega)]

theorem mread (m : MFile) (a : U32) : mfile.read m a = ok (m.rf.mem a.val, m) := rfl
theorem sread (s : RegFile) (a : U32) : model.read s a = ok (s.mem a.val, s) := rfl
theorem swrite (s : RegFile) (a v : U32) : model.write s a v = ok (s.write a v) := rfl

theorem k_aircr (m : MFile) (v : U32) : mfile.write m addr.AIRCR v =
    ok ⟨m.rf.write addr.AIRCR v, m.bank⟩ := const_kept m v a_aircr (by decide)
theorem k_ccr (m : MFile) (v : U32) : mfile.write m addr.CCR v =
    ok ⟨m.rf.write addr.CCR v, m.bank⟩ := const_kept m v a_ccr (by decide)
theorem k_actlr (m : MFile) (v : U32) : mfile.write m addr.ACTLR v =
    ok ⟨m.rf.write addr.ACTLR v, m.bank⟩ := const_kept m v a_actlr (by decide)
theorem k_shpr1 (m : MFile) (v : U32) : mfile.write m addr.SHPR1 v =
    ok ⟨m.rf.write addr.SHPR1 v, m.bank⟩ := const_kept m v a_shpr1 (by decide)
theorem k_shpr2 (m : MFile) (v : U32) : mfile.write m addr.SHPR2 v =
    ok ⟨m.rf.write addr.SHPR2 v, m.bank⟩ := const_kept m v a_shpr2 (by decide)
theorem k_shpr3 (m : MFile) (v : U32) : mfile.write m addr.SHPR3 v =
    ok ⟨m.rf.write addr.SHPR3 v, m.bank⟩ := const_kept m v a_shpr3 (by decide)
theorem k_shcsr (m : MFile) (v : U32) : mfile.write m addr.SHCSR v =
    ok ⟨m.rf.write addr.SHCSR v, m.bank⟩ := const_kept m v a_shcsr (by decide)
theorem k_fpccr (m : MFile) (v : U32) : mfile.write m addr.FPCCR v =
    ok ⟨m.rf.write addr.FPCCR v, m.bank⟩ := const_kept m v a_fpccr (by decide)
theorem k_fpdscr (m : MFile) (v : U32) : mfile.write m addr.FPDSCR v =
    ok ⟨m.rf.write addr.FPDSCR v, m.bank⟩ := const_kept m v a_fpdscr (by decide)
theorem k_cpacr (m : MFile) (v : U32) : mfile.write m addr.CPACR v =
    ok ⟨m.rf.write addr.CPACR v, m.bank⟩ := const_kept m v a_cpacr (by decide)
theorem k_mpu_ctrl (m : MFile) (v : U32) : mfile.write m addr.MPU_CTRL v =
    ok ⟨m.rf.write addr.MPU_CTRL v, m.bank⟩ := const_kept m v a_mpu_ctrl (by decide)
theorem k_demcr (m : MFile) (v : U32) : mfile.write m addr.DEMCR v =
    ok ⟨m.rf.write addr.DEMCR v, m.bank⟩ := const_kept m v a_demcr (by decide)
theorem k_cyccnt (m : MFile) (v : U32) : mfile.write m addr.DWT_CYCCNT v =
    ok ⟨m.rf.write addr.DWT_CYCCNT v, m.bank⟩ := const_kept m v a_dwt_cyccnt (by decide)
theorem k_dwt_ctrl (m : MFile) (v : U32) : mfile.write m addr.DWT_CTRL v =
    ok ⟨m.rf.write addr.DWT_CTRL v, m.bank⟩ := const_kept m v a_dwt_ctrl (by decide)
theorem k_cfsr (m : MFile) (v : U32) : mfile.write m addr.CFSR v =
    ok ⟨m.rf.write addr.CFSR v, m.bank⟩ := const_kept m v a_cfsr (by decide)

macro "ck" : tactic => `(tactic| simp only [mread, sread, swrite, bind_ok, lift, k_aircr, k_ccr,
  k_actlr, k_shpr1, k_shpr2, k_shpr3, k_shcsr, k_fpccr, k_fpdscr, k_cpacr, k_mpu_ctrl, k_demcr,
  k_cyccnt, k_dwt_ctrl, k_cfsr, shl_1_16, shl_1_17, shl_1_18, shl_1_2, shl_1_24, shl_1_30,
  shl_1_31, shl_15_20, shl_1530_16, shl_4_8, shl_1_15,
  Aeneas.Std.uncurry, Bool.false_eq_true, ite_false, ite_true])

theorem prigroup_kept (m : MFile) : set_prigroup_all_preempt mfile m =
    (do let r ← set_prigroup_all_preempt model m.rf; ok ⟨r, m.bank⟩) := by
  unfold set_prigroup_all_preempt; ck
theorem nonbase_kept (m : MFile) (on : Bool) : set_nonbasethrdena mfile m on =
    (do let r ← set_nonbasethrdena model m.rf on; ok ⟨r, m.bank⟩) := by
  unfold set_nonbasethrdena; cases on <;> ck
theorem disdef_kept (m : MFile) (on : Bool) : set_disdefwbuf mfile m on =
    (do let r ← set_disdefwbuf model m.rf on; ok ⟨r, m.bank⟩) := by
  unfold set_disdefwbuf; cases on <;> ck
theorem kexc_kept (m : MFile) : set_kernel_exception_priorities mfile m =
    (do let r ← set_kernel_exception_priorities model m.rf; ok ⟨r, m.bank⟩) := by
  unfold set_kernel_exception_priorities; ck
theorem fpu_kept (m : MFile) (fz : Bool) : fpu_configure_eager mfile m fz =
    (do let r ← fpu_configure_eager model m.rf fz; ok ⟨r, m.bank⟩) := by
  unfold fpu_configure_eager; cases fz <;> ck
theorem mpuen_kept (m : MFile) : mpu_enable_background mfile m =
    (do let r ← mpu_enable_background model m.rf; ok ⟨r, m.bank⟩) := by
  unfold mpu_enable_background; ck
theorem dwt_kept (m : MFile) : dwt_enable mfile m =
    (do let r ← dwt_enable model m.rf; ok ⟨r, m.bank⟩) := by
  unfold dwt_enable; ck
theorem svcclr_kept (m : MFile) : svc_clear_pending mfile m =
    (do let r ← svc_clear_pending model m.rf; ok ⟨r, m.bank⟩) := by
  unfold svc_clear_pending; ck
  split <;> ck
theorem discard_kept (m : MFile) : stacking_fault_discard mfile m =
    (do let r ← stacking_fault_discard model m.rf; ok ⟨r, m.bank⟩) := by
  unfold stacking_fault_discard; ck
  split <;> ck <;> split <;> ck

/-! ## The time base's drivers -/

theorem t_add_cap : addr.NRF_TIMER0 + timer0.TASKS_CAPTURE1 = ok 0x40008044#u32 := by
  unfold addr.NRF_TIMER0 timer0.TASKS_CAPTURE1; rfl
theorem t_add_evt : addr.NRF_TIMER0 + timer0.EVENTS_COMPARE0 = ok 0x40008140#u32 := by
  unfold addr.NRF_TIMER0 timer0.EVENTS_COMPARE0; rfl
theorem t_add_set : addr.NRF_TIMER0 + timer0.INTENSET = ok 0x40008304#u32 := by
  unfold addr.NRF_TIMER0 timer0.INTENSET; rfl
theorem t_add_clr : addr.NRF_TIMER0 + timer0.INTENCLR = ok 0x40008308#u32 := by
  unfold addr.NRF_TIMER0 timer0.INTENCLR; rfl
theorem t_add_cc0 : addr.NRF_TIMER0 + timer0.CC0 = ok 0x40008540#u32 := by
  unfold addr.NRF_TIMER0 timer0.CC0; rfl
theorem t_add_cc1 : addr.NRF_TIMER0 + timer0.CC1 = ok 0x40008544#u32 := by
  unfold addr.NRF_TIMER0 timer0.CC1; rfl

theorem k_cap (m : MFile) (v : U32) : mfile.write m 0x40008044#u32 v =
    ok ⟨m.rf.write 0x40008044#u32 v, m.bank⟩ := const_kept m v rfl (by decide)
theorem k_evt (m : MFile) (v : U32) : mfile.write m 0x40008140#u32 v =
    ok ⟨m.rf.write 0x40008140#u32 v, m.bank⟩ := const_kept m v rfl (by decide)
theorem k_set (m : MFile) (v : U32) : mfile.write m 0x40008304#u32 v =
    ok ⟨m.rf.write 0x40008304#u32 v, m.bank⟩ := const_kept m v rfl (by decide)
theorem k_clr (m : MFile) (v : U32) : mfile.write m 0x40008308#u32 v =
    ok ⟨m.rf.write 0x40008308#u32 v, m.bank⟩ := const_kept m v rfl (by decide)
theorem k_cc0 (m : MFile) (v : U32) : mfile.write m 0x40008540#u32 v =
    ok ⟨m.rf.write 0x40008540#u32 v, m.bank⟩ := const_kept m v rfl (by decide)

instance mfile_t : RegsT mfile where
  read := fun _ _ => by simp [mfile]
  write := fun _ _ _ => by simp [mfile]
  write_u8 := fun _ _ _ => by simp [mfile]

theorem pend_eq (m : MFile) (n : U16) : nvic_set_pending mfile m n =
    (do let r ← nvic_set_pending model m.rf n; ok ⟨r, m.bank⟩) := by
  obtain ⟨m', h, _⟩ := P18.spec_returns (nvic_set_pending_t (ri := mfile) m n)
  obtain ⟨h1, h2⟩ := pend_kept h
  rw [h, h1, bind_ok, ← h2]

theorem clear_eq (m : MFile) (n : U16) : nvic_clear_pending mfile m n =
    (do let r ← nvic_clear_pending model m.rf n; ok ⟨r, m.bank⟩) := by
  obtain ⟨m', h, _⟩ := P18.spec_returns (nvic_clear_pending_t (ri := mfile) m n)
  obtain ⟨h1, h2⟩ := clear_kept h
  rw [h, h1, bind_ok, ← h2]

macro "tk" : tactic => `(tactic| simp only [mread, sread, swrite, bind_ok, lift, t_add_cap,
  t_add_evt, t_add_set, t_add_clr, t_add_cc0, t_add_cc1, k_cap, k_evt, k_set, k_clr, k_cc0,
  shl_1_16, vector24, Aeneas.Std.uncurry, bind_assoc_eq])

theorem ack_kept (m : MFile) : timer0.ack mfile m =
    (do let r ← timer0.ack model m.rf; ok ⟨r, m.bank⟩) := by
  unfold timer0.ack; tk

theorem cancel_kept (m : MFile) : timer0.cancel mfile m =
    (do let r ← timer0.cancel model m.rf; ok ⟨r, m.bank⟩) := by
  unfold timer0.cancel; tk; rw [clear_eq]

variable {E : Type}

theorem arm_kept (ei : drivers.Extend E) {m m' : MFile} {e e' : E} {t post : U64}
    (h : timer0.arm mfile ei m e t = ok (post, m', e')) :
    timer0.arm model ei m.rf e t = ok (post, m'.rf, e') ∧ m'.bank = m.bank := by
  unfold timer0.arm timer0.now at h ⊢
  revert h; tk; intro h
  simp only [bind_eq_ok] at h
  obtain ⟨p, ⟨⟨i, e1⟩, hx, hp⟩, h⟩ := h
  have hp := ok_inj hp
  subst hp
  rw [hx]; revert h; tk
  split
  · rw [pend_eq]; tk; intro h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  · intro h
    simp only [ok.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl, rfl⟩ := h
    exact ⟨rfl, rfl⟩

theorem rearm_kept (ei : drivers.Extend E) {m m' : MFile} {e e' : E} {t post : U64}
    (h : timer0.rearm mfile ei m e t = ok (post, m', e')) :
    timer0.rearm model ei m.rf e t = ok (post, m'.rf, e') ∧ m'.bank = m.bank := by
  unfold timer0.rearm timer0.now at h ⊢
  revert h; tk; rw [clear_eq]; tk; intro h
  simp only [bind_eq_ok] at h
  obtain ⟨_, ⟨r5, h5, hr⟩, p, ⟨⟨i, e1⟩, hx, hp⟩, h⟩ := h
  have hr := ok_inj hr
  subst hr
  have hp := ok_inj hp
  subst hp
  rw [h5]; tk
  rw [hx]; revert h; tk
  split
  · rw [pend_eq]; tk; intro h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  · intro h
    simp only [ok.injEq, Prod.mk.injEq] at h
    obtain ⟨rfl, rfl, rfl⟩ := h
    exact ⟨rfl, rfl⟩

end Hw

namespace P18
open rsk_kernel rsk_kernel.rsk_logic Hw

variable {E L : Type}

/-- The hardware: one register file with the MPU's bank, the state the
time base's extension counts wraps in, and the operations that are no
register drivers. -/
structure One (E L : Type) where
  m : MFile
  e : E
  l : L

/-- **One action on the hardware.** The time base's four actions and the
load of a view run the compiled drivers on the one register file
(`apply::Target`, `unsafe_module::hw::timebase_*` and `hw::mpu_load` on
the nRF52840); every other action is the compiled `apply_on` on it. -/
def one_apply (ei : arch.cm4.drivers.Extend E) (li : arch.cm4.apply.Leaves L) (o : One E L) :
    arch.cm4.entry.Action → Result (One E L)
  | .ArmCompare t => do
    let (_, m, e) ← arch.cm4.drivers.timer0.arm mfile ei o.m o.e t
    ok ⟨m, e, o.l⟩
  | .RearmCompare t => do
    let (_, m, e) ← arch.cm4.drivers.timer0.rearm mfile ei o.m o.e t
    ok ⟨m, e, o.l⟩
  | .CancelCompare => do
    let m ← arch.cm4.drivers.timer0.cancel mfile o.m
    ok ⟨m, o.e, o.l⟩
  | .TimebaseAck => do
    let m ← arch.cm4.drivers.timer0.ack mfile o.m
    ok ⟨m, o.e, o.l⟩
  | .LoadView _ v => do
    let m ← arch.cm4.drivers.mpu.mpu_load mfile o.m v
    let l ← li.barrier o.l
    ok ⟨m, o.e, l⟩
  | act => do
    let (m, l) ← arch.cm4.apply.apply_on mfile li o.m o.l act
    ok ⟨m, o.e, l⟩

/-- The actions `one_apply` gives to `apply_on`. -/
def OtherAct : arch.cm4.entry.Action → Prop
  | .ArmCompare _ => False
  | .RearmCompare _ => False
  | .CancelCompare => False
  | .TimebaseAck => False
  | .LoadView _ _ => False
  | _ => True

set_option maxHeartbeats 4000000 in
/-- **`apply_on` on the register file with the bank is `apply_on` on the
register file, and leaves the bank.** -/
theorem apply_on_kept {li : arch.cm4.apply.Leaves L} {m m' : MFile} {l l' : L}
    {act : arch.cm4.entry.Action} (h : arch.cm4.apply.apply_on mfile li m l act = ok (m', l')) :
    arch.cm4.apply.apply_on Hw.model li m.rf l act = ok (m'.rf, l') ∧ m'.bank = m.bank := by
  cases act <;> simp only [arch.cm4.apply.apply_on] at h ⊢
  case Pend n =>
    rw [pend_eq] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case ClearPending n =>
    rw [clear_eq] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case Enable n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    obtain ⟨h1, h2⟩ := enable_kept hr
    rw [h1]; exact ⟨by simp only [bind_ok], h2⟩
  case Disable n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    obtain ⟨h1, h2⟩ := disable_kept hr
    rw [h1]; exact ⟨by simp only [bind_ok], h2⟩
  case SetPriority n p =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    obtain ⟨h1, h2⟩ := prio_kept hr
    rw [h1]; exact ⟨by simp only [bind_ok], h2⟩
  case DwtEnable =>
    rw [dwt_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case PrigroupAllPreempt =>
    rw [prigroup_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case Nonbasethrdena on =>
    rw [nonbase_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case Disdefwbuf on =>
    rw [disdef_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case KernelExceptionPriorities =>
    rw [kexc_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, rfl, rfl⟩ := h
    rw [hr]; exact ⟨by simp only [bind_ok], rfl⟩
  case FpuEager fz =>
    rw [fpu_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, _, hl, rfl, rfl⟩ := h
    rw [hr, hl]; exact ⟨by simp only [bind_ok], rfl⟩
  case MpuEnableBackground =>
    rw [mpuen_kept] at h
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, ⟨r, hr, rfl⟩, _, hl, rfl, rfl⟩ := h
    rw [hr, hl]; exact ⟨by simp only [bind_ok], rfl⟩
  all_goals
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hl, rfl, rfl⟩ := h
    rw [hl]; exact ⟨by simp only [bind_ok], rfl⟩

/-! ## The model and the hardware -/

/-- What the Kernel's actions say of the compare and of the view. `cmp`:
`none` nothing is said, `some none` cancelled, `some (some t)` armed for
the instant `t`. `view`: the last view loaded. -/
structure TV where
  cmp : Option (Option U64)
  view : Option Hw.MView

/-- One action on it. -/
def tstep (g : TV) : arch.cm4.entry.Action → TV
  | .ArmCompare t => { g with cmp := some (some t) }
  | .RearmCompare t => { g with cmp := some (some t) }
  | .CancelCompare => { g with cmp := some none }
  | .TimebaseInit => { g with cmp := none }
  | .LoadView _ v => { g with view := some v }
  | _ => g

/-- The compare interrupt's enable bit (INTENSET, bit 16). -/
def cmpOn (r : Hw.RegFile) : Bool := r.inten.bv.getLsbD 16

/-- The registers hold what the model says. -/
def Shows (o : One E L) (g : TV) : Prop :=
  (∀ t, g.cmp = some (some t) →
    o.m.rf.mem Hw.T_CC0 = UScalar.cast .U32 t ∧ cmpOn o.m.rf = true) ∧
  (g.cmp = some none → cmpOn o.m.rf = false) ∧
  (∀ v, g.view = some v → Hw.ViewRules v → Hw.HoldsView o.m.bank v)

/-- A step that leaves the compare register, its interrupt and the bank. -/
theorem Shows.keep {o o' : One E L} {g : TV} (h : Shows o g)
    (h1 : o'.m.rf.mem Hw.T_CC0 = o.m.rf.mem Hw.T_CC0) (h2 : o'.m.rf.inten = o.m.rf.inten)
    (h3 : o'.m.bank = o.m.bank) : Shows o' g := by
  unfold Shows cmpOn at *
  rw [h1, h2, h3]; exact h

/-- What the configuration drivers and the line drivers leave. -/
def CmpKept (r r' : Hw.RegFile) : Prop := r'.mem Hw.T_CC0 = r.mem Hw.T_CC0 ∧ r'.inten = r.inten

set_option maxHeartbeats 4000000 in
/-- **No action `apply_on` runs changes the compare register or its
interrupt.** -/
theorem apply_on_cmp {li : arch.cm4.apply.Leaves L} {r r' : Hw.RegFile} {l l' : L}
    {act : arch.cm4.entry.Action} (h : arch.cm4.apply.apply_on Hw.model li r l act = ok (r', l')) :
    CmpKept r r' := by
  cases act <;> simp only [arch.cm4.apply.apply_on] at h
  case Pend n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    rcases Hw.nvic_set_pending_spec hr with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩ <;> exact ⟨rfl, rfl⟩
  case ClearPending n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    rcases Hw.nvic_clear_pending_spec hr with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩ <;> exact ⟨rfl, rfl⟩
  case Enable n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    rcases Hw.nvic_enable_spec hr with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩ <;> exact ⟨rfl, rfl⟩
  case Disable n =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    rcases Hw.nvic_disable_spec hr with ⟨rfl, _⟩ | ⟨_, _, _, _, rfl⟩ <;> exact ⟨rfl, rfl⟩
  case SetPriority n p =>
    simp only [bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    obtain ⟨_, hr, rfl, rfl⟩ := h
    rcases Hw.nvic_set_priority_spec hr with ⟨rfl, _⟩ | ⟨_, _, rfl⟩ <;> exact ⟨rfl, rfl⟩
  all_goals
    simp only [Hw.dwt_enable_spec, Hw.set_prigroup_all_preempt_spec, Hw.set_nonbasethrdena_spec,
      Hw.set_disdefwbuf_spec, Hw.set_kernel_exception_priorities_spec, Hw.fpu_configure_eager_spec,
      Hw.mpu_enable_background_spec, bind_ok, bind_eq_ok, ok.injEq, Prod.mk.injEq] at h
    first
      | (obtain ⟨_, _, rfl, _⟩ := h; exact ⟨rfl, rfl⟩)
      | (obtain ⟨rfl, _⟩ := h
         refine ⟨?_, rfl⟩
         simp [Hw.T_CC0])

theorem other_apply {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    {act : arch.cm4.entry.Action} (ha : OtherAct act) (h : one_apply ei li o act = ok o') :
    arch.cm4.apply.apply_on mfile li o.m o.l act = ok (o'.m, o'.l) ∧ o'.e = o.e := by
  cases act <;> simp only [OtherAct] at ha <;>
    (simp only [one_apply] at h
     obtain ⟨⟨m, l⟩, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
     have h2 := ok_inj h2
     subst h2
     exact ⟨h1, rfl⟩)

/-- The four timer actions and the load, on the register file. -/
theorem arm_step {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    {t : U64} (h : one_apply ei li o (.ArmCompare t) = ok o') :
    ∃ post, arch.cm4.drivers.timer0.arm Hw.model ei o.m.rf o.e t = ok (post, o'.m.rf, o'.e) ∧
      o'.m.bank = o.m.bank ∧ o'.l = o.l := by
  simp only [one_apply] at h
  obtain ⟨⟨post, m, e⟩, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  have h2 := ok_inj h2
  subst h2
  obtain ⟨a, b⟩ := arm_kept ei h1
  exact ⟨post, a, b, rfl⟩

theorem rearm_step {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    {t : U64} (h : one_apply ei li o (.RearmCompare t) = ok o') :
    ∃ post, arch.cm4.drivers.timer0.rearm Hw.model ei o.m.rf o.e t = ok (post, o'.m.rf, o'.e) ∧
      o'.m.bank = o.m.bank ∧ o'.l = o.l := by
  simp only [one_apply] at h
  obtain ⟨⟨post, m, e⟩, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  have h2 := ok_inj h2
  subst h2
  obtain ⟨a, b⟩ := rearm_kept ei h1
  exact ⟨post, a, b, rfl⟩

theorem cancel_step {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    (h : one_apply ei li o .CancelCompare = ok o') :
    arch.cm4.drivers.timer0.cancel Hw.model o.m.rf = ok o'.m.rf ∧
      o'.m.bank = o.m.bank ∧ o'.l = o.l := by
  simp only [one_apply, cancel_kept] at h
  obtain ⟨m, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  obtain ⟨r, h3, h4⟩ := (bind_eq_ok _ _ _).1 h1
  have h2 := ok_inj h2
  have h4 := ok_inj h4
  subst h4 h2
  exact ⟨h3, rfl, rfl⟩

theorem ack_step {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    (h : one_apply ei li o .TimebaseAck = ok o') :
    arch.cm4.drivers.timer0.ack Hw.model o.m.rf = ok o'.m.rf ∧
      o'.m.bank = o.m.bank ∧ o'.l = o.l := by
  simp only [one_apply, ack_kept] at h
  obtain ⟨m, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  obtain ⟨r, h3, h4⟩ := (bind_eq_ok _ _ _).1 h1
  have h2 := ok_inj h2
  have h4 := ok_inj h4
  subst h4 h2
  exact ⟨h3, rfl, rfl⟩

theorem load_step {ei : arch.cm4.drivers.Extend E} {li : arch.cm4.apply.Leaves L} {o o' : One E L}
    {p : U8} {v : Hw.MView} (h : one_apply ei li o (.LoadView p v) = ok o') :
    arch.cm4.drivers.mpu.mpu_load mfile o.m v = ok o'.m ∧ li.barrier o.l = ok o'.l := by
  simp only [one_apply] at h
  obtain ⟨m, h1, h⟩ := (bind_eq_ok _ _ _).1 h
  obtain ⟨l, h2, h⟩ := (bind_eq_ok _ _ _).1 h
  have h := ok_inj h
  subst h
  exact ⟨h1, h2⟩

/-- The load leaves every register but the MPU's, whatever the view. -/
theorem mpu_load_rf {m m' : MFile} {v : Hw.MView}
    (h : arch.cm4.drivers.mpu.mpu_load mfile m v = ok m') : RfKept m.rf m'.rf := by
  exact (Hw.mpu_load_holds h).2

variable {li : arch.cm4.apply.Leaves L} {lv : L → LV} {ei : arch.cm4.drivers.Extend E}

/-- **The hardware model stays in agreement with the one hardware**, the
timer's and the MPU's writes among the rest. -/
theorem one_agree [LSpec li lv] {o o' : One E L} {act : arch.cm4.entry.Action} {g : HV} {g2 : HV2}
    (h : one_apply ei li o act = ok o') (ha : Agree lv o.m.rf o.l g g2) :
    Agree lv o'.m.rf o'.l (hstep g act) (hstep2 g2 act) := by
  by_cases hot : OtherAct act
  · exact apply_on_agree (apply_on_kept (other_apply hot h).1).1 ha
  · cases act <;> first | exact absurd trivial hot | skip
    case ArmCompare t =>
      obtain ⟨post, h1, _, hl⟩ := arm_step h
      refine ha.keep (by rw [hl]) rfl rfl rfl rfl ?_
      rcases (Hw.arm_spec ei h1).2 with ⟨_, e⟩ | ⟨_, _, _, e⟩ <;> rw [e] <;>
        exact fun _ => ⟨rfl, rfl⟩
    case RearmCompare t =>
      obtain ⟨post, h1, _, hl⟩ := rearm_step h
      refine ha.keep (by rw [hl]) rfl rfl rfl rfl ?_
      obtain ⟨_, _, _, hh⟩ := Hw.rearm_spec ei h1
      rcases hh with ⟨_, e⟩ | ⟨_, _, _, e⟩ <;> rw [e] <;> exact fun _ => ⟨rfl, rfl⟩
    case CancelCompare =>
      obtain ⟨h1, _, hl⟩ := cancel_step h
      refine ha.keep (by rw [hl]) rfl rfl rfl rfl ?_
      obtain ⟨_, _, e⟩ := Hw.cancel_spec h1
      rw [e]; exact fun _ => ⟨rfl, rfl⟩
    case TimebaseAck =>
      obtain ⟨h1, _, hl⟩ := ack_step h
      refine ha.keep (by rw [hl]) rfl rfl rfl rfl ?_
      rw [Hw.ack_spec h1]; exact fun _ => ⟨rfl, rfl⟩
    case LoadView p v =>
      obtain ⟨h1, h2⟩ := load_step h
      obtain ⟨k1, _, _, k4, _⟩ := mpu_load_rf h1
      refine ha.keep (LSpec.barrier (lv := lv) h2) rfl rfl rfl rfl fun x => ?_
      unfold Hw.lineEn Hw.linePrio
      rw [k1, k4]; exact ⟨rfl, rfl⟩

theorem bit16 : (65536#u32 : U32).bv.getLsbD 16 = true := by decide

/-- **The registers keep showing what the Kernel's actions said**: the
compare armed or cancelled, and the view the MPU holds. -/
theorem one_shows {o o' : One E L} {act : arch.cm4.entry.Action} {g : TV}
    (h : one_apply ei li o act = ok o') (hs : Shows o g) : Shows o' (tstep g act) := by
  by_cases hot : OtherAct act
  · obtain ⟨h1, _⟩ := other_apply hot h
    obtain ⟨h2, h3⟩ := apply_on_kept h1
    obtain ⟨c1, c2⟩ := apply_on_cmp h2
    have hk := hs.keep (o' := o') c1 c2 h3
    cases act <;> first
      | exact hk
      | exact hot.elim
      | skip
    case TimebaseInit =>
      exact ⟨fun t ht => by simp [tstep] at ht, fun ht => by simp [tstep] at ht, hk.2.2⟩
  · cases act <;> first | exact absurd trivial hot | skip
    case ArmCompare t =>
      obtain ⟨post, h1, hb, _⟩ := arm_step h
      refine ⟨fun t' ht => ?_, fun ht => by simp [tstep] at ht, fun v hv => by
        rw [hb]; exact hs.2.2 v hv⟩
      have : t = t' := by simpa [tstep] using ht
      subst this
      rcases (Hw.arm_spec ei h1).2 with ⟨_, e⟩ | ⟨_, _, _, e⟩ <;> rw [e] <;>
        simp [cmpOn, Hw.RegFile.setMem, Hw.RegFile.setInten, Hw.RegFile.setPending0, Hw.T_CC0,
          Hw.T_CAP]
    case RearmCompare t =>
      obtain ⟨post, h1, hb, _⟩ := rearm_step h
      refine ⟨fun t' ht => ?_, fun ht => by simp [tstep] at ht, fun v hv => by
        rw [hb]; exact hs.2.2 v hv⟩
      have : t = t' := by simpa [tstep] using ht
      subst this
      obtain ⟨_, _, _, hh⟩ := Hw.rearm_spec ei h1
      rcases hh with ⟨_, e⟩ | ⟨_, _, _, e⟩ <;> rw [e] <;>
        simp [cmpOn, Hw.RegFile.setMem, Hw.RegFile.setInten, Hw.RegFile.setPending0, Hw.T_CC0,
          Hw.T_CAP, Hw.T_EVT]
    case CancelCompare =>
      obtain ⟨h1, hb, _⟩ := cancel_step h
      refine ⟨fun t' ht => by simp [tstep] at ht, fun _ => ?_, fun v hv => by
        rw [hb]; exact hs.2.2 v hv⟩
      obtain ⟨_, _, e⟩ := Hw.cancel_spec h1
      rw [e]
      simp [cmpOn, Hw.RegFile.setMem, Hw.RegFile.setInten, Hw.RegFile.setPending0]
    case TimebaseAck =>
      obtain ⟨h1, hb, _⟩ := ack_step h
      refine hs.keep ?_ ?_ hb <;> rw [Hw.ack_spec h1]
      simp [Hw.T_CC0, Hw.T_EVT]
    case LoadView p v =>
      obtain ⟨h1, _⟩ := load_step h
      obtain ⟨_, _, k3, _, k5⟩ := mpu_load_rf h1
      refine ⟨fun t ht => ?_, fun ht => ?_, fun v' hv hr => ?_⟩
      · obtain ⟨a, b⟩ := hs.1 t ht
        refine ⟨(k5 _ (Or.inl (by decide))).trans a, ?_⟩
        unfold cmpOn at *; rw [k3]; exact b
      · have := hs.2.1 ht
        unfold cmpOn at *; rw [k3]; exact this
      · have : v = v' := by simpa [tstep] using hv
        subst this
        exact (Hw.mpu_load_holds h1).1 hr

/-- **No due instant waits for the counter to wrap**: after an arm or a
rearm for `t`, the time read after the writes is before `t`, or the time
base's line (8) is pending in the NVIC. -/
theorem one_arm_due {o o' : One E L} {t : U64} {act : arch.cm4.entry.Action}
    (ha : act = .ArmCompare t ∨ act = .RearmCompare t) (h : one_apply ei li o act = ok o') :
    ∃ (low : U32) (post : U64), ei.extend o.e low = ok (post, o'.e) ∧
      (post.val < t.val ∨ (o'.m.rf.pending 0).bv.getLsbD 8 = true) := by
  rcases ha with rfl | rfl
  · obtain ⟨post, h1, _⟩ := arm_step h
    obtain ⟨hx, hh⟩ := Hw.arm_spec ei h1
    refine ⟨_, post, hx, ?_⟩
    rcases hh with ⟨hlt, _⟩ | ⟨_, m, hm, e⟩
    · exact Or.inl hlt
    · right; rw [e]
      simp [Hw.RegFile.setMem, Hw.RegFile.setInten, Hw.RegFile.setPending0, hm]
  · obtain ⟨post, h1, _⟩ := rearm_step h
    obtain ⟨hx, _, _, hh⟩ := Hw.rearm_spec ei h1
    refine ⟨_, post, hx, ?_⟩
    rcases hh with ⟨hlt, _⟩ | ⟨_, m, hm, e⟩
    · exact Or.inl hlt
    · right; rw [e]
      simp [Hw.RegFile.setMem, Hw.RegFile.setInten, Hw.RegFile.setPending0, hm]

/-! ## The hardware as an implementation of `KernelArch` -/

/-- The trait's methods that no register driver serves: the two copies, by
what they do to the operations left, and the four readings. -/
structure RestOne (E L : Type) where
  copy_in : L → U32 → U32 → U32 → Result (U32 × L)
  copy_out : L → U32 → U32 → U32 → Result (U32 × L)
  now : One E L → Result U64
  cycles : One E L → Result U32
  boot_checks : One E L → arch.cm4.plan.BootExpect → Result U32
  boot_info : One E L → Result U32

/-- The two copies leave BASEPRI and PRIMASK. -/
class RSpecOne (rs : RestOne E L) (lv : L → LV) : Prop where
  copy_in : ∀ {l a b c x l'}, rs.copy_in l a b c = ok (x, l') → lv l' = lv l
  copy_out : ∀ {l a b c x l'}, rs.copy_out l a b c = ok (x, l') → lv l' = lv l

/-- The hardware and the three models the Kernel's actions have stepped. -/
structure MachOne (E L : Type) where
  o : One E L
  g : HV
  g2 : HV2
  tv : TV

/-- Every model says what the hardware holds. -/
def MOk (lv : L → LV) (m : MachOne E L) : Prop := Agree lv m.o.m.rf m.o.l m.g m.g2 ∧ Shows m.o m.tv

/-- The hardware with its models in agreement. -/
def MO (E : Type) {L : Type} (lv : L → LV) : Type := { m : MachOne E L // MOk lv m }

/-- A step of the hardware with the models' step, kept in agreement. Where
the step does not return, the bind gives its failure. -/
noncomputable def ostep {α : Type} (m : MO E lv) (x : Result (α × One E L)) (g : HV) (g2 : HV2)
    (tv : TV) (hx : ∀ a o', x = ok (a, o') → MOk lv ⟨o', g, g2, tv⟩) : Result (α × MO E lv) :=
  open Classical in
  if h : ∃ p, x = ok p then
    ok (h.choose.1, ⟨⟨h.choose.2, g, g2, tv⟩, hx _ _ h.choose_spec⟩)
  else Std.bind x (fun _ => fail .panic)

theorem ostep_ok {α : Type} {m m' : MO E lv} {x : Result (α × One E L)} {g : HV} {g2 : HV2} {tv : TV}
    {hx : ∀ a o', x = ok (a, o') → MOk lv ⟨o', g, g2, tv⟩} {a : α}
    (h : ostep m x g g2 tv hx = ok (a, m')) :
    x = ok (a, m'.1.o) ∧ m'.1.g = g ∧ m'.1.g2 = g2 ∧ m'.1.tv = tv := by
  unfold ostep at h
  split at h
  · rename_i he
    have e := ok_inj h
    have e1 := congrArg Prod.fst e
    have e2 := congrArg Prod.snd e
    dsimp only at e1 e2
    subst e1 e2
    exact ⟨he.choose_spec, rfl, rfl, rfl⟩
  · obtain ⟨_, _, h⟩ := (bind_eq_ok _ _ _).1 h
    simp at h

/-- A value beside the hardware a method returns. -/
def unit1 (x : Result (One E L)) : Result (Unit × One E L) := do
  let o ← x
  ok ((), o)

theorem unit1_ok {x : Result (One E L)} {u : Unit} {o : One E L} (h : unit1 x = ok (u, o)) :
    x = ok o := by
  obtain ⟨o1, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  have := congrArg Prod.snd (ok_inj h2)
  dsimp only at this
  rw [h1, this]

/-- A method that returns the hardware. -/
noncomputable def drop1 {M : Type} (x : Result (Unit × M)) : Result M := do
  let p ← x
  ok p.2

theorem drop1_ok {M : Type} {x : Result (Unit × M)} {m : M} (h : drop1 x = ok m) :
    x = ok ((), m) := by
  obtain ⟨⟨_, m1⟩, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  have := ok_inj h2
  dsimp only at this
  rw [h1, this]

/-- The clearing of a pending supervisor call and the discard of a
stacking fault: the compiled drivers on the one register file. -/
def svcclr1 (o : One E L) : Result (One E L) := do
  let m ← arch.cm4.drivers.svc_clear_pending mfile o.m
  ok ⟨m, o.e, o.l⟩
def discard1 (o : One E L) : Result (One E L) := do
  let m ← arch.cm4.drivers.stacking_fault_discard mfile o.m
  ok ⟨m, o.e, o.l⟩
def copy1 (f : L → U32 → U32 → U32 → Result (U32 × L)) (o : One E L) (a b c : U32) :
    Result (U32 × One E L) := do
  let (x, l) ← f o.l a b c
  ok (x, ⟨o.m, o.e, l⟩)

theorem svcclr1_mok {m : MO E lv} {u : Unit} {o' : One E L}
    (h : unit1 (svcclr1 m.1.o) = ok (u, o')) : MOk lv ⟨o', m.1.g, m.1.g2, m.1.tv⟩ := by
  have h := unit1_ok h
  unfold svcclr1 at h
  rw [svcclr_kept] at h
  obtain ⟨m1, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  obtain ⟨r, h3, h4⟩ := (bind_eq_ok _ _ _).1 h1
  have h2 := ok_inj h2
  have h4 := ok_inj h4
  subst h4 h2
  refine ⟨m.2.1.keep rfl rfl rfl rfl rfl fun x => ⟨(Hw.svc_clear_pending_lines h3 x).1,
    (Hw.svc_clear_pending_lines h3 x).2.1⟩, m.2.2.keep ?_ ?_ rfl⟩ <;>
    (rw [Hw.svc_clear_pending_spec] at h3
     have h3 := ok_inj h3
     dsimp only
     rw [← h3]
     split <;> simp [Hw.T_CC0])

theorem discard1_mok {m : MO E lv} {u : Unit} {o' : One E L}
    (h : unit1 (discard1 m.1.o) = ok (u, o')) : MOk lv ⟨o', m.1.g, m.1.g2, m.1.tv⟩ := by
  have h := unit1_ok h
  unfold discard1 at h
  rw [discard_kept] at h
  obtain ⟨m1, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  obtain ⟨r, h3, h4⟩ := (bind_eq_ok _ _ _).1 h1
  have h2 := ok_inj h2
  have h4 := ok_inj h4
  subst h4 h2
  refine ⟨m.2.1.keep rfl rfl rfl rfl rfl fun x => ⟨(Hw.stacking_fault_discard_lines h3 x).1,
    (Hw.stacking_fault_discard_lines h3 x).2.1⟩, m.2.2.keep ?_ ?_ rfl⟩ <;>
    (rw [Hw.stacking_fault_discard_spec] at h3
     have h3 := ok_inj h3
     dsimp only
     rw [← h3]
     unfold Hw.discarded
     dsimp only
     split <;> split <;> simp [Hw.T_CC0])

theorem copy1_mok {f : L → U32 → U32 → U32 → Result (U32 × L)}
    (hf : ∀ {l a b c x l'}, f l a b c = ok (x, l') → lv l' = lv l) {m : MO E lv} {a b c x : U32}
    {o' : One E L} (h : copy1 f m.1.o a b c = ok (x, o')) :
    MOk lv ⟨o', m.1.g, m.1.g2, m.1.tv⟩ := by
  obtain ⟨⟨y, l⟩, h1, h2⟩ := (bind_eq_ok _ _ _).1 h
  have h2 := congrArg Prod.snd (ok_inj h2)
  dsimp only at h2
  subst h2
  exact ⟨m.2.1.keep (hf h1) rfl rfl rfl rfl (same_lines _), m.2.2.keep rfl rfl rfl⟩

/-- **The one hardware as the Kernel has it.** -/
noncomputable def archOne (ei : arch.cm4.drivers.Extend E) (li : arch.cm4.apply.Leaves L)
    (rs : RestOne E L) (lv : L → LV) [LSpec li lv] [RSpecOne rs lv] :
    arch.cm4.entry.KernelArch (MO E lv) where
  apply := fun m act => drop1 (ostep m (unit1 (one_apply ei li m.1.o act)) (hstep m.1.g act)
    (hstep2 m.1.g2 act) (tstep m.1.tv act)
    fun _ _ h => ⟨one_agree (unit1_ok h) m.2.1, one_shows (unit1_ok h) m.2.2⟩)
  svc_clear_pending := fun m => drop1 (ostep m (unit1 (svcclr1 m.1.o)) m.1.g m.1.g2 m.1.tv
    fun _ _ h => svcclr1_mok h)
  stacking_fault_discard := fun m => drop1 (ostep m (unit1 (discard1 m.1.o)) m.1.g m.1.g2 m.1.tv
    fun _ _ h => discard1_mok h)
  copy_in := fun m a b c => ostep m (copy1 rs.copy_in m.1.o a b c) m.1.g m.1.g2 m.1.tv
    fun _ _ h => copy1_mok (RSpecOne.copy_in (rs := rs) (lv := lv)) h
  copy_out := fun m a b c => ostep m (copy1 rs.copy_out m.1.o a b c) m.1.g m.1.g2 m.1.tv
    fun _ _ h => copy1_mok (RSpecOne.copy_out (rs := rs) (lv := lv)) h
  now := fun m => rs.now m.1.o
  cycles := fun m => rs.cycles m.1.o
  boot_checks := fun m e => rs.boot_checks m.1.o e
  boot_info := fun m => rs.boot_info m.1.o

/-- The contract of the `KernelArch` trait for the compare and the view. -/
class TSpec {A : Type} (ai : arch.cm4.entry.KernelArch A) (tv : A → TV) : Prop where
  apply : ∀ {hw act hw'}, ai.apply hw act = ok hw' → tv hw' = tstep (tv hw) act
  svc_clear_pending : ∀ {hw hw'}, ai.svc_clear_pending hw = ok hw' → tv hw' = tv hw
  stacking_fault_discard : ∀ {hw hw'}, ai.stacking_fault_discard hw = ok hw' → tv hw' = tv hw
  copy_in : ∀ {hw a b c x hw'}, ai.copy_in hw a b c = ok (x, hw') → tv hw' = tv hw
  copy_out : ∀ {hw a b c x hw'}, ai.copy_out hw a b c = ok (x, hw') → tv hw' = tv hw

/-- The three models of the hardware. -/
def hvO (m : MO E lv) : HV := m.1.g
def hv2O (m : MO E lv) : HV2 := m.1.g2
def tvO (m : MO E lv) : TV := m.1.tv

instance archOne_hspec {rs : RestOne E L} [LSpec li lv] [RSpecOne rs lv] :
    HSpec (archOne ei li rs lv) (hvO (E := E) (lv := lv)) where
  apply := fun h => (ostep_ok (drop1_ok h)).2.1
  svc_clear_pending := fun h => (ostep_ok (drop1_ok h)).2.1
  stacking_fault_discard := fun h => (ostep_ok (drop1_ok h)).2.1
  copy_in := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_in (rs := rs) (lv := lv)) h) h).2.1
  copy_out := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_out (rs := rs) (lv := lv)) h) h).2.1

instance archOne_hspec2 {rs : RestOne E L} [LSpec li lv] [RSpecOne rs lv] :
    HSpec2 (archOne ei li rs lv) (hv2O (E := E) (lv := lv)) where
  apply := fun h => (ostep_ok (drop1_ok h)).2.2.1
  svc_clear_pending := fun h => (ostep_ok (drop1_ok h)).2.2.1
  stacking_fault_discard := fun h => (ostep_ok (drop1_ok h)).2.2.1
  copy_in := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_in (rs := rs) (lv := lv)) h) h).2.2.1
  copy_out := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_out (rs := rs) (lv := lv)) h) h).2.2.1

/-- **The one hardware meets the contract for the compare and the view.** -/
instance archOne_tspec {rs : RestOne E L} [LSpec li lv] [RSpecOne rs lv] :
    TSpec (archOne ei li rs lv) (tvO (E := E) (lv := lv)) where
  apply := fun h => (ostep_ok (drop1_ok h)).2.2.2
  svc_clear_pending := fun h => (ostep_ok (drop1_ok h)).2.2.2
  stacking_fault_discard := fun h => (ostep_ok (drop1_ok h)).2.2.2
  copy_in := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_in (rs := rs) (lv := lv)) h) h).2.2.2
  copy_out := fun {hw a b c x hw'} h => (ostep_ok (m := hw)
    (hx := fun _ _ h => copy1_mok (RSpecOne.copy_out (rs := rs) (lv := lv)) h) h).2.2.2

/-- **The registers, read off the models**: whatever entry cores have run
on it, the hardware holds BASEPRI, PRIMASK and the lines of the first two
models, the compare of the third, and its view in the MPU. -/
theorem one_holds (m : MO E lv) : Agree lv m.1.o.m.rf m.1.o.l (hvO m) (hv2O m) ∧ Shows m.1.o (tvO m) :=
  m.2

/-- **The contracts can be met**, and from any state of the hardware: the
leaves that hold the two values, copies that do nothing, and the first two
models read off the registers with nothing said of the third. -/
def restOneId (E L : Type) : RestOne E L where
  copy_in := fun l _ _ _ => ok (0#u32, l)
  copy_out := fun l _ _ _ => ok (0#u32, l)
  now := fun _ => ok 0#u64
  cycles := fun _ => ok 0#u32
  boot_checks := fun _ _ => ok 0#u32
  boot_info := fun _ => ok 0#u32

instance restOneId_spec : RSpecOne (restOneId E L) lv where
  copy_in := fun h => congrArg lv (congrArg Prod.snd (ok_inj h)).symm
  copy_out := fun h => congrArg lv (congrArg Prod.snd (ok_inj h)).symm

def moOf (o : One E L) : MO E lv :=
  ⟨⟨o, (maOf (lv := lv) o.m.rf o.l).1.g, (maOf (lv := lv) o.m.rf o.l).1.g2, ⟨none, none⟩⟩,
    (maOf (lv := lv) o.m.rf o.l).2, fun _ h => by simp at h, fun h => by simp at h,
    fun _ h => by simp at h⟩

end P18
