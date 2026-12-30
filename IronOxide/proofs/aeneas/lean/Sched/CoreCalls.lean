import Sched.FollowsJob
import Sched.HwTotal
import Sched.ApplyPend
open Aeneas Aeneas.Std Result ControlFlow

/-! # The calls five entries make, with their arguments (2026-12-15)

`Sched/Script.lean` gives the items of every path of an entry core and
leaves open which path ran. Here the path is named, for the entries of one
Job, from what the entry finds:

- `irq_timer_calls`: the time base's interrupt taken from Thread mode is
  `timer_event` at the time the hardware gives, then `apply_core`;
- `irq_dispatch_calls`: a dispatch vector taken from Thread mode with no
  Partition executing, no owed unwind, an eligible Task and room for its
  frame is `dispatch` of that Task, when the dispatch deepens the stack;
- `svc_lock_calls`, `svc_unlock_calls`, `svc_end_calls`: the supervisor
  calls of a lock, an unlock and a Job's end.

`archp_hwt`: every method of the hardware trait returns on the register
model with the model of the pending bits (`archP`), as `archm_hwt` says of
`archM`. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

section calls
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {tables : T}

/-- The loop of an entry taken from Thread mode writes only the record of
deferred vectors. -/
theorem irq_entry_core_loop_keeps {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s 0#usize = ok (hw', s')) :
    ∃ d, s' = { s with deferred := d } := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => ∃ d, x.2.1 = { s with deferred := d })
    (fun r => ∃ d, r.2 = { s with deferred := d }) ?_ ?_ (hw, s, 0#usize) (hw', s')
    ⟨s.deferred, rfl⟩ h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ ⟨d, hd⟩ hb
    dsimp only at hd hb ⊢
    subst hd
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    all_goals exact ⟨_, rfl⟩
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ ⟨d, hd⟩ hb
    dsimp only at hd hb ⊢
    subst hd
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    all_goals exact ⟨_, rfl⟩

set_option maxHeartbeats 8000000 in
theorem timer_core_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {r : U32}
    {safe : Bool} (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok ((r, safe), k', hw', s')) :
    ∃ hw0 now rc k1 hw1 hw2 s1 s2, ai.now hw0 = ok now ∧ ki.timer_event k now rc = ok k1 ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals exact ⟨_, _, _, _, _, _, _, _, by assumption, by assumption, by assumption⟩

set_option maxHeartbeats 16000000 in
/-- **The time base's interrupt, taken from Thread mode.** -/
theorem irq_timer_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel)
    (htv : ti.timer_vector tables = ok (vecOf ipsr))
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    ∃ hw0 now rc k1 hw1 hw2 s1 s2, ai.now hw0 = ok now ∧ ki.timer_event k now rc = ok k1 ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) := by
  have her' : (er &&& 8#u32 != 0#u32) = true := by simpa using her
  unfold vecOf at hb htv
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, lift, bind_ok, her', hb, htv] at h
  peel h
  all_goals exact timer_core_calls (by assumption)

set_option maxHeartbeats 16000000 in
theorem dispatch_job_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {n : U16} {t : U8} {psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {info : arch.bound.JobInfo} {fl bo tp f : U32}
    (hcp : s.current_partition = 255#u8)
    (hi : ki.job_info k t = ok info)
    (hp : (UScalar.cast .Usize info.partition : Usize) < arch.cm4.entry.MAX_FLOORS)
    (hfl : s.floor.index_usize (UScalar.cast .Usize info.partition) = ok fl)
    (hbo : ti.stack_bottom tables info.partition = ok bo)
    (hto : ti.stack_top tables info.partition = ok tp)
    (hpf : arch.cm4.plan.plan_frame fl bo tp = ok (some f)) (hf : f ≠ 0#u32)
    (hd : ∀ pc k1 d1 d2, ki.dispatch k t pc = ok k1 → ki.depth k = ok d1 → ki.depth k1 = ok d2 →
      d2 ≠ d1)
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) :
    ∃ pc, ki.dispatch k t pc = ok k' ∧ safe = false := by
  have hp' : ¬ (UScalar.cast .Usize info.partition : Usize) ≥ arch.cm4.entry.MAX_FLOORS := by
    scalar_tac
  have h255 : ((255#u8 : U8) != 255#u8) = false := by decide
  unfold arch.cm4.entry.dispatch_job_core arch.cm4.entry.charge_point at h
  obtain ⟨cy, hcy⟩ : ∃ cy, ai.cycles hw = ok cy := by
    cases hcy : ai.cycles hw <;> rw [hcy] at h <;> first | exact ⟨_, rfl⟩ | simp at h
  simp only [hcy, lift, bind_ok, Aeneas.Std.uncurry, hcp, h255, Bool.false_eq_true, ↓reduceIte,
    hi, hp', hfl, hbo, hto, hpf, hf] at h
  peel h
  all_goals first
    | exact ⟨_, by assumption, rfl⟩
    | exact absurd (by assumption) (hd _ _ _ _ (by assumption) (by assumption) (by assumption))

set_option maxHeartbeats 64000000 in
/-- **A dispatch vector, taken from Thread mode with no Partition
executing.** -/
theorem irq_dispatch_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {t : U8}
    {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {info : arch.bound.JobInfo} {fl bo tp f : U32}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hn : vecOf ipsr ≠ 0#u16) (he : ki.eligible k t = ok true)
    (hun : s.pending_unwind = 0#u32) (hcp : s.current_partition = 255#u8)
    (hi : ki.job_info k t = ok info)
    (hp : (UScalar.cast .Usize info.partition : Usize) < arch.cm4.entry.MAX_FLOORS)
    (hne : info.partition ≠ 255#u8)
    (hfl : s.floor.index_usize (UScalar.cast .Usize info.partition) = ok fl)
    (hbo : ti.stack_bottom tables info.partition = ok bo)
    (hto : ti.stack_top tables info.partition = ok tp)
    (hpf : arch.cm4.plan.plan_frame fl bo tp = ok (some f)) (hf : f ≠ 0#u32)
    (hd : ∀ pc k1 d1 d2, ki.dispatch k t pc = ok k1 → ki.depth k = ok d1 → ki.depth k1 = ok d2 →
      d2 ≠ d1)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    ∃ pc, ki.dispatch k t pc = ok k' ∧ safe = false := by
  have her' : (er &&& 8#u32 != 0#u32) = true := by simpa using her
  have h255 : ((255#u8 : U8) != 255#u8) = false := by decide
  have h0 : ((0#u32 : U32) != 0#u32) = false := by decide
  have hv : ∀ (hw1 hw2 : A) (s1 s2 : arch.cm4.plan.ArchState) (r : _),
      (∃ d, s1 = { s with deferred := d }) →
      arch.cm4.entry.dispatch_vector_core ki ai ti k hw1 tables s1 (vecOf ipsr) t psp control er
        = ok (r, k', hw2, s2) → ∃ pc, ki.dispatch k t pc = ok k' ∧ r.2 = false := by
    rintro hw1 hw2 s1 s2 ⟨pl, sf⟩ ⟨d, rfl⟩ h1
    have hfe : arch.cm4.entry.floor_exhausted ki ti k tables { s with deferred := d } t er
        = ok false := by
      unfold arch.cm4.entry.floor_exhausted
      have hne' : ¬ (255#u8 = info.partition) := fun e => hne e.symm
      simp only [hi, bind_ok, lift, hp, ↓reduceIte, hcp, hne', hfl, hbo, hto, hpf, hf,
        decide_false]
    simp only [hcp, hun] at hfe
    unfold arch.cm4.entry.dispatch_vector_core at h1
    simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, lift, bind_ok, her', hun, her, hn, he,
      hcp, h255, h0, Bool.false_eq_true, hfe] at h1
    exact dispatch_job_calls (s := { s with deferred := d, current_partition := 255#u8, pending_unwind := 0#u32 })
      rfl hi hp hfl hbo hto hpf hf hd h1
  unfold vecOf at hb hn hv
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, lift, bind_ok, her', hb] at h
  peel h
  all_goals exact hv _ _ _ _ _ (irq_entry_core_loop_keeps (by assumption)) (by assumption)

set_option maxHeartbeats 8000000 in
/-- **The supervisor call of a lock**: the lock service, then `apply_core`
(since 2026-12-29; the audit of 2026-12-22, H4), as for the unlock. -/
theorem svc_lock_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame arch.cm4.entry.SVC_LOCK
      = ok ((r, safe), k', hw', s', frame')) :
    ∃ w v k1 hw1 hw2 s1 s2, frame.index_usize 0#usize = ok w ∧
      ki.svc_lock k (UScalar.cast .U8 w) = ok (v, k1) ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) := by
  unfold arch.cm4.entry.svc_core at h
  simp only [arch.cm4.entry.SVC_LOCK, arch.cm4.entry.SVC_STALE] at h
  peel h
  all_goals first
    | (exfalso; simp_all; done)
    | exact ⟨_, _, _, _, _, _, _, by assumption, by assumption, by assumption⟩

set_option maxHeartbeats 8000000 in
/-- **The supervisor call of an unlock.** -/
theorem svc_unlock_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame arch.cm4.entry.SVC_UNLOCK
      = ok ((r, safe), k', hw', s', frame')) :
    ∃ w v k1 hw1 hw2 s1 s2, frame.index_usize 0#usize = ok w ∧
      ki.svc_unlock k (UScalar.cast .U8 w) = ok (v, k1) ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) := by
  unfold arch.cm4.entry.svc_core at h
  simp only [arch.cm4.entry.SVC_LOCK, arch.cm4.entry.SVC_STALE, arch.cm4.entry.SVC_UNLOCK] at h
  peel h
  all_goals first
    | (exfalso; simp_all; done)
    | exact ⟨_, _, _, _, _, _, _, by assumption, by assumption, by assumption⟩

set_option maxHeartbeats 16000000 in
/-- **The supervisor call of a Job's end.** -/
theorem svc_end_calls {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame arch.cm4.entry.SVC_JOB_END
      = ok ((r, safe), k', hw', s', frame')) :
    ∃ ec k1 hw1 hw2 s1 s2, ki.job_return k ec = ok k1 ∧
      arch.cm4.entry.apply_core ki ai ti k1 hw1 tables s1 = ok (safe, k', hw2, s2) := by
  have n1 : ¬ (3#u8 = 255#u8) := by decide
  have n2 : ¬ (3#u8 = 1#u8) := by decide
  have n3 : ¬ (3#u8 = 2#u8) := by decide
  have n4 : ¬ (3#u8 = 4#u8) := by decide
  have n5 : ¬ (3#u8 = 6#u8) := by decide
  have n6 : ¬ (3#u8 = 7#u8) := by decide
  have n7 : ¬ (3#u8 = 8#u8) := by decide
  have n8 : ¬ (3#u8 = 9#u8) := by decide
  have n9 : ¬ (3#u8 = 10#u8) := by decide
  have n10 : ¬ (3#u8 = 11#u8) := by decide
  unfold arch.cm4.entry.svc_core arch.cm4.entry.svc_service_core at h
  simp only [arch.cm4.entry.SVC_LOCK, arch.cm4.entry.SVC_STALE, arch.cm4.entry.SVC_UNLOCK,
    arch.cm4.entry.SVC_NOW, arch.cm4.entry.SVC_JOB_END, arch.cm4.entry.SVC_DMA,
    arch.cm4.entry.SVC_RAISE, arch.cm4.entry.SVC_SEND, arch.cm4.entry.SVC_RECV,
    arch.cm4.entry.SVC_VIOLATION, arch.cm4.entry.SVC_DMA_DISARM, n1, n2, n3, n4, n5, n6, n7, n8,
    n9, n10, ↓reduceIte] at h
  peel h
  all_goals exact ⟨_, _, _, _, _, _, by assumption, by assumption⟩

end calls

/-! ## The hardware returns -/

section hw
variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV} {rs : Rest L}

theorem mapplyP_total [LSpec li lv] [LeavesT li] (m : MP lv) (act : arch.cm4.entry.Action) :
    mapplyP li lv m act ⦃ _ => True ⦄ := by
  unfold mapplyP
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (apply_on_total (ri := Hw.model) (li := li) m.1.reg m.1.leaf act)
    exact absurd ⟨p, hp⟩ hn

theorem mkeepP_total {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l r' l'}, f r l = ok (r', l') → ∀ x, Hw.linePend r' x = Hw.linePend r x}
    (ht : ∀ r l, f r l ⦃ _ => True ⦄) (m : MP lv) : mkeepP lv f hf hp m ⦃ _ => True ⦄ := by
  unfold mkeepP
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (ht m.1.reg m.1.leaf)
    exact absurd ⟨p, hp⟩ hn

theorem mkeepwP_total {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l x r' l'}, f r l = ok (x, r', l') → ∀ y, Hw.linePend r' y = Hw.linePend r y}
    (ht : ∀ r l, f r l ⦃ _ => True ⦄) (m : MP lv) : mkeepwP lv f hf hp m ⦃ _ => True ⦄ := by
  unfold mkeepwP
  split
  · exact (WP.spec_ok _).mpr trivial
  · rename_i hn
    obtain ⟨p, hp, _⟩ := spec_returns (ht m.1.reg m.1.leaf)
    exact absurd ⟨p, hp⟩ hn

/-- **Every method of the hardware trait returns on the register model
with the model of the pending bits.** -/
instance archp_hwt [LSpec li lv] [RSpec rs lv] [RSpecP rs] [LeavesT li] [RestT rs] :
    HwT (archP li rs lv) where
  apply := fun hw act => mapplyP_total hw act
  svc_clear_pending := fun hw =>
    mkeepP_total (hf := RSpec.svc_clear_pending) (hp := RSpecP.svc_clear_pending)
      RestT.svc_clear_pending hw
  stacking_fault_discard := fun hw =>
    mkeepP_total (hf := RSpec.stacking_fault_discard) (hp := RSpecP.stacking_fault_discard)
      RestT.stacking_fault_discard hw
  copy_in := fun hw a b c =>
    mkeepwP_total (hf := RSpec.copy_in) (hp := RSpecP.copy_in) (fun r l => RestT.copy_in r l a b c) hw
  copy_out := fun hw a b c =>
    mkeepwP_total (hf := RSpec.copy_out) (hp := RSpecP.copy_out)
      (fun r l => RestT.copy_out r l a b c) hw
  now := fun hw => RestT.now hw.1.reg hw.1.leaf
  cycles := fun hw => RestT.cycles hw.1.reg hw.1.leaf
  boot_checks := fun hw e => RestT.boot_checks hw.1.reg hw.1.leaf e
  boot_info := fun hw => RestT.boot_info hw.1.reg hw.1.leaf

end hw

end P18
