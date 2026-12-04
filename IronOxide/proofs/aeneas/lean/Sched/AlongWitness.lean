import Sched.FollowsExec
import Sched.Witnesses
open Aeneas Aeneas.Std Result

/-! # A witness of `Along` with an entry (2026-12-04)

`Sched/FollowsExec.lean` restates the hypothesis of the machine-level
Property 18 theorems for one execution (`Along`) and shows it of the
execution with no entry. The audit's finding asked for a witness that is
not vacuous. This file gives the smallest one with an entry in it, and it
holds from every state of the linked Kernel:

- `along_observe`: **an entry's observation of the time base is always
  followed.** From any execution a run of the model follows, the entry
  `observe_core` (the step every entry shell takes before its core,
  2026-12-03: `Kernel::observe` on the reading of the time base) returns
  on the linked Kernel for any hardware whose reading returns, and the run
  follows it by its transition `observed`, which has no premise.
- `witness_along_entry`: so there is an execution of one entry from any
  boundary `b1`, with the register model's hardware
  (`archM leavesLV (restId LV) id`, `Sched/Witnesses.lean`) and the linked
  Kernel (`linked default`), and a run of the model that follows it. With
  a reading later than the Kernel's instant the entry changes the Kernel's
  state (`bobserve_now`), so the run's state is not the first one.

What it is not: an execution of the entry cores in which a Job is
released, dispatched or enters a Critical_Section. Those entries change
the scheduler state, and the run follows them only by transitions with
premises on its accounts and on time (an arrival awaiting its entry, the
execution left). `Sched/WitnessRelease.lean` (the same day) gives an
execution with a Release and a dispatch at the level of the Kernel's
functions; one of the entry cores on the register model needs a core
evaluated on a generated configuration. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The linked Kernel's `observe` returns, with the configuration kept and
the Kernel's state what `Kernel::observe` gives for the reading, clamped to
the operating duration. -/
theorem bobserve_ok (b : arch.bound.Bound NT NR NP NL NS NE) (now : U64) :
    ∃ (b' : arch.bound.Bound NT NR NP NL NS NE) (n1 : U64),
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b' ∧
      b'.cfg = b.cfg ∧ logic.kernel.Kernel.observe b.kernel b.cfg n1 = ok b'.kernel ∧
      n1.val = min now.val b.cfg.operating_duration.val := by
  have tot : ∀ n : U64, ∃ k', logic.kernel.Kernel.observe b.kernel b.cfg n = ok k' := by
    intro n
    unfold logic.kernel.Kernel.observe
    split <;> exact ⟨_, rfl⟩
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe
  by_cases h1 : now > b.cfg.operating_duration
  · obtain ⟨k', hk⟩ := tot b.cfg.operating_duration
    refine ⟨{ b with kernel := k' }, b.cfg.operating_duration, ?_, rfl, hk, by scalar_tac⟩
    simp only [h1, ite_true, bind_ok, hk]
  · obtain ⟨k', hk⟩ := tot now
    refine ⟨{ b with kernel := k' }, now, ?_, rfl, hk, by scalar_tac⟩
    simp only [h1, ite_false, bind_ok, hk]

/-- A reading later than the Kernel's instant moves it. -/
theorem bobserve_now {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {n : U64}
    (h : logic.kernel.Kernel.observe k cfg n = ok k') (hn : k.now.val < n.val) : k'.now = n := by
  unfold logic.kernel.Kernel.observe at h
  have hgt : n > k.now := by scalar_tac
  simp only [hgt, ite_true] at h
  have := ok_inj h
  rw [← this]

/-- `Kernel::observe` does not read the configuration. -/
theorem observe_cfg {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg cfg' : logic.Config NT NR NP} {n : U64}
    (h : logic.kernel.Kernel.observe k cfg n = ok k') :
    logic.kernel.Kernel.observe k cfg' n = ok k' := by
  unfold logic.kernel.Kernel.observe at h ⊢
  exact h

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- **An entry's observation of the time base is always followed.** -/
theorem along_observe [HwT ai] (hb : IsBoundT ki) {cfg : logic.Config NT NR NP} {P : Params}
    {b1 b : arch.bound.Bound NT NR NP NL NS NE} {x1 x : KSt NT NR NP NL NS NE}
    (hx : x1.k = b1.kernel) (h : ExecRun ki ai ti cfg P b1 x1 b x) (hw : A) :
    ∃ (b' : arch.bound.Bound NT NR NP NL NS NE) (y : KSt NT NR NP NL NS NE) (n1 : U64),
      CoreRet ki ai ti b b' ∧ ExecRun ki ai ti cfg P b1 x1 b' y ∧ b'.cfg = b.cfg ∧
      logic.kernel.Kernel.observe b.kernel b.cfg n1 = ok b'.kernel := by
  obtain ⟨now, hnow, _⟩ := spec_returns (HwT.now (ai := ai) hw)
  obtain ⟨b', n1, hob, hc, hk, _⟩ := bobserve_ok b now
  have hcore : arch.cm4.entry.observe_core ki ai b hw = ok b' := by
    unfold arch.cm4.entry.observe_core
    rw [hnow, hb.observe]
    simp only [bind_ok]
    exact hob
  have hxk : x.k = b.kernel := h.kernel hx
  have hstep : KStep cfg P x { x with k := b'.kernel } :=
    KStep.observed x n1 b'.kernel (by rw [hxk]; exact observe_cfg hk)
  refine ⟨b', { x with k := b'.kernel }, n1, ?_, ?_, hc, hk⟩
  · exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr ⟨hw, hcore⟩))))
  · exact .next b b' x _ h (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr ⟨hw, hcore⟩)))))
      (.step _ _ _ (.refl x) hstep) rfl

/-- **A witness of `Along` with an entry**, from any boundary of the linked
Kernel, on the register model's hardware: one entry (the observation of
the time base) and a run of the model that follows it from its boot
state. -/
theorem witness_along_entry (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV)) :
    ∃ (ki : KO NT NR NP NL NS NE) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (y : KSt NT NR NP NL NS NE),
      IsBoundT ki ∧ CoreRet ki (archM leavesLV (restId LV) id) ti b1 b' ∧
      ExecRun ki (archM leavesLV (restId LV) id) ti b1.cfg P b1 (KSt.boot b1.kernel) b' y := by
  have hb : IsBoundT (linked (default : KO NT NR NP NL NS NE)) := linked_isboundt _
  obtain ⟨b', y, _, hc, hr, _, _⟩ :=
    along_observe (ai := archM leavesLV (restId LV) id) (ti := ti) (P := P) hb
      (x1 := KSt.boot b1.kernel) rfl (.first) hw
  exact ⟨_, b', y, hb, hc, hr⟩

end P18
