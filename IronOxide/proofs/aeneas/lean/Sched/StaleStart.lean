import Sched.NvicStaleRun
open Aeneas Aeneas.Std Result

/-!
# The first state of a joint run, and that one exists (2026-12-11)

`jr_sim` (`Sched/NvicStaleRun.lean`) supposes of the first state that no
dispatch vector is pending for a Task without a Release (`hpd1`) and that
no vector is on the record of deferred vectors (`JR.first`). Here both are
proven of the state the start entry leaves:

- `start_core_pf`, `start_core_df`: the start entry pends no dispatch
  vector but that of the Task `settle` answered in its `apply_core`, and
  leaves the record.
- `start_first_state`: **from a hardware state with no dispatch vector pending
  and an empty record, the state `start_core` leaves has no dispatch
  vector pending but of a Task with a Release pending, and an empty
  record.** What is left supposed is the state the start entry is called
  on: no pending dispatch vector (the reset state of the controller and
  the boot's writes) and the record's initial value.

And that the hypothesis `JR` is not empty:

- `jr_witness`: from any first state at which no pending enabled
  exception outranks Thread mode, a joint run with a Thread-mode step
  exists. (As `Along`'s witness: it shows the hypothesis has an instance;
  the theorems are about every joint run.)

Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

section frames
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D O : Nat → Prop} {tables : T}

/-- The start entry pends only its `apply_core`'s selection. -/
theorem start_core_pf [PSpec ai pv]
    (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
    {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    NoPd D (SelO ki ai ti tables k' O) pv hw' hw := by
  unfold arch.cm4.entry.start_core at h
  peel h
  pf_core h

/-- The start entry leaves the record of deferred vectors. -/
theorem start_core_df {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    s'.deferred = s.deferred := by
  unfold arch.cm4.entry.start_core at h
  peel h
  df_core h

end frames

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- **The first state's two conditions, of the state the start entry
leaves.** -/
theorem start_first_state [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP}
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {safe : Bool}
    (he : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (safe, b1, hw1, s1))
    (hst : b1.kernel.started = true) (hns : b1.kernel.safe_state = false)
    (hp0 : ∀ u, u < NT.val → (pv hw0).pend (vector u) = false)
    (hs0 : ∀ v, ¬ Dfd s0 v) :
    (∀ u, u < NT.val → (pv hw1).pend (vector u) = true → rel b1.kernel.sched u = 1) ∧
    ∀ v, ¬ Dfd s1 v := by
  refine ⟨fun u hu hp => ?_, fun v hv' => hs0 v (hv'.of_eq (start_core_df he).symm)⟩
  have hnp := start_core_pf (D := DV ti tables) (pv := pv) (O := fun _ => False)
    (dv_intake htab) he
  rcases frame_of (pv := pv) hb hNT hvo htab hdvt hnp hst hns u hu hp with h0 | h0 | h0
  · rw [hp0 u hu] at h0; cases h0
  · exact h0.elim
  · exact h0

/-- **A joint run exists**: the first state, and a step of Thread mode
with no transition of the model beside it. -/
theorem jr_witness {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    {P : Params} {q0 : Nat} (σ1 : MS NT NR NP NL NS NE A) (a : arch.cm4.plan.ArchState)
    (ha : ∀ v, ¬ Dfd a v) (hs : σ1.safe = false)
    (hq : ∀ m, PE pv σ1.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ1.hw)) :
    JR ki ai ti tables hv pv vector group P q0 σ1 ⟨σ1, none, a⟩ (KNSt.boot σ1.b.kernel) :=
  JR.thr σ1 a a _ _ (JR.first a ha) hs hq (Seg.refl _) rfl rfl

end P18
