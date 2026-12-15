import Sched.NvicDefer
import Sched.AlongWitness
open Aeneas Aeneas.Std Result

/-! # Witnesses of the `Follows*` structures (2026-12-11)

The eight structures (`FollowsRest`, `Follows`, `FollowsSel`,
`FollowsNone`, `FollowsHw`, `FollowsWin`, `FollowsLate`, `FollowsDefer`)
ask the run of the model to follow the transitions of the Kernel's state in
a relation `G`, from every state of an invariant `I`. With every transition
in `G` no invariant satisfies them where a Job can lock or a Sporadic_Task
can be released (`Sched/FollowsFinding.lean`, `Sched/FollowsTime.lean`).
This file gives an invariant and a relation that satisfy all eight, and
executions of each machine whose steps meet the condition the guarded
theorems ask (`StepOk`).

- `GObs cfg a b`: `b` is what `Kernel::observe` returns on `a` for some
  reading of the time base.
- `ObsInv cfg P x`: `x` is a state the run of `Sched/KRun.lean` reaches, with
  no Kernel section in progress and no Release pending.
- `witness_follows` … `witness_follows_defer`: the eight structures hold of
  `ObsInv` and `GObs`, for every configuration and every parameters. The
  fields for a call are proven from the run's transition `observed`; the
  three fields that name no call or a dispatch (`rest`, `ldisp`, `defer`)
  from the two clauses of `ObsInv`.
- `obsinv_boot`: `ObsInv` holds of the boot state of the run on the scheduler
  state `Sched::new` returns.
- `witness_run_exec`, `witness_run_pending`, `witness_run_window`,
  `witness_run_defer`: for every number `m`, an execution of `m` entries
  from any boundary of the linked Kernel on the register model's hardware
  (each entry the observation of the time base, `observe_core`), every
  step of which meets `StepOk` for `ObsInv` and `GObs`; for the entry cores
  (`CoreRet`) and for the machines of `Sched/NvicPending.lean`,
  `Sched/NvicLate.lean` and `Sched/NvicDefer.lean`.
- `witness_exec_kreach`: the guarded theorem `exec_kreach_g` applied to
  those: its hypotheses hold together, and the run reaches a state of
  `ObsInv` with the Kernel state of the execution's last boundary.

What this is and is not. It shows that the guarded structures and the
hypotheses of the guarded theorems can hold together, with a relation that
is not empty and executions that have entries which change the Kernel's
state (a reading later than the Kernel's instant moves it,
`bobserve_now`). The relation holds only the observations of the time
base, which the run follows with no premise. It is not a witness for an
execution in which a Job is released, dispatched or enters a
Critical_Section: for those the relation would have to hold transitions
the run follows only under premises on its accounts and on time, and the
condition `EOk` asks every reading of an entry as a path to stay in the
relation, which needs the entry cores evaluated on a generated
configuration. Since 2026-12-15 there is one, under a condition on the
calls an entry makes in place of `EOk` (`Sched/EntryCalls.lean`,
`Sched/FollowsJob.lean`, `Tab/Qemu/WitnessJob.lean`). Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `b` is what `Kernel::observe` returns on `a` for some reading. -/
def GObs (cfg : logic.Config NT NR NP)
    (a b : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∃ now, logic.kernel.Kernel.observe a cfg now = ok b

/-- A state the run reaches, with no Kernel section in progress and no
Release pending. -/
def ObsInv (cfg : logic.Config NT NR NP) (P : Params) (x : KSt NT NR NP NL NS NE) : Prop :=
  KReach cfg P x ∧ x.ks = 0 ∧ ∀ u, rel x.k.sched u ≠ 1

section witness
variable {cfg : logic.Config NT NR NP} {P : Params}

/-- No Release is pending in the scheduler state `Sched::new` returns. -/
theorem new_norel {s0 : logic.sched.Sched NT NR NL}
    (h : logic.sched.Sched.new NL cfg = ok s0) : ∀ u, rel s0 u ≠ 1 := by
  intro u
  by_cases hu : u < NT.val
  · rw [(new_views h).1 u hu]; decide
  · have hl := s0.release.property
    unfold rel
    rw [getElem!_neg _ _ (by omega)]
    decide

/-- `ObsInv` holds of the boot state. -/
theorem obsinv_boot {k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.sched.Sched.new NL cfg = ok k0.sched) : ObsInv cfg P (KSt.boot k0) :=
  ⟨KReach.boot k0 h, rfl, new_norel h⟩

/-- **The run follows an observation from every state of `ObsInv`**, by its
transition `observed`. -/
theorem wfol {x : KSt NT NR NP NL NS NE} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hI : ObsInv cfg P x) (g : GObs cfg x.k k') : Fol (ObsInv cfg P) cfg P x k' := by
  obtain ⟨now, ho⟩ := g
  have hst : KStep cfg P x { x with k := k' } := KStep.observed x now k' ho
  refine ⟨{ x with k := k' }, .step _ _ _ (.refl x) hst, rfl, hI.1.step _ _ hst, hI.2.1, ?_⟩
  intro u
  show rel k'.sched u ≠ 1
  rw [observe_sched ho]
  exact hI.2.2 u

/-- The same by a transition that grows no stack. -/
theorem wfolw {x : KSt NT NR NP NL NS NE} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hI : ObsInv cfg P x) (g : GObs cfg x.k k') : FolW (ObsInv cfg P) cfg P x k' := by
  obtain ⟨now, ho⟩ := g
  have hst : KStep cfg P x { x with k := k' } := KStep.observed x now k' ho
  have hsc : k'.sched = x.k.sched := observe_sched ho
  refine ⟨{ x with k := k' }, .step _ _ _ (.refl x) hst ?_ ?_, rfl, hI.1.step _ _ hst, hI.2.1, ?_⟩
  · show k'.sched.depth.val ≤ x.k.sched.depth.val
    rw [hsc]
  · show k'.sched.lock_len.val ≤ x.k.sched.lock_len.val
    rw [hsc]
  · intro u
    show rel k'.sched u ≠ 1
    rw [hsc]
    exact hI.2.2 u

/-- `FollowsRest` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_rest : FollowsRest (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P where
  start := fun _ _ hI g _ _ => wfol hI g
  settle := fun _ _ _ hI g _ => wfol hI g
  ret := fun _ _ _ hI g _ _ => wfol hI g
  lock := fun _ _ _ _ hI g _ => wfol hI g
  unlock := fun _ _ _ _ hI g _ => wfol hI g
  observe := fun _ _ _ hI g _ => wfol hI g
  charge := fun _ _ _ _ hI g _ => wfol hI g
  served := fun _ _ _ _ hI g _ _ _ => wfol hI g
  deadline := fun _ _ _ _ hI g _ => wfol hI g
  intake := fun _ _ _ _ _ _ hI g _ => wfol hI g
  fault := fun _ _ _ _ hI g _ => wfol hI g
  fault_of := fun _ _ _ _ hI g _ => wfol hI g
  record := fun _ _ _ _ hI g _ => wfol hI g
  ack_stop := fun _ _ _ hI g _ => wfol hI g
  ack_reinit := fun _ _ _ hI g _ => wfol hI g

/-- `Follows` holds of `ObsInv` and `GObs`. -/
theorem witness_follows : Follows (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P :=
  { witness_follows_rest with dispatch := fun _ _ _ _ hI g _ _ => wfol hI g }

/-- `FollowsSel` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_sel :
    FollowsSel (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P :=
  witness_follows.sel

/-- `FollowsHw` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_hw :
    FollowsHw (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P :=
  witness_follows_sel.hw

/-- `FollowsNone` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_none :
    FollowsNone (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P :=
  witness_follows_hw.toFollowsNone

/-- `FollowsWin` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_win :
    FollowsWin (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P where
  settle := fun _ _ _ hI g _ => wfolw hI g
  ret := fun _ _ _ hI g _ _ => wfolw hI g
  observe := fun _ _ _ hI g _ => wfolw hI g
  charge := fun _ _ _ _ hI g _ => wfolw hI g
  served := fun _ _ _ _ hI g _ _ _ => wfolw hI g
  deadline := fun _ _ _ _ hI g _ => wfolw hI g
  intake := fun _ _ _ _ _ _ hI g _ => wfolw hI g
  fault := fun _ _ _ _ hI g _ => wfolw hI g
  fault_of := fun _ _ _ _ hI g _ => wfolw hI g
  record := fun _ _ _ _ hI g _ => wfolw hI g
  ack_stop := fun _ _ _ hI g _ => wfolw hI g
  ack_reinit := fun _ _ _ hI g _ => wfolw hI g

/-- `FollowsLate` holds of `ObsInv` and `GObs`: no Kernel section is in
progress in a state of `ObsInv`, and no Task is eligible in one (no Release
is pending). -/
theorem witness_follows_late :
    FollowsLate (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P where
  win := witness_follows_win
  rest := fun x _ hI _ => ⟨x, .refl x, rfl, hI, hI.2.1⟩
  ldisp := fun _ t _ _ hI _ _ hel _ => absurd hel.2.1 (hI.2.2 t.val)

/-- `FollowsDefer` holds of `ObsInv` and `GObs`. -/
theorem witness_follows_defer (q0 : Nat) :
    FollowsDefer (ObsInv cfg P) (GObs (NL := NL) (NS := NS) (NE := NE) cfg) cfg P q0 where
  late := witness_follows_late
  defer := fun _ u hI hr => absurd hr (hI.2.2 u)

/-- An observation meets `StepOk` for `ObsInv` and `GObs` at any position. -/
theorem stepok_obs {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {now : U64} (n : Nat)
    (h : logic.kernel.Kernel.observe k cfg now = ok k') :
    StepOk (fun _ => ObsInv cfg P) (fun _ => GObs cfg) cfg n k k' :=
  ⟨Or.inr (Or.inr ⟨⟨now, h⟩, now, h⟩), fun _ hy _ => hy⟩

end witness

/-! ## Executions -/

variable {T : Type}

/-- The observation entry of the linked Kernel on the register model's
hardware returns from every boundary, as one `Kernel::observe`. -/
theorem obs_core_ok (b : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV)) :
    ∃ (b' : arch.bound.Bound NT NR NP NL NS NE) (n1 : U64),
      arch.cm4.entry.observe_core (linked (default : KO NT NR NP NL NS NE))
        (archM leavesLV (restId LV) id) b hw = ok b' ∧
      b'.cfg = b.cfg ∧ logic.kernel.Kernel.observe b.kernel b.cfg n1 = ok b'.kernel := by
  have hb : IsBoundT (linked (default : KO NT NR NP NL NS NE)) := linked_isboundt _
  obtain ⟨now, hnow, _⟩ := spec_returns (HwT.now (ai := archM leavesLV (restId LV) id) hw)
  obtain ⟨b', n1, hob, hc, hk, _⟩ := bobserve_ok b now
  refine ⟨b', n1, ?_, hc, hk⟩
  unfold arch.cm4.entry.observe_core
  rw [hnow, hb.observe]
  simp only [bind_ok]
  exact hob

/-- **Executions of entry cores that meet `StepOk`**: for every `m`, an
execution of `m` entries from `b1` (each the observation of the time
base), each step with its calls in `GObs`. -/
theorem witness_run_exec (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV)) (m : Nat) :
    ∃ b : arch.bound.Bound NT NR NP NL NS NE,
      RunG (CoreRet (linked (default : KO NT NR NP NL NS NE)) (archM leavesLV (restId LV) id) ti)
        (fun n b b' => StepOk (fun _ => ObsInv b1.cfg P) (fun _ => GObs b1.cfg) b1.cfg n
          b.kernel b'.kernel) b1 m b ∧ b.cfg = b1.cfg := by
  induction m with
  | zero => exact ⟨b1, .first, rfl⟩
  | succ m ih =>
    obtain ⟨b, hr, hc⟩ := ih
    obtain ⟨b', n1, hcore, hc', hk⟩ := obs_core_ok b hw
    rw [hc] at hk
    exact ⟨b', .next m b b' hr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr ⟨hw, hcore⟩)))))
      (stepok_obs m hk), hc'.trans hc⟩

variable {hv : MA (id : LV → LV) → HV} {pv : MA (id : LV → LV) → PV} {group : Nat → Nat}
  {tables : T}

/-- **Executions of the machine of `Sched/NvicPending.lean` that meet
`StepOk`**: for every `m`, `m` observation entries from `⟨b1, hw, false⟩`. -/
theorem witness_run_pending (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV)) (m : Nat) :
    ∃ σ : MS NT NR NP NL NS NE (MA (id : LV → LV)),
      RunG (MStep (linked (default : KO NT NR NP NL NS NE)) (archM leavesLV (restId LV) id) ti
          tables hv pv group)
        (fun n σ σ' => StepOk (fun _ => ObsInv b1.cfg P) (fun _ => GObs b1.cfg) b1.cfg n
          σ.b.kernel σ'.b.kernel) ⟨b1, hw, false⟩ m σ ∧ σ.b.cfg = b1.cfg ∧ σ.safe = false := by
  induction m with
  | zero => exact ⟨_, .first, rfl, rfl⟩
  | succ m ih =>
    obtain ⟨σ, hr, hc, hs⟩ := ih
    obtain ⟨b', n1, hcore, hc', hk⟩ := obs_core_ok σ.b σ.hw
    rw [hc] at hk
    exact ⟨⟨b', σ.hw, false⟩, .next m σ _ hr (.obs σ hs b' hcore) (stepok_obs m hk),
      hc'.trans hc, rfl⟩

/-- **Executions of the machine with the window (`Sched/NvicLate.lean`)
that meet `StepOk`.** -/
theorem witness_run_window (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV))
    (a0 : arch.cm4.plan.ArchState) (m : Nat) :
    ∃ τ : MSL NT NR NP NL NS NE (MA (id : LV → LV)),
      RunG (MStepL (linked (default : KO NT NR NP NL NS NE)) (archM leavesLV (restId LV) id) ti
          tables hv pv group)
        (fun n τ τ' => StepOk (fun _ => ObsInv b1.cfg P) (fun _ => GObs b1.cfg) b1.cfg n
          τ.σ.b.kernel τ'.σ.b.kernel) ⟨⟨b1, hw, false⟩, none, a0⟩ m τ ∧
      τ.σ.b.cfg = b1.cfg ∧ τ.σ.safe = false ∧ τ.w = none := by
  induction m with
  | zero => exact ⟨_, .first, rfl, rfl, rfl⟩
  | succ m ih =>
    obtain ⟨⟨σ, w, a⟩, hr, hc, hs, hw'⟩ := ih
    dsimp only at hc hs hw'
    subst hw'
    obtain ⟨b', n1, hcore, hc', hk⟩ := obs_core_ok σ.b σ.hw
    rw [hc] at hk
    exact ⟨⟨⟨b', σ.hw, false⟩, none, a⟩,
      .next m _ _ hr (.plain σ _ a a (.obs σ hs b' hcore)) (stepok_obs m hk),
      hc'.trans hc, rfl, rfl⟩

/-- **Executions of the machine with the deferred entries
(`Sched/NvicDefer.lean`) that meet `StepOk`.** -/
theorem witness_run_defer (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE) (hw : MA (id : LV → LV))
    (a0 : arch.cm4.plan.ArchState) (m : Nat) :
    ∃ τ : MSL NT NR NP NL NS NE (MA (id : LV → LV)),
      RunG (MStepD (linked (default : KO NT NR NP NL NS NE)) (archM leavesLV (restId LV) id) ti
          tables hv pv group)
        (fun n τ τ' => StepOk (fun _ => ObsInv b1.cfg P) (fun _ => GObs b1.cfg) b1.cfg n
          τ.σ.b.kernel τ'.σ.b.kernel) ⟨⟨b1, hw, false⟩, none, a0⟩ m τ ∧
      τ.σ.b.cfg = b1.cfg ∧ τ.σ.safe = false ∧ τ.w = none := by
  induction m with
  | zero => exact ⟨_, .first, rfl, rfl, rfl⟩
  | succ m ih =>
    obtain ⟨⟨σ, w, a⟩, hr, hc, hs, hw'⟩ := ih
    dsimp only at hc hs hw'
    subst hw'
    obtain ⟨b', n1, hcore, hc', hk⟩ := obs_core_ok σ.b σ.hw
    rw [hc] at hk
    exact ⟨⟨⟨b', σ.hw, false⟩, none, a⟩,
      .next m _ _ hr (.plain σ _ a a (.obs σ hs b' hcore)) (stepok_obs m hk),
      hc'.trans hc, rfl, rfl⟩

/-- **The hypotheses of the guarded theorem hold together.** For every
`m`: an execution of `m` entries from `b1`, and `exec_kreach_g` applied to
it with `ObsInv`, `GObs` and `witness_follows`: the run reaches a state of
`ObsInv` whose Kernel state is the last boundary's. -/
theorem witness_exec_kreach (ti : arch.cm4.entry.Tables T) (P : Params)
    (b1 : arch.bound.Bound NT NR NP NL NS NE)
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (hw : MA (id : LV → LV)) (m : Nat) :
    ∃ (b : arch.bound.Bound NT NR NP NL NS NE) (x : KSt NT NR NP NL NS NE),
      RunG (CoreRet (linked (default : KO NT NR NP NL NS NE)) (archM leavesLV (restId LV) id) ti)
        (fun n b b' => StepOk (fun _ => ObsInv b1.cfg P) (fun _ => GObs b1.cfg) b1.cfg n
          b.kernel b'.kernel) b1 m b ∧
      KReach b1.cfg P x ∧ x.k = b.kernel ∧ ObsInv b1.cfg P x := by
  obtain ⟨b, hr, _⟩ := witness_run_exec ti P b1 hw m
  have hb : IsBoundT (linked (default : KO NT NR NP NL NS NE)) := linked_isboundt _
  obtain ⟨x, hx, hk, hi⟩ :=
    exec_kreach_g (ai := archM leavesLV (restId LV) id) (ti := ti)
      (I := fun _ => ObsInv b1.cfg P) (G := fun _ => GObs b1.cfg) hb h1
      (fun _ => witness_follows) (obsinv_boot h1) hr
  exact ⟨b, x, hr, hx, hk, hi⟩

end P18
