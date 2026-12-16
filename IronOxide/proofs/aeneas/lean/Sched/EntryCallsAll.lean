import Sched.EntryCalls
import Sched.ResetChecked
import Sched.DeferBoot
import Sched.LateWindowM
import Sched.ApplyPend
open Aeneas Aeneas.Std Result

/-! # The remaining Property 18 theorems for one execution (2026-12-15)

`Sched/EntryCalls.lean` states Property 18 for one execution whose steps
are given by their calls (`StepOkC`, `StepOkL`), on the four machines. The
theorems of the files that compose those machines were left with every
transition asked of the run, a hypothesis no invariant satisfies where a
Job can lock (`Sched/FollowsFinding.lean`). Here each has the form for one
execution, under an invariant `I n` and a relation `G n` for each step:

- `rungc_rungs`, `rungs_rungd`: an execution of the machine with nested
  entries on the controller's active set (`MStepC`) is one with nested
  entries by the controller's selection (`MStepS`), and that is one of
  `Sched/NvicDefer.lean`'s machine (`MStepD`), step by step, so a
  condition on each step passes through.
- `property18_window_selected_c`, `property18_window_controller_c`,
  `property18_window_from_start_c`, `property18_from_boot_c`,
  `property18_window_from_boot_c`, `property18_from_reset_c`,
  `property18_window_from_reset_c`, `property18_charged_from_reset_c`,
  `property18_selected_from_reset_c`, `property18_of_tables_c`,
  `property18_checked_from_reset_c`, `property18_window_reg_c`.
- `wtake_above_work_c`, `no_low_window_opens_machine_c`,
  `one_low_window_machine_c`: the count of low windows on the machine
  (`Sched/LateWindowM.lean`); `WPathC` is a stretch that begins at step
  `m0` of the execution.

`StepOk` (the condition of 2026-12-11) implies `StepOkC` (`StepOk.calls`),
so these cover the form with that condition. Each has the other hypotheses
and the conclusion of the theorem it is named after. Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {h2 : A → HV2} {vector group : Nat → Nat}

/-! ## The controller's machines are the window's, step by step -/

/-- A step with a nested entry on the controller's active set is one with
a nested entry by its selection. -/
theorem mstepc_msteps {τ τ' : MSL NT NR NP NL NS NE A}
    (h : MStepC ki ai ti tables hv pv group τ τ') : MStepS ki ai ti tables hv pv group τ τ' := by
  cases h with
  | plain σ σ' a a' hm => exact .plain σ σ' a a' hm
  | wtake σ a a' hsf n hn0 hsel hdv hw1 ht => exact .wtake σ a a' hsf n hn0 hsel hdv hw1 ht
  | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he c hc primask hsel =>
    rw [exec_take_thread group c n hc] at hsel
    exact .wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw'
      (takectl_takehw ht) hm0 her he (fun m _ hm => by rw [takectl_en ht] at hm; exact hm)
      {group n} primask (Finset.mem_singleton_self _) hsel
  | wobs σ n a hsf b' he => exact .wobs σ n a hsf b' he
  | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
    exact .wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he

theorem rungc_rungs {ok : Nat → MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop}
    {τ1 τ : MSL NT NR NP NL NS NE A} {m : Nat}
    (h : RunG (MStepC ki ai ti tables hv pv group) ok τ1 m τ) :
    RunG (MStepS ki ai ti tables hv pv group) ok τ1 m τ := by
  induction h with
  | first => exact .first
  | next n s s' _ hs ho ih => exact .next _ _ _ ih (mstepc_msteps hs) ho

/-- **An execution with nested entries by the controller's selection is
one of `Sched/NvicDefer.lean`'s machine**, with the same condition on each
step. As `execs_execd`. -/
theorem rungs_rungd [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {m : Nat}
    {a0 : arch.cm4.plan.ArchState}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (FD : ∀ n, FollowsDefer (I n) (G n) σ1.b.cfg P q0)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepS ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    RunG (MStepD ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ := by
  induction h with
  | first => exact .first
  | next k τ τ' _ hs ho ih =>
    have c : τ.σ.b.cfg = σ1.b.cfg :=
      (execd_kdreach_c hb hNT hq0 hl hvo htab hbt h1 hi1 F FD hI ih).1
    refine .next _ _ _ ih ?_ ho
    cases hs with
    | plain σ σ' a a' hm => exact .plain σ σ' a a' hm
    | wtake σ a a' hsf n hn0 hsel hdv hw1 ht => exact .wtake σ a a' hsf n hn0 hsel hdv hw1 ht
    | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he hne active
        primask hact hsel =>
      refine .wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0
        her he (fun _ => hsel.1.2) hne ?_
      intro m s u hm hbs hbu
      dsimp only at c
      rw [c]
      exact nest_above hl hvo htab hbt hact hsel m s u hm hbs hbu
    | wobs σ n a hsf b' he => exact .wobs σ n a hsf b' he
    | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      exact .wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he

/-! ## The low windows -/

section windows
variable {I : Nat → KSt NT NR NP NL NS NE → Prop}
  {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
  {P : Params} {a0 : arch.cm4.plan.ArchState}

/-- `wtake_above_work` for one execution. -/
theorem wtake_above_work_c [HSpec ai hv] [PSpec ai pv]
    (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {m : Nat}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg P)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ)
    (hw0 : τ.w = none) (hsf : τ.σ.safe = false) {n : Nat}
    (hsel : Nv.nvicSelects (PE pv τ.σ.hw) group (thrExec hv τ.σ.hw) n)
    (hdv : DV ti tables n) {i : Nat} (hw : WorkM σ1.b.cfg P i τ.σ.b.kernel) :
    AboveW ti tables σ1.b.cfg i n := by
  obtain ⟨c, _, y, hy, hk, _, hnone, _⟩ :=
    execl_klreach_c hb hNT hl hvo htab hbt h1 hi1 F FL hI h
  obtain ⟨_, hinv⟩ := hnone hw0
  have hi := hinv hsf
  obtain ⟨m, t, hmn, hbnd⟩ := hdv
  have htn : t.val < NT.val := hbt m t hbnd
  have hvt : vector t.val = n := (htab.bind_vec m t hbnd).trans hmn
  have wf : Wf σ1.b.cfg P y.x.st := lreach_wf (klsim hNT hy)
  have hws : y.x.st.s = τ.σ.b.kernel.sched := by rw [← hk]
  obtain ⟨htk, hmax⟩ := take_of_inv (group := group) hNT wf hws c hl hvo hi htn (hvt ▸ hsel)
  exact ⟨m, t, hmn, hbnd, take_above_work wf htk hmax (hw y hy hk)⟩

/-- `WPath` (`Sched/LateWindowM.lean`) with the condition `ok` on each step
by its position in the execution: the stretch begins at step `m0`, and its
first index is the position it has reached. -/
inductive WPathC (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (cfg : logic.Config NT NR NP) (P : Params)
    (ok : Nat → MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop)
    (i : Nat) (τ0 : MSL NT NR NP NL NS NE A) (m0 : Nat) :
    Nat → List Nat → MSL NT NR NP NL NS NE A → Prop
  | nil : WPathC ki ai ti tables hv pv group cfg P ok i τ0 m0 m0 [] τ0
  | snoc (m : Nat) (l : List Nat) (τ τ' : MSL NT NR NP NL NS NE A)
      (h : WPathC ki ai ti tables hv pv group cfg P ok i τ0 m0 m l τ)
      (hw : WorkM cfg P i τ.σ.b.kernel)
      (hs : MStepL ki ai ti tables hv pv group τ τ') (ho : ok m τ τ') :
      WPathC ki ai ti tables hv pv group cfg P ok i τ0 m0 (m + 1) (l ++ takenM τ τ') τ'

theorem WPathC.run {τ1 : MSL NT NR NP NL NS NE A} {cfg : logic.Config NT NR NP}
    {ok : Nat → MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop}
    {i m0 m : Nat} {τ0 τ : MSL NT NR NP NL NS NE A} {l : List Nat}
    (h : WPathC ki ai ti tables hv pv group cfg P ok i τ0 m0 m l τ)
    (h0 : RunG (MStepL ki ai ti tables hv pv group) ok τ1 m0 τ0) :
    RunG (MStepL ki ai ti tables hv pv group) ok τ1 m τ := by
  induction h with
  | nil => exact h0
  | snoc m l τ τ' _ _ hs ho ih => exact .next _ _ _ ih hs ho

/-- `no_low_window_opens_machine` for one execution. -/
theorem no_low_window_opens_machine_c [HSpec ai hv] [PSpec ai pv]
    (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ0 τ : MSL NT NR NP NL NS NE A} {m0 m : Nat}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg P)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h0 : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m0 τ0)
    {i : Nat} {l : List Nat}
    (h : WPathC ki ai ti tables hv pv group σ1.b.cfg P
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') i τ0 m0 m l τ) :
    ∀ n ∈ l, AboveW ti tables σ1.b.cfg i n := by
  induction h with
  | nil => intro n hn; cases hn
  | snoc m l τ τ' hp hw hs _ ih =>
    intro n hn
    rcases List.mem_append.mp hn with hn1 | hn1
    · exact ih n hn1
    · have hex := hp.run h0
      cases hs with
      | plain σ σ' a a' hm => simp [takenM] at hn1
      | wtake σ a a' hsf n' hn0 hsel hdv hw1 ht =>
        simp only [takenM, List.mem_singleton] at hn1
        subst hn1
        exact wtake_above_work_c hb hNT hl hvo htab hbt h1 hi1 F FL hI hex rfl hsf hsel hdv hw
      | wnest σ n' a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he =>
        simp [takenM] at hn1
      | wcore σ n' a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
        simp [takenM] at hn1
      | wobs σ n' a hsf b' he =>
        simp [takenM] at hn1
      | wenv σ n' a hsf hw1 hev =>
        simp [takenM] at hn1

/-- **`one_low_window_machine` for one execution**: of the windows a
stretch meets in which the level of `i` has released work throughout, only
the one open at its start can be of a Task of a lower Priority. -/
theorem one_low_window_machine_c [HSpec ai hv] [PSpec ai pv]
    (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ0 τ : MSL NT NR NP NL NS NE A} {m0 m : Nat}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg P)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h0 : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m0 τ0)
    {i : Nat} {l : List Nat}
    (h : WPathC ki ai ti tables hv pv group σ1.b.cfg P
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') i τ0 m0 m l τ) :
    ∀ n ∈ τ0.w.toList ++ l, τ0.w = some n ∨ AboveW ti tables σ1.b.cfg i n := by
  intro n hn
  rcases List.mem_append.mp hn with hm | hm
  · left
    cases hw : τ0.w with
    | none => rw [hw] at hm; cases hm
    | some k => rw [hw] at hm; simp at hm; rw [hm]
  · exact Or.inr (no_low_window_opens_machine_c hb hNT hl hvo htab hbt h1 hi1 F FL hI h0 h n hm)

end windows

/-! ## Property 18 -/

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_selected` for one execution** whose steps are given by their
calls: nested entries by the controller's selection. -/
theorem property18_window_selected_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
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
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepS ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  exact property18_window_charged_c hb tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FD hI
    (rungs_rungd hb hNT (by
      show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
      omega) hl hvec htab hbt h1 hi1 F FD hI h)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_controller` for one execution** whose steps are given by their
calls: nested entries on the controller's active set. -/
theorem property18_window_controller_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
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
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepC ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_selected_c hb tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FD hI (rungc_rungs h)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_from_start` for one execution** whose steps are given by their
calls: from the start entry. -/
theorem property18_window_from_start_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h0 : logic.sched.Sched.new NL b0.cfg = ok b0.kernel.sched)
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FL : ∀ n, FollowsLate (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb h0 hstart).2 (start_inv hb hNT htab hstart hen) F FL hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_from_boot` for one execution** whose steps are given by their
calls: from a boot that passed its checks. -/
theorem property18_from_boot_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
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
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOkC (CHw b1.cfg) I G b1.cfg n σ.b.kernel σ'.b.kernel) ⟨b1, hw1, false⟩ m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart hen) F hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_from_boot` for one execution** whose steps are given by their
calls: the same with the window. -/
theorem property18_window_from_boot_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FL : ∀ n, FollowsLate (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart hen) F FL hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_from_reset` for one execution** whose steps are given by their
calls: the enables proven. -/
theorem property18_from_reset_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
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
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOkC (CHw b1.cfg) I G b1.cfg n σ.b.kernel σ'.b.kernel) ⟨b1, hw1, false⟩ m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_from_reset` for one execution** whose steps are given by their
calls: the same with the window. -/
theorem property18_window_from_reset_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FL : ∀ n, FollowsLate (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FL hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_charged_from_reset` for one execution** whose steps are given by their
calls: the deferred entries charged. -/
theorem property18_charged_from_reset_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepD ki ai ti tables hv pv group)
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_charged_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FD hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_selected_from_reset` for one execution** whose steps are given by their
calls: the levels and the vectors' priorities derived. -/
theorem property18_selected_from_reset_c [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (hdvt : ∀ t : U8, t.val < NT.val → ∃ v, ti.dispatch_vector tables t = ok v)
    (hasc : ∀ (t u : U8) (a b : U16), t.val < u.val → u.val < NT.val →
      ti.dispatch_vector tables t = ok a → ti.dispatch_vector tables u = ok b → a.val < b.val)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepS ki ai ti tables hv pv (groupOf h2 hw0))
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl0 := boot_core_levels hbi hbb hboot
  have hl : Nv.LevelsOk b1.cfg := hc ▸ hl0
  have hvec : Nv.VectorsOk b1.cfg vector (groupOf h2 hw0) :=
    hc ▸ vectors_ok_of_boot hb hNT hboot hl0 htab hirq hrange hdvt hasc
  exact property18_window_selected_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs
    tss quiet L hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2
    (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FD hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_of_tables` for one execution** whose steps are given by their
calls: the tables' premises as one bundle. -/
theorem property18_of_tables_c [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {irqs : U16} (hT : TablesFacts ti tables vector NT.val irqs)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepS ki ai ti tables hv pv (groupOf h2 hw0))
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_selected_from_reset_c (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hT.tab hT.bt hbi hbb hboot hstart hT.irq
    hT.range hT.dvt hT.asc F FD hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_checked_from_reset` for one execution** whose steps are given by their
calls: the Priorities from the Config_Checker's answer, nested entries on the controller's active set. Of the theorems from the boot this one assumes least. -/
theorem property18_checked_from_reset_c [HSpec ai hv] [PSpec ai pv] [HSpec2 ai h2] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    {expected : rsk_confcheck.image_v.Tables} {bytes : Slice U8}
    (hwf : expected.tasks.val.length ≤ 255)
    (hck : rsk_confcheck.image_v.image_is bytes expected = ok true)
    (himg : kImage b1.cfg = rsk_confcheck.bvs bytes.val)
    (hm : ∀ (k : Nat) (t : TaskIn) (c : rsk_confcheck.image_v.TaskCfg),
      tasks.val[k]? = some t → expected.tasks.val[k]? = some c →
      c.priority.val = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {irqs : U16} (hT : TablesFacts ti tables vector NT.val irqs)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStepC ki ai ti tables hv pv (groupOf h2 hw0))
      (fun n τ τ' => StepOkL ti tables I G b1.cfg n τ τ') ⟨⟨b1, hw1, false⟩, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  have hc := (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).1
  have hl : Nv.LevelsOk b1.cfg := hc ▸ boot_core_levels hbi hbb hboot
  exact property18_of_tables_c (h2 := h2) hb tasks sites p any_fpu windows ds vs tss quiet L hall
    hlen hNT hsok hwl (hprio_of_checked hNT hwf hck himg hl tasks hlen hm) hbud hDT hKd hL i v
    hvd hsched hT hbi hbb hboot hstart F FD hI (rungc_rungs h)

section reg
variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18_window_reg` for one execution** whose steps are given by
their calls: the machine with the window on the register model's hardware. -/
theorem property18_window_reg_c {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs]
    {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE (MP lv)} {τ : MSL NT NR NP NL NS NE (MP lv)}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (Lk : Nat → Nat → Nat)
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
      Lk k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ Lk k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables (hvP (lv := lv)) (pvP (lv := lv)) vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val Lk))
    (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val Lk))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepL ki (archP li rs lv) ti tables (hvP (lv := lv)) (pvP (lv := lv)) group)
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_c hb tasks sites p any_fpu windows ds vs tss quiet Lk hall hlen hNT hsok hwl
    hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FL hI h

end reg

end P18
