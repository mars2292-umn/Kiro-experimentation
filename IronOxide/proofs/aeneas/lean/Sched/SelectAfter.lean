import Sched.NvicRun
import Sched.ArchHwA1Irq
open Aeneas Aeneas.Std Result

/-! # `Sched::select` after a lock and after a dispatch; the BASEPRI of the linked Kernel (2026-11-29)

Three statements of the extracted Kernel that `Sched/NvicPending.lean`
needs where an entry changes the Kernel's state and does not end in
`apply_core` (which pends the selection's vector):

- `lock_keeps_none`: **after `Kernel::svc_lock`, `Sched::select` returns
  no Task if it returned none before.** A lock changes neither the pending
  Releases nor the Jobs in progress nor the stack and does not lower the
  System_Ceiling (`lock_views`), and a lock that is refused changes nothing
  (`lock_refused`, `Sched/Total.lean`).
- `dispatch_then_none`: **after `Kernel::dispatch` of the Task `select`
  returns, `select` returns no Task.** The Task is on top of the stack and
  its Release no longer pending (`start_views`); every other pending
  Release was pending before and has a Priority at most that Task's.
- `bpB`, `bound_kbp`, `bpB_eq`, `basepri_now_returns`, `bpB_dispatchExec`:
  the BASEPRI the linked Kernel's state calls for (`Bound::basepri_now`)
  meets the class `KBp` of `Sched/ArchHw.lean` (`bpB` is chosen
  classically: `Result` is not an inductive type to match on; `bpB_ok`
  is its defining equation), and in a state with the
  run's structure and the configuration's levels within 1 to 7 it is
  `Nv.basepriFor` of the executing Job's level and the System_Ceiling: the
  execution priority of thread mode under it is `Nv.dispatchExec`.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- **After a lock `Sched::select` returns no Task if it returned none
before.** -/
theorem lock_keeps_none (hNT : NT.val ≤ 256) {cfg : logic.Config NT NR NP} {P : Params}
    {st st' : St NT NR NL} {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8} {v : Bool}
    (w : Wf cfg P st) (w' : Wf cfg P st') (hs : st.s = k.sched) (hs' : st'.s = k'.sched)
    (h : logic.kernel.Kernel.svc_lock k cfg r = ok (v, k'))
    (h0 : logic.sched.Sched.select k.sched cfg = ok none) :
    logic.sched.Sched.select k'.sched cfg = ok none := by
  have hl := svc_lock_eff h
  obtain ⟨o, ho⟩ := select_returns st'.s cfg w'.depth_le w'.stk_lt hNT
  rw [hs'] at ho
  cases o with
  | none => exact ho
  | some u =>
    exfalso
    obtain ⟨hun, hur, huj, huc, hut⟩ := elig_views.mp (select_srp hNT ho).1
    have hne := none_elig hNT w (hs ▸ h0) u.val
    rw [hs] at hne
    apply hne
    cases v with
    | false =>
      have e := lock_refused hl
      rw [e] at hur huj huc hut
      exact elig_views.mpr ⟨hun, hur, huj, huc, hut⟩
    | true =>
      obtain ⟨⟨hr, hj, hst, hd⟩, _, _, _, _, _, hc⟩ := lock_views hl
      rw [hr] at hur
      rw [hj] at huj
      rw [hd, hst] at hut
      exact elig_views.mpr ⟨hun, hur, huj, by omega, hut⟩

/-- **After the dispatch of the Task `Sched::select` returns, `select`
returns no Task.** -/
theorem dispatch_then_none (hNT : NT.val ≤ 256) {cfg : logic.Config NT NR NP} {P : Params}
    {st st' : St NT NR NL} {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {t : U8} {pc : U32}
    (w : Wf cfg P st) (w' : Wf cfg P st') (hs : st.s = k.sched) (hs' : st'.s = k'.sched)
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k')
    (h0 : logic.sched.Sched.select k.sched cfg = ok (some t)) :
    logic.sched.Sched.select k'.sched cfg = ok none := by
  have _ := w
  have _ := hs
  obtain ⟨_, _, hr, _, hst, hd, _⟩ := start_views (dispatch_eff h)
  obtain ⟨o, ho⟩ := select_returns st'.s cfg w'.depth_le w'.stk_lt hNT
  rw [hs'] at ho
  cases o with
  | none => exact ho
  | some u =>
    exfalso
    obtain ⟨hun, hur, _, _, hut⟩ := elig_views.mp (select_srp hNT ho).1
    rw [hr] at hur
    have hne : u.val ≠ t.val := by
      intro e
      simp [e] at hur
    simp only [hne, ite_false] at hur
    have hmax := (select_srp hNT h0).2.1 u.val hun hur
    rw [hd] at hut
    have htop : stk k'.sched (k.sched.depth.val + 1 - 1) = t.val := by
      rw [hst]; simp
    rw [htop] at hut
    omega

/-! ## The BASEPRI of the linked Kernel -/

open Classical in
/-- The BASEPRI the linked Kernel's state calls for: what
`Bound::basepri_now` returns. -/
noncomputable def bpB (b : arch.bound.Bound NT NR NP NL NS NE) : Nat :=
  if h : ∃ v, arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b = ok v
  then (Classical.choose h).val else 0

/-- `bpB` is the value `Bound::basepri_now` returns. -/
theorem bpB_ok {b : arch.bound.Bound NT NR NP NL NS NE} {v : U8}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b = ok v) :
    bpB b = v.val := by
  have hex : ∃ v, arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b = ok v :=
    ⟨v, h⟩
  unfold bpB
  rw [dite_eq_left_of_eq_true (eq_true hex)]
  have e := Classical.choose_spec hex
  exact congrArg _ (ok_inj (e.symm.trans h))

theorem bpB_congr {b b' : arch.bound.Bound NT NR NP NL NS NE} (hc : b'.cfg = b.cfg)
    (hs : b'.kernel.sched = b.kernel.sched) : bpB b' = bpB b := by
  have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b'
      = arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b := by
    simp only [arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now,
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top_priority,
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.ceiling, hc, hs]
  unfold bpB
  rw [e]

/-- **The linked Kernel meets `KBp`** with `bpB`. -/
theorem bound_kbp {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    (hb : IsBoundT ki) : KBp ki bpB where
  basepri_now := by
    intro k b h
    rw [hb.basepri_now] at h
    exact (bpB_ok h).symm
  take_reinit := by
    intro k p b k' h
    rw [hb.take_reinit] at h
    obtain ⟨c, d⟩ := take_reinit_k h
    refine bpB_congr c ?_
    rcases d with e | ⟨q, e⟩
    · rw [e]
    · exact (ack_reinit_frame e).1
  take_stop_dma := by
    intro k p b k' h
    rw [hb.take_stop_dma] at h
    obtain ⟨c, d⟩ := take_stop_dma_k h
    refine bpB_congr c ?_
    rcases d with e | ⟨q, e⟩
    · rw [e]
    · exact (ack_stop_dma_frame e).1

/-- What `Bound::basepri_now` returns is `Nv.basepriFor` of the executing
Job's level and the System_Ceiling. -/
theorem bpB_eq {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {b : arch.bound.Bound NT NR NP NL NS NE} (w : Wf cfg P st) (hc : b.cfg = cfg)
    (hs : st.s = b.kernel.sched) (hl : Nv.LevelsOk cfg) {v : U8}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b = ok v) :
    v.val = Nv.basepriFor (Nv.jobLevel cfg b.kernel.sched) b.kernel.sched.ceiling.val := by
  have _ := w
  have _ := hs
  have _ := hl
  subst hc
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now
    arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.ceiling at h
  simp only [bind_ok, bind_eq_ok] at h
  obtain ⟨top, htop, h⟩ := h
  have ht : top.val = Nv.jobLevel b.cfg b.kernel.sched := by
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top_priority at htop
    unfold Nv.jobLevel
    split at htop
    · rename_i hd
      have : b.kernel.sched.depth.val = 0 := by scalar_tac
      simp only [this, ite_true]
      have := ok_inj htop
      subst this
      rfl
    · rename_i hd
      have hd' : ¬ b.kernel.sched.depth.val = 0 := by scalar_tac
      simp only [hd', ite_false]
      simp only [lift, bind_ok, bind_eq_ok] at htop
      obtain ⟨i, hi, i1, hi1, tc, htc, htop⟩ := htop
      have htop := ok_inj htop
      subst htop
      obtain ⟨_, e1⟩ := index_ok hi1
      have hiv : i.val = b.kernel.sched.depth.val - 1 := by
        have := (usize_sub_ok hi).2
        have h1 : (1#usize).val = 1 := rfl
        omega
      have hp := prio_of_index htc
      rw [← hp]
      simp only [stk]
      rw [← hiv, ← e1]
      congr 1
      exact U8.cast_Usize_val_eq _
  have hv := basepri_for_ok h
  rw [hv, ← ht]
  unfold Nv.basepriFor Nv.basepriOfCeiling Nv.encodeLevel encodeLevel
  split <;> rfl

/-- `Bound::basepri_now` returns in a state with the run's structure, the
configuration's levels within 1 to 7. -/
theorem basepri_now_returns {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {b : arch.bound.Bound NT NR NP NL NS NE} (w : Wf cfg P st) (hc : b.cfg = cfg)
    (hs : st.s = b.kernel.sched) (hl : Nv.LevelsOk cfg) :
    ∃ v, arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b = ok v := by
  subst hc
  have hcl : b.kernel.sched.ceiling.val ≤ 8 := by
    have := Nv.ceiling_le w hl
    rw [hs] at this
    omega
  have htp : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top_priority b
      ⦃ r => r.val ≤ 8 ⦄ := by
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top_priority
    split
    · exact (WP.spec_ok _).mpr (by decide)
    · rename_i hd
      have hdp : 0 < b.kernel.sched.depth.val := by scalar_tac
      have hdl := w.depth_le
      rw [hs] at hdl
      step as ⟨ i, hi ⟩
      have hi' : i.val = b.kernel.sched.depth.val - 1 := by scalar_tac
      have hlen : i.val < b.kernel.sched.stack.val.length := by
        have := b.kernel.sched.stack.property; scalar_tac
      step as ⟨ i1, hi1 ⟩
      have hi1' : b.kernel.sched.stack.val[i.val]! = i1 := by
        rw [hi1]; exact getElem!_pos b.kernel.sched.stack.val i.val hlen
      have hst := w.stk_lt i.val (by rw [hs]; omega)
      rw [hs] at hst
      simp only [stk] at hst
      rw [hi1'] at hst
      simp only [lift, bind_ok]
      have hc1 : (UScalar.cast .Usize i1).val = i1.val := U8.cast_Usize_val_eq _
      have hlt : (UScalar.cast .Usize i1).val < b.cfg.tasks.val.length := by
        have := b.cfg.tasks.property; scalar_tac
      step as ⟨ tc, htc ⟩
      have hp := (hl.1 i1.val hst).2
      have hsome : b.cfg.tasks.val[i1.val]? = some tc := by
        rw [htc, ← hc1]
        exact List.getElem?_eq_getElem hlt
      simp only [prio, hsome] at hp
      omega
  have ht : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b ⦃ _ => True ⦄ := by
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.ceiling
    refine WP.spec_bind htp (fun i hi => ?_)
    simp only [bind_ok]
    exact basepri_for_total i _ hi hcl
  obtain ⟨v, hv, _⟩ := spec_returns ht
  exact ⟨v, hv⟩

/-- **The execution priority of thread mode under the BASEPRI the linked
Kernel's state calls for is `Nv.dispatchExec`.** -/
theorem bpB_dispatchExec {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {b : arch.bound.Bound NT NR NP NL NS NE} (w : Wf cfg P st) (hc : b.cfg = cfg)
    (hs : st.s = b.kernel.sched) (hl : Nv.LevelsOk cfg) :
    Nv.execPrio ∅ (bpB b) false = Nv.dispatchExec cfg b.kernel.sched := by
  obtain ⟨v, hv⟩ := basepri_now_returns w hc hs hl
  unfold Nv.dispatchExec
  rw [bpB_ok hv, bpB_eq w hc hs hl hv]

end P18
