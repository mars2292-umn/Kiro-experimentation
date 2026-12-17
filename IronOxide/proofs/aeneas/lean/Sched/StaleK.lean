import Sched.StaleLink
open Aeneas Aeneas.Std Result

/-!
# The stale dispatch stub over the Kernel's own functions (2026-12-01)

`Sched/Stale.lean`'s run gives the core of a stale dispatch stub its time
on the account of the dropped Release. Its transitions are those of the
scheduler state functions, and that a drop of a pending Release leaves the
vector owed (`clr`) is a transition of its own. This file states the run
over the Kernel's functions (`KNStep`), as `Sched/LateK.lean` does for the
late dispatch, and proves that every such run is a run of `Stale.lean`
(`knsim`):

- `KJob`: the transitions of `KStep` in which a Job executes, calls the
  Kernel or takes its Budget event, or the processor idles (the
  constructors of `KStep` with those names, copied).
- `oweK`: **the owed vectors (and the unused allowances) after a
  transition of the Kernel's functions, read off the scheduler state before and after it**: a vector
  is owed when it was owed, or its Task had a Release pending and the
  transition's `want` marks the Task, and the Task has no Release pending
  after. No transition of its own says that a Release is dropped:
  `Kernel::apply_response`, `fault`, `budget_event`, `deadline_miss` and
  the others that drop one do. `want` is free in every transition: a
  dropped Release leaves a debt only where its vector had been pended
  (only the vector of the Task `Sched::select` returns is), and the run
  does not hold the pending bits. The bound holds for every choice.
- `KNStep`:
  - `base`: any transition of `KStep` that starts no Job, outside a
    window; if it is one of `KJob`, no owed vector can be taken (`Held`).
  - `arr`: the arrival of a Job (an instant of the environment), with or
    without a stub waiting; the owed vectors are as they were.
  - `disp`: `KStep.dispatch`, of a Task no takeable owed vector outranks.
  - `take`, `ldisp`, `drop`: as in `KLStep`; `take` of a vector no owed
    vector outranks.
  - `ev`: as `KLStep.ev`, with `base`'s rule.
  - `repend`, `stale`: as in `NStep`.
- `kn_step`: one transition of `KStep` that starts no Job stays in any set
  of states and owed vectors closed under the transitions of `NStep`, with
  the owed vectors `oweK` gives (the cases of `kstep_any`).
- `property18N_kernel`, `property18N_kernel_checked`: the bound of
  `property18N` over this run.

- `bev`: `KStep.bevent_h` (a Budget event that changes no scheduler
  state) taken ahead of an owed vector, as `NStep.bev`.

Still a premise of the run: the interrupt controller's rule for an owed
vector (`Held`, the two rules of `take` and `disp`), that the stale stub's
core runs only for an owed vector (`stale`), that at most one Budget event
is taken ahead of one owed vector (`bev`), and the times. Since
2026-12-10 the run has the transition `sec` (the second entry of a
dispatched Job's own vector, `NStep.sec`), and the statement over the
pending-bit machine is `Sched/NvicStaleRun.lean`: there the controller's
rule and that the stale stub's core runs only for an owed vector are
derived for the run beside an execution. Since 2026-12-16 the third is not
assumed there either: `Sched/BudgetHold.lean`. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The transitions of `KStep` in which a Job executes, calls the Kernel or
takes its Budget event, or the processor idles. -/
inductive KJob (cfg : logic.Config NT NR NP) (P : Params) :
    KSt NT NR NP NL NS NE → KSt NT NR NP NL NS NE → Prop
  | lock (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0)
      (r : U8) (a c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hrun : 0 < x.run x.top) (hrl : 0 < x.rl x.top)
      (hc : c ≤ P.Kin) (ha : a ≤ P.L x.top r.val)
      (hal : ∀ p, topEntry x.k.sched p → c ≤ x.allow p)
      (hs : logic.kernel.Kernel.svc_lock x.k cfg r = ok (true, k')) :
      KJob cfg P x { x with
        k := k',
        allow := Function.update (deduct x.k.sched x.allow c) x.k.sched.lock_len.val (a - c),
        ks := c, kp := x.top,
        rl := Function.update x.rl x.top (x.rl x.top - 1) }
  | unlock (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0)
      (r : U8) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hrun : 0 < x.run x.top) (hru : 0 < x.ru x.top)
      (hc : c ≤ P.Kout)
      (hal : ∀ p, topEntry x.k.sched p → c ≤ x.allow p)
      (hs : logic.kernel.Kernel.svc_unlock x.k cfg r = ok (true, k')) :
      KJob cfg P x { x with
        k := k', allow := deduct x.k.sched x.allow c,
        ks := c, kp := x.top,
        ru := Function.update x.ru x.top (x.ru x.top - 1) }
  | finish (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0) (hj : JitterOk P x.st)
      (ec : U32) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hr0 : 0 < x.run x.top) (hr : x.run x.top ≤ 1)
      (hc : c ≤ P.Kc)
      (hal : ∀ p, topEntry x.k.sched p → c + 1 ≤ x.allow p)
      (hs : logic.kernel.Kernel.job_return x.k cfg ec = ok k') :
      KJob cfg P x { x with
        k := k', now := x.now + 1, run := Function.update x.run x.top 0,
        ks := c, kp := x.top }
  | svc_h (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hrun : 0 < x.run x.top) (hre : c ≤ x.re x.top)
      (hal : ∀ p, topEntry x.k.sched p → c ≤ x.allow p)
      (hcode : k' = x.k ∨
        ∃ kind t, logic.kernel.Kernel.record_event x.k cfg kind t = ok k') :
      KJob cfg P x { x with
        k := k', allow := deduct x.k.sched x.allow c,
        ks := c, kp := x.top,
        re := Function.update x.re x.top (x.re x.top - c) }
  | bevent_h (x : KSt NT NR NP NL NS NE)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hrun : 0 < x.run x.top) (hrb : 0 < x.rb x.top) (hc : c ≤ P.Kt)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k')
      (hs : k'.sched = x.k.sched) :
      KJob cfg P x { x with
        k := k', ks := c, kp := x.top,
        rb := Function.update x.rb x.top (x.rb x.top - 1) }
  | overrun_h (x : KSt NT NR NP NL NS NE)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (hj : JitterOk P x.st)
      (c : Nat) (r : Usize) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hr0 : 0 < x.run x.top) (hr : x.run x.top ≤ 1)
      (hstop : P.stop x.top = true) (hrb : 0 < x.rb x.top)
      (hc : c ≤ P.Kov)
      (hal : ∀ p, topEntry x.k.sched p → c + 1 ≤ x.allow p)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k')
      (hs : logic.sched.Sched.finish_top x.k.sched cfg = ok (r, k'.sched)) :
      KJob cfg P x { x with
        k := k', now := x.now + 1, run := Function.update x.run x.top 0,
        ks := c, kp := x.top }
  | overrun_p (x : KSt NT NR NP NL NS NE)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (hj : JitterOk P x.st)
      (c : Nat) (r : Usize) (s1 : logic.sched.Sched NT NR NL)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hr0 : 0 < x.run x.top) (hr : x.run x.top ≤ 1)
      (hstop : P.stop x.top = true) (hrb : 0 < x.rb x.top)
      (hc : c ≤ P.Kov)
      (hal : ∀ p, topEntry x.k.sched p → c + 1 ≤ x.allow p)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k')
      (hs : logic.sched.Sched.finish_top x.k.sched cfg = ok (r, s1))
      (hrs : RSteps cfg s1 k'.sched) :
      KJob cfg P x { x with
        k := k', now := x.now + 1,
        run := normRun k'.sched (Function.update x.run x.top 0),
        pend := normPend k'.sched x.pend,
        ks := c, kp := x.top }
  | bevent_r (x : KSt NT NR NP NL NS NE)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hrun : 0 < x.run x.top) (hrb : 0 < x.rb x.top) (hc : c ≤ P.Kt)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k') :
      KJob cfg P x { x with
        k := k', run := normRun k'.sched x.run, pend := normPend k'.sched x.pend,
        ks := c, kp := x.top,
        rb := Function.update x.rb x.top (x.rb x.top - 1) }
  | idle (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0) (hj : JitterOk P x.st)
      (hd : x.k.sched.depth.val = 0) :
      KJob cfg P x { x with now := x.now + 1 }
  | exec (x : KSt NT NR NP NL NS NE)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok none)
      (hk : x.ks = 0) (hj : JitterOk P x.st)
      (hd : 0 < x.k.sched.depth.val) (hr : 1 < x.run x.top)
      (hal : ∀ p, topEntry x.k.sched p → 0 < x.allow p) :
      KJob cfg P x { x with
        now := x.now + 1,
        run := Function.update x.run x.top (x.run x.top - 1),
        allow := deduct x.k.sched x.allow 1 }

/-- The owed vectors after a transition from scheduler state `s` to `s'`:
owed before, or its Task had a Release pending and `want` marks it (the
vector had been pended for that Release), and no Release pending after. -/
def oweK (owe want : Nat → Bool) (s s' : logic.sched.Sched NT NR NL) : Nat → Bool :=
  fun u => (owe u || (decide (rel s u = 1) && want u)) && decide (rel s' u ≠ 1)

/-- An owed vector's Task is one of the configuration and has no Release
pending (the second clause of `nreach_wf`). -/
def OweOk (owe : Nat → Bool) (s : logic.sched.Sched NT NR NL) : Prop :=
  ∀ u, owe u = true → u < NT.val ∧ rel s u ≠ 1

theorem OweOk.off {owe : Nat → Bool} {s : logic.sched.Sched NT NR NL} (h : OweOk owe s)
    {u : Nat} (hu : rel s u = 1) : owe u = false := by
  cases hb : owe u with
  | false => rfl
  | true => exact absurd hu (h u hb).2

/-- Where no pending Release is dropped, the clipped vectors are `oweK`'s. -/
theorem clip_oweK {owe want : Nat → Bool} {s s' : logic.sched.Sched NT NR NL} (ho : OweOk owe s)
    (hk : ∀ u, rel s u = 1 → rel s' u = 1) : ∀ u, clip owe s' u = oweK owe want s s' u := by
  intro u
  unfold clip oweK
  by_cases h1 : rel s u = 1
  · simp [ho.off h1, hk u h1]
  · simp [h1]

theorem oweK_self {owe want : Nat → Bool} {s : logic.sched.Sched NT NR NL} (ho : OweOk owe s) :
    ∀ u, owe u = oweK owe want s s u := by
  intro u
  unfold oweK
  by_cases h1 : rel s u = 1
  · simp [ho.off h1, h1]
  · simp [h1]

theorem clip_self {owe : Nat → Bool} {s : logic.sched.Sched NT NR NL} (ho : OweOk owe s) :
    ∀ u, owe u = clip owe s u := by
  intro u
  unfold clip
  by_cases h1 : rel s u = 1
  · simp [ho.off h1]
  · simp [h1]

/-- A transition that drops no pending Release and makes none, followed by
a response: the owed vectors are `oweK`'s. -/
theorem owe_comp {owe owe1 owe' want : Nat → Bool} {s s1 s' : logic.sched.Sched NT NR NL}
    (ho : OweOk owe s) (h1 : ∀ u, rel s1 u = 1 ↔ rel s u = 1)
    (h2 : ∀ u, rel s' u = rel s1 u ∨ rel s' u = 0)
    (e1 : ∀ u, owe1 u = clip owe s1 u)
    (e2 : ∀ u, owe' u = (owe1 u || (decide (rel s1 u = 1 ∧ rel s' u ≠ 1) && want u))) :
    ∀ u, owe' u = oweK owe want s s' u := by
  intro u
  rw [e2, e1]
  unfold clip oweK
  by_cases hs : rel s u = 1
  · have hs1 : rel s1 u = 1 := (h1 u).mpr hs
    simp [ho.off hs, hs, hs1, Bool.and_comm]
  · have hs1 : ¬ rel s1 u = 1 := fun h => hs ((h1 u).mp h)
    have hs' : ¬ rel s' u = 1 := by
      rcases h2 u with e | e <;> omega
    simp [hs, hs1, hs']

/-- The three maps of a state of the run, by index: the owed vectors
(`some true`), the unused allowances for a Budget event (`some false`) and
the unused allowances for a timed re-pend (`none`). -/
def pick3 (owe bud rep : Nat → Bool) : Option Bool → Nat → Bool
  | some true => owe
  | some false => bud
  | none => rep

section closed
variable {cfg : logic.Config NT NR NP} {P : Params}
  {R : St NT NR NL → (Option Bool → Nat → Bool) → Prop}

/-- `rsteps_reach_g` with the owed vectors (`o (some true)`), the unused
allowances for a Budget event (`o (some false)`) and for a timed re-pend
(`o none`): a response's drop of a pending Release leaves its
vector owed, with its allowance, where `want` marks the Task. -/
theorem rsteps_n (want : Nat → Bool)
    (hW : ∀ st o, R st o → ∀ z, OweOk (o z) st.s)
    (hE : ∀ st st' o, R st o → EvTr cfg P st st' → R st' (fun z => clip (o z) st'.s))
    (hC : ∀ (st : St NT NR NL) o (t : U8) (s' : logic.sched.Sched NT NR NL), R st o →
      logic.sched.Sched.clear_release st.s cfg t = ok s' → rel st.s t.val = 1 →
      R { st with s := s', pend := Function.update st.pend t.val 0 }
        (fun z => Function.update (o z) t.val true))
    {m : St NT NR NL} {o : Option Bool → Nat → Bool} (hm : R m o)
    {s' : logic.sched.Sched NT NR NL} (h : RSteps cfg m.s s') :
    ∃ (run' pend' : Nat → Nat) (o' : Option Bool → Nat → Bool),
      R { m with s := s', run := run', pend := pend' } o' ∧
      (∀ k, run' k = m.run k ∨ (k < NT.val ∧ run' k = 0)) ∧
      (∀ k, pend' k = m.pend k ∨ (k < NT.val ∧ pend' k = 0)) ∧
      (∀ z u, o' z u = (o z u || (decide (rel m.s u = 1 ∧ rel s' u ≠ 1) && want u))) := by
  induction h with
  | refl => exact ⟨m.run, m.pend, o, hm, fun _ => Or.inl rfl, fun _ => Or.inl rfl, by simp⟩
  | @tail b c hab hbc ih =>
    obtain ⟨run1, pend1, o1, hr1, hrun1, hpend1, ho1⟩ := ih
    have hinv : ∀ z, OweOk (o1 z) b := hW _ _ hr1
    -- the vectors unchanged where the Release states are
    have same : (∀ u, rel c u = rel b u) →
        ∀ z u, clip (o1 z) c u = (o z u || (decide (rel m.s u = 1 ∧ rel c u ≠ 1) && want u)) := by
      intro hrc z u
      unfold clip
      rw [hrc u, ← ho1 z u]
      by_cases hb1 : rel b u = 1
      · simp [(hinv z).off hb1]
      · simp [hb1]
    cases hbc with
    | kend r hf =>
      obtain ⟨_, _, hlt, hrl, _⟩ := finish_top_views hf
      refine ⟨Function.update run1 (stk b (b.depth.val - 1)) 0, pend1, fun z => clip (o1 z) c,
        hE _ _ _ hr1 (EvTr.kend _ r c hf), ?_, hpend1, same hrl⟩
      intro k
      by_cases hk : k = stk b (b.depth.val - 1)
      · right; rw [hk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hk]; exact hrun1 k
    | kkill p hp hk =>
      obtain ⟨hlt, hrl, _⟩ := kill_views hk
      refine ⟨Function.update run1 (stk b p.val) 0, pend1, fun z => clip (o1 z) c,
        hE _ _ _ hr1 (EvTr.kkill _ p c hp hk), ?_, hpend1, same hrl⟩
      intro k
      by_cases hkk : k = stk b p.val
      · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
      · rw [Function.update_of_ne hkk]; exact hrun1 k
    | kclear t hc =>
      obtain ⟨hlt, hrl, _⟩ := clear_release_views hc
      have hpd : ∀ k, Function.update pend1 t.val 0 k = m.pend k ∨
          (k < NT.val ∧ Function.update pend1 t.val 0 k = 0) := by
        intro k
        by_cases hkk : k = t.val
        · right; rw [hkk]; exact ⟨hlt, Function.update_self ..⟩
        · rw [Function.update_of_ne hkk]; exact hpend1 k
      have clipc : ∀ z u,
          (u = t.val → o1 z u = (o z u || (decide (rel m.s u = 1) && want u))) →
          clip (o1 z) c u = (o z u || (decide (rel m.s u = 1 ∧ rel c u ≠ 1) && want u)) := by
        intro z u hat
        unfold clip
        by_cases hut : u = t.val
        · have hc0 : rel c u = 0 := by rw [hrl]; simp [hut]
          rw [hat hut, hc0]
          simp
        · have hcu : rel c u = rel b u := by rw [hrl]; simp [hut]
          rw [hcu, ← ho1 z u]
          by_cases hbu : rel b u = 1
          · simp [(hinv z).off hbu]
          · simp [hbu]
      by_cases hb1 : rel b t.val = 1
      · have hm1 : rel m.s t.val = 1 := by
          rcases rsteps_rel hab t.val with e | e <;> omega
        by_cases hwt : want t.val = true
        · refine ⟨run1, Function.update pend1 t.val 0, fun z => Function.update (o1 z) t.val true,
            hC _ _ t c hr1 hc hb1, hrun1, hpd, ?_⟩
          intro z u
          dsimp only
          by_cases hut : u = t.val
          · have hc0 : rel c u = 0 := by rw [hrl]; simp [hut]
            rw [hut] at hc0 ⊢
            simp [hm1, hc0, hwt]
          · rw [Function.update_of_ne hut, ho1 z u]
            have : rel c u = rel b u := by rw [hrl]; simp [hut]
            rw [this]
        · refine ⟨run1, Function.update pend1 t.val 0, fun z => clip (o1 z) c,
            hE _ _ _ hr1 (EvTr.kclear _ t c hc), hrun1, hpd, fun z u => clipc z u ?_⟩
          intro hut
          rw [ho1 z u, hut]
          simp [hb1, hwt]
      · refine ⟨run1, Function.update pend1 t.val 0, fun z => clip (o1 z) c,
          hE _ _ _ hr1 (EvTr.kclear _ t c hc), hrun1, hpd, fun z u => clipc z u ?_⟩
        intro hut
        have hbu : ¬ rel b u = 1 := by rw [hut]; exact hb1
        rw [ho1 z u]
        by_cases hmu : rel m.s u = 1
        · have : o z u = false := (hW _ _ hm z).off hmu
          have hb0 : rel b u = 0 := by
            rcases rsteps_rel hab u with e | e <;> omega
          simp [this, hmu, hb0]
        · simp [hmu]

/-- `rsteps_norm_g` with the owed vectors and the unused allowances. -/
theorem rsteps_norm_n (want : Nat → Bool)
    (hWf : ∀ st o, R st o → Wf cfg P st)
    (hW : ∀ st o, R st o → ∀ z, OweOk (o z) st.s)
    (hE : ∀ st st' o, R st o → EvTr cfg P st st' → R st' (fun z => clip (o z) st'.s))
    (hC : ∀ (st : St NT NR NL) o (t : U8) (s' : logic.sched.Sched NT NR NL), R st o →
      logic.sched.Sched.clear_release st.s cfg t = ok s' → rel st.s t.val = 1 →
      R { st with s := s', pend := Function.update st.pend t.val 0 }
        (fun z => Function.update (o z) t.val true))
    {m : St NT NR NL} {o : Option Bool → Nat → Bool} (hm : R m o)
    {s' : logic.sched.Sched NT NR NL} (h : RSteps cfg m.s s') :
    ∃ o' : Option Bool → Nat → Bool,
      R { m with s := s', run := normRun s' m.run, pend := normPend s' m.pend } o' ∧
      (∀ z u, o' z u = (o z u || (decide (rel m.s u = 1 ∧ rel s' u ≠ 1) && want u))) := by
  obtain ⟨run', pend', owe', hr, hrun, hpend, ho⟩ := rsteps_n want hW hE hC hm h
  have w := hWf _ _ hr
  have e1 : run' = normRun s' m.run := by
    funext k
    unfold normRun
    by_cases hc : k < NT.val ∧ job s' k ≠ 1
    · rw [ite_eq_left_of_eq_true _ _ (eq_true hc)]
      have := (w.run_iff k hc.1)
      dsimp only at this
      by_contra h0
      exact hc.2 (this.mp (by omega))
    · rw [ite_eq_right_of_eq_false _ _ (eq_false hc)]
      rcases hrun k with e | ⟨hk, e⟩
      · exact e
      · have hj : job s' k = 1 := by
          by_contra hj; exact hc ⟨hk, hj⟩
        have := (w.run_iff k hk).mpr hj
        dsimp only at this
        omega
  have e2 : pend' = normPend s' m.pend := by
    funext k
    unfold normPend
    by_cases hc : k < NT.val ∧ rel s' k ≠ 1
    · rw [ite_eq_left_of_eq_true _ _ (eq_true hc)]
      have := (w.pend_iff k hc.1)
      dsimp only at this
      by_contra h0
      exact hc.2 (this.mp (by omega))
    · rw [ite_eq_right_of_eq_false _ _ (eq_false hc)]
      rcases hpend k with e | ⟨hk, e⟩
      · exact e
      · have hj : rel s' k = 1 := by
          by_contra hj; exact hc ⟨hk, hj⟩
        have := (w.pend_iff k hk).mpr hj
        dsimp only at this
        omega
  rw [← e1, ← e2]
  exact ⟨owe', hr, ho⟩

set_option maxHeartbeats 1600000 in
/-- **One transition over the Kernel's functions that starts no Job stays
in any set of states and owed vectors closed under the transitions of
`NStep`**, and the owed vectors after it are `oweK`'s. `hL`: the lock stack
does not grow (inside a window), or the set is closed under a Job's
transitions with no further condition (outside one). -/
theorem kn_step (want : Nat → Bool) (hNT : NT.val ≤ 256)
    (hWf : ∀ st o, R st o → Wf cfg P st)
    (hW : ∀ st o, R st o → ∀ z, OweOk (o z) st.s)
    (hE : ∀ st st' o, R st o → EvTr cfg P st st' → R st' (fun z => clip (o z) st'.s))
    (hC : ∀ (st : St NT NR NL) o (t : U8) (s' : logic.sched.Sched NT NR NL), R st o →
      logic.sched.Sched.clear_release st.s cfg t = ok s' → rel st.s t.val = 1 →
      R { st with s := s', pend := Function.update st.pend t.val 0 }
        (fun z => Function.update (o z) t.val true))
    (hJ : ∀ st st' o, R st o → JTr cfg P st st' → WStep cfg P st st' →
      Held cfg (o (some true)) st.s → R st' (fun z => clip (o z) st'.s))
    {x y : KSt NT NR NP NL NS NE} {o : Option Bool → Nat → Bool} (hs : KStep cfg P x y)
    (hdp : y.k.sched.depth.val ≤ x.k.sched.depth.val)
    (hL : y.k.sched.lock_len.val ≤ x.k.sched.lock_len.val ∨
      ∀ st st' o, R st o → JTr cfg P st st' → Held cfg (o (some true)) st.s →
        R st' (fun z => clip (o z) st'.s))
    (hjg : KJob cfg P x y → Held cfg (o (some true)) x.k.sched)
    (ih : R x.st o) :
    ∃ o', R y.st o' ∧ ∀ z u, o' z u = oweK (o z) want x.k.sched y.k.sched u := by
  have w := hWf _ _ ih
  have ho : ∀ z, OweOk (o z) x.k.sched := hW _ _ ih
  -- a response from the state as it stands
  have resp : ∀ {k' : logic.kernel.Kernel NT NR NP NL NS NE}, RSteps cfg x.k.sched k'.sched →
      ∃ owe', R (KSt.st { x with
          k := k', run := normRun k'.sched x.run, pend := normPend k'.sched x.pend }) owe' ∧
        ∀ z u, owe' z u = oweK (o z) want x.k.sched k'.sched u := by
    intro k' hrs
    obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC ih hrs
    exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (clip_self (ho z)) (ho' z)⟩
  cases hs with
  | jarrive t ht hsp =>
    exact ⟨_, hE _ _ _ ih (EvTr.jarrive x.st t ht hsp), fun z => clip_oweK (ho z) (fun _ h => h)⟩
  | earrive q hq hsp =>
    exact ⟨_, hE _ _ _ ih (EvTr.earrive x.st q hq hsp), fun z => clip_oweK (ho z) (fun _ h => h)⟩
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases periodic_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · obtain ⟨_, hrv, _⟩ := make_pending_views hmp
      have hr1 : rel k'.sched t.val = 1 := by rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact ⟨_, hE _ _ _ ih (EvTr.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp),
        fun z => clip_oweK (ho z) (fun u h => by rw [hrv]; split <;> first | rfl | exact h)⟩
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ _ ih (EvTr.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
      exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases intake_release_eff hs with ⟨hr0, hmp⟩ | ⟨s1, hr0, hdf, hrs⟩ | hrs
    · obtain ⟨_, hrv, _⟩ := make_pending_views hmp
      have hr1 : rel k'.sched t.val = 1 := by rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact ⟨_, hE _ _ _ ih (EvTr.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp),
        fun z => clip_oweK (ho z) (fun u h => by rw [hrv]; split <;> first | rfl | exact h)⟩
    · obtain ⟨_, hrv, _⟩ := defer_views hdf
      have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨_, h1⟩
        have h2 := hrv t.val
        simp only [ite_true] at h2
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ _ ih (EvTr.edefer x.st q t c s1 hq hk hw hrel hc hr0 hdf)
      obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
      refine ⟨owe', hr', fun z => owe_comp (ho z) (fun u => ?_) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
      rw [hrv]
      by_cases hut : u = t.val
      · subst hut; simp [hr0]
      · simp [hut]
    · have hnm : ¬ (rel x.k.sched t.val = 0 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ _ ih (EvTr.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
      exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | dispatch t pc c k' hk hsel hc hs =>
    exfalso
    obtain ⟨_, _, _, _, _, hdep, _⟩ := start_views (dispatch_eff hs)
    dsimp only at hdp
    omega
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    have hg := hjg (KJob.lock x hsel hk r a c k' hrun hrl hc ha hal hs)
    obtain ⟨hss, _, _, hll, _⟩ := lock_views (svc_lock_eff hs)
    rcases hL with hlk | hJL
    · exfalso
      dsimp only at hlk
      omega
    · exact ⟨_, hJL _ _ _ ih (JTr.lock x.st (none_elig hNT w hsel) hk r a c k'.sched
          hrun hrl hc ha hal (svc_lock_eff hs)) hg,
        fun z => clip_oweK (ho z) (fun u h => by rw [hss.1 u]; exact h)⟩
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    have hg := hjg (KJob.unlock x hsel hk r c k' hrun hru hc hal hs)
    obtain ⟨hss, _⟩ := unlock_views (svc_unlock_eff hs)
    exact ⟨_, hJ _ _ _ ih
        (JTr.unlock x.st (none_elig hNT w hsel) hk r c k'.sched hrun hru hc hal (svc_unlock_eff hs))
        (WStep.unlock x.st (none_elig hNT w hsel) hk r c k'.sched hrun hru hc hal
          (svc_unlock_eff hs)) hg,
      fun z => clip_oweK (ho z) (fun u h => by rw [hss.1 u]; exact h)⟩
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    have hg := hjg (KJob.finish x hsel hk hj ec c k' hd hr0 hr hc hal hs)
    obtain ⟨r, hf⟩ := job_return_eff hs
    obtain ⟨_, _, _, hrl, _⟩ := finish_top_views hf
    exact ⟨_, hJ _ _ _ ih
        (JTr.finish x.st (none_elig hNT w hsel) hk hj false c r k'.sched hd hr0 hr
          (fun h => by cases h) hc hal hf)
        (WStep.finish x.st (none_elig hNT w hsel) hk hj false c r k'.sched hd hr0 hr
          (fun h => by cases h) hc hal hf) hg,
      fun z => clip_oweK (ho z) (fun u h => by rw [hrl u]; exact h)⟩
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    obtain ⟨_, _, _, hrl, _⟩ := finish_top_views hf
    exact ⟨_, hE _ _ _ ih (EvTr.kend x.st r k'.sched hf),
      fun z => clip_oweK (ho z) (fun u h => by rw [hrl u]; exact h)⟩
  | resp partition response cause t k' hs => exact resp (apply_response_r hs)
  | faulted kind kn k' hs => exact resp (fault_r hs)
  | faulted_of kind t k' hs => exact resp (fault_of_r hs)
  | bserved t i k' hs => exact resp (budget_event_eff hs)
  | opend i k1 k' hcode h1 hs =>
    have hr := enter_safe_state_r hs
    rw [h1] at hr
    exact resp hr
  | settle r k' hs =>
    refine ⟨o, ?_, ?_⟩
    · have := ih
      dsimp only [KSt.st] at this ⊢
      rw [settle_sched hs]
      exact this
    · intro z
      dsimp only
      rw [settle_sched hs]
      exact oweK_self (ho z)
  | observed now k' hs =>
    refine ⟨o, ?_, ?_⟩
    · have := ih
      dsimp only [KSt.st] at this ⊢
      rw [observe_sched hs]
      exact this
    · intro z
      dsimp only
      rw [observe_sched hs]
      exact oweK_self (ho z)
  | charged t rc b hs => exact ⟨o, ih, fun z => oweK_self (ho z)⟩
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact ⟨o, ih, fun z => oweK_self (ho z)⟩
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact ⟨o, ih, fun z => oweK_self (ho z)⟩
  | logged kind task partition prs detail k' hs =>
    refine ⟨o, ?_, ?_⟩
    · have := ih
      dsimp only [KSt.st] at this ⊢
      rw [push_event_sched hs]
      exact this
    · intro z
      dsimp only
      rw [push_event_sched hs]
      exact oweK_self (ho z)
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rcases deferred_release_eff hs with ⟨hr0, hmp⟩ | hrs
    · obtain ⟨_, hrv, _⟩ := make_pending_views hmp
      have hr1 : rel k'.sched t.val = 1 := by rw [hrv]; simp
      obtain ⟨hj, hd1, hd2⟩ := hmade hr0 hr1
      rw [ite_eq_left_of_eq_true _ _ (eq_true ⟨hr0, hr1⟩)]
      exact ⟨_, hE _ _ _ ih (EvTr.erel x.st q t d c k'.sched hq hk hw hrel hj hd1 hd2 hc hmp),
        fun z => clip_oweK (ho z) (fun u h => by rw [hrv]; split <;> first | rfl | exact h)⟩
    · have hnm : ¬ (rel x.k.sched t.val = 2 ∧ rel k'.sched t.val = 1) := by
        rintro ⟨h0, h1⟩
        rcases rsteps_rel hrs t.val with e | e <;> omega
      rw [ite_eq_right_of_eq_false _ _ (eq_false hnm)]
      have h1 := hE _ _ _ ih (EvTr.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
      exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | deadline q c t i k' hq hk hw hc hdl hs =>
    have h1 := hE _ _ _ ih (EvTr.eplain x.st q c hq hk hw hc hdl)
    have hrs := deadline_miss_eff hs
    obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
    exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | plain_h q c k' hq hk hw hc hnd i hcode hs =>
    refine ⟨fun z => clip (o z) x.k.sched, ?_, ?_⟩
    · have := hE _ _ _ ih (EvTr.eplain x.st q c hq hk hw hc
        (fun t' ht' => by rw [hnd] at ht'; cases ht'))
      dsimp only [KSt.st] at this ⊢
      rw [hs]
      exact this
    · intro z
      dsimp only
      rw [hs]
      exact clip_oweK (ho z) (fun _ h => h)
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    have hg := hjg (KJob.svc_h x hsel hk c k' hd hrun hre hal hcode)
    have hs : k'.sched = x.k.sched := by
      rcases hcode with e | ⟨kind, t, h⟩
      · rw [e]
      · exact record_event_sched h
    refine ⟨fun z => clip (o z) x.k.sched, ?_, ?_⟩
    · have := hJ _ _ _ ih (JTr.svc x.st (none_elig hNT w hsel) hk c hd hrun hre hal)
        (WStep.svc x.st (none_elig hNT w hsel) hk c hd hrun hre hal) hg
      dsimp only [KSt.st] at this ⊢
      rw [hs]
      exact this
    · intro z
      dsimp only
      rw [hs]
      exact clip_oweK (ho z) (fun _ h => h)
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    have hg := hjg (KJob.bevent_h x hq harmed hk c k' hd hrun hrb hc t i hcode hs)
    have hsel := hq harmed
    refine ⟨fun z => clip (o z) x.k.sched, ?_, ?_⟩
    · have := hJ _ _ _ ih (JTr.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
        (WStep.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc) hg
      dsimp only [KSt.st] at this ⊢
      rw [hs]
      exact this
    · intro z
      dsimp only
      rw [hs]
      exact clip_oweK (ho z) (fun _ h => h)
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    have hg := hjg (KJob.overrun_h x hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs)
    have hsel := hq harmed
    obtain ⟨_, _, _, hrl, _⟩ := finish_top_views hs
    exact ⟨_, hJ _ _ _ ih
        (JTr.finish x.st (none_elig hNT w hsel) hk hj true c r k'.sched hd hr0 hr
          (fun _ => ⟨hstop, hrb⟩) hc hal hs)
        (WStep.finish x.st (none_elig hNT w hsel) hk hj true c r k'.sched hd hr0 hr
          (fun _ => ⟨hstop, hrb⟩) hc hal hs) hg,
      fun z => clip_oweK (ho z) (fun u h => by rw [hrl u]; exact h)⟩
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    have hg := hjg (KJob.overrun_p x hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i
      hcode hs hrs)
    have hsel := hq harmed
    obtain ⟨_, _, _, hrl, _⟩ := finish_top_views hs
    have h1 := hJ _ _ _ ih
      (JTr.finish x.st (none_elig hNT w hsel) hk hj true c r s1 hd hr0 hr
        (fun _ => ⟨hstop, hrb⟩) hc hal hs)
      (WStep.finish x.st (none_elig hNT w hsel) hk hj true c r s1 hd hr0 hr
        (fun _ => ⟨hstop, hrb⟩) hc hal hs) hg
    obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
    exact ⟨owe', hr', fun z => owe_comp (ho z) (fun u => by rw [hrl u]) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    have hg := hjg (KJob.bevent_r x hq harmed hk c k' hd hrun hrb hc t i hcode)
    have hsel := hq harmed
    have h1 := hJ _ _ _ ih (JTr.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc)
      (WStep.bevent x.st (none_elig hNT w hsel) hk c hd hrun hrb hc) hg
    have hrs := budget_event_eff hcode
    obtain ⟨owe', hr', ho'⟩ := rsteps_norm_n want hWf hW hE hC h1 hrs
    exact ⟨owe', hr', fun z => owe_comp (ho z) (fun _ => Iff.rfl) (rsteps_rel hrs) (fun _ => rfl) (ho' z)⟩
  | ktick hk hj =>
    exact ⟨_, hE _ _ _ ih (EvTr.ktick x.st hk hj), fun z => clip_oweK (ho z) (fun _ h => h)⟩
  | idle hsel hk hj hd =>
    have hg := hjg (KJob.idle x hsel hk hj hd)
    exact ⟨_, hJ _ _ _ ih (JTr.idle x.st (none_elig hNT w hsel) hk hj hd)
        (WStep.idle x.st (none_elig hNT w hsel) hk hj hd) hg,
      fun z => clip_oweK (ho z) (fun _ h => h)⟩
  | exec hsel hk hj hd hr hal =>
    have hg := hjg (KJob.exec x hsel hk hj hd hr hal)
    exact ⟨_, hJ _ _ _ ih (JTr.exec x.st (none_elig hNT w hsel) hk hj hd hr hal)
        (WStep.exec x.st (none_elig hNT w hsel) hk hj hd hr hal) hg,
      fun z => clip_oweK (ho z) (fun _ h => h)⟩

end closed

/-! ## The run -/

/-- A state of the run over the Kernel's functions, the Task of a dispatch
stub taken and not yet run, the owed vectors, and those whose dropped
Release's allowance for one Budget event is unused, and those whose
dropped Release's allowance for one timed re-pend is unused. -/
structure KNSt (NT NR NP NL NS NE : Usize) where
  x : KSt NT NR NP NL NS NE
  late : Option Nat
  owe : Nat → Bool
  bud : Nat → Bool
  rep : Nat → Bool

/-- One transition of the run over the Kernel's functions in which a stale
stub takes time. -/
inductive KNStep (cfg : logic.Config NT NR NP) (P : Params) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | base (x x' : KSt NT NR NP NL NS NE) (owe bud rep want : Nat → Bool) (h : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hj : KJob cfg P x x' → Held cfg owe x.k.sched) :
      KNStep cfg P ⟨x, none, owe, bud, rep⟩ ⟨x', none, oweK owe want x.k.sched x'.k.sched,
        oweK bud want x.k.sched x'.k.sched, oweK rep want x.k.sched x'.k.sched⟩
  | arr (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (t : Nat)
      (ht : t < NT.val) (hsp : ∀ r, x.jl t = some r → r + P.T t ≤ x.now) :
      KNStep cfg P ⟨x, l, owe, bud, rep⟩ ⟨{ x with
        jl := Function.update x.jl t (some x.now),
        jwait := Function.update x.jwait t true }, l, owe, bud, rep⟩
  | disp (x : KSt NT NR NP NL NS NE) (t : U8) (pc : U32) (c : Nat)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE) (owe bud rep : Nat → Bool)
      (hk : x.ks = 0)
      (hsel : logic.sched.Sched.select x.k.sched cfg = ok (some t))
      (hc : c ≤ P.Kd)
      (hs : logic.kernel.Kernel.dispatch x.k cfg t pc = ok k')
      (hg : ∀ u, owe u = true → Tk cfg (prio cfg u) x.k.sched → prio cfg u ≤ prio cfg t.val) :
      KNStep cfg P ⟨x, none, owe, bud, rep⟩ ⟨{ x with
        k := k', run := Function.update x.run t.val (x.pend t.val),
        pend := Function.update x.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x.rl t.val (P.S t.val),
        ru := Function.update x.ru t.val (P.S t.val),
        re := Function.update x.re t.val (P.EP t.val),
        rb := Function.update x.rb t.val 1 }, none, clip owe k'.sched, clip bud k'.sched, clip rep k'.sched⟩
  | take (x : KSt NT NR NP NL NS NE) (t : Nat) (owe bud rep : Nat → Bool) (hk : x.ks = 0)
      (htk : Tk cfg (prio cfg t) x.k.sched)
      (hmax : ∀ u, Elig cfg x.k.sched u → prio cfg u ≤ prio cfg t)
      (hown : ∀ u, owe u = true → prio cfg u ≤ prio cfg t) :
      KNStep cfg P ⟨x, none, owe, bud, rep⟩ ⟨x, some t, owe, bud, rep⟩
  | ev (x x' : KSt NT NR NP NL NS NE) (t : Nat) (owe bud rep want : Nat → Bool) (h : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val)
      (hj : KJob cfg P x x' → Held cfg owe x.k.sched) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩ ⟨x', some t, oweK owe want x.k.sched x'.k.sched,
          oweK bud want x.k.sched x'.k.sched, oweK rep want x.k.sched x'.k.sched⟩
  | bev (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (u : Nat)
      (hq : Quieted cfg x.k)
      (harmed : topBudgetArmed x.k cfg)
      (hk : x.ks = 0) (c : Nat) (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hd : 0 < x.k.sched.depth.val)
      (hrun : 0 < x.run x.top) (hrb : 0 < x.rb x.top) (hc : c ≤ P.Kt)
      (t : U8) (i : Usize)
      (hcode : logic.kernel.Kernel.budget_event x.k cfg t i = ok k')
      (hs : k'.sched = x.k.sched)
      (hb : bud u = true) (htk : Tk cfg (prio cfg u) x.k.sched)
      (hmx : ∀ v, owe v = true → Tk cfg (prio cfg v) x.k.sched → prio cfg v ≤ prio cfg u) :
      KNStep cfg P ⟨x, l, owe, bud, rep⟩ ⟨{ x with
        k := k', ks := c, kp := x.top,
        rb := Function.update x.rb x.top (x.rb x.top - 1) }, l, owe, Function.update bud u false, rep⟩
  | ldisp (x : KSt NT NR NP NL NS NE) (t : U8) (pc : U32) (c : Nat)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE) (owe bud rep : Nat → Bool)
      (hk : x.ks = 0) (he : Elig cfg x.k.sched t.val) (hc : c ≤ P.Kd)
      (hs : logic.kernel.Kernel.dispatch x.k cfg t pc = ok k') :
      KNStep cfg P ⟨x, some t.val, owe, bud, rep⟩ ⟨{ x with
        k := k', run := Function.update x.run t.val (x.pend t.val),
        pend := Function.update x.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x.rl t.val (P.S t.val),
        ru := Function.update x.ru t.val (P.S t.val),
        re := Function.update x.re t.val (P.EP t.val),
        rb := Function.update x.rb t.val 1 }, none, owe, bud, rep⟩
  | drop (x : KSt NT NR NP NL NS NE) (t : Nat) (owe bud rep : Nat → Bool)
      (he : Elig cfg x.k.sched t) : KNStep cfg P ⟨x, some t, owe, bud, rep⟩ ⟨x, none, owe, bud, rep⟩
  | repend (x : KSt NT NR NP NL NS NE) (t : Nat) (owe bud rep : Nat → Bool) (ho : owe t = true) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩ ⟨x, none, owe, bud, rep⟩
  | stale (x : KSt NT NR NP NL NS NE) (t c : Nat) (owe bud rep : Nat → Bool) (hk : x.ks = 0)
      (ho : owe t = true) (hc : c ≤ P.Kd) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩
        ⟨{ x with ks := c, kp := t }, none, Function.update owe t false,
          Function.update bud t false, Function.update rep t false⟩
  -- 2026-12-10: the stub's core that pends its own vector again over an
  -- owed unwind, with its time (`NStep.rdrop`).
  -- 2026-12-11: an owed stub's core that returns with its vector pending
  -- again, with its time (`NStep.rept`).
  | rept (x : KSt NT NR NP NL NS NE) (t c : Nat) (owe bud rep : Nat → Bool) (hk : x.ks = 0)
      (ho : owe t = true) (hb : bud t = true) (hkt : P.Kd ≤ P.Kt) (hc : c ≤ P.Kd) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩
        ⟨{ x with ks := c, kp := t }, none, owe, Function.update bud t false, rep⟩
  -- 2026-12-12: the same, paid from the dropped Release's third allowance
  -- (`NStep.rept2`).
  | rept2 (x : KSt NT NR NP NL NS NE) (t c : Nat) (owe bud rep : Nat → Bool) (hk : x.ks = 0)
      (ho : owe t = true) (hr : rep t = true) (hep : P.Kd ≤ P.EP t) (hc : c ≤ P.Kd) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩
        ⟨{ x with ks := c, kp := t }, none, owe, bud, Function.update rep t false⟩
  | rdrop (x : KSt NT NR NP NL NS NE) (t c : Nat) (owe bud rep : Nat → Bool) (hk : x.ks = 0)
      (he : Elig cfg x.k.sched t) (hc : c ≤ P.Kd) (hpd : P.Kd < x.pend t) :
      KNStep cfg P ⟨x, some t, owe, bud, rep⟩
        ⟨{ x with pend := Function.update x.pend t (x.pend t - P.Kd), ks := c, kp := t },
          none, owe, bud, rep⟩
  -- 2026-12-10: the second entry of a dispatched Job's own vector (`NStep.sec`).
  | sec (x : KSt NT NR NP NL NS NE) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hot : owe t = false) (hr : rel x.k.sched t ≠ 1) (hjob : job x.k.sched t = 1)
      (hre : P.Kd ≤ x.re t) :
      KNStep cfg P ⟨x, none, owe, bud, rep⟩
        ⟨{ x with re := Function.update x.re t (x.re t - P.Kd) }, none,
          Function.update owe t true, bud, rep⟩
  -- 2026-12-17: such a Job sets one dispatch aside for a further entry
  -- (`NStep.sav`).
  | sav (x : KSt NT NR NP NL NS NE) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hot : owe t = true) (hjob : job x.k.sched t = 1) (hrun : P.Kd < x.run t) :
      KNStep cfg P ⟨x, none, owe, bud, rep⟩
        ⟨{ x with run := Function.update x.run t (x.run t - P.Kd) }, none,
          owe, bud, Function.update rep t true⟩

/-- The states that run reaches from boot. -/
inductive KNReach (cfg : logic.Config NT NR NP) (P : Params) : KNSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) :
      KNReach cfg P ⟨KSt.boot k0, none, fun _ => false, fun _ => false, fun _ => false⟩
  | step (y y' : KNSt NT NR NP NL NS NE) (h : KNReach cfg P y) (hs : KNStep cfg P y y') :
      KNReach cfg P y'

/-- **Every state a run over the Kernel's functions reaches is, read
through its scheduler state and accounts, a state of the run of
`Sched/Stale.lean`, with the same owed vectors and allowances.** -/
theorem knsim {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {y : KNSt NT NR NP NL NS NE} (h : KNReach cfg P y) :
    NReach cfg P ⟨⟨y.x.st, y.late⟩, y.owe, y.bud, y.rep⟩ := by
  have okz : ∀ {n : NSt NT NR NL}, NReach cfg P n →
      ∀ z, OweOk (pick3 n.owe n.bud n.rep z) n.x.st.s := by
    intro n hn z
    obtain ⟨_, ho, hbo, hro, _⟩ := nreach_wf hn
    rcases z with _ | _ | _
    · exact fun u hu => ho u (hro u hu)
    · exact fun u hu => ho u (hbo u hu)
    · exact ho
  induction h with
  | boot k0 h0 => exact NReach.boot _ h0
  | step y y' _ hs ih =>
    cases hs with
    | base x x' owe bud rep want h hdp hj =>
      obtain ⟨o', hr, he⟩ := kn_step want hNT
        (R := fun st o => NReach cfg P ⟨⟨st, none⟩, o (some true), o (some false), o none⟩)
        (fun _ _ h => (nreach_wf h).1)
        (fun _ o h z => by have := okz h z; rcases z with _ | _ | _ <;> exact this)
        (fun a b o h e => NReach.step _ _ h (NStep.evt a b (o (some true)) (o (some false)) (o none) e))
        (fun st o t s' h hc hr =>
          NReach.step _ _ h (NStep.clr st none (o (some true)) (o (some false)) (o none) t s' hc hr))
        (fun a b o h j _ g => NReach.step _ _ h (NStep.job a b (o (some true)) (o (some false)) (o none) j g))
        (o := pick3 owe bud rep) h hdp
        (Or.inr (fun a b o h j g => NReach.step _ _ h (NStep.job a b (o (some true)) (o (some false)) (o none) j g)))
        hj ih
      have e1 : o' (some true) = oweK owe want x.k.sched x'.k.sched := funext (he (some true))
      have e2 : o' (some false) = oweK bud want x.k.sched x'.k.sched := funext (he (some false))
      have e3 : o' none = oweK rep want x.k.sched x'.k.sched := funext (he none)
      rw [e1, e2, e3] at hr
      exact hr
    | arr x l owe bud rep t ht hsp =>
      obtain ⟨_, ho, hbo, hro, _⟩ := nreach_wf ih
      have ho' : OweOk owe x.k.sched := ho
      have hb' : OweOk bud x.k.sched := fun u hu => ho u (hbo u hu)
      have hr' : OweOk rep x.k.sched := fun u hu => ho u (hro u hu)
      have e : clip owe x.k.sched = owe := funext fun u => (clip_self ho' u).symm
      have eb : clip bud x.k.sched = bud := funext fun u => (clip_self hb' u).symm
      have er : clip rep x.k.sched = rep := funext fun u => (clip_self hr' u).symm
      cases l with
      | none =>
        have h1 := NReach.step _ _ ih (NStep.evt x.st _ owe bud rep (EvTr.jarrive x.st t ht hsp))
        dsimp only [KSt.st] at h1 ⊢
        rw [e, eb, er] at h1
        exact h1
      | some t0 =>
        have h1 := NReach.step _ _ ih (NStep.wevt x.st _ t0 owe bud rep (EvTr.jarrive x.st t ht hsp))
        dsimp only [KSt.st] at h1 ⊢
        rw [e, eb, er] at h1
        exact h1
    | disp x t pc c k' owe bud rep hk hsel hc hs hg =>
      obtain ⟨he, hmax⟩ := select_some hNT hsel
      exact NReach.step _ _ ih (NStep.dsp x.st _ t.val owe bud rep
        (DTr.dispatch x.st t c k'.sched hk he hc (dispatch_eff hs)) hmax hg)
    | take x t owe bud rep hk htk hmax hown =>
      exact NReach.step _ _ ih (NStep.take x.st t owe bud rep hk htk hmax hown)
    | ev x x' t owe bud rep want h hdp hlk hj =>
      obtain ⟨o', hr, he⟩ := kn_step want hNT
        (R := fun st o => NReach cfg P ⟨⟨st, some t⟩, o (some true), o (some false), o none⟩)
        (fun _ _ h => (nreach_wf h).1)
        (fun _ o h z => by have := okz h z; rcases z with _ | _ | _ <;> exact this)
        (fun a b o h e => NReach.step _ _ h (NStep.wevt a b t (o (some true)) (o (some false)) (o none) e))
        (fun st o u s' h hc hr =>
          NReach.step _ _ h (NStep.clr st (some t) (o (some true)) (o (some false)) (o none) u s' hc hr))
        (fun a b o h j wj g => NReach.step _ _ h (NStep.wjob a b t (o (some true)) (o (some false)) (o none) j wj g))
        (o := pick3 owe bud rep) h hdp (Or.inl hlk) hj ih
      have e1 : o' (some true) = oweK owe want x.k.sched x'.k.sched := funext (he (some true))
      have e2 : o' (some false) = oweK bud want x.k.sched x'.k.sched := funext (he (some false))
      have e3 : o' none = oweK rep want x.k.sched x'.k.sched := funext (he none)
      rw [e1, e2, e3] at hr
      exact hr
    | bev x l owe bud rep u hq harmed hk c k' hd hrun hrb hc t i hcode hs hb htk hmx =>
      have w := (nreach_wf ih).1
      have hne := none_elig hNT w (hq harmed)
      have h1 := NReach.step _ _ ih
        (NStep.bev x.st l owe bud rep u c hne hk hd hrun hrb hc hb htk hmx)
      dsimp only [KSt.st] at h1 ⊢
      rw [hs]
      exact h1
    | ldisp x t pc c k' owe bud rep hk he hc hs =>
      exact NReach.step _ _ ih (NStep.ldisp x.st t c k'.sched owe bud rep hk he hc (dispatch_eff hs))
    | drop x t owe bud rep he => exact NReach.step _ _ ih (NStep.drop x.st t owe bud rep he)
    | repend x t owe bud rep ho => exact NReach.step _ _ ih (NStep.repend x.st t owe bud rep ho)
    | stale x t c owe bud rep hk ho hc =>
      exact NReach.step _ _ ih (NStep.stale x.st t c owe bud rep hk ho hc)
    | rept x t c owe bud rep hk ho hb hkt hc =>
      exact NReach.step _ _ ih (NStep.rept x.st t c owe bud rep hk ho hb hkt hc)
    | rept2 x t c owe bud rep hk ho hr hep hc =>
      exact NReach.step _ _ ih (NStep.rept2 x.st t c owe bud rep hk ho hr hep hc)
    | rdrop x t c owe bud rep hk he hc hpd =>
      exact NReach.step _ _ ih (NStep.rdrop x.st t c owe bud rep hk he hc hpd)
    | sec x owe bud rep t ht hot hr hjob hre =>
      exact NReach.step _ _ ih (NStep.sec x.st owe bud rep t ht hot hr hjob hre)
    | sav x owe bud rep t ht hot hjob hrun =>
      exact NReach.step _ _ ih (NStep.sav x.st owe bud rep t ht hot hjob hrun)

/-- The structure invariant, the owed vectors' Tasks and the allowances at
every state of the run. -/
theorem knreach_wf {cfg : logic.Config NT NR NP} {P : Params} (hNT : NT.val ≤ 256)
    {y : KNSt NT NR NP NL NS NE} (h : KNReach cfg P y) :
    Wf cfg P y.x.st ∧ OweOk y.owe y.x.k.sched ∧ (∀ u, y.bud u = true → y.owe u = true) ∧
    (∀ u, y.rep u = true → y.owe u = true) ∧
    (∀ t, y.late = some t → Tk cfg (prio cfg t) y.x.k.sched) :=
  nreach_wf (knsim hNT h)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the Kernel's functions with a stale stub that takes
time.** The statement and the hypotheses of `property18L_kernel`, for the
run `KNStep`. -/
theorem property18N_kernel {cfg : logic.Config NT NR NP}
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
    (hprio : ∀ k t, tasks.val[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio cfg k < prio cfg i →
      prio cfg i ≤ ceil cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : KNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18N tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio hbud
    hDT hKd hL i v hv hsched ⟨y.late, y.owe, y.bud, y.rep, knsim hNT hreach⟩ hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- `property18N_kernel` for the inputs the Analyzer's checks accept. -/
theorem property18N_kernel_checked {cfg : logic.Config NT NR NP}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hcheck : rsk_analyzer.terms.check_inputs tasks sites windows = ok none)
    (hparams : rsk_analyzer.terms.check_params p = ok true)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hcfg : ∀ (k : Nat) (t : TaskIn), tasks.val[k]? = some t → prio cfg k = t.priority.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio cfg k < prio cfg i →
      prio cfg i ≤ ceil cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : KNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18N_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
    (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL i v hv hsched
    hreach hpos

end P18
