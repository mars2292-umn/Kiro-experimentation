import Sched.LateChecked
open Aeneas Aeneas.Std Result

/-!
# The run in which a stale dispatch stub takes time (2026-11-30)

`Sched/Late.lean`'s run has a transition `drop` for the core of a dispatch
stub that dispatches nothing, and gives it no time. This file gives the
stale stub its time and an account.

A dispatch vector is stale when a response dropped the Release it was
pended for (`clear_release`): the pending bit stays, the stub is taken
when the interrupt controller can take it, its core finds the Task not
eligible and returns. The entry is an entry of the dispatch vector, so its
time is within Δ_dispatch (the rig records every entry of a dispatch
vector under that kind). Its account is the dropped Release's: `O_j`
counts one dispatch for every Release, and a dropped Release is never
dispatched.

- `NSt`: a state of the run with a late dispatch and, per Task, whether a
  dispatch vector is owed an entry for a dropped Release (`owe`) and
  whether that Release's allowance for one Budget event is unused (`bud`).
- `NStep`:
  - `base`, `ev`: the transitions of `LtStep.base` and `LtStep.ev`, with
    the interrupt controller's rule for an owed vector: a Job does not
    execute, call the Kernel or take its Budget event, and the processor
    does not idle, while an owed vector can be taken (`JTr`), and a Task
    is dispatched only if no owed vector of a higher Priority can be taken
    (`DTr`). A new pending Release of the Task ends the debt (its own
    dispatch serves the pending bit); a deferred one does not.
  - `clr`: a response drops a pending Release and leaves its vector owed,
    with the allowance.
  - `bev` (2026-12-01): **a Budget event of the Job on top taken ahead of
    an owed vector**, with or without a stub waiting: the time base is at
    the Kernel's level, above every dispatch vector, so the controller
    takes it first. It is charged to the dropped Release of the owed
    vector that would be taken next (no takeable owed vector outranks
    it), whose `Ojob` holds one Budget event that the Release never used;
    the allowance is then spent. **Assumed, not derived: at most one
    Budget event is taken ahead of one owed vector** (a second has no
    transition). A Budget event that ends the Job or that the Kernel
    answers with a response is not in this transition. Since 2026-12-16
    the Kernel arms no compare for the Budget event while a vector waits
    (`entry::hold_core`), and `Sched/BudgetHold.lean` needs no `bev` step.
  - `take`: as `LtStep.take`, of a vector no owed vector outranks.
  - `ldisp`: as `LtStep.ldisp`.
  - `drop`: the core of a stub whose Task is still eligible and that
    dispatches nothing (it pends itself again over an owed unwind); no
    time, as in `Late.lean`.
  - `repend`: the same for a stub taken for an owed vector: it pends
    itself again, the vector stays owed and the debt stands; no time.
  - `stale`: the core of a stub taken for an owed vector: a Kernel
    section of at most `Kd` on the Task's account, and the debt is paid.

  - `rept` (2026-12-11): **the core of a stub taken for an owed vector
    that returns with the vector pending again**, with its time: a section
    of at most `Kd` on the Task's account, paid from the dropped Release's
    allowance for one Budget event where that is unused and `Kd ≤ Kt`
    (the allowance is spent; the vector stays owed and its own `Kd` pays
    the entry that follows).
  - `rept2` (2026-12-12): **the same core, paid from a third allowance of
    the dropped Release**: one dispatch, kept back at the drop beside the
    debt and the Budget-event allowance where the Task's allowance for
    Endpoint operations holds a dispatch (`Kd ≤ EP t`, `rk`, `repg`; the
    dropped Release never used it). The state has a third map for it
    (`rep`); the step spends it, and the stub that runs for the Release
    (`stale`) ends it with the debt. Under `runParams2` and `runParams3`
    the condition holds of every Task (`rp2_EP_ge`, `rp3_EP_ge`); under
    the plain parameters it holds where the declared Endpoint cost does.
    `repend` stays, without time, where both allowances are spent or
    hold no dispatch: a second such core for one dropped Release.
  - `rdrop` (2026-12-10, the user's decision of that day): **the core of
    a stub that pends its own vector again over an owed unwind** (a
    response ended the executing Job while the stub sat at its entry
    instruction), with its time: a section of at most `Kd` on the account
    of the stub's Task, whose pending Release gives up `Kd` of its
    execution allowance for it (`rdrop_lvl`; for a level above the Task
    the section is taken from the blocking allowance, `rdrop_low`). The
    parameters that hold that `Kd` in every Job's allowance are
    `runParams2`. `drop` stays, without time, for a core the Release's
    allowance cannot pay.
  - `sec` (2026-12-10): **the second entry of a dispatched Job's own
    vector.** A Job in progress gives up `Kd` of what it may still take
    for its Endpoint operations (the transition asks that the allowance
    holds it), and its own vector is owed from then on: the vector was
    pended again inside its stub's window and is taken once more, with
    nothing to dispatch, after the Job. The debt is the Job's own
    (`sec_gain`); the entry that pays it is `stale`. The parameters that
    give every Job's allowance one `Kd` more are `runParams2` of
    `Sched/StaleLink2.lean`.

The argument. While a vector of a Task of the level is owed, the level's
window stays open with `Kd` kept back for each, and `Kt` for each unused
allowance (`SD`: the potential plus the debt is within `R`; `dbt`). The debt is taken from the dropped Release's
`Ojob` at `clr`. While it stands, every transition keeps the window
(`slack_step`: the cases of `level_step`, with the debt carried and with
the owed vector in the place of the level's released work where
`level_step` uses that the level is not quiet). The stale stub's section
is paid from the debt (`slack_stale`); for a level above the stub's Task
it is taken from the whole blocking allowance, as a late dispatch is.

The Budget event (`bev`). For a level that holds the Job on top, or where
some vector of the level cannot be taken, the cases of `level_step` apply
as for any Job's transition (`slack_job`). Otherwise the vector charged is
of the level: `Kt` moves from the debt to the allowance (`SD.shift`) and
the section is taken from it (`bev_low`; no lock entry blocks the level).
For a level above a waiting stub's Task the window's invariant (`WD`)
keeps the debt and an allowance that still holds `B` beside the section in
progress on a Job's account, so the stale stub's own section still fits.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
open rsk_analyzer (ceilDiv)

variable {NT NR NL NP NS NE : Usize}

/-- The transitions of `Step` that are instants, entries of event sources,
units of a Kernel section, and responses. -/
inductive EvTr (cfg : logic.Config NT NR NP) (P : Params) : St NT NR NL → St NT NR NL → Prop
  | jarrive (st : St NT NR NL) (t : Nat) (ht : t < NT.val)
      (hsp : ∀ r, st.jl t = some r → r + P.T t ≤ st.now) :
      EvTr cfg P st { st with
        jl := Function.update st.jl t (some st.now),
        jwait := Function.update st.jwait t true }
  | earrive (st : St NT NR NL) (q : Nat) (hq : q < P.NQ)
      (hsp : ∀ r, st.el q = some r → r + P.ET q ≤ st.now) :
      EvTr cfg P st { st with
        el := Function.update st.el q (some st.now),
        ewait := Function.update st.ewait q true }
  | erel (st : St NT NR NL) (q : Nat) (t : U8) (d c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true)
      (hrel : P.relOf q = some t.val) (hj : st.jwait t.val = true)
      (hd1 : 1 ≤ d) (hd2 : d ≤ P.C t.val) (hc : c ≤ P.EC q)
      (hs : logic.sched.Sched.make_pending st.s cfg t = ok s') :
      EvTr cfg P st { st with
        s := s', ewait := Function.update st.ewait q false,
        jwait := Function.update st.jwait t.val false,
        pend := Function.update st.pend t.val (st.pend t.val + d),
        ks := c, kp := NT.val + q }
  | eplain (st : St NT NR NL) (q c : Nat)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true) (hc : c ≤ P.EC q)
      (hdl : ∀ t, P.dlOf q = some t → ∃ a, st.jl t = some a ∧ a + P.D t ≤ st.now ∧
        (0 < st.pend t + st.run t ∨ st.jwait t = true)) :
      EvTr cfg P st { st with
        ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q }
  | edefer (st : St NT NR NL) (q : Nat) (t : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hq : q < P.NQ) (hk : st.ks = 0) (hw : st.ewait q = true)
      (hrel : P.relOf q = some t.val) (hc : c ≤ P.EC q)
      (hr0 : rel st.s t.val = 0)
      (hs : logic.sched.Sched.defer st.s cfg t = ok s') :
      EvTr cfg P st { st with
        s := s', ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q }
  | ktick (st : St NT NR NL) (hk : 0 < st.ks) (hj : JitterOk P st) :
      EvTr cfg P st { st with now := st.now + 1, ks := st.ks - 1 }
  | kend (st : St NT NR NL) (r : Usize) (s' : logic.sched.Sched NT NR NL)
      (hs : logic.sched.Sched.finish_top st.s cfg = ok (r, s')) :
      EvTr cfg P st { st with
        s := s', run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0 }
  | kkill (st : St NT NR NL) (p : Usize) (s' : logic.sched.Sched NT NR NL)
      (hp : p.val < st.s.depth.val)
      (hs : logic.sched.Sched.kill st.s cfg p = ok s') :
      EvTr cfg P st { st with
        s := s', run := Function.update st.run (stk st.s p.val) 0 }
  | kclear (st : St NT NR NL) (t : U8) (s' : logic.sched.Sched NT NR NL)
      (hs : logic.sched.Sched.clear_release st.s cfg t = ok s') :
      EvTr cfg P st { st with
        s := s', pend := Function.update st.pend t.val 0 }

/-- The transitions of `Step` in which a Job executes, calls the Kernel or
takes its Budget event, or the processor idles. -/
inductive JTr (cfg : logic.Config NT NR NP) (P : Params) : St NT NR NL → St NT NR NL → Prop
  | lock (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0)
      (r : U8) (a c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hrun : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hrl : max c 1 < st.run (stk st.s (st.s.depth.val - 1)))
      (hc : c ≤ P.Kin)
      (ha : a ≤ P.L (stk st.s (st.s.depth.val - 1)) r.val)
      (hal : ∀ p, topEntry st.s p → c ≤ st.allow p)
      (hs : logic.sched.Sched.lock st.s cfg r = ok (true, s')) :
      JTr cfg P st { st with
        s := s',
        allow := Function.update (deduct st.s st.allow c) st.s.lock_len.val (a - c),
        run := Function.update st.run (stk st.s (st.s.depth.val - 1))
          (st.run (stk st.s (st.s.depth.val - 1)) - max c 1),
        ks := c, kp := stk st.s (st.s.depth.val - 1) }
  | unlock (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0)
      (r : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (hrun : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hru : c < st.run (stk st.s (st.s.depth.val - 1)))
      (hc : c ≤ P.Kout)
      (hal : ∀ p, topEntry st.s p → c ≤ st.allow p)
      (hs : logic.sched.Sched.unlock st.s cfg r = ok (true, s')) :
      JTr cfg P st { st with
        s := s', allow := deduct st.s st.allow c,
        run := Function.update st.run (stk st.s (st.s.depth.val - 1))
          (st.run (stk st.s (st.s.depth.val - 1)) - c),
        ks := c, kp := stk st.s (st.s.depth.val - 1) }
  | svc (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0) (c : Nat)
      (hd : 0 < st.s.depth.val)
      (hrun : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hre : c ≤ st.re (stk st.s (st.s.depth.val - 1)))
      (hal : ∀ p, topEntry st.s p → c ≤ st.allow p) :
      JTr cfg P st { st with
        allow := deduct st.s st.allow c,
        ks := c, kp := stk st.s (st.s.depth.val - 1),
        re := Function.update st.re (stk st.s (st.s.depth.val - 1))
          (st.re (stk st.s (st.s.depth.val - 1)) - c) }
  | bevent (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0) (c : Nat)
      (hd : 0 < st.s.depth.val)
      (hrun : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hrb : 0 < st.rb (stk st.s (st.s.depth.val - 1))) (hc : c ≤ P.Kt) :
      JTr cfg P st { st with
        ks := c, kp := stk st.s (st.s.depth.val - 1),
        rb := Function.update st.rb (stk st.s (st.s.depth.val - 1))
          (st.rb (stk st.s (st.s.depth.val - 1)) - 1) }
  | idle (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0) (hj : JitterOk P st)
      (hd : st.s.depth.val = 0) :
      JTr cfg P st { st with now := st.now + 1 }
  | exec (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0) (hj : JitterOk P st)
      (hd : 0 < st.s.depth.val) (hr : 1 < st.run (stk st.s (st.s.depth.val - 1)))
      (hal : ∀ p, topEntry st.s p → 0 < st.allow p) :
      JTr cfg P st { st with
        now := st.now + 1,
        run := Function.update st.run (stk st.s (st.s.depth.val - 1))
          (st.run (stk st.s (st.s.depth.val - 1)) - 1),
        allow := deduct st.s st.allow 1 }
  | finish (st : St NT NR NL)
      (hne : ∀ u, ¬ Elig cfg st.s u)
      (hk : st.ks = 0) (hj : JitterOk P st)
      (ov : Bool) (c : Nat) (r : Usize) (s' : logic.sched.Sched NT NR NL)
      (hd : 0 < st.s.depth.val)
      (hr0 : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hr : st.run (stk st.s (st.s.depth.val - 1)) ≤ 1)
      (hov : ov = true → P.stop (stk st.s (st.s.depth.val - 1)) = true ∧
        0 < st.rb (stk st.s (st.s.depth.val - 1)))
      (hc : c ≤ if ov then P.Kov else P.Kc)
      (hal : ∀ p, topEntry st.s p → c + 1 ≤ st.allow p)
      (hs : logic.sched.Sched.finish_top st.s cfg = ok (r, s')) :
      JTr cfg P st { st with
        s := s', now := st.now + 1,
        run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0,
        ks := c, kp := stk st.s (st.s.depth.val - 1) }

/-- The dispatch of `Step`, with the Task dispatched. -/
inductive DTr (cfg : logic.Config NT NR NP) (P : Params) : St NT NR NL → St NT NR NL → Nat → Prop
  | dispatch (st : St NT NR NL) (t : U8) (c : Nat)
      (s' : logic.sched.Sched NT NR NL)
      (hk : st.ks = 0)
      (he : Elig cfg st.s t.val)
      (hc : c ≤ P.Kd)
      (hs : logic.sched.Sched.start st.s cfg t = ok s') :
      DTr cfg P st { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } t.val

theorem EvTr.step {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : EvTr cfg P st st') : Step cfg P st st' := by
  cases h with
  | jarrive t ht hsp => exact Step.jarrive st t ht hsp
  | earrive q hq hsp => exact Step.earrive st q hq hsp
  | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs => exact Step.erel st q t d c s' hq hk hw hrel hj hd1 hd2 hc hs
  | eplain q c hq hk hw hc hdl => exact Step.eplain st q c hq hk hw hc hdl
  | edefer q t c s' hq hk hw hrel hc hr0 hs => exact Step.edefer st q t c s' hq hk hw hrel hc hr0 hs
  | ktick hk hj => exact Step.ktick st hk hj
  | kend r s' hs => exact Step.kend st r s' hs
  | kkill p s' hp hs => exact Step.kkill st p s' hp hs
  | kclear t s' hs => exact Step.kclear st t s' hs

theorem EvTr.wstep {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : EvTr cfg P st st') : WStep cfg P st st' := by
  cases h with
  | jarrive t ht hsp => exact WStep.jarrive st t ht hsp
  | earrive q hq hsp => exact WStep.earrive st q hq hsp
  | erel q t d c s' hq hk hw hrel hj hd1 hd2 hc hs => exact WStep.erel st q t d c s' hq hk hw hrel hj hd1 hd2 hc hs
  | eplain q c hq hk hw hc hdl => exact WStep.eplain st q c hq hk hw hc hdl
  | edefer q t c s' hq hk hw hrel hc hr0 hs => exact WStep.edefer st q t c s' hq hk hw hrel hc hr0 hs
  | ktick hk hj => exact WStep.ktick st hk hj
  | kend r s' hs => exact WStep.kend st r s' hs
  | kkill p s' hp hs => exact WStep.kkill st p s' hp hs
  | kclear t s' hs => exact WStep.kclear st t s' hs

theorem JTr.step {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : JTr cfg P st st') : Step cfg P st st' := by
  cases h with
  | lock hne hk r a c s' hrun hrl hc ha hal hs => exact Step.lock st hne hk r a c s' hrun hrl hc ha hal hs
  | unlock hne hk r c s' hrun hru hc hal hs => exact Step.unlock st hne hk r c s' hrun hru hc hal hs
  | svc hne hk c hd hrun hre hal => exact Step.svc st hne hk c hd hrun hre hal
  | bevent hne hk c hd hrun hrb hc => exact Step.bevent st hne hk c hd hrun hrb hc
  | idle hne hk hj hd => exact Step.idle st hne hk hj hd
  | exec hne hk hj hd hr hal => exact Step.exec st hne hk hj hd hr hal
  | finish hne hk hj ov c r s' hd hr0 hr hov hc hal hs => exact Step.finish st hne hk hj ov c r s' hd hr0 hr hov hc hal hs

/-- Where the interrupt controller cannot take the vector of a Task of the
level and the Job on top is not of the level (or there is none), a lock
entry blocks the level, and every blocking entry is held by the Job on
top (`busy_block`, from the vector in place of released work). -/
theorem owed_block {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL} (w : Wf cfg P st)
    (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    {i k : Nat} (hk : k ∈ lvl cfg i) (hntk : ¬ Tk cfg (prio cfg k) st.s)
    (hnot : st.s.depth.val = 0 ∨ prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i) :
    0 < st.s.depth.val ∧ (∃ p, blocking cfg i st.s p) ∧
    ∀ q, blocking cfg i st.s q → ldep st.s q = st.s.depth.val - 1 := by
  obtain ⟨hkn, hki⟩ := mem_lvl.mp hk
  have below_top : ∀ p, p < st.s.depth.val →
      prio cfg (stk st.s p) ≤ prio cfg (stk st.s (st.s.depth.val - 1)) := by
    intro p hp
    by_cases hpt : p = st.s.depth.val - 1
    · rw [hpt]
    · exact Nat.le_of_lt (w.sorted p (st.s.depth.val - 1) (by omega) (by omega))
  have hceil : prio cfg k ≤ st.s.ceiling.val := by
    by_contra hc
    apply hntk
    refine ⟨by omega, ?_⟩
    rcases hnot with h0 | h1
    · left; exact h0
    · right; omega
  have hp := hprio k hkn
  obtain ⟨p, hpl, hpc⟩ : ∃ p, p < st.s.lock_len.val ∧ st.s.ceiling.val = ceil cfg (lres st.s p) := by
    rcases w.ceil_is.2 with h | h
    · omega
    · exact h
  have hld := w.ldep_lt p hpl
  have hdpos : 0 < st.s.depth.val := by omega
  have htop : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by
    rcases hnot with h0 | h1
    · omega
    · exact h1
  refine ⟨hdpos, ⟨p, hpl, by omega, ?_⟩, ?_⟩
  · have := below_top (ldep st.s p) hld
    omega
  · intro q ⟨hql, hqc, _⟩
    by_contra hne'
    have hq := w.ldep_lt q hql
    have := w.srp q (st.s.depth.val - 1) hql (by omega) (by omega)
    omega

/-- The window of Task `i`'s level with `δ` kept back and the blocking
allowance `β`. -/
def SD (cfg : logic.Config NT NR NP) (P : Params) (R i : Nat) (dead : Nat → Bool) (δ β : Nat)
    (st : St NT NR NL) : Prop :=
  ∃ s0, s0 ≤ st.now ∧
    Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
      (lastOf st) (wkOf cfg P i dead st) + δ ≤ R ∧
    (0 < st.pend i + st.run i → ∃ a, st.jl i = some a ∧ s0 ≤ a + P.J i) ∧ Blk cfg P i st β

/-- **An instant, an event entry, a unit of a Kernel section or a response
while a vector of the level is owed.** The window stays open with the debt
kept back; the blocking allowance changes only in a unit of a Kernel
section on a Job's account. The cases are those of `level_step`. -/
theorem slack_evt {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {Rch : St NT NR NL → Prop}
    (hNT : NT.val ≤ 256)
    (hi : i < NT.val)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, Rch st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st st' : St NT NR NL} (hreach : Rch st) (w : Wf cfg P st) (hnd : ND dead st)
    (hδ : 0 < δ)
    (hs : EvTr cfg P st st')
    (h : SD cfg P R i dead δ β st) :
    ∃ β', SD cfg P R i dead δ β' st' ∧
      (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hlt : st.now < s0 + R := by
    unfold Phi at hphi; omega
  have fin : ∀ β', (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) →
      (s0 ≤ st'.now ∧
        Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β' st'.now
          (lastOf st') (wkOf cfg P i dead st') + δ ≤ R ∧
        (0 < st'.pend i + st'.run i → ∃ a, st'.jl i = some a ∧ s0 ≤ a + P.J i) ∧
        Blk cfg P i st' β') →
      ∃ β', SD cfg P R i dead δ β' st' ∧
        (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) :=
    fun β' hside hd => ⟨β', ⟨s0, hd⟩, hside⟩
  cases hs with
  | jarrive t ht hsp =>
    refine fin β (Or.inl rfl) ⟨hs0, ?_, ?_, hblk⟩
    · have hl : lastOf { st with
            jl := Function.update st.jl t (some st.now),
            jwait := Function.update st.jwait t true }
          = Function.update (lastOf st) t (some st.now) := by
        funext x
        unfold lastOf
        by_cases hxt : x = t
        · subst hxt; simp [ht]
        · rw [Function.update_of_ne hxt]
          by_cases hx : x < NT.val
          · simp only [hx, ite_true]; exact Function.update_of_ne hxt _ _
          · simp only [hx, ite_false]
      dsimp only
      rw [hl]
      refine Nat.le_trans (Nat.add_le_add_right (Phi.arrive (Finset.mem_range.mpr (by omega)) (hT t (by omega))
        ?_ ?_ ?_ hlt) δ) hphi
      · unfold wkOf costOf
        simp only [ht, ite_true]
        by_cases hl : prio cfg i ≤ prio cfg t
        · simp only [hl, ite_true]
          unfold wkJ cred remJ ksOf
          simp only [Function.update_self, ite_true]
          omega
        · simp only [hl, ite_false]; omega
      · intro x _ hxt
        unfold wkOf wkJ wkS cred remJ ksOf
        simp only [Function.update_of_ne hxt]
      · intro r hr
        unfold lastOf at hr
        simp only [ht, ite_true] at hr
        unfold perOf; simp only [ht, ite_true]
        exact hsp r hr
    · dsimp only
      intro hx
      by_cases hit : i = t
      · subst hit; exact ⟨st.now, by simp, by omega⟩
      · rw [Function.update_of_ne hit]; exact hthird hx
  | earrive q hq hsp =>
    refine fin β (Or.inl rfl) ⟨hs0, ?_, hthird, hblk⟩
    have hnlt : ¬ (NT.val + q < NT.val) := by omega
    have hl : lastOf { st with
          el := Function.update st.el q (some st.now),
          ewait := Function.update st.ewait q true }
        = Function.update (lastOf st) (NT.val + q) (some st.now) := by
      funext x
      unfold lastOf
      by_cases hxt : x = NT.val + q
      · subst hxt; simp
      · rw [Function.update_of_ne hxt]
        by_cases hx : x < NT.val
        · simp only [hx, ite_true]
        · simp only [hx, ite_false]; exact Function.update_of_ne (by omega) _ _
    dsimp only
    rw [hl]
    refine Nat.le_trans (Nat.add_le_add_right (Phi.arrive (Finset.mem_range.mpr (by omega)) (hT _ (by omega))
      ?_ ?_ ?_ hlt) δ) hphi
    · unfold wkOf costOf
      simp only [hnlt, ite_false, Nat.add_sub_cancel_left]
      cases hd : dead q
      · simp only [Bool.false_eq_true, ite_false]
        unfold wkS ksOf
        simp only [Nat.add_sub_cancel_left, Function.update_self, ite_true]
        omega
      · simp
    · intro x _ hxt
      unfold wkOf wkJ wkS cred remJ ksOf
      by_cases hx : x < NT.val
      · simp only [hx, ite_true]
      · simp only [hx, ite_false]
        simp only [Function.update_of_ne (show x - NT.val ≠ q by omega)]
    · intro r hr
      unfold lastOf at hr
      simp only [hnlt, ite_false, Nat.add_sub_cancel_left] at hr
      unfold perOf; simp only [hnlt, ite_false, Nat.add_sub_cancel_left]
      exact hsp r hr
  | erel q t d c s' hq hk0 hw hrel hj hd1 hd2 hc hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := make_pending_views hs
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true => have := (hdead q hd).1; rw [this] at hrel; cases hrel
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, ?_, ?_⟩
    · intro hx hl
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkJ
      rw [hk1]
      unfold cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, hj, ite_true, Bool.false_eq_true, ite_false]
        split <;> omega
      · simp only [Function.update_of_ne hxt, hxt, ite_false]
        omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · dsimp only
      intro hx
      by_cases hit : i = t.val
      · obtain ⟨a, ha, hja⟩ := w.jwait_inv t.val hj
        rw [hit]; exact ⟨a, ha, by omega⟩
      · rw [Function.update_of_ne hit] at hx; exact hthird hx
    · have hbl : ∀ p, blocking cfg i s' p ↔ blocking cfg i st.s p := by
        intro p; unfold blocking; rw [hll, hlr, hld, hstk]
      have hκ' : ksLow cfg i { st with
          s := s', ewait := Function.update st.ewait q false,
          jwait := Function.update st.jwait t.val false,
          pend := Function.update st.pend t.val (st.pend t.val + d),
          ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; rw [hld, hstk]; omega
      · rw [hκ']; omega
  | eplain q c hq hk0 hw hc hdl =>
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true =>
        obtain ⟨_, t, ht, hall⟩ := hdead q hd
        obtain ⟨a, ha, hle, hun⟩ := hdl t ht
        have := hall st hreach a ha hun
        omega
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
    · intro hx hl
      unfold wkJ cred remJ ksOf
      dsimp only
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · have hκ' : ksLow cfg i { st with
          ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, hp⟩) (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; omega
      · rw [hκ']; omega
  | edefer q t c s' hq hk0 hw hrel hc hr0 hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := defer_views hs
    have hdq : dead q = false := by
      cases hd : dead q with
      | false => rfl
      | true => have := (hdead q hd).1; rw [this] at hrel; cases hrel
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
    · intro hx hl
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      simp only [show ¬ (NT.val + q = x) by omega, ite_false]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [ite_true, show ¬ ((2 : Nat) = 1) by omega, ite_false]
        omega
      · simp only [hxt, ite_false]
        omega
    · intro hx hd
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkS
      rw [hk1]
      unfold ksOf
      dsimp only
      by_cases hxq : x = NT.val + q
      · subst hxq
        simp only [ite_true, Nat.add_sub_cancel_left, Function.update_self, hw,
          Bool.false_eq_true, ite_false]
        omega
      · have hne : x - NT.val ≠ q := by omega
        simp only [show ¬ (NT.val + q = x) by omega, ite_false, Function.update_of_ne hne]
        omega
    · have hbl : ∀ p, blocking cfg i s' p ↔ blocking cfg i st.s p := by
        intro p; unfold blocking; rw [hll, hlr, hld, hstk]
      have hκ' : ksLow cfg i { st with
          s := s', ewait := Function.update st.ewait q false, ks := c, kp := NT.val + q } = 0 :=
        ksLow_of_not_low (fun h => by have := h.1; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 _ _
        rw [hκ']; unfold bv; dsimp only; rw [hld, hstk]; omega
      · rw [hκ']; omega
  | ktick hk0 hj =>
    have hkp := w.kp_lt hk0
    by_cases hlow : lowJob cfg i st
    · have hκ : ksLow cfg i st = st.ks := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd hlow hn
      have hκ' : ksLow cfg i { st with now := st.now + 1, ks := st.ks - 1 } = st.ks - 1 := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd hlow hn
      have hβ : st.ks ≤ β := by have := hblk.1; omega
      refine fin (β - 1) (Or.inr (Or.inl ⟨hk0, hlow.1, by omega, by dsimp only; omega, rfl⟩))
        ⟨by dsimp only; omega, ?_, hthird, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_) (Or.inr (by omega))) δ) hphi
        · intro hx hl
          have hkx : st.kp ≠ x := by
            intro e; have := hlow.2; rw [e] at this; omega
          unfold wkJ cred remJ ksOf
          dsimp only
          simp only [hkx, ↓reduceIte]
          omega
        · intro hx hd
          have hkx : st.kp ≠ x := by have := hlow.1; omega
          unfold wkS ksOf
          dsimp only
          simp only [hkx, ↓reduceIte]
          omega
      · unfold Blk
        refine Blkf.trans (δ := 1) (fun p hp => ⟨p, Nat.le_refl _, hp⟩)
          (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
        · intro p0 _ _
          rw [hκ', hκ]; unfold bv; dsimp only; omega
        · rw [hκ']; omega
    · have hκ : ksLow cfg i st = 0 := ksLow_of_not_low hlow
      have hκ' : ksLow cfg i { st with now := st.now + 1, ks := st.ks - 1 } = 0 :=
        ksLow_of_not_low hlow
      refine fin β (Or.inl rfl) ⟨by dsimp only; omega, ?_, hthird, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
          (Or.inl ⟨⟨st.kp, Finset.mem_range.mpr hkp, ?_⟩, Nat.le_refl _⟩)) δ) hphi
        · intro hx hl
          unfold wkJ cred remJ ksOf
          dsimp only
          by_cases hkx : st.kp = x
          · subst hkx; simp only [↓reduceIte]; omega
          · simp only [hkx, ↓reduceIte]; omega
        · intro hx hd
          unfold wkS ksOf
          dsimp only
          by_cases hkx : st.kp = x
          · subst hkx; simp only [↓reduceIte]; omega
          · simp only [hkx, ↓reduceIte]; omega
        · unfold wkOf
          by_cases hx : st.kp < NT.val
          · have hl : prio cfg i ≤ prio cfg st.kp := by
              by_contra hc; exact hlow ⟨hx, by omega⟩
            simp only [hx, ite_true, hl]
            unfold wkJ cred remJ ksOf
            dsimp only
            simp only [ite_true]
            omega
          · have hd := hnd hk0 (st.kp - NT.val) (by omega)
            simp only [hx, ite_false, hd, Bool.false_eq_true]
            unfold wkS ksOf
            dsimp only
            simp only [ite_true]
            omega
      · unfold Blk
        refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, hp⟩) (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
        · intro p0 _ _
          rw [hκ', hκ]; unfold bv; dsimp only; omega
        · rw [hκ']; omega
  | kend r s' hs =>
    obtain ⟨h1, h2, h3, hrel, hjob, hstk, hdep, hlr, hld, hn, hpop, hkeep, hcl⟩ :=
      finish_top_views hs
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s (st.s.depth.val - 1)) 0) k ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s (st.s.depth.val - 1)
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hbl : ∀ q, blocking cfg i s' q ↔ (blocking cfg i st.s q ∧ q < s'.lock_len.val) := by
      intro q
      unfold blocking
      rw [hlr, hld, hstk]
      constructor
      · rintro ⟨hq, hcq, hp⟩; exact ⟨⟨by omega, hcq, hp⟩, hq⟩
      · rintro ⟨⟨_, hcq, hp⟩, hq⟩; exact ⟨hq, hcq, hp⟩
    have hκ' : ksLow cfg i { st with
        s := s', run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0 } = ksLow cfg i st := rfl
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrel, hjob]
      by_cases hxt : x = stk st.s (st.s.depth.val - 1)
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, ((hbl q).mp hq).1⟩)
        (fun p0 q hp0 hq hle' => (hbl p0).mpr ⟨hp0, by have := ((hbl q).mp hq).2; omega⟩)
        ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1
  | kkill p s' hp hs =>
    obtain ⟨ht, hrel, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := kill_views hs
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s p.val) 0) k
        ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s p.val
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
      intro q; unfold blocking; rw [hll, hlr, hld, hstk]
    have hκ' : ksLow cfg i { st with
        s := s', run := Function.update st.run (stk st.s p.val) 0 } = ksLow cfg i st := rfl
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrel, hjob]
      by_cases hxt : x = stk st.s p.val
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((2 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, (hbl q).mp hq⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1
  | kclear t s' hs =>
    obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := clear_release_views hs
    have hle : ∀ k, (Function.update st.pend t.val 0) k + st.run k ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = t.val
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
      intro q; unfold blocking; rw [hll, hlr, hld, hstk]
    have hκ' : ksLow cfg i { st with
        s := s', pend := Function.update st.pend t.val 0 } = ksLow cfg i st := rfl
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, ?_, ?_⟩
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
    · dsimp only
      intro hx
      exact hthird (Nat.lt_of_lt_of_le hx (hle i))
    · unfold Blk
      refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, (hbl q).mp hq⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk]
      · rw [hκ']; exact hblk.1

/-- **A dispatch of a Task of the level while a vector of the level is
owed** (the dispatch case of `level_step`; a Task below the level is not
dispatched, by the interrupt controller's rule, `hdg`). -/
theorem slack_dsp {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    (hi : i < NT.val)
    {st st' : St NT NR NL} {t : Nat} (w : Wf cfg P st)
    (hδ : 0 < δ)
    (hs : DTr cfg P st st' t)
    (hdg : prio cfg i ≤ prio cfg t)
    (h : SD cfg P R i dead δ β st) :
    ∃ β', SD cfg P R i dead δ β' st' ∧
      (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hlt : st.now < s0 + R := by
    unfold Phi at hphi; omega
  have fin : ∀ β', (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) →
      (s0 ≤ st'.now ∧
        Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β' st'.now
          (lastOf st') (wkOf cfg P i dead st') + δ ≤ R ∧
        (0 < st'.pend i + st'.run i → ∃ a, st'.jl i = some a ∧ s0 ≤ a + P.J i) ∧
        Blk cfg P i st' β') →
      ∃ β', SD cfg P R i dead δ β' st' ∧
        (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val ∧ β ≤ β' + 1 ∧ st'.ks + 1 = st.ks ∧ st'.kp = st.kp) ∨ False) :=
    fun β' hside hd => ⟨β', ⟨s0, hd⟩, hside⟩
  cases hs with
  | dispatch t c s' hk0 he hc hs =>
    have helig := he
    obtain ⟨htn, hr1, hj0, _, _⟩ := elig_views.mp helig
    obtain ⟨_, _, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
    have hrun : st.run t.val = 0 := by
      by_contra hcr
      have := (w.run_iff _ htn).mp (by omega)
      omega
    by_cases hlv : prio cfg i ≤ prio cfg t.val
    swap
    · exact absurd hdg hlv
    have hrem : ∀ k, (Function.update st.pend t.val 0) k
        + (Function.update st.run t.val (st.pend t.val)) k = st.pend k + st.run k := by
      intro k
      by_cases hkt : k = t.val
      · subst hkt; simp [hrun]
      · simp [Function.update_of_ne hkt]
    refine fin β (Or.inl rfl) ⟨hs0,
      Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, ?_, ?_⟩
    · intro hx hl
      have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
      unfold wkJ
      rw [hk1]
      unfold cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, hr1, hj0, hrun, ↓reduceIte,
          show ¬ ((0 : Nat) = 1) by omega]
        unfold Ojob
        omega
      · have hne' : ¬ (t.val = x) := fun e => hxt e.symm
        simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
        omega
    · intro hx hd
      unfold wkS ksOf
      dsimp only
      simp only [show ¬ (t.val = x) by omega, ↓reduceIte]
      omega
    · dsimp only
      intro hx
      rw [hrem] at hx
      exact hthird hx
    · have hstk' : ∀ q, q < st.s.lock_len.val → stk s' (ldep st.s q) = stk st.s (ldep st.s q) := by
        intro q hq
        rw [hstk]
        have := w.ldep_lt q hq
        simp only [show ldep st.s q ≠ st.s.depth.val by omega, ite_false]
      have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
        intro q; unfold blocking; rw [hll, hlr, hld]
        constructor
        · rintro ⟨hq, hcq, hp⟩; exact ⟨hq, hcq, by rw [← hstk' q hq]; exact hp⟩
        · rintro ⟨hq, hcq, hp⟩; exact ⟨hq, hcq, by rw [hstk' q hq]; exact hp⟩
      have hnt : ∀ q, q < st.s.lock_len.val → stk st.s (ldep st.s q) ≠ t.val := by
        intro q hq e
        have := (w.on_stack t.val htn).mpr ⟨ldep st.s q, w.ldep_lt q hq, e⟩
        exact this hj0
      have hκ' : ksLow cfg i { st with
          s := s', run := Function.update st.run t.val (st.pend t.val),
          pend := Function.update st.pend t.val 0,
          ks := c, kp := t.val,
          re := Function.update st.re t.val (P.EP t.val),
          rb := Function.update st.rb t.val 1 } = 0 :=
        ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
      unfold Blk
      refine Blkf.keep (fun p hp => ⟨p, Nat.le_refl _, (hbl p).mp hp⟩)
        (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
      · intro p0 hp0 _
        rw [hκ']; unfold bv; dsimp only
        rw [hld, hstk' p0 hp0.1, Function.update_of_ne (hnt p0 hp0.1)]
        omega
      · rw [hκ']; omega

/-- **A transition of a Job while a vector of the level is owed.** The
interrupt controller cannot take the owed vector (`hjg`), so the Job is of
the level or holds the Critical_Section that blocks it: the cases of
`level_step`, with the vector in the place of the level's released work. -/
theorem slack_job {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val)
    {st st' : St NT NR NL} (w : Wf cfg P st)
    (hδ : 0 < δ)
    (hs : JTr cfg P st st')
    (hjg : ∃ k ∈ lvl cfg i, ¬ Tk cfg (prio cfg k) st.s)
    (h : SD cfg P R i dead δ β st) :
    ∃ β', SD cfg P R i dead δ β' st' ∧
      (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val) ∨ True) := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hlt : st.now < s0 + R := by
    unfold Phi at hphi; omega
  have fin : ∀ β', (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val) ∨ True) →
      (s0 ≤ st'.now ∧
        Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β' st'.now
          (lastOf st') (wkOf cfg P i dead st') + δ ≤ R ∧
        (0 < st'.pend i + st'.run i → ∃ a, st'.jl i = some a ∧ s0 ≤ a + P.J i) ∧
        Blk cfg P i st' β') →
      ∃ β', SD cfg P R i dead δ β' st' ∧
        (β' = β ∨ (0 < st.ks ∧ st.kp < NT.val) ∨ True) :=
    fun β' hside hd => ⟨β', ⟨s0, hd⟩, hside⟩
  cases hs with
  | lock hne hk0 r a c s' hrun hrl hc ha hal hs =>
    obtain ⟨⟨hrel, hjob, hstk, hdep⟩, hd1, hl, hll, hlr, hld, hlc⟩ := lock_views hs
    have htopn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
    have hjt : job st.s (stk st.s (st.s.depth.val - 1)) = 1 := (w.run_iff _ htopn).mp hrun
    have hpr : ∀ k, 0 < st.pend k + Function.update st.run (stk st.s (st.s.depth.val - 1))
        (st.run (stk st.s (st.s.depth.val - 1)) - max c 1) k → 0 < st.pend k + st.run k := by
      intro k hx
      by_cases e : k = stk st.s (st.s.depth.val - 1)
      · subst e; simp only [Function.update_self] at hx; omega
      · rw [Function.update_of_ne e] at hx; exact hx
    have hq0 : ∀ k, st.pend k + st.run k = 0 → st.pend k + Function.update st.run
        (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - max c 1) k = 0 := by
      intro k hx
      by_cases e : k = stk st.s (st.s.depth.val - 1)
      · subst e; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne e]; exact hx
    have hold : ∀ q, q < st.s.lock_len.val → (blocking cfg i s' q ↔ blocking cfg i st.s q) := by
      intro q hq
      unfold blocking
      rw [hll, hlr, hld]
      simp only [show q ≠ st.s.lock_len.val by omega, ite_false, hstk]
      constructor
      · rintro ⟨_, hcq, hp⟩; exact ⟨hq, hcq, hp⟩
      · rintro ⟨_, hcq, hp⟩; exact ⟨by omega, hcq, hp⟩
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · have hnb : ∀ p, blocking cfg i st.s p → ¬ topEntry st.s p := by
        rintro p ⟨_, _, hp⟩ ⟨_, hd0⟩
        rw [hd0] at hp; omega
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
        fun hx => hthird (hpr i hx), ?_⟩
      · intro hx hl'
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        rw [hrel, hjob]
        by_cases hxt : x = stk st.s (st.s.depth.val - 1)
        · subst hxt
          simp only [Function.update_self, hjt, ↓reduceIte]
          have := hrl
          omega
        · have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
          simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
          omega
      · intro hx hd
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · have hκ' : ksLow cfg i { st with
            s := s',
            allow := Function.update (deduct st.s st.allow c) st.s.lock_len.val (a - c),
            ks := c, kp := stk st.s (st.s.depth.val - 1),
            run := Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - max c 1) } = 0 :=
          ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
        unfold Blk
        refine Blkf.keep ?_ ?_ ?_ ?_ hblk
        · intro q hq
          by_cases hql : q = st.s.lock_len.val
          · exfalso
            have hq2 := hq.2.2
            rw [hld, hstk] at hq2
            simp only [hql, ite_true] at hq2
            omega
          · have hq1 := hq.1
            rw [hll] at hq1
            exact ⟨q, Nat.le_refl _, (hold q (by omega)).mp hq⟩
        · intro p0 _ hp0 _ _
          exact (hold p0 hp0.1).mpr hp0
        · intro p0 hp0 _
          have hpl : p0 ≠ st.s.lock_len.val := by have := hp0.1; omega
          rw [hκ']; unfold bv; dsimp only
          rw [Function.update_of_ne hpl, hld, hstk]
          simp only [hpl, ite_false]
          unfold deduct
          simp only [hnb p0 hp0, ↓reduceIte]
          omega
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hc0 := hal p0 ⟨hbp0.1, hall p0 hbp0⟩
      have hκ' : ksLow cfg i { st with
          s := s',
          allow := Function.update (deduct st.s st.allow c) st.s.lock_len.val (a - c),
          ks := c, kp := stk st.s (st.s.depth.val - 1),
          run := Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - max c 1) } = c := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd ⟨htopn, hlow⟩ hn
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
        fun hx => hthird (hpr i hx), ?_⟩
      · intro hx hl'
        have hxt : x ≠ stk st.s (st.s.depth.val - 1) := by
          intro e; rw [e] at hl'; omega
        have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        rw [hrel, hjob]
        simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
        omega
      · intro hx hd
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · unfold Blk
        refine Blkf.keep ?_ ?_ ?_ ?_ hblk
        · intro q hq
          by_cases hql : q = st.s.lock_len.val
          · exact ⟨pb, by rw [hql]; exact Nat.le_of_lt hpb.1, hpb⟩
          · have hq1 := hq.1
            rw [hll] at hq1
            exact ⟨q, Nat.le_refl _, (hold q (by omega)).mp hq⟩
        · intro p1 _ hp1 _ _
          exact (hold p1 hp1.1).mpr hp1
        · intro p1 hp1 _
          have hpl : p1 ≠ st.s.lock_len.val := by have := hp1.1; omega
          have ht1 : topEntry st.s p1 := ⟨hp1.1, hall p1 hp1⟩
          have := hal p1 ht1
          rw [hκ', hκ]; unfold bv; dsimp only
          rw [Function.update_of_ne hpl, hld, hstk]
          simp only [hpl, ite_false]
          unfold deduct
          simp only [ht1, ↓reduceIte]
          omega
        · rw [hκ']; unfold bv at hle0; omega
  | unlock hne hk0 r c s' hrun hru hc hal hs =>
    obtain ⟨⟨hrel, hjob, hstk, hdep⟩, hl1, hd1, _, _, hll, hlr, hld, hcl⟩ := unlock_views hs
    have htopn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
    have hjt : job st.s (stk st.s (st.s.depth.val - 1)) = 1 := (w.run_iff _ htopn).mp hrun
    have hpr : ∀ k, 0 < st.pend k + Function.update st.run (stk st.s (st.s.depth.val - 1))
        (st.run (stk st.s (st.s.depth.val - 1)) - c) k → 0 < st.pend k + st.run k := by
      intro k hx
      by_cases e : k = stk st.s (st.s.depth.val - 1)
      · subst e; simp only [Function.update_self] at hx; omega
      · rw [Function.update_of_ne e] at hx; exact hx
    have hq0 : ∀ k, st.pend k + st.run k = 0 → st.pend k + Function.update st.run
        (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - c) k = 0 := by
      intro k hx
      by_cases e : k = stk st.s (st.s.depth.val - 1)
      · subst e; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne e]; exact hx
    have hbl : ∀ q, blocking cfg i s' q ↔ (blocking cfg i st.s q ∧ q < st.s.lock_len.val - 1) := by
      intro q
      unfold blocking
      rw [hll, hlr, hld, hstk]
      constructor
      · rintro ⟨hq, hcq, hp⟩; exact ⟨⟨by omega, hcq, hp⟩, hq⟩
      · rintro ⟨⟨_, hcq, hp⟩, hq⟩; exact ⟨hq, hcq, hp⟩
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · have hnb : ∀ p, blocking cfg i st.s p → ¬ topEntry st.s p := by
        rintro p ⟨_, _, hp⟩ ⟨_, hd0⟩
        rw [hd0] at hp; omega
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
        fun hx => hthird (hpr i hx), ?_⟩
      · intro hx hl'
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        rw [hrel, hjob]
        by_cases hxt : x = stk st.s (st.s.depth.val - 1)
        · subst hxt
          simp only [Function.update_self, hjt, ↓reduceIte]
          have := hru
          omega
        · have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
          simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
          omega
      · intro hx hd
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · have hκ' : ksLow cfg i { st with
            s := s', allow := deduct st.s st.allow c,
            ks := c, kp := stk st.s (st.s.depth.val - 1),
            run := Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - c) } = 0 :=
          ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
        unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, ((hbl q).mp hq).1⟩)
          (fun p0 q hp0 hq hle => (hbl p0).mpr ⟨hp0, by have := ((hbl q).mp hq).2; omega⟩)
          ?_ ?_ hblk
        · intro p0 hp0 _
          rw [hκ']; unfold bv; dsimp only
          rw [hld, hstk]
          unfold deduct
          simp only [hnb p0 hp0, ↓reduceIte]
          omega
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hc0 := hal p0 ⟨hbp0.1, hall p0 hbp0⟩
      have hκ' : ksLow cfg i { st with
          s := s', allow := deduct st.s st.allow c,
          ks := c, kp := stk st.s (st.s.depth.val - 1),
          run := Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - c) } = c := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd ⟨htopn, hlow⟩ hn
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
        fun hx => hthird (hpr i hx), ?_⟩
      · intro hx hl'
        have hxt : x ≠ stk st.s (st.s.depth.val - 1) := by
          intro e; rw [e] at hl'; omega
        have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        rw [hrel, hjob]
        simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
        omega
      · intro hx hd
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, ((hbl q).mp hq).1⟩)
          (fun p1 q hp1 hq hle => (hbl p1).mpr ⟨hp1, by have := ((hbl q).mp hq).2; omega⟩)
          ?_ ?_ hblk
        · intro p1 hp1 _
          have ht1 : topEntry st.s p1 := ⟨hp1.1, hall p1 hp1⟩
          have := hal p1 ht1
          rw [hκ', hκ]; unfold bv; dsimp only
          rw [hld, hstk]
          unfold deduct
          simp only [ht1, ↓reduceIte]
          omega
        · rw [hκ']; unfold bv at hle0; omega
  | svc hne hk0 c hd hrun hre hal =>
    have htopn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
    have hjt : job st.s (stk st.s (st.s.depth.val - 1)) = 1 := (w.run_iff _ htopn).mp hrun
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · have hnb : ∀ p, blocking cfg i st.s p → ¬ topEntry st.s p := by
        rintro p ⟨_, _, hp⟩ ⟨_, hd0⟩
        rw [hd0] at hp; omega
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
      · intro hx hl'
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        by_cases hxt : x = stk st.s (st.s.depth.val - 1)
        · subst hxt
          simp only [Function.update_self, hjt, ↓reduceIte]
          omega
        · have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
          simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
          omega
      · intro hx hd'
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · have hκ' : ksLow cfg i { st with
            allow := deduct st.s st.allow c,
            ks := c, kp := stk st.s (st.s.depth.val - 1),
            re := Function.update st.re (stk st.s (st.s.depth.val - 1)) (st.re (stk st.s (st.s.depth.val - 1)) - c) } = 0 :=
          ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
        unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, hq⟩) (fun p0 _ hp0 _ _ => hp0)
          ?_ ?_ hblk
        · intro p0 hp0 _
          rw [hκ']; unfold bv; dsimp only
          unfold deduct
          simp only [hnb p0 hp0, ↓reduceIte]
          omega
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hc0 := hal p0 ⟨hbp0.1, hall p0 hbp0⟩
      have hκ' : ksLow cfg i { st with
          allow := deduct st.s st.allow c,
          ks := c, kp := stk st.s (st.s.depth.val - 1),
          re := Function.update st.re (stk st.s (st.s.depth.val - 1)) (st.re (stk st.s (st.s.depth.val - 1)) - c) } = c := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd ⟨htopn, hlow⟩ hn
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
      · intro hx hl'
        have hxt : x ≠ stk st.s (st.s.depth.val - 1) := by
          intro e; rw [e] at hl'; omega
        have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
        omega
      · intro hx hd'
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, hq⟩) (fun p1 _ hp1 _ _ => hp1)
          ?_ ?_ hblk
        · intro p1 hp1 _
          have ht1 : topEntry st.s p1 := ⟨hp1.1, hall p1 hp1⟩
          have := hal p1 ht1
          rw [hκ', hκ]; unfold bv; dsimp only
          unfold deduct
          simp only [ht1, ↓reduceIte]
          omega
        · rw [hκ']; unfold bv at hle0; omega
  | bevent hne hk0 c hd hrun hrb hc =>
    have htopn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
    have hjt : job st.s (stk st.s (st.s.depth.val - 1)) = 1 := (w.run_iff _ htopn).mp hrun
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
      · intro hx hl'
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        by_cases hxt : x = stk st.s (st.s.depth.val - 1)
        · subst hxt
          simp only [Function.update_self, hjt, ↓reduceIte]
          have := mul_pred_add (K := P.Kt) hrb hc
          omega
        · have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
          simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
          omega
      · intro hx hd'
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · have hκ' : ksLow cfg i { st with
            ks := c, kp := stk st.s (st.s.depth.val - 1),
            rb := Function.update st.rb (stk st.s (st.s.depth.val - 1)) (st.rb (stk st.s (st.s.depth.val - 1)) - 1) } = 0 :=
          ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
        unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, hq⟩) (fun p0 _ hp0 _ _ => hp0)
          ?_ ?_ hblk
        · intro p0 hp0 _
          have hne' : stk st.s (ldep st.s p0) ≠ stk st.s (st.s.depth.val - 1) := by
            intro e; have := hp0.2.2; rw [e] at this; omega
          rw [hκ']; unfold bv; dsimp only
          rw [Function.update_of_ne hne']
          omega
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hκ' : ksLow cfg i { st with
          ks := c, kp := stk st.s (st.s.depth.val - 1),
          rb := Function.update st.rb (stk st.s (st.s.depth.val - 1)) (st.rb (stk st.s (st.s.depth.val - 1)) - 1) } = c := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd ⟨htopn, hlow⟩ hn
      have hpay := mul_pred_add' (K := P.Kt) hrb hc
      refine fin β (Or.inl rfl) ⟨hs0,
        Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi, hthird, ?_⟩
      · intro hx hl'
        have hxt : x ≠ stk st.s (st.s.depth.val - 1) := by
          intro e; rw [e] at hl'; omega
        have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
        have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
        unfold wkJ
        rw [hk1]
        unfold cred remJ ksOf
        dsimp only
        simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
        omega
      · intro hx hd'
        unfold wkS ksOf
        dsimp only
        simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
        omega
      · unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, hq⟩) (fun p1 _ hp1 _ _ => hp1)
          ?_ ?_ hblk
        · intro p1 hp1 _
          rw [hκ', hκ]; unfold bv; dsimp only
          rw [hall p1 hp1]
          simp only [Function.update_self]
          omega
        · have h1 := hall p0 hbp0
          rw [hκ']; unfold bv at hle0; rw [h1] at hle0; omega
  | idle hne hk0 hj hd =>
    exfalso
    obtain ⟨k, hk, hntk⟩ := hjg
    have := (owed_block w hprio hk hntk (Or.inl hd)).1
    omega
  | exec hne hk0 hj hd hr hal =>
    have htopn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - 1)) k
        ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s (st.s.depth.val - 1)
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    have hκ' : ksLow cfg i { st with
        now := st.now + 1,
        run := Function.update st.run (stk st.s (st.s.depth.val - 1)) (st.run (stk st.s (st.s.depth.val - 1)) - 1),
        allow := deduct st.s st.allow 1 } = 0 := ksLow_zero hk0
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · refine fin β (Or.inl rfl) ⟨by dsimp only; omega, ?_, ?_, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
          (Or.inl ⟨⟨stk st.s (st.s.depth.val - 1), Finset.mem_range.mpr (by omega), ?_⟩, Nat.le_refl _⟩)) δ) hphi
        · intro hx hl'
          unfold wkJ cred remJ ksOf
          dsimp only
          by_cases hxt : x = stk st.s (st.s.depth.val - 1)
          · subst hxt; simp only [Function.update_self]; omega
          · simp only [Function.update_of_ne hxt]; omega
        · intro hx hd'
          unfold wkS ksOf
          dsimp only
          omega
        · unfold wkOf
          simp only [htopn, ite_true, hlv]
          unfold wkJ cred remJ ksOf
          dsimp only
          simp only [Function.update_self]
          omega
      · dsimp only
        intro hx
        exact hthird (Nat.lt_of_lt_of_le hx (hle i))
      · unfold Blk
        refine Blkf.keep (bl := blocking cfg i st.s) (fun q hq => ⟨q, Nat.le_refl _, hq⟩) (fun p0 _ hp0 _ _ => hp0)
          ?_ ?_ hblk
        · intro p0 hp0 _
          have hnt : ¬ topEntry st.s p0 := by
            rintro ⟨_, hd0⟩
            have := hp0.2.2
            rw [hd0] at this
            omega
          rw [hκ', hκ]; unfold bv; dsimp only
          unfold deduct
          simp only [hnt, ↓reduceIte]
          omega
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hpos0 : 0 < st.allow p0 := hal p0 ⟨hbp0.1, hall p0 hbp0⟩
      refine fin (β - 1) (Or.inr (Or.inr trivial)) ⟨by dsimp only; omega, ?_, ?_, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
          (Or.inr (by unfold bv at hle0; omega))) δ) hphi
        · intro hx hl'
          unfold wkJ cred remJ ksOf
          dsimp only
          by_cases hxt : x = stk st.s (st.s.depth.val - 1)
          · subst hxt; simp only [Function.update_self]; omega
          · simp only [Function.update_of_ne hxt]; omega
        · intro hx hd'
          unfold wkS ksOf
          dsimp only
          omega
      · dsimp only
        intro hx
        exact hthird (Nat.lt_of_lt_of_le hx (hle i))
      · unfold Blk
        refine Blkf.trans (bl := blocking cfg i st.s) (δ := 1) (fun q hq => ⟨q, Nat.le_refl _, hq⟩)
          (fun p1 _ hp1 _ _ => hp1) ?_ ?_ hblk
        · intro p1 hp1 _
          have ht1 : topEntry st.s p1 := ⟨hp1.1, hall p1 hp1⟩
          have := hal p1 ht1
          rw [hκ', hκ]; unfold bv; dsimp only
          unfold deduct
          simp only [ht1, ↓reduceIte]
          omega
        · rw [hκ']; unfold bv at hle0; omega
  | finish hne hk0 hj ov c r s' hd hr0 hr hov hc hal hs =>
    obtain ⟨h1, h2, h3, hrel, hjob, hstk, hdep, hlr, hld, hn, hpop, hkeep, hcl⟩ :=
      finish_top_views hs
    have hjt : job st.s (stk st.s (st.s.depth.val - 1)) = 1 := (w.run_iff _ h3).mp hr0
    have hle : ∀ k, st.pend k + (Function.update st.run (stk st.s (st.s.depth.val - 1)) 0) k ≤ st.pend k + st.run k := by
      intro k
      by_cases hkt : k = stk st.s (st.s.depth.val - 1)
      · subst hkt; simp only [Function.update_self]; omega
      · rw [Function.update_of_ne hkt]
    have hbelow : ∀ p, p < s'.lock_len.val → ldep st.s p < st.s.depth.val - 1 := by
      intro p hp
      rcases hkeep with h0 | hne'
      · omega
      · have m := w.ldep_mono p (s'.lock_len.val - 1) (by omega) (by omega)
        have l := w.ldep_lt (s'.lock_len.val - 1) (by omega)
        omega
    have hbl : ∀ q, blocking cfg i s' q ↔ (blocking cfg i st.s q ∧ q < s'.lock_len.val) := by
      intro q
      unfold blocking
      rw [hlr, hld, hstk]
      constructor
      · rintro ⟨hq, hcq, hp⟩; exact ⟨⟨by omega, hcq, hp⟩, hq⟩
      · rintro ⟨⟨_, hcq, hp⟩, hq⟩; exact ⟨hq, hcq, hp⟩
    have hκ : ksLow cfg i st = 0 := ksLow_zero hk0
    have hcK : c ≤ st.rb (stk st.s (st.s.depth.val - 1)) * P.Kt + P.Kc + ovx P (stk st.s (st.s.depth.val - 1)) := by
      cases ov with
      | false => simp only [Bool.false_eq_true, ite_false] at hc; omega
      | true =>
        simp only [ite_true] at hc
        obtain ⟨hst, hrb⟩ := hov rfl
        have h1 : P.Kt ≤ st.rb (stk st.s (st.s.depth.val - 1)) * P.Kt := Nat.le_mul_of_pos_left _ hrb
        unfold ovx
        rw [hst]
        simp only [ite_true]
        omega
    by_cases hlv : prio cfg i ≤ prio cfg (stk st.s (st.s.depth.val - 1))
    · have hκ' : ksLow cfg i { st with
          s := s', now := st.now + 1,
          run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0,
          ks := c, kp := stk st.s (st.s.depth.val - 1) } = 0 :=
        ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
      refine fin β (Or.inl rfl) ⟨by dsimp only; omega, ?_, ?_, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
          (Or.inl ⟨⟨stk st.s (st.s.depth.val - 1), Finset.mem_range.mpr (by omega), ?_⟩, Nat.le_refl _⟩)) δ) hphi
        · intro hx hl'
          have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
          unfold wkJ
          rw [hk1]
          unfold cred remJ ksOf
          dsimp only
          rw [hrel, hjob]
          by_cases hxt : x = stk st.s (st.s.depth.val - 1)
          · subst hxt
            simp only [Function.update_self, hjt, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
            omega
          · have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
            simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
            omega
        · intro hx hd'
          unfold wkS ksOf
          dsimp only
          simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
          omega
        · have hk1 : ksOf st (stk st.s (st.s.depth.val - 1)) = 0 := ksOf_zero hk0 _
          unfold wkOf
          simp only [h3, ite_true, hlv]
          unfold wkJ
          rw [hk1]
          unfold cred remJ ksOf
          dsimp only
          rw [hrel, hjob]
          simp only [Function.update_self, hjt, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
          omega
      · dsimp only
        intro hx
        exact hthird (Nat.lt_of_lt_of_le hx (hle i))
      · unfold Blk
        refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, ((hbl q).mp hq).1⟩)
          (fun p0 q hp0 hq hle' => (hbl p0).mpr ⟨hp0, by have := ((hbl q).mp hq).2; omega⟩)
          ?_ ?_ hblk
        · intro p0 hp0 _
          rw [hκ', hκ]; unfold bv; dsimp only
          rw [hld, hstk]
        · rw [hκ']; omega
    · have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by omega
      obtain ⟨k, hk, hntk⟩ := hjg
      obtain ⟨_, ⟨pb, hpb⟩, hall⟩ := owed_block w hprio hk hntk (Or.inr hlow)
      obtain ⟨p0, hbp0, hmin, hle0⟩ := hblk.2 pb hpb
      have hc0 := hal p0 ⟨hbp0.1, hall p0 hbp0⟩
      have hκ' : ksLow cfg i { st with
          s := s', now := st.now + 1,
          run := Function.update st.run (stk st.s (st.s.depth.val - 1)) 0,
          ks := c, kp := stk st.s (st.s.depth.val - 1) } = c := by
        unfold ksLow; split
        · rfl
        · rename_i hn; exact absurd ⟨h3, hlow⟩ hn
      have hnone : ∀ q, ¬ blocking cfg i s' q := by
        intro q hq
        obtain ⟨hbq, hqn⟩ := (hbl q).mp hq
        have := hall q hbq
        have := hbelow q hqn
        omega
      refine fin (β - 1) (Or.inr (Or.inr trivial)) ⟨by dsimp only; omega, ?_, ?_, ?_⟩
      · dsimp only
        refine Nat.le_trans (Nat.add_le_add_right (Phi.tick hs0 (fun x _ => wkOf_le ?_ ?_)
          (Or.inr (by unfold bv at hle0; omega))) δ) hphi
        · intro hx hl'
          have hxt : x ≠ stk st.s (st.s.depth.val - 1) := by
            intro e; rw [e] at hl'; omega
          have hne' : ¬ (stk st.s (st.s.depth.val - 1) = x) := fun e => hxt e.symm
          have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
          unfold wkJ
          rw [hk1]
          unfold cred remJ ksOf
          dsimp only
          rw [hrel, hjob]
          simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
          omega
        · intro hx hd'
          unfold wkS ksOf
          dsimp only
          simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
          omega
      · dsimp only
        intro hx
        exact hthird (Nat.lt_of_lt_of_le hx (hle i))
      · unfold Blk
        refine Blkf.trans (δ := 1) (fun q hq => absurd hq (hnone q))
          (fun _ q _ hq _ => absurd hq (hnone q)) (fun p1 _ hp1 => absurd hp1 (hnone p1)) ?_ hblk
        rw [hκ']; unfold bv at hle0; omega

theorem DTr.step {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL} {t : Nat}
    (h : DTr cfg P st st' t) (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t) :
    Step cfg P st st' := by
  cases h with
  | dispatch t c s' hk he hc hs => exact Step.dispatch st t c s' hk he hmax hc hs

theorem DTr.elig {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL} {t : Nat}
    (h : DTr cfg P st st' t) : Elig cfg st.s t := by
  cases h with
  | dispatch t c s' hk he hc hs => exact he

/-! ## The debt and the window -/

theorem SD.weaken {cfg : logic.Config NT NR NP} {P : Params} {R i δ δ' β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : SD cfg P R i dead δ β st) (hle : δ' ≤ δ) :
    SD cfg P R i dead δ' β st := by
  obtain ⟨s0, a, b, c, d⟩ := h
  exact ⟨s0, a, by omega, c, d⟩

theorem SD.lwin {cfg : logic.Config NT NR NP} {P : Params} {R i δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : SD cfg P R i dead δ β st) : LWin cfg P R i dead β st := by
  obtain ⟨s0, a, b, c, d⟩ := h
  exact Or.inr ⟨s0, a, by omega, c, d⟩

theorem SD.linv {cfg : logic.Config NT NR NP} {P : Params} {R i δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : SD cfg P R i dead δ β st) : LInv cfg P R i dead st :=
  h.lwin.inv

theorem LWin.sd {cfg : logic.Config NT NR NP} {P : Params} {R i β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : LWin cfg P R i dead β st) (hq : ¬ Quiet cfg i st) :
    SD cfg P R i dead 0 β st := by
  rcases h with h | ⟨s0, a, b, c, d⟩
  · exact absurd h hq
  · exact ⟨s0, a, by omega, c, d⟩

theorem LInv.sd {cfg : logic.Config NT NR NP} {P : Params} {R i : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : LInv cfg P R i dead st) (hq : ¬ Quiet cfg i st) :
    ∃ β, SD cfg P R i dead 0 β st := by
  rcases h with h | ⟨s0, β, a, b, c, d⟩
  · exact absurd h hq
  · exact ⟨β, s0, a, by omega, c, d⟩

/-- Work taken off one account, the rest no larger. -/
theorem Phi.pay {T cost : Nat → Nat} {R : Nat} {A : Finset Nat} {s0 β now : Nat}
    {last : Nat → Option Nat} {wk wk' : Nat → Nat} {t d : Nat} (ht : t ∈ A)
    (hle : ∀ k ∈ A, wk' k ≤ wk k) (hd : wk' t + d ≤ wk t) :
    Phi T cost R A s0 β now last wk' + d ≤ Phi T cost R A s0 β now last wk := by
  have h1 : ∑ k ∈ A, (term T cost R s0 now last wk' k + if k = t then d else 0)
      ≤ ∑ k ∈ A, term T cost R s0 now last wk k := by
    apply Finset.sum_le_sum
    intro k hk
    unfold term
    by_cases hkt : k = t
    · subst hkt; simp only [ite_true]; omega
    · simp only [hkt, ite_false]; have := hle k hk; omega
  rw [Finset.sum_add_distrib, Finset.sum_ite_eq' A t] at h1
  simp only [ht, ite_true] at h1
  unfold Phi
  omega

/-- Work put on one account, the rest no larger. -/
theorem Phi.owe {T cost : Nat → Nat} {R : Nat} {A : Finset Nat} {s0 β now : Nat}
    {last : Nat → Option Nat} {wk wk' : Nat → Nat} {t d : Nat} (ht : t ∈ A)
    (hle : ∀ k ∈ A, k ≠ t → wk' k ≤ wk k) (hd : wk' t ≤ wk t + d) :
    Phi T cost R A s0 β now last wk' ≤ Phi T cost R A s0 β now last wk + d := by
  have h1 : ∑ k ∈ A, term T cost R s0 now last wk' k
      ≤ ∑ k ∈ A, (term T cost R s0 now last wk k + if k = t then d else 0) := by
    apply Finset.sum_le_sum
    intro k hk
    unfold term
    by_cases hkt : k = t
    · subst hkt; simp only [ite_true]; omega
    · simp only [hkt, ite_false]; have := hle k hk hkt; omega
  rw [Finset.sum_add_distrib, Finset.sum_ite_eq' A t] at h1
  simp only [ht, ite_true] at h1
  unfold Phi
  omega

/-- **A dropped Release leaves its dispatch behind.** When a response
drops a pending Release of a Task of the level, the work owed falls by at
least `Ojob`, which holds one dispatch: the window stays open with `Kd`
more kept back. -/
theorem clr_gain {cfg : logic.Config NT NR NP} {P : Params} {i R δ β D : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {t : U8} {s' : logic.sched.Sched NT NR NL}
    (hs : logic.sched.Sched.clear_release st.s cfg t = ok s') (hr : rel st.s t.val = 1)
    (hlv : prio cfg i ≤ prio cfg t.val) (hD : D ≤ P.Kd + P.Kt + P.EP t.val)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead (δ + D) β { st with s := s', pend := Function.update st.pend t.val 0 } := by
  obtain ⟨ht, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := clear_release_views hs
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hle : ∀ k, (Function.update st.pend t.val 0) k + st.run k ≤ st.pend k + st.run k := by
    intro k
    by_cases hkt : k = t.val
    · subst hkt; simp only [Function.update_self]; omega
    · rw [Function.update_of_ne hkt]
  have hbl : ∀ q, blocking cfg i s' q ↔ blocking cfg i st.s q := by
    intro q; unfold blocking; rw [hll, hlr, hld, hstk]
  have hκ' : ksLow cfg i { st with
      s := s', pend := Function.update st.pend t.val 0 } = ksLow cfg i st := rfl
  have hwk : ∀ x ∈ Finset.range (NT.val + P.NQ),
      wkOf cfg P i dead { st with s := s', pend := Function.update st.pend t.val 0 } x
        ≤ wkOf cfg P i dead st x := by
    intro x _
    refine wkOf_le ?_ ?_
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      rw [hrl, hjob]
      by_cases hxt : x = t.val
      · subst hxt
        simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega]
        omega
      · simp only [Function.update_of_ne hxt, hxt, ↓reduceIte]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
  have hpay : wkOf cfg P i dead { st with s := s', pend := Function.update st.pend t.val 0 } t.val
      + D ≤ wkOf cfg P i dead st t.val := by
    unfold wkOf
    simp only [ht, ite_true, hlv]
    unfold wkJ cred remJ ksOf Ojob
    dsimp only
    rw [hrl, hjob]
    simp only [Function.update_self, ↓reduceIte, show ¬ ((0 : Nat) = 1) by omega, hr]
    omega
  have hp := Phi.pay (T := perOf cfg P) (cost := costOf cfg P i dead) (R := R) (s0 := s0) (β := β)
    (now := st.now) (last := lastOf st) (Finset.mem_range.mpr (by omega)) hwk hpay
  refine ⟨s0, hs0, ?_, ?_, ?_⟩
  · refine Nat.le_trans ?_ hphi
    rw [← Nat.add_assoc, Nat.add_right_comm]
    exact Nat.add_le_add_right hp δ
  · dsimp only
    intro hx
    exact hthird (Nat.lt_of_lt_of_le hx (hle i))
  · unfold Blk
    refine Blkf.keep (fun q hq => ⟨q, Nat.le_refl _, (hbl q).mp hq⟩)
      (fun p0 _ hp0 _ _ => (hbl p0).mpr hp0) ?_ ?_ hblk
    · intro p0 hp0 _
      rw [hκ']; unfold bv; dsimp only
      rw [hld, hstk]
    · rw [hκ']; exact hblk.1

/-- **A Job in progress gives up part of what it may still take for its
Endpoint operations.** The work owed on its account falls by what it gives
up: for a Task of the level the window stays open with that much more
kept back (`D`); for any Task the window is kept (`D = 0`). -/
theorem sec_gain {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {t v D : Nat} (ht : t < NT.val) (hv : v + D ≤ st.re t)
    (hD : D = 0 ∨ (job st.s t = 1 ∧ prio cfg i ≤ prio cfg t))
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead (δ + D) β { st with re := Function.update st.re t v } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hwk : ∀ x ∈ Finset.range (NT.val + P.NQ),
      wkOf cfg P i dead { st with re := Function.update st.re t v } x
        ≤ wkOf cfg P i dead st x := by
    intro x _
    refine wkOf_le ?_ ?_
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      by_cases hxt : x = t
      · subst hxt
        simp only [Function.update_self]
        by_cases hj : job st.s x = 1
        · simp only [hj, ↓reduceIte]; omega
        · simp only [hj, ↓reduceIte]; omega
      · simp only [Function.update_of_ne hxt]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
  have hpay : wkOf cfg P i dead { st with re := Function.update st.re t v } t + D
      ≤ wkOf cfg P i dead st t := by
    rcases hD with h0 | ⟨hj, hlv⟩
    · have := hwk t (Finset.mem_range.mpr (by omega))
      omega
    · unfold wkOf
      simp only [ht, ite_true, hlv]
      unfold wkJ cred remJ ksOf
      dsimp only
      simp only [Function.update_self, hj, ↓reduceIte]
      omega
  have hp := Phi.pay (T := perOf cfg P) (cost := costOf cfg P i dead) (R := R) (s0 := s0) (β := β)
    (now := st.now) (last := lastOf st) (Finset.mem_range.mpr (by omega)) hwk hpay
  refine ⟨s0, hs0, ?_, hthird, hblk⟩
  refine Nat.le_trans ?_ hphi
  rw [← Nat.add_assoc, Nat.add_right_comm]
  exact Nat.add_le_add_right hp δ

/-- **A Job in progress gives up part of its execution allowance**:
`sec_gain` for that allowance. -/
theorem sav_gain {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {t v D : Nat} (ht : t < NT.val) (hv : v + D ≤ st.run t)
    (hD : D = 0 ∨ (job st.s t = 1 ∧ prio cfg i ≤ prio cfg t))
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead (δ + D) β { st with run := Function.update st.run t v } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hle : ∀ k, st.pend k + (Function.update st.run t v) k ≤ st.pend k + st.run k := by
    intro k
    by_cases hkt : k = t
    · subst hkt; simp only [Function.update_self]; omega
    · rw [Function.update_of_ne hkt]
  have hwk : ∀ x ∈ Finset.range (NT.val + P.NQ),
      wkOf cfg P i dead { st with run := Function.update st.run t v } x
        ≤ wkOf cfg P i dead st x := by
    intro x _
    refine wkOf_le ?_ ?_
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      by_cases hxt : x = t
      · subst hxt
        simp only [Function.update_self]
        by_cases hj : job st.s x = 1
        · simp only [hj, ↓reduceIte]; omega
        · simp only [hj, ↓reduceIte]; omega
      · simp only [Function.update_of_ne hxt]
        omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      omega
  have hpay : wkOf cfg P i dead { st with run := Function.update st.run t v } t + D
      ≤ wkOf cfg P i dead st t := by
    rcases hD with h0 | ⟨hj, hlv⟩
    · have := hwk t (Finset.mem_range.mpr (by omega))
      omega
    · unfold wkOf
      simp only [ht, ite_true, hlv]
      unfold wkJ cred remJ ksOf
      dsimp only
      simp only [Function.update_self, hj, ↓reduceIte]
      omega
  have hp := Phi.pay (T := perOf cfg P) (cost := costOf cfg P i dead) (R := R) (s0 := s0) (β := β)
    (now := st.now) (last := lastOf st) (Finset.mem_range.mpr (by omega)) hwk hpay
  refine ⟨s0, hs0, ?_, fun hx => hthird (Nat.lt_of_lt_of_le hx (hle i)), hblk⟩
  refine Nat.le_trans ?_ hphi
  rw [← Nat.add_assoc, Nat.add_right_comm]
  exact Nat.add_le_add_right hp δ

/-- **The stale stub of a Task of the level.** Its Kernel section, at most
`Kd`, is paid from what the dropped Release left. -/
theorem stale_lvl {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {t c : Nat} (hk : st.ks = 0) (ht : t < NT.val)
    (hlv : prio cfg i ≤ prio cfg t) (hc : c ≤ P.Kd) (hd : P.Kd ≤ δ)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead (δ - P.Kd) β { st with ks := c, kp := t } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hwk : ∀ x ∈ Finset.range (NT.val + P.NQ), x ≠ t →
      wkOf cfg P i dead { st with ks := c, kp := t } x ≤ wkOf cfg P i dead st x := by
    intro x _ hxt
    have hne' : ¬ (t = x) := fun e => hxt e.symm
    refine wkOf_le ?_ ?_
    · intro hx hl'
      unfold wkJ cred remJ ksOf
      dsimp only
      simp only [hne', ↓reduceIte]
      omega
    · intro hx hd'
      unfold wkS ksOf
      dsimp only
      simp only [hne', ↓reduceIte]
      omega
  have hown : wkOf cfg P i dead { st with ks := c, kp := t } t ≤ wkOf cfg P i dead st t + c := by
    unfold wkOf
    simp only [ht, ite_true, hlv]
    unfold wkJ cred remJ ksOf
    dsimp only
    simp only [↓reduceIte]
    omega
  have hp := Phi.owe (T := perOf cfg P) (cost := costOf cfg P i dead) (R := R) (s0 := s0) (β := β)
    (now := st.now) (last := lastOf st) (Finset.mem_range.mpr (by omega)) hwk hown
  have hκ : ksLow cfg i st = 0 := ksLow_zero hk
  have hκ' : ksLow cfg i { st with ks := c, kp := t } = 0 :=
    ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
  refine ⟨s0, hs0, ?_, hthird, ?_⟩
  · have h2 : Phi (perOf cfg P) (costOf cfg P i dead) R (Finset.range (NT.val + P.NQ)) s0 β st.now
        (lastOf st) (wkOf cfg P i dead { st with ks := c, kp := t }) + (δ - P.Kd) ≤ R := by
      omega
    exact h2
  · unfold Blk
    refine Blkf.keep (bl := blocking cfg i st.s) (fun q hq => ⟨q, Nat.le_refl _, hq⟩)
      (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
    · intro p0 _ _
      rw [hκ', hκ]; unfold bv; dsimp only; omega
    · rw [hκ']; omega

/-- A stub's section of no length, or on the account of a Task below the
level, leaves the level quiet. -/
theorem stale_quiet {cfg : logic.Config NT NR NP} {i : Nat} {st : St NT NR NL} {t c : Nat}
    (hq : Quiet cfg i st) (h : c = 0 ∨ (t < NT.val ∧ prio cfg t < prio cfg i)) :
    Quiet cfg i { st with ks := c, kp := t } := by
  refine ⟨hq.1, ?_⟩
  rcases h with h | h
  · exact Or.inl h
  · exact Or.inr h

/-- **The stale stub of a Task below the level.** With the allowance `β`
at least the section, the section is taken from it: no lock entry blocks
the level, since the interrupt controller could take the stub's vector. -/
theorem stale_low {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (w : Wf cfg P st) {t c : Nat} (ht : t < NT.val)
    (hlow : prio cfg t < prio cfg i) (htk : Tk cfg (prio cfg t) st.s) (hc : c ≤ β)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead δ β { st with ks := c, kp := t } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  refine ⟨s0, hs0,
    Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
    hthird, ?_⟩
  · intro hx hl
    have hxt : ¬ (t = x) := by
      intro e
      rw [← e] at hl
      omega
    unfold wkJ cred remJ ksOf
    dsimp only
    simp only [hxt, ↓reduceIte]
    omega
  · intro hx hd
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (t = x) by omega, ↓reduceIte]
    omega
  · have hnb : ∀ q, ¬ blocking cfg i st.s q := by
      intro q hq
      have := w.ceil_is.1 q hq.1
      have := hq.2.1
      have := htk.1
      omega
    unfold Blk Blkf
    refine ⟨?_, fun p hp => absurd hp (hnb p)⟩
    unfold ksLow
    split <;> (try dsimp only) <;> omega

/-- **A stub's core that pends its own vector again over an owed unwind,
its Task in the level.** Its section, at most `Kd`, is work of the Task's
pending Release: the Release's execution allowance falls by `Kd`. -/
theorem rdrop_lvl {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} {t c : Nat} (hk : st.ks = 0) (ht : t < NT.val)
    (hlv : prio cfg i ≤ prio cfg t) (hc : c ≤ P.Kd) (hpd : P.Kd ≤ st.pend t)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead δ β
      { st with pend := Function.update st.pend t (st.pend t - P.Kd), ks := c, kp := t } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hκ : ksLow cfg i st = 0 := ksLow_zero hk
  have hκ' : ksLow cfg i
      { st with pend := Function.update st.pend t (st.pend t - P.Kd), ks := c, kp := t } = 0 :=
    ksLow_of_not_low (fun h => by have := h.2; dsimp only at this; omega)
  refine ⟨s0, hs0,
    Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
    ?_, ?_⟩
  · intro hx hl
    unfold wkJ cred remJ ksOf
    dsimp only
    by_cases hxt : x = t
    · subst hxt
      simp only [Function.update_self, ↓reduceIte, hk]
      omega
    · have hne' : ¬ (t = x) := fun e => hxt e.symm
      simp only [Function.update_of_ne hxt, hne', ↓reduceIte]
      omega
  · intro hx hd
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (t = x) by omega, ↓reduceIte]
    omega
  · intro hx
    dsimp only at hx
    refine hthird ?_
    by_cases e : i = t
    · rw [e, Function.update_self] at hx
      rw [e]; omega
    · rw [Function.update_of_ne e] at hx
      exact hx
  · unfold Blk
    refine Blkf.keep (bl := blocking cfg i st.s) (fun q hq => ⟨q, Nat.le_refl _, hq⟩)
      (fun p0 _ hp0 _ _ => hp0) ?_ ?_ hblk
    · intro p0 _ _
      rw [hκ', hκ]; unfold bv; dsimp only; omega
    · rw [hκ']; omega

/-- The same, the stub's Task below the level: the section is taken from
the blocking allowance, as the stale stub's is (`stale_low`). -/
theorem rdrop_low {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (w : Wf cfg P st) {t c v : Nat} (ht : t < NT.val)
    (hlow : prio cfg t < prio cfg i) (htk : Tk cfg (prio cfg t) st.s) (hc : c ≤ β)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead δ β { st with pend := Function.update st.pend t v, ks := c, kp := t } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hit : i ≠ t := by intro e; rw [e] at hlow; omega
  refine ⟨s0, hs0,
    Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
    ?_, ?_⟩
  · intro hx hl
    have hxt : ¬ (t = x) := by
      intro e
      rw [← e] at hl
      omega
    have hxt' : x ≠ t := fun e => hxt e.symm
    unfold wkJ cred remJ ksOf
    dsimp only
    simp only [hxt, ↓reduceIte, Function.update_of_ne hxt']
    omega
  · intro hx hd
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (t = x) by omega, ↓reduceIte]
    omega
  · intro hx
    dsimp only at hx
    rw [Function.update_of_ne hit] at hx
    exact hthird hx
  · have hnb : ∀ q, ¬ blocking cfg i st.s q := by
      intro q hq
      have := w.ceil_is.1 q hq.1
      have := hq.2.1
      have := htk.1
      omega
    unfold Blk Blkf
    refine ⟨?_, fun p hp => absurd hp (hnb p)⟩
    unfold ksLow
    split <;> (try dsimp only) <;> omega

theorem rdrop_quiet {cfg : logic.Config NT NR NP} {i : Nat} {st : St NT NR NL} {t c v : Nat}
    (hq : Quiet cfg i st) (hv : v ≤ st.pend t) (h : t < NT.val ∧ prio cfg t < prio cfg i) :
    Quiet cfg i { st with pend := Function.update st.pend t v, ks := c, kp := t } := by
  refine ⟨fun k hk => ?_, Or.inr h⟩
  have := hq.1 k hk
  dsimp only
  by_cases e : k = t
  · rw [e, Function.update_self]; rw [e] at this; omega
  · rw [Function.update_of_ne e]; exact this

/-- The late dispatch of a Task below the level while a vector of the
level is owed (`level_ldisp_low` with the debt carried). -/
theorem sd_ldisp_low {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat}
    {dead : Nat → Bool} {st : St NT NR NL} (w : Wf cfg P st)
    (t : U8) (c : Nat) {s' : logic.sched.Sched NT NR NL}
    (hk0 : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
    (hs : logic.sched.Sched.start st.s cfg t = ok s')
    (hlow : prio cfg t.val < prio cfg i) (hKd : P.Kd ≤ β)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead δ β
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 } := by
  obtain ⟨htn, hr1, hj0, hcl, htop⟩ := elig_views.mp he
  obtain ⟨_, _, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have hit : i ≠ t.val := by
    intro e
    rw [← e] at hlow
    omega
  refine ⟨s0, hs0,
    Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
    ?_, ?_⟩
  · intro hx hl
    have hxt : x ≠ t.val := by
      intro e
      rw [e] at hl
      omega
    have hk1 : ksOf st x = 0 := ksOf_zero hk0 x
    unfold wkJ
    rw [hk1]
    unfold cred remJ ksOf
    dsimp only
    rw [hrl, hjob]
    have hne' : ¬ (t.val = x) := fun e => hxt e.symm
    simp only [Function.update_of_ne hxt, hxt, hne', ↓reduceIte]
    omega
  · intro hx hd
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (t.val = x) by omega, ↓reduceIte]
    omega
  · dsimp only
    intro hx
    rw [Function.update_of_ne hit, Function.update_of_ne hit] at hx
    exact hthird hx
  · have hnb : ∀ q, ¬ blocking cfg i s' q := by
      intro q hq
      unfold blocking at hq
      rw [hll, hlr] at hq
      have := w.ceil_is.1 q hq.1
      omega
    unfold Blk Blkf
    refine ⟨?_, fun p hp => absurd hp (hnb p)⟩
    unfold ksLow
    split <;> (try dsimp only) <;> omega

/-- An instant, an event entry, a unit of a section or a response begins
no Kernel section on a Job's account. -/
theorem EvTr.src {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : EvTr cfg P st st') (h0 : 0 < st.ks → NT.val ≤ st.kp) :
    0 < st'.ks → NT.val ≤ st'.kp := by
  cases h with
  | jarrive t ht hsp => exact h0
  | earrive q hq hsp => exact h0
  | erel q t d c s' hq hk0 hw hrel hj hd1 hd2 hc hs => intro _; exact Nat.le_add_right _ _
  | eplain q c hq hk0 hw hc hdl => intro _; exact Nat.le_add_right _ _
  | edefer q t c s' hq hk0 hw hrel hc hr0 hs => intro _; exact Nat.le_add_right _ _
  | ktick hk0 hj => intro _; exact h0 hk0
  | kend r s' hs => exact h0
  | kkill p s' hp hs => exact h0
  | kclear t s' hs => exact h0

/-! ## The debt of a level -/

/-- A dispatch vector is owed an entry for a dropped Release only while
the Task has no Release pending. -/
def clip (owe : Nat → Bool) (s : logic.sched.Sched NT NR NL) : Nat → Bool :=
  fun u => owe u && decide (rel s u ≠ 1)

/-- What the level keeps back: one dispatch for each of its Tasks whose
vector is owed. -/
def debt (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) (owe : Nat → Bool) : Nat :=
  P.Kd * ((lvl cfg i).filter (fun u => owe u = true)).card

theorem debt_mono {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {owe owe' : Nat → Bool}
    (h : ∀ u, owe' u = true → owe u = true) : debt cfg P i owe' ≤ debt cfg P i owe := by
  unfold debt
  apply Nat.mul_le_mul_left
  apply Finset.card_le_card
  intro u hu
  rw [Finset.mem_filter] at hu ⊢
  exact ⟨hu.1, h u hu.2⟩

theorem clip_le (owe : Nat → Bool) (s : logic.sched.Sched NT NR NL) :
    ∀ u, clip owe s u = true → owe u = true := by
  intro u hu
  unfold clip at hu
  simp only [Bool.and_eq_true] at hu
  exact hu.1

theorem debt_pos {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {owe : Nat → Bool}
    (h : 0 < debt cfg P i owe) : ∃ u ∈ lvl cfg i, owe u = true := by
  unfold debt at h
  have hc : 0 < ((lvl cfg i).filter (fun u => owe u = true)).card := by
    by_contra hc
    have : ((lvl cfg i).filter (fun u => owe u = true)).card = 0 := by omega
    rw [this] at h
    omega
  obtain ⟨u, hu⟩ := Finset.card_pos.mp hc
  rw [Finset.mem_filter] at hu
  exact ⟨u, hu.1, hu.2⟩

theorem debt_out {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (b : Bool) (ht : t ∉ lvl cfg i) :
    debt cfg P i (Function.update owe t b) = debt cfg P i owe := by
  unfold debt
  congr 2
  apply Finset.filter_congr
  intro u hu
  have hut : u ≠ t := fun e => ht (e ▸ hu)
  rw [Function.update_of_ne hut]

theorem debt_set {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h0 : owe t = false) :
    debt cfg P i (Function.update owe t true) = debt cfg P i owe + P.Kd := by
  unfold debt
  have he : (lvl cfg i).filter (fun u => Function.update owe t true u = true)
      = insert t ((lvl cfg i).filter (fun u => owe u = true)) := by
    ext u
    simp only [Finset.mem_filter, Finset.mem_insert]
    by_cases hut : u = t
    · subst hut; simp [ht]
    · rw [Function.update_of_ne hut]; simp [hut]
  rw [he, Finset.card_insert_of_notMem (by simp [h0])]
  rw [Nat.mul_add, Nat.mul_one]

theorem debt_unset {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h1 : owe t = true) :
    debt cfg P i (Function.update owe t false) + P.Kd = debt cfg P i owe := by
  have h := debt_set (cfg := cfg) (P := P) (owe := Function.update owe t false) ht
    (by simp)
  rw [Function.update_idem] at h
  have he : Function.update owe t true = owe := by
    funext u
    by_cases hut : u = t
    · subst hut; simp [h1]
    · rw [Function.update_of_ne hut]
  rw [he] at h
  omega

/-- What the level keeps back beside the dispatches: one Budget event for
each of its Tasks whose dropped Release's allowance for it is unused. -/
def budg (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) (owe : Nat → Bool) : Nat :=
  P.Kt * ((lvl cfg i).filter (fun u => owe u = true)).card

theorem budg_mono {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {owe owe' : Nat → Bool}
    (h : ∀ u, owe' u = true → owe u = true) : budg cfg P i owe' ≤ budg cfg P i owe := by
  unfold budg
  apply Nat.mul_le_mul_left
  apply Finset.card_le_card
  intro u hu
  rw [Finset.mem_filter] at hu ⊢
  exact ⟨hu.1, h u hu.2⟩

theorem budg_pos {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {owe : Nat → Bool}
    (h : 0 < budg cfg P i owe) : ∃ u ∈ lvl cfg i, owe u = true := by
  unfold budg at h
  have hc : 0 < ((lvl cfg i).filter (fun u => owe u = true)).card := by
    by_contra hc
    have : ((lvl cfg i).filter (fun u => owe u = true)).card = 0 := by omega
    rw [this] at h
    omega
  obtain ⟨u, hu⟩ := Finset.card_pos.mp hc
  rw [Finset.mem_filter] at hu
  exact ⟨u, hu.1, hu.2⟩

theorem budg_out {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (b : Bool) (ht : t ∉ lvl cfg i) :
    budg cfg P i (Function.update owe t b) = budg cfg P i owe := by
  unfold budg
  congr 2
  apply Finset.filter_congr
  intro u hu
  have hut : u ≠ t := fun e => ht (e ▸ hu)
  rw [Function.update_of_ne hut]

theorem budg_set {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h0 : owe t = false) :
    budg cfg P i (Function.update owe t true) = budg cfg P i owe + P.Kt := by
  unfold budg
  have he : (lvl cfg i).filter (fun u => Function.update owe t true u = true)
      = insert t ((lvl cfg i).filter (fun u => owe u = true)) := by
    ext u
    simp only [Finset.mem_filter, Finset.mem_insert]
    by_cases hut : u = t
    · subst hut; simp [ht]
    · rw [Function.update_of_ne hut]; simp [hut]
  rw [he, Finset.card_insert_of_notMem (by simp [h0])]
  rw [Nat.mul_add, Nat.mul_one]

theorem budg_unset {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {owe : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h1 : owe t = true) :
    budg cfg P i (Function.update owe t false) + P.Kt = budg cfg P i owe := by
  have h := budg_set (cfg := cfg) (P := P) (owe := Function.update owe t false) ht
    (by simp)
  rw [Function.update_idem] at h
  have he : Function.update owe t true = owe := by
    funext u
    by_cases hut : u = t
    · subst hut; simp [h1]
    · rw [Function.update_of_ne hut]
  rw [he] at h
  omega

/-- The dispatch a dropped Release leaves for one timed re-pend of its
stub's vector: one where the Release's Endpoint allowance holds it. -/
def rk (P : Params) (t : Nat) : Nat := if P.Kd ≤ P.EP t then P.Kd else 0

/-- What the level keeps back for timed re-pends: one dispatch for each of
its Tasks whose dropped Release's allowance for one is unused and whose
Endpoint allowance holds a dispatch. -/
def repg (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) (rep : Nat → Bool) : Nat :=
  P.Kd * ((lvl cfg i).filter (fun u => rep u = true ∧ P.Kd ≤ P.EP u)).card

theorem repg_mono {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {rep rep' : Nat → Bool}
    (h : ∀ u, rep' u = true → rep u = true) : repg cfg P i rep' ≤ repg cfg P i rep := by
  unfold repg
  apply Nat.mul_le_mul_left
  apply Finset.card_le_card
  intro u hu
  rw [Finset.mem_filter] at hu ⊢
  exact ⟨hu.1, h u hu.2.1, hu.2.2⟩

theorem repg_pos {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {rep : Nat → Bool}
    (h : 0 < repg cfg P i rep) : ∃ u ∈ lvl cfg i, rep u = true := by
  unfold repg at h
  have hc : 0 < ((lvl cfg i).filter (fun u => rep u = true ∧ P.Kd ≤ P.EP u)).card := by
    by_contra hc
    have : ((lvl cfg i).filter (fun u => rep u = true ∧ P.Kd ≤ P.EP u)).card = 0 := by omega
    rw [this] at h
    omega
  obtain ⟨u, hu⟩ := Finset.card_pos.mp hc
  rw [Finset.mem_filter] at hu
  exact ⟨u, hu.1, hu.2.1⟩

theorem repg_out {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {rep : Nat → Bool}
    (b : Bool) (ht : t ∉ lvl cfg i) :
    repg cfg P i (Function.update rep t b) = repg cfg P i rep := by
  unfold repg
  congr 2
  apply Finset.filter_congr
  intro u hu
  have hut : u ≠ t := fun e => ht (e ▸ hu)
  rw [Function.update_of_ne hut]

theorem repg_set {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {rep : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h0 : rep t = false) :
    repg cfg P i (Function.update rep t true) = repg cfg P i rep + rk P t := by
  unfold repg rk
  by_cases hk : P.Kd ≤ P.EP t
  · have he : (lvl cfg i).filter (fun u => Function.update rep t true u = true ∧ P.Kd ≤ P.EP u)
        = insert t ((lvl cfg i).filter (fun u => rep u = true ∧ P.Kd ≤ P.EP u)) := by
      ext u
      simp only [Finset.mem_filter, Finset.mem_insert]
      by_cases hut : u = t
      · subst hut; simp [ht, hk]
      · rw [Function.update_of_ne hut]; simp [hut]
    rw [he, Finset.card_insert_of_notMem (by simp [h0]), if_pos hk]
    rw [Nat.mul_add, Nat.mul_one]
  · have he : (lvl cfg i).filter (fun u => Function.update rep t true u = true ∧ P.Kd ≤ P.EP u)
        = (lvl cfg i).filter (fun u => rep u = true ∧ P.Kd ≤ P.EP u) := by
      apply Finset.filter_congr
      intro u _
      by_cases hut : u = t
      · subst hut; simp [hk, h0]
      · rw [Function.update_of_ne hut]
    rw [he, if_neg hk, Nat.add_zero]

theorem repg_unset {cfg : logic.Config NT NR NP} {P : Params} {i t : Nat} {rep : Nat → Bool}
    (ht : t ∈ lvl cfg i) (h1 : rep t = true) (hk : P.Kd ≤ P.EP t) :
    repg cfg P i (Function.update rep t false) + P.Kd = repg cfg P i rep := by
  have h := repg_set (cfg := cfg) (P := P) (rep := Function.update rep t false) ht
    (by simp)
  rw [Function.update_idem] at h
  have he : Function.update rep t true = rep := by
    funext u
    by_cases hut : u = t
    · subst hut; simp [h1]
    · rw [Function.update_of_ne hut]
  rw [he] at h
  unfold rk at h
  rw [if_pos hk] at h
  omega

/-- The debt of a level: for each of its Tasks whose vector is owed, one
dispatch, one Budget event while the dropped Release's allowance for it is
unused, and one more dispatch while its allowance for a timed re-pend is
unused. -/
def dbt (cfg : logic.Config NT NR NP) (P : Params) (i : Nat) (owe bud rep : Nat → Bool) : Nat :=
  debt cfg P i owe + budg cfg P i bud + repg cfg P i rep

theorem dbt_clip {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} (owe bud rep : Nat → Bool)
    (s : logic.sched.Sched NT NR NL) :
    dbt cfg P i (clip owe s) (clip bud s) (clip rep s) ≤ dbt cfg P i owe bud rep :=
  Nat.add_le_add (Nat.add_le_add (debt_mono (clip_le owe s)) (budg_mono (clip_le bud s)))
    (repg_mono (clip_le rep s))

theorem dbt_pos {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {owe bud rep : Nat → Bool}
    (hb : ∀ u, bud u = true → owe u = true) (hr : ∀ u, rep u = true → owe u = true)
    (h : 0 < dbt cfg P i owe bud rep) :
    ∃ u ∈ lvl cfg i, owe u = true := by
  unfold dbt at h
  by_cases h1 : 0 < debt cfg P i owe
  · exact debt_pos h1
  · by_cases h2 : 0 < budg cfg P i bud
    · obtain ⟨u, hu, hbu⟩ := budg_pos h2
      exact ⟨u, hu, hb u hbu⟩
    · obtain ⟨u, hu, hru⟩ := repg_pos (cfg := cfg) (P := P) (i := i) (rep := rep) (by omega)
      exact ⟨u, hu, hr u hru⟩

/-- The level's window with its debt: the plain invariant where nothing is
owed, the window with the debt kept back where something is. -/
def LD (cfg : logic.Config NT NR NP) (P : Params) (R i : Nat) (dead : Nat → Bool) (d : Nat)
    (st : St NT NR NL) : Prop :=
  (d = 0 → LInv cfg P R i dead st) ∧ (0 < d → ∃ β, SD cfg P R i dead d β st)

theorem LD.of_sd {cfg : logic.Config NT NR NP} {P : Params} {R i d d' β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : SD cfg P R i dead d β st) (hle : d' ≤ d) : LD cfg P R i dead d' st :=
  ⟨fun _ => h.linv, fun _ => ⟨β, h.weaken hle⟩⟩

theorem LD.of_linv {cfg : logic.Config NT NR NP} {P : Params} {R i d' : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : LInv cfg P R i dead st) (h0 : d' = 0) : LD cfg P R i dead d' st :=
  ⟨fun _ => h, fun hp => by omega⟩

/-- What is left of a Kernel section in progress on a Job's account. -/
def lowk (st : St NT NR NL) : Nat := if st.kp < NT.val then st.ks else 0

theorem EvTr.lowk_le {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : EvTr cfg P st st') : lowk st' ≤ lowk st := by
  cases h with
  | jarrive t ht hsp => exact Nat.le_refl _
  | earrive q hq hsp => exact Nat.le_refl _
  | erel q t d c s' hq hk0 hw hrel hj hd1 hd2 hc hs =>
    unfold lowk; dsimp only; rw [if_neg (by omega)]; exact Nat.zero_le _
  | eplain q c hq hk0 hw hc hdl =>
    unfold lowk; dsimp only; rw [if_neg (by omega)]; exact Nat.zero_le _
  | edefer q t c s' hq hk0 hw hrel hc hr0 hs =>
    unfold lowk; dsimp only; rw [if_neg (by omega)]; exact Nat.zero_le _
  | ktick hk0 hj => unfold lowk; dsimp only; split <;> omega
  | kend r s' hs => exact Nat.le_refl _
  | kkill p s' hp hs => exact Nat.le_refl _
  | kclear t s' hs => exact Nat.le_refl _

/-- The window of a level above a waiting stub's Task, with the debt `d`.
Where nothing is owed: the window with the whole blocking allowance, and a
Kernel section on a Job's account only where the level is quiet. Where a
debt is kept back (`e`, at least `d`): the window with it and an allowance
that still holds `B` beside the section in progress on a Job's account. -/
def WD (cfg : logic.Config NT NR NP) (P : Params) (R i : Nat) (dead : Nat → Bool) (B d : Nat)
    (st : St NT NR NL) : Prop :=
  (d = 0 ∧ LWin cfg P R i dead (B + P.Kt) st ∧
    (0 < st.ks → st.kp < NT.val → Quiet cfg i st)) ∨
  (∃ e β, 0 < e ∧ d ≤ e ∧ SD cfg P R i dead e β st ∧ B + lowk st ≤ β)

/-- The window with `e` more kept back is the window with `e` more
allowance. -/
theorem SD.shift {cfg : logic.Config NT NR NP} {P : Params} {R i δ e β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (h : SD cfg P R i dead (δ + e) β st) : SD cfg P R i dead δ (β + e) st := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  refine ⟨s0, hs0, ?_, hthird, ?_⟩
  · unfold Phi at hphi ⊢; omega
  · unfold Blk Blkf at hblk ⊢
    refine ⟨by omega, fun p hp => ?_⟩
    obtain ⟨p0, a, b, c⟩ := hblk.2 p hp
    exact ⟨p0, a, b, by omega⟩

/-- **A Budget event of the Job on top, below the level, where the
interrupt controller could take a vector of the level's Priority.** No
lock entry blocks the level, and the section is taken from the
allowance. -/
theorem bev_low {cfg : logic.Config NT NR NP} {P : Params} {i R δ β : Nat} {dead : Nat → Bool}
    {st : St NT NR NL} (w : Wf cfg P st) {c : Nat} (hd : 0 < st.s.depth.val)
    (htk : Tk cfg (prio cfg i) st.s) (hc : c ≤ β)
    (h : SD cfg P R i dead δ β st) :
    SD cfg P R i dead δ β { st with
      ks := c, kp := stk st.s (st.s.depth.val - 1),
      rb := Function.update st.rb (stk st.s (st.s.depth.val - 1))
        (st.rb (stk st.s (st.s.depth.val - 1)) - 1) } := by
  obtain ⟨s0, hs0, hphi, hthird, hblk⟩ := h
  have htn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by omega)
  have hlow : prio cfg (stk st.s (st.s.depth.val - 1)) < prio cfg i := by
    rcases htk.2 with h0 | h1
    · omega
    · exact h1
  refine ⟨s0, hs0,
    Nat.le_trans (Nat.add_le_add_right (Phi.mono (fun x _ => wkOf_le ?_ ?_) (fun _ _ => rfl)) δ) hphi,
    hthird, ?_⟩
  · intro hx hl
    have hxt : ¬ (stk st.s (st.s.depth.val - 1) = x) := by
      intro e
      rw [← e] at hl
      omega
    have hxt' : x ≠ stk st.s (st.s.depth.val - 1) := fun e => hxt e.symm
    unfold wkJ cred remJ ksOf
    dsimp only
    simp only [hxt, ↓reduceIte, Function.update_of_ne hxt']
    omega
  · intro hx hd'
    unfold wkS ksOf
    dsimp only
    simp only [show ¬ (stk st.s (st.s.depth.val - 1) = x) by omega, ↓reduceIte]
    omega
  · have hnb : ∀ q, ¬ blocking cfg i st.s q := by
      intro q hq
      have := w.ceil_is.1 q hq.1
      have := hq.2.1
      have := htk.1
      omega
    unfold Blk Blkf
    refine ⟨?_, fun p hp => absurd hp (hnb p)⟩
    unfold ksLow
    split <;> (try dsimp only) <;> omega

/-- Where the interrupt controller could take a vector of the level's
Priority, no Task is eligible and no Kernel section is in progress, the
level is quiet. -/
theorem quiet_tk {cfg : logic.Config NT NR NP} {P : Params} {i : Nat} {st : St NT NR NL}
    (w : Wf cfg P st) (htk : Tk cfg (prio cfg i) st.s) (hne : ∀ u, ¬ Elig cfg st.s u)
    (hk : st.ks = 0) : Quiet cfg i st :=
  ⟨level_empty w htk (fun k hk' => absurd hk' (hne k)), Or.inl hk⟩

/-- A Job's transition starts with no Kernel section in progress and no
Task eligible. -/
theorem JTr.pre {cfg : logic.Config NT NR NP} {P : Params} {st st' : St NT NR NL}
    (h : JTr cfg P st st') : st.ks = 0 ∧ ∀ u, ¬ Elig cfg st.s u := by
  cases h with
  | lock hne hk r a c s' hrun hrl hc ha hal hs => exact ⟨hk, hne⟩
  | unlock hne hk r c s' hrun hru hc hal hs => exact ⟨hk, hne⟩
  | svc hne hk c hd hrun hre hal => exact ⟨hk, hne⟩
  | bevent hne hk c hd hrun hrb hc => exact ⟨hk, hne⟩
  | idle hne hk hj hd => exact ⟨hk, hne⟩
  | exec hne hk hj hd hr hal => exact ⟨hk, hne⟩
  | finish hne hk hj ov c r s' hd hr0 hr hov hc hal hs => exact ⟨hk, hne⟩

/-- **An instant, an event entry, a unit of a Kernel section or a response
while a stub waits, for a level above the stub's Task.** -/
theorem wd_evt {cfg : logic.Config NT NR NP} {P : Params} {i R B d d' : Nat} {dead : Nat → Bool}
    {Rch : St NT NR NL → Prop}
    (hNT : NT.val ≤ 256) (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, Rch st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st st' : St NT NR NL} (hreach : Rch st) (w : Wf cfg P st) (hnd : ND dead st)
    (htk0 : Tk cfg (prio cfg i) st.s) (h : EvTr cfg P st st') (hle : d' ≤ d)
    (hw0 : WD cfg P R i dead B d st) : WD cfg P R i dead B d' st' := by
  rcases hw0 with ⟨hd0, hwin, hsrc⟩ | ⟨e, β, he, hde, hsd, hlb⟩
  · exact Or.inl ⟨by omega, full_step rfl hi hR hT hB hFix hdead hreach w hnd htk0 hsrc h.wstep hwin,
      h.wstep.src w htk0 hsrc⟩
  · obtain ⟨β', hsd', hside⟩ := slack_evt hNT hi hT hdead hreach w hnd he h hsd
    have hlk := h.lowk_le
    rcases hside with h1 | ⟨hk, hkp, hb, hks, hkp'⟩ | h3
    · subst h1
      exact Or.inr ⟨e, β', he, by omega, hsd', by omega⟩
    · refine Or.inr ⟨e, β', he, by omega, hsd', ?_⟩
      unfold lowk at hlb ⊢
      rw [hkp', if_pos hkp]
      rw [if_pos hkp] at hlb
      omega
    · exact absurd h3 id

/-! ## The run -/

/-- A state of the run with a late dispatch, the dispatch vectors owed an
entry for a dropped Release, those whose dropped Release's allowance for
one Budget event is unused, and those whose dropped Release's allowance for
one timed re-pend of the vector is unused. -/
structure NSt (NT NR NL : Usize) where
  x : LSt NT NR NL
  owe : Nat → Bool
  bud : Nat → Bool
  rep : Nat → Bool

/-- The interrupt controller can take no owed vector. -/
def Held (cfg : logic.Config NT NR NP) (owe : Nat → Bool) (s : logic.sched.Sched NT NR NL) : Prop :=
  ∀ u, owe u = true → ¬ Tk cfg (prio cfg u) s

/-- One transition of the run in which a stale stub takes time. -/
inductive NStep (cfg : logic.Config NT NR NP) (P : Params) : NSt NT NR NL → NSt NT NR NL → Prop
  | evt (st st' : St NT NR NL) (owe bud rep : Nat → Bool) (h : EvTr cfg P st st') :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩ ⟨⟨st', none⟩, clip owe st'.s, clip bud st'.s, clip rep st'.s⟩
  | job (st st' : St NT NR NL) (owe bud rep : Nat → Bool) (h : JTr cfg P st st')
      (hg : Held cfg owe st.s) :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩ ⟨⟨st', none⟩, clip owe st'.s, clip bud st'.s, clip rep st'.s⟩
  | dsp (st st' : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (h : DTr cfg P st st' t)
      (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t)
      (hg : ∀ u, owe u = true → Tk cfg (prio cfg u) st.s → prio cfg u ≤ prio cfg t) :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩ ⟨⟨st', none⟩, clip owe st'.s, clip bud st'.s, clip rep st'.s⟩
  | clr (st : St NT NR NL) (l : Option Nat) (owe bud rep : Nat → Bool) (t : U8)
      (s' : logic.sched.Sched NT NR NL)
      (hs : logic.sched.Sched.clear_release st.s cfg t = ok s') (hr : rel st.s t.val = 1) :
      NStep cfg P ⟨⟨st, l⟩, owe, bud, rep⟩
        ⟨⟨{ st with s := s', pend := Function.update st.pend t.val 0 }, l⟩,
          Function.update owe t.val true, Function.update bud t.val true,
          Function.update rep t.val true⟩
  | take (st : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (hk : st.ks = 0)
      (htk : Tk cfg (prio cfg t) st.s)
      (hmax : ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t)
      (hown : ∀ u, owe u = true → prio cfg u ≤ prio cfg t) :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩ ⟨⟨st, some t⟩, owe, bud, rep⟩
  | wevt (st st' : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (h : EvTr cfg P st st') :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩ ⟨⟨st', some t⟩, clip owe st'.s, clip bud st'.s, clip rep st'.s⟩
  | wjob (st st' : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (h : JTr cfg P st st')
      (hw : WStep cfg P st st') (hg : Held cfg owe st.s) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩ ⟨⟨st', some t⟩, clip owe st'.s, clip bud st'.s, clip rep st'.s⟩
  | bev (st : St NT NR NL) (l : Option Nat) (owe bud rep : Nat → Bool) (u c : Nat)
      (hne : ∀ v, ¬ Elig cfg st.s v) (hk : st.ks = 0)
      (hd : 0 < st.s.depth.val)
      (hrun : 0 < st.run (stk st.s (st.s.depth.val - 1)))
      (hrb : 0 < st.rb (stk st.s (st.s.depth.val - 1))) (hc : c ≤ P.Kt)
      (hb : bud u = true) (htk : Tk cfg (prio cfg u) st.s)
      (hmx : ∀ v, owe v = true → Tk cfg (prio cfg v) st.s → prio cfg v ≤ prio cfg u) :
      NStep cfg P ⟨⟨st, l⟩, owe, bud, rep⟩
        ⟨⟨{ st with
            ks := c, kp := stk st.s (st.s.depth.val - 1),
            rb := Function.update st.rb (stk st.s (st.s.depth.val - 1))
              (st.rb (stk st.s (st.s.depth.val - 1)) - 1) }, l⟩,
          owe, Function.update bud u false, rep⟩
  | ldisp (st : St NT NR NL) (t : U8) (c : Nat) (s' : logic.sched.Sched NT NR NL)
      (owe bud rep : Nat → Bool)
      (hk : st.ks = 0) (he : Elig cfg st.s t.val) (hc : c ≤ P.Kd)
      (hs : logic.sched.Sched.start st.s cfg t = ok s') :
      NStep cfg P ⟨⟨st, some t.val⟩, owe, bud, rep⟩ ⟨⟨
      { st with
        s := s', run := Function.update st.run t.val (st.pend t.val),
        pend := Function.update st.pend t.val 0,
        ks := c, kp := t.val,
        re := Function.update st.re t.val (P.EP t.val),
        rb := Function.update st.rb t.val 1 }, none⟩, owe, bud, rep⟩
  | drop (st : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (he : Elig cfg st.s t) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩ ⟨⟨st, none⟩, owe, bud, rep⟩
  | repend (st : St NT NR NL) (t : Nat) (owe bud rep : Nat → Bool) (ho : owe t = true) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩ ⟨⟨st, none⟩, owe, bud, rep⟩
  | stale (st : St NT NR NL) (t c : Nat) (owe bud rep : Nat → Bool) (hk : st.ks = 0)
      (ho : owe t = true) (hc : c ≤ P.Kd) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩
        ⟨⟨{ st with ks := c, kp := t }, none⟩, Function.update owe t false,
          Function.update bud t false, Function.update rep t false⟩
  | rept (st : St NT NR NL) (t c : Nat) (owe bud rep : Nat → Bool) (hk : st.ks = 0)
      (ho : owe t = true) (hb : bud t = true) (hkt : P.Kd ≤ P.Kt) (hc : c ≤ P.Kd) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩
        ⟨⟨{ st with ks := c, kp := t }, none⟩, owe, Function.update bud t false, rep⟩
  | rept2 (st : St NT NR NL) (t c : Nat) (owe bud rep : Nat → Bool) (hk : st.ks = 0)
      (ho : owe t = true) (hr : rep t = true) (hep : P.Kd ≤ P.EP t) (hc : c ≤ P.Kd) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩
        ⟨⟨{ st with ks := c, kp := t }, none⟩, owe, bud, Function.update rep t false⟩
  | rdrop (st : St NT NR NL) (t c : Nat) (owe bud rep : Nat → Bool) (hk : st.ks = 0)
      (he : Elig cfg st.s t) (hc : c ≤ P.Kd) (hpd : P.Kd < st.pend t) :
      NStep cfg P ⟨⟨st, some t⟩, owe, bud, rep⟩
        ⟨⟨{ st with pend := Function.update st.pend t (st.pend t - P.Kd), ks := c, kp := t },
          none⟩, owe, bud, rep⟩
  | sec (st : St NT NR NL) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hot : owe t = false) (hr : rel st.s t ≠ 1) (hjob : job st.s t = 1)
      (hre : P.Kd ≤ st.re t) :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩
        ⟨⟨{ st with re := Function.update st.re t (st.re t - P.Kd) }, none⟩,
          Function.update owe t true, bud, rep⟩
  -- 2026-12-17: a Job in progress whose own vector is owed sets one
  -- dispatch aside out of its execution allowance, for an entry of that
  -- vector that returns with it pending again (`rept2`).
  | sav (st : St NT NR NL) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hot : owe t = true) (hjob : job st.s t = 1) (hrun : P.Kd < st.run t) :
      NStep cfg P ⟨⟨st, none⟩, owe, bud, rep⟩
        ⟨⟨{ st with run := Function.update st.run t (st.run t - P.Kd) }, none⟩,
          owe, bud, Function.update rep t true⟩

/-- The states the run reaches from boot. -/
inductive NReach (cfg : logic.Config NT NR NP) (P : Params) : NSt NT NR NL → Prop
  | boot (s0 : logic.sched.Sched NT NR NL) (h : logic.sched.Sched.new NL cfg = ok s0) :
      NReach cfg P ⟨⟨St.boot s0, none⟩, fun _ => false, fun _ => false, fun _ => false⟩
  | step (n n' : NSt NT NR NL) (h : NReach cfg P n) (hs : NStep cfg P n n') : NReach cfg P n'

/-- The states of `Run.lean` that run reaches. -/
def NRch (cfg : logic.Config NT NR NP) (P : Params) (st : St NT NR NL) : Prop :=
  ∃ l owe bud rep, NReach cfg P ⟨⟨st, l⟩, owe, bud, rep⟩

/-- The structure invariant, the owed vectors' Tasks (in range, with no
Release pending), an unused allowance only of an owed vector, and the
waiting stub's vector still takeable. -/
theorem nstep_wf {cfg : logic.Config NT NR NP} {P : Params} {n n' : NSt NT NR NL}
    (ih : Wf cfg P n.x.st ∧ (∀ u, n.owe u = true → u < NT.val ∧ rel n.x.st.s u ≠ 1) ∧
      (∀ u, n.bud u = true → n.owe u = true) ∧
      (∀ u, n.rep u = true → n.owe u = true) ∧
      (∀ t, n.x.late = some t → Tk cfg (prio cfg t) n.x.st.s))
    (hs : NStep cfg P n n') :
    Wf cfg P n'.x.st ∧ (∀ u, n'.owe u = true → u < NT.val ∧ rel n'.x.st.s u ≠ 1) ∧
    (∀ u, n'.bud u = true → n'.owe u = true) ∧
      (∀ u, n'.rep u = true → n'.owe u = true) ∧
    (∀ t, n'.x.late = some t → Tk cfg (prio cfg t) n'.x.st.s) := by
  obtain ⟨w, ho, hbo, hro, htk⟩ := ih
  have hclip : ∀ (owe : Nat → Bool) (st st' : St NT NR NL),
      (∀ u, owe u = true → u < NT.val ∧ rel st.s u ≠ 1) →
      ∀ u, clip owe st'.s u = true → u < NT.val ∧ rel st'.s u ≠ 1 := by
    intro owe st st' h u hu
    unfold clip at hu
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hu
    exact ⟨(h u hu.1).1, hu.2⟩
  have hclb : ∀ (owe bud : Nat → Bool) (s : logic.sched.Sched NT NR NL),
      (∀ u, bud u = true → owe u = true) →
      ∀ u, clip bud s u = true → clip owe s u = true := by
    intro owe bud s h u hu
    unfold clip at hu ⊢
    simp only [Bool.and_eq_true, decide_eq_true_eq] at hu ⊢
    exact ⟨h u hu.1, hu.2⟩
  cases hs with
  | evt st st' owe bud rep h =>
    exact ⟨w.step h.step, hclip owe st st' ho, hclb owe bud st'.s hbo, hclb owe rep st'.s hro, fun t ht => by cases ht⟩
  | job st st' owe bud rep h hg =>
    exact ⟨w.step h.step, hclip owe st st' ho, hclb owe bud st'.s hbo, hclb owe rep st'.s hro, fun t ht => by cases ht⟩
  | dsp st st' t owe bud rep h hmax hg =>
    exact ⟨w.step (h.step hmax), hclip owe st st' ho, hclb owe bud st'.s hbo, hclb owe rep st'.s hro,
      fun t ht => by cases ht⟩
  | clr st l owe bud rep t s' hs hr =>
    obtain ⟨ht, hrl, _⟩ := clear_release_views hs
    refine ⟨w.step (Step.kclear st t s' hs), ?_, ?_, ?_, ?_⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t.val
      · subst hut; exact ⟨ht, by rw [hrl]; simp⟩
      · rw [Function.update_of_ne hut] at hu
        exact ⟨(ho u hu).1, by rw [hrl]; simp only [hut, ite_false]; exact (ho u hu).2⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t.val
      · subst hut; simp
      · rw [Function.update_of_ne hut] at hu ⊢
        exact hbo u hu
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t.val
      · subst hut; simp
      · rw [Function.update_of_ne hut] at hu ⊢
        exact hro u hu
    · intro t' ht'
      exact (WStep.kclear st t s' hs).tk w (htk t' ht')
  | take st t owe bud rep hk htk0 hmax hown =>
    exact ⟨w, ho, hbo, hro, fun t' ht' => by cases ht'; exact htk0⟩
  | wevt st st' t owe bud rep h =>
    exact ⟨w.step h.step, hclip owe st st' ho, hclb owe bud st'.s hbo, hclb owe rep st'.s hro,
      fun t' ht' => h.wstep.tk w (htk t' ht')⟩
  | wjob st st' t owe bud rep h hw hg =>
    exact ⟨w.step h.step, hclip owe st st' ho, hclb owe bud st'.s hbo, hclb owe rep st'.s hro,
      fun t' ht' => hw.tk w (htk t' ht')⟩
  | bev st l owe bud rep u c hne hk hd hrun hrb hc hb htku hmx =>
    refine ⟨w.step (Step.bevent st hne hk c hd hrun hrb hc), ho, ?_, hro, fun t' ht' => htk t' ht'⟩
    intro v hv
    dsimp only at hv ⊢
    by_cases hvu : v = u
    · subst hvu; simp at hv
    · rw [Function.update_of_ne hvu] at hv
      exact hbo v hv
  | ldisp st t c s' owe bud rep hk he hc hs =>
    obtain ⟨_, _, hrl, _⟩ := start_views hs
    refine ⟨Wf.ldisp w t c hk he hs, ?_, hbo, hro, fun t' ht' => by cases ht'⟩
    intro u hu
    refine ⟨(ho u hu).1, ?_⟩
    dsimp only
    rw [hrl]
    split
    · exact Nat.zero_ne_one
    · exact (ho u hu).2
  | drop st t owe bud rep he => exact ⟨w, ho, hbo, hro, fun t' ht' => by cases ht'⟩
  | repend st t owe bud rep hot => exact ⟨w, ho, hbo, hro, fun t' ht' => by cases ht'⟩
  | stale st t c owe bud rep hk hot hc =>
    refine ⟨?_, ?_, ?_, ?_, fun t' ht' => by cases ht'⟩
    · exact ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, w.run_iff, w.pend_iff, w.ceil_is,
        w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le,
        fun _ => by have := (ho t hot).1; dsimp only; omega⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp at hu
      · rw [Function.update_of_ne hut] at hu
        exact ho u hu
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp at hu
      · rw [Function.update_of_ne hut] at hu ⊢
        exact hbo u hu
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp at hu
      · rw [Function.update_of_ne hut] at hu ⊢
        exact hro u hu
  | rept st t c owe bud rep hk hot hb hkt hc =>
    refine ⟨?_, ho, ?_, hro, fun t' ht' => by cases ht'⟩
    · exact ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, w.run_iff, w.pend_iff, w.ceil_is,
        w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le,
        fun _ => by have := (ho t hot).1; dsimp only; omega⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp at hu
      · rw [Function.update_of_ne hut] at hu
        exact hbo u hu
  | rept2 st t c owe bud rep hk hot hr hep hc =>
    refine ⟨?_, ho, hbo, ?_, fun t' ht' => by cases ht'⟩
    · exact ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, w.run_iff, w.pend_iff, w.ceil_is,
        w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le,
        fun _ => by have := (ho t hot).1; dsimp only; omega⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp at hu
      · rw [Function.update_of_ne hut] at hu
        exact hro u hu
  | rdrop st t c owe bud rep hk he hc hpd =>
    obtain ⟨htn, hrel, _⟩ := elig_views.mp he
    refine ⟨?_, ho, hbo, hro, fun t' ht' => by cases ht'⟩
    refine ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, w.run_iff, ?_, w.ceil_is,
      w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le,
      fun _ => by dsimp only; omega⟩
    intro k hkn
    dsimp only
    by_cases e : k = t
    · rw [e, Function.update_self]
      exact ⟨fun _ => hrel, fun _ => by omega⟩
    · rw [Function.update_of_ne e]
      exact w.pend_iff k hkn
  | sec st owe bud rep t ht hot hr hjob hre =>
    refine ⟨?_, ?_, ?_, ?_, fun t' ht' => by cases ht'⟩
    · exact ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, w.run_iff, w.pend_iff, w.ceil_is,
        w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le, w.kp_lt⟩
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; exact ⟨ht, hr⟩
      · rw [Function.update_of_ne hut] at hu
        exact ho u hu
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp
      · rw [Function.update_of_ne hut]
        exact hbo u hu
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; simp
      · rw [Function.update_of_ne hut]
        exact hro u hu
  | sav st owe bud rep t ht hot hjob hrun =>
    refine ⟨?_, ho, hbo, ?_, fun t' ht' => by cases ht'⟩
    · refine ⟨w.depth_le, w.stk_lt, w.sorted, w.on_stack, ?_, w.pend_iff, w.ceil_is,
        w.ldep_lt, w.ldep_mono, w.srp, w.allow_le, w.jwait_inv, w.ewait_inv, w.rb_le, w.kp_lt⟩
      intro k hkn
      dsimp only
      by_cases e : k = t
      · rw [e, Function.update_self]
        exact ⟨fun _ => hjob, fun _ => by omega⟩
      · rw [Function.update_of_ne e]
        exact w.run_iff k hkn
    · intro u hu
      dsimp only at hu ⊢
      by_cases hut : u = t
      · subst hut; exact hot
      · rw [Function.update_of_ne hut] at hu
        exact hro u hu

/-- The structure invariant, the owed vectors' Tasks (in range, with no
Release pending), an unused allowance only of an owed vector, and the
waiting stub's vector still takeable (`nstep_wf` along the run). -/
theorem nreach_wf {cfg : logic.Config NT NR NP} {P : Params} {n : NSt NT NR NL}
    (hreach : NReach cfg P n) :
    Wf cfg P n.x.st ∧ (∀ u, n.owe u = true → u < NT.val ∧ rel n.x.st.s u ≠ 1) ∧
    (∀ u, n.bud u = true → n.owe u = true) ∧
      (∀ u, n.rep u = true → n.owe u = true) ∧
    (∀ t, n.x.late = some t → Tk cfg (prio cfg t) n.x.st.s) := by
  induction hreach with
  | boot s0 h =>
    refine ⟨Wf.boot h, ?_, ?_, ?_, ?_⟩
    · intro u hu; simp at hu
    · intro u hu; simp at hu
    · intro u hu; simp at hu
    · intro t ht; cases ht
  | step n n' hr hs ih => exact nstep_wf ih hs

set_option maxHeartbeats 1600000 in
/-- **One transition keeps the invariants**: no Kernel section on the
account of a deadline event that never fires, the level's window with its
debt, and, while a stub waits, the window of every level above the stub's
Task (`WD`). For any set of states `Rch` that holds the transition's first
state and in which the dead deadline events never fire; `B` is any
blocking allowance the fixed point holds. -/
theorem nstep_inv {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    {Rch : St NT NR NL → Prop}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, Rch st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {n n' : NSt NT NR NL} (hrch : Rch n.x.st)
    (hwf : Wf cfg P n.x.st ∧ (∀ u, n.owe u = true → u < NT.val ∧ rel n.x.st.s u ≠ 1) ∧
      (∀ u, n.bud u = true → n.owe u = true) ∧
      (∀ u, n.rep u = true → n.owe u = true) ∧
      (∀ t, n.x.late = some t → Tk cfg (prio cfg t) n.x.st.s))
    (ih : ND dead n.x.st ∧ LD cfg P R i dead (dbt cfg P i n.owe n.bud n.rep) n.x.st ∧
      (∀ t, n.x.late = some t → prio cfg t < prio cfg i →
        WD cfg P R i dead B (dbt cfg P i n.owe n.bud n.rep) n.x.st))
    (hs : NStep cfg P n n') :
    ND dead n'.x.st ∧ LD cfg P R i dead (dbt cfg P i n'.owe n'.bud n'.rep) n'.x.st ∧
    (∀ t, n'.x.late = some t → prio cfg t < prio cfg i →
      WD cfg P R i dead B (dbt cfg P i n'.owe n'.bud n'.rep) n'.x.st) := by
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  obtain ⟨hnd, hl, hf⟩ := ih
  obtain ⟨w, ho, hbo, hro, htk⟩ := hwf
  -- A transition of `Step` outside a window, the debt no larger after it.
  have plain : ∀ {st st' : St NT NR NL} {d d' : Nat}, Rch st → Wf cfg P st → ND dead st →
      Step cfg P st st' → d' ≤ d → LD cfg P R i dead d st →
      (0 < d → ∀ β, SD cfg P R i dead d β st → ∃ β', SD cfg P R i dead d β' st') →
      LD cfg P R i dead d' st' := by
    intro st st' d d' hrc w hnd hstep hle hl hsl
    by_cases hd0 : d = 0
    · exact LD.of_linv (level_step hNT hprio hi hR hT hB hFix hdead hrc w hnd hstep (hl.1 hd0))
        (by omega)
    · obtain ⟨β, hsd⟩ := hl.2 (by omega)
      obtain ⟨β', hsd'⟩ := hsl (by omega) β hsd
      exact LD.of_sd hsd' hle
  cases hs with
  | evt st st' owe bud rep h =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨ND.step hdead hrch w hnd h.step, ?_, fun t ht => by cases ht⟩
    refine plain hrch w hnd h.step (dbt_clip owe bud rep st'.s) hl ?_
    intro hd β hsd
    obtain ⟨β', hsd', _⟩ :=
      slack_evt hNT hi hT hdead (Rch := Rch) hrch w hnd hd h hsd
    exact ⟨β', hsd'⟩
  | job st st' owe bud rep h hg =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨ND.step hdead hrch w hnd h.step, ?_, fun t ht => by cases ht⟩
    refine plain hrch w hnd h.step (dbt_clip owe bud rep st'.s) hl ?_
    intro hd β hsd
    obtain ⟨u, hu, hou⟩ := dbt_pos hbo hro hd
    obtain ⟨β', hsd', _⟩ := slack_job hprio hi w hd h ⟨u, hu, hg u hou⟩ hsd
    exact ⟨β', hsd'⟩
  | dsp st st' t owe bud rep h hmax hg =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨ND.step hdead hrch w hnd (h.step hmax), ?_, fun t ht => by cases ht⟩
    refine plain hrch w hnd (h.step hmax) (dbt_clip owe bud rep st'.s) hl ?_
    intro hd β hsd
    obtain ⟨u, hu, hou⟩ := dbt_pos hbo hro hd
    have hlv : prio cfg i ≤ prio cfg t := by
      have hui := (mem_lvl.mp hu).2
      by_cases htu : Tk cfg (prio cfg u) st.s
      · have := hg u hou htu; omega
      · by_contra hc
        apply htu
        obtain ⟨_, _, _, hcl, htop⟩ := elig_views.mp h.elig
        exact Tk.mono ⟨hcl, htop⟩ (by omega)
    obtain ⟨β', hsd', _⟩ := slack_dsp hi w hd h hlv hsd
    exact ⟨β', hsd'⟩
  | clr st l owe bud rep t s' hs hrl1 =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    obtain ⟨htn, hrl, _⟩ := clear_release_views hs
    have hot : owe t.val = false := by
      cases hb : owe t.val with
      | false => rfl
      | true => exact absurd hrl1 (ho t.val hb).2
    have hbt : bud t.val = false := by
      cases hb : bud t.val with
      | false => rfl
      | true => rw [hbo t.val hb] at hot; cases hot
    have hpend : 0 < st.pend t.val := (w.pend_iff t.val htn).mpr hrl1
    have hstep : Step cfg P st { st with s := s', pend := Function.update st.pend t.val 0 } :=
      Step.kclear st t s' hs
    have hrt : rep t.val = false := by
      cases hb : rep t.val with
      | false => rfl
      | true => rw [hro t.val hb] at hot; cases hot
    have hG : P.Kd + P.Kt + rk P t.val ≤ P.Kd + P.Kt + P.EP t.val := by
      unfold rk; split <;> omega
    have hin : t.val ∈ lvl cfg i →
        dbt cfg P i (Function.update owe t.val true) (Function.update bud t.val true)
          (Function.update rep t.val true)
          = dbt cfg P i owe bud rep + (P.Kd + P.Kt + rk P t.val) := by
      intro hlv
      unfold dbt
      rw [debt_set hlv hot, budg_set hlv hbt, repg_set hlv hrt]
      omega
    have hout : t.val ∉ lvl cfg i →
        dbt cfg P i (Function.update owe t.val true) (Function.update bud t.val true)
          (Function.update rep t.val true)
          = dbt cfg P i owe bud rep := by
      intro hlv
      unfold dbt
      rw [debt_out true hlv, budg_out true hlv, repg_out true hlv]
    refine ⟨ND.step hdead hrch w hnd hstep, ?_, ?_⟩
    · by_cases hlv : t.val ∈ lvl cfg i
      · have hnq : ¬ Quiet cfg i st := by
          intro hQ; have := hQ.1 t.val hlv; omega
        rw [hin hlv]
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hnq
          exact LD.of_sd (clr_gain hs hrl1 (mem_lvl.mp hlv).2 hG hsd) (by omega)
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          exact LD.of_sd (clr_gain hs hrl1 (mem_lvl.mp hlv).2 hG hsd) (Nat.le_refl _)
      · rw [hout hlv]
        refine plain hrch w hnd hstep (Nat.le_refl _) hl ?_
        intro hd β hsd
        obtain ⟨β', hsd', _⟩ := slack_evt hNT hi hT hdead (Rch := Rch) hrch w hnd hd
          (EvTr.kclear st t s' hs) hsd
        exact ⟨β', hsd'⟩
    · intro t0 ht0 hlow
      have hw0 := hf t0 ht0 hlow
      have htk0 : Tk cfg (prio cfg i) st.s := (htk t0 ht0).mono (Nat.le_of_lt hlow)
      by_cases hlv : t.val ∈ lvl cfg i
      · have hnq : ¬ Quiet cfg i st := by
          intro hQ; have := hQ.1 t.val hlv; omega
        rw [hin hlv]
        rcases hw0 with ⟨hd0, hwin, hsrc⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · by_cases hz : P.Kd + P.Kt + rk P t.val = 0
          · rw [hz, hd0]
            exact Or.inl ⟨rfl, full_step rfl hi hR hT hB hFix hdead (Rch := Rch)
              hrch w hnd htk0 hsrc (WStep.kclear st t s' hs) hwin,
              (WStep.kclear st t s' hs).src w htk0 hsrc⟩
          · have hl0 : lowk st = 0 := by
              unfold lowk
              split
              · rename_i hkp
                by_contra hne0
                exact hnq (hsrc (Nat.pos_of_ne_zero hne0) hkp)
              · rfl
            refine Or.inr ⟨0 + (P.Kd + P.Kt + rk P t.val), B + P.Kt, by omega, by omega,
              clr_gain hs hrl1 (mem_lvl.mp hlv).2 hG (hwin.sd hnq), ?_⟩
            show B + lowk st ≤ B + P.Kt
            omega
        · exact Or.inr ⟨e1 + (P.Kd + P.Kt + rk P t.val), β, by omega, by omega,
            clr_gain hs hrl1 (mem_lvl.mp hlv).2 hG hsd, hlb⟩
      · rw [hout hlv]
        exact wd_evt hNT hi hR hT hB hFix hdead (Rch := Rch) hrch w hnd htk0
          (EvTr.kclear st t s' hs) (Nat.le_refl _) hw0
  | take st t owe bud rep hk htk0 hmax hown =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨hnd, hl, ?_⟩
    intro t' ht' hlow
    cases ht'
    have hd0 : dbt cfg P i owe bud rep = 0 := by
      by_contra hc
      obtain ⟨u, hu, hou⟩ := dbt_pos hbo hro (Nat.pos_of_ne_zero hc)
      have := hown u hou
      have := (mem_lvl.mp hu).2
      omega
    rw [hd0]
    exact Or.inl ⟨rfl, Or.inl ⟨level_empty w (htk0.mono (Nat.le_of_lt hlow))
      (fun k hk => Nat.lt_of_le_of_lt (hmax k hk) hlow), Or.inl hk⟩, fun h0 => by omega⟩
  | wevt st st' t owe bud rep h =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨ND.step hdead hrch w hnd h.step, ?_, ?_⟩
    · refine plain hrch w hnd h.step (dbt_clip owe bud rep st'.s) hl ?_
      intro hd β hsd
      obtain ⟨β', hsd', _⟩ :=
        slack_evt hNT hi hT hdead (Rch := Rch) hrch w hnd hd h hsd
      exact ⟨β', hsd'⟩
    · intro t' ht' hlow
      cases ht'
      have htk0 : Tk cfg (prio cfg i) st.s := (htk t rfl).mono (Nat.le_of_lt hlow)
      exact wd_evt hNT hi hR hT hB hFix hdead (Rch := Rch) hrch w hnd htk0 h
        (dbt_clip owe bud rep st'.s) (hf t rfl hlow)
  | wjob st st' t owe bud rep h hw hg =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have hle := dbt_clip (cfg := cfg) (P := P) (i := i) owe bud rep st'.s
    refine ⟨ND.step hdead hrch w hnd h.step, ?_, ?_⟩
    · refine plain hrch w hnd h.step hle hl ?_
      intro hd β hsd
      obtain ⟨u, hu, hou⟩ := dbt_pos hbo hro hd
      obtain ⟨β', hsd', _⟩ := slack_job hprio hi w hd h ⟨u, hu, hg u hou⟩ hsd
      exact ⟨β', hsd'⟩
    · intro t' ht' hlow
      cases ht'
      have htk0 : Tk cfg (prio cfg i) st.s := (htk t rfl).mono (Nat.le_of_lt hlow)
      by_cases hd0 : dbt cfg P i owe bud rep = 0
      · have hsrcwin : LWin cfg P R i dead (B + P.Kt) st ∧
            (0 < st.ks → st.kp < NT.val → Quiet cfg i st) := by
          rcases hf t rfl hlow with ⟨_, hwin, hsrc⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
          · exact ⟨hwin, hsrc⟩
          · have hQ : Quiet cfg i st := quiet_tk w htk0 h.pre.2 h.pre.1
            exact ⟨Or.inl hQ, fun _ _ => hQ⟩
        exact Or.inl ⟨by omega,
          full_step rfl hi hR hT hB hFix hdead (Rch := Rch) hrch w hnd htk0
            hsrcwin.2 hw hsrcwin.1, hw.src w htk0 hsrcwin.2⟩
      · exfalso
        obtain ⟨u, hu, hou⟩ := dbt_pos hbo hro (Nat.pos_of_ne_zero hd0)
        exact hg u hou (htk0.mono (mem_lvl.mp hu).2)
  | bev st l owe bud rep u c hne hk hd hrun hrb hc hb htku hmx =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have hstep := Step.bevent (cfg := cfg) (P := P) st hne hk c hd hrun hrb hc
    have hou : owe u = true := hbo u hb
    have hun : u < NT.val := (ho u hou).1
    have hle : dbt cfg P i owe (Function.update bud u false) rep ≤ dbt cfg P i owe bud rep := by
      have hm : budg cfg P i (Function.update bud u false) ≤ budg cfg P i bud := by
        refine budg_mono fun v hv => ?_
        by_cases hvu : v = u
        · subst hvu; simp at hv
        · rw [Function.update_of_ne hvu] at hv; exact hv
      unfold dbt
      omega
    -- where every vector of the level could be taken and the level owes, the payer is of it
    have payer : Tk cfg (prio cfg i) st.s → 0 < dbt cfg P i owe bud rep →
        dbt cfg P i owe (Function.update bud u false) rep + P.Kt = dbt cfg P i owe bud rep := by
      intro htki hpos
      obtain ⟨v, hv, hov⟩ := dbt_pos hbo hro hpos
      have hvt : Tk cfg (prio cfg v) st.s := htki.mono (mem_lvl.mp hv).2
      have hul : u ∈ lvl cfg i := by
        have := hmx v hov hvt
        have := (mem_lvl.mp hv).2
        exact mem_lvl.mpr ⟨hun, by omega⟩
      unfold dbt
      have := budg_unset (cfg := cfg) (P := P) hul hb
      omega
    refine ⟨ND.step hdead hrch w hnd hstep, ?_, ?_⟩
    · by_cases hA : ∃ k ∈ lvl cfg i, ¬ Tk cfg (prio cfg k) st.s
      · refine plain hrch w hnd hstep hle hl ?_
        intro hd0 β hsd
        obtain ⟨β', hsd', _⟩ :=
          slack_job hprio hi w hd0 (JTr.bevent st hne hk c hd hrun hrb hc) hA hsd
        exact ⟨β', hsd'⟩
      · have htki : Tk cfg (prio cfg i) st.s := by
          by_contra hn; exact hA ⟨i, hil, hn⟩
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · exact LD.of_linv (level_step hNT hprio hi hR hT hB hFix hdead hrch w hnd hstep
            (hl.1 hd0)) (by omega)
        · have e := payer htki (Nat.pos_of_ne_zero hd0)
          obtain ⟨β, hsd⟩ := hl.2 (Nat.pos_of_ne_zero hd0)
          rw [← e] at hsd
          exact LD.of_sd (bev_low w hd htki (by omega) hsd.shift) (Nat.le_refl _)
    · intro t0 ht0 hlow
      have htk0 : Tk cfg (prio cfg i) st.s := (htk t0 ht0).mono (Nat.le_of_lt hlow)
      have htn : stk st.s (st.s.depth.val - 1) < NT.val := w.stk_lt _ (by dsimp only; omega)
      have hQ' : Quiet cfg i { st with
          ks := c, kp := stk st.s (st.s.depth.val - 1),
          rb := Function.update st.rb (stk st.s (st.s.depth.val - 1))
            (st.rb (stk st.s (st.s.depth.val - 1)) - 1) } := by
        refine ⟨level_empty w htk0 (fun k hk' => absurd hk' (hne k)), Or.inr ⟨htn, ?_⟩⟩
        rcases htk0.2 with h0 | h1
        · omega
        · exact h1
      by_cases hd0 : dbt cfg P i owe (Function.update bud u false) rep = 0
      · rw [hd0]
        exact Or.inl ⟨rfl, Or.inl hQ', fun _ _ => hQ'⟩
      · have hpos : 0 < dbt cfg P i owe bud rep := by omega
        have e := payer htk0 hpos
        rcases hf t0 ht0 hlow with ⟨hz, _, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · omega
        · have hsd1 : SD cfg P R i dead (e1 - P.Kt + P.Kt) β st := by
            rw [Nat.sub_add_cancel (by omega)]; exact hsd
          refine Or.inr ⟨e1 - P.Kt, β + P.Kt, by omega, by omega,
            bev_low w hd htk0 (by omega) hsd1.shift, ?_⟩
          unfold lowk
          dsimp only
          rw [if_pos htn]
          omega
  | ldisp st t c s' owe bud rep hk he hc hs =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    refine ⟨?_, ?_, fun t ht => by cases ht⟩
    · intro _ q hq
      exfalso
      have := (start_views hs).1
      try dsimp only at hq
      omega
    · by_cases hlv : prio cfg i ≤ prio cfg t.val
      · by_cases hd0 : dbt cfg P i owe bud rep = 0
        · exact LD.of_linv (level_ldisp hi hR hT hB hFix w hnd t c hk he hc hs hlv (hl.1 hd0)) hd0
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          obtain ⟨β', hsd', _⟩ := slack_dsp hi w (by omega) (DTr.dispatch st t c s' hk he hc hs)
            hlv hsd
          exact LD.of_sd hsd' (Nat.le_refl _)
      · rcases hf t.val rfl (by omega) with ⟨hd0, hwin, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · exact LD.of_linv (level_ldisp_low w t c hk he hc hs (by omega) (by omega) hwin) hd0
        · exact LD.of_sd (sd_ldisp_low w t c hk he hc hs (by omega) (by omega) hsd) hde
  | drop st t owe bud rep he => exact ⟨hnd, hl, fun t ht => by cases ht⟩
  | repend st t owe bud rep hot => exact ⟨hnd, hl, fun t ht => by cases ht⟩
  | stale st t c owe bud rep hk hot hc =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have htn : t < NT.val := (ho t hot).1
    have hbm : budg cfg P i (Function.update bud t false) ≤ budg cfg P i bud := by
      refine budg_mono fun v hv => ?_
      by_cases hvt : v = t
      · subst hvt; simp at hv
      · rw [Function.update_of_ne hvt] at hv; exact hv
    have hrm : repg cfg P i (Function.update rep t false) ≤ repg cfg P i rep := by
      refine repg_mono fun v hv => ?_
      by_cases hvt : v = t
      · subst hvt; simp at hv
      · rw [Function.update_of_ne hvt] at hv; exact hv
    refine ⟨?_, ?_, fun t ht => by cases ht⟩
    · intro _ q hq
      try dsimp only at hq
      omega
    · by_cases hlv : t ∈ lvl cfg i
      · have hdu := debt_unset (cfg := cfg) (P := P) hlv hot
        have hdd : dbt cfg P i (Function.update owe t false) (Function.update bud t false)
            (Function.update rep t false) + P.Kd
            ≤ dbt cfg P i owe bud rep := by
          unfold dbt; omega
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · have hK : P.Kd = 0 := by omega
          have hc0 : c = 0 := by omega
          refine LD.of_linv ?_ (by omega)
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inl hc0))
          · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hQ
            exact (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd).linv
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          exact LD.of_sd (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd) (by omega)
      · have hlow : prio cfg t < prio cfg i := by
          by_contra hc'
          exact hlv (mem_lvl.mpr ⟨htn, by omega⟩)
        have e : dbt cfg P i (Function.update owe t false) (Function.update bud t false)
            (Function.update rep t false)
            = dbt cfg P i owe bud rep := by
          unfold dbt
          rw [debt_out false hlv, budg_out false hlv, repg_out false hlv]
        rw [e]
        rcases hf t rfl hlow with ⟨hd0, hwin, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · refine LD.of_linv ?_ hd0
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inr ⟨htn, hlow⟩))
          · exact (stale_low w htn hlow (htk t rfl) (by omega) (hwin.sd hQ)).linv
        · exact LD.of_sd (stale_low w htn hlow (htk t rfl) (by omega) hsd) hde
  | rept st t c owe bud rep hk hot hb hkt hc =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have htn : t < NT.val := (ho t hot).1
    refine ⟨?_, ?_, fun t ht => by cases ht⟩
    · intro _ q hq
      try dsimp only at hq
      omega
    · by_cases hlv : t ∈ lvl cfg i
      · have hbu := budg_unset (cfg := cfg) (P := P) hlv hb
        have hdd : dbt cfg P i owe (Function.update bud t false) rep + P.Kt
            = dbt cfg P i owe bud rep := by
          unfold dbt; omega
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · have hK : P.Kd = 0 := by omega
          have hc0 : c = 0 := by omega
          refine LD.of_linv ?_ (by omega)
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inl hc0))
          · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hQ
            exact (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd).linv
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          exact LD.of_sd (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd) (by omega)
      · have hlow : prio cfg t < prio cfg i := by
          by_contra hc'
          exact hlv (mem_lvl.mpr ⟨htn, by omega⟩)
        have e : dbt cfg P i owe (Function.update bud t false) rep = dbt cfg P i owe bud rep := by
          unfold dbt
          rw [budg_out false hlv]
        rw [e]
        rcases hf t rfl hlow with ⟨hd0, hwin, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · refine LD.of_linv ?_ hd0
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inr ⟨htn, hlow⟩))
          · exact (stale_low w htn hlow (htk t rfl) (by omega) (hwin.sd hQ)).linv
        · exact LD.of_sd (stale_low w htn hlow (htk t rfl) (by omega) hsd) hde
  | rept2 st t c owe bud rep hk hot hr hep hc =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have htn : t < NT.val := (ho t hot).1
    refine ⟨?_, ?_, fun t ht => by cases ht⟩
    · intro _ q hq
      try dsimp only at hq
      omega
    · by_cases hlv : t ∈ lvl cfg i
      · have hbu := repg_unset (cfg := cfg) (P := P) hlv hr hep
        have hdd : dbt cfg P i owe bud (Function.update rep t false) + P.Kd
            = dbt cfg P i owe bud rep := by
          unfold dbt; omega
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · have hK : P.Kd = 0 := by omega
          have hc0 : c = 0 := by omega
          refine LD.of_linv ?_ (by omega)
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inl hc0))
          · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hQ
            exact (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd).linv
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          exact LD.of_sd (stale_lvl hk htn (mem_lvl.mp hlv).2 hc (by omega) hsd) (by omega)
      · have hlow : prio cfg t < prio cfg i := by
          by_contra hc'
          exact hlv (mem_lvl.mpr ⟨htn, by omega⟩)
        have e : dbt cfg P i owe bud (Function.update rep t false) = dbt cfg P i owe bud rep := by
          unfold dbt
          rw [repg_out false hlv]
        rw [e]
        rcases hf t rfl hlow with ⟨hd0, hwin, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · refine LD.of_linv ?_ hd0
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (stale_quiet hQ (Or.inr ⟨htn, hlow⟩))
          · exact (stale_low w htn hlow (htk t rfl) (by omega) (hwin.sd hQ)).linv
        · exact LD.of_sd (stale_low w htn hlow (htk t rfl) (by omega) hsd) hde
  | rdrop st t c owe bud rep hk he hc hpd =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    obtain ⟨htn, hrel, _⟩ := elig_views.mp he
    refine ⟨?_, ?_, fun t ht => by cases ht⟩
    · intro _ q hq
      try dsimp only at hq
      omega
    · by_cases hlv : t ∈ lvl cfg i
      · have hnq : ¬ Quiet cfg i st := by
          intro hQ
          have h1 : st.pend t + st.run t = 0 := hQ.1 t hlv
          omega
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hnq
          exact LD.of_linv
            (rdrop_lvl hk htn (mem_lvl.mp hlv).2 hc (Nat.le_of_lt hpd) hsd).linv hd0
        · obtain ⟨β, hsd⟩ := hl.2 (by omega)
          exact LD.of_sd (rdrop_lvl hk htn (mem_lvl.mp hlv).2 hc (Nat.le_of_lt hpd) hsd)
            (Nat.le_refl _)
      · have hlow : prio cfg t < prio cfg i := by
          by_contra hc'
          exact hlv (mem_lvl.mpr ⟨htn, by omega⟩)
        rcases hf t rfl hlow with ⟨hd0, hwin, _⟩ | ⟨e1, β, he1, hde, hsd, hlb⟩
        · refine LD.of_linv ?_ hd0
          by_cases hQ : Quiet cfg i st
          · exact Or.inl (rdrop_quiet hQ (Nat.sub_le _ _) ⟨htn, hlow⟩)
          · exact (rdrop_low w htn hlow (htk t rfl) (by omega) (hwin.sd hQ)).linv
        · exact LD.of_sd (rdrop_low w htn hlow (htk t rfl) (by omega) hsd) hde
  | sec st owe bud rep t ht hot hr hjob hre =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have hv : st.re t - P.Kd + P.Kd ≤ st.re t := by omega
    refine ⟨hnd, ?_, fun t ht => by cases ht⟩
    by_cases hlv : t ∈ lvl cfg i
    · have e : dbt cfg P i (Function.update owe t true) bud rep = dbt cfg P i owe bud rep + P.Kd := by
        unfold dbt
        rw [debt_set hlv hot]
        omega
      rw [e]
      have hnq : ¬ Quiet cfg i st := by
        intro hQ
        have h1 : st.pend t + st.run t = 0 := hQ.1 t hlv
        have h2 : 0 < st.run t := (w.run_iff t ht).mpr hjob
        omega
      by_cases hd0 : dbt cfg P i owe bud rep = 0
      · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hnq
        exact LD.of_sd (sec_gain ht hv (Or.inr ⟨hjob, (mem_lvl.mp hlv).2⟩) hsd) (by omega)
      · obtain ⟨β, hsd⟩ := hl.2 (by omega)
        exact LD.of_sd (sec_gain ht hv (Or.inr ⟨hjob, (mem_lvl.mp hlv).2⟩) hsd) (Nat.le_refl _)
    · have e : dbt cfg P i (Function.update owe t true) bud rep = dbt cfg P i owe bud rep := by
        unfold dbt
        rw [debt_out true hlv]
      rw [e]
      have hv0 : st.re t - P.Kd + 0 ≤ st.re t := by omega
      refine ⟨fun hd0 => ?_, fun hd => ?_⟩
      · by_cases hQ : Quiet cfg i st
        · exact Or.inl hQ
        · obtain ⟨β, hsd⟩ := (hl.1 hd0).sd hQ
          exact (sec_gain (D := 0) ht hv0 (Or.inl rfl) hsd).linv
      · obtain ⟨β, hsd⟩ := hl.2 hd
        exact ⟨β, sec_gain (δ := dbt cfg P i owe bud rep) (D := 0) ht hv0 (Or.inl rfl) hsd⟩
  | sav st owe bud rep t ht hot hjob hrun =>
    try dsimp only at hl hf ho hbo hro htk ⊢
    have hv0 : st.run t - P.Kd + 0 ≤ st.run t := by omega
    refine ⟨hnd, ?_, fun t ht => by cases ht⟩
    -- the debt grows by at most what the Job gives up
    obtain ⟨D, hDv, hDj, hDe⟩ : ∃ D, st.run t - P.Kd + D ≤ st.run t ∧
        (D = 0 ∨ (job st.s t = 1 ∧ prio cfg i ≤ prio cfg t)) ∧
        dbt cfg P i owe bud (Function.update rep t true) = dbt cfg P i owe bud rep + D := by
      by_cases hlv : t ∈ lvl cfg i
      · cases hr : rep t with
        | true =>
          refine ⟨0, hv0, Or.inl rfl, ?_⟩
          have e : Function.update rep t true = rep := by
            funext u
            by_cases hut : u = t
            · subst hut; simp [hr]
            · rw [Function.update_of_ne hut]
          rw [e, Nat.add_zero]
        | false =>
          have hrk : rk P t ≤ P.Kd := by unfold rk; split <;> omega
          refine ⟨rk P t, by omega, Or.inr ⟨hjob, (mem_lvl.mp hlv).2⟩, ?_⟩
          unfold dbt
          rw [repg_set hlv hr]
          omega
      · refine ⟨0, hv0, Or.inl rfl, ?_⟩
        unfold dbt
        rw [repg_out true hlv, Nat.add_zero]
    rw [hDe]
    refine ⟨fun hd0 => ?_, fun hd => ?_⟩
    · by_cases hQ : Quiet cfg i st
      · -- a quiet level has no Job of its own in progress
        refine Or.inl ⟨fun k hk => ?_, hQ.2⟩
        have h1 := hQ.1 k hk
        have h2 : k ≠ t := by rintro rfl; omega
        dsimp only
        rw [Function.update_of_ne h2]
        exact h1
      · obtain ⟨β, hsd⟩ := (hl.1 (by omega)).sd hQ
        exact (sav_gain (D := 0) ht hv0 (Or.inl rfl) hsd).linv
    · have hsd : ∃ β, SD cfg P R i dead (dbt cfg P i owe bud rep) β st := by
        by_cases hd0 : dbt cfg P i owe bud rep = 0
        · have hlv : prio cfg i ≤ prio cfg t := by
            rcases hDj with h | h
            · omega
            · exact h.2
          have hnq : ¬ Quiet cfg i st := by
            intro hQ
            have h1 : st.pend t + st.run t = 0 := hQ.1 t (mem_lvl.mpr ⟨ht, hlv⟩)
            omega
          rw [hd0]
          exact (hl.1 hd0).sd hnq
        · exact hl.2 (by omega)
      obtain ⟨β, hsd⟩ := hsd
      exact ⟨β, sav_gain ht hDv hDj hsd⟩

/-- **The invariants in every state the run reaches** (`nstep_inv` along
the run). -/
theorem nreach_inv {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, NRch cfg P st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {n : NSt NT NR NL} (hreach : NReach cfg P n) :
    ND dead n.x.st ∧ LD cfg P R i dead (dbt cfg P i n.owe n.bud n.rep) n.x.st ∧
    (∀ t, n.x.late = some t → prio cfg t < prio cfg i →
      WD cfg P R i dead B (dbt cfg P i n.owe n.bud n.rep) n.x.st) := by
  induction hreach with
  | boot s0 h =>
    refine ⟨fun hx => absurd hx (Nat.lt_irrefl 0), ?_, fun t ht => by cases ht⟩
    exact LD.of_linv (Or.inl ⟨fun _ _ => rfl, Or.inl rfl⟩) (by unfold dbt debt budg repg; simp)
  | step n n' hr hs ih =>
    exact nstep_inv (Rch := NRch cfg P) hNT hprio hi hR hT hB hFix hKd hdead
      ⟨n.x.late, n.owe, n.bud, n.rep, hr⟩ (nreach_wf hr) ih hs

/-- The structure invariant in every state of `NRch`. -/
theorem nrch_wf {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (hreach : NRch cfg P st) : Wf cfg P st := by
  obtain ⟨l, owe, bud, rep, hr⟩ := hreach
  exact (nreach_wf hr).1

/-- **The bound of `stage4` over the run in which a stale stub takes
time.** The hypotheses are those of `stage4L`. -/
theorem stage4N {cfg : logic.Config NT NR NP} {P : Params} {i R B : Nat} {dead : Nat → Bool}
    (hNT : NT.val ≤ 256) (hprio : ∀ k, k < NT.val → 0 < prio cfg k)
    (hi : i < NT.val) (hR : 0 < R)
    (hT : ∀ x, x < NT.val + P.NQ → 0 < perOf cfg P x)
    (hB : ∀ k r, k < NT.val → prio cfg k < prio cfg i → prio cfg i ≤ ceil cfg r → P.L k r ≤ B)
    (hFix : B + P.Kt + ∑ x ∈ Finset.range (NT.val + P.NQ),
      costOf cfg P i dead x * ceilDiv (R + jitOf cfg P x) (perOf cfg P x) ≤ R)
    (hKd : P.Kd ≤ B)
    (hdead : ∀ q, dead q = true → P.relOf q = none ∧ ∃ t, P.dlOf q = some t ∧
      ∀ st : St NT NR NL, NRch cfg P st → ∀ a, st.jl t = some a →
        (0 < st.pend t + st.run t ∨ st.jwait t = true) → st.now < a + P.D t)
    {st : St NT NR NL} (hreach : NRch cfg P st) (hpos : 0 < st.pend i + st.run i) :
    ∃ a, st.jl i = some a ∧ st.now < a + P.J i + R := by
  obtain ⟨l, owe, bud, rep, hr⟩ := hreach
  have hl := (nreach_inv hNT hprio hi hR hT hB hFix hKd hdead hr).2.1
  dsimp only at hl
  have hil : i ∈ lvl cfg i := mem_lvl.mpr ⟨hi, Nat.le_refl _⟩
  have hwk : 0 < wkOf cfg P i dead st i := by
    unfold wkOf
    simp only [hi, ite_true, Nat.le_refl]
    unfold wkJ
    omega
  have hinv : LInv cfg P R i dead st := by
    by_cases hd0 : dbt cfg P i owe bud rep = 0
    · exact hl.1 hd0
    · obtain ⟨β, hsd⟩ := hl.2 (by omega)
      exact hsd.linv
  rcases hinv with hq | ⟨s0, β, hs0, hphi, hthird, _⟩
  · have := hq.1 i hil; omega
  · obtain ⟨a, ha, hsa⟩ := hthird hpos
    have := Phi.busy_lt (Finset.mem_range.mpr (by omega)) hwk hphi
    exact ⟨a, ha, by omega⟩

end P18
