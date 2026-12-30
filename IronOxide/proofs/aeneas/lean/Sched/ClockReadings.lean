import Sched.Housekeeping
import Sched.ScriptEpilogue
open Aeneas Aeneas.Std Result

/-! # The Kernel's clock is never ahead of the readings it was handed (2026-12-01)

The wrap extension of the counter (`Hw/TimeBaseProofs.lean`) gives the
true instant when two consecutive readings are less than one counter
period apart. `Sched/Housekeeping.lean` proved the Kernel's part of that
premise up to one fact it took as given (`hk_reading_spaced`, `hkn`): that
the Kernel's reading is not after the true instant of the last reading of
the counter. This file proves the Kernel's side of that fact; the
counter's side is `Hw/TimeBaseSpaced.lean`.

- `start_now`, `intake_reading`, `b*_now`: what each function of the
  Kernel and each method of the linked Kernel does to the Kernel's
  reading: nothing, but for `intake` and `timer_event`, which leave at
  most the larger of the reading it had and the time argument.
- `WrM M`, `ShM M`: an item of an entry's path (`Wr` of
  `Sched/Script.lean`) whose time argument, when it has one, is at most
  `M`; a sequence of them.
- `timer_core_m`, `intake_core_m`, `raise_core_m`,
  `endpoint_send_core_m`, `svc_service_core_m`, `svc_core_m`,
  `irq_entry_core_m`: read from the cores as extracted, for any
  implementor of the interface: **every time argument an entry core
  passes to the Kernel is a value the hardware's `now` returned in that
  entry.** The cores with no such call are `Sched/Script.lean`'s
  (`En.toM`).
- `coreret_now`: **when no reading exceeds `M` and the linked Kernel's
  reading is at most `M`, it is at most `M` after any entry core.**
- `hk_reading_within`: with `HK`, the next reading is within
  `2,000,000 + latency` ticks of `M`.

What this does not say. The bound on the readings is asked of every state
of the hardware's type (`hM`): a model of the hardware up to an instant.
In the translation the trait's `now` takes the hardware and returns a
value and no state (`&self`); on the Target it runs the extension on the
Kernel's one `ArchState` through the trusted accessor. So that the values
`now` returns are the values `ArchState::extend` returns
(`Hw.Extends`) is not a statement of this translation, and the two files
are joined by that reading, not by a theorem. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The Kernel's functions -/

section kernel
variable {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}

theorem start_loop_now {cfg' : logic.Config NT NR NP} {t : Usize}
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) : k'.now = k.now := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => x.1.now = k.now) (fun r => r.1.now = k.now) ?_ ?_ (k, t) (k', cfg')
    rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hi hb
    dsimp only at hb hi ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    all_goals exact hi
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hb
    dsimp only at hb hi ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    all_goals exact hi

/-- `Kernel::start` leaves the reading. -/
theorem start_now (h : logic.kernel.Kernel.start k cfg = ok k') : k'.now = k.now := by
  unfold logic.kernel.Kernel.start at h
  simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
  obtain ⟨⟨k1, cfg1⟩, hl, h⟩ := h
  have hn := start_loop_now hl
  peel h
  all_goals exact hn

/-- `Kernel::intake_release` leaves the larger of the reading it had and
the one it was given. -/
theorem intake_release_reading {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') :
    k'.now.val = max k.now.val now.val := by
  obtain ⟨k1, ho, hc⟩ := intake_release_chain h
  have h1 := observe_now ho
  rcases hc with e | ⟨tm2, _, hkm⟩
  · have : k'.now = k1.now := congrArg Prod.fst e
    rw [this]; exact h1
  · have : k'.now = k1.now := hkm.1
    rw [this]; exact h1

/-- So does `Kernel::intake`. -/
theorem intake_reading {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake k cfg t sp now off = ok k') :
    k'.now.val = max k.now.val now.val := by
  unfold logic.kernel.Kernel.intake at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨k1, ho, _, _, s, _, k2, hk2, h⟩ := h
  have h1 := observe_now ho
  have h3 := intake_release_reading h
  have h2 : k2.now = k1.now := by
    peel hk2
    all_goals first
      | rfl
      | exact (deadline_miss_tk (by assumption)).1
  rw [h3, h2, h1]
  omega

end kernel

/-! ## The methods of the linked Kernel -/

section bound
variable {b b' : arch.bound.Bound NT NR NP NL NS NE}

theorem bstart_now (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start b = ok b') : b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start at h
  split at h
  · have h := ok_inj h; subst h; rfl
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact start_now hk

theorem bdispatch_now {t : U8} {pc : U32} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch b t pc = ok b') :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch at h
  simp only [bind_eq_ok] at h
  obtain ⟨k, hk, ⟨r, k1⟩, hs, h⟩ := h
  have h := ok_inj h; subst h
  have hd : k.now = b.kernel.now := by
    split at hk
    · simp only [bind_eq_ok] at hk
      obtain ⟨e, _, hk⟩ := hk
      split at hk
      · exact (dispatch_tk hk).1
      · have hk := ok_inj hk; subst hk; rfl
    · have hk := ok_inj hk; subst hk; rfl
  exact ((settle_tk hs).1).trans hd

theorem bjob_return_now {ec : U32} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return b ec = ok b') :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return at h
  split at h
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact (job_return_tk hk).1
  · have h := ok_inj h; subst h; rfl

theorem bsvc_lock_now {r : U8} {v : Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock b r = ok (v, b')) :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock at h
  split at h
  · have h := ok_inj h; cases h; rfl
  · simp only [lift, bind_ok] at h
    split at h
    · have h := ok_inj h; cases h; rfl
    · simp only [bind_eq_ok] at h
      obtain ⟨⟨v1, k⟩, hk, h⟩ := h
      have h := ok_inj h; cases h
      exact (svc_lock_tk hk).1

theorem bsvc_unlock_now {r : U8} {v : Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock b r = ok (v, b')) :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock at h
  split at h
  · have h := ok_inj h; cases h; rfl
  · simp only [bind_eq_ok] at h
    obtain ⟨⟨v1, k⟩, hk, h⟩ := h
    have h := ok_inj h; cases h
    exact (svc_unlock_tk hk).1

theorem bsettle_now {p : Option U8 × Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle b = ok (p, b')) :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at h
  simp only [bind_eq_ok] at h
  obtain ⟨⟨p1, k⟩, hk, h⟩ := h
  have h := ok_inj h; cases h
  exact (settle_tk hk).1

theorem bfault_now {kind : U8} {kn : Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault b kind kn = ok b') :
    b'.kernel.now = b.kernel.now :=
  (fault_tk (bound_fault h).1).1

theorem bfault_of_now {kind t : U8} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of b kind t = ok b') :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of at h
  simp only [lift, bind_ok] at h
  split at h
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact (fault_of_tk hk).1
  · have h := ok_inj h; subst h; rfl

theorem brecord_event_now {kind t : U8} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.record_event b kind t = ok b') :
    b'.kernel.now = b.kernel.now := by
  obtain ⟨_, e | hk⟩ := bound_record_event h
  · rw [e]
  · exact (record_event_tk hk).1

theorem btake_reinit_now {p : U8} {v : Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit b p = ok (v, b')) :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit at h
  simp only [lift, bind_ok] at h
  split at h
  · have h := ok_inj h; cases h; rfl
  · simp only [bind_eq_ok] at h
    obtain ⟨v1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨k, hk, h⟩ := h
      have h := ok_inj h; cases h
      obtain ⟨a, rfl⟩ := ack_reinit_upd hk
      rfl
    · have h := ok_inj h; cases h; rfl

theorem btake_stop_dma_now {p : U8} {v : Bool} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma b p = ok (v, b')) :
    b'.kernel.now = b.kernel.now := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma at h
  simp only [lift, bind_ok] at h
  split at h
  · have h := ok_inj h; cases h; rfl
  · simp only [bind_eq_ok] at h
    obtain ⟨v1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨k, hk, h⟩ := h
      have h := ok_inj h; cases h
      obtain ⟨a, rfl⟩ := ack_stop_dma_upd hk
      rfl
    · have h := ok_inj h; cases h; rfl

/-- `Bound`'s `intake` leaves a reading no later than the larger of the one
it had and the one it was given. -/
theorem bintake_now {t sp off : U8} {now : U64} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.intake b t sp now off = ok b') :
    b'.kernel.now.val ≤ max b.kernel.now.val now.val := by
  obtain ⟨_, e | ⟨now1, off1, hn, hk⟩⟩ := bound_intake h
  · rw [e]; omega
  · rw [intake_reading hk]; omega

/-- So does its `timer_event` (the reading it hands on is the one it was
given, or the operating duration when that is sooner). -/
theorem btimer_event_now {now : U64} {rc : U32} (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event b now rc = ok b') :
    b'.kernel.now.val ≤ max b.kernel.now.val now.val := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event at h
  simp only [bind_eq_ok] at h
  obtain ⟨now1, hn, k, hk, h⟩ := h
  have h := ok_inj h; subst h
  have h1 := (timer_event_reading hk).1
  have h2 : now1.val ≤ now.val := by
    split at hn
    · rename_i hgt
      have e := ok_inj hn; subst e; scalar_tac
    · have e := ok_inj hn; subst e; exact Nat.le_refl _
  dsimp only
  omega

end bound

/-! ## The entry cores: every time argument is a reading -/

section script
variable {K A T : Type _}
  (ki : _root_.rsk_kernel.arch.bound.KernelOps K)
  (ai : _root_.rsk_kernel.arch.cm4.entry.KernelArch A)
  (ti : _root_.rsk_kernel.arch.cm4.entry.Tables T)

/-- One item of a path (`Wr` of `Sched/Script.lean`) whose time argument,
when it has one (`intake`, `timer_event`), is at most `M`. -/
inductive WrM (M : Nat) : K → K → Prop
  | plain (l : Lbl) (k k' : K) (h : Wr ki l k k') (hl : (l != .intake && l != .timer) = true) :
      WrM M k k'
  | intake (k k' : K) (t sp : U8) (now : U64) (off : U8)
      (h : ki.intake k t sp now off = ok k') (hm : now.val ≤ M) : WrM M k k'
  | timer (k k' : K) (now : U64) (rc : U32) (h : ki.timer_event k now rc = ok k')
      (hm : now.val ≤ M) : WrM M k k'

/-- A finite sequence of them. -/
abbrev ShM (M : Nat) : K → K → Prop := Relation.ReflTransGen (WrM ki M)

variable {ki ai ti} {M : Nat}

theorem wp {l : Lbl} {k k' : K} (h : Wr ki l k k')
    (hl : (l != .intake && l != .timer) = true) : WrM ki M k k' := .plain _ _ _ h hl

theorem Sh.toM {ls : List Lbl} {k k' : K} (h : Sh ki ls k k')
    (hl : ls.all (fun l => l != .intake && l != .timer) = true) : ShM ki M k k' := by
  induction h with
  | nil k => exact .refl
  | cons l ls k k1 k2 h1 _ ih =>
    simp only [List.all_cons, Bool.and_eq_true] at hl
    exact .head (wp h1 (by simpa using hl.1)) (ih hl.2)

/-- A path with no `intake` and no `timer_event` in it. -/
theorem En.toM {L : List (List Lbl)} {k k' : K} (h : En ki L k k')
    (hl : L.all (fun ls => ls.all (fun l => l != .intake && l != .timer)) = true) :
    ShM ki M k k' := by
  obtain ⟨ls, hm, hs⟩ := h
  exact hs.toM (List.all_eq_true.mp hl _ hm)

theorem m_w {k k' : K} (h : WrM ki M k k') : ShM ki M k k' := .single h

theorem wm_apply {k k' : K} {hw hw' : A} {tables : T}
    {state state' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {safe : Bool}
    (h : _root_.rsk_kernel.arch.cm4.entry.apply_core ki ai ti k hw tables state = ok (safe, k', hw', state')) :
    WrM ki M k k' := wp (wr_apply h) rfl

theorem m_wa {k k1 k' : K} {hw hw' : A} {tables : T}
    {state state' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {safe : Bool}
    (h1 : WrM ki M k k1)
    (h : _root_.rsk_kernel.arch.cm4.entry.apply_core ki ai ti k1 hw tables state = ok (safe, k', hw', state')) :
    ShM ki M k k' := .head h1 (.single (wm_apply h))

theorem m_wwa {k k1 k2 k' : K} {hw hw' : A} {tables : T}
    {state state' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {safe : Bool}
    (h1 : WrM ki M k k1) (h2 : WrM ki M k1 k2)
    (h : _root_.rsk_kernel.arch.cm4.entry.apply_core ki ai ti k2 hw tables state = ok (safe, k', hw', state')) :
    ShM ki M k k' := .head h1 (.head h2 (.single (wm_apply h)))

theorem ShM.then_apply {k k1 k' : K} {hw hw' : A} {tables : T}
    {state state' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {safe : Bool}
    (h1 : ShM ki M k k1)
    (h : _root_.rsk_kernel.arch.cm4.entry.apply_core ki ai ti k1 hw tables state = ok (safe, k', hw', state')) :
    ShM ki M k k' := h1.tail (wm_apply h)

variable (ki ai ti)

set_option maxHeartbeats 8000000 in
/-- The time base's entry: the time argument of its `timer_event` is the
reading it took. -/
theorem timer_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K} {hw hw' : A}
    {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.timer_core ki ai ti k hw tables state = ok (r, k', hw', st')) : ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.timer_core at h
  peel h
  all_goals first
    | exact m_wa (.timer _ _ _ _ (by assumption) (hM _ _ (by assumption))) (by assumption)

set_option maxHeartbeats 8000000 in
/-- A Release_Source's entry: the same of its `intake`. -/
theorem intake_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K} {hw hw' : A}
    {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState} {n : U16}
    {task partition : U8} {psp er : U32} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.intake_core ki ai ti k hw tables state n task partition psp er
      = ok (r, k', hw', st')) : ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.intake_core at h
  peel h
  all_goals first
    | exact m_wa (.intake _ _ _ _ _ _ (by assumption) (hM _ _ (by assumption))) (by assumption)
    | exact m_wwa (wp (.fault _ _ _ _ (by assumption)) rfl)
        (.intake _ _ _ _ _ _ (by assumption) (hM _ _ (by assumption))) (by assumption)

set_option maxHeartbeats 8000000 in
/-- A Signal raised. -/
theorem raise_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K} {hw hw' : A}
    {tables : T} {i : Usize} {b : Bool}
    (h : _root_.rsk_kernel.arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.raise_core at h
  peel h
  all_goals first
    | exact m_w (wp (.fault _ _ _ _ (by assumption)) rfl)
    | exact m_w (.intake _ _ _ _ _ _ (by assumption) (hM _ _ (by assumption)))

set_option maxHeartbeats 8000000 in
/-- An Endpoint send. -/
theorem endpoint_send_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K}
    {hw hw' : A} {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState}
    {a p l : U32} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.endpoint_send_core ki ai ti k hw tables state a p l = ok (r, k', hw', st')) :
    ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.endpoint_send_core at h
  peel h
  all_goals first
    | exact .refl
    | exact m_w (wp (.fault _ _ _ _ (by assumption)) rfl)
    | exact m_w (wp (.record _ _ _ _ (by assumption)) rfl)
    | exact m_w (.intake _ _ _ _ _ _ (by assumption) (hM _ _ (by assumption)))

set_option maxHeartbeats 8000000 in
/-- The services of an SVC other than lock, unlock and the clock. -/
theorem svc_service_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K}
    {hw hw' : A} {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.svc_service_core ki ai ti k hw tables state frame number
      = ok (r, k', hw', st', frame')) : ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | contradiction
    | exact (svc_send_ne_recv (by assumption) (by assumption)).elim
    | (rcases dma_write_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact .refl
        | exact m_wa (wp hwr rfl) (by assumption))
    | (rcases dma_request_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact .refl
        | exact m_wa (wp hwr rfl) (by assumption))
    | (rcases dma_disarm_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact .refl
        | exact m_wa (wp hwr rfl) (by assumption))
    | (rcases endpoint_recv_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact .refl
        | exact m_wa (wp hwr rfl) (by assumption))
    | exact (endpoint_send_core_m ki ai ti hM (by assumption)).then_apply (by assumption)
    | exact (raise_core_m ki ai ti hM (by assumption)).then_apply (by assumption)
    | exact ((violation_core_sh ki ti (by assumption)).toM rfl).then_apply (by assumption)
    | exact m_wa (wp (.ret _ _ _ (by assumption)) rfl) (by assumption)
    | exact m_wa (wp (.fault _ _ _ _ (by assumption)) rfl) (by assumption)

set_option maxHeartbeats 8000000 in
/-- **An SVC.** -/
theorem svc_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K} {hw hw' : A}
    {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.svc_core ki ai ti k hw tables state frame number = ok (r, k', hw', st', frame')) :
    ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | exact .refl
    | exact m_wa (wp (.lock _ _ _ _ (by assumption)) rfl) (by assumption)
    | exact m_wa (wp (.unlock _ _ _ _ (by assumption)) rfl) (by assumption)
    | exact svc_service_core_m ki ai ti hM (by assumption)

set_option maxHeartbeats 8000000 in
/-- **An interrupt entry.** -/
theorem irq_entry_core_m (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M) {k k' : K} {hw hw' : A}
    {tables : T} {state st' : _root_.rsk_kernel.arch.cm4.plan.ArchState}
    {ipsr psp control er : U32} {r : _}
    (h : _root_.rsk_kernel.arch.cm4.entry.irq_entry_core ki ai ti k hw tables state ipsr psp control er
      = ok (r, k', hw', st')) : ShM ki M k k' := by
  unfold _root_.rsk_kernel.arch.cm4.entry.irq_entry_core at h
  peel h
  all_goals first
    | exact .refl
    | exact (dispatch_vector_core_sh ki ai ti (by assumption)).toM rfl
    | exact timer_core_m ki ai ti hM (by assumption)
    | exact intake_core_m ki ai ti hM (by assumption)
    | exact (unbound_core_sh ki ai ti (by assumption)).toM rfl

end script

/-! ## The linked Kernel's clock -/

section linked
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
  {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)} {M : Nat}
  {b b' : arch.bound.Bound NT NR NP NL NS NE}

theorem acks_now (hb : IsBoundT ki) (h : Acks ki b b') : b'.kernel.now = b.kernel.now := by
  induction h with
  | done k => rfl
  | step k k1 k2 k' i j v v1 h1 h2 _ ih =>
    rw [hb.take_stop_dma] at h1
    rw [hb.take_reinit] at h2
    exact ih.trans ((btake_reinit_now h2).trans (btake_stop_dma_now h1))

/-- An item with no time argument leaves the Kernel's reading. -/
theorem wr_now (hb : IsBoundT ki) {l : Lbl} (h : Wr ki l b b')
    (hl : (l != .intake && l != .timer) = true) : b'.kernel.now = b.kernel.now := by
  cases h with
  | start k k' h => rw [hb.start] at h; exact bstart_now h
  | dispatch k k' t pc h => rw [hb.dispatch] at h; exact bdispatch_now h
  | ret k k' ec h => rw [hb.job_return] at h; exact bjob_return_now h
  | lock k k' r v h => rw [hb.svc_lock] at h; exact bsvc_lock_now h
  | unlock k k' r v h => rw [hb.svc_unlock] at h; exact bsvc_unlock_now h
  | intake k k' t sp now off h => simp at hl
  | timer k k' now rc h => simp at hl
  | fault k k' kind kn h => rw [hb.fault] at h; exact bfault_now h
  | fault_of k k' kind t h => rw [hb.fault_of] at h; exact bfault_of_now h
  | record k k' kind t h => rw [hb.record_event] at h; exact brecord_event_now h
  | apply k k' h =>
    obtain ⟨r, k1, hs, ha⟩ := h
    rw [hb.settle] at hs
    exact (acks_now hb ha).trans (bsettle_now hs)

theorem wrm_now (hb : IsBoundT ki) (h : WrM ki M b b') (hn : b.kernel.now.val ≤ M) :
    b'.kernel.now.val ≤ M := by
  cases h with
  | plain l k k' h hl => rw [wr_now hb h hl]; exact hn
  | intake k k' t sp now off h hm =>
    rw [hb.intake] at h
    have := bintake_now h
    omega
  | timer k k' now rc h hm =>
    rw [hb.timer_event] at h
    have := btimer_event_now h
    omega

theorem shm_now (hb : IsBoundT ki) (h : ShM ki M b b') (hn : b.kernel.now.val ≤ M) :
    b'.kernel.now.val ≤ M := by
  induction h with
  | refl => exact hn
  | tail _ h ih => exact wrm_now hb h ih

/-- **The Kernel's clock is never ahead of the readings it was handed.**
When no reading of the hardware's `now` exceeds `M` and the linked
Kernel's reading is at most `M`, it is at most `M` after any entry core.
The Kernel's reading changes only in `Kernel::observe`, to the larger of
itself and a value an entry core read from the hardware in that same entry
(`timer_core`, `intake_core`, a raised Signal, an Endpoint send), cut to
the operating duration by `Bound`'s `timer_event`; no other value reaches
it. -/
theorem coreret_now (hb : IsBoundT ki) (hM : ∀ hw t, ai.now hw = ok t → t.val ≤ M)
    (h : CoreRet ki ai ti b b') (hn : b.kernel.now.val ≤ M) : b'.kernel.now.val ≤ M := by
  rcases h with ⟨_, _, _, _, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, _, _, _, h⟩ |
    ⟨_, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, h⟩ | ⟨_, h⟩
  · exact shm_now hb (svc_core_m ki ai ti hM h) hn
  · exact shm_now hb (irq_entry_core_m ki ai ti hM h) hn
  · exact shm_now hb ((start_core_sh ki ai ti h).toM rfl) hn
  · exact shm_now hb ((fault_core_sh ki ai ti h).toM rfl) hn
  · exact shm_now hb ((epilogue_core_sh ki ai ti h).toM rfl) hn
  · -- The entry's observation (2026-12-03): the reading handed over is one
    -- the hardware's `now` returned, cut to the operating duration.
    obtain ⟨t, ht, ho⟩ := observe_core_k hb.observe h
    obtain ⟨_, _, _, n1, hle, _, hk⟩ := bobserve_k ho
    have h1 := observe_now hk
    have h2 := hM _ _ ht
    omega

/-- **The next reading against the largest reading so far, from `HK`.**
After an entry that left `HK` (`coreret_hk`) with the Kernel's reading at
most `M` (`coreret_now`), a reading taken at `at_`, no later than
`latency` ticks after the instant the housekeeping slot is armed for, is
within `2,000,000 + latency` ticks of `M`: the premise of
`Hw.extends_true_spaced` (`Hw/TimeBaseSpaced.lean`) for that reading,
with `M` the largest value the extension has returned. -/
theorem hk_reading_within {cfg : logic.Config NT NR NP}
    {k : logic.kernel.Kernel NT NR NP NL NS NE} (hk : HK cfg k) {at_ latency : Nat}
    (hkn : k.now.val ≤ M)
    (hlat : at_ ≤ (slotAt k.slots (hkIdx cfg)).at.val + latency) :
    at_ ≤ M + 2000000 + latency := by
  have := hk.2.2
  omega

end linked

end P18
