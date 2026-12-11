import Sched.LateLink
import Sched.Defer
open Aeneas Aeneas.Std Result

/-!
# Property 18 with the deferred dispatch vectors charged (2026-12-03)

`Sched/Defer.lean` proves the bound of `stage4L` over the run in which a
deferred dispatch vector takes time, for a fixed point with `g` more for
each Job of the level and `Dl` dispatches more of blocking. This file
shows that the fixed point `analyse_all` reports is such a one, and so:

- `property18D`: **the response time `analyse_all` reports bounds every
  Job of the run that charges the deferred entries.**

The Analyzer's terms (2026-12-02): a Task's own `O_i` holds Δ_dispatch for
each Task of a lower Priority (`specOd`), and the `O` inside `E_j` holds
one Δ_dispatch when a lower Task exists (`specOe`). Until this file the
Lean run charged a deferred entry nothing and both were room to spare
(`cost_le_Ee`). Here both are used: `gTask` is the one Δ_dispatch of
`specOe` (`cost_le_Eg`), and the Task's own Δ_dispatch × L_i covers its
own deferred entry and one for each other Task below it (`gTask_low`,
`lower_card`: the Tasks below Task `i` in the configuration number what
the Analyzer counts).

`coreD` and `property18D` are `coreL` and `property18L`
(`Sched/LateLink.lean`) with those changes; the induction over the
Priorities is the same. Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv interf stepF specTerms specAll pushLower termJobs termIntake
  termEvents hkTerm specO specOd specOe specE siteCount longestCs maxCandidate candidateOf lowerEvents
  timedEvents bFloor lowerTasks)
open rsk_analyzer.terms (TaskIn Site Window Interferer Verdict)

variable {NT NR NL NP : Usize}

/-- What the analysis holds in a Job's term for its own deferred entry:
one Δ_dispatch when a Task of a lower Priority exists (`specOe`). -/
def gTask (tasks : List TaskIn) (p : rsk_analyzer.terms.Params) (t : TaskIn) : Nat :=
  if lowerTasks tasks t = 0 then 0 else p.dispatch.val

/-- The same by Task index: the run's `g`. -/
def gOf (tasks : List TaskIn) (p : rsk_analyzer.terms.Params) (k : Nat) : Nat :=
  match tasks[k]? with
  | some t => gTask tasks p t
  | none => 0

/-- The event source whose account a deferred entry's time runs on: the
housekeeping event's. -/
def hkSrc (n : Nat) : Nat := n + (n + (n + n))

theorem gOf_eq {tasks : List TaskIn} {p : rsk_analyzer.terms.Params} {k : Nat} {t : TaskIn}
    (h : tasks[k]? = some t) : gOf tasks p k = gTask tasks p t := by
  unfold gOf; rw [h]

/-- The Task's own term holds its own deferred entry and one for each
other Task below it. -/
theorem gTask_low (tasks : List TaskIn) (p : rsk_analyzer.terms.Params) (t : TaskIn) :
    (lowerTasks tasks t - 1) * p.dispatch.val + gTask tasks p t
      ≤ p.dispatch.val * lowerTasks tasks t := by
  unfold gTask
  split
  · rename_i h0; rw [h0]; simp
  · rename_i h0
    have e : lowerTasks tasks t = (lowerTasks tasks t - 1) + 1 := by omega
    have : p.dispatch.val * lowerTasks tasks t
        = (lowerTasks tasks t - 1) * p.dispatch.val + p.dispatch.val := by
      conv_lhs => rw [e]
      rw [Nat.mul_add, Nat.mul_one, Nat.mul_comm]
    omega

/-- `cost_le_Ee` with the deferred entry charged: what the run charges one
Job of a Task, its deferred entry and its timed events is within the `E_j`
the Analyzer computes. -/
theorem cost_le_Eg (tasks : List TaskIn) (t : TaskIn) (p : rsk_analyzer.terms.Params)
    (S longest : Nat) (any_fpu : Bool) :
    t.budget.val + gTask tasks p t + (p.dispatch.val + S * p.lock_in.val + S * p.lock_out.val
        + t.endpoint_cost.val + p.timer.val + p.complete.val + ovxOf t p)
      + evCost t p 0 + evCost t p 1 + evCost t p 2 + evCost t p 3
    ≤ specE t p longest (specOe tasks t p S any_fpu) := by
  have h := cost_le_E t p S longest any_fpu
  unfold specE at h ⊢
  unfold specOe gTask
  split at h <;> split <;> omega

/-- The Tasks of the first `m` indices with a Priority below `ti`'s. -/
theorem lower_card_take {cfg : logic.Config NT NR NP} {tasks : List TaskIn} {i : Nat}
    {ti : TaskIn} (hprio : ∀ k t, tasks[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    (hpi : prio cfg i = ti.priority.val) :
    ∀ m, m ≤ tasks.length →
      ((Finset.range m).filter (fun k => prio cfg k < prio cfg i)).card
        = lowerTasks (tasks.take m) ti := by
  intro m
  induction m with
  | zero => intro _; simp [lowerTasks]
  | succ m ih =>
    intro hm
    have hlt : m < tasks.length := by omega
    have hpm := (hprio m _ (List.getElem?_eq_getElem hlt)).2
    rw [Finset.range_add_one, Finset.filter_insert]
    have key : lowerTasks (tasks.take (m + 1)) ti
        = lowerTasks (tasks.take m) ti
          + (if tasks[m].priority.val < ti.priority.val then 1 else 0) := by
      unfold lowerTasks
      rw [List.take_succ_eq_append_getElem hlt, List.filter_append, List.length_append]
      by_cases hp : tasks[m].priority.val < ti.priority.val <;> simp [hp]
    rw [key, ← ih (by omega), hpm, hpi]
    split
    · rw [Finset.card_insert_of_notMem (fun h => by
        have := Finset.mem_range.mp (Finset.mem_filter.mp h).1
        omega)]
    · rfl

/-- The Tasks below Task `i` number what the Analyzer counts. -/
theorem lower_card {cfg : logic.Config NT NR NP} {tasks : List TaskIn} {i : Nat} {ti : TaskIn}
    (hlen : tasks.length = NT.val)
    (hprio : ∀ k t, tasks[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    (hti : tasks[i]? = some ti) :
    ((Finset.range NT.val).filter (fun k => prio cfg k < prio cfg i)).card
      ≤ lowerTasks tasks ti - 1 + 1 := by
  have h := lower_card_take hprio (hprio i ti hti).2 tasks.length (Nat.le_refl _)
  rw [List.take_length, hlen] at h
  omega

/-- A Task above another has one Δ_dispatch in its term. -/
theorem gOf_ge {cfg : logic.Config NT NR NP} {tasks : List TaskIn}
    {p : rsk_analyzer.terms.Params} (hlen : tasks.length = NT.val)
    (hprio : ∀ k t, tasks[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    {t u : Nat} (ht : t < NT.val) (hu : u < NT.val) (hpr : prio cfg t < prio cfg u) :
    p.dispatch.val ≤ gOf tasks p u := by
  have hgu : tasks[u]? = some tasks[u] := List.getElem?_eq_getElem (by omega)
  have hgt : tasks[t]? = some tasks[t] := List.getElem?_eq_getElem (by omega)
  rw [gOf_eq hgu]
  unfold gTask
  have hpos : 0 < lowerTasks tasks tasks[u] := by
    unfold lowerTasks
    apply List.length_pos_of_mem (a := tasks[t])
    refine List.mem_filter.mpr ⟨List.getElem_mem _, ?_⟩
    have h1 := (hprio t _ hgt).2
    have h2 := (hprio u _ hgu).2
    simp only [decide_eq_true_eq]
    omega
  rw [if_neg (by omega)]

/-- `coreL` over the run that charges a deferred dispatch vector: the
fixed point `analyse_all` reports, with `specOd` in the Task's own term and
`specOe` in the others', gives `stage4D` its fixed point. -/
theorem coreD {cfg : logic.Config NT NR NP}
    (tasks : List TaskIn) (sites : List Site) (p : rsk_analyzer.terms.Params) (any_fpu : Bool)
    (windows : List Window) (quiet : List Bool) (its : List Interferer) (L : Nat → Nat → Nat)
    (hlen : tasks.length = NT.val) (hNT : NT.val ≤ 256)
    (hwl : windows.length = tasks.length) (hql : quiet.length = tasks.length)
    (hil : its.length = tasks.length)
    (hits : rsk_analyzer.allInterferers tasks sites p any_fpu windows quiet its)
    (hprio : ∀ k t, tasks[k]? = some t → 0 < t.priority.val ∧ prio cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows, w.deadline.val ≤ w.period.val)
    (i : Nat) (ti : TaskIn) (wi : Window) (iti : Interferer) (v : Verdict)
    (hti : tasks[i]? = some ti) (hwi : windows[i]? = some wi) (hiti : its[i]? = some iti)
    (hv : rsk_analyzer.verdictOk
      (ti.budget.val + maxCandidate tasks sites ti p sites.length
        + specOd tasks ti p (siteCount sites i sites.length) any_fpu)
      (specAll its iti i (hkTerm p)) p.j_rel.val wi.deadline.val v)
    (hsched : v.schedulable = true)
    (hKd : p.dispatch.val ≤ maxCandidate tasks sites ti p sites.length)
    (hL : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites[j]? = some s ∧ tasks[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (hquiet : ∀ k, quiet[k]? = some true → prio cfg k < prio cfg i →
      ∀ x : DSt NT NR NL, DReach cfg (runParams NT.val tasks sites p windows L) (gOf tasks p)
          (hkSrc NT.val) x →
        ∀ a, x.st.jl k = some a → (0 < x.st.pend k + x.st.run k ∨ x.st.jwait k = true) →
          x.st.now < a + (runParams NT.val tasks sites p windows L).D k)
    {x : DSt NT NR NL}
    (hreach : DReach cfg (runParams NT.val tasks sites p windows L) (gOf tasks p) (hkSrc NT.val) x)
    (hpos : 0 < x.st.pend i + x.st.run i) :
    ∃ a, x.st.jl i = some a ∧ x.st.now < a + v.r.val := by
  obtain ⟨hfix, _, hr, hrd⟩ := hv.2.1 hsched
  have hi : i < NT.val := by
    have := (List.getElem?_eq_some_iff.mp hti).1
    omega
  have hbi := hbud ti (List.mem_of_getElem? hti)
  have hRpos : 0 < v.w.val := by
    unfold stepF at hfix; omega
  have hpi := (hprio i ti hti).2
  obtain ⟨ti', wi', qi, hti', hwi', hqi, i1, i2, i3, i4, i5, i6⟩ := hits i iti hiti
  rw [hti] at hti'; cases hti'
  rw [hwi] at hwi'; cases hwi'
  have hDi := hDT wi (List.mem_of_getElem? hwi)
  have hmain := stage4D (P := runParams NT.val tasks sites p windows L) (g := gOf tasks p)
    (q0 := hkSrc NT.val) (R := v.w.val)
    (B := maxCandidate tasks sites ti p sites.length) (Dl := lowerTasks tasks ti - 1)
    (dead := deadOf cfg quiet i) hNT
    ?_ hi hRpos ?_ ?_ ?_ hKd ?_ ?_ ?_ ?_ ?_ hreach hpos
  · obtain ⟨a, ha, hlt⟩ := hmain
    refine ⟨a, ha, ?_⟩
    have hJ : (runParams NT.val tasks sites p windows L).J i = p.j_rel.val := rfl
    omega
  · intro k hk
    have hlt : k < tasks.length := by omega
    have := hprio k _ (List.getElem?_eq_getElem hlt)
    omega
  · intro x _
    unfold perOf
    split
    · exact perAt_pos _ _
    · show 0 < (if srcKind NT.val (x - NT.val) = 4
          then (if p.hk_period.val = 0 then 1 else p.hk_period.val)
          else perAt windows (srcTask NT.val (x - NT.val)))
      split
      · split <;> omega
      · exact perAt_pos _ _
  · intro k r hk hlo hce
    rcases hL k r hk hlo hce with h0 | ⟨j, s, l, hs, hl, h1, h2, h3⟩
    · show L k r ≤ _
      rw [h0]; exact Nat.zero_le _
    · exact Nat.le_trans h3
        (maxCandidate_ge tasks sites ti p hs hl h1 h2 sites.length
          (List.getElem?_eq_some_iff.mp hs).1)
  · have hsum := interf_spec its iti i v.w.val its.length (Nat.le_refl _)
    unfold stepF specAll at hfix
    rw [interf_append, hsum, hil, hlen] at hfix
    have hhkj : (hkTerm p).jitter.val = p.j_rel.val := rfl
    have hhkb : (hkTerm p).bound.val = p.timer.val := rfl
    have hhkp : (hkTerm p).period.val = (if p.hk_period.val = 0 then 1 else p.hk_period.val) := by
      unfold hkTerm
      by_cases h0 : p.hk_period = 0#u64
      · simp [h0]
      · have : p.hk_period.val ≠ 0 := by
          intro h; apply h0; scalar_tac
        simp [h0, this]
    have hJ : ∀ k, (runParams NT.val tasks sites p windows L).J k = p.j_rel.val := fun _ => rfl
    have hEJ : ∀ q, (runParams NT.val tasks sites p windows L).EJ q = p.j_rel.val := fun _ => rfl
    have hTk : ∀ k, (runParams NT.val tasks sites p windows L).T k = perAt windows k := fun _ => rfl
    show maxCandidate tasks sites ti p sites.length + (lowerTasks tasks ti - 1) * p.dispatch.val
        + p.timer.val
      + ∑ x ∈ Finset.range (NT.val + (NT.val + (NT.val + (NT.val + (NT.val + 1))))),
          Fterm cfg (addG (runParams NT.val tasks sites p windows L) (gOf tasks p)) i
            (deadOf cfg quiet i) v.w.val x
      ≤ v.w.val
    rw [sum_split]
    have hsrcF : ∀ q, Fterm cfg (addG (runParams NT.val tasks sites p windows L) (gOf tasks p)) i
          (deadOf cfg quiet i) v.w.val (NT.val + q)
        = Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
          (NT.val + q) := by
      intro q
      unfold Fterm costOf jitOf perOf
      simp only [show ¬ (NT.val + q < NT.val) by omega, ite_false]
      rfl
    simp only [hsrcF]
    have hhk : Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
        (NT.val + (NT.val + (NT.val + (NT.val + NT.val))))
        = ceilDiv (v.w.val + (hkTerm p).jitter.val) (hkTerm p).period.val * (hkTerm p).bound.val := by
      rw [Fterm_src, rp_EC_hk, rp_ET_hk, hEJ, hhkj, hhkb, hhkp,
        dead_kind (by rw [kind4]; omega)]
      simp only [Bool.false_eq_true, ite_false]
      exact Nat.mul_comm _ _
    have hterm : ∀ k ∈ Finset.range NT.val,
        Fterm cfg (addG (runParams NT.val tasks sites p windows L) (gOf tasks p)) i
          (deadOf cfg quiet i) v.w.val k
        + Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + k)
        + Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + k))
        + Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + (NT.val + k)))
        + Fterm cfg (runParams NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + (NT.val + (NT.val + k))))
        ≤ (if k = i then ti.budget.val + gTask tasks p ti
              + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val) else 0)
          + tfun its iti i v.w.val k := by
      intro k hk
      have hkn := Finset.mem_range.mp hk
      obtain ⟨itk, hgi⟩ : ∃ itk, its[k]? = some itk :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨tk, wk, qk, htk, hwk, hqk, k1, k2, k3, k4, k5, k6⟩ := hits k itk hgi
      have hpk := (hprio k tk htk).2
      have hper : perAt windows k = itk.period.val := by
        unfold perAt; rw [hwk]; exact k3.symm
      obtain ⟨c0, c1, c2, c3⟩ := rp_EC NT.val tasks sites p windows L hkn htk
      obtain ⟨e0, e1, e2, e3⟩ := rp_ET NT.val tasks sites p windows L hkn
      have hjobF : Fterm cfg (addG (runParams NT.val tasks sites p windows L) (gOf tasks p)) i
            (deadOf cfg quiet i) v.w.val k
          = (if prio cfg i ≤ prio cfg k
              then (runParams NT.val tasks sites p windows L).C k + gTask tasks p tk
                + Ojob (runParams NT.val tasks sites p windows L) k else 0)
            * ceilDiv (v.w.val + (runParams NT.val tasks sites p windows L).J k)
                ((runParams NT.val tasks sites p windows L).T k) := by
        rw [Fterm_job hkn, ← gOf_eq htk]
        rfl
      rw [hjobF, Fterm_src k, Fterm_src (NT.val + k), Fterm_src (NT.val + (NT.val + k)),
        Fterm_src (NT.val + (NT.val + (NT.val + k)))]
      rw [rp_C NT.val tasks sites p windows L htk, rp_Ojob NT.val tasks sites p windows L htk,
        c0, c1, c2, c3, e0, e1, e2, e3, hTk, hper]
      simp only [hJ, hEJ]
      rw [dead_kind (q := k) (by rw [(kind0 hkn).1]; omega), dead_one hkn,
        dead_kind (q := NT.val + (NT.val + k)) (by rw [(kind2 hkn).1]; omega),
        dead_kind (q := NT.val + (NT.val + (NT.val + k))) (by rw [(kind3 hkn).1]; omega)]
      simp only [Bool.false_eq_true, ite_false]
      unfold tfun
      rw [hgi]
      simp only []
      rw [hpi, hpk, i1, k1, k2]
      by_cases hki : k = i
      · have htk' : tk = ti := by
          rw [hki, hti] at htk; exact (Option.some.inj htk).symm
        have hwk' : wk = wi := by
          rw [hki, hwi] at hwk; exact (Option.some.inj hwk).symm
        rw [hwk'] at k3
        rw [htk']
        have hN : ceilDiv (v.w.val + p.j_rel.val) itk.period.val = 1 := by
          apply ceilDiv_one _ _ (by omega)
          rw [k3]; split <;> omega
        have hd : decide (quiet[k]? = some true ∧ ti.priority.val < ti.priority.val) = false := by
          simp
        rw [hN, hd, hki]
        simp only [Nat.le_refl, ite_true, Nat.mul_one, Bool.false_eq_true, ite_false, Nat.add_zero]
        have := cost_le_own ti p (siteCount sites i sites.length) any_fpu
        omega
      · simp only [hki, ite_false, Nat.zero_add]
        by_cases hhe : ti.priority.val ≤ tk.priority.val
        · have hd : decide (quiet[k]? = some true ∧ tk.priority.val < ti.priority.val) = false := by
            simp; intro _; omega
          rw [hd]
          simp only [hhe, ite_true, Bool.false_eq_true, ite_false]
          apply five_mul
          rw [k4]
          exact cost_le_Eg tasks tk p _ _ any_fpu
        · have hd : decide (quiet[k]? = some true ∧ tk.priority.val < ti.priority.val) = qk := by
            rw [hqk]
            cases qk <;> simp; omega
          rw [hd]
          simp only [hhe, ite_false, Nat.zero_mul, Nat.zero_add]
          have hlc := lower_cost tk p qk
          have e : evCost tk p 0 * ceilDiv (v.w.val + p.j_rel.val) itk.period.val
              + (if qk = true then 0 else evCost tk p 1)
                * ceilDiv (v.w.val + p.j_rel.val) itk.period.val
              + evCost tk p 2 * ceilDiv (v.w.val + p.j_rel.val) itk.period.val
              + evCost tk p 3 * ceilDiv (v.w.val + p.j_rel.val) itk.period.val
              = (evCost tk p 0 + (if qk = true then 0 else evCost tk p 1) + evCost tk p 2
                  + evCost tk p 3) * ceilDiv (v.w.val + p.j_rel.val) itk.period.val := by ring
          rw [e, hlc, k5, k6, Nat.mul_comm]
    have hs2 := Finset.sum_le_sum hterm
    have hs3 : ∑ k ∈ Finset.range NT.val,
        ((if k = i then ti.budget.val + gTask tasks p ti
            + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val) else 0)
          + tfun its iti i v.w.val k)
        = ti.budget.val + gTask tasks p ti
          + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val)
          + ∑ k ∈ Finset.range NT.val, tfun its iti i v.w.val k := by
      rw [Finset.sum_add_distrib, Finset.sum_ite_eq' (Finset.range NT.val) i]
      simp only [Finset.mem_range, hi, ite_true]
    rw [hs3] at hs2
    have hOd : specOd tasks ti p (siteCount sites i sites.length) any_fpu
        = specO ti p (siteCount sites i sites.length) any_fpu
          + (p.dispatch.val * lowerTasks tasks ti + p.dispatch.val) + p.dispatch.val := by
      unfold specOd; rw [Nat.mul_succ]
    have hgl := gTask_low tasks p ti
    have hOge : p.timer.val ≤ specO ti p (siteCount sites i sites.length) any_fpu := by
      unfold specO timedEvents
      split <;> (try split) <;> omega
    rw [hhk]
    omega
  · exact lower_card hlen hprio hti
  · intro t u ht hu hpr
    exact gOf_ge hlen hprio ht hu hpr
  · show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega
  · exact dead_kind (by unfold hkSrc; rw [kind4]; omega)
  · intro q hq
    unfold deadOf at hq
    obtain ⟨h1, h2, h3⟩ := of_decide_eq_true hq
    refine ⟨?_, srcTask NT.val q, ?_, ?_⟩
    · show (if srcKind NT.val q = 0 ∨ srcKind NT.val q = 3 then some (srcTask NT.val q) else none)
        = none
      rw [h1]; simp
    · show (if srcKind NT.val q = 1 then some (srcTask NT.val q) else none) = some _
      rw [h1]; simp
    · exact hquiet _ h2 h3

/-- **Property 18 over the run that charges a deferred dispatch vector,
against the Analyzer's own output.** The statement of `property18L` for the run of
`Sched/Defer.lean`: while a dispatch stub waits for its core, the dispatch
vector of a Task of a higher Priority with a pending Release may be taken
and deferred, once for each such Task, and each such entry takes up to
Δ_dispatch of Kernel time. The bound is the response time `analyse_all`
reports; its fixed point holds Δ_dispatch for each Task of a lower
Priority in the Task's own term (`specOd`) and one Δ_dispatch in each
interfering Job's term (`specOe`), and the proof uses both.

The deferred entry's time runs on the account of the housekeeping event
source (`hkSrc`), which the analysis counts for every Task; nothing is
added to that source's term. -/
theorem property18D {cfg : logic.Config NT NR NP}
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
    {x : DSt NT NR NL}
    (hreach : DReach cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (gOf tasks.val p) (hkSrc NT.val) x)
    (hpos : 0 < x.st.pend i + x.st.run i) :
    ∃ a, x.st.jl i = some a ∧ x.st.now < a + v.r.val := by
  have hsz : 2 * tasks.val.length + 1 ≤ Usize.max := by
    rw [hlen]; scalar_tac
  have hspec := rsk_analyzer.analyse_all_spec tasks sites p any_fpu windows hsz hsok hwl
  rw [hall] at hspec
  simp only [WP.spec_ok] at hspec
  obtain ⟨hdl, hder, hql, ⟨hvl, htl, its, hil, hits, hverd⟩, hqok⟩ := hspec ds vs tss quiet rfl
  -- By induction on the Priority, lowest first: a Task's bound uses that
  -- of the Tasks below it that the analysis marks quiet.
  have key : ∀ n i v, prio cfg i ≤ n → vs.val[i]? = some v → v.schedulable = true →
      ∀ x : DSt NT NR NL, DReach cfg (runParams NT.val tasks.val sites.val p windows.val L)
          (gOf tasks.val p) (hkSrc NT.val) x →
        0 < x.st.pend i + x.st.run i → ∃ a, x.st.jl i = some a ∧ x.st.now < a + v.r.val := by
    intro n
    induction n with
    | zero =>
      intro i v hp hv _ x _ _
      exfalso
      have hi : i < tasks.val.length := by
        have := (List.getElem?_eq_some_iff.mp hv).1; omega
      have := hprio i _ (List.getElem?_eq_getElem hi)
      omega
    | succ n ih =>
      intro i v hp hv hsched x hreach hpos
      have hi : i < tasks.val.length := by
        have := (List.getElem?_eq_some_iff.mp hv).1; omega
      obtain ⟨ti, hti⟩ : ∃ ti, tasks.val[i]? = some ti := ⟨_, List.getElem?_eq_getElem hi⟩
      obtain ⟨wi, hwi⟩ : ∃ wi, windows.val[i]? = some wi :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨iti, hiti⟩ : ∃ iti, its[i]? = some iti := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨ts, hts⟩ : ∃ ts, tss.val[i]? = some ts := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨_, hvo⟩ := hverd i v ti wi iti ts hv hts hti hwi hiti
      refine coreD tasks.val sites.val p any_fpu windows.val quiet.val its L hlen hNT hwl hql hil
        hits hprio hbud hDT i ti wi iti v hti hwi hiti hvo hsched
        (Nat.le_trans hKd (l_kernel_le_maxCandidate tasks.val sites.val ti p sites.val.length))
        (fun k r => hL i ti k r hti) ?_ hreach hpos
      intro k hqk hlo x' hr' a ha hun
      have hk : k < tasks.val.length := by
        have := (List.getElem?_eq_some_iff.mp hqk).1; omega
      obtain ⟨vk, hvk⟩ : ∃ vk, vs.val[k]? = some vk := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      have hsk := hqok k vk hqk hvk
      obtain ⟨tk, htk⟩ : ∃ tk, tasks.val[k]? = some tk := ⟨_, List.getElem?_eq_getElem hk⟩
      obtain ⟨wk, hwk⟩ : ∃ wk, windows.val[k]? = some wk :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨itk, hitk⟩ : ∃ itk, its[k]? = some itk := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨tsk, htsk⟩ : ∃ tsk, tss.val[k]? = some tsk :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨_, hvok⟩ := hverd k vk tk wk itk tsk hvk htsk htk hwk hitk
      obtain ⟨hfixk, _, hrk, hrdk⟩ := hvok.2.1 hsk
      have hD : (runParams NT.val tasks.val sites.val p windows.val L).D k = wk.deadline.val := by
        show (match windows.val[k]? with
          | some w => w.deadline.val
          | none => 0) = _
        rw [hwk]
      rw [hD]
      rcases hun with hrem | hjw
      · obtain ⟨a', ha', hlt⟩ := ih k vk (by omega) hvk hsk x' hr' hrem
        rw [ha] at ha'; cases ha'
        omega
      · obtain ⟨a', ha', hle⟩ := (dreach_basic (by
          show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
          omega) hr').wf.jwait_inv k hjw
        rw [ha] at ha'; cases ha'
        have hJ : (runParams NT.val tasks.val sites.val p windows.val L).J k = p.j_rel.val := rfl
        have hwpos : 0 < vk.w.val := by
          have := hbud tk (List.mem_of_getElem? htk)
          unfold stepF at hfixk; omega
        omega
  exact key (prio cfg i) i v (Nat.le_refl _) hv hsched x hreach hpos

end P18
