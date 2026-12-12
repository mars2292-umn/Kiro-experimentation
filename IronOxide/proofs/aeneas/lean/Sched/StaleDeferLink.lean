import Sched.StaleDefer
import Sched.StaleLink2
import Sched.DeferLink
open Aeneas Aeneas.Std Result

/-!
# Property 18 over the joined run, against the Analyzer's output (2026-12-11)

`Sched/StaleDefer.lean` proves the bound of `stage4N` over the stale
stub's run with the deferred dispatch vectors charged, for a fixed point
with `Dl` dispatches more of blocking. This file shows that the fixed
point `analyse_all` reports is such a one, with the parameters
`runParams3`: those of `runParams2` (`Sched/StaleLink2.lean`) with, in the
execution allowance of every Job of a Task above another, one Δ_dispatch
more for its own deferred entry (`gOf` of `Sched/DeferLink.lean`).

So one Lean run now takes every Δ_dispatch the Analyzer's terms hold since
2026-12-02 (R29.3, R29.4): in `O_i`, Δ_dispatch × L_i (the Task's own
deferred entry and one for each other Task below it), one for the second
entry of the Job's own vector and one with Δ_hm; in the `O` of `E_j`, one
for the Job's own deferral where a lower Task exists, and the same two.

`coreX`, `property18X`, `property18X_checked` are `coreN2`, `property18N2`,
`property18N2_checked` with `stage4X`; their text is generated from
`Sched/StaleLink2.lean` by substitution, with the changes `coreD` makes to
`coreL`. The deferred entry's time runs on the account of the housekeeping
event source (`hkSrc`), as in `Sched/DeferLink.lean`. No `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv interf stepF specTerms specAll pushLower termJobs termIntake
  termEvents hkTerm specO specOd specOe specE siteCount longestCs maxCandidate candidateOf lowerEvents
  timedEvents bFloor lowerTasks)
open rsk_analyzer.terms (TaskIn Site Window Interferer Verdict)

variable {NT NR NL NP : Usize}

/-- The parameters of `runParams2` with one Δ_dispatch more in the
execution allowance of every Job of a Task above another (its own
deferred entry). -/
def runParams3 (n : Nat) (tasks : List TaskIn) (sites : List Site)
    (p : rsk_analyzer.terms.Params) (windows : List Window) (L : Nat → Nat → Nat) : Params :=
  { runParams2 n tasks sites p windows L with
    C := fun k => (runParams2 n tasks sites p windows L).C k + gOf tasks p k }

section
variable (n : Nat) (tasks : List TaskIn) (sites : List Site) (p : rsk_analyzer.terms.Params)
  (windows : List Window) (L : Nat → Nat → Nat)

theorem rp3_EC_hk : (runParams3 n tasks sites p windows L).EC (n + (n + (n + n))) = p.timer.val :=
  rp2_EC_hk n tasks sites p windows L

theorem rp3_ET_hk : (runParams3 n tasks sites p windows L).ET (n + (n + (n + n)))
    = (if p.hk_period.val = 0 then 1 else p.hk_period.val) :=
  rp2_ET_hk n tasks sites p windows L

theorem rp3_EC {k : Nat} {t : TaskIn} (hk : k < n) (ht : tasks[k]? = some t) :
    (runParams3 n tasks sites p windows L).EC k = evCost t p 0
    ∧ (runParams3 n tasks sites p windows L).EC (n + k) = evCost t p 1
    ∧ (runParams3 n tasks sites p windows L).EC (n + (n + k)) = evCost t p 2
    ∧ (runParams3 n tasks sites p windows L).EC (n + (n + (n + k))) = evCost t p 3 :=
  rp2_EC n tasks sites p windows L hk ht

theorem rp3_ET {k : Nat} (hk : k < n) :
    (runParams3 n tasks sites p windows L).ET k = perAt windows k
    ∧ (runParams3 n tasks sites p windows L).ET (n + k) = perAt windows k
    ∧ (runParams3 n tasks sites p windows L).ET (n + (n + k)) = perAt windows k
    ∧ (runParams3 n tasks sites p windows L).ET (n + (n + (n + k))) = perAt windows k :=
  rp2_ET n tasks sites p windows L hk

theorem rp3_C {k : Nat} {t : TaskIn} (ht : tasks[k]? = some t) :
    (runParams3 n tasks sites p windows L).C k
      = t.budget.val + p.dispatch.val + gTask tasks p t := by
  show (runParams2 n tasks sites p windows L).C k + gOf tasks p k = _
  rw [rp2_C n tasks sites p windows L ht, gOf_eq ht]

theorem rp3_Ojob {k : Nat} {t : TaskIn} (ht : tasks[k]? = some t) :
    Ojob (runParams3 n tasks sites p windows L) k
      = p.dispatch.val + siteCount sites k sites.length * p.lock_in.val
        + siteCount sites k sites.length * p.lock_out.val
        + t.endpoint_cost.val + p.timer.val + p.complete.val + ovxOf t p + p.dispatch.val :=
  rp2_Ojob n tasks sites p windows L ht

/-- Every Job's allowance for Endpoint operations holds a dispatch: the
condition of the third allowance of a dropped Release (`NStep.rept2`)
holds of every Task under these parameters. -/
theorem rp3_EP_ge (k : Nat) :
    (runParams3 n tasks sites p windows L).Kd ≤ (runParams3 n tasks sites p windows L).EP k :=
  rp2_EP_ge n tasks sites p windows L k

end

/-- `O_i` holds, beside `specO`: the second entry, the entry with Δ_hm,
the Task's own deferred entry and one for each other Task below it. -/
theorem specO_all_le_specOd (tasks : List TaskIn) (ti : TaskIn) (p : rsk_analyzer.terms.Params)
    (S : Nat) (any_fpu : Bool) :
    specO ti p S any_fpu + p.dispatch.val + p.dispatch.val
      + (lowerTasks tasks ti - 1) * p.dispatch.val + gTask tasks p ti
    ≤ specOd tasks ti p S any_fpu := by
  have hgl := gTask_low tasks p ti
  unfold specOd
  rw [Nat.mul_succ]
  omega

/-- `cost_le_own2` with the Job's own deferred entry. -/
theorem cost_le_own3 (tasks : List TaskIn) (t : TaskIn) (p : rsk_analyzer.terms.Params)
    (S : Nat) (any_fpu : Bool) :
    p.dispatch.val + gTask tasks p t
      + (p.dispatch.val + S * p.lock_in.val + S * p.lock_out.val
        + t.endpoint_cost.val + p.timer.val + p.complete.val + ovxOf t p + p.dispatch.val)
      + evCost t p 0 + evCost t p 1 + evCost t p 2 + evCost t p 3 + p.timer.val
    ≤ specO t p S any_fpu + p.dispatch.val + p.dispatch.val + gTask tasks p t := by
  have := cost_le_own2 t p S any_fpu
  omega

/-- `cost_le_Ee2` with the Job's own deferred entry: `specOe` holds it. -/
theorem cost_le_Eg2 (tasks : List TaskIn) (t : TaskIn) (p : rsk_analyzer.terms.Params)
    (S longest : Nat) (any_fpu : Bool) :
    t.budget.val + p.dispatch.val + gTask tasks p t
      + (p.dispatch.val + S * p.lock_in.val + S * p.lock_out.val
        + t.endpoint_cost.val + p.timer.val + p.complete.val + ovxOf t p + p.dispatch.val)
      + evCost t p 0 + evCost t p 1 + evCost t p 2 + evCost t p 3
    ≤ specE t p longest (specOe tasks t p S any_fpu) := by
  have h := cost_le_E t p S longest any_fpu
  have hm : specE t p longest (specO t p S any_fpu) + p.dispatch.val + p.dispatch.val
      + gTask tasks p t ≤ specE t p longest (specOe tasks t p S any_fpu) := by
    unfold specE specOe gTask
    split <;> split <;> omega
  omega

/-- `coreL` over the run in which a stale stub takes time: the same
hypotheses. -/
theorem coreX {cfg : logic.Config NT NR NP}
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
      ∀ st : St NT NR NL, XRch cfg (runParams3 NT.val tasks sites p windows L) (hkSrc NT.val) st →
        ∀ a, st.jl k = some a → (0 < st.pend k + st.run k ∨ st.jwait k = true) →
          st.now < a + (runParams3 NT.val tasks sites p windows L).D k)
    {st : St NT NR NL} (hreach : XRch cfg (runParams3 NT.val tasks sites p windows L) (hkSrc NT.val) st)
    (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + v.r.val := by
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
  have hmain := stage4X (P := runParams3 NT.val tasks sites p windows L)
    (q0 := hkSrc NT.val) (R := v.w.val)
    (B := maxCandidate tasks sites ti p sites.length) (Dl := lowerTasks tasks ti - 1)
    (dead := deadOf cfg quiet i) hNT
    ?_ hi hRpos ?_ ?_ ?_ hKd ?_ ?_ ?_ ?_ hreach hpos
  · obtain ⟨a, ha, hlt⟩ := hmain
    refine ⟨a, ha, ?_⟩
    have hJ : (runParams3 NT.val tasks sites p windows L).J i = p.j_rel.val := rfl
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
    have hJ : ∀ k, (runParams3 NT.val tasks sites p windows L).J k = p.j_rel.val := fun _ => rfl
    have hEJ : ∀ q, (runParams3 NT.val tasks sites p windows L).EJ q = p.j_rel.val := fun _ => rfl
    have hTk : ∀ k, (runParams3 NT.val tasks sites p windows L).T k = perAt windows k := fun _ => rfl
    show maxCandidate tasks sites ti p sites.length + (lowerTasks tasks ti - 1) * p.dispatch.val
        + p.timer.val
      + ∑ x ∈ Finset.range (NT.val + (NT.val + (NT.val + (NT.val + (NT.val + 1))))),
          Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val x
      ≤ v.w.val
    rw [sum_split]
    have hhk : Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
        (NT.val + (NT.val + (NT.val + (NT.val + NT.val))))
        = ceilDiv (v.w.val + (hkTerm p).jitter.val) (hkTerm p).period.val * (hkTerm p).bound.val := by
      rw [Fterm_src, rp3_EC_hk, rp3_ET_hk, hEJ, hhkj, hhkb, hhkp,
        dead_kind (by rw [kind4]; omega)]
      simp only [Bool.false_eq_true, ite_false]
      exact Nat.mul_comm _ _
    have hterm : ∀ k ∈ Finset.range NT.val,
        Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val k
        + Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + k)
        + Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + k))
        + Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + (NT.val + k)))
        + Fterm cfg (runParams3 NT.val tasks sites p windows L) i (deadOf cfg quiet i) v.w.val
            (NT.val + (NT.val + (NT.val + (NT.val + k))))
        ≤ (if k = i then ti.budget.val
              + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val + p.dispatch.val
              + p.dispatch.val + gTask tasks p ti) else 0)
          + tfun its iti i v.w.val k := by
      intro k hk
      have hkn := Finset.mem_range.mp hk
      obtain ⟨itk, hgi⟩ : ∃ itk, its[k]? = some itk :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨tk, wk, qk, htk, hwk, hqk, k1, k2, k3, k4, k5, k6⟩ := hits k itk hgi
      have hpk := (hprio k tk htk).2
      have hper : perAt windows k = itk.period.val := by
        unfold perAt; rw [hwk]; exact k3.symm
      obtain ⟨c0, c1, c2, c3⟩ := rp3_EC NT.val tasks sites p windows L hkn htk
      obtain ⟨e0, e1, e2, e3⟩ := rp3_ET NT.val tasks sites p windows L hkn
      rw [Fterm_job hkn, Fterm_src k, Fterm_src (NT.val + k), Fterm_src (NT.val + (NT.val + k)),
        Fterm_src (NT.val + (NT.val + (NT.val + k)))]
      rw [rp3_C NT.val tasks sites p windows L htk, rp3_Ojob NT.val tasks sites p windows L htk,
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
        have := cost_le_own3 tasks ti p (siteCount sites i sites.length) any_fpu
        omega
      · simp only [hki, ite_false, Nat.zero_add]
        by_cases hhe : ti.priority.val ≤ tk.priority.val
        · have hd : decide (quiet[k]? = some true ∧ tk.priority.val < ti.priority.val) = false := by
            simp; intro _; omega
          rw [hd]
          simp only [hhe, ite_true, Bool.false_eq_true, ite_false]
          apply five_mul
          rw [k4]
          exact cost_le_Eg2 tasks tk p _ _ any_fpu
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
        ((if k = i then ti.budget.val
            + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val + p.dispatch.val
              + p.dispatch.val + gTask tasks p ti) else 0)
          + tfun its iti i v.w.val k)
        = ti.budget.val + (specO ti p (siteCount sites i sites.length) any_fpu - p.timer.val + p.dispatch.val
              + p.dispatch.val + gTask tasks p ti)
          + ∑ k ∈ Finset.range NT.val, tfun its iti i v.w.val k := by
      rw [Finset.sum_add_distrib, Finset.sum_ite_eq' (Finset.range NT.val) i]
      simp only [Finset.mem_range, hi, ite_true]
    rw [hs3] at hs2
    have hOd := specO_all_le_specOd tasks ti p (siteCount sites i sites.length) any_fpu
    have hOge : p.timer.val ≤ specO ti p (siteCount sites i sites.length) any_fpu := by
      unfold specO timedEvents
      split <;> (try split) <;> omega
    rw [hhk]
    omega
  · exact lower_card hlen hprio hti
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

/-- **Property 18 over the run in which a stale stub takes time, against
the Analyzer's own output.** The statement and the hypotheses of
`property18L`, for the run of `Sched/Stale.lean`: the core of a dispatch
stub taken for a vector whose Release a response dropped takes up to
Δ_dispatch, on the account of that Release. No term of the analysis
changes: `O_j` counts one dispatch for every Release, and a dropped
Release has none. -/
theorem property18X {cfg : logic.Config NT NR NP}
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
    {st : St NT NR NL}
    (hreach : XRch cfg (runParams3 NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) st)
    (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + v.r.val := by
  have hsz : 2 * tasks.val.length + 1 ≤ Usize.max := by
    rw [hlen]; scalar_tac
  have hspec := rsk_analyzer.analyse_all_spec tasks sites p any_fpu windows hsz hsok hwl
  rw [hall] at hspec
  simp only [WP.spec_ok] at hspec
  obtain ⟨hdl, hder, hql, ⟨hvl, htl, its, hil, hits, hverd⟩, hqok⟩ := hspec ds vs tss quiet rfl
  -- By induction on the Priority, lowest first: a Task's bound uses that
  -- of the Tasks below it that the analysis marks quiet.
  have key : ∀ n i v, prio cfg i ≤ n → vs.val[i]? = some v → v.schedulable = true →
      ∀ st : St NT NR NL, XRch cfg (runParams3 NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) st →
        0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ st.now < a + v.r.val := by
    intro n
    induction n with
    | zero =>
      intro i v hp hv _ st _ _
      exfalso
      have hi : i < tasks.val.length := by
        have := (List.getElem?_eq_some_iff.mp hv).1; omega
      have := hprio i _ (List.getElem?_eq_getElem hi)
      omega
    | succ n ih =>
      intro i v hp hv hsched st hreach hpos
      have hi : i < tasks.val.length := by
        have := (List.getElem?_eq_some_iff.mp hv).1; omega
      obtain ⟨ti, hti⟩ : ∃ ti, tasks.val[i]? = some ti := ⟨_, List.getElem?_eq_getElem hi⟩
      obtain ⟨wi, hwi⟩ : ∃ wi, windows.val[i]? = some wi :=
        ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨iti, hiti⟩ : ∃ iti, its[i]? = some iti := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨ts, hts⟩ : ∃ ts, tss.val[i]? = some ts := ⟨_, List.getElem?_eq_getElem (by omega)⟩
      obtain ⟨_, hvo⟩ := hverd i v ti wi iti ts hv hts hti hwi hiti
      refine coreX tasks.val sites.val p any_fpu windows.val quiet.val its L hlen hNT hwl hql hil
        hits hprio hbud hDT i ti wi iti v hti hwi hiti hvo hsched
        (Nat.le_trans hKd (l_kernel_le_maxCandidate tasks.val sites.val ti p sites.val.length))
        (fun k r => hL i ti k r hti) ?_ hreach hpos
      intro k hqk hlo st' hr' a ha hun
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
      have hD : (runParams3 NT.val tasks.val sites.val p windows.val L).D k = wk.deadline.val := by
        show (match windows.val[k]? with
          | some w => w.deadline.val
          | none => 0) = _
        rw [hwk]
      rw [hD]
      rcases hun with hrem | hjw
      · obtain ⟨a', ha', hlt⟩ := ih k vk (by omega) hvk hsk st' hr' hrem
        rw [ha] at ha'; cases ha'
        omega
      · obtain ⟨a', ha', hle⟩ := (xrch_wf (by show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1))); omega) hr').jwait_inv k hjw
        rw [ha] at ha'; cases ha'
        have hJ : (runParams3 NT.val tasks.val sites.val p windows.val L).J k = p.j_rel.val := rfl
        have hwpos : 0 < vk.w.val := by
          have := hbud tk (List.mem_of_getElem? htk)
          unfold stepF at hfixk; omega
        omega
  exact key (prio cfg i) i v (Nat.le_refl _) hv hsched st hreach hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the run in which a stale stub takes time, for the
inputs the Analyzer's checks accept.** `property18X` with `hKd` replaced
by the answer of the compiled `check_params` and the five hypotheses about
the inputs by the answer of the compiled `check_inputs`. -/
theorem property18X_checked {cfg : logic.Config NT NR NP}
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
    {st : St NT NR NL}
    (hreach : XRch cfg (runParams3 NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) st)
    (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18X tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
    (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL i v hv hsched
    hreach hpos

end P18
