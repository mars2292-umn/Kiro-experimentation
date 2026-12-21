import Sched.NoPend
import Sched.Deferred
open Aeneas Aeneas.Std Result

/-! # The pending bits an entry sets, against the Kernel state it returns (2026-12-10)

`Sched/NoPend.lean` proves that an entry pends no dispatch vector but that
of a Task `Kernel::settle` answered on some Kernel state, or its own
number. For the stale stub's run at the machine (`Sched/NvicStaleRun.lean`)
the Kernel state matters: the vector must be that of a Task with a Release
pending when the entry returns. Here the frame is stated against the
Kernel state a core returns:

- `SelF tables k' v`: `v` is the dispatch vector of the Task `settle`
  answered in a call of `apply_core` that returned the Kernel state `k'`.
- `SelO tables k' O v`: `O v`, or `SelF tables k' v`.
- The `_pf` family: **every entry core sets the pending bit of a number in
  `D` only inside `SelO tables k' O`, `k'` the Kernel state it returns.**
  So on every path of a core, the `apply_core` that pends a selection is
  the one that returns the core's Kernel state: nothing changes the
  Kernel's state after it. `O` holds the entry's own number where the
  dispatch of a vector pends it again, and the recorded vectors in the
  loop of an interrupt entry taken from Thread mode.
- `irq_entry_core_loop_pf`, `irq_entry_core_thread_pf`: the interrupt entry
  taken from Thread mode, which `Sched/NoPend.lean` left out.

The lemmas for the functions that do not call `apply_core` are those of
`Sched/NoPend.lean` for any set (its text, without the hypothesis about
`settle`); the cores' proofs are its proofs, the set being `SelO`. That a
vector in `SelF tables k'` is the vector of a Task with a Release pending
in `k'`, for the linked Kernel, is `self_rel` of
`Sched/NvicStaleRun.lean`. Generated from `Sched/NoPend.lean`'s text and
then edited; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D S O : Nat → Prop}

/-- `v` is the dispatch vector of the Task `settle` answered in a call of
`apply_core` that returned the Kernel state `kfin`. -/
def SelF (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (kfin : K) (v : Nat) : Prop :=
  ∃ (k : K) (hw hw' : A) (s s' : arch.cm4.plan.ArchState) (sf : Bool) (t : U8) (q : Bool)
    (k1 : K) (w : U16),
    arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (sf, kfin, hw', s') ∧
    ki.settle k = ok ((some t, q), k1) ∧ ti.dispatch_vector tables t = ok w ∧ w.val = v

/-- In `O`, or `SelF`. -/
def SelO (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (kfin : K) (O : Nat → Prop) (v : Nat) : Prop :=
  O v ∨ SelF ki ai ti tables kfin v

theorem NoPd.mono {S S' : Nat → Prop} {hw hw' : A} (hm : ∀ v, S v → S' v)
    (h : NoPd D S pv hw' hw) : NoPd D S' pv hw' hw :=
  fun v hv hp => (h v hv hp).imp id (hm v)

/-- The side condition of an action: nothing to show unless it pends, and
then that its exception number is in `S`. -/
syntax "pf_side" : tactic
macro_rules
  | `(tactic| pf_side) => `(tactic| first
      | exact True.intro
      | assumption
      | exact Or.inl (by assumption)
      | exact Or.inr ⟨_, _, _, _, _, _, _, _, _, _, by assumption, by assumption, by assumption, rfl⟩)

/-- A call of a function already shown to keep `NoPd`. -/
syntax "pf_call" : tactic
macro_rules | `(tactic| pf_call) => `(tactic| fail "no call")

macro "pf_reg " l:ident : command =>
  `(macro_rules | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption))))

macro "pf_reg2 " l:ident : command =>
  `(macro_rules | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption))))

macro "pf_regn " l:ident : command =>
  `(macro_rules | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption))))

macro "pf_reg2n " l:ident : command =>
  `(macro_rules | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ ($l (by assumption) (by assumption) (by assumption) (by assumption))))

macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ (NoPd.apply (by assumption) (by pf_side)))
macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.copy_in (by assumption))))
macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_ (NoPd.of_eq (PSpec.copy_out (by assumption))))

/-- Closes `NoPd D S pv hw' hw` after `peel`. -/
syntax "pf_close" : tactic
macro_rules
  | `(tactic| pf_close) => `(tactic| repeat (first
      | exact NoPd.refl _ _ _ _
      | assumption
      | pf_call
      | dsimp only))

macro "pf_core " h:ident : tactic => `(tactic| (all_goals first
    | (pf_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (pf_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (pf_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (pf_close; done))))))

variable {tables : T}
  (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
include hint
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_pf [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  pf_core h

pf_reg arm_compare_pf

theorem rearm_compare_pf [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  pf_core h

pf_reg rearm_compare_pf

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_pf [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  pf_core h

pf_reg dma_stop_channel_pf

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_pf [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  pf_core h

pf_reg dma_clear_channel_pf

theorem dma_stop_partition_loop_pf [PSpec ai pv] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => NoPd D S pv x.1 hw) (fun r => NoPd D S pv r hw) ?_ ?_ _ hw' (NoPd.refl _ _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pf_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    pf_core hb

pf_reg dma_stop_partition_loop_pf

theorem dma_stop_partition_pf [PSpec ai pv] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  pf_core h

pf_reg dma_stop_partition_pf

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_pf [PSpec ai pv] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => NoPd D S pv x.1 hw) (fun r => NoPd D S pv r hw) ?_ ?_ _ hw' (NoPd.refl _ _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pf_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    pf_core hb

pf_reg apply_core_loop0_pf

theorem apply_core_loop1_pf [PSpec ai pv] {k k' : K} {hw hw' : A}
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
    pf_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    pf_core hb

pf_reg apply_core_loop1_pf

/-- **`apply_core` pends the vector of the Task `settle` answered, and no
other**: a number it pends is in `SelF` of the Kernel state it returns. -/
theorem apply_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  have h0 := h
  unfold arch.cm4.entry.apply_core at h
  peel h
  pf_core h

pf_reg apply_core_pf

/-! ## The supervisor call's path -/

theorem dma_request_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  pf_core h

pf_reg dma_request_core_pf

theorem dma_disarm_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  pf_core h

pf_reg dma_disarm_core_pf

theorem dma_write_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  pf_core h

pf_reg dma_write_core_pf

theorem raise_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  pf_core h

pf_reg raise_core_pf

theorem copy_in_checked_pf [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  peel h
  pf_core h

pf_reg copy_in_checked_pf

theorem copy_out_checked_pf [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  peel h
  pf_core h

pf_reg copy_out_checked_pf

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  pf_core h

pf_reg endpoint_send_core_pf

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  pf_core h

pf_reg endpoint_recv_core_pf

set_option maxHeartbeats 8000000 in
theorem svc_service_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  pf_core h

pf_reg svc_service_core_pf

set_option maxHeartbeats 8000000 in
/-- **A supervisor call does not touch PRIMASK and does not feed the
watchdog** (R40.6: the call runs at the Kernel level, not under
PRIMASK): from its core's call to its return PRIMASK is as it was and no
action has cleared it. -/
theorem svc_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  pf_core h

pf_reg svc_core_pf

/-! ## The other cores -/

theorem svc_of_ended_job_core_pf [PSpec ai pv] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  pf_core h

pf_reg svc_of_ended_job_core_pf

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_pf {ofj : U8} [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  pf_core h

pf_reg stack_violation_core_pf

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (hSn : O n.val) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  pf_core h

pf_regn dispatch_job_core_pf

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (her : (exc_return &&& 8#u32) ≠ 0#u32)
    (hSn : O n.val) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pf_core h

pf_reg2n dispatch_vector_core_pf

set_option maxHeartbeats 8000000 in
theorem intake_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s')) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  pf_core h

pf_reg intake_core_pf

set_option maxHeartbeats 8000000 in
theorem unbound_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  pf_core h

pf_reg unbound_core_pf

/-- `v` was pended by an `apply_core` whose Kernel state then took a
HardFault attributed to the Kernel, before the `apply_core` that returned
`kfin` (the fault paths of the unwind). -/
def SelH (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (kfin : K) (v : Nat) : Prop :=
  ∃ (km k2 : K) (hw hw' : A) (s s' : arch.cm4.plan.ArchState) (sf : Bool),
    SelF ki ai ti tables km v ∧ ki.fault km logic.log.EV_HARDFAULT true = ok k2 ∧
    arch.cm4.entry.apply_core ki ai ti k2 hw tables s = ok (sf, kfin, hw', s')

theorem apply_core_pfh [PSpec ai pv] {k km k2 kfin : K} {hw hw' hwx hwy : A}
    {s s' sx sy : arch.cm4.plan.ArchState} {sf sf2 : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (sf, km, hw', s'))
    (hf : ki.fault km logic.log.EV_HARDFAULT true = ok k2)
    (h2 : arch.cm4.entry.apply_core ki ai ti k2 hwx tables sx = ok (sf2, kfin, hwy, sy)) :
    NoPd D (SelO ki ai ti tables kfin (fun v => O v ∨ SelH ki ai ti tables kfin v)) pv hw' hw := by
  have h1 := apply_core_pf (D := D) (pv := pv) (O := fun _ => False) hint h
  refine NoPd.mono (fun v hv => ?_) h1
  rcases hv with h0 | h0
  · exact h0.elim
  · exact Or.inl (Or.inr ⟨km, k2, hwx, hwy, sx, sy, sf2, h0, hf, h2⟩)

macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_
      (apply_core_pfh (by assumption) (by assumption) (by assumption) (by assumption)))

set_option maxHeartbeats 16000000 in
/-- **The unwind.** Beside `SelO`: on its fault paths a selection is
pended, the Kernel takes a HardFault attributed to itself, and a second
`apply_core` returns the Kernel state (`SelH`); those paths end in the
safe state. -/
theorem epilogue_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    NoPd D (SelO ki ai ti tables k' (fun v => O v ∨ SelH ki ai ti tables k' v)) pv hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  pf_core h

pf_reg epilogue_core_pf

set_option maxHeartbeats 8000000 in
theorem fault_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  pf_core h

pf_reg fault_core_pf


set_option maxHeartbeats 16000000 in
/-- The dispatch of a vector, whatever the entry was taken from: it pends
nothing outside `S`. -/
theorem dispatch_vector_core_pf_any [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s'))
    (hSn : O n.val) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pf_core h

pf_regn dispatch_vector_core_pf_any

set_option maxHeartbeats 16000000 in
theorem timer_core_pf [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  pf_core h

pf_reg timer_core_pf

set_option maxHeartbeats 32000000 in
/-- **An interrupt entry taken from Handler mode sets the pending bit of no number
in `D` outside `S`.** -/
theorem irq_entry_core_nested_pf [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s'))
    (hSn : O (UScalar.cast .U16 (ipsr &&& 511#u32)).val) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | (pf_close; done)


/-! ## The interrupt entry taken from Thread mode -/

/-- **The loop of an interrupt entry taken from Thread mode pends only
recorded vectors.** -/
theorem irq_entry_core_loop_pf [PSpec ai pv] {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s 0#usize = ok (hw', s'))
    (hO : ∀ v, Dfd s v → S v) : NoPd D S pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _
    (fun x => x.2.2.val ≤ 8 ∧
      (∀ j, x.2.2.val ≤ j → j < 8 → x.2.1.deferred.val[j]! = s.deferred.val[j]!) ∧
      NoPd D S pv x.1 hw)
    (fun r => NoPd D S pv r.1 hw)
    ?_ ?_ (hw, s, 0#usize) (hw', s')
    ⟨by scalar_tac, fun _ _ _ => rfl, NoPd.refl _ _ _ _⟩ h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ ⟨h8, h2, h3⟩ hb
    dsimp only at h8 h2 h3 hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    · rename_i hlt v hv hne hwa he a ha hp hc
      obtain ⟨_, hv⟩ := index_ok hv
      obtain ⟨hlen, rfl⟩ := update_ok ha
      have hc := usize_add_ok hc
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at hc
      have hcl : c.val < 8 := by scalar_tac
      have hvn : v.val ≠ 0 := by
        intro e
        have e0 : v = 0#u16 := by scalar_tac
        rw [e0] at hne
        simp at hne
      have hsv : S v.val := by
        apply hO
        refine ⟨hvn, c.val, hcl, ?_⟩
        rw [← h2 c.val (Nat.le_refl _) hcl, ← hv]
      refine ⟨by omega, fun j hj1 hj2 => ?_, ?_⟩
      · rw [get_set _ _ _ _ hlen, if_neg (by omega)]
        exact h2 j (by omega) hj2
      · exact (h3.trans (NoPd.apply he True.intro)).trans (NoPd.apply hp hsv)
    · rename_i hlt v hv hne hc
      have hc := usize_add_ok hc
      have h1 : (1#usize).val = 1 := rfl
      rw [h1] at hc
      have hcl : c.val < 8 := by scalar_tac
      exact ⟨by omega, fun j hj1 hj2 => h2 j (by omega) hj2, h3⟩
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ ⟨h8, h2, h3⟩ hb
    dsimp only at h8 h2 h3 hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    exact h3

macro_rules
  | `(tactic| pf_call) => `(tactic| refine NoPd.trans ?_
      (NoPd.mono (fun _ => Or.inl)
        (irq_entry_core_loop_pf (by assumption) (by assumption) (by assumption))))

set_option maxHeartbeats 64000000 in
/-- **An interrupt entry taken from Thread mode sets the pending bit of no
number in `D` but a recorded vector's, its own, and the vector of the
Task `settle` answered in the `apply_core` that returns its Kernel
state.** -/
theorem irq_entry_core_thread_pf [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s'))
    (hSn : O (UScalar.cast .U16 (ipsr &&& 511#u32)).val)
    (hdf : ∀ v, Dfd s v → O v) : NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       apply ‹¬(er &&& 8#u32 != 0#u32) = true›
       simp [her])
    | (pf_close; done)

end P18
