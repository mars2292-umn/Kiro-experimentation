import Sched.WorldTop
import Sched.StubExc
import Sched.BoundAll
import Tools.LinkBoundProofs
open Aeneas Aeneas.Std Result

/-! # The main stack's room, the machine's entry and the linked Kernel (2026-12-15)

What `Sched/WorldTop.lean` asks, met where it can be:

- `excEntry_hwEntryT`: `hwEntryT` of an exception entry of the machine
  (`Sched/ArmExc.lean`): the frame on the main stack is at most 108 bytes
  (an extended frame and the word the processor may insert), and at most 36
  when the interrupted context has no floating-point context
  (CONTROL.FPCA clear);
- `KSpecD.fix`: the trait's contract with the configuration's Priorities
  fixed, so that the levels in use are those of one configuration;
- `room_of_bound`: the room below `top` from the Link_Checker's verified
  bound (`bound_v::msp_value`, R37.2). `held` is what the reset handler
  still has on the main stack while the idle activity runs in it
  (`_stack_start` less `top`). This form rests on the bound's first case.
  Found here, 2026-12-15: the case of nested handlers had no term for
  `held`. Since the same day it counts the reset handler's whole usage, and
  `room_of_bound_reset` gets the room from that case, with no premise on
  the worst entry: what the reset handler holds is at most its usage;
- `bound_observe_ke`, `stub_reach_bound`: the invariant for the linked
  Kernel's `Bound`.

Handwritten; no `sorry`. -/

namespace Stub
open Arm

/-- **The frame an exception entry puts on the main stack**: none from the
process stack, else at most 108 bytes, and at most 36 without a
floating-point context. -/
theorem excEntry_hwEntryT (x : ExcIn) (a : Arm.St) (hal : a.sp.toNat % 4 = 0)
    (hroom : onPsp x a = false → 108 ≤ a.sp.toNat) {G : Int}
    (hG : 108 ≤ G ∨ (fpcaSet a = false ∧ 36 ≤ G)) :
    P18.hwEntryT G (((excEntry x a).lr.toNat : Nat) : Int)
      (((a.sp.toNat : Nat) : Int) - (((excEntry x a).sp.toNat : Nat) : Int)) (onPsp x a) := by
  refine ⟨excEntry_hwEntry x a hal hroom, ?_⟩
  have hlt := a.sp.isLt
  cases hp : onPsp x a
  · have hr := hroom hp
    have hfs : (Arm.frameSize a = 32 ∧ fpcaSet a = false) ∨
        (Arm.frameSize a = 104 ∧ fpcaSet a = true) := by
      unfold Arm.frameSize; cases fpcaSet a <;> simp
    have hsp : spIn x a = a.sp := by unfold spIn; rw [hp]; rfl
    have e1 : (a.sp - BitVec.ofNat 32 (Arm.frameSize a)).toNat = a.sp.toNat - Arm.frameSize a :=
      toNat_sub_lit a.sp _ (by rcases hfs with h | h <;> omega)
    have hfp : a.sp.toNat ≤ (framePtr x a).toNat + Arm.frameSize a + 4 := by
      unfold framePtr
      rw [hsp, e1]
      split
      · rw [ofNat_toNat_lt _ (by omega)]; omega
      · rw [ofNat_toNat_lt _ (by omega)]; omega
    have hsp' : (excEntry x a).sp = framePtr x a := by simp [excEntry, hp]
    rw [hsp']
    rcases hG with h | ⟨hf, h⟩
    · rcases hfs with h' | h' <;> omega
    · rcases hfs with h' | h'
      · omega
      · rw [hf] at h'; exact absurd h'.2 (by simp)
  · have hsp' : (excEntry x a).sp = a.sp := by simp [excEntry, hp]
    rw [hsp']
    rcases hG with h | ⟨_, h⟩ <;> omega

end Stub

namespace P18
open rsk_kernel rsk_kernel.rsk_logic Stub

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {kv : K → Arch.KV} {okK : K → Prop}

theorem KR.fix {pr : Nat → Nat} {k k' : K} (h : KR kv okK k' k) :
    KR kv (fun k => okK k ∧ (kv k).prio = pr) k' k := by
  rintro ⟨h1, h2⟩
  obtain ⟨a, b⟩ := h h1
  exact ⟨⟨a, b.2.2.1.trans h2⟩, b⟩

/-- The trait's contract with the Priorities of one configuration: no
method changes them. -/
theorem KSpecD.fix [KSpecD ki kv okK] (pr : Nat → Nat) :
    KSpecD ki kv (fun k => okK k ∧ (kv k).prio = pr) where
  kok h := KSpec.kok (ki := ki) (kv := kv) h.1
  depth e := KSpec.depth (ki := ki) (kv := kv) (okK := okK) e
  top h := KSpec.top (kv := kv) h.1
  job_info h := KSpec.job_info (kv := kv) h.1
  dispatch h e := by
    obtain ⟨a, b, c⟩ := KSpec.dispatch (kv := kv) h.1 e
    exact ⟨⟨a, b.trans h.2⟩, b, c⟩
  start e := (KSpec.start e).fix
  job_return e := (KSpec.job_return e).fix
  job_return_depth h := KSpec.job_return_depth h.1
  svc_lock e := (KSpec.svc_lock e).fix
  svc_unlock e := (KSpec.svc_unlock e).fix
  settle e := (KSpec.settle e).fix
  settle_depth h := KSpec.settle_depth h.1
  intake e := (KSpec.intake e).fix
  timer_event e := (KSpec.timer_event e).fix
  fault e := (KSpec.fault e).fix
  fault_of e := (KSpec.fault_of e).fix
  record_event e := (KSpec.record_event e).fix
  take_reinit e := (KSpec.take_reinit e).fix
  take_reinit_depth h := KSpec.take_reinit_depth h.1
  take_stop_dma e := (KSpec.take_stop_dma e).fix
  take_stop_dma_depth h := KSpec.take_stop_dma_depth h.1
  boot_failed e := (KSpec.boot_failed e).fix
  boot_info e := (KSpec.boot_info e).fix
  svc_lock_depth h := KSpecD.svc_lock_depth h.1
  svc_unlock_depth h := KSpecD.svc_unlock_depth h.1
  start_depth h := KSpecD.start_depth h.1
  fault_kernel_depth h := KSpecD.fault_kernel_depth h.1

/-- **The room from the Link_Checker's bound**: the bound it computed is at
most the bytes between the Kernel's RAM and `_stack_start`, and the worst
entry among the vectors, the reset handler's among them, uses at least what
the reset handler holds while the idle activity runs (`held`) and
`G - 28` bytes more. -/
theorem room_of_bound {i : rsk_link.bound_v.MspInputs} {a b c m : U64}
    (hb : rsk_link.bound_v.msp_value i = ok (some (a, b, c, m))) {kb stackStart : Nat}
    {top G : Int} {nl : Nat} (hfit : kb + m.val ≤ stackStart) (hlev : nl ≤ i.levels.val)
    {held : Int} (hheld : top = stackStart - held)
    (hworst : held + (G - 28) ≤ i.worst.val) :
    (kb : Int) + (nl * (i.record.val : Int) + G + 8) ≤ top := by
  have hs := rsk_link.msp_value_spec i
  rw [hb] at hs
  simp only [WP.spec_ok] at hs
  obtain ⟨_, _, _, hm⟩ := hs
  have h1 : rsk_link.mspA i ≤ m.val := by rw [hm]; exact Nat.le_max_left _ _
  unfold rsk_link.mspA at h1
  have h2 : nl * i.record.val ≤ i.levels.val * i.record.val := Nat.mul_le_mul_right _ hlev
  have h3 : ((nl * i.record.val : Nat) : Int) = nl * (i.record.val : Int) := by push_cast; rfl
  rw [← h3]
  generalize nl * i.record.val = x at *
  generalize i.levels.val * i.record.val = y at *
  omega

/-- **The room from the case of nested handlers** (2026-12-15): that case
counts the reset handler's usage, so the room follows from what the reset
handler holds being at most its usage (`hheld'`), with no premise on the
worst entry. `G` is the largest frame an exception entry puts on the main
stack: 108 bytes with a floating-point context, 36 without
(`Stub.excEntry_hwEntryT`). -/
theorem room_of_bound_reset {i : rsk_link.bound_v.MspInputs} {a b c m : U64}
    (hb : rsk_link.bound_v.msp_value i = ok (some (a, b, c, m))) {kb stackStart : Nat}
    {top G : Int} {nl : Nat} (hfit : kb + m.val ≤ stackStart) (hlev : nl ≤ i.levels.val)
    {held : Int} (hheld : top = stackStart - held) (hheld' : held ≤ i.reset.val)
    (hG : G ≤ 36 ∨ (i.any_fp = true ∧ G ≤ 108)) :
    (kb : Int) + (nl * (i.record.val : Int) + G + 8) ≤ top := by
  have hs := rsk_link.msp_value_spec i
  rw [hb] at hs
  simp only [WP.spec_ok] at hs
  obtain ⟨_, _, _, hm⟩ := hs
  have h1 : rsk_link.mspC i ≤ m.val := by
    rw [hm]; exact le_trans (Nat.le_max_right _ _) (Nat.le_max_right _ _)
  unfold rsk_link.mspC at h1
  have h2 : nl * i.record.val ≤ i.levels.val * i.record.val := Nat.mul_le_mul_right _ hlev
  have h3 : ((nl * i.record.val : Nat) : Int) = nl * (i.record.val : Int) := by push_cast; rfl
  rw [← h3]
  generalize nl * i.record.val = x at *
  generalize i.levels.val * i.record.val = y at *
  rcases hG with hG | ⟨hf, hG⟩
  · split at h1 <;> omega
  · rw [if_pos hf] at h1; omega

/-! ## The linked Kernel -/

variable {NT NR NL NP NS NE : Usize}

/-- The linked Kernel's observation of the time base is a `kernel` step. -/
theorem bound_observe_ke {pr : Nat → Nat} {b b' : arch.bound.Bound NT NR NP NL NS NE} {now : U64}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b') :
    KE kvB (fun b => okB b ∧ (kvB b).prio = pr) b' b := by
  rintro ⟨h1, h2⟩
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k h
  have hs := observe_sched hk
  have hv : kvB b' = kvB b := by unfold kvB; simp only [hc, hs]
  exact ⟨⟨bobserve_okb h h1, by rw [hv]; exact h2⟩,
    ⟨by rw [hv], fun _ _ => by rw [hv], by rw [hv], by rw [hv]⟩, by rw [hv]⟩

/-- **The invariant and a supervisor call, for the linked Kernel** with the
configuration `cfg0`: `Ls` is any list holding every Task's Priority. -/
theorem svc_stub_world_bound
    {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)} (hb : IsBound ki)
    {cfg0 : logic.Config NT NR NP} {tables : T} {kb ke : Nat} {R G top : Int} {Ls : List Nat}
    (hroom : MspRoom ti tables R G top kb ke Ls.length)
    (hL : ∀ t, prio cfg0 t ≠ 0 → prio cfg0 t ∈ Ls)
    {k k' kc kc' : arch.bound.Bound NT NR NP NL NS NE} {st sc st' : arch.cm4.plan.ArchState}
    {gs : List Int} {tp : Bool}
    {hw hw' hc hc' : A} {psp exc hop : U32} {frame frame' : Array U32 8#usize} {number : U8}
    (s h : M) (g : Int)
    (hr : StubReach ki ai ti kvB (fun b => okB b ∧ (kvB b).prio = prio cfg0) tables G top k st 0
      s.mem (s.sp + g) gs tp)
    (he : hwEntryT G s.lr g tp) (h8 : hasBit s.lr 8 = true)
    (hpsp : (psp.val : Int) = (svc_to_call s).r 0) (hexc : (exc.val : Int) = (svc_to_call s).r 1)
    (hchk : arch.cm4.entry.svc_check_core ki ai ti kc hc tables st psp exc
      = ok (none, kc', hc', sc))
    (hcore : arch.cm4.entry.svc_core ki ai ti k hw tables st frame number
      = ok ((hop, false), k', hw', st', frame')) :
    ∃ ws, World st.levels s.mem (s.sp + g) ws tp ∧
      (hasBit s.lr 4 = true → st.current_partition ≠ 255#u8 ∧ (psp.val : Int) = s.psp ∧
        (kb : Int) ≤ s.sp - 8 ∧ s.sp + g + framesLen (ws.map Prod.snd) ≤ (ke : Int) ∧
        (s.psp + 32 ≤ s.sp - 8 ∨ s.sp + g + framesLen (ws.map Prod.snd) ≤ s.psp)) ∧
      okB k' ∧ AI kvB k' st' hop.val ∧
      World st'.levels
        (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0) hop.val)).mem
        (s.sp + g) ws tp := by
  have : KSpecD ki kvB okB := bound_kspec hb
  have := KSpecD.fix (ki := ki) (kv := kvB) (okK := okB) (prio cfg0)
  obtain ⟨ws, w, hj, hok, hai, w', _⟩ := svc_stub_world_run hroom
    (fun k hk t ht => by rw [hk.2] at ht ⊢; exact hL t ht) s h g hr he h8 hpsp hexc hchk hcore
  exact ⟨ws, w, hj, hok.1, hai, w'⟩

end P18
