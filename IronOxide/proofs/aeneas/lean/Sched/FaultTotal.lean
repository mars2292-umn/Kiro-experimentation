import Sched.CoreTotal
open Aeneas Aeneas.Std Result

/-! # A Kernel fault returns from any state with a well-formed log (2026-11-29)

The handlers of last resort (`arch::cm4::hard_fault`: the HardFault, the NMI
and the unused system exceptions) call `Kernel::fault(.., true)` from code
outside every prover, on whatever state the Kernel is in: in the middle of
an update, when the fault was taken inside a Kernel section, or as the reset
left it. The contract of `fault` in Verus asks for the Kernel's invariant,
which neither state need meet.

Here, on the Kernel's translated code and for every size: from any state
whose event log is well formed (`LogWf`: the log has room for an entry and
fewer than 2^30, its head is inside it and its length within it), with
nothing else assumed of the scheduler, the timing records, the slots, the
Budget accounts or the configuration, `Kernel::fault` with the Kernel flag
set returns, in the safe state, with the log well formed. A Kani harness
(`a_kernel_fault_is_total_from_any_state_with_a_well_formed_log`) says the
same of the compiled code at the P1 demo's sizes.

`LogWf` holds of the state the reset leaves (all zero) when the log has an
entry. That it holds at every instant inside a Kernel function is by
inspection: `Log::push` alone writes the two indices, each in one store of
a value in range. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `Log::wf` of `rsk-logic`, over the translated type. -/
def LogWf (l : logic.log.Log NE) : Prop :=
  0 < NE.val ∧ NE.val < 0x40000000 ∧ l.head.val < NE.val ∧ l.len.val ≤ NE.val

theorem push_wf (l : logic.log.Log NE) (e : logic.log.Event) (h : LogWf l) :
    logic.log.Log.push l e ⦃ l' => LogWf l' ⦄ := by
  obtain ⟨h0, h1, h2, h3⟩ := h
  unfold logic.log.Log.push
  simp only [lift]
  split
  · step
    split <;> step* <;> (refine ⟨h0, h1, ?_, ?_⟩ <;> simp <;> scalar_tac)
  · step
    step
    split <;> step* <;> (refine ⟨h0, h1, ?_, ?_⟩ <;> simp <;> scalar_tac)

theorem push_event_wf (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP)
    (kind task partition : U8) (prs : U64) (detail : U32) (h : LogWf k.log) :
    logic.kernel.Kernel.push_event k cfg kind task partition prs detail
      ⦃ k' => LogWf k'.log ∧ k'.safe_state = k.safe_state ⦄ := by
  unfold logic.kernel.Kernel.push_event
  have := push_wf k.log { kind, task, partition, prs, instant := k.now, detail } h
  step*

theorem clear_release_t (s : logic.sched.Sched NT NR NL) (cfg : logic.Config NT NR NP) (t : Usize)
    (ht : t.val < NT.val) :
    logic.sched.Sched.clear_release s cfg (UScalar.cast .U8 t) ⦃ _ => True ⦄ := by
  unfold logic.sched.Sched.clear_release
  simp only [lift]
  have hle : (UScalar.cast UScalarTy.Usize (UScalar.cast UScalarTy.U8 t)).val ≤ t.val := by
    simp only [UScalar.cast_val_eq, UScalarTy.numBits]
    exact Nat.le_trans (Nat.mod_le _ _) (Nat.mod_le _ _)
  step*

theorem safe_loop_t (s : logic.sched.Sched NT NR NL) (cfg : logic.Config NT NR NP) (t : Usize) :
    logic.kernel.Kernel.enter_safe_state_loop (NP := NP) s cfg t ⦃ _ => True ⦄ := by
  unfold logic.kernel.Kernel.enter_safe_state_loop
  apply loop.spec_decr_nat (fun (x : logic.sched.Sched NT NR NL × Usize) => NT.val - x.2.val)
    (fun _ => True)
  · intro x _
    obtain ⟨s1, t1⟩ := x
    simp only
    unfold logic.kernel.Kernel.enter_safe_state_loop.body
    split
    · rename_i ht
      have hc := clear_release_t s1 cfg t1 (by scalar_tac)
      simp only [lift]
      step*
    · step*
  · trivial

/-- **Entering the safe state returns from any state with a well-formed
log**, in the safe state and with the log well formed. -/
theorem enter_safe_state_any (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP)
    (h : LogWf k.log) :
    logic.kernel.Kernel.enter_safe_state k cfg ⦃ k' => k'.safe_state = true ∧ LogWf k'.log ⦄ := by
  unfold logic.kernel.Kernel.enter_safe_state
  split
  · have hl := safe_loop_t (NP := NP) k.sched cfg 0#usize
    step*
  · have hp := push_event_wf k cfg logic.log.EV_SAFE_STATE 255#u8 255#u8 0#u64 0#u32 h
    step*
    have hl := safe_loop_t (NP := NP) (by assumption : logic.kernel.Kernel NT NR NP NL NS NE).sched cfg 0#usize
    step*

/-- **A Kernel fault returns from any state with a well-formed log**
(R14.4), in the safe state and with the log well formed: the path of
`arch::cm4::hard_fault`, for every size and every configuration. -/
theorem fault_kernel_any (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP)
    (kind : U8) (h : LogWf k.log) :
    logic.kernel.Kernel.fault k cfg kind true ⦃ k' => k'.safe_state = true ∧ LogWf k'.log ⦄ := by
  unfold logic.kernel.Kernel.fault
  refine WP.spec_bind (fault_prs_total kind) (fun prs _ => ?_)
  simp only [ite_true]
  refine WP.spec_bind (push_event_wf k cfg kind 255#u8 255#u8 prs 0#u32 h) (fun k1 h1 => ?_)
  exact enter_safe_state_any k1 cfg h1.1

/-- The state the reset leaves has a well-formed log whenever the log has
an entry and fewer than 2^30. -/
theorem logwf_zero (l : logic.log.Log NE) (h0 : 0 < NE.val) (h1 : NE.val < 0x40000000)
    (hh : l.head = 0#usize) (hl : l.len = 0#usize) : LogWf l := by
  refine ⟨h0, h1, ?_, ?_⟩ <;> simp [hh, hl]; scalar_tac

end P18
