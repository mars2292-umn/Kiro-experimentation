import Sched.HoldSpec
import Sched.PendCores
import Sched.NoPendLast
open Aeneas Aeneas.Std Result

/-! # The compare when a Kernel entry's core returns (2026-12-16)

`Sched/HoldSpec.lean` proves what the last step of an entry does to the
time base's compare. This file proves what the core before it left there,
over `cv` and `CSpec` (the compare as the Kernel's actions step it), in
the manner of `Sched/PendCores.lean` for the pending bits.

- The frame, one `_ck` theorem per function that arms nothing: the compare
  is as it was.
- `apply_core_covers`: **`apply_core` of the linked Kernel leaves the
  compare armed for the earliest armed slot of the Kernel state it
  returns** (`CoversAll`).
- `svc_core_cmp`, `fault_core_lc`, `epilogue_core_cmp`, `irq_thread_cmp`:
  **a core either leaves the compare armed for the earliest slot of the
  state it returns, or leaves both the slots and the compare as they
  were.** For an interrupt entry of a dispatch vector that dispatched
  nothing nothing is said: the last step arms the compare for it
  (`hold_core`, `rearm`).

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

section generic
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {cv : A → Option Nat}

/-- The compare is as it was. -/
def CvK (cv : A → Option Nat) (hw' hw : A) : Prop := cv hw' = cv hw

theorem CvK.refl (cv : A → Option Nat) (hw : A) : CvK cv hw hw := rfl

theorem CvK.trans {a b c : A} (h1 : CvK cv b a) (h2 : CvK cv c b) : CvK cv c a := Eq.trans h2 h1

theorem CvK.of_eq {hw hw' : A} (h : cv hw' = cv hw) : CvK cv hw' hw := h

/-- An action that does not write the compare. -/
def NoCmp : arch.cm4.entry.Action → Prop
  | .ArmCompare _ => False
  | .RearmCompare _ => False
  | .CancelCompare => False
  | _ => True

theorem CvK.apply [CSpec ai cv] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (hq : NoCmp act) : CvK cv hw' hw := by
  unfold CvK
  rw [CSpec.apply (cv := cv) h]
  cases act <;> first
    | rfl
    | exact absurd hq (by simp [NoCmp])

/-- A call of a function already shown to keep `CvK`. -/
syntax "ck_call" : tactic
macro_rules | `(tactic| ck_call) => `(tactic| fail "no call")

macro "ck_reg " l:ident : command =>
  `(macro_rules | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ ($l (by assumption))))

macro_rules
  | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ (CvK.apply (by assumption) (by exact True.intro)))
macro_rules
  | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ (CvK.of_eq (CSpec.svc_clear_pending (by assumption))))
macro_rules
  | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ (CvK.of_eq (CSpec.stacking_fault_discard (by assumption))))
macro_rules
  | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ (CvK.of_eq (CSpec.copy_in (by assumption))))
macro_rules
  | `(tactic| ck_call) => `(tactic| refine CvK.trans ?_ (CvK.of_eq (CSpec.copy_out (by assumption))))

/-- Closes `CvK cv hw' hw` after `peel`. -/
syntax "ck_close" : tactic
macro_rules
  | `(tactic| ck_close) => `(tactic| repeat (first
      | exact CvK.refl _ _
      | assumption
      | ck_call
      | dsimp only))

macro "ck_core " h:ident : tactic => `(tactic| (all_goals first
    | (ck_close; done)
    | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
        | (ck_close; done)
        | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;> first
            | (ck_close; done)
            | (rcases ite_cases $h:ident with ⟨_, $h:ident⟩ | ⟨_, $h:ident⟩ <;> peel $h:ident <;>
                (ck_close; done))))))

variable {tables : T}
set_option linter.unusedSectionVars false

/-! ## The frame -/

/-- The stop requests of one channel (2026-12-21: its own function). -/
theorem dma_stop_channel_ck [CSpec ai cv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_stop_channel ai hw d = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_stop_channel at h
  peel h
  ck_core h

ck_reg dma_stop_channel_ck

/-- The disarm of one channel (2026-12-21; R17.5). -/
theorem dma_clear_channel_ck [CSpec ai cv] {hw hw' : A} {d : arch.cm4.plan.DmaCfg}
    (h : arch.cm4.entry.dma_clear_channel ai hw d = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_clear_channel at h
  peel h
  ck_core h

ck_reg dma_clear_channel_ck

theorem dma_stop_partition_loop_ck [CSpec ai cv] {hw hw' : A} {p : U8} {n i : Usize}
    (h : arch.cm4.entry.dma_stop_partition_loop ai ti hw tables p n i = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition_loop at h
  refine loop_inv _ (fun x => CvK cv x.1 hw) (fun r => CvK cv r hw) ?_ ?_ _ hw' (CvK.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    ck_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.dma_stop_partition_loop.body at hb
    peel hb
    ck_core hb

ck_reg dma_stop_partition_loop_ck

theorem dma_stop_partition_ck [CSpec ai cv] {hw hw' : A} {p : U8}
    (h : arch.cm4.entry.dma_stop_partition ai ti hw tables p = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_stop_partition at h
  peel h
  ck_core h

ck_reg dma_stop_partition_ck

theorem apply_core_loop0_ck [CSpec ai cv] {k : K} {hw hw' : A} {n t : Usize}
    (h : arch.cm4.entry.apply_core_loop0 ki ai ti k hw tables n t = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop0 at h
  refine loop_inv _ (fun x => CvK cv x.1 hw) (fun r => CvK cv r hw) ?_ ?_ _ hw' (CvK.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    ck_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop0.body at hb
    peel hb
    ck_core hb

ck_reg apply_core_loop0_ck

theorem apply_core_loop1_ck [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables s np p = ok (k', hw', s')) :
    CvK cv hw' hw := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => CvK cv x.2.1 hw) (fun r => CvK cv r.2.1 hw) ?_ ?_ _ (k', hw', s')
    (CvK.refl _ _) h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    ck_core hb
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb
    peel hb
    ck_core hb

ck_reg apply_core_loop1_ck

theorem dma_request_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {i : Usize} {ptr len : U32} {b : Bool}
    (h : arch.cm4.entry.dma_request_core ki ai ti k hw tables i ptr len = ok (b, k', hw')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_request_core at h
  peel h
  ck_core h

ck_reg dma_request_core_ck

theorem dma_disarm_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.dma_disarm_core ki ai ti k hw tables i = ok (b, k', hw')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_disarm_core at h
  peel h
  ck_core h

ck_reg dma_disarm_core_ck

theorem dma_write_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {i : Usize} {offset value : U32} {b : Bool}
    (h : arch.cm4.entry.dma_write_core ki ai ti k hw tables i offset value = ok (b, k', hw')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.dma_write_core at h
  peel h
  ck_core h

ck_reg dma_write_core_ck

theorem raise_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {i : Usize} {b : Bool}
    (h : arch.cm4.entry.raise_core ki ai ti k hw tables i = ok (b, k', hw')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.raise_core at h
  peel h
  ck_core h

ck_reg raise_core_ck

theorem copy_in_checked_ck [CSpec ai cv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_in_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    CvK cv hw' hw := by
  unfold arch.cm4.entry.copy_in_checked at h
  peel h
  ck_core h

ck_reg copy_in_checked_ck

theorem copy_out_checked_ck [CSpec ai cv] {k : K} {hw hw' : A}
    {g : verus_builtin.Ghost verus_builtin.int} {dst src len x : U32}
    (h : arch.cm4.entry.copy_out_checked ki ai ti k hw tables g dst src len = ok (x, hw')) :
    CvK cv hw' hw := by
  unfold arch.cm4.entry.copy_out_checked at h
  peel h
  ck_core h

ck_reg copy_out_checked_ck

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len x : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  ck_core h

ck_reg endpoint_send_core_ck

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_ck [CSpec ai cv] {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {arg ptr len : U32} {x : U32 × verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len = ok (x, k', hw', s')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  ck_core h

ck_reg endpoint_recv_core_ck

theorem svc_of_ended_job_core_ck [CSpec ai cv] {k : K} {hw hw' : A} {d : Usize}
    (h : arch.cm4.entry.svc_of_ended_job_core ki ai k hw d = ok hw') : CvK cv hw' hw := by
  unfold arch.cm4.entry.svc_of_ended_job_core at h
  peel h
  ck_core h

ck_reg svc_of_ended_job_core_ck

theorem irq_entry_core_loop_ck [CSpec ai cv] {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) : CvK cv hw' hw := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => CvK cv x.1 hw) (fun r => CvK cv r.1 hw) ?_ ?_ _ (hw', s')
    (CvK.refl _ _) h
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    ck_core hb
  · rintro ⟨hw1, st, c⟩ ⟨hw2, st'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    ck_core hb

ck_reg irq_entry_core_loop_ck

/-! ## Which `apply_core` was the last -/

/-- The Kernel state `k'` is the one a call of `apply_core` returned, and
the compare is as that call left it. -/
def LastApplyC (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (cv : A → Option Nat) (tables : T) (k' : K) (hw' : A) : Prop :=
  ∃ (ka : K) (hwa hwb : A) (sa sb : arch.cm4.plan.ArchState) (safe : Bool),
    arch.cm4.entry.apply_core ki ai ti ka hwa tables sa = ok (safe, k', hwb, sb) ∧ CvK cv hw' hwb

theorem LastApplyC.frame {k' : K} {hw1 hw' : A} (h : LastApplyC ki ai ti cv tables k' hw1)
    (hp : CvK cv hw' hw1) : LastApplyC ki ai ti cv tables k' hw' := by
  obtain ⟨ka, hwa, hwb, sa, sb, sf, ha, hk⟩ := h
  exact ⟨ka, hwa, hwb, sa, sb, sf, ha, hk.trans hp⟩

/-- Closes `LastApplyC` from the call of `apply_core` that returned the
final Kernel state. -/
macro "lc_here" : tactic =>
  `(tactic| exact ⟨_, _, _, _, _, _, by assumption, by ck_close⟩)

theorem fault_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {kind : U8} {ink : Bool} {x : U32 × Bool}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind ink = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  all_goals lc_here

theorem stack_violation_core_lc {ofj : U8} [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  all_goals lc_here

theorem timer_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals lc_here

theorem intake_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {task partition : U8} {psp er : U32} {x : U32 × Bool}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp er = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  all_goals lc_here

theorem unbound_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {x : U32 × Bool}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  all_goals lc_here

/-- The compare is armed for the earliest instant `next_compare` gives of
the Kernel state `k'`. -/
def Covered (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (cv : A → Option Nat) (k' : K) (hw' : A) : Prop :=
  ∀ a, ki.next_compare k' = ok (some a) → ∃ c, cv hw' = some c ∧ CmpFor ai a.val c

theorem Covered.frame {k' : K} {hw1 hw' : A} (h : Covered ki ai cv k' hw1) (hp : CvK cv hw' hw1) :
    Covered ki ai cv k' hw' := by
  intro a ha
  rw [show cv hw' = cv hw1 from hp]
  exact h a ha

theorem covered_some [CSpec ai cv] {k' : K} {hw hw1 hw' : A} {a : U64}
    (hn : ki.next_compare k' = ok (some a)) (h : arch.cm4.entry.arm_compare ai hw a = ok hw1)
    (hp : CvK cv hw' hw1) : Covered ki ai cv k' hw' := by
  refine Covered.frame (fun b hb => ?_) hp
  rw [hn] at hb
  cases ok_inj hb
  exact arm_compare_cmp h

theorem covered_rearm [CSpec ai cv] {k' : K} {hw hw1 hw' : A} {a : U64}
    (hn : ki.next_compare k' = ok (some a)) (h : arch.cm4.entry.rearm_compare ai hw a = ok hw1)
    (hp : CvK cv hw' hw1) : Covered ki ai cv k' hw' := by
  refine Covered.frame (fun b hb => ?_) hp
  rw [hn] at hb
  cases ok_inj hb
  exact rearm_compare_cmp h

theorem covered_none {k' : K} {hw' : A} (hn : ki.next_compare k' = ok none) :
    Covered ki ai cv k' hw' := by
  intro b hb
  rw [hn] at hb
  cases ok_inj hb

set_option maxHeartbeats 16000000 in
/-- A dispatch entry that started a Job arms the compare for the earliest
event of the state it returns. -/
theorem dispatch_job_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er
      = ok (x, k', hw', s')) :
    LastApplyC ki ai ti cv tables k' hw' ∨ Covered ki ai cv k' hw' := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals first
    | (left; lc_here)
    | exact Or.inr (covered_some (by assumption) (by assumption) (by ck_close))
    | exact Or.inr (covered_none (by assumption))

set_option maxHeartbeats 16000000 in
theorem dispatch_vector_core_lc [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok ((plan, safe), k', hw', s')) (hp : plan.psp ≠ 0#u32) :
    LastApplyC ki ai ti cv tables k' hw' ∨ Covered ki ai cv k' hw' := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact absurd rfl hp
    | exact dispatch_job_core_lc (by assumption)

/-- What the core of an entry leaves of the compare: armed for the earliest
event of the state it returns, or as it was with the Kernel as it was. -/
def CmpRes (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (cv : A → Option Nat) (tables : T)
    (k : K) (hw : A) (k' : K) (hw' : A) : Prop :=
  LastApplyC ki ai ti cv tables k' hw' ∨ Covered ki ai cv k' hw' ∨ (k' = k ∧ CvK cv hw' hw)

theorem CmpRes.pre {k k' : K} {hw hw1 hw' : A} (h : CmpRes ki ai ti cv tables k hw1 k' hw')
    (hp : CvK cv hw1 hw) : CmpRes ki ai ti cv tables k hw k' hw' := by
  rcases h with h | h | ⟨e, h⟩
  · exact Or.inl h
  · exact Or.inr (Or.inl h)
  · exact Or.inr (Or.inr ⟨e, hp.trans h⟩)

set_option maxHeartbeats 16000000 in
/-- **An interrupt entry taken from Thread mode**, but for one of a
dispatch vector that dispatched nothing. -/
theorem irq_thread_cmp [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s'))
    (hp : plan.psp ≠ 0#u32 ∨
      ∀ t, ti.binding tables (vecOf ipsr) ≠ ok (arch.cm4.entry.Binding.Dispatch t)) :
    CmpRes ki ai ti cv tables k hw k' hw' := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf at hp
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | (rcases hp with e | e
       · exact absurd (by assumption) e
       · exact absurd (by assumption) (e _))
    | exact CmpRes.pre ((dispatch_vector_core_lc (by assumption) (by assumption)).elim
        Or.inl (fun e => Or.inr (Or.inl e))) (by ck_close)
    | exact Or.inl (intake_core_lc (by assumption))
    | exact Or.inl (timer_core_lc (by assumption))
    | exact Or.inl (unbound_core_lc (by assumption))
    | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩)

set_option maxHeartbeats 16000000 in
/-- The entry of a dispatch vector that dispatched (or ended in the stack
check's fault): the compare is armed for the earliest event. -/
theorem irq_dispatch_cmp [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32} {t : U8}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (her : (er &&& 8#u32) ≠ 0#u32)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok ((plan, safe), k', hw', s')) (hp : plan.psp ≠ 0#u32)
    (hb : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t)) :
    LastApplyC ki ai ti cv tables k' hw' ∨ Covered ki ai cv k' hw' := by
  unfold arch.cm4.entry.irq_entry_core at h
  unfold vecOf at hb
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte, hb] at h
  peel h
  all_goals first
    | exact absurd (by assumption) hp
    | exact dispatch_vector_core_lc (by assumption) (by assumption)
    | exact absurd (ok_inj (hb.symm.trans ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Intake _ _)›))
        (by simp)
    | exact absurd (ok_inj (hb.symm.trans ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Kernel›))
        (by simp)
    | exact absurd (ok_inj (hb.symm.trans ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Unbound›))
        (by simp)

set_option maxHeartbeats 16000000 in
theorem epilogue_core_cmp [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U32} {x : (U32 × U32 × U32 × U32) × Bool}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
    CmpRes ki ai ti cv tables k hw k' hw' := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  all_goals first
    | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩)
    | (left; lc_here)

set_option maxHeartbeats 16000000 in
theorem svc_service_core_cmp [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number
      = ok (x, k', hw', s', frame')) : CmpRes ki ai ti cv tables k hw k' hw' := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | (left; lc_here)
    | contradiction
    | exact (svc_send_ne_recv (by assumption) (by assumption)).elim
    | (rcases dma_write_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩))
    | (rcases dma_request_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩))
    | (rcases dma_disarm_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩))
    | (rcases endpoint_recv_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Or.inr (Or.inr ⟨rfl, by ck_close⟩))

set_option maxHeartbeats 64000000 in
/-- **A supervisor call**: as `CmpRes`, or the lock service, which leaves
the compare. -/
theorem svc_core_cmp [CSpec ai cv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
      = ok (x, k', hw', s', frame')) :
    CmpRes ki ai ti cv tables k hw k' hw' ∨
      ((∃ r v, ki.svc_lock k r = ok (v, k')) ∧ CvK cv hw' hw) := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | exact Or.inl (Or.inr (Or.inr ⟨rfl, by ck_close⟩))
    | (left; left; lc_here)
    | exact Or.inr ⟨⟨_, _, by assumption⟩, by ck_close⟩
    | exact Or.inl (CmpRes.pre (svc_service_core_cmp (by assumption)) (by ck_close))

end generic

/-! ## `apply_core` of the linked Kernel -/

section linked
variable {NT NR NL NP NS NE : Usize} {A T : Type}
  {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T} {cv : A → Option Nat}
  {b b' : arch.bound.Bound NT NR NP NL NS NE} {tables : T}

/-- The time slots, the configuration and the scheduler are the same. -/
def SlK (b' b : arch.bound.Bound NT NR NP NL NS NE) : Prop :=
  b'.kernel.slots = b.kernel.slots ∧ b'.cfg = b.cfg ∧ b'.kernel.sched = b.kernel.sched

theorem SlK.trans {a b c : arch.bound.Bound NT NR NP NL NS NE} (h1 : SlK b a) (h2 : SlK c b) :
    SlK c a := ⟨h2.1.trans h1.1, h2.2.1.trans h1.2.1, h2.2.2.trans h1.2.2⟩

theorem btake_reinit_slk {p : U8} {v : Bool}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit b p = ok (v, b')) :
    SlK b' b := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit at h
  peel h
  all_goals first
    | exact ⟨rfl, rfl, rfl⟩
    | (obtain ⟨a, e⟩ := ack_reinit_upd (by assumption); subst e; exact ⟨rfl, rfl, rfl⟩)

theorem btake_stop_dma_slk {p : U8} {v : Bool}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma b p = ok (v, b')) :
    SlK b' b := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma at h
  peel h
  all_goals first
    | exact ⟨rfl, rfl, rfl⟩
    | (obtain ⟨a, e⟩ := ack_stop_dma_upd (by assumption); subst e; exact ⟨rfl, rfl, rfl⟩)

theorem CoversAll.slk {hw : A} (h : CoversAll ai cv b hw) (hk : SlK b' b) : CoversAll ai cv b' hw := by
  intro a ha
  refine h a ?_
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.next_compare at ha ⊢
  rw [← hk.1]
  exact ha

theorem CoversAll.of_slots {hw hw' : A} (h : CoversAll ai cv b hw)
    (hk : b'.kernel.slots = b.kernel.slots) (hc : cv hw' = cv hw) : CoversAll ai cv b' hw' := by
  intro a ha
  rw [hc]
  refine h a ?_
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.next_compare at ha ⊢
  rw [← hk]
  exact ha

theorem Covered.all (hb : IsBoundT ki) {hw : A} (h : Covered ki ai cv b hw) : CoversAll ai cv b hw := by
  intro a ha
  exact h a (by rw [hb.next_compare]; exact ha)

theorem apply_core_loop1_slk (hb : IsBoundT ki) {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {np p : Usize}
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti b hw tables s np p = ok (b', hw', s')) :
    SlK b' b := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => SlK x.1 b) (fun r => SlK r.1 b) ?_ ?_ _ (b', hw', s')
    ⟨rfl, rfl, rfl⟩ h
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st', c'⟩ hinv hc
    dsimp only at hinv hc ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hc
    simp only [hb.take_stop_dma, hb.take_reinit] at hc
    peel hc
    all_goals first
      | exact hinv
      | exact SlK.trans hinv (SlK.trans (btake_stop_dma_slk (by assumption))
          (btake_reinit_slk (by assumption)))
      | exact SlK.trans hinv (SlK.trans (btake_reinit_slk (by assumption))
          (btake_stop_dma_slk (by assumption)))
  · rintro ⟨k1, hw1, st, c⟩ ⟨k2, hw2, st'⟩ hinv hc
    dsimp only at hinv hc ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hc
    peel hc
    all_goals exact hinv

set_option maxHeartbeats 16000000 in
/-- **`apply_core` of the linked Kernel leaves the compare armed for the
earliest armed slot of the Kernel state it returns.** -/
theorem apply_core_covers (hb : IsBoundT ki) [CSpec ai cv] {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti b hw tables s = ok (safe, b', hw', s')) :
    CoversAll ai cv b' hw' := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  all_goals refine CoversAll.slk ?_ (apply_core_loop1_slk hb (by assumption))
  all_goals refine Covered.all hb ?_
  all_goals first
    | exact covered_none (by assumption)
    | exact covered_some (by assumption) (by assumption) (by ck_close)
    | exact covered_rearm (by assumption) (by assumption) (by ck_close)
    | trace_state

theorem LastApplyC.covers (hb : IsBoundT ki) [CSpec ai cv] {hw : A}
    (h : LastApplyC ki ai ti cv tables b hw) : CoversAll ai cv b hw := by
  obtain ⟨_, _, _, _, _, _, ha, hk⟩ := h
  have := apply_core_covers (cv := cv) hb ha
  intro a hn
  obtain ⟨c, hc, hf⟩ := this a hn
  exact ⟨c, Eq.trans hk hc, hf⟩

theorem svc_lock_slk (hb : IsBoundT ki) {r : U8} {v : Bool} (h : ki.svc_lock b r = ok (v, b')) :
    b'.kernel.slots = b.kernel.slots := by
  rw [hb.svc_lock] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock at h
  peel h
  all_goals first
    | rfl
    | exact svc_lock_slots (by assumption)

/-- **A core either covers every event of the state it returns, or leaves
both the Kernel state and the compare.** -/
theorem CmpRes.linked (hb : IsBoundT ki) [CSpec ai cv] {hw hw' : A}
    (h : CmpRes ki ai ti cv tables b hw b' hw') :
    CoversAll ai cv b' hw' ∨ (b' = b ∧ cv hw' = cv hw) := by
  rcases h with h | h | h
  · exact Or.inl (h.covers hb)
  · exact Or.inl (h.all hb)
  · exact Or.inr h

end linked

end P18
