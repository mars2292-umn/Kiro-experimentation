import Sched.NvicDefer
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-!
# Nested entries taken by the controller's selection (2026-12-03)

`Sched/NvicDefer.lean`'s machine (`MStepD`) assumes three things of a
dispatch vector taken while a dispatch stub waits: it was enabled, the
exception entry set no enable bit, and its Task's Priority is above the
stub's Task's. This file states the nested take as the entries from Thread
mode are stated, by the controller's selection (`Nv.nvicSelects` against
the execution priority, with the stub's exception active), and derives the
first and the third:

- `execPrio_le_active`: the execution priority is at most the group
  priority of an active exception (HW-02).
- `nest_above`: a dispatch vector the controller selects while the stub of
  another is active is of a Task of a higher Priority (`VectorsOk`'s group
  priorities, `TabOk.bind_vec`, the encoding's order).
- `execs_execd`: every execution of `MStepS` is one of `MStepD`.
- `property18_window_selected`: `property18_window_charged` over `MStepS`.

Still assumed of a nested entry: that the exception entry sets no enable
bit of a dispatch vector (`hne`, HW-05; the Kernel's own writes of the
enable bits are proven on the register model, the hardware's exception
entry is not modelled there), and that the entries are those of the
machine and no others. Handwritten; `MStepS` and the last statement are
generated from `Sched/NvicDefer.lean`'s text. No `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The execution priority is at most the group priority of an active
exception. -/
theorem execPrio_le_active {active : Finset Nat} {g : Nat} (h : g ∈ active) (basepri : Nat)
    (primask : Bool) : Nv.execPrio active basepri primask ≤ g := by
  unfold Nv.execPrio
  have hne : active.Nonempty := ⟨g, h⟩
  rw [dif_pos hne]
  have := Finset.min'_le active g h
  omega

/-- **A dispatch vector the controller selects while another dispatch
stub is active is of a Task of a higher Priority.** -/
theorem nest_above {cfg : logic.Config NT NR NP} (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    {pending : Nat → Prop} {active : Finset Nat} {basepri : Nat} {primask : Bool} {n : Nat}
    {v : U16} (hact : group n ∈ active)
    (hsel : Nv.nvicSelects pending group (Nv.execPrio active basepri primask) v.val)
    (m : U16) (s u : U8) (hm : m.val = n)
    (hbs : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch s))
    (hbu : ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch u)) :
    prio cfg s.val < prio cfg u.val := by
  have hs := hbt m s hbs
  have hu := hbt v u hbu
  have h1 : group v.val < group n :=
    Nat.lt_of_lt_of_le hsel.2.1 (execPrio_le_active hact basepri primask)
  rw [← hm, ← htab.bind_vec m s hbs, ← htab.bind_vec v u hbu, hvo.2 _ hs, hvo.2 _ hu] at h1
  obtain ⟨a1, a7⟩ := hl.1 _ hu
  obtain ⟨b1, b7⟩ := hl.1 _ hs
  exact (Nv.encode_lt a1 a7 b1 b7).mp h1

/-- One step of the machine with the window, as `MStepD`
(`Sched/NvicDefer.lean`), with the controller's selection on a nested
entry in place of two of its three statements: while the stub of exception
number `n` is active (its group priority is among the active ones, `hact`)
the exception taken is the one the controller selects against the
execution priority (`hsel`, HW-02 and HW-05). `hne` stays: the exception
entry sets no enable bit of a dispatch vector. -/
inductive MStepS (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop
  | plain (σ σ' : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (h : MStep ki ai ti tables hv pv group σ σ') :
      MStepS ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨σ', none, a'⟩
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hdv : DV ti tables n) (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) :
      MStepS ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨{ σ with hw := hw1 }, some n, a'⟩
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (active : Finset Nat) (primask : Bool) (hact : group n ∈ active)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group
        (Nv.execPrio active (hv σ.hw).basepri primask) (vecOf ipsr).val) :
      MStepS ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, some n, st'⟩
  | wcore (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a')) :
      MStepS ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, none, a'⟩
  -- 2026-12-03: the entry's observation of the time base (`observe_core`),
  -- taken by the shell of an entry inside the window before its core.
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStepS ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', σ.hw, false⟩, some n, a⟩

/-- The states an execution of that machine reaches from `σ1`. -/
inductive ExecS (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Prop
  | first (a : arch.cm4.plan.ArchState) : ExecS ki ai ti tables hv pv group σ1 ⟨σ1, none, a⟩
  | step (τ τ' : MSL NT NR NP NL NS NE A) (h : ExecS ki ai ti tables hv pv group σ1 τ)
      (hs : MStepS ki ai ti tables hv pv group τ τ') : ExecS ki ai ti tables hv pv group σ1 τ'



/-- **Every execution with nested entries taken by the controller's
selection is one of `Sched/NvicDefer.lean`'s machine.** -/
theorem execs_execd [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P) (FD : FollowsDefer I (fun _ _ => True) σ1.b.cfg P q0)
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecS ki ai ti tables hv pv group σ1 τ) :
    ExecD ki ai ti tables hv pv group σ1 τ := by
  induction h with
  | first a => exact .first a
  | step τ τ' _ hs ih =>
    cases hs with
    | plain σ σ' a a' hm => exact .step _ _ ih (.plain σ σ' a a' hm)
    | wtake σ a a' hsf n hn0 hsel hdv hw1 ht =>
      exact .step _ _ ih (.wtake σ a a' hsf n hn0 hsel hdv hw1 ht)
    | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he hne active
        primask hact hsel =>
      have c : σ.b.cfg = σ1.b.cfg :=
        (execd_kdreach hb hNT hq0 hl hvo htab hbt h1 hi1 F FD hI ih).1
      refine .step _ _ ih (.wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0
        her he (fun _ => hsel.1.2) hne ?_)
      intro m s u hm hbs hbu
      rw [c]
      exact nest_above hl hvo htab hbt hact hsel m s u hm hbs hbu
    | wobs σ n a hsf b' he => exact .step _ _ ih (.wobs σ n a hsf b' he)
    | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      exact .step _ _ ih (.wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip
        her he)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window, the deferred entries charged, nested entries taken by the
controller's selection.** `property18_window_charged` for `MStepS`: that a
dispatch vector taken inside the window was enabled and is of a Task of a
Priority above the stub's Task's is derived, not assumed. -/
theorem property18_window_selected [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecS ki ai ti tables hv pv group σ1 τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  exact property18_window_charged hb tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FD hI
    (execs_execd hb hNT (by
      show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
      omega) hl hvec htab hbt h1 hi1 F FD hI h)

end P18
