import Sched.HoldCore
import Sched.NvicStale
open Aeneas Aeneas.Std Result

/-! # What the last step of a Kernel entry does to the compare (2026-12-16)

`hold_core` (`crates/rsk-kernel/src/arch/cm4/entry.rs`, translated in
`Sched/HoldCore.lean`) is the last step of every Kernel entry that
returns. This file proves what it does, over

- `cv`, `cstep`, `CSpec`: the instant the time base's compare is armed
  for, stepped by the three actions that write it as `entry::step` steps
  `HwModel.compare`, and the contract of `KernelArch` for it, of the form
  of `HSpec` and `PSpec`;
- `PRead`: `PendRead::pending` answers the pending bit of an interrupt
  line (HW-05; the register driver is `drivers::nvic_is_pending`,
  `Hw/IsPending.lean`).

Proven:

- `dispatch_waiting_spec`: the scan answers whether some Task's dispatch
  vector is pending with a priority the controller takes against Thread
  mode's (`Waits`).
- `budget_next_spec`, `next_except_ok`: the instant of the executing Job's
  Budget event, and an armed slot other than it of least instant.
- `hold_core_spec`: BASEPRI, the pending and the enable bits are as they
  were; where a vector waits, or the entry was nested, and the executing
  Job's Budget event is armed, **the compare afterwards is off, or at or
  after the instant of an armed event other than it** (`OthersOnly`);
  where none waits and the entry was not nested, the hardware is as it
  was, or, for a dispatch entry that dispatched nothing, the compare is
  armed for the earliest event (`CoversAll`).

`CSpec` and `PRead` are proven of the register model in
`Sched/HoldReg.lean`.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-! ## The compare -/

/-- The model's step for one action (`entry::step`, the field `compare`). -/
def cstep (c : Option Nat) : arch.cm4.entry.Action → Option Nat
  | .ArmCompare a => some a.val
  | .RearmCompare a => some a.val
  | .CancelCompare => none
  | _ => c

/-- The contract of the `KernelArch` trait for the compare. -/
class CSpec (ai : arch.cm4.entry.KernelArch A) (cv : A → Option Nat) : Prop where
  apply : ∀ {hw act hw'}, ai.apply hw act = ok hw' → cv hw' = cstep (cv hw) act
  svc_clear_pending : ∀ {hw hw'}, ai.svc_clear_pending hw = ok hw' → cv hw' = cv hw
  stacking_fault_discard : ∀ {hw hw'}, ai.stacking_fault_discard hw = ok hw' → cv hw' = cv hw
  copy_in : ∀ {hw a b c x hw'}, ai.copy_in hw a b c = ok (x, hw') → cv hw' = cv hw
  copy_out : ∀ {hw a b c x hw'}, ai.copy_out hw a b c = ok (x, hw') → cv hw' = cv hw

variable {cv : A → Option Nat}

/-- The compare value `c` is the one the Kernel arms for an event at the
instant `a`: the instant itself, or, for one nearer than the least distance
to the time base's reading, that distance after the reading (HW-12). -/
def CmpFor (ai : arch.cm4.entry.KernelArch A) (a c : Nat) : Prop :=
  c = a ∨ ∃ (h : A) (now : U64), ai.now h = ok now ∧ a < c ∧
    c = now.val + hw_model.MIN_COMPARE_DISTANCE.val

theorem CmpFor.le {a c : Nat} (h : CmpFor ai a c) : a ≤ c := by
  rcases h with h | ⟨_, _, _, h, _⟩ <;> omega

theorem uadd_val {ty : UScalarTy} {x y z : UScalar ty} (h : x + y = ok z) :
    z.val = x.val + y.val := by
  have ha := UScalar.add_equiv x y
  rw [h] at ha
  exact ha.2.1

theorem compare_target_for {hw : A} {now at_ c : U64} (hn : ai.now hw = ok now)
    (h : arch.cm4.plan.compare_target now at_ = ok c) : CmpFor ai at_.val c.val := by
  unfold arch.cm4.plan.compare_target at h
  peel h
  · rename_i i hi hlt
    have e := uadd_val hi
    exact Or.inr ⟨hw, now, hn, by scalar_tac, e⟩
  · exact Or.inl rfl

theorem arm_compare_cmp [CSpec ai cv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.arm_compare ai hw at_ = ok hw') :
    ∃ c, cv hw' = some c ∧ CmpFor ai at_.val c := by
  unfold arch.cm4.entry.arm_compare at h
  peel h
  · exact ⟨_, CSpec.apply (cv := cv) (by assumption),
      compare_target_for (by assumption) (by assumption)⟩
  · exact ⟨_, CSpec.apply (cv := cv) (by assumption), Or.inl rfl⟩

theorem rearm_compare_cmp [CSpec ai cv] {hw hw' : A} {at_ : U64}
    (h : arch.cm4.entry.rearm_compare ai hw at_ = ok hw') :
    ∃ c, cv hw' = some c ∧ CmpFor ai at_.val c := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  all_goals first
    | exact ⟨_, CSpec.apply (cv := cv) (by assumption),
        compare_target_for (by assumption) (by assumption)⟩
    | exact ⟨_, CSpec.apply (cv := cv) (by assumption), Or.inl rfl⟩

/-! ## The slots without one -/

/-- What `next_except` answers of the slots below `n`. -/
def ExceptOk (s : logic.time.Slots NS) (x n : Nat) : Option Usize → Prop
  | some j => j.val < n ∧ j.val ≠ x ∧ (s.slots.val[j.val]!).armed = true ∧
      ∀ i, i < n → i ≠ x → (s.slots.val[i]!).armed = true →
        (s.slots.val[j.val]!).«at».val ≤ (s.slots.val[i]!).«at».val
  | none => ∀ i, i < n → i ≠ x → (s.slots.val[i]!).armed = false

section except
variable {s : logic.time.Slots NS} {x i : Nat} {best : Option Usize}

theorem exc_skip (h : ExceptOk s x i best) (hs : i ≠ x → (s.slots.val[i]!).armed = false) :
    ExceptOk s x (i + 1) best := by
  cases best with
  | none =>
    intro j hj hx
    by_cases e : j = i
    · subst e; exact hs hx
    · exact h j (by omega) hx
  | some b =>
    obtain ⟨h1, h2, h3, h4⟩ := h
    refine ⟨by omega, h2, h3, fun j hj hx ha => ?_⟩
    by_cases e : j = i
    · subst e; rw [hs hx] at ha; cases ha
    · exact h4 j (by omega) hx ha

theorem exc_keep {b : Usize} (h : ExceptOk s x i (some b))
    (hs : (s.slots.val[b.val]!).«at».val ≤ (s.slots.val[i]!).«at».val) :
    ExceptOk s x (i + 1) (some b) := by
  obtain ⟨h1, h2, h3, h4⟩ := h
  refine ⟨by omega, h2, h3, fun j hj hx ha => ?_⟩
  by_cases e : j = i
  · subst e; exact hs
  · exact h4 j (by omega) hx ha

theorem exc_take {c : Usize} (hc : c.val = i) (h : ExceptOk s x i best) (hx : i ≠ x)
    (ha : (s.slots.val[i]!).armed = true)
    (hs : ∀ b, best = some b → (s.slots.val[i]!).«at».val ≤ (s.slots.val[b.val]!).«at».val) :
    ExceptOk s x (i + 1) (some c) := by
  subst hc
  refine ⟨by omega, hx, ha, fun j hj hjx hja => ?_⟩
  by_cases e : j = c.val
  · subst e; exact Nat.le_refl _
  · cases best with
    | none =>
      have := h j (by omega) hjx
      rw [this] at hja; cases hja
    | some b => exact Nat.le_trans (hs b rfl) (h.2.2.2 j (by omega) hjx hja)
end except

theorem next_except_ok {s : logic.time.Slots NS} {x : Usize} {r : Option Usize}
    (h : logic.time.Slots.next_except s x = ok r) : ExceptOk s x.val NS.val r := by
  unfold logic.time.Slots.next_except logic.time.Slots.next_except_loop at h
  refine loop_inv _ (fun z => z.2.2.2.val ≤ NS.val ∧ ExceptOk s x.val z.2.2.2.val z.1 ∧
      (z.2.1 = true ↔ z.1.isSome = true) ∧
      ∀ b, z.1 = some b → z.2.2.1 = (s.slots.val[b.val]!).«at»)
    (fun r => ExceptOk s x.val NS.val r) ?_ ?_ _ r ?_ h
  · rintro ⟨best, hv, bat, i⟩ ⟨best', hv', bat', i'⟩ ⟨h1, h2, h3, h4⟩ hb
    dsimp only at h1 h2 h3 h4 hb ⊢
    unfold logic.time.Slots.next_except_loop.body at hb
    peel hb
    all_goals
      have hi' : i'.val = i.val + 1 := uadd_val (by assumption)
      have hsl := (index_ok (by assumption : s.slots.index_usize i = ok _)).2
      subst hsl
      rw [hi']
      refine ⟨by scalar_tac, ?_, ?_, ?_⟩
    all_goals first
      | exact h3
      | exact h4
      | exact ⟨fun _ => rfl, fun _ => rfl⟩
      | (intro b' hb'; rw [← Option.some.inj hb']; done)
      | exact exc_skip h2 fun _ => Bool.eq_false_iff.mpr (by assumption)
      | (have e := ‹¬ (i != x) = true›
         simp only [bne_iff_ne, ne_eq, not_not] at e
         exact exc_skip h2 fun hne => absurd (by rw [e]) hne)
      | (refine exc_take rfl h2 (by have := ‹(i != x) = true›; simp at this; scalar_tac)
           (by assumption) (fun b hb => ?_)
         first
           | (have e := h4 b hb; rw [← e]; scalar_tac; done)
           | (exfalso; have := h3.mpr (by rw [hb]; rfl); contradiction))
      | (obtain ⟨b, rfl⟩ := Option.isSome_iff_exists.mp (h3.mp (by assumption))
         refine exc_keep h2 ?_
         rw [← h4 b rfl]; scalar_tac)
  · rintro ⟨best, hv, bat, i⟩ r' ⟨h1, h2, h3, h4⟩ hb
    dsimp only at h1 h2 h3 h4 hb ⊢
    unfold logic.time.Slots.next_except_loop.body at hb
    peel hb
    have : i.val = NS.val := by scalar_tac
    rw [← this]; exact h2
  · exact ⟨by scalar_tac, fun i hi => by simp at hi, by simp, fun b hb => by cases hb⟩

/-! ## The executing Job's Budget event and the others -/

/-- The number of the Budget slot of the Job on top of the stack. -/
def topSlot (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP) : Nat :=
  (cfg.slot_budget.val[(k.sched.stack.val[k.sched.depth.val - 1]!).val]!).val

/-- Slot `j` is armed, at the instant `a`, and is not the Budget slot of
the Job on top of the stack. -/
def OtherAt (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP)
    (j a : Nat) : Prop :=
  j < NS.val ∧ j ≠ topSlot k cfg ∧ (k.slots.slots.val[j]!).armed = true ∧
    (k.slots.slots.val[j]!).«at».val = a

/-- The trait instances of the linked Kernel: `KernelOps`' methods
(`IsBoundT`) and `BudgetNext`'s. -/
structure IsHoldT (bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE)) : Prop where
  ops : IsBoundT bi.KernelOpsInst
  budget_next : bi.budget_next =
    arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next

/-- An exception number of an interrupt line (HW-05; `Hw.IsLine`). -/
def Line (x : Nat) : Prop := 16 ≤ x ∧ x - 16 < 496

/-- The controller's pending bits as the Kernel reads them: for a number
that names an interrupt line, the line's. -/
class PRead (pr : arch.cm4.entry.PendRead A) (pv : A → PV) : Prop where
  pending : ∀ {hw n b}, pr.pending hw n = ok b → Line n.val → b = (pv hw).pend n.val

theorem budget_next_spec {b : arch.bound.Bound NT NR NP NL NS NE}
    {r : Option (U64 × Option U64)}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next b = ok r) :
    (r = none → ¬ topBudgetArmed b.kernel b.cfg) ∧
    (∀ x, r = some (x, none) → ∀ j a, ¬ OtherAt b.kernel b.cfg j a) ∧
    (∀ x a, r = some (x, some a) → (∃ j, OtherAt b.kernel b.cfg j a.val) ∧
      ∀ j a', OtherAt b.kernel b.cfg j a' → a.val ≤ a') := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next at h
  peel h
  · rename_i h0
    refine ⟨fun _ ha => ?_, fun _ e => (by cases e), fun _ _ e => (by cases e)⟩
    have := ha.1
    scalar_tac
  all_goals
    have hsub := usize_sub_ok (by assumption : b.kernel.sched.depth - 1#usize = ok _)
    have ht := (index_ok (by assumption : b.kernel.sched.stack.index_usize _ = ok _)).2
    have hsb := slot_budget_idx (by assumption : b.cfg.slot_budget.index_usize _ = ok _)
    have hs := (index_ok (by assumption : b.kernel.slots.slots.index_usize
      (UScalar.cast .Usize _) = ok _)).2
    have hbs := hsb
    rw [ht, hsub.2] at hbs
    change topSlot b.kernel b.cfg = _ at hbs
  · have hx := next_except_ok (by assumption : b.kernel.slots.next_except _ = ok _)
    rw [← hbs] at hx
    refine ⟨fun e => (by cases e), fun _ _ j a hj => ?_, fun _ _ e => (by cases e)⟩
    have := hx j hj.1 hj.2.1
    have g := hj.2.2.1
    rw [this] at g; cases g
  · have hx := next_except_ok (by assumption : b.kernel.slots.next_except _ = ok _)
    have hs' := (index_ok (by assumption : b.kernel.slots.slots.index_usize ‹Usize› = ok _)).2
    rw [← hbs] at hx
    refine ⟨fun e => (by cases e), fun _ e => (by cases e), fun _ a e => ?_⟩
    cases e
    obtain ⟨h1, h2, h3, h4⟩ := hx
    refine ⟨⟨_, h1, h2, h3, by rw [hs']⟩, fun j a' hj => ?_⟩
    obtain ⟨g1, g2, g3, rfl⟩ := hj
    rw [hs']; exact h4 j g1 g2 g3
  · refine ⟨fun _ ha => ?_, fun _ e => (by cases e), fun _ _ e => (by cases e)⟩
    have h2 := ha.2
    have e : (b.cfg.slot_budget.val[(b.kernel.sched.stack.val[b.kernel.sched.depth.val - 1]!).val]!).val
      = topSlot b.kernel b.cfg := rfl
    rw [e, hbs, ← hs] at h2
    contradiction

/-! ## The scan for a waiting vector -/

/-- The dispatch vector of some Task is pending with a priority the
controller takes against Thread mode's. -/
def Waits (hv : A → HV) (pv : A → PV) (vector : Nat → Nat) (cfg : logic.Config NT NR NP)
    (hw : A) : Prop :=
  ∃ u, u < NT.val ∧ (pv hw).pend (vector u) = true ∧
    Nv.nvicTakes (Nv.encodeLevel (prio cfg u)) (thrExec hv hw)

variable {pr : arch.cm4.entry.PendRead A} {hv : A → HV} {pv : A → PV} {tables : T}
  {vector : Nat → Nat}

/-- A level 1 to 7 is taken against BASEPRI `m` exactly when `m` masks
nothing or is above its encoding. -/
theorem takes_masked {l : Nat} (h1 : 1 ≤ l) {m : Nat} :
    Nv.nvicTakes (Nv.encodeLevel l) (Nv.execPrio ∅ m false) ↔
      (m = 0 ∨ Nv.encodeLevel l < m) := by
  unfold Nv.nvicTakes Nv.execPrio Nv.encodeLevel
  by_cases hm : m = 0
  · simp [hm, show ¬ l = 0 by omega]; omega
  · simp [hm, show ¬ l = 0 by omega]; omega

theorem scan_step {Q : Nat → Prop} {t t' : Nat} {w w' : Bool} (ht : t' = t + 1)
    (h : w = true ↔ ∃ u, u < t ∧ Q u) (h' : w' = true ↔ (w = true ∨ Q t)) :
    w' = true ↔ ∃ u, u < t' ∧ Q u := by
  subst ht
  rw [h', h]
  constructor
  · rintro (⟨u, hu, hq⟩ | hq)
    · exact ⟨u, by omega, hq⟩
    · exact ⟨t, by omega, hq⟩
  · rintro ⟨u, hu, hq⟩
    by_cases e : u = t
    · exact Or.inr (e ▸ hq)
    · exact Or.inl ⟨u, by omega, hq⟩

theorem dispatch_waiting_spec [PRead pr pv]
    {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)} (hb : IsBoundT ki)
    (hNT : NT.val ≤ 256) (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    {b : arch.bound.Bound NT NR NP NL NS NE} (hl : Nv.LevelsOk b.cfg)
    {hw : A} (ha1 : (hv hw).basepri = bpB b) {w : Bool}
    (h : arch.cm4.entry.dispatch_waiting ki pr ti b hw tables = ok w) :
    w = true ↔ Waits hv pv vector b.cfg hw := by
  unfold arch.cm4.entry.dispatch_waiting at h
  peel h
  rename_i masked hm n hn
  rw [hb.task_count] at hn
  have hn : NT = n := ok_inj hn
  subst hn
  rw [hb.basepri_now] at hm
  have hmv : (hv hw).basepri = masked.val := by rw [ha1, bpB_ok hm]
  have key : ∀ u, u < NT.val → (Nv.nvicTakes (Nv.encodeLevel (prio b.cfg u)) (thrExec hv hw) ↔
      (masked.val = 0 ∨ Nv.encodeLevel (prio b.cfg u) < masked.val)) := by
    intro u hu
    unfold thrExec
    rw [hmv]; exact takes_masked (hl.1 u hu).1
  unfold arch.cm4.entry.dispatch_waiting_loop at h
  have hfin := loop_inv _ (fun z : Bool × Usize => z.2.val ≤ NT.val ∧ (z.1 = true ↔
      ∃ u, u < z.2.val ∧ (pv hw).pend (vector u) = true ∧
        Nv.nvicTakes (Nv.encodeLevel (prio b.cfg u)) (thrExec hv hw)))
    (fun r => r = true ↔ Waits hv pv vector b.cfg hw) ?_ ?_ _ w ?_ h
  · exact hfin
  · rintro ⟨wt, t⟩ ⟨wt', t'⟩ ⟨h1, h2⟩ hbd
    dsimp only at h1 h2 hbd ⊢
    unfold arch.cm4.entry.dispatch_waiting_loop.body at hbd
    peel hbd
    all_goals
      have ht' := uadd_val (by assumption : t + 1#usize = ok t')
      have htn : t.val < NT.val := by scalar_tac
      refine ⟨by scalar_tac, scan_step (by simpa using ht') h2 ?_⟩
      have hct : (UScalar.cast .U8 t : U8).val = t.val := by
        rw [UScalar.cast_val_eq]; exact Nat.mod_eq_of_lt (by scalar_tac)
    · simp_all
    all_goals
      rename_i hwt
      have hv1 := ‹ti.dispatch_vector tables _ = ok _›
      have hvt := htab.bind_vec _ _ (htab.vec_bind _ _ (by rw [hct]; exact htn) hv1)
      rw [hct] at hvt
      have hpd := PRead.pending (pv := pv) (by assumption : pr.pending hw _ = ok _)
        (hvt ▸ hln _ htn)
      rw [← hvt] at hpd
      rw [key _ htn]
    -- the level of the Task whose vector is pending
    all_goals try
      have hj := ‹ki.job_info b _ = ok _›
      rw [hb.job_info] at hj
      have hjp := (bound_job_info hj).1
      rw [hct] at hjp
      change _ = prio b.cfg t.val at hjp
    all_goals first
      | exact ⟨fun _ => Or.inr ⟨hpd ▸ by assumption, Or.inl (by scalar_tac)⟩, fun _ => rfl⟩
      | (have he := encode_level_ok (by assumption : arch.bound.encode_level _ = ok _)
         rw [hjp] at he
         change _ = Nv.encodeLevel _ at he
         first
           | exact ⟨fun _ => Or.inr ⟨hpd ▸ by assumption, Or.inr (by scalar_tac)⟩, fun _ => rfl⟩
           | exact ⟨Or.inl, fun h => h.elim id fun h => h.2.elim
               (fun h => absurd (by scalar_tac) ‹¬ masked = 0#u8›)
               (fun h => absurd (by scalar_tac) ‹¬ _ < masked›)⟩)
      | (have := (hl.1 _ htn).1
         exact absurd (by scalar_tac) ‹¬ _ ≥ 1#u8›)
      | exact ⟨Or.inl, fun h => h.elim id fun h => absurd (hpd ▸ h.1) (by assumption)⟩
  · rintro ⟨wt, t⟩ r ⟨h1, h2⟩ hbd
    dsimp only at h1 h2 hbd ⊢
    unfold arch.cm4.entry.dispatch_waiting_loop.body at hbd
    peel hbd
    have : t.val = NT.val := by scalar_tac
    rw [this] at h2; exact h2
  · exact ⟨by scalar_tac, by simp⟩

/-! ## The last step of an entry -/

/-- **The compare is for other events only**: when the Budget event of the
Job on top of the stack is armed, the compare is off, or at or after the
instant of an armed event other than it. -/
def OthersOnly (cv : A → Option Nat) (b : arch.bound.Bound NT NR NP NL NS NE) (hw : A) : Prop :=
  topBudgetArmed b.kernel b.cfg →
    ∀ c, cv hw = some c → ∃ j a, OtherAt b.kernel b.cfg j a ∧ a ≤ c

/-- **The compare covers every event**: it is armed for the earliest one. -/
def CoversAll (ai : arch.cm4.entry.KernelArch A) (cv : A → Option Nat)
    (b : arch.bound.Bound NT NR NP NL NS NE) (hw : A) : Prop :=
  ∀ a, arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.next_compare b = ok (some a) →
    ∃ c, cv hw = some c ∧ CmpFor ai a.val c

/-- What `CoversAll` says of one event: an armed slot's instant is at or
after an instant `a` the compare is armed for. -/
theorem CoversAll.slot {b : arch.bound.Bound NT NR NP NL NS NE} {hw : A}
    (h : CoversAll ai cv b hw) {j : Nat} (hj : j < NS.val)
    (ha : (b.kernel.slots.slots.val[j]!).armed = true) :
    ∃ a c, a ≤ (b.kernel.slots.slots.val[j]!).«at».val ∧ cv hw = some c ∧ CmpFor ai a c := by
  obtain ⟨r, hr, hn⟩ := spec_returns (next_spec b.kernel.slots)
  cases r with
  | none =>
    have := hn j hj
    rw [this] at ha; cases ha
  | some i =>
    obtain ⟨h1, _, h3, _⟩ := hn
    have hi : b.kernel.slots.slots.index_usize i = ok (b.kernel.slots.slots.val[i.val]!) :=
      (spec_returns (Array.index_usize_spec _ _ (by simpa using h1))).elim fun x hx => by
        rw [hx.1]; have := (index_ok hx.1).2; rw [this]
    obtain ⟨c, hc, hf⟩ := h (b.kernel.slots.slots.val[i.val]!).«at» (by
      unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.next_compare
      rw [hr]; simp only [bind_ok, hi])
    exact ⟨_, c, h3 j hj ha, hc, hf⟩

theorem apply_hp [HSpec ai hv] [PSpec ai pv] {hw hw' : A} {act : arch.cm4.entry.Action}
    (h : ai.apply hw act = ok hw') (h1 : ∀ x, hstep x act = x) (h2 : ∀ x, pstep x act = x) :
    hv hw' = hv hw ∧ pv hw' = pv hw := by
  rw [HSpec.apply (hv := hv) h, PSpec.apply (pv := pv) h, h1, h2]; exact ⟨rfl, rfl⟩

theorem rearm_hp [HSpec ai hv] [PSpec ai pv] {hw hw' : A} {a : U64}
    (h : arch.cm4.entry.rearm_compare ai hw a = ok hw') : hv hw' = hv hw ∧ pv hw' = pv hw := by
  unfold arch.cm4.entry.rearm_compare at h
  peel h
  all_goals exact apply_hp (by assumption) (fun _ => rfl) (fun _ => rfl)

theorem held_rearm [CSpec ai cv] {b : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A}
    {x : U64 × Option U64} {a : U64}
    (ho : arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next b = ok (some x))
    (hx : x.2 = some a) (h : arch.cm4.entry.rearm_compare ai hw a = ok hw') : OthersOnly cv b hw' := by
  intro _ c hc
  obtain ⟨c', hc', hf⟩ := rearm_compare_cmp (cv := cv) h
  rw [hc] at hc'
  cases hc'
  obtain ⟨j, hj⟩ := ((budget_next_spec ho).2.2 x.1 a (by rw [← hx])).1
  exact ⟨j, _, hj, hf.le⟩

theorem held_cancel [CSpec ai cv] {b : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A}
    (h : ai.apply hw arch.cm4.entry.Action.CancelCompare = ok hw') : OthersOnly cv b hw' := by
  intro _ c hc
  rw [CSpec.apply (cv := cv) h] at hc
  cases hc

theorem held_none {b : arch.bound.Bound NT NR NP NL NS NE} {hw : A}
    (ho : arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next b = ok none) :
    OthersOnly cv b hw := fun ha => absurd ha ((budget_next_spec ho).1 rfl)

/-- **What the last step of an entry does.** BASEPRI and the controller's
bits are as they were. Where a dispatch vector waits that the controller
takes first, or the entry was nested in a stub's window, the compare is for
events other than the executing Job's Budget event; otherwise it is armed
for the earliest event (`rearm`) or as it was. -/
theorem hold_core_spec [HSpec ai hv] [PSpec ai pv] [CSpec ai cv]
    {bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE)} (hb : IsHoldT bi)
    {pr : arch.cm4.entry.PendRead A} (hpr : pr.KernelArchInst = ai) [PRead pr pv]
    (hNT : NT.val ≤ 256) (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    {b : arch.bound.Bound NT NR NP NL NS NE} (hl : Nv.LevelsOk b.cfg)
    {hw hw' : A} {nested rearm : Bool} (ha1 : (hv hw).basepri = bpB b)
    (h : arch.cm4.entry.hold_core bi pr ti b hw tables nested rearm = ok hw') :
    hv hw' = hv hw ∧ pv hw' = pv hw ∧
    ((nested = true ∨ Waits hv pv vector b.cfg hw) → OthersOnly cv b hw') ∧
    (nested = false → ¬ Waits hv pv vector b.cfg hw →
      if rearm then CoversAll ai cv b hw' else hw' = hw) := by
  subst hpr
  unfold arch.cm4.entry.hold_core at h
  rw [hb.budget_next] at h
  have hks : hv hw' = hv hw ∧ pv hw' = pv hw := by
    peel h
    all_goals first
      | exact ⟨rfl, rfl⟩
      | exact rearm_hp (by assumption)
      | exact apply_hp (by assumption) (fun _ => rfl) (fun _ => rfl)
  refine ⟨hks.1, hks.2, fun hc => ?_, fun hn hnw => ?_⟩
  · have hf : ∀ w, arch.cm4.entry.dispatch_waiting bi.KernelOpsInst pr ti b hw tables = ok w →
        nested = false → w = true := fun w hw' hn =>
      (dispatch_waiting_spec hb.ops hNT htab hln hl ha1 hw').mpr (hc.resolve_left (by rw [hn]; simp))
    peel h
    all_goals first
      | exact held_none (by assumption)
      | exact held_rearm (by assumption) (by assumption) (by assumption)
      | exact held_cancel (by assumption)
      | (exfalso
         have := hf _ (by assumption) (Bool.eq_false_iff.mpr (by assumption))
         contradiction)
  · subst hn
    have hf : ∀ w, arch.cm4.entry.dispatch_waiting bi.KernelOpsInst pr ti b hw tables = ok w →
        ¬ w = true := fun w hw' hh => hnw
      ((dispatch_waiting_spec hb.ops hNT htab hln hl ha1 hw').mp hh)
    peel h
    all_goals first
      | contradiction
      | (exact absurd (by assumption) (hf _ (by assumption)))
      | (rw [if_neg (by assumption)]; done)
      | (rw [if_pos (by assumption), CoversAll, ← hb.ops.next_compare]
         have hnc := ‹bi.KernelOpsInst.next_compare b = ok _›
         intro a ha
         rw [hnc] at ha
         have ha := ok_inj ha
         first
           | (cases ha; done)
           | (cases ha; exact rearm_compare_cmp (by assumption)))

end P18
