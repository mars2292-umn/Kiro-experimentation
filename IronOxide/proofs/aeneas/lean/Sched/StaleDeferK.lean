import Sched.StaleK
import Sched.StaleDeferLink
open Aeneas Aeneas.Std Result

/-!
# The joined run over the Kernel's own functions (2026-12-11)

`Sched/StaleDefer.lean`'s run (the stale stub's run with the deferred
dispatch vectors charged) stated over the Kernel's functions, as
`Sched/StaleK.lean` does for the stale stub's run:

- `KXStep`: `base`, a transition of `KNStep`; `defer`, the entry of a
  deferred dispatch vector with its time (`XStep.defer`).
- `kxsim`: every such run is a run of `StaleDefer.lean` (`knsim`'s proof,
  over the other run).
- `property18X_kernel_checked`: **Property 18 over the Kernel's functions
  with every Δ_dispatch of R29.3 and R29.4 charged**: the deferred
  dispatch vectors, the second entry of a Job's own vector, the stub entry
  a Job-ending response owes, and the stale stub.

The premises of `KNStep` about the interrupt controller stay premises
here; `Sched/NvicStaleRun.lean` derives them for the run beside an
execution of the pending-bit machine, which has no deferral step with
time yet. Handwritten after `knsim`; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- A state of the run of `StaleK.lean` and the Tasks deferred since the
waiting stub was taken. -/
structure KXSt (NT NR NP NL NS NE : Usize) where
  y : KNSt NT NR NP NL NS NE
  ds : Finset Nat

/-- One transition of the joined run over the Kernel's functions. -/
inductive KXStep (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) :
    KXSt NT NR NP NL NS NE → KXSt NT NR NP NL NS NE → Prop
  | base (y y' : KNSt NT NR NP NL NS NE) (ds : Finset Nat) (h : KNStep cfg P y y') :
      KXStep cfg P q0 ⟨y, ds⟩ ⟨y', if y.late = none then ∅ else ds⟩
  | defer (x : KSt NT NR NP NL NS NE) (t u c : Nat) (owe bud rep : Nat → Bool) (ds : Finset Nat)
      (hk : x.ks = 0) (hu : u < NT.val) (hpr : prio cfg t < prio cfg u)
      (hrel : rel x.k.sched u = 1) (hnd : u ∉ ds) (hc : c ≤ P.Kd) (hpd : c < x.pend u) :
      KXStep cfg P q0 ⟨⟨x, some t, owe, bud, rep⟩, ds⟩
        ⟨⟨{ x with pend := Function.update x.pend u (x.pend u - c), ks := c, kp := NT.val + q0 },
          some t, owe, bud, rep⟩, insert u ds⟩

/-- The states that run reaches from boot. -/
inductive KXReach (cfg : logic.Config NT NR NP) (P : Params) (q0 : Nat) :
    KXSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) :
      KXReach cfg P q0 ⟨⟨KSt.boot k0, none, fun _ => false, fun _ => false, fun _ => false⟩, ∅⟩
  | step (z z' : KXSt NT NR NP NL NS NE) (h : KXReach cfg P q0 z) (hs : KXStep cfg P q0 z z') :
      KXReach cfg P q0 z'

section
variable {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}

/-- A transition of the stale stub's run from a state with no stub
waiting and nothing deferred. -/
theorem XReach.n0 {n n' : NSt NT NR NL} (h : XReach cfg P q0 ⟨n, ∅⟩) (hl : n.x.late = none)
    (s : NStep cfg P n n') : XReach cfg P q0 ⟨n', ∅⟩ := by
  have := XReach.step _ _ h (XStep.base n n' ∅ s)
  rwa [if_pos hl] at this

/-- The same while a stub waits: the deferred Tasks are kept. -/
theorem XReach.ns {n n' : NSt NT NR NL} {ds : Finset Nat} (h : XReach cfg P q0 ⟨n, ds⟩)
    (hl : n.x.late ≠ none) (s : NStep cfg P n n') : XReach cfg P q0 ⟨n', ds⟩ := by
  have := XReach.step _ _ h (XStep.base n n' ds s)
  rwa [if_neg hl] at this

end

set_option maxHeartbeats 1600000 in
/-- **Every state of the joined run over the Kernel's functions is, read
through its scheduler state and accounts, a state of the run of
`Sched/StaleDefer.lean`.** -/
theorem kxsim {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat} (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ) {z : KXSt NT NR NP NL NS NE} (h : KXReach cfg P q0 z) :
    XReach cfg P q0 ⟨⟨⟨z.y.x.st, z.y.late⟩, z.y.owe, z.y.bud, z.y.rep⟩, z.ds⟩ := by
  have okz : ∀ {x : XSt NT NR NL}, XReach cfg P q0 x →
      ∀ b, OweOk (pick3 x.n.owe x.n.bud x.n.rep b) x.n.x.st.s := by
    intro x hx b
    obtain ⟨⟨_, ho, hbo, hro, _⟩, _⟩ := xreach_wf hq0 hx
    rcases b with _ | _ | _
    · exact fun u hu => ho u (hro u hu)
    · exact fun u hu => ho u (hbo u hu)
    · exact ho
  induction h with
  | boot k0 h0 => exact XReach.boot _ h0
  | step z z' _ hs ih =>
    cases hs with
    | defer x t u c owe bud rep ds hk hu hpr hrel hnd hc hpd =>
      exact XReach.step _ _ ih (XStep.defer x.st t u c owe bud rep ds hk hu hpr hrel hnd hc hpd)
    | base y y' ds hs' =>
      cases hs' with
      | base x x' owe bud rep want h hdp hj =>
        have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
        obtain ⟨o', hr, he⟩ := kn_step want hNT
          (R := fun st o => XReach cfg P q0 ⟨⟨⟨st, none⟩, o (some true), o (some false), o none⟩, ∅⟩)
          (fun _ _ h => (xreach_wf hq0 h).1.1)
          (fun _ o h b => by have := okz h b; rcases b with _ | _ | _ <;> exact this)
          (fun a b o h e => XReach.n0 h rfl (NStep.evt a b (o (some true)) (o (some false)) (o none) e))
          (fun st o t s' h hc hr =>
            XReach.n0 h rfl (NStep.clr st none (o (some true)) (o (some false)) (o none) t s' hc hr))
          (fun a b o h j _ g => XReach.n0 h rfl (NStep.job a b (o (some true)) (o (some false)) (o none) j g))
          (o := pick3 owe bud rep) h hdp
          (Or.inr (fun a b o h j g => XReach.n0 h rfl (NStep.job a b (o (some true)) (o (some false)) (o none) j g)))
          hj ih0
        have e1 : o' (some true) = oweK owe want x.k.sched x'.k.sched := funext (he (some true))
        have e2 : o' (some false) = oweK bud want x.k.sched x'.k.sched :=
          funext (he (some false))
        have e3 : o' none = oweK rep want x.k.sched x'.k.sched := funext (he none)
        rw [e1, e2, e3] at hr
        exact hr
      | arr x l owe bud rep t ht hsp =>
        obtain ⟨⟨_, ho, hbo, hro, _⟩, _⟩ := xreach_wf hq0 ih
        have ho' : OweOk owe x.k.sched := ho
        have hb' : OweOk bud x.k.sched := fun u hu => ho u (hbo u hu)
        have hr' : OweOk rep x.k.sched := fun u hu => ho u (hro u hu)
        have e : clip owe x.k.sched = owe := funext fun u => (clip_self ho' u).symm
        have eb : clip bud x.k.sched = bud := funext fun u => (clip_self hb' u).symm
        have er : clip rep x.k.sched = rep := funext fun u => (clip_self hr' u).symm
        cases l with
        | none =>
          have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
          have h1 := XReach.n0 ih0 rfl (NStep.evt x.st _ owe bud rep (EvTr.jarrive x.st t ht hsp))
          dsimp only [KSt.st] at h1 ⊢
          rw [e, eb, er] at h1
          exact h1
        | some t0 =>
          have h1 := XReach.ns ih (by simp)
            (NStep.wevt x.st _ t0 owe bud rep (EvTr.jarrive x.st t ht hsp))
          dsimp only [KSt.st] at h1 ⊢
          rw [e, eb, er] at h1
          exact h1
      | disp x t pc c k' owe bud rep hk hsel hc hs hg =>
        have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
        obtain ⟨he, hmax⟩ := select_some hNT hsel
        exact XReach.n0 ih0 rfl (NStep.dsp x.st _ t.val owe bud rep
          (DTr.dispatch x.st t c k'.sched hk he hc (dispatch_eff hs)) hmax hg)
      | take x t owe bud rep hk htk hmax hown =>
        have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
        exact XReach.n0 ih0 rfl (NStep.take x.st t owe bud rep hk htk hmax hown)
      | ev x x' t owe bud rep want h hdp hlk hj =>
        obtain ⟨o', hr, he⟩ := kn_step want hNT
          (R := fun st o => XReach cfg P q0 ⟨⟨⟨st, some t⟩, o (some true), o (some false), o none⟩, ds⟩)
          (fun _ _ h => (xreach_wf hq0 h).1.1)
          (fun _ o h b => by have := okz h b; rcases b with _ | _ | _ <;> exact this)
          (fun a b o h e => XReach.ns h (by simp) (NStep.wevt a b t (o (some true)) (o (some false)) (o none) e))
          (fun st o u s' h hc hr =>
            XReach.ns h (by simp) (NStep.clr st (some t) (o (some true)) (o (some false)) (o none) u s' hc hr))
          (fun a b o h j wj g =>
            XReach.ns h (by simp) (NStep.wjob a b t (o (some true)) (o (some false)) (o none) j wj g))
          (o := pick3 owe bud rep) h hdp (Or.inl hlk) hj ih
        have e1 : o' (some true) = oweK owe want x.k.sched x'.k.sched := funext (he (some true))
        have e2 : o' (some false) = oweK bud want x.k.sched x'.k.sched :=
          funext (he (some false))
        have e3 : o' none = oweK rep want x.k.sched x'.k.sched := funext (he none)
        rw [e1, e2, e3] at hr
        exact hr
      | bev x l owe bud rep u hq harmed hk c k' hd hrun hrb hc t i hcode hs hb htk hmx =>
        have w := (xreach_wf hq0 ih).1.1
        have hne := none_elig hNT w (hq harmed)
        cases l with
        | none =>
          have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
          have h1 := XReach.n0 ih0 rfl
            (NStep.bev x.st none owe bud rep u c hne hk hd hrun hrb hc hb htk hmx)
          dsimp only [KSt.st] at h1 ⊢
          rw [hs]
          exact h1
        | some t0 =>
          have h1 := XReach.ns ih (by simp)
            (NStep.bev x.st (some t0) owe bud rep u c hne hk hd hrun hrb hc hb htk hmx)
          dsimp only [KSt.st] at h1 ⊢
          rw [hs]
          exact h1
      | ldisp x t pc c k' owe bud rep hk he hc hs =>
        exact XReach.ns ih (by simp)
          (NStep.ldisp x.st t c k'.sched owe bud rep hk he hc (dispatch_eff hs))
      | drop x t owe bud rep he => exact XReach.ns ih (by simp) (NStep.drop x.st t owe bud rep he)
      | repend x t owe bud rep ho => exact XReach.ns ih (by simp) (NStep.repend x.st t owe bud rep ho)
      | stale x t c owe bud rep hk ho hc =>
        exact XReach.ns ih (by simp) (NStep.stale x.st t c owe bud rep hk ho hc)
      | rept x t c owe bud rep hk ho hb hkt hc =>
        exact XReach.ns ih (by simp) (NStep.rept x.st t c owe bud rep hk ho hb hkt hc)
      | rept2 x t c owe bud rep hk ho hr hep hc =>
        exact XReach.ns ih (by simp) (NStep.rept2 x.st t c owe bud rep hk ho hr hep hc)
      | rdrop x t c owe bud rep hk he hc hpd =>
        exact XReach.ns ih (by simp) (NStep.rdrop x.st t c owe bud rep hk he hc hpd)
      | sec x owe bud rep t ht hot hr hjob hre =>
        have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
        exact XReach.n0 ih0 rfl (NStep.sec x.st owe bud rep t ht hot hr hjob hre)
      | sav x owe bud rep t ht hot hjob hrun =>
        have ih0 := XReach.step _ _ ih (XStep.reset _ ds rfl)
        exact XReach.n0 ih0 rfl (NStep.sav x.st owe bud rep t ht hot hjob hrun)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- `property18N_kernel` for the inputs the Analyzer's checks accept. -/
theorem property18X_kernel_checked {cfg : logic.Config NT NR NP}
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
    {z : KXSt NT NR NP NL NS NE}
    (hreach : KXReach cfg (runParams3 NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val) z)
    (hpos : 0 < z.y.x.pend i + z.y.x.run i) :
    ∃ a, z.y.x.jl i = some a ∧ z.y.x.now < a + v.r.val := by
  exact property18X_checked tasks sites p any_fpu windows ds vs tss quiet L hcheck hparams hall
    hlen hNT hcfg hL i v hv hsched
    ⟨_, kxsim hNT (by show NT.val + (NT.val + (NT.val + NT.val))
        < NT.val + (NT.val + (NT.val + (NT.val + 1))); omega) hreach, rfl⟩ hpos

end P18
