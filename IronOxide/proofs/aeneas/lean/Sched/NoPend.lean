import Sched.NoEnable
open Aeneas Aeneas.Std Result

/-! # Which pending bits a Kernel entry sets (2026-12-10)

`Sched/PendCores.lean` proves that no function on the entry cores' paths
clears the pending bit of a dispatch vector, and which bit is pending when
a core returns. Here the other direction, the frame the stale stub's run
needs at the machine (`Sched/NvicStale.lean`, what is missing, item 2):
**a function on those paths sets the pending bit of a number in `D` only
inside a set `S`** (`NoPd D S`), where `S` holds

- the dispatch vector of a Task `Kernel::settle` answered, on whatever
  Kernel state it was asked (`hS`: `apply_core` pends that vector, and
  only that one), and
- for the dispatch of a vector, the entry's own number (`hSn`: it is
  pended again over an owed unwind or a refused dispatch).

So a dispatch vector that is pending after a supervisor call, a fault
entry, an unwind or an interrupt entry taken from Handler mode, and was
not pending before, is the vector of a Task the Kernel selected during
that entry (one with a Release pending then), or the entry's own.

- The `_pd` family: `Sched/NoEnable.lean`'s frame lemmas for `NoPd`,
  generated from its text; the three lemmas for the dispatch of a vector
  take `hSn`.
- `irq_entry_core_nested_pd`: an interrupt entry taken from Handler mode.

Not here: the interrupt entry taken from Thread mode, whose loop enables
and pends again the vectors deferred in its window (`S` would hold those
too; the loop's lemma is left out, as in `Sched/NoEnable.lean`); and the
count of entries per Release that this frame is for. Both the loop's
lemma and the frame against the Kernel state an entry returns are in
`Sched/NoPendLast.lean` (the same night). No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D S : Nat → Prop}

/-- An action that sets the pending bit of no exception number outside
`S`. -/
def PdAct (S : Nat → Prop) : arch.cm4.entry.Action → Prop
  | .Pend v => S v.val
  | _ => True

/-- From `hw` to `hw'` the pending bit of an exception number in `D` was
set only inside `S`. -/
def NoPd (D S : Nat → Prop) (pv : A → PV) (hw' hw : A) : Prop :=
  ∀ v, D v → (pv hw').pend v = true → (pv hw).pend v = true ∨ S v

theorem NoPd.refl (D S : Nat → Prop) (pv : A → PV) (hw : A) : NoPd D S pv hw hw :=
  fun _ _ h => Or.inl h

theorem NoPd.trans {a b c : A} (h1 : NoPd D S pv b a) (h2 : NoPd D S pv c b) : NoPd D S pv c a :=
  fun v hv h => (h2 v hv h).elim (h1 v hv) Or.inr

theorem NoPd.of_eq {hw hw' : A} (h : pv hw' = pv hw) : NoPd D S pv hw' hw := by
  intro v _ hp; rw [h] at hp; exact Or.inl hp

theorem NoPd.apply [PSpec ai pv] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (hq : PdAct S act) : NoPd D S pv hw' hw := by
  have e := PSpec.apply (pv := pv) h
  intro v hv
  rw [e]
  cases act <;> simp only [pstep, PdAct] at hq ⊢ <;> first
    | exact Or.inl
    | (intro hp
       rw [Function.update_apply] at hp
       split at hp
       · first
           | (rename_i e; exact Or.inr (e ▸ hq))
           | cases hp
       · exact Or.inl hp)

/-- The side condition of an action: nothing to show unless it pends, and
then that its exception number is in `S`. -/
syntax "pd_side" : tactic
macro_rules
  | `(tactic| pd_side) => `(tactic| first
      | exact True.intro
      | assumption
      | (apply_assumption <;> assumption))

/-- A call of a function already shown to keep `NoPd`. -/
syntax "pd_call" : tactic
macro_rules | `(tactic| pd_call) => `(tactic| fail "no call")

macro "pd_reg " l:ident : command =>
  `(macro_rules | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption))))

macro "pd_reg2 " l:ident : command =>
  `(macro_rules | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption) (by assumption))))

macro "pd_regn " l:ident : command =>
  `(macro_rules | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption) (by assumption))))

macro "pd_reg2n " l:ident : command =>
  `(macro_rules | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption) (by assumption) (by assumption))))

macro_rules
  | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ (NoPd.apply (by assumption) (by pd_side)))
macro_rules
  | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.copy_in (by assumption))))
macro_rules
  | `(tactic| pd_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.copy_out (by assumption))))

/-- Closes `NoPd D S pv hw' hw` after `peel`. -/
syntax "pd_close" : tactic
macro_rules
  | `(tactic| pd_close) => `(tactic| repeat (first
      | exact NoPd.refl _ _ _ _
      | assumption
      | pd_call
      | dsimp only))

macro "pd_core " h:ident : tactic => `(tactic| (all_goals first
    | (pd_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (pd_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (pd_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (pd_close; done))))))

variable {tables : T}
  (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
  (hS : ∀ (k : K) (t : U8) (q : Bool) (k1 : K) (v : U16),
    ki.settle k = ok ((some t, q), k1) → ti.dispatch_vector tables t = ok v → S v.val)
include hint hS
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_pd [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  pd_core h

pd_reg arm_compare_pd

theorem rearm_compare_pd [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  pd_core h

pd_reg rearm_compare_pd

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_pd [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  pd_core h

pd_reg dma_stop_channel_pd

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_pd [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  pd_core h

pd_reg dma_clear_channel_pd

theorem dma_stop_partition_loop_pd [PSpec ai pv] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => NoPd D S pv x.1 hw) (fun r => NoPd D S pv r hw) ?_ ?_ _ hw' (NoPd.refl _ _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pd_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pd_core hb

pd_reg dma_stop_partition_loop_pd

theorem dma_stop_partition_pd [PSpec ai pv] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  pd_core h

pd_reg dma_stop_partition_pd

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_pd [PSpec ai pv] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => NoPd D S pv x.1 hw) (fun r => NoPd D S pv r hw) ?_ ?_ _ hw' (NoPd.refl _ _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pd_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pd_core hb

pd_reg apply_core_loop0_pd

theorem apply_core_loop1_pd [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => NoPd D S pv x.2.1 hw) (fun r => NoPd D S pv r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (NoPd.refl _ _ _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    pd_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    pd_core hb

pd_reg apply_core_loop1_pd

/-- **`apply_core` neither touches PRIMASK nor feeds the watchdog.** -/
theorem apply_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  pd_core h

pd_reg apply_core_pd

/-! ## The supervisor call's path -/

theorem dma_request_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  pd_core h

pd_reg dma_request_core_pd

theorem dma_disarm_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  pd_core h

pd_reg dma_disarm_core_pd

theorem dma_write_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  pd_core h

pd_reg dma_write_core_pd

theorem raise_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  pd_core h

pd_reg raise_core_pd

theorem copy_in_checked_pd [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  peel h
  pd_core h

pd_reg copy_in_checked_pd

theorem copy_out_checked_pd [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  peel h
  pd_core h

pd_reg copy_out_checked_pd

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  pd_core h

pd_reg endpoint_send_core_pd

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  pd_core h

pd_reg endpoint_recv_core_pd

set_option maxHeartbeats 8000000 in
theorem svc_service_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  pd_core h

pd_reg svc_service_core_pd

set_option maxHeartbeats 8000000 in
/-- **A supervisor call does not touch PRIMASK and does not feed the
watchdog** (R40.6: the call runs at the Kernel level, not under
PRIMASK): from its core's call to its return PRIMASK is as it was and no
action has cleared it. -/
theorem svc_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  pd_core h

pd_reg svc_core_pd

/-! ## The other cores -/

theorem svc_of_ended_job_core_pd [PSpec ai pv] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  pd_core h

pd_reg svc_of_ended_job_core_pd

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_pd {ofj : U8} [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  pd_core h

pd_reg stack_violation_core_pd

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (hSn : S n.val) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  pd_core h

pd_regn dispatch_job_core_pd

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (her : (exc_return &&& 8#u32) ≠ 0#u32)
    (hSn : S n.val) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pd_core h

pd_reg2n dispatch_vector_core_pd

set_option maxHeartbeats 8000000 in
theorem intake_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  pd_core h

pd_reg intake_core_pd

set_option maxHeartbeats 8000000 in
theorem unbound_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  pd_core h

pd_reg unbound_core_pd

set_option maxHeartbeats 16000000 in
theorem epilogue_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  pd_core h

pd_reg epilogue_core_pd

set_option maxHeartbeats 8000000 in
theorem fault_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  pd_core h

pd_reg fault_core_pd


set_option maxHeartbeats 16000000 in
/-- The dispatch of a vector, whatever the entry was taken from: it pends
nothing outside `S`. -/
theorem dispatch_vector_core_pd_any [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s'))
    (hSn : S n.val) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pd_core h

pd_regn dispatch_vector_core_pd_any

set_option maxHeartbeats 16000000 in
theorem timer_core_pd [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  pd_core h

pd_reg timer_core_pd

set_option maxHeartbeats 32000000 in
/-- **An interrupt entry taken from Handler mode sets the pending bit of no number
in `D` outside `S`.** -/
theorem irq_entry_core_nested_pd [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s'))
    (hSn : S (UScalar.cast .U16 (ipsr &&& 511#u32)).val) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | (pd_close; done)

end P18
