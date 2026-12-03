import Sched.LateK
import Sched.DeferLink
open Aeneas Aeneas.Std Result

/-!
# The deferred dispatch vectors over the Kernel's own functions (2026-12-03)

`Sched/LateK.lean`'s run (`KLStep`) has the execution of the 5.8a entry
window over the Kernel's functions as extracted. This file adds the
deferred entry to it (`KDStep.defer`, as `DStep.defer` of
`Sched/Defer.lean`: the Kernel's state does not change, the entry takes up
to one dispatch of Kernel time) and proves:

- `kdsim`: every such run is a run of `Sched/Defer.lean`, for some
  allowances (the ghost `ph` of that run).
- `property18D_kernel`: **the bound `analyse_all` reports holds over the
  Kernel's functions with the deferred entries charged.**

The stub's Task is one of the configuration's (`take` asks `t < NT`; the
tables give it, `binding_dispatch_lt` of each configuration). A deferred
entry is charged when its Task has a pending Release (`hrel`); the entry
of a vector whose Task has none (a stale pending bit) is not a transition
of this run and has no account, as the stale stub has none. Handwritten;
no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- A state of the run: one of `Sched/KRun.lean`, the Task of a dispatch
stub taken and not yet run, and the Tasks whose vector has been deferred
since it was taken. -/
structure KDSt (NT NR NP NL NS NE : Usize) where
  x : KSt NT NR NP NL NS NE
  late : Option Nat
  ds : Finset Nat

/-- One transition of the run over the Kernel's functions with the
deferred entries. -/
inductive KDStep (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) :
    KDSt NT NR NP NL NS NE → KDSt NT NR NP NL NS NE → Prop
  | base (x x' : KSt NT NR NP NL NS NE) (ds : Finset Nat) (h : KStep cfg P x x') :
      KDStep cfg P q0 ⟨x, none, ds⟩ ⟨x', none, ds⟩
  | take (x : KSt NT NR NP NL NS NE) (t : Nat) (ds : Finset Nat) (ht : t < NT.val)
      (hk : x.ks = 0) (htk : Tk cfg (prio cfg t) x.k.sched)
      (hmax : ∀ u, Elig cfg x.k.sched u → prio cfg u ≤ prio cfg t) :
      KDStep cfg P q0 ⟨x, none, ds⟩ ⟨x, some t, ∅⟩
  | ev (x x' : KSt NT NR NP NL NS NE) (t : Nat) (ds : Finset Nat) (h : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val) :
      KDStep cfg P q0 ⟨x, some t, ds⟩ ⟨x', some t, ds⟩
  | defer (x : KSt NT NR NP NL NS NE) (t u c : Nat) (ds : Finset Nat)
      (hk : x.ks = 0) (hu : u < NT.val) (hpr : prio cfg t < prio cfg u)
      (hrel : rel x.k.sched u = 1) (hnd : u ∉ ds) (hc : c ≤ P.Kd) :
      KDStep cfg P q0 ⟨x, some t, ds⟩ ⟨{ x with ks := c, kp := NT.val + q0 }, some t, insert u ds⟩
  | drop (x : KSt NT NR NP NL NS NE) (t : Nat) (ds : Finset Nat) :
      KDStep cfg P q0 ⟨x, some t, ds⟩ ⟨x, none, ds⟩
  | ldisp (x : KSt NT NR NP NL NS NE) (t : U8) (pc : U32) (c : Nat)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE) (ds : Finset Nat)
      (hk : x.ks = 0) (he : Elig cfg x.k.sched t.val) (hc : c ≤ P.Kd)
      (hs : logic.kernel.Kernel.dispatch x.k cfg t pc = ok k') :
      KDStep cfg P q0 ⟨x, some t.val, ds⟩ ⟨{ x with
        k := k', run := Function.update x.run t.val (x.pend t.val),
        pend := Function.update x.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x.rl t.val (P.S t.val),
        ru := Function.update x.ru t.val (P.S t.val),
        re := Function.update x.re t.val (P.EP t.val),
        rb := Function.update x.rb t.val 1 }, none, ds⟩

/-- The states that run reaches from boot. -/
inductive KDReach (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) :
    KDSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) : KDReach cfg P q0 ⟨KSt.boot k0, none, ∅⟩
  | step (y y' : KDSt NT NR NP NL NS NE) (h : KDReach cfg P q0 y) (hs : KDStep cfg P q0 y y') :
      KDReach cfg P q0 y'

/-- **Every state a run over the Kernel's functions with the deferred
entries reaches is, read through its scheduler state and accounts, a
state of the run of `Sched/Defer.lean`**, for some allowances. -/
theorem kdsim {cfg : logic.Config NT NR NP} {P : Params} {g : Nat → Nat} {q0 : Nat}
    (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ)
    {y : KDSt NT NR NP NL NS NE} (h : KDReach cfg P q0 y) :
    ∃ ph, DReach cfg P g q0 ⟨y.x.st, y.late, ph, y.ds⟩ := by
  induction h with
  | boot k0 h0 => exact ⟨fun _ => 0, DReach.boot _ h0⟩
  | step y y' _ hs ih =>
    cases hs with
    | base x x' ds h =>
      exact kstep_any hNT (R := fun st => ∃ ph, DReach cfg P g q0 ⟨st, none, ph, ds⟩)
        (fun _ h => (dreach_basic hq0 h.choose_spec).wf)
        (fun a b h s => ⟨_, DReach.step _ _ h.choose_spec (DStep.base a b _ ds s)⟩) h ih
    | take x t ds ht hk htk hmax =>
      obtain ⟨ph, ih⟩ := ih
      exact ⟨ph, DReach.step _ _ ih (DStep.take x.st t ph ds ht hk htk hmax)⟩
    | ev x x' t ds h hdp hlk =>
      exact kstep_w hNT (R := fun st => ∃ ph, DReach cfg P g q0 ⟨st, some t, ph, ds⟩)
        (fun _ h => (dreach_basic hq0 h.choose_spec).wf)
        (fun a b h s => ⟨_, DReach.step _ _ h.choose_spec (DStep.ev a b t _ ds s)⟩) h hdp hlk ih
    | defer x t u c ds hk hu hpr hrel hnd hc =>
      obtain ⟨ph, ih⟩ := ih
      exact ⟨_, DReach.step _ _ ih (DStep.defer x.st t u c ph ds hk hu hpr hrel hnd hc)⟩
    | drop x t ds =>
      obtain ⟨ph, ih⟩ := ih
      exact ⟨ph, DReach.step _ _ ih (DStep.drop x.st t ph ds)⟩
    | ldisp x t pc c k' ds hk he hc hs =>
      obtain ⟨ph, ih⟩ := ih
      exact ⟨_, DReach.step _ _ ih (DStep.ldisp x.st t c k'.sched ph ds hk he hc (dispatch_eff hs))⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the Kernel's functions with the deferred dispatch
vectors charged.** The statement of `property18L_kernel` for the run
`KDStep`: each deferred entry of a Task with a pending Release takes up
to Δ_dispatch of Kernel time, and the bound is still the response time
`analyse_all` reports. -/
theorem property18D_kernel {cfg : logic.Config NT NR NP}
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
    {y : KDSt NT NR NP NL NS NE}
    (hreach : KDReach cfg (runParams NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val := by
  obtain ⟨ph, hr⟩ := kdsim (g := gOf tasks.val p) hNT (by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega) hreach
  exact property18D tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio
    hbud hDT hKd hL i v hv hsched hr hpos

end P18
