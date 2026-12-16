import Sched.NvicStaleRun
open Aeneas Aeneas.Std Result

/-!
# What makes an unwind owed, and what consumes it (2026-12-15)

A Kernel entry taken while a dispatch stub is at its entry instruction
cannot unwind a Job its response ended; it leaves the unwind owed
(`ArchState::pending_unwind`), and the stub's core performs it, pends its
own vector again and returns. R29.3 charges the entry that follows with
the Health_Monitor response. This file reads from the extracted entry
cores, for any implementor of the interface that meets `KSpec`, the two
facts the count of those entries rests on:

- `irq_nested_owes`: an interrupt entry taken from Handler mode leaves an
  owed unwind as it is, and where none was owed and one is after it, the
  entry ended a Job (the stack is lower).
- `irq_thread_owed`: the entry of a dispatch vector from Thread mode with
  an unwind owed plans it, leaves none owed and the Kernel as it was.
- `irq_thread_none`, `epilogue_core_none`: no other entry makes one owed
  (a supervisor call and a fault entry leave the field: `svc_core_frame`,
  `fault_core_frame`).
- `irq_depth`: an interrupt entry leaves at most one Job more in
  progress, none more from Handler mode.

`Sched/OwedRun.lean` counts over executions. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

section cores
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {kv : K → Arch.KV} {okK : K → Prop}

theorem ne_of_bne32 {a : U32} (h : (a != 0#u32) = true) : a ≠ 0#u32 := by
  intro e
  simp [e] at h

/-- An unwind plan names a level only where Jobs ended. -/
theorem end_plan_ended [KSpec ki kv okK] {k k0 : K} {s : arch.cm4.plan.ArchState}
    {db : Usize} {hop : U32} {g1 : verus_builtin.Ghost K}
    {g2 : verus_builtin.Ghost arch.cm4.plan.ArchState}
    (hd : ki.depth k0 = ok db)
    (h : arch.cm4.entry.end_plan_core ki k s db g1 g2 = ok hop) (hne : hop ≠ 0#u32) :
    (kv k).depth < (kv k0).depth := by
  unfold arch.cm4.entry.end_plan_core at h
  simp only [bind_eq_ok] at h
  obtain ⟨i, hi, h⟩ := h
  have hiv := KSpec.depth (kv := kv) (okK := okK) hi
  have hdb := KSpec.depth (kv := kv) (okK := okK) hd
  split at h
  · rename_i hlt
    rw [← hiv, ← hdb]; scalar_tac
  · exact absurd (ok_inj h).symm hne

set_option maxHeartbeats 4000000 in
theorem timer_core_ended [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok ((hop, safe), k', hw', s'))
    (hne : hop ≠ 0#u32) : (kv k').depth < (kv k).depth := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals exact end_plan_ended (ki := ki) (okK := okK) (by assumption) (by assumption) hne

set_option maxHeartbeats 4000000 in
theorem intake_core_ended [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool} {n : U16} {task partition : U8}
    {psp exc_return : U32}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return
      = ok ((hop, safe), k', hw', s')) (hne : hop ≠ 0#u32) :
    (kv k').depth < (kv k).depth := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  all_goals exact end_plan_ended (ki := ki) (okK := okK) (by assumption) (by assumption) hne

set_option maxHeartbeats 4000000 in
theorem unbound_core_ended [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool} {n : U16}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok ((hop, safe), k', hw', s'))
    (hne : hop ≠ 0#u32) : (kv k').depth < (kv k).depth := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  all_goals exact end_plan_ended (ki := ki) (okK := okK) (by assumption) (by assumption) hne

set_option maxHeartbeats 8000000 in
/-- Taken from Handler mode, a dispatch vector's core plans no unwind and
leaves the owed one. -/
theorem dispatch_vector_core_handler {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) :
    plan.hop = 0#u32 ∧ s'.pending_unwind = s.pending_unwind := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, lift, her] at h
  peel h
  all_goals first
    | exact (zero_bne (by assumption)).elim
    | exact absurd trivial (show ¬ True by assumption)
    | exact ⟨rfl, rfl⟩
    | exact ⟨rfl, (show Frame _ s by frame_close).2.2⟩

theorem nest_disp {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {n : U16} {t : U8} {psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) (hb : (plan.hop != 0#u32) = true) : False :=
  ne_of_bne32 hb (dispatch_vector_core_handler her h).1

theorem nest_timer [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok ((hop, safe), k', hw', s'))
    (hb : (hop != 0#u32) = true) (h0 : s'.pending_unwind = 0#u32) :
    s.pending_unwind = 0#u32 ∧ (kv k').depth < (kv k).depth :=
  ⟨(timer_core_frame h).2.2.symm.trans h0,
    timer_core_ended (ki := ki) (okK := okK) h (ne_of_bne32 hb)⟩

theorem nest_intake [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool} {n : U16} {task partition : U8}
    {psp er : U32}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp er
      = ok ((hop, safe), k', hw', s'))
    (hb : (hop != 0#u32) = true) (h0 : s'.pending_unwind = 0#u32) :
    s.pending_unwind = 0#u32 ∧ (kv k').depth < (kv k).depth :=
  ⟨(intake_core_frame h).2.2.symm.trans h0,
    intake_core_ended (ki := ki) (okK := okK) h (ne_of_bne32 hb)⟩

theorem nest_unbound [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool} {n : U16}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok ((hop, safe), k', hw', s'))
    (hb : (hop != 0#u32) = true) (h0 : s'.pending_unwind = 0#u32) :
    s.pending_unwind = 0#u32 ∧ (kv k').depth < (kv k).depth :=
  ⟨(unbound_core_frame h).2.2.symm.trans h0,
    unbound_core_ended (ki := ki) (okK := okK) h (ne_of_bne32 hb)⟩

set_option maxHeartbeats 16000000 in
/-- **An unwind comes to be owed only by an entry that ended a Job.** An
interrupt entry taken from Handler mode leaves an owed unwind as it is;
where none was owed and one is after it, the entry ended a Job. -/
theorem irq_nested_owes [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    s'.pending_unwind = s.pending_unwind ∨
      (s.pending_unwind = 0#u32 ∧ (kv k').depth < (kv k).depth) := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, lift, her] at h
  peel h
  all_goals first
    | exact (zero_bne (by assumption)).elim
    | exact absurd trivial (show ¬ True by assumption)
    | exact Or.inl rfl
    | exact Or.inl (dispatch_vector_core_handler her (by assumption)).2
    | exact (nest_disp her (by assumption) (by assumption)).elim
    | exact Or.inl (timer_core_frame (by assumption)).2.2
    | exact Or.inl (intake_core_frame (by assumption)).2.2
    | exact Or.inl (unbound_core_frame (by assumption)).2.2
    | exact Or.inr (nest_timer (ki := ki) (okK := okK) (by assumption) (by assumption)
        (by assumption))
    | exact Or.inr (nest_intake (ki := ki) (okK := okK) (by assumption) (by assumption)
        (by assumption))
    | exact Or.inr (nest_unbound (ki := ki) (okK := okK) (by assumption) (by assumption)
        (by assumption))

set_option maxHeartbeats 16000000 in
/-- The start of a Job leaves the owed unwind as it is. -/
theorem dispatch_job_core_pu {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er
      = ok (x, k', hw', s')) : s'.pending_unwind = s.pending_unwind := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals first
    | rfl
    | (frame_proj; done)

set_option maxHeartbeats 16000000 in
/-- **The stub's own entry consumes the owed unwind.** A dispatch vector's
core taken from Thread mode with an unwind owed plans that unwind, leaves
none owed and the Kernel as it was. -/
theorem dispatch_vector_core_owed {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind ≠ 0#u32)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) :
    k' = k ∧ s'.pending_unwind = 0#u32 ∧ plan.hop = s.pending_unwind ∧ plan.psp = 0#u32 ∧
      safe = false ∧ ai.apply hw (.Pend n) = ok hw' := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact absurd (not_bne32 (show ¬ ((er &&& 8#u32) != 0#u32) = true by assumption)) her
    | exact absurd (not_bne32 (show ¬ (s.pending_unwind != 0#u32) = true by assumption)) hpu
    | exact ⟨rfl, rfl, rfl, rfl, rfl, by assumption⟩

set_option maxHeartbeats 16000000 in
/-- With none owed, a dispatch vector's core leaves none owed. -/
theorem dispatch_vector_core_none {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (hpu : s.pending_unwind = 0#u32)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok (x, k', hw', s')) : s'.pending_unwind = 0#u32 := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | rfl
    | exact hpu
    | exact (dispatch_job_core_pu (by assumption)).trans hpu
    | (refine Eq.trans ?_ hpu; frame_proj; done)

set_option maxHeartbeats 16000000 in
/-- An interrupt entry taken from Thread mode that finds no unwind owed
leaves none owed. -/
theorem irq_thread_none {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : s'.pending_unwind = 0#u32 := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact absurd (not_bne32 (show ¬ ((er &&& 8#u32) != 0#u32) = true by assumption)) her
    | exact absurd (show (er &&& 8#u32) = 0#u32 by assumption) her
    | exact dispatch_vector_core_none ((irq_loop_frame (by assumption)).2.2.trans hpu)
        (by assumption)
    | (refine Eq.trans ?_ hpu; exact (irq_loop_frame (by assumption)).2.2)
    | exact ((timer_core_frame (by assumption)).2.2.trans (irq_loop_frame (by assumption)).2.2).trans hpu
    | exact ((intake_core_frame (by assumption)).2.2.trans (irq_loop_frame (by assumption)).2.2).trans hpu
    | exact ((unbound_core_frame (by assumption)).2.2.trans (irq_loop_frame (by assumption)).2.2).trans hpu

theorem thr_owed {k k' : K} {hw hw' : A} {tables : T}
    {s s1 s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind ≠ 0#u32) (hf : Frame s1 s)
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s1 n t psp control er
      = ok (x, k', hw', s')) :
    k' = k ∧ s'.pending_unwind = 0#u32 ∧ x.1.psp = 0#u32 ∧ x.1.hop = s.pending_unwind ∧
      x.2 = false := by
  obtain ⟨plan, safe⟩ := x
  obtain ⟨h1, h2, h3, h4, h5, _⟩ :=
    dispatch_vector_core_owed her (by rw [hf.2.2]; exact hpu) h
  exact ⟨h1, h2, h4, h3.trans hf.2.2, h5⟩

theorem bd_ne {b : Result arch.cm4.entry.Binding} {t : U8} {c : arch.cm4.entry.Binding}
    (h : b = ok (arch.cm4.entry.Binding.Dispatch t)) (h' : b = ok c)
    (hne : arch.cm4.entry.Binding.Dispatch t ≠ c) : False :=
  hne (ok_inj (h.symm.trans h'))

set_option maxHeartbeats 16000000 in
/-- **The entry of a dispatch vector, taken from Thread mode with an
unwind owed**, plans that unwind, leaves none owed and the Kernel as it
was: it dispatches nothing. -/
theorem irq_thread_owed {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32} {t : U8}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32) (hpu : s.pending_unwind ≠ 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) :
    k' = k ∧ s'.pending_unwind = 0#u32 ∧ x.1.psp = 0#u32 ∧ x.1.hop = s.pending_unwind ∧
      x.2 = false := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf at hb
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact absurd (not_bne32 (show ¬ ((er &&& 8#u32) != 0#u32) = true by assumption)) her
    | exact absurd (show (er &&& 8#u32) = 0#u32 by assumption) her
    | exact thr_owed her hpu (irq_loop_frame (by assumption)) (by assumption)
    | exact (bd_ne hb (by assumption) (fun e => by cases e)).elim

set_option maxHeartbeats 64000000 in
/-- The epilogue leaves no unwind owed that was not. -/
theorem epilogue_core_none {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (hpu : s.pending_unwind = 0#u32)
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    s'.pending_unwind = 0#u32 := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  all_goals first
    | rfl
    | exact hpu
    | (frame_proj; done)
    | (refine Eq.trans ?_ hpu; frame_proj; done)

/-! ## Depth -/

theorem wr_kr [KSpec ki kv okK] {l : Lbl} {k k' : K} (hl : l ≠ .dispatch)
    (h : Wr ki l k k') : KR kv okK k' k := by
  cases h with
  | start _ _ h => exact KSpec.start h
  | dispatch _ _ t pc h => exact absurd rfl hl
  | ret _ _ ec h => exact KSpec.job_return h
  | lock _ _ r v h => exact KSpec.svc_lock h
  | unlock _ _ r v h => exact KSpec.svc_unlock h
  | intake _ _ t sp now off h => exact KSpec.intake h
  | timer _ _ now rc h => exact KSpec.timer_event h
  | fault _ _ kind kn h => exact KSpec.fault h
  | fault_of _ _ kind t h => exact KSpec.fault_of h
  | record _ _ kind t h => exact KSpec.record_event h
  | apply _ _ h =>
    obtain ⟨r, k1, hs, ha⟩ := h
    refine KR.trans (KSpec.settle hs) ?_
    clear hs
    induction ha with
    | done k => exact KR.refl _ _ _
    | step k k1 k2 k' i j b b1 h1 h2 _ ih =>
      exact ((KSpec.take_stop_dma h1).trans (KSpec.take_reinit h2)).trans ih

theorem sh_kr [KSpec ki kv okK] {ls : List Lbl} {k k' : K} (hl : Lbl.dispatch ∉ ls)
    (h : Sh ki ls k k') : KR kv okK k' k := by
  induction h with
  | nil k => exact KR.refl _ _ _
  | cons l ls k k1 k' h1 _ ih =>
    simp only [List.mem_cons, not_or] at hl
    exact (wr_kr (fun e => hl.1 e.symm) h1).trans (ih hl.2)

theorem en_kr [KSpec ki kv okK] {L : List (List Lbl)} {k k' : K}
    (hl : ∀ ls ∈ L, Lbl.dispatch ∉ ls) (h : En ki L k k') : KR kv okK k' k := by
  obtain ⟨ls, hm, hs⟩ := h
  exact sh_kr (hl ls hm) hs

/-- An interrupt entry leaves at most one Job more in progress; none more
where it was taken from Handler mode. -/
theorem irq_depth [KSpec ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool} (hok : okK k)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) :
    okK k' ∧ (kv k').depth ≤ (kv k).depth + 1 ∧
      ((er &&& 8#u32) = 0#u32 → (kv k').depth ≤ (kv k).depth) := by
  rcases irq_entry_core_task ki ai ti h with he | ⟨t, _, hthr, pc, k1, hd, he⟩
  · obtain ⟨h1, h2⟩ := en_kr (kv := kv) (okK := okK) (by decide) he hok
    have := h2.1
    exact ⟨h1, by omega, fun _ => h2.1⟩
  · obtain ⟨h1, _, _, _, h2⟩ := KSpec.dispatch (kv := kv) hok hd
    obtain ⟨h3, h4⟩ := en_kr (kv := kv) (okK := okK) (by decide) he h1
    have := h4.1
    exact ⟨h3, by omega, fun e => absurd e hthr⟩

end cores
end P18
