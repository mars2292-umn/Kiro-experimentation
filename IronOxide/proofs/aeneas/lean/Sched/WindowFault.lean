import Sched.WorldRoom
import Sched.NvicLate
import Sched.Deferred
open Aeneas Aeneas.Std Result

/-! # A fault in a stub's entry window ends in the safe state (2026-12-16)

`WinRun` (`Sched/WindowStub.lean`) has no step for a fault taken in a
window. `window_fault_safe`: of the linked Kernel none is missing. The
fault stubs pass such a fault to `fault_core` as the Kernel's (the
interrupted context is a handler: `fault_stub`, `nested_fault_world`), and
the core then answers the safe state, after which no stub goes on.
`stub_reach_window_bound`: `stub_reach_window` for the linked Kernel, with
what the reachable state after the window has.

`nested_dispatch_deferred`: a dispatch vector taken in a window, with a
free place in the record of deferred vectors, leaves the Kernel as it was
and is recorded, so the window goes on (`Tab/Qemu/WitnessWindow.lean` has a
closed instance). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic Stub

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- `apply_core` answers the safe state's flag of the Kernel it returns. -/
theorem apply_core_safe {K : Type} {ki : arch.bound.KernelOps K} {k k' : K} {hw hw' : A}
    {tables : T} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    ki.safe_state k' = ok safe := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  all_goals assumption

/-- A fault attributed to the Kernel, then `apply_core`: the safe state. -/
theorem fault_apply_safe (hb : IsBoundT ki) {b b1 b2 : arch.bound.Bound NT NR NP NL NS NE}
    {hwa hwb : A} {tables : T} {sa sb : arch.cm4.plan.ArchState} {sf : Bool} {kind : U8}
    (hf : ki.fault b kind true = ok b1)
    (happ : arch.cm4.entry.apply_core ki ai ti b1 hwa tables sa = ok (sf, b2, hwb, sb)) :
    sf = true := by
  have hsafe := apply_core_safe happ
  obtain ⟨_, r, kk, hsetk, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, kk, hsetk, hacks⟩
  rw [hb.fault] at hf
  rw [hb.safe_state] at hsafe
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.safe_state at hsafe
  rw [← ok_inj hsafe, hfl.2]
  exact fault_kernel_safe (bound_fault hf).1

set_option maxHeartbeats 4000000 in
/-- **A fault attributed to the Kernel, as one taken in a window is, ends
in the safe state.** -/
theorem window_fault_safe (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {hop : U32} {safe : Bool}
    {kind : U8}
    (h : arch.cm4.entry.fault_core ki ai ti b hw tables s kind true
      = ok ((hop, safe), b', hw', s')) : safe = true := by
  unfold arch.cm4.entry.fault_core at h
  try simp only [↓reduceIte] at h
  peel h
  all_goals exact fault_apply_safe hb (by assumption) (by assumption)

/-- The search finds a place where the record's first is free. -/
theorem dvc_loop1_free {s s1 : arch.cm4.plan.ArchState} {n : U16} {slot : Usize}
    (h0 : s.deferred.val[0]! = 0#u16)
    (h : arch.cm4.entry.dispatch_vector_core_loop1 s n 8#usize 0#usize = ok (s1, slot)) :
    slot.val < 8 := by
  unfold arch.cm4.entry.dispatch_vector_core_loop1 at h
  refine loop_inv _
    (fun x => x.1 = s ∧ (x.2.1.val < 8 ∨ (x.2.2.val = 0 ∧ x.2.1 = 8#usize)))
    (fun r => r.2.val < 8) ?_ ?_ (s, 8#usize, 0#usize) (s1, slot) ⟨rfl, Or.inr ⟨rfl, rfl⟩⟩ h
  · rintro ⟨st, sl, i⟩ ⟨st', sl', i'⟩ hinv hb
    dsimp only at hinv hb ⊢
    obtain ⟨rfl, hinv⟩ := hinv
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    all_goals first
      | (refine ⟨rfl, Or.inl ?_⟩; scalar_tac)
      | (rcases hinv with h1 | ⟨h1, h2⟩
         · exact ⟨rfl, Or.inl h1⟩
         · exfalso
           obtain ⟨_, hv⟩ := index_ok ‹st.deferred.index_usize _ = ok _›
           rw [h1, h0] at hv
           simp_all)
  · rintro ⟨st, sl, i⟩ ⟨st', sl'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    rcases hinv.2 with h1 | ⟨h1, _⟩
    · exact h1
    · exfalso; scalar_tac

theorem dispatch_vector_deferred {K : Type} {ki : arch.bound.KernelOps K} {k k' : K} {hw hw' : A}
    {tables : T} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) (her : (er &&& 8#u32) = 0#u32)
    (h0 : s.deferred.val[0]! = 0#u16) : k' = k ∧ safe = false := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact ⟨rfl, rfl⟩
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | (exfalso
       have := dvc_loop1_free h0 (by assumption)
       scalar_tac)

set_option maxHeartbeats 16000000 in
/-- **A dispatch vector taken in a window leaves the Kernel as it was**,
with a free place in the record, and does not end in the safe state. -/
theorem nested_dispatch_deferred {K : Type} {ki : arch.bound.KernelOps K} {k k' : K} {hw hw' : A}
    {tables : T} {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool} {t : U8}
    (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (her : (er &&& 8#u32) = 0#u32) (h0 : s.deferred.val[0]! = 0#u16)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) : k' = k ∧ safe = false := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf at hbt
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals try subst_vars
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | exact dispatch_vector_deferred (by assumption) her h0
    | exact ⟨(dispatch_vector_deferred (by assumption) her h0).1, rfl⟩
    | (have := (dispatch_vector_deferred (by assumption) her h0).2
       simp_all)
    | (exfalso
       have hb := ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Intake _ _)›
       rw [hbt] at hb
       cases ok_inj hb)
    | (exfalso
       have hb := ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Kernel›
       rw [hbt] at hb
       cases ok_inj hb)
    | (exfalso
       have hb := ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Unbound›
       rw [hbt] at hb
       cases ok_inj hb)

/-- **A stub of the linked Kernel after its window.** -/
theorem stub_reach_window_bound (hb : IsBound ki) {cfg0 : logic.Config NT NR NP} {tables : T}
    {kb ke : Nat} {R G top : Int} {Ls : List Nat}
    (hroom : MspRoom ti tables R G top kb ke Ls.length)
    (hL : ∀ t, prio cfg0 t ≠ 0 → prio cfg0 t ∈ Ls)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {st st' : arch.cm4.plan.ArchState}
    {gs : List Int} {tp : Bool} {s s' : M} {g : Int}
    (hr : StubReach ki ai ti kvB (fun b => okB b ∧ (kvB b).prio = prio cfg0) tables G top k st 0
      s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
    (hw : WinRun ki ai ti kvB (fun b => okB b ∧ (kvB b).prio = prio cfg0) tables k st s k' st' s') :
    Resumes s s' ∧ hwEntryT G s'.lr g tp ∧ okB k' ∧ AI kvB k' st' 0 ∧
      ∃ ws, WorldT R G top st'.levels s'.mem (s'.sp + g) ws tp := by
  have : KSpecD ki kvB okB := bound_kspec hb
  have := KSpecD.fix (ki := ki) (kv := kvB) (okK := okB) (prio cfg0)
  obtain ⟨h1, h2, h3⟩ := stub_reach_window hr he hw
  obtain ⟨hok, hai, ws, w, _⟩ := stub_reach_inv hroom
    (fun k hk t ht => by rw [hk.2] at ht ⊢; exact hL t ht) h1
  exact ⟨h3, h2, hok.1, hai, ws, w⟩

end P18
