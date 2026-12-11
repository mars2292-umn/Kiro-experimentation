import Sched.Deferred
open Aeneas Aeneas.Std Result

/-! # What an interrupt entry taken from Handler mode records (2026-12-10)

`Sched/Deferred.lean` proves that such an entry keeps every vector on the
record of deferred dispatch vectors and records its own (`NMid`). Here
the other direction, for the stale stub's run at the machine
(`Sched/NvicStaleRun.lean`): **it records no vector but its own**
(`irq_entry_core_nested_rec`), unless the record was full (`Overflow`,
which ends in the safe state); and where its number is a dispatch
vector's, the number is recorded whatever the Kernel state it returns.
Handwritten, after the proofs of `Sched/Deferred.lean`; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {tables : T}

/-- What an interrupt entry taken from Handler mode does to the record:
it was full; or no vector is recorded after the entry that was not
before, but the entry's own, and a dispatch vector's number is. -/
def NRec (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (k : K) (s : arch.cm4.plan.ArchState)
    (k1 : K) (s3 : arch.cm4.plan.ArchState) (safe : Bool) (n : U16) : Prop :=
  Overflow ki ai ti tables k k1 safe ∨
  ((∀ v, Dfd s3 v → Dfd s v ∨ v = n.val) ∧
   ∀ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) → n.val ≠ 0 → Dfd s3 n.val)

theorem nrec_of_eq {k k1 : K} {s s3 : arch.cm4.plan.ArchState} {safe : Bool} {n : U16}
    (hs : s3.deferred = s.deferred)
    (hnb : ∀ t, ti.binding tables n ≠ ok (arch.cm4.entry.Binding.Dispatch t)) :
    NRec ki ai ti tables k s k1 s3 safe n :=
  Or.inr ⟨fun _ h => Or.inl (h.of_eq hs.symm), fun t ht => absurd ht (hnb t)⟩

theorem nrec_fin {k k1 : K} {s s3 s' : arch.cm4.plan.ArchState} {safe : Bool} {n : U16}
    (hm : NRec ki ai ti tables k s k1 s3 safe n) (hs : s'.deferred = s3.deferred) :
    NRec ki ai ti tables k s k1 s' safe n := by
  rcases hm with ho | ⟨h1, h2⟩
  · exact Or.inl ho
  · exact Or.inr ⟨fun v h => h1 v (h.of_eq hs.symm), fun t ht h0 => (h2 t ht h0).of_eq hs⟩

set_option maxHeartbeats 16000000 in
/-- **The dispatch of a vector taken from Handler mode** records the
vector and no other. -/
theorem dispatch_vector_core_nested_rec {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s'))
    (her : (er &&& 8#u32) = 0#u32) :
    Overflow ki ai ti tables k k' safe ∨
    ((∀ v, Dfd s' v → Dfd s v ∨ v = n.val) ∧ (n.val ≠ 0 → Dfd s' n.val)) := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | exact Or.inl ⟨_, _, _, _, _, by assumption, by assumption⟩
    | skip
  rename_i h1 hwa ha s1 slot hloop hlt a hupd hdis
  obtain ⟨rfl, hsl⟩ := dvc_loop1_spec hloop
  obtain ⟨hlen, rfl⟩ := update_ok hupd
  have hs8 : slot.val < 8 := by scalar_tac
  refine Or.inr ⟨?_, ?_⟩
  · rintro v ⟨hv0, j, hj, hjv⟩
    dsimp only at hjv
    rw [get_set _ _ _ _ hlen] at hjv
    by_cases e : j = slot.val
    · rw [if_pos e] at hjv
      exact Or.inr hjv.symm
    · rw [if_neg e] at hjv
      exact Or.inl ⟨hv0, j, hj, hjv⟩
  · intro hn0
    refine ⟨hn0, slot.val, hs8, ?_⟩
    dsimp only
    rw [get_set _ _ _ _ hlen, if_pos rfl]

theorem nrec_dispatch {k k1 : K} {hw2 hw3 : A}
    {s s3 : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw2 tables s n t psp control er
      = ok ((plan, safe), k1, hw3, s3))
    (her : (er &&& 8#u32) = 0#u32) : NRec ki ai ti tables k s k1 s3 safe n := by
  rcases dispatch_vector_core_nested_rec h her with ho | ⟨h1, h2⟩
  · exact Or.inl ho
  · exact Or.inr ⟨h1, fun _ _ h0 => h2 h0⟩

theorem nrec_other {k : K} {s : arch.cm4.plan.ArchState} {n : U16}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Kernel) :
    NRec ki ai ti tables k s k s false n :=
  nrec_of_eq rfl (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nrec_intake {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {r : U32}
    {safe : Bool}
    (hb : ti.binding tables n = ok (arch.cm4.entry.Binding.Intake task partition))
    (h : arch.cm4.entry.intake_core ki ai ti k hw2 tables s n task partition psp er
      = ok ((r, safe), k1, hw3, s')) :
    NRec ki ai ti tables k s k1 s' safe n :=
  nrec_of_eq (intake_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nrec_unbound {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Unbound)
    (h : arch.cm4.entry.unbound_core ki ai ti k hw2 tables s n = ok ((r, safe), k1, hw3, s')) :
    NRec ki ai ti tables k s k1 s' safe n :=
  nrec_of_eq (unbound_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

theorem nrec_timer {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Kernel)
    (h : arch.cm4.entry.timer_core ki ai ti k hw2 tables s = ok ((r, safe), k1, hw3, s')) :
    NRec ki ai ti tables k s k1 s' safe n :=
  nrec_of_eq (timer_core_df h) (fun t e => by rw [hb] at e; cases ok_inj e)

set_option maxHeartbeats 64000000 in
/-- **An interrupt entry taken from Handler mode records no vector but its
own**, and records a dispatch vector's number. -/
theorem irq_entry_core_nested_rec {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    NRec ki ai ti tables k s k' s' safe (vecOf ipsr) := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals try simp only [Bool.not_eq_true] at *
  all_goals try subst_vars
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | exact nrec_fin (nrec_dispatch (by assumption) her) (by df_close)
    | exact nrec_fin (nrec_intake (by assumption) (by assumption)) (by df_close)
    | exact nrec_fin (nrec_timer (by assumption) (by assumption)) (by df_close)
    | exact nrec_fin (nrec_unbound (by assumption) (by assumption)) (by df_close)
    | exact nrec_fin (nrec_other (by assumption)) (by df_close)

/-! ## The record outside a window

An entry taken from Thread mode that is no interrupt entry leaves the
record; an interrupt entry taken from Thread mode leaves it empty (its
loop clears every recorded vector, and nothing it calls records one). So
the record is empty wherever no stub waits, once it was. -/

theorem channel_push_df {s s' : arch.cm4.plan.ArchState} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_push s ch cap = ok (o, s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.channel_push at h
  peel h
  df_core h

df_reg channel_push_df

theorem channel_pop_df {s s' : arch.cm4.plan.ArchState} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_pop s ch cap = ok (o, s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.channel_pop at h
  peel h
  df_core h

df_reg channel_pop_df

theorem endpoint_reinit_one_loop0_df {i base c : Usize} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.endpoint_reinit_one_loop0 i s base c = ok s') :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit_one_loop0 at h
  refine loop_inv _ (fun x => x.1.deferred = s.deferred) (fun r => r.deferred = s.deferred)
    ?_ ?_ _ s' rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop0.body at hb
    peel hb
    df_core hb
  · rintro ⟨st, c⟩ y hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop0.body at hb
    peel hb
    df_core hb

df_reg endpoint_reinit_one_loop0_df

theorem endpoint_reinit_one_loop1_df {rbase r : Usize} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.endpoint_reinit_one_loop1 s rbase r = ok s') :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit_one_loop1 at h
  refine loop_inv _ (fun x => x.1.deferred = s.deferred) (fun r => r.deferred = s.deferred)
    ?_ ?_ _ s' rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop1.body at hb
    peel hb
    df_core hb
  · rintro ⟨st, c⟩ y hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop1.body at hb
    peel hb
    df_core hb

df_reg endpoint_reinit_one_loop1_df

theorem endpoint_reinit_one_df {e : Usize} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.endpoint_reinit_one s e = ok s') : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_reinit_one at h
  peel h
  df_core h

df_reg endpoint_reinit_one_df

set_option maxHeartbeats 8000000 in
theorem rejection_core_df {k k' : K} {cfg : arch.cm4.plan.EndpointCfg} {e role frm : Usize}
    {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.rejection_core ki k s cfg e role frm = ok (k', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.rejection_core at h
  peel h
  df_core h

df_reg rejection_core_df

set_option maxHeartbeats 8000000 in
theorem violation_core_df {k k' : K} {s s' : arch.cm4.plan.ArchState} {arg : U32}
    (h : arch.cm4.entry.violation_core ki ti k tables s arg = ok (k', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.violation_core at h
  peel h
  df_core h

df_reg violation_core_df

set_option maxHeartbeats 16000000 in
theorem endpoint_send_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len
      = ok (x, k', hw', s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  df_core h

df_reg endpoint_send_core_df

set_option maxHeartbeats 16000000 in
theorem endpoint_recv_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len
      = ok (x, k', hw', s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  df_core h

df_reg endpoint_recv_core_df

set_option maxHeartbeats 32000000 in
theorem svc_service_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number
      = ok (x, k', hw', s', frame')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  df_core h

df_reg svc_service_core_df

set_option maxHeartbeats 32000000 in
/-- A supervisor call leaves the record of deferred vectors. -/
theorem svc_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
      = ok (x, k', hw', s', frame')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  df_core h

set_option maxHeartbeats 32000000 in
/-- A fault entry leaves the record. -/
theorem fault_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8}
    {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  df_core h

set_option maxHeartbeats 32000000 in
/-- The unwind leaves the record. -/
theorem epilogue_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32}
    {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  df_core h

set_option maxHeartbeats 32000000 in
theorem dispatch_job_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16}
    {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s')) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  df_core h

df_reg dispatch_job_core_df

set_option maxHeartbeats 32000000 in
/-- The dispatch of a vector taken from Thread mode records nothing. -/
theorem dispatch_vector_core_thread_df {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s'))
    (her : (exc_return &&& 8#u32) ≠ 0#u32) : s'.deferred = s.deferred := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       apply ‹¬(exc_return &&& 8#u32 != 0#u32) = true›
       simp [her])
    | (df_close; done)

macro_rules
  | `(tactic| df_call) => `(tactic| refine Eq.trans
      (dispatch_vector_core_thread_df (by assumption) (by assumption)) ?_)

/-- **The loop of an interrupt entry taken from Thread mode leaves the
record empty.** -/
theorem irq_entry_core_loop_clear {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s 0#usize = ok (hw', s')) :
    ∀ j, j < 8 → (s'.deferred.val[j]!).val = 0 := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _
    (fun x => x.2.2.val ≤ 8 ∧ ∀ j, j < x.2.2.val → (x.2.1.deferred.val[j]!).val = 0)
    (fun r => ∀ j, j < 8 → (r.2.deferred.val[j]!).val = 0)
    ?_ ?_ (hw, s, 0#usize) (hw', s')
    ⟨by scalar_tac, fun j hj => absurd hj (by scalar_tac)⟩ h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ ⟨h8, h2⟩ hb
    dsimp only at h8 h2 hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    · rename_i hlt v hv hne hwa he a ha hp hc
      obtain ⟨hlen, rfl⟩ := update_ok ha
      have hc := usize_add_ok hc
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at hc
      have hcl : c.val < 8 := by scalar_tac
      refine ⟨by omega, fun j hj => ?_⟩
      rw [get_set _ _ _ _ hlen]
      by_cases e : j = c.val
      · rw [if_pos e]; rfl
      · rw [if_neg e]; exact h2 j (by omega)
    · rename_i hlt v hv hne hc
      obtain ⟨_, hv⟩ := index_ok hv
      have hc := usize_add_ok hc
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at hc
      have hcl : c.val < 8 := by scalar_tac
      have hv0 : v.val = 0 := by simpa using hne
      refine ⟨by omega, fun j hj => ?_⟩
      by_cases e : j = c.val
      · rw [e, ← hv]; exact hv0
      · exact h2 j (by omega)
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ ⟨h8, h2⟩ hb
    dsimp only at h8 h2 hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    rename_i hge
    intro j hj
    exact h2 j (by scalar_tac)

theorem clear_fin {s1 s' : arch.cm4.plan.ArchState}
    (hc : ∀ j, j < 8 → (s1.deferred.val[j]!).val = 0) (he : s'.deferred = s1.deferred) :
    ∀ v, ¬ Dfd s' v := by
  rintro v ⟨hv0, j, hj, hjv⟩
  rw [he] at hjv
  exact hv0 (hjv ▸ hc j hj)

set_option maxHeartbeats 64000000 in
/-- **An interrupt entry taken from Thread mode leaves no vector on the
record.** -/
theorem irq_entry_core_thread_clear {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : ∀ v, ¬ Dfd s' v := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       apply ‹¬(er &&& 8#u32 != 0#u32) = true›
       simp [her])
    | exact clear_fin (irq_entry_core_loop_clear (by assumption)) (by df_close)

end P18
