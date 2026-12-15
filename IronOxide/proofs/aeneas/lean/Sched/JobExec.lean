import Sched.JobMachine
open Aeneas Aeneas.Std Result

/-! # The execution of a whole Job, joined (2026-12-15)

The five phases of `Sched/JobMachine.lean`, one after the other, as one
execution of each machine, and the theorems that the run follows it.

- `Start`: what is asked of the state the execution starts in (the state
  the start entry leaves).
- `Whole`: the five phases, with what the Kernel states between them show:
  a pending Release of `t0` after the timer's entry, the Job on the stack
  after the dispatch, one Resource held after the lock, none after the
  unlock, and no Job after the end.
- `whole_exists`: from every `Start` there is such an execution.
- `whole_exec`, `whole_execn`, `whole_execp`, `whole_execl`,
  `whole_execd`: it is an execution, in the sense the `_c` theorems of
  `Sched/EntryCalls.lean` ask, of the entry cores (5 entries), of the
  entry cores with the controller's statement (5), of the machine (10
  steps: each entry after a step of the environment), and of the two
  machines with the window (11 steps: the dispatch is the stub's exception
  entry and then its core).
- `whole_reach`, `whole_reach_n`, `whole_reach_p`, `whole_reach_l`,
  `whole_reach_d`: the theorems applied, for every parameters of the model
  that `JobP` describes: the run reaches a state with the Kernel state the
  execution ends in, in the last phase.

- `eight_job`: the eight structures, of every phase.
- `start_start`: the state the start entry leaves on the state
  `Kernel::init` builds is a `Start`.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {A T : Type}

/-- The phase at each entry. -/
def phE : Nat → JPh
  | 0 => .rel | 1 => .disp | 2 => .lock | 3 => .unlock | 4 => .fin | _ => .idle

/-- The phase at each step of the machine: two steps to an entry. -/
def phP (n : Nat) : JPh := phE (n / 2)

/-- The phase at each step of the machines with the window: three steps to
the dispatch. -/
def phL (n : Nat) : JPh := phE (if n < 4 then n / 2 else (n - 1) / 2)

/-- The state the execution starts in. -/
structure Start (ti : arch.cm4.entry.Tables T) (tables : T) (hv : A → HV) (pv : A → PV)
    (vector : Nat → Nat) (cfg : logic.Config NT NR NP) (t0 : U8)
    (σ0 : MS NT NR NP NL NS NE A) : Prop where
  hc : σ0.b.cfg = cfg
  safe : σ0.safe = false
  bx : BX σ0.b
  inv : Inv ti tables hv pv vector σ0
  new : logic.sched.Sched.new NL cfg = ok σ0.b.kernel.sched
  rl : RL cfg t0.val 0 σ0.b.kernel

/-- The execution: `μ i` is the state after the environment's step of
phase `i`, `σ (i + 1)` the one after its entry. -/
structure Whole (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (vector group : Nat → Nat) (cfg : logic.Config NT NR NP) (t0 : U8)
    (n : U16) (st0 : arch.cm4.plan.ArchState) (σ μ : Nat → MS NT NR NP NL NS NE A) : Prop where
  leg : ∀ i, i < 5 → Leg ki ai ti tables hv pv vector group cfg t0 (phE i) (σ i) (μ i) (σ (i + 1))
  win : LegW ki ai ti tables hv pv group cfg t0 n st0 (μ 1) (σ 2)
  pend : rel (σ 1).b.kernel.sched t0.val = 1
  idle : (σ 1).b.kernel.sched.depth.val = 0
  job : Top1 t0 (σ 2).b.kernel
  held : (σ 3).b.kernel.sched.lock_len.val = 1
  free : (σ 4).b.kernel.sched.lock_len.val = 0 ∧ (σ 4).b.kernel.sched.depth.val = 1
  over : (σ 5).b.kernel.sched.depth.val = 0

section
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T} {tables : T}
  {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat} {cfg : logic.Config NT NR NP}
  {t0 r : U8} {it id : U32} {st0 : arch.cm4.plan.ArchState} {fr : Array U32 8#usize}
  {P : Params}

/-! ## A phase at the end of an execution -/

/-- The condition on the machine's steps, for a division in phases. -/
abbrev OkP (cfg : logic.Config NT NR NP) (t0 : U8) (p : Nat → JPh) (n : Nat)
    (σ σ' : MS NT NR NP NL NS NE A) : Prop :=
  StepOkC (CHw cfg) (fun n => JI t0 (p n)) (fun n => JG cfg t0 (p n)) cfg n σ.b.kernel σ'.b.kernel

theorem Leg.env_ok {ph : JPh} {σ μ σ' : MS NT NR NP NL NS NE A}
    (L : Leg ki ai ti tables hv pv vector group cfg t0 ph σ μ σ') {p : Nat → JPh} {n : Nat}
    (h : p n = ph) (h' : p (n + 1) = ph) : OkP cfg t0 p n σ μ := by
  refine ⟨Or.inr (by rw [L.eb]; exact .done _), fun y hy _ => ?_⟩
  simp only [h] at hy; simp only [h']; exact hy

theorem Leg.core_ok {ph : JPh} {σ μ σ' : MS NT NR NP NL NS NE A}
    (L : Leg ki ai ti tables hv pv vector group cfg t0 ph σ μ σ') {p : Nat → JPh} {n : Nat}
    (h : p n = ph) (h' : p (n + 1) = ph.next) : OkP cfg t0 p n μ σ' := by
  refine ⟨Or.inr (by rw [L.eb]; simp only [h]; exact L.path), fun y hy hk => ?_⟩
  simp only [h] at hy; simp only [h']
  exact ji_next hy (by rw [hk]; exact L.done)

theorem Leg.run {ph : JPh} {σ0 σ μ σ' : MS NT NR NP NL NS NE A}
    (L : Leg ki ai ti tables hv pv vector group cfg t0 ph σ μ σ') {p : Nat → JPh} {n : Nat}
    (h0 : p n = ph) (h1 : p (n + 1) = ph) (h2 : p (n + 2) = ph.next)
    (h : RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 p) σ0 n σ) :
    RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 p) σ0 (n + 2) σ' :=
  .next _ _ _ (.next _ _ _ h L.env (L.env_ok h0 h1)) L.core (L.core_ok h1 h2)

/-! ## The execution exists -/

/-- What the execution so far gives at its last state. -/
theorem pre_of [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) {σ0 σ : MS NT NR NP NL NS NE A} {n : Nat}
    (S : Start ti tables hv pv vector cfg t0 σ0)
    (h : RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 phP) σ0 n σ)
    (hs : σ.safe = false) (hx : BX σ.b) : Pre ti tables hv pv vector cfg σ := by
  obtain ⟨rfl, _, _, hi, hn, _⟩ := S
  obtain ⟨c, _, x, hx', hk, _, hinv⟩ := execp_kreach_c J.hb J.nt J.lev J.vec J.tab hn hi
    (fun n => (follows_job J.nt hP (phP n)).sel.hw) (ji_boot hn) h
  exact ⟨c, hs, hx, hinv hs, P, x.st, reach_wf (ksim J.nt hx'), by show x.k.sched = _; rw [hk]⟩

/-- **The execution of a whole Job exists** from every such start. -/
theorem whole_exists [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) {σ0 : MS NT NR NP NL NS NE A}
    (S : Start ti tables hv pv vector cfg t0 σ0) :
    ∃ σ μ, σ 0 = σ0 ∧ Whole ki ai ti tables hv pv vector group cfg t0 (vecOf id) st0 σ μ := by
  have r0 : RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 phP) σ0 0 σ0 := .first
  obtain ⟨μ0, σ1, L0, hi1, hr1⟩ := leg_rel J S.hc S.safe S.bx S.rl
  have r1 := L0.run rfl rfl rfl r0
  obtain ⟨μ1, σ2, L1, W, ht2, hl2⟩ := leg_disp J (pre_of J hP S r1 L0.safe L0.bx) hi1 hr1
  have r2 := L1.run rfl rfl rfl r1
  obtain ⟨μ2, σ3, L2, ht3, hl3, hr3, hd3⟩ := leg_lock J (pre_of J hP S r2 L1.safe L1.bx) ht2 hl2
  have r3 := L2.run rfl rfl rfl r2
  obtain ⟨μ3, σ4, L3, ht4⟩ := leg_unlock J (pre_of J hP S r3 L2.safe L2.bx) ht3 hl3 hr3 hd3
  have r4 := L3.run rfl rfl rfl r3
  obtain ⟨μ4, σ5, L4⟩ := leg_end J (pre_of J hP S r4 L3.safe L3.bx) ht4
  refine ⟨fun | 0 => σ0 | 1 => σ1 | 2 => σ2 | 3 => σ3 | 4 => σ4 | _ => σ5,
    fun | 0 => μ0 | 1 => μ1 | 2 => μ2 | 3 => μ3 | _ => μ4, rfl,
    ⟨fun i hi => ?_, W, hr1, hi1.dep, ht2, hl3, ⟨L3.done, ht4.dep⟩, L4.done⟩⟩
  obtain rfl | rfl | rfl | rfl | rfl : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 := by omega
  · exact L0
  · exact L1
  · exact L2
  · exact L3
  · exact L4

/-! ## It is an execution of each machine -/

section whole
variable {n : U16} {σ μ : Nat → MS NT NR NP NL NS NE A}

/-- Of the entry cores. -/
theorem whole_exec (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    RunG (CoreRet ki ai ti)
      (fun n b b' => StepOkC (CAny cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg n
        b.kernel b'.kernel) (σ 0).b 5 (σ 5).b := by
  have go : ∀ i, i < 5 → phE (i + 1) = (phE i).next →
      StepOkC (CAny cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg i
        (σ i).b.kernel (σ (i + 1)).b.kernel := fun i hi hn =>
    ⟨Or.inr ((W.leg i hi).path.mono (fun _ _ h => h.sel.any) (fun _ _ h => h)), fun y hy hk => by
      simp only [hn]; exact ji_next hy (by rw [hk]; exact (W.leg i hi).done)⟩
  exact .next _ _ _ (.next _ _ _ (.next _ _ _ (.next _ _ _ (.next _ _ _ .first
    (W.leg 0 (by decide)).ret (go 0 (by decide) rfl)) (W.leg 1 (by decide)).ret (go 1 (by decide) rfl))
    (W.leg 2 (by decide)).ret (go 2 (by decide) rfl)) (W.leg 3 (by decide)).ret (go 3 (by decide) rfl))
    (W.leg 4 (by decide)).ret (go 4 (by decide) rfl)

/-- Of the entry cores with the controller's statement. -/
theorem whole_execn (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    RunG (StepN ki ai ti tables vector group)
      (fun n b b' => StepOkC (CSel cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg n
        b.kernel b'.kernel) (σ 0).b 5 (σ 5).b := by
  have go : ∀ i, i < 5 → phE (i + 1) = (phE i).next →
      StepOkC (CSel cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg i
        (σ i).b.kernel (σ (i + 1)).b.kernel := fun i hi hn =>
    ⟨Or.inr ((W.leg i hi).path.mono (fun _ _ h => h.sel) (fun _ _ h => h)), fun y hy hk => by
      simp only [hn]; exact ji_next hy (by rw [hk]; exact (W.leg i hi).done)⟩
  exact .next _ _ _ (.next _ _ _ (.next _ _ _ (.next _ _ _ (.next _ _ _ .first
    (W.leg 0 (by decide)).ctl (go 0 (by decide) rfl)) (W.leg 1 (by decide)).ctl (go 1 (by decide) rfl))
    (W.leg 2 (by decide)).ctl (go 2 (by decide) rfl)) (W.leg 3 (by decide)).ctl (go 3 (by decide) rfl))
    (W.leg 4 (by decide)).ctl (go 4 (by decide) rfl)

/-- Of the machine. -/
theorem whole_execp (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 phP) (σ 0) 10 (σ 5) :=
  (W.leg 4 (by decide)).run rfl rfl rfl ((W.leg 3 (by decide)).run rfl rfl rfl
    ((W.leg 2 (by decide)).run rfl rfl rfl ((W.leg 1 (by decide)).run rfl rfl rfl
      ((W.leg 0 (by decide)).run rfl rfl rfl .first))))

/-- The condition on the steps of the machines with the window. -/
abbrev OkL (ti : arch.cm4.entry.Tables T) (tables : T) (cfg : logic.Config NT NR NP) (t0 : U8)
    (n : Nat) (τ τ' : MSL NT NR NP NL NS NE A) : Prop :=
  StepOkL ti tables (fun n => JI t0 (phL n)) (fun n => JG cfg t0 (phL n)) cfg n τ τ'

/-- What the two machines with the window have in common: a step of the
machine, the stub's exception entry, and its core. -/
structure WinM (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat)
    (step : MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop) : Prop where
  plain : ∀ σ σ' a a', MStep ki ai ti tables hv pv group σ σ' → step ⟨σ, none, a⟩ ⟨σ', none, a'⟩
  take : ∀ (σ : MS NT NR NP NL NS NE A) a a' n hw1, σ.safe = false → n ≠ 0 →
    Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n → DV ti tables n →
    TakeHw hv pv (DV ti tables) n σ.hw hw1 → step ⟨σ, none, a⟩ ⟨{ σ with hw := hw1 }, some n, a'⟩
  core : ∀ (σ : MS NT NR NP NL NS NE A) n a a' ipsr psp control er plan safe b' hw',
    σ.safe = false → (vecOf ipsr).val = n → (er &&& 8#u32) ≠ 0#u32 →
    arch.cm4.entry.irq_entry_core ki ai ti σ.b σ.hw tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a') → step ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, none, a'⟩

theorem winm_l : WinM ki ai ti tables hv pv group (MStepL ki ai ti tables hv pv group) :=
  ⟨fun σ σ' a a' h => .plain σ σ' a a' h,
   fun σ a a' n hw1 hs h0 h1 h2 h3 => .wtake σ a a' hs n h0 h1 h2 hw1 h3,
   fun σ n a a' ipsr psp control er plan safe b' hw' hs h1 h2 he =>
     .wcore σ n a a' hs σ.hw ipsr psp control er plan safe b' hw'
       ⟨rfl, fun _ _ => ⟨fun h => h, fun h => h⟩⟩ h1 h2 he⟩

theorem winm_d : WinM ki ai ti tables hv pv group (MStepD ki ai ti tables hv pv group) :=
  ⟨fun σ σ' a a' h => .plain σ σ' a a' h,
   fun σ a a' n hw1 hs h0 h1 h2 h3 => .wtake σ a a' hs n h0 h1 h2 hw1 h3,
   fun σ n a a' ipsr psp control er plan safe b' hw' hs h1 h2 he =>
     .wcore σ n a a' hs σ.hw ipsr psp control er plan safe b' hw'
       ⟨rfl, fun _ _ => ⟨fun h => h, fun h => h⟩⟩ h1 h2 he⟩

/-- A phase without the window. -/
theorem Leg.runw {step : MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop}
    (M : WinM ki ai ti tables hv pv group step) {ph : JPh} {τ0 : MSL NT NR NP NL NS NE A}
    {s m s' : MS NT NR NP NL NS NE A}
    (L : Leg ki ai ti tables hv pv vector group cfg t0 ph s m s') {k : Nat}
    (h0 : phL k = ph) (h1 : phL (k + 1) = ph) (h2 : phL (k + 2) = ph.next)
    {a : arch.cm4.plan.ArchState} (a' : arch.cm4.plan.ArchState)
    (h : RunG step (OkL ti tables cfg t0) τ0 k ⟨s, none, a⟩) :
    RunG step (OkL ti tables cfg t0) τ0 (k + 2) ⟨s', none, a'⟩ := by
  have o1 := L.env_ok h0 h1
  have o2 := L.core_ok h1 h2
  exact .next _ _ _ (.next _ _ _ h (M.plain _ _ a a L.env)
    ⟨Or.inr (Or.inl ⟨rfl, by rw [L.eb]; exact .done _⟩), o1.2⟩) (M.plain _ _ a a' L.core)
    ⟨Or.inr (Or.inl ⟨rfl, by rw [L.eb]; simp only [h1]; exact L.path⟩), o2.2⟩

/-- Of a machine with the window: the dispatch is the stub's exception
entry, with the stub waiting after it, and then its core. -/
theorem whole_win {step : MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop}
    (M : WinM ki ai ti tables hv pv group step)
    (hdv : DV ti tables n.val) (hn0 : n.val ≠ 0)
    (hbd : ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) (a0 : arch.cm4.plan.ArchState) :
    RunG step (OkL ti tables cfg t0) ⟨σ 0, none, a0⟩ 11 ⟨σ 5, none, st0⟩ := by
  have L0 := W.leg 0 (by decide)
  have L1 := W.leg 1 (by decide)
  have r0 := L0.runw M (k := 0) rfl rfl rfl st0 
    (.first : RunG step (OkL ti tables cfg t0) ⟨σ 0, none, a0⟩ 0 ⟨σ 0, none, a0⟩)
  obtain ⟨hs, ⟨hw1, ipsr, psp, control, er, plan, st', hv0, hsel, htk, her, he⟩, hst, hel,
    pc, k1, l1, l2, l3⟩ := W.win
  have o1 := L1.env_ok (p := phL) (n := 2) rfl rfl
  have o2 := L1.core_ok (p := phL) (n := 4) rfl rfl
  have r1 := RunG.next _ _ _ r0 (M.plain _ _ st0 st0 L1.env)
    (⟨Or.inr (Or.inl ⟨rfl, by rw [L1.eb]; exact .done _⟩), o1.2⟩ : OkL ti tables cfg t0 2 _ _)
  have q2 : OkL ti tables cfg t0 3 ⟨μ 1, none, st0⟩ ⟨{ μ 1 with hw := hw1 }, some n.val, st0⟩ :=
    ⟨Or.inr (Or.inl ⟨rfl, .done _⟩), fun y hy _ => hy⟩
  have r2 := RunG.next _ _ _ r1 (M.take _ st0 st0 n.val hw1 hs hn0 hsel hdv htk) q2
  have q3 : OkL ti tables cfg t0 4 ⟨{ μ 1 with hw := hw1 }, some n.val, st0⟩ ⟨σ 2, none, st'⟩ :=
    ⟨Or.inr (Or.inr (Or.inr ⟨n.val, rfl, rfl, Or.inr ⟨n, t0, pc, k1, rfl, hbd, hst, hel, l1, l2,
      l3⟩⟩)), o2.2⟩
  have r3 := RunG.next _ _ _ r2
    (M.core _ n.val st0 st' ipsr psp control er plan _ _ _ hs (by rw [hv0]) her he) q3
  have r4 := (W.leg 2 (by decide)).runw M (k := 5) rfl rfl rfl st0 r3
  have r5 := (W.leg 3 (by decide)).runw M (k := 7) rfl rfl rfl st0 r4
  exact (W.leg 4 (by decide)).runw M (k := 9) rfl rfl rfl st0 r5

/-- The state after the timer's entry is one the dispatch can start from. -/
theorem whole_pre [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    Pre ti tables hv pv vector cfg (σ 1) :=
  have L := W.leg 0 (by decide)
  pre_of J hP S (L.run rfl rfl rfl .first) L.safe L.bx

/-! ## The theorems applied -/

/-- **`exec_kreach_c` applies to the execution of the Job.** -/
theorem whole_reach (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    ∃ x : KSt NT NR NP NL NS NE, KReach cfg P x ∧ x.k = (σ 5).b.kernel ∧ JI t0 .idle x := by
  obtain ⟨rfl, _, _, _, hn, _⟩ := S
  exact exec_kreach_c J.hb hn (fun n => follows_job J.nt hP (phE n)) (ji_boot hn) (whole_exec W)

/-- **`execn_kreach_c` applies to it.** -/
theorem whole_reach_n (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    ∃ x : KSt NT NR NP NL NS NE, KReach cfg P x ∧ x.k = (σ 5).b.kernel ∧ JI t0 .idle x := by
  obtain ⟨rfl, _, _, _, hn, _⟩ := S
  exact execn_kreach_c J.hb J.nt J.lev J.vec J.tab.bind_vec hn
    (fun n => (follows_job J.nt hP (phE n)).sel) (ji_boot hn) (whole_execn W)

/-- **`execp_kreach_c` applies to it**, and the controller's invariant
holds at its last state. -/
theorem whole_reach_p [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    (∃ x : KSt NT NR NP NL NS NE, KReach cfg P x ∧ x.k = (σ 5).b.kernel ∧ JI t0 .idle x) ∧
      Inv ti tables hv pv vector (σ 5) := by
  obtain ⟨rfl, _, _, hi, hn, _⟩ := S
  obtain ⟨_, _, x, h1, h2, h3, h4⟩ := execp_kreach_c J.hb J.nt J.lev J.vec J.tab hn hi
    (fun n => (follows_job J.nt hP (phP n)).sel.hw) (ji_boot hn) (whole_execp W)
  exact ⟨⟨x, h1, h2, h3⟩, h4 (W.leg 4 (by decide)).safe⟩

/-- **`execl_klreach_c` applies to it**: the run with a late dispatch. -/
theorem whole_reach_l [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 (vecOf id) st0 σ μ) :
    ∃ y : KLSt NT NR NP NL NS NE, KLReach cfg P y ∧ y.x.k = (σ 5).b.kernel ∧ JI t0 .idle y.x ∧
      y.late = none := by
  obtain ⟨rfl, _, _, hi, hn, _⟩ := S
  obtain ⟨_, _, y, h1, h2, h3, h4, _⟩ := execl_klreach_c J.hb J.nt J.lev J.vec J.tab J.bt hn hi
    (fun n => (follows_job J.nt hP (phL n)).sel.hw) (fun n => follows_job_late J.nt hP (phL n))
    (ji_boot hn) (whole_win winm_l ⟨_, t0, rfl, J.db⟩ J.dn J.db W st0)
  exact ⟨y, h1, h2, h3, (h4 rfl).1⟩

/-- **`execd_kdreach_c` applies to it**: the run with the deferred
entries, for every event source `q0` they are charged to. -/
theorem whole_reach_d [HSpec ai hv] [PSpec ai pv]
    (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    (hP : JobP P NT.val t0.val) {q0 : Nat} (hq0 : q0 < P.NQ)
    (S : Start ti tables hv pv vector cfg t0 (σ 0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 (vecOf id) st0 σ μ) :
    ∃ y : KDSt NT NR NP NL NS NE, KDReach cfg P q0 y ∧ y.x.k = (σ 5).b.kernel ∧
      JI t0 .idle y.x ∧ y.late = none := by
  obtain ⟨rfl, _, _, hi, hn, _⟩ := S
  obtain ⟨_, _, y, h1, h2, h3, h4, _⟩ := execd_kdreach_c J.hb J.nt hq0 J.lev J.vec J.tab J.bt hn hi
    (fun n => (follows_job J.nt hP (phL n)).sel.hw)
    (fun n => follows_job_defer J.nt hP (phL n) q0)
    (ji_boot hn) (whole_win winm_d ⟨_, t0, rfl, J.db⟩ J.dn J.db W st0)
  exact ⟨y, h1, h2, h3, (h4 rfl).1⟩

end whole

/-! ## The structures -/

/-- The eight structures, for an invariant and a relation. -/
structure Eight (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) : Prop where
  rest : FollowsRest I G cfg P
  all : Follows I G cfg P
  sel : FollowsSel I G cfg P
  none : FollowsNone I G cfg P
  hw : FollowsHw I G cfg P
  win : FollowsWin I G cfg P
  late : FollowsLate I G cfg P
  defer : FollowsDefer I G cfg P q0

/-- **They hold of every phase of the Job.** -/
theorem eight_job (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) (ph : JPh) (q0 : Nat) :
    Eight (NL := NL) (NS := NS) (NE := NE) (JI t0 ph) (JG cfg t0 ph) cfg P q0 :=
  have F := follows_job (NL := NL) (NS := NS) (NE := NE) (cfg := cfg) hNT hP ph
  ⟨F.toFollowsRest, F, F.sel, F.sel.hw.toFollowsNone, F.sel.hw, follows_job_win hNT hP ph,
    follows_job_late hNT hP ph, follows_job_defer hNT hP ph q0⟩

/-! ## The start entry leaves such a state -/

/-- The scheduler state `Kernel::init` builds is `Sched::new`'s. -/
theorem init_new {kold k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.kernel.Kernel.init kold cfg = ok k0) :
    logic.sched.Sched.new NL cfg = ok k0.sched := by
  unfold logic.kernel.Kernel.init at h
  simp only [bind_eq_ok] at h
  obtain ⟨s, hs, _, _, _, _, _, _, _, _, _, _, h⟩ := h
  cases ok_inj h
  exact hs

/-- `Kernel::init` does not start the Kernel. -/
theorem init_started {kold k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.kernel.Kernel.init kold cfg = ok k0) : k0.started = false := by
  unfold logic.kernel.Kernel.init at h
  simp only [bind_eq_ok] at h
  obtain ⟨s, hs, _, _, _, _, _, _, _, _, _, _, h⟩ := h
  cases ok_inj h
  rfl

/-- What `job_info` answers for a Task of the configuration. -/
theorem job_info_eq (hb : IsBoundT ki) {b : arch.bound.Bound NT NR NP NL NS NE} {t : U8}
    {tc : logic.TaskCfg} (h : b.cfg.tasks.val[t.val]? = some tc) (ht : t.val < NT.val) :
    ki.job_info b t = ok ⟨t, tc.partition, tc.priority, tc.fpu⟩ := by
  rw [hb.job_info]
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_info
  have hc : (UScalar.cast .Usize t : Usize).val = t.val := U8.cast_Usize_val_eq t
  have hi : Array.index_usize b.cfg.tasks (UScalar.cast .Usize t) = ok tc := by
    unfold Array.index_usize
    simp [hc, h]
  simp only [lift, bind_ok]
  rw [ite_eq_left (show (UScalar.cast .Usize t : Usize) < NT by scalar_tac), hi, bind_ok]

/-- The start entry on `Kernel::init`'s state calls `Kernel::start`, then
`apply_core`. -/
theorem start_calls [PSpec ai pv] (hb : IsBoundT ki) (htab : TabOk ti tables vector NT.val)
    {kold : logic.kernel.Kernel NT NR NP NL NS NE}
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {safe : Bool} (hinit : logic.kernel.Kernel.init kold b.cfg = ok b.kernel)
    (h : arch.cm4.entry.start_core ki ai ti b hw tables s = ok (safe, b', hw', s')) :
    ∃ k1, logic.kernel.Kernel.start b.kernel b.cfg = ok k1 ∧ KApplied b.cfg k1 b'.kernel ∧
      safe = b'.kernel.safe_state := by
  obtain ⟨_, _, b1, hwa, hwb, sa, sb, hst, happ⟩ :=
    start_core_last (D := DV ti tables) (pv := pv) (dv_intake htab) h
  obtain ⟨hc1, hk1⟩ : b1.cfg = b.cfg ∧ logic.kernel.Kernel.start b.kernel b.cfg = ok b1.kernel := by
    rw [hb.start] at hst
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start at hst
    rw [init_started hinit] at hst
    simp only [Bool.false_eq_true, ite_false, bind_eq_ok] at hst
    obtain ⟨k, hk, hst⟩ := hst
    have hst := ok_inj hst; subst hst
    exact ⟨rfl, hk⟩
  obtain ⟨hc2, hap⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  rw [hc1] at hap
  exact ⟨_, hk1, hap, apply_core_flag hb happ⟩

/-- **The state the start entry leaves on `Kernel::init`'s state is such a
start**, when it found every dispatch vector enabled. -/
theorem start_start [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val) (hc : Rel0 cfg)
    {tc0 : logic.TaskCfg} (htc0 : cfg.tasks.val[t0.val]? = some tc0)
    (hk0 : tc0.kind = logic.KIND_PERIODIC) (hof : tc0.offset.val = 0) (ht : t0.val < NT.val)
    {kold : logic.kernel.Kernel NT NR NP NL NS NE}
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {safe : Bool} (hcf : b.cfg = cfg) (hinit : logic.kernel.Kernel.init kold cfg = ok b.kernel)
    (h : arch.cm4.entry.start_core ki ai ti b hw tables s = ok (safe, b', hw', s'))
    (hx : BX b') (hen : ∀ n, DV ti tables n → (pv hw).en n = true) :
    Start ti tables hv pv vector cfg t0 ⟨b', hw', safe⟩ := by
  subst hcf
  obtain ⟨k1, hk1, hap, hfl⟩ := start_calls (pv := pv) hb htab hinit h
  have hrl := rl_applied (start_rl hc htc0 hk0 hof ht hinit hk1) hap
  have hsf : safe = false := hfl.trans hrl.idle.safe
  subst hsf
  obtain ⟨hc3, hn⟩ := start_first (ai := ai) (ti := ti) hb (init_new hinit) h
  exact ⟨hc3, rfl, hx, start_inv hb hNT htab h hen, by rw [← hc3]; exact hn, hrl⟩

end
end P18
