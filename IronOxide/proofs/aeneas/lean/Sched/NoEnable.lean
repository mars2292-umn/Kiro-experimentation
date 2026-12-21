import Sched.Deferred
open Aeneas Aeneas.Std Result

/-! # No Kernel entry taken from Handler mode enables a dispatch vector (2026-12-02)

`Sched/PendCores.lean` proves of every function on the entry cores' paths
that it clears no pending bit and no enable bit of an exception number in
`D` (`PK`). Here the other direction for the enable bits: **no such
function sets the enable bit of a number in `D`** (`NoEn`), where `D` holds
no intake vector. The one place of the Kernel that enables a dispatch
vector after boot is the loop of an interrupt entry taken from Thread
mode, which is not on these paths.

- The `_ne` family: `PendCores.lean`'s frame lemmas for `NoEn`, generated
  from its text (`PK` for `NoEn`; the loop's lemma left out).
- `irq_entry_core_nested_ne`: an interrupt entry taken from Handler mode
  (bit 3 of the return word clear) sets no enable bit of `D`.
- `dispatch_vector_core_nested_off`, `irq_entry_core_nested_off`: a
  dispatch vector taken from Handler mode is disabled when its entry
  returns, or the record of deferred vectors was full.

No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D : Nat → Prop}

/-- An action that sets no enable bit of an exception number in `D`. -/
def NoEnAct (D : Nat → Prop) : arch.cm4.entry.Action → Prop
  | .Enable v => ¬ D v.val
  | _ => True

/-- From `hw` to `hw'` no enable bit of an exception number in `D` was
set. -/
def NoEn (D : Nat → Prop) (pv : A → PV) (hw' hw : A) : Prop :=
  ∀ v, D v → (pv hw').en v = true → (pv hw).en v = true

theorem NoEn.refl (D : Nat → Prop) (pv : A → PV) (hw : A) : NoEn D pv hw hw := fun _ _ => id

theorem NoEn.trans {a b c : A} (h1 : NoEn D pv b a) (h2 : NoEn D pv c b) : NoEn D pv c a :=
  fun v hv h => h1 v hv (h2 v hv h)

theorem NoEn.of_eq {hw hw' : A} (h : pv hw' = pv hw) : NoEn D pv hw' hw := by
  intro v _; rw [h]; exact id

theorem NoEn.apply [PSpec ai pv] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (hq : NoEnAct D act) : NoEn D pv hw' hw := by
  have e := PSpec.apply (pv := pv) h
  intro v hv
  rw [e]
  cases act <;> simp only [pstep, NoEnAct] at hq ⊢ <;> first
    | exact id
    | (intro hp
       rw [Function.update_apply] at hp
       split at hp
       · first
           | (rename_i e; exact absurd (e ▸ hv) hq)
           | cases hp
       · exact hp)

/-- The side condition of an action: nothing to show unless it clears a
bit, and then that its exception number is not in `D`. -/
syntax "ne_side" : tactic
macro_rules
  | `(tactic| ne_side) => `(tactic| first
      | exact True.intro
      | assumption
      | (show ¬ _; apply_assumption; assumption))

/-- A call of a function already shown to keep `NoEn`. -/
syntax "ne_call" : tactic
macro_rules | `(tactic| ne_call) => `(tactic| fail "no call")

macro "ne_reg " l:ident : command =>
  `(macro_rules | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ ($l (by assumption) (by assumption))))

macro "ne_reg2 " l:ident : command =>
  `(macro_rules | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ ($l (by assumption) (by assumption) (by assumption))))

macro_rules
  | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ (NoEn.apply (by assumption) (by ne_side)))
macro_rules
  | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ (NoEn.of_eq (PSpec.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ (NoEn.of_eq (PSpec.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ (NoEn.of_eq (PSpec.copy_in (by assumption))))
macro_rules
  | `(tactic| ne_call) => `(tactic| refine NoEn.trans ?_ (NoEn.of_eq (PSpec.copy_out (by assumption))))

/-- Closes `NoEn D pv hw' hw` after `peel`. -/
syntax "ne_close" : tactic
macro_rules
  | `(tactic| ne_close) => `(tactic| repeat (first
      | exact NoEn.refl _ _ _
      | assumption
      | ne_call
      | dsimp only))

macro "ne_core " h:ident : tactic => `(tactic| (all_goals first
    | (ne_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (ne_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (ne_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (ne_close; done))))))

variable {tables : T}
  (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
include hint
set_option linter.unusedSectionVars false

/-! ## The compare and the EasyDMA stop -/

theorem arm_compare_ne [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  ne_core h

ne_reg arm_compare_ne

theorem rearm_compare_ne [PSpec ai pv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  ne_core h

ne_reg rearm_compare_ne

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_ne [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  ne_core h

ne_reg dma_stop_channel_ne

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_ne [PSpec ai pv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  ne_core h

ne_reg dma_clear_channel_ne

theorem dma_stop_partition_loop_ne [PSpec ai pv] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => NoEn D pv x.1 hw) (fun r => NoEn D pv r hw) ?_ ?_ _ hw' (NoEn.refl _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    ne_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    ne_core hb

ne_reg dma_stop_partition_loop_ne

theorem dma_stop_partition_ne [PSpec ai pv] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  ne_core h

ne_reg dma_stop_partition_ne

/-! ## `apply_core`: the last steps of every entry -/

theorem apply_core_loop0_ne [PSpec ai pv] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => NoEn D pv x.1 hw) (fun r => NoEn D pv r hw) ?_ ?_ _ hw' (NoEn.refl _ _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    ne_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    ne_core hb

ne_reg apply_core_loop0_ne

theorem apply_core_loop1_ne [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => NoEn D pv x.2.1 hw) (fun r => NoEn D pv r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (NoEn.refl _ _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    ne_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    ne_core hb

ne_reg apply_core_loop1_ne

/-- **`apply_core` neither touches PRIMASK nor feeds the watchdog.** -/
theorem apply_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  ne_core h

ne_reg apply_core_ne

/-! ## The supervisor call's path -/

theorem dma_request_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  ne_core h

ne_reg dma_request_core_ne

theorem dma_disarm_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  ne_core h

ne_reg dma_disarm_core_ne

theorem dma_write_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  ne_core h

ne_reg dma_write_core_ne

theorem raise_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  ne_core h

ne_reg raise_core_ne

theorem copy_in_checked_ne [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  peel h
  ne_core h

ne_reg copy_in_checked_ne

theorem copy_out_checked_ne [PSpec ai pv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  peel h
  ne_core h

ne_reg copy_out_checked_ne

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  ne_core h

ne_reg endpoint_send_core_ne

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  ne_core h

ne_reg endpoint_recv_core_ne

set_option maxHeartbeats 8000000 in
theorem svc_service_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  ne_core h

ne_reg svc_service_core_ne

set_option maxHeartbeats 8000000 in
/-- **A supervisor call does not touch PRIMASK and does not feed the
watchdog** (R40.6: the call runs at the Kernel level, not under
PRIMASK): from its core's call to its return PRIMASK is as it was and no
action has cleared it. -/
theorem svc_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (x, k', hw', s', frame')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  ne_core h

ne_reg svc_core_ne

/-! ## The other cores -/

theorem svc_of_ended_job_core_ne [PSpec ai pv] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  ne_core h

ne_reg svc_of_ended_job_core_ne

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_ne {ofj : U8} [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  ne_core h

ne_reg stack_violation_core_ne

set_option maxHeartbeats 16000000 in
theorem dispatch_job_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  ne_core h

ne_reg dispatch_job_core_ne

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32} {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return = ok (x, k', hw', s'))
    (her : (exc_return &&& 8#u32) ≠ 0#u32) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  ne_core h

ne_reg2 dispatch_vector_core_ne

set_option maxHeartbeats 8000000 in
theorem intake_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp exc_return : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp exc_return = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  ne_core h

ne_reg intake_core_ne

set_option maxHeartbeats 8000000 in
theorem unbound_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  ne_core h

ne_reg unbound_core_ne

set_option maxHeartbeats 16000000 in
theorem epilogue_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  ne_core h

ne_reg epilogue_core_ne

set_option maxHeartbeats 8000000 in
theorem fault_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8} {in_kernel : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  ne_core h

ne_reg fault_core_ne


set_option maxHeartbeats 16000000 in
/-- The dispatch of a vector, whatever the entry was taken from: it
enables nothing. -/
theorem dispatch_vector_core_ne_any [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  ne_core h

ne_reg dispatch_vector_core_ne_any

set_option maxHeartbeats 16000000 in
theorem timer_core_ne [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    NoEn D pv hw' hw := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  ne_core h

ne_reg timer_core_ne

set_option maxHeartbeats 32000000 in
/-- **An interrupt entry taken from Handler mode sets no enable bit of a
number in `D`.** -/
theorem irq_entry_core_nested_ne [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (her : (er &&& 8#u32) = 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : NoEn D pv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | (ne_close; done)

set_option maxHeartbeats 16000000 in
/-- **A dispatch vector taken from Handler mode is disabled when its core
returns**, or the record of deferred vectors was full. -/
theorem dispatch_vector_core_nested_off [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s'))
    (her : (er &&& 8#u32) = 0#u32) :
    Overflow ki ai ti tables k k' safe ∨ (pv hw').en n.val = false := by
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
  have e2 := PSpec.apply (pv := pv) hdis
  right
  rw [e2]
  simp [pstep, Function.update]

omit hint in
/-- A bit that is clear stays clear where none is set. -/
theorem off_kept {hw3 hw' : A} {v : Nat} (hne : NoEn D pv hw' hw3) (hd : D v)
    (hoff : (pv hw3).en v = false) : (pv hw').en v = false := by
  cases hx : (pv hw').en v with
  | false => rfl
  | true =>
    have h2 := hne v hd hx
    rw [hoff] at h2
    cases h2

set_option maxHeartbeats 32000000 in
/-- **A dispatch vector taken from Handler mode is disabled when the
interrupt entry returns**, or the record of deferred vectors was full. -/
theorem irq_entry_core_nested_off [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool} {t : U8}
    (her : (er &&& 8#u32) = 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hd : D (vecOf ipsr).val)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) :
    Overflow ki ai ti tables k k' safe ∨ (pv hw').en (vecOf ipsr).val = false := by
  unfold vecOf at hb hd ⊢
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals try simp only [Bool.not_eq_true] at *
  all_goals try subst_vars
  all_goals first
    | (exfalso
       have hc := ‹(er &&& 8#u32 != 0#u32) = true›
       rw [her] at hc
       exact absurd hc (by decide))
    | (exfalso
       have hx := ok_inj (hb.symm.trans ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Intake _ _)›)
       exact arch.cm4.entry.Binding.noConfusion hx)
    | (exfalso
       have hx := ok_inj (hb.symm.trans ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Kernel›)
       exact arch.cm4.entry.Binding.noConfusion hx)
    | (exfalso
       have hx := ok_inj (hb.symm.trans ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Unbound›)
       exact arch.cm4.entry.Binding.noConfusion hx)
    | (rcases dispatch_vector_core_nested_off hint (pv := pv) (by assumption) her with ho | hoff
       · exact Or.inl ho
       · exact Or.inr (off_kept (by ne_close) hd hoff))

end P18
