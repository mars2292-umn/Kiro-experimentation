import Sched.HwKeep
import Sched.LevelsVectors
open Aeneas Aeneas.Std Result

/-! # No entry core writes a line's priority (2026-12-03)

`Sched/LevelsVectors.lean` proves `Nv.VectorsOk` of the group priorities
the hardware holds at the boot's return (`groupOf`). That the controller
arbitrates by those priorities for the rest of the execution was by
reading: no entry core applies `SetPriority`. Here it is proven of the
extracted entry code, on the reading `HV2` of the hardware trait's
contract `HSpec2`:

- `PrK h2 hw' hw`: the priority of every line is in `hw'` what it was in
  `hw`.
- The `_prk` family: every function of the entry code that returns the
  hardware keeps every line's priority; so the five entry cores and the
  start (`svc_core_prk`, `irq_entry_core_prk`, `epilogue_core_prk`,
  `fault_core_prk`, `start_core_prk`). Written from the text of
  `Sched/HwKeep.lean` by a script (`Keeps ai P` for `HSpec2 ai h2`, and
  the side condition that an applied action is no `SetPriority`).
- `groupOf_kept`, `vectors_ok_kept`: `groupOf` and `Nv.VectorsOk` carried
  across such a step.

For any implementor of the three traits. No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {h2 : A → HV2}

/-- An action that writes no line's priority. -/
def NoSpAct : arch.cm4.entry.Action → Prop
  | .SetPriority _ _ => False
  | _ => True

/-- From `hw` to `hw'` no line's priority changed. -/
def PrK (h2 : A → HV2) (hw' hw : A) : Prop := (h2 hw').prio = (h2 hw).prio

theorem PrK.refl (h2 : A → HV2) (hw : A) : PrK h2 hw hw := rfl

theorem PrK.trans {a b c : A} (h1 : PrK h2 b a) (h : PrK h2 c b) : PrK h2 c a :=
  Eq.trans h h1

theorem PrK.of_eq {hw hw' : A} (h : h2 hw' = h2 hw) : PrK h2 hw' hw := by
  unfold PrK; rw [h]

theorem PrK.apply [HSpec2 ai h2] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (hq : NoSpAct act) : PrK h2 hw' hw := by
  have e := HSpec2.apply (h2 := h2) h
  unfold PrK
  rw [e]
  cases act <;> first | rfl | exact absurd hq (by simp [NoSpAct])

/-- A call of a function already shown to keep the priorities. -/
syntax "prk_call" : tactic
macro_rules | `(tactic| prk_call) => `(tactic| fail "no call")

macro "prk_reg " l:ident : command =>
  `(macro_rules | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ ($l (by assumption))))

macro_rules
  | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ (PrK.apply (by assumption) (by exact True.intro)))
macro_rules
  | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ (PrK.of_eq (HSpec2.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ (PrK.of_eq (HSpec2.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ (PrK.of_eq (HSpec2.copy_in (by assumption))))
macro_rules
  | `(tactic| prk_call) => `(tactic| refine PrK.trans ?_ (PrK.of_eq (HSpec2.copy_out (by assumption))))

/-- Closes `PrK h2 hw' hw` after `peel`. -/
syntax "prk_close" : tactic
macro_rules
  | `(tactic| prk_close) => `(tactic| repeat (first
      | exact PrK.refl _ _
      | assumption
      | prk_call
      | dsimp only))

macro "prk_core " h:ident : tactic => `(tactic| (all_goals first
    | (prk_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (prk_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (prk_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (prk_close; done))))))

variable {tables : T}
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_prk [HSpec2 ai h2] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  prk_core h

prk_reg arm_compare_prk

theorem rearm_compare_prk [HSpec2 ai h2] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  prk_core h

prk_reg rearm_compare_prk

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_prk [HSpec2 ai h2] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  prk_core h

prk_reg dma_stop_channel_prk

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_prk [HSpec2 ai h2] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  prk_core h

prk_reg dma_clear_channel_prk

theorem dma_stop_partition_loop_prk [HSpec2 ai h2] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => PrK h2 x.1 hw) (fun r => PrK h2 r hw) ?_ ?_ _ hw' (PrK.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    prk_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    prk_core hb

prk_reg dma_stop_partition_loop_prk

theorem dma_stop_partition_prk [HSpec2 ai h2] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  prk_core h

prk_reg dma_stop_partition_prk

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_prk [HSpec2 ai h2] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => PrK h2 x.1 hw) (fun r => PrK h2 r hw) ?_ ?_ _ hw' (PrK.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    prk_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    prk_core hb

prk_reg apply_core_loop0_prk

theorem apply_core_loop1_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    PrK h2 hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => PrK h2 x.2.1 hw) (fun r => PrK h2 r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (PrK.refl _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    prk_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    prk_core hb

prk_reg apply_core_loop1_prk

theorem apply_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    PrK h2 hw' hw := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  prk_core h

prk_reg apply_core_prk

/-! ## The supervisor call's path -/

theorem dma_request_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  prk_core h

prk_reg dma_request_core_prk

theorem dma_disarm_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  prk_core h

prk_reg dma_disarm_core_prk

theorem dma_write_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  prk_core h

prk_reg dma_write_core_prk

theorem raise_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  prk_core h

prk_reg raise_core_prk

theorem copy_in_checked_prk [HSpec2 ai h2] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    PrK h2 hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  prk_core h

prk_reg copy_in_checked_prk

theorem copy_out_checked_prk [HSpec2 ai h2] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    PrK h2 hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  prk_core h

prk_reg copy_out_checked_prk

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  prk_core h

prk_reg endpoint_send_core_prk

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  prk_core h

prk_reg endpoint_recv_core_prk

set_option maxHeartbeats 8000000 in
theorem svc_service_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  prk_core h

prk_reg svc_service_core_prk

set_option maxHeartbeats 8000000 in
theorem svc_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    PrK h2 hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  prk_core h

prk_reg svc_core_prk

/-! ## The other cores -/

theorem svc_of_ended_job_core_prk [HSpec2 ai h2] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : PrK h2 hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  prk_core h

prk_reg svc_of_ended_job_core_prk

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_prk {ofj : U8} [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  prk_core h

prk_reg stack_violation_core_prk

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  prk_core h

prk_reg dispatch_job_core_prk

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  prk_core h

prk_reg dispatch_vector_core_prk

set_option maxHeartbeats 8000000 in
theorem intake_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  prk_core h

prk_reg intake_core_prk

set_option maxHeartbeats 8000000 in
theorem unbound_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  prk_core h

prk_reg unbound_core_prk

theorem irq_entry_core_loop_prk [HSpec2 ai h2] {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => PrK h2 x.1 hw) (fun r => PrK h2 r.1 hw) ?_ ?_ _ (hw', s')
    (PrK.refl _ _) h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    prk_core hb
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    prk_core hb

prk_reg irq_entry_core_loop_prk

set_option maxHeartbeats 16000000 in
theorem epilogue_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  prk_core h

prk_reg epilogue_core_prk

set_option maxHeartbeats 8000000 in
theorem fault_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  prk_core h

prk_reg fault_core_prk

/-! ## The time base's entry, the interrupt entry and the start -/

theorem timer_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  prk_core h

prk_reg timer_core_prk

set_option maxHeartbeats 16000000 in
/-- **An interrupt entry writes no line's priority**, whatever it was taken from. -/
theorem irq_entry_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  prk_core h

set_option maxHeartbeats 8000000 in
/-- **The start writes no line's priority.** -/
theorem start_core_prk [HSpec2 ai h2] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (x, k', hw', s')) : PrK h2 hw' hw := by
  unfold arch.cm4.entry.start_core at h
  peel h
  prk_core h

/-! ## The group priorities and `VectorsOk` carried across an entry -/

/-- The group priorities are those before a step that writes no line's
priority. -/
theorem groupOf_kept {hw hw' : A} (h : PrK h2 hw' hw) : groupOf h2 hw' = groupOf h2 hw := by
  funext n
  unfold groupOf
  rw [h]

/-- **`VectorsOk` of the group priorities the hardware holds is kept by
every step that writes no line's priority.** -/
theorem vectors_ok_kept {NT NR NP : Usize} {cfg : logic.Config NT NR NP} {vector : Nat → Nat}
    {hw hw' : A} (h : PrK h2 hw' hw) (hv : Nv.VectorsOk cfg vector (groupOf h2 hw)) :
    Nv.VectorsOk cfg vector (groupOf h2 hw') := by
  rw [groupOf_kept h]; exact hv

end P18
