import Sched.PendCores
import Sched.StartedKept
import Sched.SelectAfter
import Sched.NvicRun
open Aeneas Aeneas.Std Result

/-! # The pending bits over an execution: `Taken` and "no Task selected at a supervisor call", derived (2026-11-29)

`Sched/NvicRun.lean` assumes `Taken` at each interrupt entry that
dispatches (the exception number read is the one the interrupt controller
selected, against the execution priority of Thread mode under the
Kernel's BASEPRI, and the vector of the Task `Sched::select` returns was
pending), and `Sched/EntryRun.lean` leaves to `Follows` that
`Sched::select` returns no Task where the run's lock, unlock and
end-of-Job transitions ask it. This file derives both from a model of the
interrupt controller's pending and enable bits over an execution.

**The model.** A machine state (`MS`) is the linked Kernel's state, the
hardware, and whether the last entry ended in the safe state. The
hardware is read through the model the Kernel's actions step: BASEPRI
(`HV`, `HSpec`, `Sched/ArchHw.lean`) and the pending and enable bit of
each exception number (`PV`, `PSpec`, `Sched/PendModel.lean`). One step
(`MStep`) is:

- `env`: Thread mode runs, peripherals raise events. BASEPRI is as it
  was, and no pending bit and no enable bit of a dispatch vector is
  cleared (`EnvHw`). Any other bit may change in any way.
- `irq`: the controller takes exception `n` from Thread mode: `n` is the
  one `Nv.nvicSelects` gives among the pending enabled exceptions against
  the execution priority of Thread mode (no exception active, PRIMASK
  clear, the BASEPRI the hardware holds: `thrExec`); the entry clears no
  pending bit of a dispatch vector but `n`'s, no enable bit, and leaves
  BASEPRI (`TakeHw`, HW-05); `irq_entry_core` is then called with that
  number, a return word that says Thread mode, on the Kernel state the
  exception was taken on.
- `svc`: a supervisor call from Thread mode. The instruction executes
  only when no pending enabled exception has a group priority above the
  execution priority; `svc_core` is called on that state. **The Target
  has an order this step leaves out** (audit of 2026-12-22, M3): a
  Kernel-level interrupt taken between the instruction and its handler
  is served first, and the call is then served on the state that entry
  left, with a dispatch vector pending if the entry released a Task (the
  rig has shown the order, Verification_Plan 11.4, and finding K-40 was a
  defect in it). No execution of this model has such a call. Of one,
  `svc_inv_any` proves that the invariant below is kept; the timing
  statements (`execp_kreach`, `property18_pending`) are not extended to
  it, because the run has no lock, unlock or end of a Job where
  `Sched::select` returns a Task.
- `fault`, `epi`: `fault_core` and `epilogue_core` (an unwind), at any
  point.
- no step follows an entry that ended in the safe state.

The Kernel's own writes of the bits are not assumed: they are the cores'
(`Sched/PendCores.lean`, over the extracted functions).

**The invariant** (`Inv`, kept by every step: `mstep_inv`): BASEPRI is the
value the Kernel's state calls for (A1); every dispatch vector is
enabled; the Kernel is started and not in the safe state; and **the
vector of the Task `Sched::select` returns is pending** (A4).

**Derived.**
- `taken_of_inv`: `Taken` at every `irq` step.
- `none_of_quiet`: `Sched::select` returns no Task on the state a
  supervisor call finds.
- `execp_kreach`: the run of `Sched/KRun.lean` follows every execution of
  the model from the boot state, under `FollowsHw`: `FollowsSel` with the
  lock, the unlock and the supervisor call's end of a Job asked only
  where `Sched::select` returns no Task (`FollowsSel.hw`: it is the
  weaker assumption).
- `execp_execn`: every execution of the model is an `ExecN` of
  `Sched/NvicRun.lean`: its interrupt entries carry `Taken`.
- `property18_pending`: Property 18 at every state of an execution of the
  model, with no `Taken` and under `FollowsHw`.

**What the model does not have: an exception taken at a stub's entry
instruction** (Verification_Plan 5.8a). Every entry of the model is taken
from Thread mode and its core is called on the Kernel state the exception
was taken on. On the Target a Kernel-level interrupt can be taken between
a dispatch stub's exception entry and its first instruction; if it
releases a Task of a higher Priority, the stub's core then finds a state
on which `Sched::select` returns that other Task, and dispatches its own
(it checks `eligible`, which still holds). `Taken` is false on the state
that entry finds (`not_taken_of_select_ne`), and the run of
`Sched/KRun.lean` has no transition for that dispatch. So the statements
here are of executions without such an entry, and are not extended to the
others by assuming more.

- `start_inv`, `property18_from_start`: the invariant holds at the state
  the start entry leaves, so the first state of an execution needs no
  assumption but that the boot left every dispatch vector enabled.

Assumed: the trait's contract for the bits (`HSpec`, `PSpec`; the second
is not proven of the Target's implementation); the tables (`TabOk`, with
`Nv.VectorsOk`: what the Kernel's boot check `vectors_ok` compares, not
derived here); `Nv.LevelsOk`; that the boot left every dispatch vector
enabled (`Sched/ArchHwBootRet.lean` proves it on another reading of the
same bits, not joined here); the steps' statements about the hardware
(`EnvHw`, `TakeHw`, the controller's selection, the supervisor call's
condition, and that the entries of an execution are those steps);
`FollowsHw`.

The calls asked of the run (2026-12-11, evening): the `Follows*`
structures take a relation `G` of the transitions asked of the run
(`Sched/EntryRun.lean`). The theorems stated before that date are stated
with every transition in `G` (`fun _ _ => True`) and say what they said;
`execp_kreach_g`, `property18_pending_g` and `property18_from_start_g`
are the theorems for one execution, with an invariant and a relation for
each position (`RunG`, `StepOk`), from the step lemma `mstep_follows`,
which serves both.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-! ## `Taken` fails where `select` returns another Task -/

/-- **`Taken` is false at the entry of a Task's vector on a state where
R7.1 admits the Task and `Sched::select` returns another.** (The state a
dispatch stub's core finds after a Kernel-level entry, taken at the stub's
entry instruction, released a Task of a higher Priority.) -/
theorem not_taken_of_select_ne {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (w : Wf cfg P st) (hNT : NT.val ≤ 256) (hl : Nv.LevelsOk cfg)
    {vector group : Nat → Nat} (hv : Nv.VectorsOk cfg vector group)
    {t u : U8} (he : Elig cfg st.s t.val)
    (hu : logic.sched.Sched.select st.s cfg = ok (some u)) (hne : u ≠ t) :
    ¬ Taken cfg st.s vector group (vector t.val) := by
  rintro ⟨pending, hp, hsel⟩
  have h := Nv.taken_is_select w hNT hl hv hp he hsel
  rw [hu] at h
  exact hne (Option.some.inj (ok_inj h))

/-! ## The tables -/

/-- The vector tables, as these statements read them: a number bound to
the dispatch of a Task is that Task's vector; the vector `dispatch_vector`
gives a Task of the configuration (an identifier below `nt`) is bound to
its dispatch; a sporadic Task's intake vector is bound to no dispatch.
(Verus: `tables_wf`, which the boot check `vectors_ok` establishes.)

Until 2026-12-02 the second clause was stated of every 8-bit identifier.
The generated `dispatch_vector` answers 0 for an identifier that is not a
Task's (since 2026-11-20; before, it failed), and 0 is bound to no
dispatch, so no generated configuration satisfied the clause and every
theorem with `TabOk` among its hypotheses said nothing of them. It is
bounded now, as `tables_wf` is, and the theorems use it only of the Task
`Kernel::settle` selected (`bound_settle_lt`). -/
structure TabOk (ti : arch.cm4.entry.Tables T) (tables : T) (vector : Nat → Nat) (nt : Nat) :
    Prop where
  bind_vec : ∀ (n : U16) (t : U8),
    ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) → vector t.val = n.val
  vec_bind : ∀ (t : U8) (v : U16), t.val < nt → ti.dispatch_vector tables t = ok v →
    ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t)
  intake_bind : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) →
    ∀ u, ti.binding tables v ≠ ok (arch.cm4.entry.Binding.Dispatch u)

/-- An exception number the tables bind to the dispatch of a Task. -/
def DV (ti : arch.cm4.entry.Tables T) (tables : T) (n : Nat) : Prop :=
  ∃ (m : U16) (t : U8), m.val = n ∧ ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t)

theorem dv_bound {tables : T} (n : U16) (h : DV ti tables n.val) :
    ∃ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) := by
  obtain ⟨m, t, hm, hb⟩ := h
  have : m = n := by scalar_tac
  exact ⟨t, this ▸ hb⟩

theorem dv_intake {tables : T} {vector : Nat → Nat} {nt : Nat} (htab : TabOk ti tables vector nt) :
    ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ DV ti tables v.val := by
  intro t v h hd
  obtain ⟨u, hu⟩ := dv_bound v hd
  exact htab.intake_bind t v h u hu

theorem dv_dispatch {tables : T} {vector : Nat → Nat} {nt : Nat}
    (htab : TabOk ti tables vector nt) :
    ∀ (t : U8) (v : U16), t.val < nt → ti.dispatch_vector tables t = ok v → DV ti tables v.val :=
  fun t v hlt h => ⟨v, t, rfl, htab.vec_bind t v hlt h⟩

/-! ## The machine -/

/-- A machine state: the linked Kernel's state, the hardware, and whether
the last entry ended in the safe state. -/
structure MS (NT NR NP NL NS NE : Usize) (A : Type) where
  b : arch.bound.Bound NT NR NP NL NS NE
  hw : A
  safe : Bool

/-- Exception `m` is pending and enabled. -/
def PE (pv : A → PV) (hw : A) (m : Nat) : Prop := (pv hw).pend m = true ∧ (pv hw).en m = true

/-- The execution priority of Thread mode (HW-02): no exception active,
PRIMASK clear, the BASEPRI the hardware holds. -/
def thrExec (hv : A → HV) (hw : A) : Nat := Nv.execPrio ∅ (hv hw).basepri false

/-- What Thread mode and the peripherals do to the hardware between two
Kernel entries: BASEPRI is as it was, and no pending bit and no enable bit
of an exception number in `D` is cleared. -/
def EnvHw (hv : A → HV) (pv : A → PV) (D : Nat → Prop) (hw hw1 : A) : Prop :=
  (hv hw1).basepri = (hv hw).basepri ∧ PK D pv hw1 hw

/-- What the exception entry of `n` does to the hardware (HW-05): BASEPRI
is as it was, no enable bit of an exception number in `D` is cleared, and
no pending bit of one but `n`'s. -/
def TakeHw (hv : A → HV) (pv : A → PV) (D : Nat → Prop) (n : Nat) (hw hw1 : A) : Prop :=
  (hv hw1).basepri = (hv hw).basepri ∧
  ∀ m, D m → (m ≠ n → (pv hw).pend m = true → (pv hw1).pend m = true) ∧
    ((pv hw).en m = true → (pv hw1).en m = true)

/-- One step of the machine. -/
inductive MStep (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MS NT NR NP NL NS NE A → MS NT NR NP NL NS NE A → Prop
  | env (σ : MS NT NR NP NL NS NE A) (hw1 : A) (hs : σ.safe = false)
      (he : EnvHw hv pv (DV ti tables) σ.hw hw1) :
      MStep ki ai ti tables hv pv group σ { σ with hw := hw1 }
  | irq (σ : MS NT NR NP NL NS NE A) (hs : σ.safe = false) (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (state st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables state ipsr psp control er
        = ok ((plan, safe), b', hw', st')) :
      MStep ki ai ti tables hv pv group σ ⟨b', hw', safe⟩
  | svc (σ : MS NT NR NP NL NS NE A) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (state st' : arch.cm4.plan.ArchState) (frame frame' : Array U32 8#usize) (number : U8)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.svc_core ki ai ti σ.b σ.hw tables state frame number
        = ok ((r, safe), b', hw', st', frame')) :
      MStep ki ai ti tables hv pv group σ ⟨b', hw', safe⟩
  | fault (σ : MS NT NR NP NL NS NE A) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (kind : U8) (ink : Bool)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.fault_core ki ai ti σ.b σ.hw tables state kind ink
        = ok ((r, safe), b', hw', st')) :
      MStep ki ai ti tables hv pv group σ ⟨b', hw', safe⟩
  | epi (σ : MS NT NR NP NL NS NE A) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (n : U32)
      (plan : U32 × U32 × U32 × U32) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.epilogue_core ki ai ti σ.b σ.hw tables state n
        = ok ((plan, safe), b', hw', st')) :
      MStep ki ai ti tables hv pv group σ ⟨b', hw', safe⟩
  -- 2026-12-03: the entry's observation of the time base, the step each
  -- entry shell takes before its core (`observe_core`). The hardware's
  -- state is as it was.
  | obs (σ : MS NT NR NP NL NS NE A) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStep ki ai ti tables hv pv group σ ⟨b', σ.hw, false⟩

/-- The states an execution of the machine reaches from `σ1`. -/
inductive ExecP (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MS NT NR NP NL NS NE A → Prop
  | first : ExecP ki ai ti tables hv pv group σ1 σ1
  | step (σ σ' : MS NT NR NP NL NS NE A) (h : ExecP ki ai ti tables hv pv group σ1 σ)
      (hs : MStep ki ai ti tables hv pv group σ σ') : ExecP ki ai ti tables hv pv group σ1 σ'

/-- **The invariant of an execution**, at a state whose last entry did not
end in the safe state: BASEPRI is the value the Kernel's state calls for
(A1); every dispatch vector is enabled; the Kernel is not in the safe
state and is started; the vector of the Task `Sched::select` returns is
pending (A4). -/
structure Inv (ti : arch.cm4.entry.Tables T) (tables : T) (hv : A → HV) (pv : A → PV)
    (vector : Nat → Nat) (σ : MS NT NR NP NL NS NE A) : Prop where
  a1 : (hv σ.hw).basepri = bpB σ.b
  en : ∀ n, DV ti tables n → (pv σ.hw).en n = true
  ns : σ.b.kernel.safe_state = false
  st : σ.b.kernel.started = true
  sel : ∀ t : U8, logic.sched.Sched.select σ.b.kernel.sched σ.b.cfg = ok (some t) →
    ∃ v : U16, v.val = vector t.val ∧
      ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t) ∧ (pv σ.hw).pend v.val = true

variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-! ## `Taken`, and no Task selected at a supervisor call -/

/-- **`Taken`, derived.** At a state of an execution where the invariant
holds, the exception the controller selects among the pending enabled
ones against the execution priority of Thread mode was taken as `Taken`
says. -/
theorem taken_of_inv {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (w : Wf cfg P st) (hs : st.s = σ.b.kernel.sched)
    (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg) (hi : Inv ti tables hv pv vector σ) {n : Nat}
    (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n) :
    Taken σ.b.cfg σ.b.kernel.sched vector group n := by
  refine ⟨PE pv σ.hw, fun t ht => ?_, ?_⟩
  · obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel t ht
    rw [← hv1]
    exact ⟨hv3, hi.en _ ⟨v, t, rfl, hv2⟩⟩
  · have e := bpB_dispatchExec w hc hs hl
    unfold thrExec at hsel
    rw [hi.a1, e, ← hc] at hsel
    exact hsel

/-- **No Task is selected on the state a supervisor call finds.** Where
the invariant holds and no pending enabled exception has a group priority
above the execution priority of Thread mode, `Sched::select` returns no
Task. -/
theorem none_of_quiet {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (hNT : NT.val ≤ 256) (w : Wf cfg P st)
    (hs : st.s = σ.b.kernel.sched) (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (hi : Inv ti tables hv pv vector σ)
    (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw)) :
    logic.sched.Sched.select σ.b.kernel.sched cfg = ok none := by
  obtain ⟨o, ho⟩ := select_returns st.s cfg w.depth_le w.stk_lt hNT
  rw [hs] at ho
  cases o with
  | none => exact ho
  | some t =>
    exfalso
    have hsrp := select_srp hNT ho
    rw [← hs] at hsrp
    have he := hsrp.1
    have ht : t.val < NT.val := he.1
    have hrt : rel st.s t.val = 1 := (elig_views.mp he).2.1
    obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel t (hc ▸ ho)
    have hpe : PE pv σ.hw (vector t.val) := by
      rw [← hv1]; exact ⟨hv3, hi.en _ ⟨v, t, rfl, hv2⟩⟩
    refine hq _ hpe ?_
    have e := bpB_dispatchExec w hc hs hl
    unfold thrExec
    rw [hi.a1, e, hvo.2 t.val ht, ← hs]
    exact (Nv.dispatch_takes_iff_elig w hl ht hrt).mpr he

/-! ## The invariant is kept -/

theorem dispatch_safe {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {pc : U32}
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') : k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.dispatch at h
  peel h
  all_goals rw [arm_budget_safe (by assumption)]

/-- The linked `svc_lock`: nothing, or `Kernel::svc_lock`. -/
theorem bound_lock_cases (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    {r : U8} {v : Bool} (h : ki.svc_lock b r = ok (v, b')) :
    b' = b ∨ ∃ k, logic.kernel.Kernel.svc_lock b.kernel b.cfg r = ok (v, k) ∧
      b' = { b with kernel := k } := by
  rw [hb.svc_lock] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock at h
  split at h
  · have h := ok_inj h; cases h; exact Or.inl rfl
  · simp only [lift, bind_ok] at h
    split at h
    · have h := ok_inj h; cases h; exact Or.inl rfl
    · simp only [bind_eq_ok] at h
      obtain ⟨⟨v1, k⟩, hk, h⟩ := h
      have h := ok_inj h; cases h
      exact Or.inr ⟨k, hk, rfl⟩

/-- A Task the linked `settle` selects is one of the configuration's. -/
theorem bound_settle_lt (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {b b1 : arch.bound.Bound NT NR NP NL NS NE} {t : U8} {q : Bool}
    (h : ki.settle b = ok ((some t, q), b1)) : t.val < NT.val := by
  rw [hb.settle] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at h
  simp only [bind_eq_ok] at h
  obtain ⟨⟨x, k1⟩, hk1, h⟩ := h
  have h := ok_inj h
  have ex : x = (some t, q) := congrArg Prod.fst h
  subst ex
  exact settle_sel_lt hNT hk1 t rfl

/-- `dv_dispatch` in the form `apply_core_pends` takes: of the Task the
linked `settle` selected. -/
theorem dv_selected {vector : Nat → Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {tables : T} (htab : TabOk ti tables vector NT.val)
    {b : arch.bound.Bound NT NR NP NL NS NE} :
    ∀ (t : U8) (v : U16), (∃ q k1, ki.settle b = ok ((some t, q), k1)) →
      ti.dispatch_vector tables t = ok v → DV ti tables v.val :=
  fun t v ⟨_, _, hs⟩ h => dv_dispatch htab t v (bound_settle_lt hb hNT hs) h

/-- The invariant at a state whose Kernel state the last `apply_core` of
an entry returned, not in the safe state. -/
theorem inv_last [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (hla : LastApply ki ai ti (DV ti tables) pv tables false b' hw')
    (hst : b'.kernel.started = true) (hen : ∀ n, DV ti tables n → (pv hw').en n = true)
    (ha1 : (hv hw').basepri = bpB b') : Inv ti tables hv pv vector ⟨b', hw', false⟩ := by
  obtain ⟨ka, hwa, hwb, sa, sb, happ, hpk⟩ := hla
  obtain ⟨_, hsafe, sel, q, kb1, hsetb, hp⟩ :=
    apply_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) (dv_selected hb hNT htab) happ
  obtain ⟨hcfg, r, k1, hset, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, k1, hset, hacks⟩
  have hsch : b'.kernel.sched = ka.kernel.sched := kapplied_sched ⟨r, k1, hset, hacks⟩
  rw [hb.safe_state] at hsafe
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.safe_state at hsafe
  have hns : b'.kernel.safe_state = false := ok_inj hsafe
  rw [hb.settle] at hsetb
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at hsetb
  simp only [bind_eq_ok] at hsetb
  obtain ⟨⟨x, k1'⟩, hk1, hsetb⟩ := hsetb
  have hsetb := ok_inj hsetb
  have ex : x = (sel, q) := congrArg Prod.fst hsetb
  subst ex
  have hsel := settle_sel hk1 (hfl.2 ▸ hns) (hfl.1 ▸ hst)
  refine ⟨ha1, hen, hns, hst, fun t ht => ?_⟩
  dsimp only at ht ⊢
  have hlt : t.val < NT.val := sel_lt hNT ht rfl
  rw [hsch, hcfg, hsel] at ht
  obtain ⟨v, hv1, hv2⟩ := hp t (ok_inj ht)
  have hbd := htab.vec_bind t v hlt hv1
  exact ⟨v, (htab.bind_vec v t hbd).symm, hbd, (hpk v.val ⟨v, t, rfl, hbd⟩).1 hv2⟩

/-- The start entry: no bit of `D` is cleared, and the Kernel state it
leaves is the one its `apply_core` returned, called on the state
`KernelOps::start` left. -/
theorem start_core_last [PSpec ai pv] {D : Nat → Prop}
    (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.start_core ki ai ti b hw tables s = ok (safe, b', hw', s')) :
    PK D pv hw' hw ∧ LastApply ki ai ti D pv tables safe b' hw' ∧
      ∃ b1 hwa hwb sa sb, ki.start b = ok b1 ∧
        arch.cm4.entry.apply_core ki ai ti b1 hwa tables sa = ok (safe, b', hwb, sb) := by
  unfold arch.cm4.entry.start_core at h
  peel h
  all_goals exact ⟨by pk_close, ⟨_, _, _, _, _, by assumption, by pk_close⟩,
    _, _, _, _, _, by assumption, by assumption⟩

/-- The linked `start` leaves the Kernel started. -/
theorem bound_start_started (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (h : ki.start b = ok b') : b'.kernel.started = true := by
  rw [hb.start] at h
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start at h
  split at h
  · have h := ok_inj h; subst h; assumption
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact start_started hk

/-- **The start entry establishes the invariant.** When the start entry
does not end in the safe state and found every dispatch vector enabled
(the boot's `boot_vectors`), the invariant holds at the state it leaves:
that state is the first state of an execution. -/
theorem start_inv [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.start_core ki ai ti b hw tables s = ok (false, b', hw', s'))
    (hen : ∀ n, DV ti tables n → (pv hw).en n = true) :
    Inv ti tables hv pv vector ⟨b', hw', false⟩ := by
  have : KBp ki bpB := bound_kbp hb
  obtain ⟨hpk, hla, b1, hwa, hwb, sa, sb, hst, happ⟩ :=
    start_core_last (D := DV ti tables) (pv := pv) (dv_intake htab) h
  have ha := (start_core_a1 (hv := hv) (bp := bpB) h).1 rfl
  have hs1 : b1.kernel.started = true := bound_start_started hb hst
  obtain ⟨_, r, k1, hset, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, k1, hset, hacks⟩
  exact inv_last hb hNT htab hla (hfl.1.trans hs1) (fun n hn => (hpk n hn).2 (hen n hn)) ha

/-- The invariant at a state with the same Kernel state, when no bit of a
dispatch vector was cleared. -/
theorem inv_same {σ : MS NT NR NP NL NS NE A} (hi : Inv ti tables hv pv vector σ) {hw' : A}
    (hpk : PK (DV ti tables) pv hw' σ.hw) (ha1 : (hv hw').basepri = bpB σ.b) :
    Inv ti tables hv pv vector ⟨σ.b, hw', false⟩ := by
  refine ⟨ha1, fun n hn => (hpk n hn).2 (hi.en n hn), hi.ns, hi.st, fun t ht => ?_⟩
  obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel t ht
  exact ⟨v, hv1, hv2, (hpk v.val ⟨v, t, rfl, hv2⟩).1 hv3⟩

/-- The invariant at a state on which `Sched::select` returns no Task. -/
theorem inv_none {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (ha1 : (hv hw').basepri = bpB b') (hen : ∀ n, DV ti tables n → (pv hw').en n = true)
    (hns : b'.kernel.safe_state = false) (hst : b'.kernel.started = true)
    (hn : logic.sched.Sched.select b'.kernel.sched b'.cfg = ok none) :
    Inv ti tables hv pv vector ⟨b', hw', false⟩ := by
  refine ⟨ha1, hen, hns, hst, fun t ht => ?_⟩
  dsimp only at ht
  rw [hn] at ht
  cases ok_inj ht

/-- The observation leaves the safe-state flag. -/
theorem observe_safe {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') : k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.observe at h
  split at h <;> (cases ok_inj h; rfl)

/-- The observation leaves the BASEPRI value the Kernel's state calls for. -/
theorem bobserve_bpB {b b' : arch.bound.Bound NT NR NP NL NS NE} {now : U64}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b') :
    bpB b' = bpB b := by
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k h
  have hs := observe_sched hk
  have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b'
      = arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now b := by
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.basepri_now
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.top_priority
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.ceiling
    rw [hc, hs]
  unfold bpB
  rw [e]

/-- **The observation keeps the invariant**: the hardware is as it was, and
of the Kernel only the reading changed. -/
theorem obs_inv {σ : MS NT NR NP NL NS NE A} {b' : arch.bound.Bound NT NR NP NL NS NE} {now : U64}
    (hi : Inv ti tables hv pv vector σ)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe σ.b now = ok b') :
    Inv ti tables hv pv vector ⟨b', σ.hw, false⟩ := by
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k h
  have hs := observe_sched hk
  refine ⟨?_, hi.en, ?_, ?_, fun t ht => ?_⟩
  · show (hv σ.hw).basepri = bpB b'
    rw [bobserve_bpB h]; exact hi.a1
  · show b'.kernel.safe_state = false
    rw [observe_safe hk]; exact hi.ns
  · show b'.kernel.started = true
    rw [observe_sk hk]; exact hi.st
  · dsimp only at ht ⊢
    rw [hs, hc] at ht
    exact hi.sel t ht

set_option maxHeartbeats 1600000 in
/-- **A supervisor call keeps the invariant on any state where it holds**
(audit of 2026-12-22, M3). Nothing is supposed of what is pending when
the call is served: `svc_core`, called on a state where BASEPRI is the
value the Kernel's state calls for and the vector of the Task
`Sched::select` returns is pending, leaves such a state, also when a
dispatch vector the controller would take is pending. That is the order
the Target has when a Kernel-level interrupt is taken between the `svc`
instruction and its handler and releases a Task (the order of finding
K-40). The step `MStep.svc` has no such call (`hq`), and the run of
`Sched/KRun.lean` has no transition for a lock, an unlock or a Job's end
served where `Sched::select` returns a Task, so `execp_kreach` and
`property18_pending` say nothing of an execution with one; this theorem
is what holds of it here. -/
theorem svc_inv_any [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {σ : MS NT NR NP NL NS NE A} (hi : Inv ti tables hv pv vector σ)
    {state st2 : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : U32} {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (he : arch.cm4.entry.svc_core ki ai ti σ.b σ.hw tables state frame number
      = ok ((r, false), b', hw', st2, frame')) :
    Inv ti tables hv pv vector ⟨b', hw', false⟩ := by
  have : KBp ki bpB := bound_kbp hb
  have hp := svc_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) he
  have ha := (svc_core_a1 (hv := hv) (bp := bpB) he).2 rfl hi.a1
  have hstd : b'.kernel.started = true :=
    coreret_started (ai := ai) (ti := ti) hb
      (Or.inl ⟨σ.hw, hw', tables, state, st2, frame, frame', number, (r, false), he⟩) hi.st
  have hen : ∀ n, DV ti tables n → (pv hw').en n = true :=
    fun n hn => (hp.1 n hn).2 (hi.en n hn)
  rcases hp.2 with e | hla
  · subst e; exact inv_same hi hp.1 ha
  · exact inv_last hb hNT htab hla hstd hen ha

set_option maxHeartbeats 1600000 in
/-- **Every step keeps the invariant.** `st` and `st'` are states of the
run with the scheduler states of the two machine states. -/
theorem mstep_inv [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP} {P : Params} (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    {σ σ' : MS NT NR NP NL NS NE A} {st st' : St NT NR NL}
    (w : Wf cfg P st) (hws : st.s = σ.b.kernel.sched) (hc : σ.b.cfg = cfg)
    (w' : Wf cfg P st') (hws' : st'.s = σ'.b.kernel.sched)
    (hi : Inv ti tables hv pv vector σ) (h : MStep ki ai ti tables hv pv group σ σ')
    (hs' : σ'.safe = false) : Inv ti tables hv pv vector σ' := by
  have : KBp ki bpB := bound_kbp hb
  cases h with
  | obs hs b' he =>
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    exact obs_inv hi ho
  | env hw1 hs he =>
    have := inv_same hi he.2 (he.1.trans hi.a1)
    cases σ
    dsimp only at hs' this ⊢
    subst hs'
    exact this
  | svc hs hq state st2 frame frame' number r safe b' hw' he =>
    dsimp only at hs' hws'
    subst hs'
    exact svc_inv_any hb hNT htab hi he
  | fault hs state st2 kind ink r safe b' hw' he =>
    dsimp only at hs' hws'
    subst hs'
    have hp := fault_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) he
    have ha := (fault_core_a1 (hv := hv) (bp := bpB) he).1 rfl
    have hstd : b'.kernel.started = true :=
      coreret_started (ai := ai) (ti := ti) hb
        (Or.inr (Or.inr (Or.inr (Or.inl
          ⟨σ.hw, hw', tables, state, st2, kind, ink, (r, false), he⟩)))) hi.st
    have hen : ∀ n, DV ti tables n → (pv hw').en n = true :=
      fun n hn => (hp.1 n hn).2 (hi.en n hn)
    rcases hp.2 with e | hla
    · subst e; exact inv_same hi hp.1 ha
    · exact inv_last hb hNT htab hla hstd hen ha
  | epi hs state st2 n plan safe b' hw' he =>
    dsimp only at hs' hws'
    subst hs'
    have hp := epilogue_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) he
    have ha := (epilogue_core_a1 (hv := hv) (bp := bpB) he).1 rfl
    have hstd : b'.kernel.started = true :=
      coreret_started (ai := ai) (ti := ti) hb
        (Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
          ⟨σ.hw, hw', tables, state, st2, n, (plan, false), he⟩))))) hi.st
    have hen : ∀ n, DV ti tables n → (pv hw').en n = true :=
      fun n hn => (hp.1 n hn).2 (hi.en n hn)
    rcases hp.2 with e | ⟨sf, hla, hsf⟩
    · subst e; exact inv_same hi hp.1 ha
    · rw [hsf rfl] at hla
      exact inv_last hb hNT htab hla hstd hen ha
  | irq hs n hn0 hsel hw1 ht state st2 ipsr psp control er plan safe b' hw' hip her he =>
    dsimp only at hs' hws'
    subst hs'
    have hp := irq_entry_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab)
      (fun m hm => dv_bound m hm) her he
    have ha := (irq_entry_core_a1 (hv := hv) (bp := bpB) he).2 rfl (ht.1.trans hi.a1)
    have hstd : b'.kernel.started = true :=
      coreret_started (ai := ai) (ti := ti) hb
        (Or.inr (Or.inl ⟨hw1, hw', tables, state, st2, ipsr, psp, control, er, (plan, false), he⟩))
        hi.st
    have hen : ∀ n, DV ti tables n → (pv hw').en n = true :=
      fun m hm => (hp.1 m hm).2 ((ht.2 m hm).2 (hi.en m hm))
    rcases hp.2 with hla | ⟨e, hun⟩ | ⟨t, pc, d0, d1, hbnd, hd, hd0, hd1, hne⟩
    · exact inv_last hb hNT htab hla hstd hen ha
    · -- the Kernel's state is as it was: the vector of `select`'s Task is
      -- still pending, or it is this one, pended again or of a Task not admitted
      subst e
      refine ⟨ha, hen, hi.ns, hi.st, fun u hu => ?_⟩
      obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel u hu
      refine ⟨v, hv1, hv2, ?_⟩
      have hdv : DV ti tables v.val := ⟨v, u, rfl, hv2⟩
      by_cases hvn : v.val = n
      · have ev : v = vecOf ipsr := by scalar_tac
        rcases hun u (ev ▸ hv2) with hpd | h0 | hel
        · rw [hvn, ← hip]; exact hpd
        · exfalso; apply hn0; rw [← hip, h0]; rfl
        · exfalso
          rw [hb.eligible] at hel
          have hne := (eligible_ok (matches_self σ.b) hel).mpr
            (select_srp hNT hu).1
          cases hne
      · exact (hp.1 v.val hdv).1 ((ht.2 v.val hdv).1 hvn hv3)
    · -- a Job was dispatched: it is `select`'s, and `select` then returns none
      obtain ⟨cm, k1, rr, hdk, hset⟩ := bound_dispatch_elig hb hd
      have hsch : b'.kernel.sched = k1.sched := settle_sched hset
      rw [hb.depth] at hd0 hd1
      unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.depth at hd0 hd1
      have hd0 := ok_inj hd0
      have hd1 := ok_inj hd1
      rcases hdk with e | ⟨hstt, hel, hdk⟩
      · exfalso
        apply hne
        rw [← hd1, ← hd0, hsch, e]
      · have htk := taken_of_inv (group := group) w hws hc hl hi hsel
        obtain ⟨pending, hpp, hsl⟩ := htk
        have hvt : vector t.val = n := (htab.bind_vec _ _ hbnd).trans hip
        rw [← hvt, hc, ← hws] at hsl
        rw [hc, ← hws] at hpp hel
        have hst := Nv.taken_is_select w hNT hl hvo hpp hel hsl
        rw [hws] at hst
        rw [hc] at hdk
        have hn := dispatch_then_none hNT w w' hws (hws'.trans hsch) hdk hst
        rw [← hsch, ← hc, ← cm] at hn
        refine inv_none ha hen ?_ hstd hn
        rw [(settle_flags hset).2, dispatch_safe hdk]
        exact hi.ns

/-! ## The run follows an execution -/

/-- `FollowsRest`, with the lock and the unlock asked only where
`Sched::select` returns no Task, and the end of a Job asked in two parts:
where `Sched::select` returns no Task (`ret_none`: the supervisor call's)
and anywhere (`ret`: an unwind's, which the run follows by its transition
for the end of a killed Job's handler). `G` is the relation of the
transitions asked of the run, as in `Follows` (2026-12-11). -/
structure FollowsNone (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (P : Params) : Prop where
  start : ∀ (x : KSt NT NR NP NL NS NE) k', I x → G x.k k' → x.k.started = false →
    logic.kernel.Kernel.start x.k cfg = ok k' → Fol I cfg P x k'
  settle : ∀ (x : KSt NT NR NP NL NS NE) r k', I x → G x.k k' →
    logic.kernel.Kernel.settle x.k cfg = ok (r, k') → Fol I cfg P x k'
  ret : ∀ (x : KSt NT NR NP NL NS NE) ec k', I x → G x.k k' → x.k.sched.depth > 0#usize →
    logic.kernel.Kernel.job_return x.k cfg ec = ok k' → Fol I cfg P x k'
  ret_none : ∀ (x : KSt NT NR NP NL NS NE) ec k', I x → G x.k k' →
    logic.sched.Sched.select x.k.sched cfg = ok none → x.k.sched.depth > 0#usize →
    logic.kernel.Kernel.job_return x.k cfg ec = ok k' → Fol I cfg P x k'
  lock : ∀ (x : KSt NT NR NP NL NS NE) r v k', I x → G x.k k' →
    logic.sched.Sched.select x.k.sched cfg = ok none →
    logic.kernel.Kernel.svc_lock x.k cfg r = ok (v, k') → Fol I cfg P x k'
  unlock : ∀ (x : KSt NT NR NP NL NS NE) r v k', I x → G x.k k' →
    logic.sched.Sched.select x.k.sched cfg = ok none →
    logic.kernel.Kernel.svc_unlock x.k cfg r = ok (v, k') → Fol I cfg P x k'
  observe : ∀ (x : KSt NT NR NP NL NS NE) now k', I x → G x.k k' →
    logic.kernel.Kernel.observe x.k cfg now = ok k' → Fol I cfg P x k'
  charge : ∀ (x : KSt NT NR NP NL NS NE) t rc b, I x → G x.k { x.k with budget := b } →
    logic.budget.Budget.charge x.k.budget t rc = ok b → Fol I cfg P x { x.k with budget := b }
  served : ∀ (x : KSt NT NR NP NL NS NE) (first : Bool) i k', I x → G x.k k' →
    (first = true → Quieted cfg x.k) → SlotDue x.k i →
    logic.kernel.Kernel.serve_slot x.k cfg i = ok k' → Fol I cfg P x k'
  deadline : ∀ (x : KSt NT NR NP NL NS NE) t sd k', I x → G x.k k' →
    logic.kernel.Kernel.deadline_miss x.k cfg t sd = ok k' → Fol I cfg P x k'
  intake : ∀ (x : KSt NT NR NP NL NS NE) t sp now off k', I x → G x.k k' →
    logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k' → Fol I cfg P x k'
  fault : ∀ (x : KSt NT NR NP NL NS NE) kind kn k', I x → G x.k k' →
    logic.kernel.Kernel.fault x.k cfg kind kn = ok k' → Fol I cfg P x k'
  fault_of : ∀ (x : KSt NT NR NP NL NS NE) kind t k', I x → G x.k k' →
    logic.kernel.Kernel.fault_of x.k cfg kind t = ok k' → Fol I cfg P x k'
  record : ∀ (x : KSt NT NR NP NL NS NE) kind t k', I x → G x.k k' →
    logic.kernel.Kernel.record_event x.k cfg kind t = ok k' → Fol I cfg P x k'
  ack_stop : ∀ (x : KSt NT NR NP NL NS NE) p k', I x → G x.k k' →
    logic.kernel.Kernel.ack_stop_dma x.k cfg p = ok k' → Fol I cfg P x k'
  ack_reinit : ∀ (x : KSt NT NR NP NL NS NE) p k', I x → G x.k k' →
    logic.kernel.Kernel.ack_reinit x.k cfg p = ok k' → Fol I cfg P x k'

/-- `FollowsNone`, and the dispatch of the Task `Sched::select` returns. -/
structure FollowsHw (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (P : Params) : Prop extends FollowsNone I G cfg P where
  dispatch : ∀ (x : KSt NT NR NP NL NS NE) t pc k', I x → G x.k k' → x.k.started = true →
    logic.sched.Sched.select x.k.sched cfg = ok (some t) →
    logic.kernel.Kernel.dispatch x.k cfg t pc = ok k' → Fol I cfg P x k'

/-- `FollowsHw` is the weaker assumption. -/
theorem FollowsSel.hw {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {cfg : logic.Config NT NR NP}
    {P : Params} (F : FollowsSel I G cfg P) : FollowsHw I G cfg P where
  start := F.start
  settle := F.settle
  ret := F.ret
  ret_none := fun x ec k' hI hg _ hd h => F.ret x ec k' hI hg hd h
  lock := fun x r v k' hI hg _ h => F.lock x r v k' hI hg h
  unlock := fun x r v k' hI hg _ h => F.unlock x r v k' hI hg h
  observe := F.observe
  charge := F.charge
  served := F.served
  deadline := F.deadline
  intake := F.intake
  fault := F.fault
  fault_of := F.fault_of
  record := F.record
  ack_stop := F.ack_stop
  ack_reinit := F.ack_reinit
  dispatch := F.dispatch

section follows
variable {I : KSt NT NR NP NL NS NE → Prop}
  {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {cfg : logic.Config NT NR NP} {P : Params}

theorem served_fol_n (F : FollowsNone I G cfg P) {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : ServedChain cfg k k') :
    ∀ (x : KSt NT NR NP NL NS NE) (first : Bool), I x → x.k = k →
      (∀ a b, OnServed cfg k k' a b → G a b) →
      (first = true → Quieted cfg k) → Fol I cfg P x k' := by
  induction h with
  | done k => intro x _ hI hk _ _; subst hk; exact Fol.here hI
  | serve k k1 k' i hdue hs rest ih =>
    intro x first hI hk hG hq
    subst hk
    exact (F.served x first i k1 hI (hG _ _ (.here _ _ _ i hdue hs rest)) hq hdue hs).then
      fun y hy hyk => ih y false hy hyk (fun a b h => hG a b (.later _ _ _ i hdue hs h))
        (fun e => by cases e)

theorem kacks_fol_n (F : FollowsNone I G cfg P) {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : KAcks cfg k k') :
    ∀ (x : KSt NT NR NP NL NS NE), I x → x.k = k →
      (∀ a b, OnAcks cfg k k' a b → G a b) → Fol I cfg P x k' := by
  induction h with
  | done k => intro x hI hk _; subst hk; exact Fol.here hI
  | step k k1 k2 k' h1 h2 rest ih =>
    intro x hI hk hG
    subst hk
    have f1 : Fol I cfg P x k1 := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact Fol.here hI
      · exact F.ack_stop x p k1 hI (hG _ _ (.stop _ _ _ _ p h h2 rest)) h
    refine f1.then fun y hy hyk => ?_
    subst hyk
    have f2 : Fol I cfg P y k2 := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact Fol.here hy
      · exact F.ack_reinit y p k2 hy (hG _ _ (.reinit _ _ _ _ p h1 h rest)) h
    exact f2.then fun z hz hzk => ih z hz hzk (fun a b h => hG a b (.later _ _ _ _ h1 h2 h))

theorem kapplied_fol_n (F : FollowsNone I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (h : KApplied cfg x.k k')
    (hG : ∀ a b, OnApplied cfg x.k k' a b → G a b) :
    Fol I cfg P x k' := by
  obtain ⟨r, k1, hs, ha⟩ := h
  exact (F.settle x r k1 hI (hG _ _ (.settle _ _ _ r hs ha)) hs).then fun y hy hyk =>
    kacks_fol_n F ha y hy hyk (fun a b h => hG a b (.acks _ _ _ r hs h))

/-- The run follows the calls of a method other than `dispatch`; a lock
and an unlock where `Sched::select` returns no Task. -/
theorem kw_fol_n (F : FollowsNone I G cfg P) {l : Lbl} (hl : l ≠ .dispatch)
    {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (first : Bool) (hI : I x)
    (hq : first = true → Quieted cfg x.k)
    (ho : logic.sched.Sched.select x.k.sched cfg = ok none ∨ (l ≠ .lock ∧ l ≠ .unlock))
    (h : KW cfg l x.k k') (hG : ∀ a b, OnKW cfg l x.k k' a b → G a b) : Fol I cfg P x k' := by
  cases l with
  | start =>
    rcases h with rfl | ⟨hs, h⟩
    · exact Fol.here hI
    · exact F.start x k' hI (hG _ _ (.start _ _ hs h)) hs h
  | dispatch => exact absurd rfl hl
  | ret =>
    rcases h with rfl | ⟨hd, ec, h⟩
    · exact Fol.here hI
    · rcases ho with hn | _
      · exact F.ret_none x ec k' hI (hG _ _ (.ret _ _ ec hd h)) hn hd h
      · exact F.ret x ec k' hI (hG _ _ (.ret _ _ ec hd h)) hd h
  | lock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact Fol.here hI
    · rcases ho with hn | ⟨c, _⟩
      · exact F.lock x r v k' hI (hG _ _ (.lock _ _ r v h)) hn h
      · exact absurd rfl c
  | unlock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact Fol.here hI
    · rcases ho with hn | ⟨_, c⟩
      · exact F.unlock x r v k' hI (hG _ _ (.unlock _ _ r v h)) hn h
      · exact absurd rfl c
  | intake =>
    rcases h with rfl | ⟨t, sp, now, off, k1, k2, hobs, hk2, hrel⟩
    · exact Fol.here hI
    · have g1 := hG _ _ (.iobs _ k1 k2 _ t sp now off hobs hk2 hrel)
      have g3 := hG _ _ (.irel _ k1 k2 _ t sp now off hobs hk2 hrel)
      have g2 : ∀ sd, logic.kernel.Kernel.deadline_miss k1 cfg t sd = ok k2 → G k1 k2 :=
        fun sd hd => hG _ _ (.idl _ k1 k2 _ t sp now off sd hobs hd hrel)
      refine (F.observe x now k1 hI g1 hobs).then fun y hy hyk => ?_
      subst hyk
      have f2 : Fol I cfg P y k2 := by
        rcases hk2 with rfl | ⟨sd, hd⟩
        · exact Fol.here hy
        · exact F.deadline y t sd k2 hy (g2 sd hd) hd
      refine f2.then fun z hz hzk => ?_
      subst hzk
      exact F.intake z t sp now off k' hz g3 hrel
  | timer =>
    obtain ⟨now, k0, hobs, h⟩ := h
    have g0 := hG _ _ (.tobs _ k0 _ now hobs h)
    refine (F.observe x now k0 hI g0 hobs).then fun y hy hyk => ?_
    subst hyk
    have hq0 : first = true → Quieted cfg y.k := fun e => observe_quieted hobs (hq e)
    rcases h with rfl | ⟨kc, hc, hch⟩
    · exact Fol.here hy
    · have f2 : Fol I cfg P y kc := by
        rcases hc with rfl | ⟨t, rc, b, hc, rfl⟩
        · exact Fol.here hy
        · exact F.charge y t rc b hy (hG _ _ (.tcharge _ _ _ now t rc b hobs hc hch)) hc
      have hqc : first = true → Quieted cfg kc := by
        intro e
        rcases hc with rfl | ⟨t, rc, b, hc, rfl⟩
        · exact hq0 e
        · exact Quieted.frame rfl rfl (hq0 e)
      exact f2.then fun z hz hzk => served_fol_n F hch z first hz hzk
        (fun a b h => hG a b (.tserved _ _ kc _ now hobs hc h)) hqc
  | fault =>
    obtain ⟨kind, kn, h⟩ := h
    exact F.fault x kind kn k' hI (hG _ _ (.fault _ _ kind kn h)) h
  | fault_of =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact Fol.here hI
    · exact F.fault_of x kind t k' hI (hG _ _ (.fault_of _ _ kind t h)) h
  | record =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact Fol.here hI
    · exact F.record x kind t k' hI (hG _ _ (.record _ _ kind t h)) h
  | apply => exact kapplied_fol_n F hI h (fun a b h => hG a b (.apply _ _ h))

/-- The run follows a path with no dispatch, no lock and no unlock. -/
theorem ksh_fol_n0 (F : FollowsNone I G cfg P) {ls : List Lbl}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KSh cfg ls k k') :
    ∀ (x : KSt NT NR NP NL NS NE) (first : Bool),
      (Lbl.dispatch ∉ ls ∧ Lbl.lock ∉ ls ∧ Lbl.unlock ∉ ls) → I x → x.k = k →
      (∀ a b, OnKSh cfg ls k k' a b → G a b) →
      (first = true → Quieted cfg k) → Fol I cfg P x k' := by
  induction h with
  | nil k => intro x _ _ hI hk _ _; subst hk; exact Fol.here hI
  | cons l ls k k1 k' h1 hrest ih =>
    intro x first hnd hI hk hG hq
    subst hk
    have hl : l ≠ .dispatch := fun e => hnd.1 (by rw [e]; exact List.mem_cons_self)
    have hl1 : l ≠ .lock := fun e => hnd.2.1 (by rw [e]; exact List.mem_cons_self)
    have hl2 : l ≠ .unlock := fun e => hnd.2.2 (by rw [e]; exact List.mem_cons_self)
    exact (kw_fol_n F hl first hI hq (Or.inr ⟨hl1, hl2⟩) h1
      (fun a b h => hG a b (.head _ _ _ k1 _ h hrest))).then fun y hy hyk =>
      ih y false ⟨fun m => hnd.1 (List.mem_cons_of_mem _ m),
        fun m => hnd.2.1 (List.mem_cons_of_mem _ m),
        fun m => hnd.2.2 (List.mem_cons_of_mem _ m)⟩ hy hyk
        (fun a b h => hG a b (.tail _ _ _ k1 _ h1 h)) (fun e => by cases e)

/-- The run follows a path with no dispatch whose first item is called
where `Sched::select` returns no Task, and that has no lock and no unlock
after it. -/
theorem ksh_fol_n (F : FollowsNone I G cfg P) {ls : List Lbl}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KSh cfg ls k k')
    (x : KSt NT NR NP NL NS NE)
    (hnd : Lbl.dispatch ∉ ls ∧ Lbl.lock ∉ ls.tail ∧ Lbl.unlock ∉ ls.tail) (hI : I x)
    (hk : x.k = k) (hG : ∀ a b, OnKSh cfg ls k k' a b → G a b) (hq : Quieted cfg k)
    (hn : logic.sched.Sched.select k.sched cfg = ok none) : Fol I cfg P x k' := by
  cases h with
  | nil => subst hk; exact Fol.here hI
  | cons l ls _ k1 _ h1 h2 =>
    subst hk
    have hl : l ≠ .dispatch := fun e => hnd.1 (by rw [e]; exact List.mem_cons_self)
    exact (kw_fol_n F hl true hI (fun _ => hq) (Or.inl hn) h1
      (fun a b h => hG a b (.head _ _ _ k1 _ h h2))).then fun y hy hyk =>
      ksh_fol_n0 F h2 y false ⟨fun m => hnd.1 (List.mem_cons_of_mem _ m), hnd.2.1, hnd.2.2⟩
        hy hyk (fun a b h => hG a b (.tail _ _ _ k1 _ h1 h)) (fun e => by cases e)

end follows

/-- The paths of an entry that have no dispatch, no lock and no unlock. -/
def ENTRYQ : List (List Lbl) :=
  [[], [.apply], [.fault, .apply], [.intake, .apply], [.record, .apply], [.fault_of, .apply],
   [.ret, .apply], [.ret, .apply, .fault, .apply], [.fault, .intake, .apply], [.timer, .apply]]

theorem entryq_ok : ∀ ls, ls ∈ ENTRYQ →
    Lbl.dispatch ∉ ls ∧ Lbl.lock ∉ ls ∧ Lbl.unlock ∉ ls := by decide

/-- The paths of a supervisor call. -/
def SVCP : List (List Lbl) :=
  [[], [.apply], [.fault, .apply], [.intake, .apply], [.record, .apply], [.fault_of, .apply],
   [.ret, .apply], [.lock, .apply], [.unlock, .apply]]

theorem svcp_ok : ∀ ls, ls ∈ SVCP →
    Lbl.dispatch ∉ ls ∧ Lbl.lock ∉ ls.tail ∧ Lbl.unlock ∉ ls.tail := by decide

theorem en_follows_q {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {P : Params} (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} (F : FollowsNone I G b.cfg P)
    (h : En ki ENTRYQ b b') (hG : EOk G b.cfg b.kernel b'.kernel)
    {x : KSt NT NR NP NL NS NE} (first : Bool) (hI : I x)
    (hx : x.k = b.kernel) (hq : first = true → Quieted b.cfg b.kernel) :
    b'.cfg = b.cfg ∧ Fol I b.cfg P x b'.kernel := by
  obtain ⟨ls, hm, hs⟩ := h
  obtain ⟨c, d⟩ := sh_ksh hb hs
  exact ⟨c, ksh_fol_n0 F d x first (entryq_ok ls hm) hI hx (hG ls) hq⟩

theorem en_follows_svc {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {P : Params} (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} (F : FollowsNone I G b.cfg P)
    (h : En ki SVCP b b') (hG : EOk G b.cfg b.kernel b'.kernel)
    {x : KSt NT NR NP NL NS NE} (hI : I x)
    (hx : x.k = b.kernel) (hq : Quieted b.cfg b.kernel)
    (hn : logic.sched.Sched.select b.kernel.sched b.cfg = ok none) :
    b'.cfg = b.cfg ∧ Fol I b.cfg P x b'.kernel := by
  obtain ⟨ls, hm, hs⟩ := h
  obtain ⟨c, d⟩ := sh_ksh hb hs
  exact ⟨c, ksh_fol_n F d x (svcp_ok ls hm) hI hx (hG ls) hq hn⟩

/-- A step of the machine other than `env` is an entry core's return. -/
theorem mstep_coreret {σ σ' : MS NT NR NP NL NS NE A}
    (h : MStep ki ai ti tables hv pv group σ σ') :
    σ'.b = σ.b ∨ CoreRet ki ai ti σ.b σ'.b := by
  cases h with
  | env hw1 hs he => exact Or.inl rfl
  | obs hs b' he =>
    exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inr ⟨σ.hw, he⟩)))))
  | svc hs hq state st2 frame frame' number r safe b' hw' he =>
    exact Or.inr (Or.inl ⟨σ.hw, hw', tables, state, st2, frame, frame', number, (r, safe), he⟩)
  | fault hs state st2 kind ink r safe b' hw' he =>
    exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
      ⟨σ.hw, hw', tables, state, st2, kind, ink, (r, safe), he⟩))))
  | epi hs state st2 n plan safe b' hw' he =>
    exact Or.inr (Or.inr (Or.inr (Or.inr (Or.inr (Or.inl
      ⟨σ.hw, hw', tables, state, st2, n, (plan, safe), he⟩)))))
  | irq hs n hn0 hsel hw1 ht state st2 ipsr psp control er plan safe b' hw' hip her he =>
    exact Or.inr (Or.inr (Or.inl
      ⟨hw1, hw', tables, state, st2, ipsr, psp, control, er, (plan, safe), he⟩))

set_option maxHeartbeats 1600000 in
/-- **The run follows one step of the machine.** From a state of the run
with the Kernel state the step starts from, where the invariant holds. -/
theorem mstep_follows [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP} (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (F : FollowsHw I G cfg P) {σ σ' : MS NT NR NP NL NS NE A}
    {x : KSt NT NR NP NL NS NE} (hx : KReach cfg P x) (hk : x.k = σ.b.kernel)
    (hc : σ.b.cfg = cfg) (hI : I x) (hq : Quieted cfg σ.b.kernel)
    (hi : Inv ti tables hv pv vector σ) (h : MStep ki ai ti tables hv pv group σ σ')
    (hG : EOkD G cfg σ.b.kernel σ'.b.kernel) :
    σ'.b.cfg = cfg ∧ Fol I cfg P x σ'.b.kernel := by
  have w : Wf cfg P x.st := reach_wf (ksim hNT hx)
  have hws : x.st.s = σ.b.kernel.sched := by rw [← hk]
  subst hc
  rcases hG with hG | hG
  swap
  · refine ⟨?_, Direct.fol (by rw [hk]; exact hG) F.toFollowsNone.observe hI⟩
    rcases mstep_coreret h with e | hcr
    · rw [e]
    · exact (coreret_ksh (ai := ai) (ti := ti) hb hcr).1
  cases h with
  | env hw1 hs he => exact ⟨rfl, hk ▸ Fol.here hI⟩
  | obs hs b' he =>
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _, _, n1, _, _, hko⟩ := bobserve_k ho
    have g : G x.k b'.kernel := by
      rw [hk]
      exact hG [.timer] _ _ (.head _ _ _ b'.kernel _ (.tobs _ _ _ n1 hko (Or.inl rfl)) (.nil _))
    exact ⟨hcf, F.toFollowsNone.observe x n1 b'.kernel hI g (by rw [hk]; exact hko)⟩
  | svc hs hqq state st2 frame frame' number r safe b' hw' he =>
    have hn := none_of_quiet hNT w hws rfl hl hvo hi hqq
    exact en_follows_svc hb F.toFollowsNone ((svc_core_sh ki ai ti he).mono (by decide)) hG hI hk
      hq hn
  | fault hs state st2 kind ink r safe b' hw' he =>
    exact en_follows_q hb F.toFollowsNone ((fault_core_sh ki ai ti he).mono (by decide)) hG true
      hI hk (fun _ => hq)
  | epi hs state st2 n plan safe b' hw' he =>
    exact en_follows_q hb F.toFollowsNone ((epilogue_core_sh ki ai ti he).mono (by decide)) hG
      true hI hk (fun _ => hq)
  | irq hs n hn0 hsel hw1 ht state st2 ipsr psp control er plan safe b' hw' hip her he =>
    rcases irq_entry_core_task ki ai ti he with hen | ⟨t, hbnd, hthr, pc, bm, hd, hen⟩
    · exact en_follows_q hb F.toFollowsNone (hen.mono (by decide)) hG true hI hk (fun _ => hq)
    · obtain ⟨cm, k1, rr, hdk, hset⟩ := bound_dispatch_elig hb hd
      -- the entry read as a path: the dispatch with its `settle`, then the rest
      have hd' : k1 = σ.b.kernel ∨ (σ.b.kernel.started = true ∧
          ∃ t pc, logic.kernel.Kernel.dispatch σ.b.kernel σ.b.cfg t pc = ok k1) := by
        rcases hdk with rfl | ⟨hst, _, hdk⟩
        · exact Or.inl rfl
        · exact Or.inr ⟨hst, t, pc, hdk⟩
      have kw : KW σ.b.cfg .dispatch σ.b.kernel bm.kernel := ⟨k1, rr, hd', hset⟩
      have henq : En ki ENTRYQ bm b' := hen.mono (by decide)
      obtain ⟨ls0, d0⟩ : ∃ ls, KSh σ.b.cfg ls bm.kernel b'.kernel := by
        obtain ⟨ls, _, hs⟩ := henq
        obtain ⟨_, d⟩ := sh_ksh hb hs
        exact ⟨ls, cm ▸ d⟩
      have hGm : EOk G bm.cfg bm.kernel b'.kernel := by
        rw [cm]
        exact fun ls a b h => hG (.dispatch :: ls) a b (.tail _ _ _ bm.kernel _ kw h)
      have f1 : Fol I σ.b.cfg P x k1 := by
        rcases hdk with rfl | ⟨hst, hel, hdk⟩
        · exact hk ▸ Fol.here hI
        · obtain ⟨pending, hpp, hsl⟩ := taken_of_inv (group := group) w hws rfl hl hi hsel
          have g : G x.k k1 := by
            rw [hk]
            exact hG (.dispatch :: ls0) _ _
              (.head _ _ _ bm.kernel _ (.dispatch _ k1 _ rr t pc hst hdk hset) d0)
          have hvt : vector t.val = n := (htab.bind_vec _ _ hbnd).trans hip
          rw [← hvt, ← hws] at hsl
          rw [← hws] at hpp hel
          have hs := Nv.taken_is_select w hNT hl hvo hpp hel hsl
          rw [← hk] at hst hdk
          exact F.dispatch x t pc k1 hI g hst hs hdk
      have g2 : G k1 bm.kernel :=
        hG (.dispatch :: ls0) _ _ (.head _ _ _ bm.kernel _ (.dsettle _ k1 _ rr hd' hset) d0)
      have f2 : Fol I σ.b.cfg P x bm.kernel := f1.then fun y hy hyk => by
        subst hyk
        exact F.settle y rr bm.kernel hy g2 hset
      obtain ⟨y, hs1, hyk, hy⟩ := f2
      have Fm : FollowsNone I G bm.cfg P := cm ▸ F.toFollowsNone
      obtain ⟨c', z, hs2, hzk, hz⟩ :=
        en_follows_q hb Fm henq hGm false hy hyk (fun e => by cases e)
      rw [cm] at hs2
      exact ⟨c'.trans cm, z, hs1.trans hs2, hzk, hz⟩

/-- **The run follows every execution of the machine from the boot
state, and the invariant holds at every state of it.** For every state
`σ` of an execution from `σ1`: the configuration is `σ1`'s, the Kernel is
quieted, a state the run of `Sched/KRun.lean` reaches has `σ`'s Kernel
state and satisfies `I`, and the invariant holds at `σ` unless its last
entry ended in the safe state. No `Taken`; the run is asked to follow a
lock, an unlock and a supervisor call's end of a Job only where
`Sched::select` returns no Task. -/
theorem execp_kreach [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 σ : MS NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecP ki ai ti tables hv pv group σ1 σ) :
    σ.b.cfg = σ1.b.cfg ∧ Quieted σ.b.cfg σ.b.kernel ∧
    ∃ x : KSt NT NR NP NL NS NE, KReach σ1.b.cfg P x ∧ x.k = σ.b.kernel ∧ I x ∧
      (σ.safe = false → Inv ti tables hv pv vector σ) := by
  induction h with
  | first => exact ⟨rfl, new_quieted h1, _, KReach.boot σ1.b.kernel h1, rfl, hI, fun _ => hi1⟩
  | step σ σ' _ hs ih =>
    obtain ⟨c, q, x, hx, hk, hix, hinv⟩ := ih
    have hsafe : σ.safe = false := by cases hs <;> assumption
    have hi := hinv hsafe
    obtain ⟨c', y, hsteps, hyk, hy⟩ :=
      mstep_follows hb hNT hl hvo htab F hx hk c hix (c ▸ q) hi hs eokd_true
    have hy' : KReach σ1.b.cfg P y := hsteps.reach hx
    have q' : Quieted σ'.b.cfg σ'.b.kernel := by
      rcases mstep_coreret hs with e | hcr
      · rw [e]; exact q
      · exact coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    refine ⟨c', q', y, hy', hyk, hy, fun hs' => ?_⟩
    have w : Wf σ1.b.cfg P x.st := reach_wf (ksim hNT hx)
    have w' : Wf σ1.b.cfg P y.st := reach_wf (ksim hNT hy')
    exact mstep_inv hb hNT hl hvo htab w (by rw [← hk]) c w' (by rw [← hyk]) hi hs hs'

/-- **Every execution of the machine is an execution of
`Sched/NvicRun.lean`: its interrupt entries carry `Taken`.** -/
theorem execp_execn [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 σ : MS NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecP ki ai ti tables hv pv group σ1 σ) :
    ExecN ki ai ti tables vector group σ1.b σ.b := by
  induction h with
  | first => exact .first
  | step σ σ' hp hs ih =>
    obtain ⟨c, _, x, hx, hk, _, hinv⟩ := execp_kreach hb hNT hl hvo htab h1 hi1 F hI hp
    have hsafe : σ.safe = false := by cases hs <;> assumption
    have hi := hinv hsafe
    have w : Wf σ1.b.cfg P x.st := reach_wf (ksim hNT hx)
    cases hs with
    | env hw1 hs he => exact ih
    | obs hs b' he =>
      exact .other _ _ ih (Or.inr (Or.inr (Or.inr (Or.inr ⟨σ.hw, he⟩))))
    | svc hs hq state st2 frame frame' number r safe b' hw' he =>
      exact .other _ _ ih (Or.inl ⟨σ.hw, hw', tables, state, st2, frame, frame', number, _, he⟩)
    | fault hs state st2 kind ink r safe b' hw' he =>
      exact .other _ _ ih (Or.inr (Or.inr (Or.inl
        ⟨σ.hw, hw', tables, state, st2, kind, ink, _, he⟩)))
    | epi hs state st2 n plan safe b' hw' he =>
      exact .other _ _ ih (Or.inr (Or.inr (Or.inr (Or.inl
        ⟨σ.hw, hw', tables, state, st2, n, _, he⟩))))
    | irq hs n hn0 hsel hw1 ht state st2 ipsr psp control er plan safe b' hw' hip her he =>
      refine .irq _ _ ih hw1 hw' state st2 ipsr psp control er _ he (fun t _ _ => ?_)
      rw [hip]
      exact taken_of_inv w (by rw [← hk]) c hl hi hsel

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine.** As
`property18_nvic`, with the execution the machine's: no `Taken` is
assumed, and the run is asked to follow a lock, an unlock and a supervisor
call's end of a Job only where `Sched::select` returns no Task
(`FollowsHw`). -/
theorem property18_pending [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {σ1 σ : MS NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot σ1.b.kernel)) (h : ExecP ki ai ti tables hv pv group σ1 σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, x, hx, hk, hi, _⟩ := execp_kreach hb hNT hl hvec htab h1 hi1 F hI h
  exact ⟨x, hk, hi, fun hpos =>
    property18_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hL i v hvd hsched hx hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from the start entry.** `property18_pending` with the
first state the one the start entry leaves: the invariant there is
`start_inv`'s and its scheduler state `start_first`'s. What is asked of the
state the start entry finds: the scheduler state `Sched::new` returns
(`Kernel::init`'s) and every dispatch vector enabled (the boot's). -/
theorem property18_from_start [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {σ : MS NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk b1.cfg) (hvec : Nv.VectorsOk b1.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h0 : logic.sched.Sched.new NL b0.cfg = ok b0.kernel.sched)
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecP ki ai ti tables hv pv group ⟨b1, hw1, false⟩ σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb h0 hstart).2 (start_inv hb hNT htab hstart hen) F hI h

/-- **The run follows every execution of the machine whose calls are
named, and the invariant holds at every state of it** (2026-12-11). As
`execp_kreach`, for an execution of `m` steps of the machine from `σ1`,
each with its calls in `G` and its states handed on (`StepOk`), under
`FollowsHw (I n) (G n)` for each position `n`. -/
theorem execp_kreach_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 σ : MS NT NR NP NL NS NE A}
    {m : Nat}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOk I G σ1.b.cfg n σ.b.kernel σ'.b.kernel) σ1 m σ) :
    σ.b.cfg = σ1.b.cfg ∧ Quieted σ.b.cfg σ.b.kernel ∧
    ∃ x : KSt NT NR NP NL NS NE, KReach σ1.b.cfg P x ∧ x.k = σ.b.kernel ∧ I m x ∧
      (σ.safe = false → Inv ti tables hv pv vector σ) := by
  have := rung_follows (cfg := σ1.b.cfg) (P := P)
    (I := fun n x => KReach σ1.b.cfg P x ∧ I n x)
    (inv := fun σ => σ.b.cfg = σ1.b.cfg ∧ Quieted σ.b.cfg σ.b.kernel ∧
      (σ.safe = false → Inv ti tables hv pv vector σ))
    (kern := fun σ => σ.b.kernel)
    (fun n σ σ' x hinv hs ho hx hk => by
      obtain ⟨c, q, hinv⟩ := hinv
      have hsafe : σ.safe = false := by cases hs <;> assumption
      have hi := hinv hsafe
      obtain ⟨c', y, hsteps, hyk, hy⟩ :=
        mstep_follows hb hNT hl hvo htab (F n) hx.1 hk c hx.2 (c ▸ q) hi hs ho.1
      have hy' : KReach σ1.b.cfg P y := hsteps.reach hx.1
      have q' : Quieted σ'.b.cfg σ'.b.kernel := by
        rcases mstep_coreret hs with e | hcr
        · rw [e]; exact q
        · exact coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
      have w : Wf σ1.b.cfg P x.st := reach_wf (ksim hNT hx.1)
      have w' : Wf σ1.b.cfg P y.st := reach_wf (ksim hNT hy')
      exact ⟨⟨c', q', fun hs' =>
        mstep_inv hb hNT hl hvo htab w (by rw [← hk]) c w' (by rw [← hyk]) hi hs hs'⟩,
        y, hsteps, hyk, hy', ho.2 y hy hyk⟩) h
    ⟨rfl, new_quieted h1, fun _ => hi1⟩ ⟨KReach.boot σ1.b.kernel h1, hI⟩ rfl
  obtain ⟨⟨c, q, hinv⟩, y, _, hyk, hr, hy⟩ := this
  exact ⟨c, q, y, hr, hyk, hy, hinv⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine whose
calls are named** (2026-12-11). As `property18_pending`, for an execution
of `m` steps each with its calls in `G` and its states handed on
(`StepOk`), under `FollowsHw (I n) (G n)` for each position. -/
theorem property18_pending_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
    (hb : IsBoundT ki) {σ1 σ : MS NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOk I G σ1.b.cfg n σ.b.kernel σ'.b.kernel) σ1 m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, x, hx, hk, hi, _⟩ := execp_kreach_g hb hNT hl hvec htab h1 hi1 F hI h
  exact ⟨x, hk, hi, fun hpos =>
    property18_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hL i v hvd hsched hx hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from the start entry, for an execution whose calls are
named** (2026-12-11): `property18_pending_g` with the first state the one
the start entry leaves. -/
theorem property18_from_start_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {σ : MS NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk b1.cfg) (hvec : Nv.VectorsOk b1.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h0 : logic.sched.Sched.new NL b0.cfg = ok b0.kernel.sched)
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOk I G b1.cfg n σ.b.kernel σ'.b.kernel) ⟨b1, hw1, false⟩ m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending_g (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb h0 hstart).2 (start_inv hb hNT htab hstart hen) F hI h

end P18
