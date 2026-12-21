import Sched.PendModel
import Sched.DispatchTask
open Aeneas Aeneas.Std Result

/-! # The entry cores and the pending bits of the dispatch vectors (2026-11-29)

Over the model of `Sched/PendModel.lean` (`PV`, `PSpec`: the pending and
enable bits as the Kernel's actions step them), for any implementor of the
three traits, each statement of the form "if the core returns". `D` is a
set of exception numbers (the dispatch vectors, for the use in
`Sched/NvicPending.lean`); what is asked of it is `hint` (no intake vector
of the tables is in `D`: `apply_core` disables, clears and enables those),
`hdv` (every dispatch vector is in `D`) and `hD` (a number in `D` is bound
to a dispatch).

- The frame, one `_pk` theorem per function on the paths of the supervisor
  call, the interrupt entry, the unwind and the fault entry (the family of
  `_hq` theorems of `Sched/ArchHw.lean`, for `PK`): **no core clears the
  pending bit or the enable bit of a number in `D`**. The one `Disable` of
  a dispatch vector is the deferral of 5.8a, in an entry taken from Handler
  mode: `dispatch_vector_core_pk` and `irq_entry_core_pends` are for an
  entry taken from Thread mode (bit 3 of the exception return word set).
  The start is not here (`boot_vectors` disables every line first).
- `apply_core_pends`: **`apply_core` pends the dispatch vector of the Task
  `settle` answered**, and it is pending at the return; the answer it
  returns is `safe_state`'s on the state it returns (A4; Verus
  `selection_pended`).
- `svc_core_pends`, `irq_entry_core_pends`, `epilogue_core_pends`,
  `fault_core_pends`: the Kernel state a core returns is the one its last
  `apply_core` returned (`LastApply`), or the state it was called on, or,
  for the supervisor call, the result of `svc_lock`, or, for the interrupt
  entry, the result of the dispatch of the Task its number is bound to,
  which changed the depth. An interrupt entry that leaves the Kernel as it
  was and whose number is bound to a dispatch has pended the number again
  (an owed unwind), or the number is 0, or the Task is not eligible (a
  stale bit, 5.8). The unwind returns "safe state" on its fault paths
  whatever its `apply_core` answered, so `epilogue_core_pends` gives the
  answer of that call only when the core's own is "not safe".

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D : Nat → Prop}

/-- The side condition of an action: nothing to show unless it clears a
bit, and then that its exception number is not in `D`. -/
syntax "pk_side" : tactic
macro_rules
  | `(tactic| pk_side) => `(tactic| first
      | exact True.intro
      | assumption
      | (show ¬ _; apply_assumption; assumption))

/-- A call of a function already shown to keep `PK`. -/
syntax "pk_call" : tactic
macro_rules | `(tactic| pk_call) => `(tactic| fail "no call")

macro "pk_reg " l:ident : command =>
  `(macro_rules | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ ($l (by assumption) (by assumption))))

macro "pk_reg2 " l:ident : command =>
  `(macro_rules | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ ($l (by assumption) (by assumption) (by assumption))))

macro_rules
  | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ (PK.apply (by assumption) (by pk_side)))
macro_rules
  | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ (PK.of_eq (PSpec.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ (PK.of_eq (PSpec.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ (PK.of_eq (PSpec.copy_in (by assumption))))
macro_rules
  | `(tactic| pk_call) => `(tactic| refine PK.trans ?_ (PK.of_eq (PSpec.copy_out (by assumption))))

/-- Closes `PK D pv hw' hw` after `peel`. -/
syntax "pk_close" : tactic
macro_rules
  | `(tactic| pk_close) => `(tactic| repeat (first
      | exact PK.refl _ _ _
      | assumption
      | pk_call
      | dsimp only))

macro "pk_core " h:ident : tactic => `(tactic| (all_goals first
    | (pk_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (pk_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (pk_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (pk_close; done))))))

theorem ok_false {x : Result Bool} {w : Bool} (h : x = ok w) (hn : ¬ w = true) :
    x = ok false := by
  cases w
  · exact h
  · exact absurd rfl hn

theorem pend_kept [PSpec ai pv] {hw2 hw3 hw' : A} {v : U16} (hd : D v.val)
    (h : ai.apply hw2 (arch.cm4.entry.Action.Pend v) = ok hw3) (hp : PK D pv hw' hw3) :
    (pv hw').pend v.val = true := (hp _ hd).1 (pend_apply h)

variable {tables : T}
  (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
include hint
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_pk [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  pk_core h

pk_reg arm_compare_pk

theorem rearm_compare_pk [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  pk_core h

pk_reg rearm_compare_pk

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_pk [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  pk_core h

pk_reg dma_stop_channel_pk

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_pk [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  pk_core h

pk_reg dma_clear_channel_pk

theorem dma_stop_partition_loop_pk [PSpec ai pv] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => PK D pv x.1 hw) (fun r => PK D pv r hw) ?_ ?_ _ hw' (PK.refl _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pk_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pk_core hb

pk_reg dma_stop_partition_loop_pk

theorem dma_stop_partition_pk [PSpec ai pv] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  pk_core h

pk_reg dma_stop_partition_pk

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_pk [PSpec ai pv] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => PK D pv x.1 hw) (fun r => PK D pv r hw) ?_ ?_ _ hw' (PK.refl _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pk_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pk_core hb

pk_reg apply_core_loop0_pk

theorem apply_core_loop1_pk [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => PK D pv x.2.1 hw) (fun r => PK D pv r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (PK.refl _ _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    pk_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    pk_core hb

pk_reg apply_core_loop1_pk

/-- **`apply_core` neither touches PRIMASK nor feeds the watchdog.** -/
theorem apply_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  pk_core h

pk_reg apply_core_pk

/-! ## The supervisor call's path -/

theorem dma_request_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  pk_core h

pk_reg dma_request_core_pk

theorem dma_disarm_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  pk_core h

pk_reg dma_disarm_core_pk

theorem dma_write_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  pk_core h

pk_reg dma_write_core_pk

theorem raise_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  pk_core h

pk_reg raise_core_pk

theorem copy_in_checked_pk [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  peel h
  pk_core h

pk_reg copy_in_checked_pk

theorem copy_out_checked_pk [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  peel h
  pk_core h

pk_reg copy_out_checked_pk

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  pk_core h

pk_reg endpoint_send_core_pk

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  pk_core h

pk_reg endpoint_recv_core_pk

set_option maxHeartbeats 8000000 in
theorem svc_service_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  pk_core h

pk_reg svc_service_core_pk

set_option maxHeartbeats 8000000 in
/-- **A supervisor call does not touch PRIMASK and does not feed the
watchdog** (R40.6: the call runs at the Kernel level, not under
PRIMASK): from its core's call to its return PRIMASK is as it was and no
action has cleared it. -/
theorem svc_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  pk_core h

pk_reg svc_core_pk

/-! ## The other cores -/

theorem svc_of_ended_job_core_pk [PSpec ai pv] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : PK D pv hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  pk_core h

pk_reg svc_of_ended_job_core_pk

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_pk {ofj : U8} [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  pk_core h

pk_reg stack_violation_core_pk

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  pk_core h

pk_reg dispatch_job_core_pk

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (her : (exc_return &&& 8#u32) ≠ 0#u32) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pk_core h

pk_reg2 dispatch_vector_core_pk

set_option maxHeartbeats 8000000 in
theorem intake_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s'))
    (hn : ¬ D n.val) : PK D pv hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  pk_core h

pk_reg2 intake_core_pk

set_option maxHeartbeats 8000000 in
theorem unbound_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s'))
    (hn : ¬ D n.val) : PK D pv hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  pk_core h

pk_reg2 unbound_core_pk

theorem irq_entry_core_loop_pk [PSpec ai pv] {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => PK D pv x.1 hw) (fun r => PK D pv r.1 hw) ?_ ?_ _ (hw', s')
    (PK.refl _ _ _) h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    pk_core hb
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    pk_core hb

pk_reg irq_entry_core_loop_pk

set_option maxHeartbeats 16000000 in
theorem epilogue_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  pk_core h

pk_reg epilogue_core_pk

set_option maxHeartbeats 8000000 in
theorem fault_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  pk_core h

pk_reg fault_core_pk

/-! ## What each core leaves pended -/

theorem apply_core_pends [PSpec ai pv]
    {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (hdv : ∀ (t : U8) (v : U16), (∃ q k1, ki.settle k = ok ((some t, q), k1)) →
      ti.dispatch_vector tables t = ok v → D v.val)
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    PK D pv hw' hw ∧ ki.safe_state k' = ok safe ∧ ∃ sel q k1, ki.settle k = ok ((sel, q), k1) ∧
      ∀ t, sel = some t → ∃ v, ti.dispatch_vector tables t = ok v ∧ (pv hw').pend v.val = true := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  all_goals refine ⟨by pk_close, by assumption, _, _, _, by assumption, fun t ht => ?_⟩
  all_goals first
    | (cases ht; done)
    | (cases ht
       have hp := ‹ai.apply _ (arch.cm4.entry.Action.Pend _) = ok _›
       have hd := ‹ti.dispatch_vector _ _ = ok _›
       refine ⟨_, hd, pend_kept (hdv _ _ ⟨_, _, by assumption⟩ hd) hp ?_⟩
       pk_close)

theorem fault_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {kind : U8} {ink : Bool} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind ink = ok ((r, safe), k', hw', s')) :
    PK D pv hw' hw ∧ (k' = k ∨ LastApply ki ai ti D pv tables safe k' hw') := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | exact Or.inr ⟨_, _, _, _, _, by assumption, by pk_close⟩


/-- Closes `LastApply` from the call of `apply_core` that returned the
final Kernel state. -/
macro "la_here" : tactic =>
  `(tactic| exact ⟨_, _, _, _, _, by assumption, by pk_close⟩)

theorem stack_violation_core_pends {ofj : U8} [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok ((r, safe), k', hw', s')) :
    PK D pv hw' hw ∧ LastApply ki ai ti D pv tables safe k' hw' := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | la_here


theorem timer_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok ((r, safe), k', hw', s')) :
    PK D pv hw' hw ∧ LastApply ki ai ti D pv tables safe k' hw' := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | la_here


theorem intake_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp er = ok ((r, safe), k', hw', s'))
    (hn : ¬ D n.val) :
    PK D pv hw' hw ∧ LastApply ki ai ti D pv tables safe k' hw' := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | la_here


theorem unbound_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok ((r, safe), k', hw', s'))
    (hn : ¬ D n.val) :
    PK D pv hw' hw ∧ LastApply ki ai ti D pv tables safe k' hw' := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | la_here


set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) :
    PK D pv hw' hw ∧ (LastApply ki ai ti D pv tables safe k' hw' ∨
      ∃ pc d0 d1, ki.dispatch k t pc = ok k' ∧ ki.depth k = ok d0 ∧ ki.depth k' = ok d1 ∧ d1 ≠ d0) := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals refine ⟨by pk_close, ?_⟩
  all_goals first
    | (left; la_here)
    | exact Or.inr ⟨_, _, _, by assumption, by assumption, by assumption, by assumption⟩


set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s'))
    (her : (er &&& 8#u32) ≠ 0#u32) :
    PK D pv hw' hw ∧ (LastApply ki ai ti D pv tables safe k' hw' ∨
      (k' = k ∧ ((pv hw').pend n.val = true ∨ n = 0#u16 ∨ ki.eligible k t = ok false)) ∨
      ∃ pc d0 d1, ki.dispatch k t pc = ok k' ∧ ki.depth k = ok d0 ∧ ki.depth k' = ok d1 ∧ d1 ≠ d0) := by
  have hpk : PK D pv hw' hw := dispatch_vector_core_pk hint h her
  refine ⟨hpk, ?_⟩
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact Or.inr (Or.inl ⟨rfl, Or.inl (pend_apply (by assumption))⟩)
    | exact Or.inr (Or.inl ⟨rfl, Or.inr (Or.inl (by assumption))⟩)
    | exact Or.inr (Or.inl ⟨rfl, Or.inr (Or.inr (ok_false (by assumption) (by assumption)))⟩)
    | exact Or.imp_right Or.inr (dispatch_job_core_pends hint (by assumption)).2
    | exact Or.inl (LastApply.frame (stack_violation_core_pends hint (by assumption)).2 (by pk_close))


/-- What the core an interrupt entry's binding selects leaves, from the
hardware `hw2` it was called with: no bit of `D` cleared, and the Kernel
state is the one an `apply_core` returned, or unchanged (and then, if the
number is a dispatch vector's, it is pending again, or it is 0, or its
Task is not eligible), or the result of the dispatch of the bound Task,
which changed the depth. -/
def IrqMid (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (D : Nat → Prop) (pv : A → PV) (tables : T)
    (k : K) (hw2 : A) (k1 : K) (hw3 : A) (safe : Bool) (n : U16) : Prop :=
  PK D pv hw3 hw2 ∧
  (LastApply ki ai ti D pv tables safe k1 hw3 ∨
   (k1 = k ∧ ∀ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
      (pv hw3).pend n.val = true ∨ n = 0#u16 ∨ ki.eligible k t = ok false) ∨
   (∃ t pc d0 d1, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) ∧
      ki.dispatch k t pc = ok k1 ∧ ki.depth k = ok d0 ∧ ki.depth k1 = ok d1 ∧ d1 ≠ d0))

theorem mid_dispatch [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hb : ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw2 tables s n t psp control er
      = ok ((plan, safe), k1, hw3, s'))
    (her : (er &&& 8#u32) ≠ 0#u32) : IrqMid ki ai ti D pv tables k hw2 k1 hw3 safe n := by
  obtain ⟨hp, h1 | ⟨e, h2⟩ | ⟨pc, d0, d1, h3⟩⟩ := dispatch_vector_core_pends (D := D) (pv := pv) hint h her
  · exact ⟨hp, Or.inl h1⟩
  · refine ⟨hp, Or.inr (Or.inl ⟨e, fun t' ht' => ?_⟩)⟩
    rw [hb] at ht'
    have e := ok_inj ht'
    injection e with e
    subst e
    exact h2
  · exact ⟨hp, Or.inr (Or.inr ⟨t, pc, d0, d1, hb, h3⟩)⟩

omit hint in
theorem not_d_of_binding {n : U16} {b : arch.cm4.entry.Binding}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (hb : ti.binding tables n = ok b) (hnd : ∀ t, b ≠ arch.cm4.entry.Binding.Dispatch t) :
    ¬ D n.val := by
  intro hd
  obtain ⟨t, ht⟩ := hD n hd
  rw [hb] at ht
  exact hnd t (ok_inj ht)

theorem mid_intake [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {r : U32} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (hb : ti.binding tables n = ok (arch.cm4.entry.Binding.Intake task partition))
    (h : arch.cm4.entry.intake_core ki ai ti k hw2 tables s n task partition psp er = ok ((r, safe), k1, hw3, s')) :
    IrqMid ki ai ti D pv tables k hw2 k1 hw3 safe n := by
  obtain ⟨hp, h1⟩ := intake_core_pends (D := D) (pv := pv) hint h
    (not_d_of_binding hD hb (fun t e => by cases e))
  exact ⟨hp, Or.inl h1⟩

theorem mid_unbound [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Unbound)
    (h : arch.cm4.entry.unbound_core ki ai ti k hw2 tables s n = ok ((r, safe), k1, hw3, s')) :
    IrqMid ki ai ti D pv tables k hw2 k1 hw3 safe n := by
  obtain ⟨hp, h1⟩ := unbound_core_pends (D := D) (pv := pv) hint h
    (not_d_of_binding hD hb (fun t e => by cases e))
  exact ⟨hp, Or.inl h1⟩

theorem mid_timer [PSpec ai pv] {k k1 : K} {hw2 hw3 : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {r : U32} {safe : Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw2 tables s = ok ((r, safe), k1, hw3, s')) :
    IrqMid ki ai ti D pv tables k hw2 k1 hw3 safe n := by
  obtain ⟨hp, h1⟩ := timer_core_pends (D := D) (pv := pv) hint h
  exact ⟨hp, Or.inl h1⟩

omit hint in
theorem mid_other {k : K} {hw2 : A} {n : U16}
    (hb : ti.binding tables n = ok arch.cm4.entry.Binding.Kernel) :
    IrqMid ki ai ti D pv tables k hw2 k hw2 false n := by
  refine ⟨PK.refl _ _ _, Or.inr (Or.inl ⟨rfl, fun t ht => ?_⟩)⟩
  rw [hb] at ht
  cases ok_inj ht

omit hint in
theorem irq_fin {k k1 : K} {hw hw2 hw3 : A} {safe : Bool} {n : U16}
    (hm : IrqMid ki ai ti D pv tables k hw2 k1 hw3 safe n) (hpre : PK D pv hw2 hw) :
    PK D pv hw3 hw ∧
    (LastApply ki ai ti D pv tables safe k1 hw3 ∨
     (k1 = k ∧ ∀ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        (pv hw3).pend n.val = true ∨ n = 0#u16 ∨ ki.eligible k t = ok false) ∨
     (∃ t pc d0 d1, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) ∧
        ki.dispatch k t pc = ok k1 ∧ ki.depth k = ok d0 ∧ ki.depth k1 = ok d1 ∧ d1 ≠ d0)) :=
  ⟨hpre.trans hm.1, hm.2⟩

set_option maxHeartbeats 16000000 in
/-- **An interrupt entry taken from Thread mode clears no pending bit and
no enable bit of a dispatch vector, and leaves the selection pended**: the
Kernel state it returns is the one an `apply_core` returned; or it is
unchanged, and then, if the entry's number is a dispatch vector's, the
vector is pending again, or the number is 0, or its Task is not eligible;
or it is the result of the dispatch of the Task the tables bind to the
number. -/
theorem irq_entry_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (hD : ∀ (n : U16), D n.val → ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t))
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    PK D pv hw' hw ∧
    (LastApply ki ai ti D pv tables safe k' hw' ∨
     (k' = k ∧ ∀ t, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
        (pv hw').pend (vecOf ipsr).val = true ∨ vecOf ipsr = 0#u16 ∨ ki.eligible k t = ok false) ∨
     (∃ t pc d0 d1, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) ∧
        ki.dispatch k t pc = ok k' ∧ ki.depth k = ok d0 ∧ ki.depth k' = ok d1 ∧ d1 ≠ d0)) := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact irq_fin (mid_dispatch hint (by assumption) (by assumption) her) (by pk_close)
    | exact irq_fin (mid_intake hint hD (by assumption) (by assumption)) (by pk_close)
    | exact irq_fin (mid_timer hint (by assumption)) (by pk_close)
    | exact irq_fin (mid_unbound hint hD (by assumption) (by assumption)) (by pk_close)
    | exact irq_fin (mid_other (by assumption)) (by pk_close)

set_option maxHeartbeats 16000000 in
theorem epilogue_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U32} {plan : U32 × U32 × U32 × U32} {safe : Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok ((plan, safe), k', hw', s')) :
    PK D pv hw' hw ∧ (k' = k ∨
      ∃ sf, LastApply ki ai ti D pv tables sf k' hw' ∧ (safe = false → sf = false)) := by
  have hpk : PK D pv hw' hw := epilogue_core_pk hint h
  refine ⟨hpk, ?_⟩
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  all_goals first
    | exact Or.inl rfl
    | exact Or.inr ⟨_, ⟨_, _, _, _, _, by assumption, by pk_close⟩, fun e => e⟩
    | exact Or.inr ⟨_, ⟨_, _, _, _, _, by assumption, by pk_close⟩, fun e => absurd e (by decide)⟩


set_option maxHeartbeats 16000000 in
theorem svc_service_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : U32} {safe : Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number
      = ok ((r, safe), k', hw', s', frame')) :
    PK D pv hw' hw ∧ (k' = k ∨ LastApply ki ai ti D pv tables safe k' hw') := by
  have hpk : PK D pv hw' hw := svc_service_core_pk hint h
  refine ⟨hpk, ?_⟩
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | exact Or.inr ⟨_, _, _, _, _, by assumption, by pk_close⟩
    | contradiction
    | exact (svc_send_ne_recv (by assumption) (by assumption)).elim
    | (rcases dma_write_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inl rfl)
    | (rcases dma_request_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inl rfl)
    | (rcases dma_disarm_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inl rfl)
    | (rcases endpoint_recv_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inl rfl)

set_option maxHeartbeats 64000000 in
theorem svc_core_pends [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : U32} {safe : Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
      = ok ((r, safe), k', hw', s', frame')) :
    PK D pv hw' hw ∧ (k' = k ∨ LastApply ki ai ti D pv tables safe k' hw' ∨
      ∃ r v, ki.svc_lock k r = ok (v, k')) := by
  have hpk : PK D pv hw' hw := svc_core_pk hint h
  refine ⟨hpk, ?_⟩
  unfold arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | exact Or.inl rfl
    | exact Or.inr (Or.inl ⟨_, _, _, _, _, by assumption, by pk_close⟩)
    | exact Or.inr (Or.inr ⟨_, _, by assumption⟩)
    | exact (svc_service_core_pends hint (by assumption)).2.imp_right Or.inl

end P18
