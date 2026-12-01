import Sched.Checked
import Sched.LateK
open Aeneas Aeneas.Std Result

/-! # Property 18 with a late dispatch, for the inputs the Analyzer's checks accept (2026-11-30)

`property18L` and `property18L_kernel` (`Sched/LateLink.lean`,
`Sched/LateK.lean`) take one hypothesis more than `property18`: `hKd`,
Δ_dispatch is at most L_kernel. Since 2026-11-30 the Analyzer refuses
any other Kernel_Timing_Parameters before the analysis runs
(`terms::check_params`, called by `front_v::run` after `check_inputs`;
the refusal is `Outcome::DispatchOverHold`).

Here the compiled `check_params` (`Rta/Rta.lean`) is shown to answer
`true` exactly when the inequality holds, and the two statements are
restated with the answers of the two compiled checks in place of `hKd`
and of the five hypotheses `Sched/Checked.lean` replaces. That
`front_v::run` calls the checks on the inputs it hands to `analyse_all` is
its Verus contract (`analysed_ok`), matched to these hypotheses by
reading. Handwritten; no statement of another file is changed. -/

namespace rsk_analyzer

/-- **The compiled parameter check.** `check_params` returns for every
input, and answers `true` exactly when one dispatch is at most L_kernel. -/
theorem check_params_spec (p : terms.Params) :
    terms.check_params p = ok (decide (p.dispatch.val ≤ p.l_kernel.val)) := by
  unfold terms.check_params
  rfl

theorem checked_params {p : terms.Params} (h : terms.check_params p = ok true) :
    p.dispatch.val ≤ p.l_kernel.val := by
  rw [check_params_spec] at h
  simpa using h

end rsk_analyzer

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the run with a late dispatch, for the inputs the
Analyzer's checks accept.** `property18L` with `hKd` replaced by the
answer of the compiled `check_params` and the five hypotheses about the
inputs by the answer of the compiled `check_inputs`. -/
theorem property18L_checked {cfg : logic.Config NT NR NP}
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
    (hreach : LRch cfg (runParams NT.val tasks.val sites.val p windows.val L) st)
    (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18L tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
    (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL i v hv hsched
    hreach hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the Kernel's functions with a late dispatch, for
the inputs the Analyzer's checks accept.** `property18L_kernel` with the
same replacements. -/
theorem property18L_kernel_checked {cfg : logic.Config NT NR NP}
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
    {y : KLSt NT NR NP NL NS NE}
    (hreach : KLReach cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18L_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
    (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL i v hv hsched
    hreach hpos

end P18
