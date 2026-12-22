import Sched.JobExec
import Sched.NvicCtl
open Aeneas Aeneas.Std Result

/-! # The execution of a whole Job, up to each of its states (2026-12-16)

`Sched/JobExec.lean` gives the execution of a Job from its start to its
end, where the Job is over and Property 18 says nothing of it. Property
18 speaks of a Job pending or in progress: so here are the executions up
to each state in between.

- `whole_exec_at`, `whole_execn_at`, `whole_execp_at`, `whole_win_at`: the
  first `i` phases are an execution of the entry cores, of the entry cores
  with the controller's statement, of the machine, and of a machine with
  the window.
- `winm_s`, `winm_c`: the two machines whose nested entries the controller
  selects are such machines too, so `whole_win_at` gives their executions.
- `whole_live`: at the state after the Release, after the dispatch, after
  the lock and after the unlock, every state of the run that the phase's
  invariant holds of has the Job pending or in progress.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {A T : Type}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T} {tables : T}
  {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat} {cfg : logic.Config NT NR NP}
  {t0 : U8} {st0 : arch.cm4.plan.ArchState} {n : U16} {σ μ : Nat → MS NT NR NP NL NS NE A}

theorem winm_s : WinM ki ai ti tables hv pv group (MStepS ki ai ti tables hv pv group) :=
  ⟨fun σ σ' a a' h => .plain σ σ' a a' h,
   fun σ a a' n hw1 hs h0 h1 h2 h3 => .wtake σ a a' hs n h0 h1 h2 hw1 h3,
   fun σ n a a' ipsr psp control er plan safe b' hw' hs h1 h2 he =>
     .wcore σ n a a' hs σ.hw ipsr psp control er plan safe b' hw'
       ⟨rfl, fun _ _ => ⟨fun h => h, fun h => h⟩⟩ h1 h2 he⟩

theorem winm_c : WinM ki ai ti tables hv pv group (MStepC ki ai ti tables hv pv group) :=
  ⟨fun σ σ' a a' h => .plain σ σ' a a' h,
   fun σ a a' n hw1 hs h0 h1 h2 h3 => .wtake σ a a' hs n h0 h1 h2 hw1 h3,
   fun σ n a a' ipsr psp control er plan safe b' hw' hs h1 h2 he =>
     .wcore σ n a a' hs σ.hw ipsr psp control er plan safe b' hw'
       ⟨rfl, fun _ _ => ⟨fun h => h, fun h => h⟩⟩ h1 h2 he⟩

theorem phE_next {i : Nat} (hi : i < 5) : phE (i + 1) = (phE i).next := by
  obtain rfl | rfl | rfl | rfl | rfl : i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 := by omega
  all_goals rfl

/-- The first `i` entries, of the entry cores. -/
theorem whole_exec_at (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    ∀ i, i ≤ 5 → RunG (CoreRet ki ai ti)
      (fun n b b' => StepOkC (CAny cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg n
        b.kernel b'.kernel) (σ 0).b i (σ i).b
  | 0, _ => .first
  | i + 1, hi => .next _ _ _ (whole_exec_at W i (by omega)) (W.leg i (by omega)).ret
      ⟨Or.inr ((W.leg i (by omega)).path.mono (fun _ _ h => h.sel.any) (fun _ _ h => h)),
        fun y hy hk => by
          show JI t0 (phE (i + 1)) y
          rw [phE_next (by omega)]; exact ji_next hy (by rw [hk]; exact (W.leg i (by omega)).done)⟩

/-- The same with the controller's statement. -/
theorem whole_execn_at (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    ∀ i, i ≤ 5 → RunG (StepN ki ai ti tables vector group)
      (fun n b b' => StepOkC (CSel cfg) (fun n => JI t0 (phE n)) (fun n => JG cfg t0 (phE n)) cfg n
        b.kernel b'.kernel) (σ 0).b i (σ i).b
  | 0, _ => .first
  | i + 1, hi => .next _ _ _ (whole_execn_at W i (by omega)) (W.leg i (by omega)).ctl
      ⟨Or.inr ((W.leg i (by omega)).path.mono (fun _ _ h => h.sel) (fun _ _ h => h)),
        fun y hy hk => by
          show JI t0 (phE (i + 1)) y
          rw [phE_next (by omega)]; exact ji_next hy (by rw [hk]; exact (W.leg i (by omega)).done)⟩

/-- The first `i` phases, of the machine: two steps to a phase. -/
theorem whole_execp_at (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) :
    ∀ i, i ≤ 5 → RunG (MStep ki ai ti tables hv pv group) (OkP cfg t0 phP) (σ 0) (2 * i) (σ i)
  | 0, _ => .first
  | i + 1, hi =>
    (W.leg i (by omega)).run (n := 2 * i) (by unfold phP; congr 1; omega)
      (by unfold phP; congr 1; omega)
      (by unfold phP; rw [← phE_next (by omega)]; congr 1; omega) (whole_execp_at W i (by omega))

/-- The number of steps of a machine with the window to the end of phase
`i`: two to a phase, and one more for the stub's exception entry. -/
def winN (i : Nat) : Nat := if i < 2 then 2 * i else 2 * i + 1

theorem phL_winN {i : Nat} (hi : i ≤ 5) : phL (winN i) = phE i := by
  obtain rfl | rfl | rfl | rfl | rfl | rfl :
    i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 := by omega
  all_goals rfl

/-- The first `i` phases, of a machine with the window. -/
theorem whole_win_at {step : MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop}
    (M : WinM ki ai ti tables hv pv group step)
    (hdv : DV ti tables n.val) (hn0 : n.val ≠ 0)
    (hbd : ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t0))
    (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ) {i : Nat} (hi : i ≤ 5) :
    ∃ a, RunG step (OkL ti tables cfg t0) ⟨σ 0, none, st0⟩ (winN i) ⟨σ i, none, a⟩ := by
  have L1 := W.leg 1 (by decide)
  have r0 : RunG step (OkL ti tables cfg t0) ⟨σ 0, none, st0⟩ 0 ⟨σ 0, none, st0⟩ := .first
  have r1 := (W.leg 0 (by decide)).runw M (k := 0) rfl rfl rfl st0 r0
  obtain ⟨hs, ⟨hw1, ipsr, psp, control, er, plan, st', hv0, hsel, htk, her, he⟩, hst, hel,
    pc, k1, l1, l2, l3⟩ := W.win
  have o1 := L1.env_ok (p := phL) (n := 2) rfl rfl
  have o2 := L1.core_ok (p := phL) (n := 4) rfl rfl
  have ra := RunG.next _ _ _ r1 (M.plain _ _ st0 st0 L1.env)
    (⟨Or.inr (Or.inl ⟨rfl, by rw [L1.eb]; exact .done _⟩), o1.2⟩ : OkL ti tables cfg t0 2 _ _)
  have q2 : OkL ti tables cfg t0 3 ⟨μ 1, none, st0⟩ ⟨{ μ 1 with hw := hw1 }, some n.val, st0⟩ :=
    ⟨Or.inr (Or.inl ⟨rfl, .done _⟩), fun y hy _ => hy⟩
  have rb := RunG.next _ _ _ ra (M.take _ st0 st0 n.val hw1 hs hn0 hsel hdv htk) q2
  have q3 : OkL ti tables cfg t0 4 ⟨{ μ 1 with hw := hw1 }, some n.val, st0⟩ ⟨σ 2, none, st'⟩ :=
    ⟨Or.inr (Or.inr (Or.inr ⟨n.val, rfl, rfl, Or.inr ⟨n, t0, pc, k1, rfl, hbd, hst, hel, l1, l2,
      l3⟩⟩)), o2.2⟩
  have r2 := RunG.next _ _ _ rb
    (M.core _ n.val st0 st' ipsr psp control er plan _ _ _ hs (by rw [hv0]) her he) q3
  have r3 := (W.leg 2 (by decide)).runw M (k := 5) rfl rfl rfl st0 r2
  have r4 := (W.leg 3 (by decide)).runw M (k := 7) rfl rfl rfl st0 r3
  have r5 := (W.leg 4 (by decide)).runw M (k := 9) rfl rfl rfl st0 r4
  obtain rfl | rfl | rfl | rfl | rfl | rfl :
    i = 0 ∨ i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 ∨ i = 5 := by omega
  · exact ⟨_, r0⟩
  · exact ⟨_, r1⟩
  · exact ⟨_, r2⟩
  · exact ⟨_, r3⟩
  · exact ⟨_, r4⟩
  · exact ⟨_, r5⟩

/-- **The Job is pending or in progress in each state in between**: what
Property 18 concludes there is of a Job that exists. -/
theorem whole_live (W : Whole ki ai ti tables hv pv vector group cfg t0 n st0 σ μ)
    (ht : t0.val < NT.val) {i : Nat} (h1 : 1 ≤ i) (h4 : i ≤ 4)
    {x : KSt NT NR NP NL NS NE} (hk : x.k = (σ i).b.kernel) (hx : JI t0 (phE i) x) :
    0 < x.pend t0.val + x.run t0.val := by
  have run1 : ∀ {r : Nat}, JJob t0 r x → 0 < r → 0 < x.pend t0.val + x.run t0.val :=
    fun h hr => by have := h.2.2.2; omega
  obtain rfl | rfl | rfl | rfl : i = 1 ∨ i = 2 ∨ i = 3 ∨ i = 4 := by omega
  · rcases hx with h | h
    · have hp := W.pend
      rw [← hk] at hp
      rcases h.2.2.2 _ ht with h | h
      · omega
      · omega
    · exact run1 h.1 (by decide)
  · rcases hx with h | h <;> exact run1 h.1 (by decide)
  · exact run1 hx.1 (by decide)
  · rcases hx with h | h
    · exact run1 h.1 (by decide)
    · have hd := W.free.2
      rw [← hk] at hd
      have := h.2
      omega

end P18
