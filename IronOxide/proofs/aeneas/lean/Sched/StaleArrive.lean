import Sched.StaleK
import Sched.LateArrive
open Aeneas Aeneas.Std Result

/-! # Arrivals at the Kernel's own instants, over the run with a timed stale stub (2026-12-01)

`Sched/LateArrive.lean` derives the spacing of the Periodic_Tasks' and the
Sporadic_Tasks' arrivals over the run with the 5.8a entry window
(`KLStep`). This file does it over the run of `Sched/StaleK.lean`
(`KNStep`), in which a stale dispatch stub takes time:

- `knstep_rel`: every transition of that run satisfies `SpRel` and
  `NomRel` and changes `jwait` as a transition of `KRun.lean` does (a stub
  taken, re-pended or found stale changes none of them).
- `SNStep`, `SNReach`: the run in which no arrival of a Periodic_Task or a
  Sporadic_Task carries a spacing condition.
- `snreach_knreach`: every such run is a run of `Sched/StaleK.lean`.
- `property18N_sporadic`, `property18N_timed` and their `_checked` forms:
  Property 18 over it.

Handwritten; `snreach_knreach` is `slreach_klreach` over the other run. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- What a transition of the run with a timed stale stub does to the
sporadic timing fields, the nominal instants and `jwait`. -/
theorem knstep_rel {cfg : logic.Config NT NR NP} {P : Params}
    {y y' : KNSt NT NR NP NL NS NE} (h : KNStep cfg P y y') :
    SpRel cfg y.x.k y'.x.k ∧ NomRel cfg y.x.k y'.x.k ∧
    ∀ u, y'.x.jwait u = y.x.jwait u ∨ y'.x.jwait u = true ∨
      (rel y'.x.k.sched u = 1 ∧ rel y.x.k.sched u ≠ 1) := by
  have disp : ∀ {x : KSt NT NR NP NL NS NE} {t : U8} {pc : U32}
      {k' : logic.kernel.Kernel NT NR NP NL NS NE},
      logic.kernel.Kernel.dispatch x.k cfg t pc = ok k' →
      SpRel cfg x.k k' ∧ NomRel cfg x.k k' := by
    intro x t pc k' hs
    obtain ⟨_, _, hrv, _⟩ := start_views (dispatch_eff hs)
    exact ⟨SpRel.kept (dispatch_sp hs)
      (fun u e => by rw [hrv u] at e; split at e <;> omega)
      (fun u _ e => by rw [hrv u] at e; split at e <;> omega),
      NomRel.of_eq (dispatch_tk hs).2⟩
  cases h with
  | base x x' owe bud rep want h hdp hj => exact ⟨kstep_sprel h, kstep_nomrel h, kstep_jwait h⟩
  | arr x l owe bud rep t ht hsp =>
    have h := KStep.jarrive (cfg := cfg) (P := P) x t ht hsp
    exact ⟨kstep_sprel h, kstep_nomrel h, kstep_jwait h⟩
  | disp x t pc c k' owe bud rep hk hsel hc hs hg =>
    exact ⟨(disp hs).1, (disp hs).2, fun _ => Or.inl rfl⟩
  | take x t owe bud rep hk htk hmax hown => exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | ev x x' t owe bud rep want h hdp hlk hj => exact ⟨kstep_sprel h, kstep_nomrel h, kstep_jwait h⟩
  | bev x l owe bud rep u hq harmed hk c k' hd hrun hrb hc t i hcode hs hb htk hmx =>
    have h := KStep.bevent_h (cfg := cfg) (P := P) x hq harmed hk c k' hd hrun hrb hc t i hcode hs
    exact ⟨kstep_sprel h, kstep_nomrel h, kstep_jwait h⟩
  | ldisp x t pc c k' owe bud rep hk he hc hs =>
    exact ⟨(disp hs).1, (disp hs).2, fun _ => Or.inl rfl⟩
  | drop x t owe bud rep he => exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | repend x t owe bud rep ho => exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | stale x t c owe bud rep hk ho hc => exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | rept x t c owe bud rep hk ho hb hkt hc =>
    exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | rept2 x t c owe bud rep hk ho hr hep hc =>
    exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | rdrop x t c owe bud rep hk he hc hpd =>
    exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | sec x owe bud rep t ht hot hr hjob hre =>
    exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩
  | sav x owe bud rep t ht hot hjob hrun =>
    exact ⟨SpRel.refl, NomRel.of_eq rfl, fun _ => Or.inl rfl⟩

/-- One transition of the run with a timed stale stub and the Kernel's
own arrival instants.

- `parrive`, `darrive`: as in `SStep`, with or without a stub waiting.
- `saccept`: as in `SStep`; the transition that accepts the event is any
  transition of this run.
- `other`: any transition of this run that is no arrival of
  a Periodic_Task or a Sporadic_Task. -/
inductive SNStep (cfg : logic.Config NT NR NP) (P : Params) (B : SBase cfg P) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | parrive (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hp : B.periodic t = true)
      (hnow : x.now = B.tk * nomOf x.k t)
      (hfresh : ∀ r, x.jl t = some r → r < x.now) : SNStep cfg P B ⟨x, l, owe, bud, rep⟩ ⟨x.arrive t, l, owe, bud, rep⟩
  | darrive (x : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hs : B.sporadic t = true)
      (hdef : rel x.k.sched t = 2)
      (hnow : x.now = B.tk * duOf x.k t)
      (hfresh : ∀ r, x.jl t = some r → r < x.now) : SNStep cfg P B ⟨x, l, owe, bud, rep⟩ ⟨x.arrive t, l, owe, bud, rep⟩
  | saccept (x y : KSt NT NR NP NL NS NE) (l l' : Option Nat) (owe owe' bud bud' rep rep' : Nat → Bool) (t : Nat) (ht : t < NT.val)
      (hs : B.sporadic t = true)
      (hw : x.jwait t = false)
      (h : KNStep cfg P ⟨x.arrive t, l, owe, bud, rep⟩ ⟨y, l', owe', bud', rep'⟩)
      (hmade : rel x.k.sched t = 0 ∧ rel y.k.sched t = 1)
      (hnow : x.now = B.tk * ldOf y.k t)
      (hjl : ∀ u, u < NT.val → (B.periodic u = true ∨ B.sporadic u = true) →
        y.jl u = (x.arrive t).jl u) : SNStep cfg P B ⟨x, l, owe, bud, rep⟩ ⟨y, l', owe', bud', rep'⟩
  | other (y y' : KNSt NT NR NP NL NS NE) (h : KNStep cfg P y y')
      (hjl : ∀ u, u < NT.val → (B.periodic u = true ∨ B.sporadic u = true) →
        y'.x.jl u = y.x.jl u) : SNStep cfg P B y y'

/-- The states that run reaches from boot. -/
inductive SNReach (cfg : logic.Config NT NR NP) (P : Params) (B : SBase cfg P) :
    KNSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) : SNReach cfg P B ⟨KSt.boot k0, none, fun _ => false, fun _ => false, fun _ => false⟩
  | step (y y' : KNSt NT NR NP NL NS NE) (h : SNReach cfg P B y) (hs : SNStep cfg P B y y') :
      SNReach cfg P B y'

/-- Every such run is a run of `Sched/StaleK.lean`: the spacing of the
arrivals, which that run takes as a condition, holds
(`sreach_kreach` over the run with a timed stale stub). -/
theorem snreach_knreach {cfg : logic.Config NT NR NP} {P : Params} {B : SBase cfg P}
    {y : KNSt NT NR NP NL NS NE} (h : SNReach cfg P B y) :
    KNReach cfg P y ∧ ArrInv cfg P B.toTimeBase y.x ∧ SpInv cfg P B y.x := by
  induction h with
  | boot k0 h0 =>
    refine ⟨KNReach.boot k0 h0, ?_, ?_⟩
    · intro t _ _ r hr
      simp [KSt.boot] at hr
    · intro u hu _
      refine ⟨?_, ?_⟩
      · intro e
        have := (new_views h0).1 u hu
        simp only [KSt.boot] at e
        omega
      · intro r hr
        simp [KSt.boot] at hr
  | step y y' _ hs ih =>
    obtain ⟨hk, hinv, hsp⟩ := ih
    cases hs with
    | parrive x l owe bud rep t ht hp hnow hfresh =>
      dsimp only at hinv hsp ⊢
      refine ⟨KNReach.step _ _ hk (KNStep.arr x l owe bud rep t ht ?_), ?_, ?_⟩
      · intro r hr
        obtain ⟨j, hj⟩ := hinv t ht hp r hr
        have hlt := hfresh r hr
        have hT := B.hT t ht hp
        rw [hnow, hj] at hlt
        rw [hnow, hj]
        have hj1 : 1 ≤ j := by
          rcases Nat.eq_zero_or_pos j with h0 | h0
          · subst h0; simp at hlt
          · exact h0
        have : B.tk * cfgPeriod cfg t ≤ j * (B.tk * cfgPeriod cfg t) := Nat.le_mul_of_pos_left _ hj1
        omega
      · intro u hu hpu r hr
        simp only [KSt.arrive] at hr ⊢
        by_cases hut : u = t
        · subst hut
          simp only [Function.update_self, Option.some.injEq] at hr
          subst hr
          exact ⟨0, by rw [hnow]; simp⟩
        · rw [Function.update_of_ne hut] at hr
          exact hinv u hu hpu r hr
      · intro u hu hsu
        have hut : u ≠ t := by
          rintro rfl
          rw [B.hD _ hsu] at hp
          cases hp
        have := hsp u hu hsu
        simp only [KSt.arrive, Function.update_of_ne hut]
        exact this
    | darrive x l owe bud rep t ht hs hdef hnow hfresh =>
      dsimp only at hinv hsp ⊢
      obtain ⟨I1, I2⟩ := hsp t ht hs
      obtain ⟨hhl, hdu⟩ := I1 hdef
      have hS := B.hS t ht hs
      refine ⟨KNReach.step _ _ hk (KNStep.arr x l owe bud rep t ht ?_), ?_, ?_⟩
      · intro r hr
        obtain ⟨_, b⟩ := I2 r hr
        have hlt := hfresh r hr
        rw [hnow, hdu, Nat.mul_add] at hlt ⊢
        rcases b with b | ⟨_, br⟩
        · omega
        · rw [Nat.mul_add] at br
          omega
      · refine arrinv_step hinv ?_ (NomRel.of_eq rfl)
        intro u hu hpu
        have hut : u ≠ t := by
          rintro rfl
          rw [B.hD _ hs] at hpu
          cases hpu
        simp only [KSt.arrive, Function.update_of_ne hut]
      · intro u hu hsu
        by_cases hut : u = t
        · subst hut
          simp only [KSt.arrive, Function.update_self]
          refine ⟨I1, ?_⟩
          intro r hr
          simp only [Option.some.injEq] at hr
          subst hr
          exact ⟨hhl, Or.inr ⟨rfl, by rw [hnow, hdu]⟩⟩
        · have := hsp u hu hsu
          simp only [KSt.arrive, Function.update_of_ne hut]
          exact this
    | saccept x y l l' owe owe' bud bud' rep rep' t ht hs hw h hmade hnow hjl =>
      dsimp only at hinv hsp ⊢
      have hR := (knstep_rel h).1
      have hN : NomRel cfg (x.arrive t).k y.k := (knstep_rel h).2.1
      have hacc : hlOf y.k t = true ∧
          (hlOf x.k t = true → ldOf x.k t + cfgPeriod cfg t ≤ ldOf y.k t) := by
        rcases hR t ht with ⟨_, _, _, _, h1⟩ | ⟨a, b, _, _⟩ | ⟨_, _, _, _, rne⟩ | ⟨r2, _⟩
        · have := h1 (B.hK t ht hs) hmade.2
          have := hmade.1
          simp only [KSt.arrive] at *
          omega
        · exact ⟨a, b⟩
        · exact absurd hmade.2 rne
        · have := hmade.1
          simp only [KSt.arrive] at *
          omega
      have hS := B.hS t ht hs
      refine ⟨KNReach.step _ _ (KNReach.step _ _ hk (KNStep.arr x l owe bud rep t ht ?_)) h, ?_, ?_⟩
      · intro r hr
        obtain ⟨a, b⟩ := (hsp t ht hs).2 r hr
        rcases b with b | ⟨bj, _⟩
        · have hsp2 := hacc.2 a
          have : B.tk * (ldOf x.k t + cfgPeriod cfg t) ≤ B.tk * ldOf y.k t :=
            Nat.mul_le_mul_left _ hsp2
          rw [Nat.mul_add] at this
          rw [hnow]
          omega
        · rw [hw] at bj
          cases bj
      · refine arrinv_step hinv ?_ hN
        intro u hu hpu
        have hut : u ≠ t := by
          rintro rfl
          rw [B.hD _ hs] at hpu
          cases hpu
        rw [hjl u hu (Or.inl hpu)]
        simp only [KSt.arrive, Function.update_of_ne hut]
      · intro u hu hsu
        rw [hjl u hu (Or.inr hsu)]
        by_cases hut : u = t
        · subst hut
          simp only [KSt.arrive, Function.update_self]
          refine ⟨?_, ?_⟩
          · intro e
            have := hmade.2
            omega
          · intro r hr
            simp only [Option.some.injEq] at hr
            subst hr
            exact ⟨hacc.1, Or.inl (Nat.le_of_eq hnow)⟩
        · have hj := (knstep_rel h).2.2 u
          simp only [KSt.arrive, Function.update_of_ne hut] at hj ⊢
          exact spat_step (hsp u hu hsu) (hR u hu) (B.hK u hu hsu) hj
    | other y y' h hjl =>
      refine ⟨KNReach.step _ _ hk h, ?_, ?_⟩
      · exact arrinv_step hinv (fun u hu hpu => hjl u hu (Or.inl hpu)) (knstep_rel h).2.1
      · intro u hu hsu
        rw [hjl u hu (Or.inr hsu)]
        exact spat_step (hsp u hu hsu) ((knstep_rel h).1 u hu) (B.hK u hu hsu) ((knstep_rel h).2.2 u)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the run with a timed stale stub and the Kernel's
own arrival instants.** `property18_sporadic` for the run of
`Sched/StaleK.lean`, with the hypotheses of `property18N`. -/
theorem property18N_sporadic {cfg : logic.Config NT NR NP}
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
    (B : SBase cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : SNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) B y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18N_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio
    hbud hDT hKd hL i v hv hsched (snreach_knreach hreach).1 hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the run with a timed stale stub and the
Periodic_Tasks' nominal instants.** `property18_timed` for the run of `Sched/StaleK.lean`:
`property18N_sporadic` with no Task marked sporadic. -/
theorem property18N_timed {cfg : logic.Config NT NR NP}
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
    (B : TimeBase cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : SNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) B.plain y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18N_sporadic tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio
    hbud hDT hKd hL B.plain i v hv hsched hreach hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- `property18N_sporadic` for the inputs the Analyzer's checks accept. -/
theorem property18N_sporadic_checked {cfg : logic.Config NT NR NP}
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
    (B : SBase cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : SNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) B y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18N_sporadic tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
    (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL B i v hv hsched
    hreach hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- `property18N_timed` for the inputs the Analyzer's checks accept. -/
theorem property18N_timed_checked {cfg : logic.Config NT NR NP}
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
    (B : TimeBase cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    {y : KNSt NT NR NP NL NS NE}
    (hreach : SNReach cfg (runParams NT.val tasks.val sites.val p windows.val L) B.plain y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18N_sporadic_checked tasks sites p any_fpu windows ds vs tss quiet L hcheck hparams hall
    hlen hNT hcfg hL B.plain i v hv hsched hreach hpos

end P18
