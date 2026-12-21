import Sched.PendModel
import Sched.DispatchTask
open Aeneas Aeneas.Std Result

/-! # What every method of the hardware trait keeps, every entry core keeps (2026-12-02)

A statement about the hardware that each method of `KernelArch` keeps
whatever its arguments (`Keeps ai P`: `apply` for every action, and the
four other methods that return the hardware) is kept by every function of
the entry code that returns the hardware, and so by the five entry cores
and the start: **if the core returns and `P` held of the hardware it was
called on, `P` holds of the hardware it returns** (`svc_core_hkp`,
`irq_entry_core_hkp`, `epilogue_core_hkp`, `fault_core_hkp`,
`start_core_hkp`; one `_hkp` theorem per function on their paths). For any
implementor of the three traits; nothing is asked of the Kernel or the
tables. The use is `Sched/NeverDisabled.lean`: the system handlers'
priorities and enables in the register file (A3, A8).

The theorems on the paths of the supervisor call, the interrupt entry,
the unwind and the fault entry are those of `Sched/PendCores.lean` with
`PK D pv` replaced by `HKp P` and the side conditions dropped (written
from them by a script, then the interrupt entry and the start by hand).
No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- `P` is kept by every method of the hardware trait that returns the
hardware. -/
class Keeps (ai : arch.cm4.entry.KernelArch A) (P : A → Prop) : Prop where
  apply : ∀ {hw act hw'}, ai.apply hw act = ok hw' → P hw → P hw'
  svc_clear_pending : ∀ {hw hw'}, ai.svc_clear_pending hw = ok hw' → P hw → P hw'
  stacking_fault_discard : ∀ {hw hw'}, ai.stacking_fault_discard hw = ok hw' → P hw → P hw'
  copy_in : ∀ {hw a b c x hw'}, ai.copy_in hw a b c = ok (x, hw') → P hw → P hw'
  copy_out : ∀ {hw a b c x hw'}, ai.copy_out hw a b c = ok (x, hw') → P hw → P hw'

/-- From `hw` to `hw'`, `P` was kept. -/
def HKp (P : A → Prop) (hw' hw : A) : Prop := P hw → P hw'

variable {P : A → Prop}

theorem HKp.refl (P : A → Prop) (hw : A) : HKp P hw hw := id

theorem HKp.trans {a b c : A} (h1 : HKp P b a) (h2 : HKp P c b) : HKp P c a := fun h => h2 (h1 h)

/-- A call of a function already shown to keep `P`. -/
syntax "hkp_call" : tactic
macro_rules | `(tactic| hkp_call) => `(tactic| fail "no call")

macro "hkp_reg " l:ident : command =>
  `(macro_rules | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ ($l (by assumption))))

macro_rules
  | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ (Keeps.apply (by assumption)))
macro_rules
  | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ (Keeps.svc_clear_pending (by assumption)))
macro_rules
  | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ (Keeps.stacking_fault_discard (by assumption)))
macro_rules
  | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ (Keeps.copy_in (by assumption)))
macro_rules
  | `(tactic| hkp_call) => `(tactic| refine HKp.trans ?_ (Keeps.copy_out (by assumption)))

/-- Closes `HKp P hw' hw` after `peel`. -/
syntax "hkp_close" : tactic
macro_rules
  | `(tactic| hkp_close) => `(tactic| repeat (first
      | exact HKp.refl _ _
      | assumption
      | hkp_call
      | dsimp only))

macro "hkp_core " h:ident : tactic => `(tactic| (all_goals first
    | (hkp_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (hkp_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (hkp_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (hkp_close; done))))))

variable {tables : T}
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_hkp [Keeps ai P] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  hkp_core h

hkp_reg arm_compare_hkp

theorem rearm_compare_hkp [Keeps ai P] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  hkp_core h

hkp_reg rearm_compare_hkp

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_hkp [Keeps ai P] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  hkp_core h

hkp_reg dma_stop_channel_hkp

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_hkp [Keeps ai P] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  hkp_core h

hkp_reg dma_clear_channel_hkp

theorem dma_stop_partition_loop_hkp [Keeps ai P] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => HKp P x.1 hw) (fun r => HKp P r hw) ?_ ?_ _ hw' (HKp.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    hkp_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    hkp_core hb

hkp_reg dma_stop_partition_loop_hkp

theorem dma_stop_partition_hkp [Keeps ai P] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  hkp_core h

hkp_reg dma_stop_partition_hkp

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_hkp [Keeps ai P] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => HKp P x.1 hw) (fun r => HKp P r hw) ?_ ?_ _ hw' (HKp.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    hkp_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    hkp_core hb

hkp_reg apply_core_loop0_hkp

theorem apply_core_loop1_hkp [Keeps ai P] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    HKp P hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => HKp P x.2.1 hw) (fun r => HKp P r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (HKp.refl _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    hkp_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    hkp_core hb

hkp_reg apply_core_loop1_hkp

theorem apply_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    HKp P hw' hw := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  hkp_core h

hkp_reg apply_core_hkp

/-! ## The supervisor call's path -/

theorem dma_request_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  hkp_core h

hkp_reg dma_request_core_hkp

theorem dma_disarm_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  hkp_core h

hkp_reg dma_disarm_core_hkp

theorem dma_write_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : HKp P hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  hkp_core h

hkp_reg dma_write_core_hkp

theorem raise_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : HKp P hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  hkp_core h

hkp_reg raise_core_hkp

theorem copy_in_checked_hkp [Keeps ai P] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    HKp P hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  hkp_core h

hkp_reg copy_in_checked_hkp

theorem copy_out_checked_hkp [Keeps ai P] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    HKp P hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  hkp_core h

hkp_reg copy_out_checked_hkp

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  hkp_core h

hkp_reg endpoint_send_core_hkp

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  hkp_core h

hkp_reg endpoint_recv_core_hkp

set_option maxHeartbeats 8000000 in
theorem svc_service_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : HKp P hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  hkp_core h

hkp_reg svc_service_core_hkp

set_option maxHeartbeats 8000000 in
theorem svc_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    HKp P hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  hkp_core h

hkp_reg svc_core_hkp

/-! ## The other cores -/

theorem svc_of_ended_job_core_hkp [Keeps ai P] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  hkp_core h

hkp_reg svc_of_ended_job_core_hkp

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_hkp {ofj : U8} [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  hkp_core h

hkp_reg stack_violation_core_hkp

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  hkp_core h

hkp_reg dispatch_job_core_hkp

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  hkp_core h

hkp_reg dispatch_vector_core_hkp

set_option maxHeartbeats 8000000 in
theorem intake_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  hkp_core h

hkp_reg intake_core_hkp

set_option maxHeartbeats 8000000 in
theorem unbound_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  hkp_core h

hkp_reg unbound_core_hkp

theorem irq_entry_core_loop_hkp [Keeps ai P] {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => HKp P x.1 hw) (fun r => HKp P r.1 hw) ?_ ?_ _ (hw', s')
    (HKp.refl _ _) h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    hkp_core hb
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    hkp_core hb

hkp_reg irq_entry_core_loop_hkp

set_option maxHeartbeats 16000000 in
theorem epilogue_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  hkp_core h

hkp_reg epilogue_core_hkp

set_option maxHeartbeats 8000000 in
theorem fault_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  hkp_core h

hkp_reg fault_core_hkp

/-! ## What each core leaves pended -/

/-! ## The time base's entry, the interrupt entry and the start -/

theorem timer_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  hkp_core h

hkp_reg timer_core_hkp

set_option maxHeartbeats 16000000 in
/-- **An interrupt entry keeps `P`**, whatever it was taken from. -/
theorem irq_entry_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  hkp_core h

set_option maxHeartbeats 8000000 in
/-- **The start keeps `P`.** -/
theorem start_core_hkp [Keeps ai P] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (x, k', hw', s')) : HKp P hw' hw := by
  unfold arch.cm4.entry.start_core at h
  peel h
  hkp_core h

end P18
