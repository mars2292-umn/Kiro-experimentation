import Sched.NvicLate
import Sched.NoEnable
import Sched.DeferK
open Aeneas Aeneas.Std Result

/-!
# The machine with the window, the deferred entries charged (2026-12-03)

`Sched/NvicLate.lean` proves Property 18 for the machine in which a
dispatch stub can be interrupted at its entry instruction; a dispatch
vector taken inside that window is deferred, and the run that follows the
machine charges that entry nothing. This file follows the same machine by
the run of `Sched/DeferK.lean`, which charges it:

- `MStepD`: `MStepL` with three statements more on a nested entry (below).
- `FollowsDefer`: the model's side, `FollowsLate` and one field for the
  deferred entry.
- `execd_kdreach`: every execution of the machine is followed by that run.
  A nested entry of a dispatch vector whose Task has a pending Release is
  a `defer` transition. Its conditions are proven here: the Task is one of
  the configuration's (`hbt`), its Priority is above the stub's Task's
  (`habove`), and its vector has not been deferred in this window
  (`DsOff`: a deferred vector is disabled when its entry returns and no
  nested entry enables it, `Sched/NoEnable.lean`, so the controller cannot
  have taken it).
- `property18_window_charged`: **Property 18 at every state of such an
  execution, the deferred entries charged.**

**Assumed**, beside what `property18_window` assumes: on a nested entry,
that the controller took a dispatch vector only while it was enabled, that
the exception entry set no enable bit of a dispatch vector, and that a
dispatch vector taken inside the window is of a Task of a Priority above
the stub's Task's (HW-05 and the controller's priority rule with A3; the
first two are those of `Sched/LateCount.lean`); and the model's side of
the entry (`FollowsDefer.defer`: it begins with no Kernel section in
progress and takes at most Δ_dispatch). **Not charged**: a nested entry of
a dispatch vector whose Task has no pending Release when the entry
returns (a stale pending bit); the run takes no transition for it.
`execd_kdreach` and the machine's definition are generated from
`Sched/NvicLate.lean`'s text; the `wnest` case is written here.

The calls asked of the run (2026-12-11, evening): the `Follows*`
structures take a relation `G` of the transitions asked of the run
(`Sched/EntryRun.lean`). The theorems stated before that date are stated
with every transition in `G` (`fun _ _ => True`) and say what they said;
`execd_kdreach_g`, `property18_window_charged_g` are the theorems for one execution, with an invariant and a
relation for each position (`RunG`, `StepOk`), from one step lemma that
serves both.

Handwritten otherwise; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- While a stub waits, the run with the deferred entries follows
transitions that grow no stack. -/
theorem KWSteps.kdreach {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}
    {x y : KSt NT NR NP NL NS NE} (h : KWSteps cfg P x y) {t : Nat} {ds : Finset Nat}
    (hx : KDReach cfg P q0 ⟨x, some t, ds⟩) : KDReach cfg P q0 ⟨y, some t, ds⟩ := by
  induction h with
  | refl => exact hx
  | step y z _ hs hdp hlk ih => exact KDReach.step _ _ ih (KDStep.ev y z t ds hs hdp hlk)

/-- While no stub waits, it follows any transitions of the run. -/
theorem KSteps.kdreach {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat}
    {x y : KSt NT NR NP NL NS NE} (h : KSteps cfg P x y) {ds : Finset Nat}
    (hx : KDReach cfg P q0 ⟨x, none, ds⟩) : KDReach cfg P q0 ⟨y, none, ds⟩ := by
  induction h with
  | refl => exact hx
  | step y z _ hs ih => exact KDReach.step _ _ ih (KDStep.base y z ds hs)

theorem kdreach_wf {cfg : logic.Config NT NR NP} {P : Params} {q0 : Nat} (hNT : NT.val ≤ 256)
    (hq0 : q0 < P.NQ) {y : KDSt NT NR NP NL NS NE} (h : KDReach cfg P q0 y) :
    Wf cfg P y.x.st :=
  (dreach_basic hq0 (kdsim (g := fun _ => 0) hNT hq0 h).choose_spec).wf

/-- **The model's side of a deferred entry**, beside `FollowsLate`: the
entry of a dispatch vector whose Task has a pending Release, taken while
a stub waits, begins with no Kernel section in progress and takes at most
Δ_dispatch, on the account of event source `q0`. `G` is the relation of
the transitions asked of the run (2026-12-11); `defer` names no call of the
Kernel and has no such premise. -/
structure FollowsDefer (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (P : Params) (q0 : Nat) : Prop where
  late : FollowsLate I G cfg P
  defer : ∀ (x : KSt NT NR NP NL NS NE) (u : Nat), I x → rel x.k.sched u = 1 →
    ∃ (x1 : KSt NT NR NP NL NS NE) (c : Nat), KWSteps cfg P x x1 ∧ x1.k = x.k ∧ x1.ks = 0 ∧
      c ≤ P.Kd ∧ I { x1 with ks := c, kp := NT.val + q0 }

/-- The dispatch vector of every Task of `ds` is disabled while the Kernel
is not in the safe state. -/
def DsOff (ti : arch.cm4.entry.Tables T) (tables : T) (pv : A → PV)
    (σ : MS NT NR NP NL NS NE A) (ds : Finset Nat) : Prop :=
  ∀ u ∈ ds, ∃ (v : U16) (u8 : U8), u8.val = u ∧
    ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch u8) ∧
    (σ.safe = false → (pv σ.hw).en v.val = false)

/-- One step of the machine with the window, as `MStepL`
(`Sched/NvicLate.lean`), with three statements more on a nested entry
(`wnest`): the controller took a dispatch vector only while its enable bit
was set (`hen`), the exception entry set no enable bit of a dispatch
vector (`hne`), and a dispatch vector taken inside the window is of a Task
of a Priority above the stub's Task's (`habove`: the controller's priority
rule with A3, not derived here). -/
inductive MStepD (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop
  | plain (σ σ' : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (h : MStep ki ai ti tables hv pv group σ σ') :
      MStepD ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨σ', none, a'⟩
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hdv : DV ti tables n) (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) :
      MStepD ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨{ σ with hw := hw1 }, some n, a'⟩
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hen : DV ti tables (vecOf ipsr).val → (pv σ.hw).en (vecOf ipsr).val = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (habove : ∀ (m : U16) (s u : U8), m.val = n →
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch s) →
        ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch u) →
        prio σ.b.cfg s.val < prio σ.b.cfg u.val) :
      MStepD ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, some n, st'⟩
  | wcore (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a')) :
      MStepD ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, none, a'⟩
  -- 2026-12-03: the entry's observation of the time base (`observe_core`),
  -- taken by the shell of an entry inside the window before its core.
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStepD ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', σ.hw, false⟩, some n, a⟩

/-- The states an execution of that machine reaches from `σ1`. -/
inductive ExecD (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Prop
  | first (a : arch.cm4.plan.ArchState) : ExecD ki ai ti tables hv pv group σ1 ⟨σ1, none, a⟩
  | step (τ τ' : MSL NT NR NP NL NS NE A) (h : ExecD ki ai ti tables hv pv group σ1 τ)
      (hs : MStepD ki ai ti tables hv pv group τ τ') : ExecD ki ai ti tables hv pv group σ1 τ'


set_option maxHeartbeats 3200000 in
/-- **The run with the deferred entries follows one step of the machine
with the window** whose calls are in `G`: what `execd_kdreach` states of a
state of an execution holds of the next. -/
theorem mstepd_follows [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ τ' : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (F : FollowsHw I G σ1.b.cfg P) (FD : FollowsDefer I G σ1.b.cfg P q0)
    (hs : MStepD ki ai ti tables hv pv group τ τ')
    (hG : EOkD G σ1.b.cfg τ.σ.b.kernel τ'.σ.b.kernel)
    (ih : τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KDSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 y ∧ y.x.k = τ.σ.b.kernel ∧ I y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n) ∧
        DsOff ti tables pv τ.σ y.ds)) :
    τ'.σ.b.cfg = σ1.b.cfg ∧ Quieted τ'.σ.b.cfg τ'.σ.b.kernel ∧
    ∃ y : KDSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 y ∧ y.x.k = τ'.σ.b.kernel ∧ I y.x ∧
      (τ'.w = none → y.late = none ∧ (τ'.σ.safe = false → Inv ti tables hv pv vector τ'.σ)) ∧
      (∀ n, τ'.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ'.σ.safe = false → InvW ti tables hv pv vector τ'.σ τ'.ast n) ∧
        DsOff ti tables pv τ'.σ y.ds) := by
  obtain ⟨c, q, ⟨x, late, dset⟩, hy, hk, hix, hnone, hsome⟩ := ih
  dsimp only at hk hix hnone hsome
  have wf : Wf σ1.b.cfg P x.st := kdreach_wf hNT hq0 hy
  cases hs with
  | plain σ σ' a a' hm =>
    obtain ⟨hlate, hinv⟩ := hnone rfl
    dsimp only at hlate c q hk hinv hG
    subst hlate
    have hsafe : σ.safe = false := by cases hm <;> assumption
    have hi := hinv hsafe
    obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
      mstep_follows_w hb hNT hl hvo htab F wf hk c hix (c ▸ q) hi hm hG
    have hr' := hsteps.kdreach hy
    have q' : Quieted σ'.b.cfg σ'.b.kernel := by
      rcases mstep_coreret hm with e | hcr
      · rw [e]; exact q
      · exact coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    refine ⟨c', q', ⟨y', none, dset⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
      (fun n hn => by cases hn)⟩
    have w' : Wf σ1.b.cfg P y'.st := kdreach_wf hNT hq0 hr'
    exact mstep_inv hb hNT hl hvo htab wf (by rw [← hk]) c w' (by rw [← hyk]) hi hm hs'
  | wtake σ a a' hsf n hn0 hsel hdv hw1 ht =>
    obtain ⟨hlate, hinv⟩ := hnone rfl
    dsimp only at hlate c q hk hinv
    subst hlate
    have hi := hinv hsf
    obtain ⟨m, t, hmn, hbnd⟩ := hdv
    have htn : t.val < NT.val := hbt m t hbnd
    have hvt : vector t.val = n := (htab.bind_vec m t hbnd).trans hmn
    have hws : x.st.s = σ.b.kernel.sched := by rw [← hk]
    obtain ⟨htk, hmax⟩ := take_of_inv (group := group) hNT wf hws c hl hvo hi htn (hvt ▸ hsel)
    obtain ⟨y1, hs1, hk1, hi1', hks⟩ := FD.late.rest x t.val hix htk
    have hr1 := hs1.kdreach hy
    have hr2 : KDReach σ1.b.cfg P q0 ⟨y1, some t.val, ∅⟩ :=
      KDReach.step _ _ hr1 (KDStep.take y1 t.val dset htn hks (hk1 ▸ htk) (hk1 ▸ hmax))
    exact ⟨c, q, ⟨y1, some t.val, ∅⟩, hr2, hk1.trans hk, hi1', (fun hn => by cases hn),
      (fun n' hn' => by
        cases hn'
        exact ⟨m, t, hmn, hbnd, rfl, (fun _ => invw_take hi ht hn0),
          (fun u hu => absurd hu (Finset.notMem_empty u))⟩)⟩
  | wobs σ n a hsf b' he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hD⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hD hG
    subst hlate
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _, _, n1, _, _, hko⟩ := bobserve_k ho
    have Fw : FollowsWin I G σ.b.cfg P := c ▸ FD.late.win
    have hko' : logic.kernel.Kernel.observe σ.b.kernel σ1.b.cfg n1 = ok b'.kernel := by
      rw [← c]; exact hko
    have fw : FolW I σ.b.cfg P x b'.kernel := by
      rcases hG.observe hko' with e | g
      · rw [e, ← hk]; exact FolW.here hix
      · exact Fw.observe x n1 b'.kernel hix (by rw [hk]; exact g) (by rw [hk]; exact hko)
    obtain ⟨y', hsteps, hyk, hy'⟩ := fw
    rw [c] at hsteps
    exact ⟨hcf.trans c, bobserve_quieted ho q, ⟨y', some t.val, dset⟩, hsteps.kdreach hy, hyk,
      hy', (fun hn => by cases hn), (fun n' hn' => by
        cases hn'
        exact ⟨m, t, hmn, hbnd, rfl, (fun _ => obs_invw (hW hsf) ho),
          (fun u hu => by
            obtain ⟨v, u8, e1, e2, e3⟩ := hD u hu
            exact ⟨v, u8, e1, e2, fun _ => e3 hsf⟩)⟩)⟩
  | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he hen' hne habove =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hD⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hD hG
    subst hlate
    have hen : En ki ENTRYQ σ.b b' := by
      rcases irq_entry_core_task ki ai ti he with hen | ⟨_, _, hthr, _⟩
      · exact hen.mono (by decide)
      · exact absurd her hthr
    have Fw : FollowsWin I G σ.b.cfg P := c ▸ FD.late.win
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, st2, ipsr, psp, control, er, _, he⟩)
    have hf : b'.cfg = σ.b.cfg ∧ FolW I σ.b.cfg P x b'.kernel := by
      rcases hG with hG | hG
      · exact en_follows_qw hb Fw hen (by rw [c]; exact hG) true hix hk (fun _ => q)
      · exact ⟨(coreret_ksh (ai := ai) (ti := ti) hb hcr).1,
          Direct.folw (by rw [hk, c]; exact hG) Fw.observe hix⟩
    obtain ⟨c', y', hsteps, hyk, hy'⟩ := hf
    rw [c] at hsteps
    have q' : Quieted b'.cfg b'.kernel :=
      coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    have hr' := hsteps.kdreach hy
    have hint := dv_intake htab
    have hkeepD : DsOff ti tables pv ⟨b', hw', safe⟩ dset := by
      intro u hu
      obtain ⟨v, u8, e1, e2, e3⟩ := hD u hu
      refine ⟨v, u8, e1, e2, fun _ => ?_⟩
      have hdv : DV ti tables v.val := ⟨v, u8, rfl, e2⟩
      exact off_kept (irq_entry_core_nested_ne (D := DV ti tables) (pv := pv) hint her he) hdv
        (off_kept (fun m hm => hne m hm) hdv (e3 hsf))
    have hWn : safe = false → InvW ti tables hv pv vector ⟨b', hw', safe⟩ st2 n := by
      intro hs'
      subst hs'
      exact invw_nest hb hNT htab (hW hsf) ht hm0 her he
    by_cases hdu : ∃ u : U8, ti.binding tables (vecOf ipsr)
        = ok (arch.cm4.entry.Binding.Dispatch u) ∧ rel b'.kernel.sched u.val = 1
    · obtain ⟨u, hbu, hru⟩ := hdu
      have hdvu : DV ti tables (vecOf ipsr).val := ⟨vecOf ipsr, u, rfl, hbu⟩
      obtain ⟨x1, cc, hs1, hx1k, hx1ks, hcc, hix1⟩ :=
        FD.defer y' u.val hy' (by rw [hyk]; exact hru)
      have hr1 := hs1.kdreach hr'
      have hnotin : u.val ∉ dset := by
        intro hin
        obtain ⟨v, u8, e1, e2, e3⟩ := hD u.val hin
        have hu8 : u8 = u := by scalar_tac
        subst hu8
        have h1v := htab.bind_vec v u8 e2
        have h2v := htab.bind_vec (vecOf ipsr) u8 hbu
        have hon : (pv σ.hw).en v.val = true := by
          rw [← h1v, h2v]; exact hen' hdvu
        rw [e3 hsf] at hon
        cases hon
      have hpr : prio σ1.b.cfg t.val < prio σ1.b.cfg u.val := by
        rw [← c]; exact habove m t u hmn hbnd hbu
      have hr2 := KDReach.step _ _ hr1 (KDStep.defer x1 t.val u.val cc dset hx1ks
        (hbt _ u hbu) hpr (by rw [hx1k, hyk]; exact hru) hnotin hcc)
      refine ⟨c'.trans c, q', ⟨{ x1 with ks := cc, kp := NT.val + q0 }, some t.val,
        insert u.val dset⟩, hr2, hx1k.trans hyk, hix1, (fun hn => by cases hn), ?_⟩
      intro n' hn'
      cases hn'
      refine ⟨m, t, hmn, hbnd, rfl, hWn, ?_⟩
      intro w hw
      rcases Finset.mem_insert.mp hw with e | hw'
      · refine ⟨vecOf ipsr, u, e.symm, hbu, fun hs' => ?_⟩
        rcases irq_entry_core_nested_off (D := DV ti tables) (pv := pv) hint her hbu hdvu he
          with ho | hf
        · have := overflow_safe (pv := pv) hb hNT htab ho
          dsimp only at hs'
          rw [this] at hs'
          cases hs'
        · exact hf
      · exact hkeepD w hw'
    · exact ⟨c'.trans c, q', ⟨y', some t.val, dset⟩, hr', hyk, hy', (fun hn => by cases hn),
        (fun n' hn' => by cases hn'; exact ⟨m, t, hmn, hbnd, rfl, hWn, hkeepD⟩)⟩
  | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW, _⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hG
    subst hlate
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, a', ipsr, psp, control, er, _, he⟩)
    have q' : Quieted b'.cfg b'.kernel :=
      coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    have Fn : FollowsNone I G σ.b.cfg P := c ▸ F.toFollowsNone
    have hdrop : KDReach σ1.b.cfg P q0 ⟨x, none, dset⟩ :=
      KDReach.step _ _ hy (KDStep.drop x t.val dset)
    have fin : ∀ (y' : KSt NT NR NP NL NS NE), KDReach σ1.b.cfg P q0 ⟨y', none, dset⟩ →
        y'.k = b'.kernel → I y' → b'.cfg = σ1.b.cfg →
        b'.cfg = σ1.b.cfg ∧ Quieted b'.cfg b'.kernel ∧
        ∃ y : KDSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 y ∧ y.x.k = b'.kernel ∧ I y.x ∧
          ((none : Option Nat) = none → y.late = none ∧
            (safe = false → Inv ti tables hv pv vector ⟨b', hw', safe⟩)) ∧
          (∀ n, (none : Option Nat) = some n → ∃ (m : U16) (t : U8), m.val = n ∧
            ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧
            y.late = some t.val ∧
            (safe = false → InvW ti tables hv pv vector ⟨b', hw', safe⟩ a' n) ∧
            DsOff ti tables pv ⟨b', hw', safe⟩ y.ds) := by
      intro y' hr' hyk hy' c'
      refine ⟨c', q', ⟨y', none, dset⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
        (fun n hn => by cases hn)⟩
      subst hs'
      exact inv_core hb hNT hvo htab wf (by rw [← hk]) c (hW hsf) hev hip her he
    rcases hG with hG | hG
    swap
    · obtain ⟨y', hsteps, hyk, hy'⟩ :=
        Direct.fol (by rw [hk, c]; exact hG) Fn.observe hix
      rw [c] at hsteps
      exact fin y' (hsteps.kdreach hdrop) hyk hy'
        ((coreret_ksh (ai := ai) (ti := ti) hb hcr).1.trans c)
    have hG' : EOk G σ.b.cfg σ.b.kernel b'.kernel := by rw [c]; exact hG
    rcases irq_entry_core_task ki ai ti he with hen | ⟨t', hbnd', hthr, pc, bm, hd, hen⟩
    · obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
        en_follows_q hb Fn (hen.mono (by decide)) hG' true hix hk (fun _ => q)
      rw [c] at hsteps
      exact fin y' (hsteps.kdreach hdrop) hyk hy' (c'.trans c)
    · have hmv : m = vecOf ipsr := by scalar_tac
      subst hmv
      have htt : t = t' := by
        rw [hbnd] at hbnd'
        have e := ok_inj hbnd'
        injection e with e
      subst htt
      obtain ⟨cm, k1, rr, hdk, hset⟩ := bound_dispatch_elig hb hd
      -- the entry read as a path: the dispatch with its `settle`, then the rest
      have hd' : k1 = σ.b.kernel ∨ (σ.b.kernel.started = true ∧
          ∃ t pc, logic.kernel.Kernel.dispatch σ.b.kernel σ.b.cfg t pc = ok k1) := by
        rcases hdk with rfl | ⟨hst, _, hdk⟩
        · exact Or.inl rfl
        · exact Or.inr ⟨hst, t, pc, hdk⟩
      have kw : KW σ.b.cfg .dispatch σ.b.kernel bm.kernel := ⟨k1, rr, hd', hset⟩
      have henq : En ki ENTRYQ bm b' := hen.mono (by decide)
      obtain ⟨ls0, d0⟩ : ∃ ls, KSh σ.b.cfg ls bm.kernel b'.kernel := by
        obtain ⟨ls, _, hs⟩ := henq
        obtain ⟨_, d⟩ := sh_ksh hb hs
        exact ⟨ls, cm ▸ d⟩
      have hGm : EOk G bm.cfg bm.kernel b'.kernel := by
        rw [cm]
        exact fun ls a b h => hG' (.dispatch :: ls) a b (.tail _ _ _ bm.kernel _ kw h)
      have g2 : G k1 bm.kernel :=
        hG' (.dispatch :: ls0) _ _ (.head _ _ _ bm.kernel _ (.dsettle _ k1 _ rr hd' hset) d0)
      have gd : σ.b.kernel.started = true →
          logic.kernel.Kernel.dispatch σ.b.kernel σ.b.cfg t pc = ok k1 → G x.k k1 := by
        intro hst hdk
        rw [hk]
        exact hG' (.dispatch :: ls0) _ _
          (.head _ _ _ bm.kernel _ (.dispatch _ k1 _ rr t pc hst hdk hset) d0)
      have Fm : FollowsNone I G bm.cfg P := cm ▸ Fn
      have rest : ∀ (z : KSt NT NR NP NL NS NE), KDReach σ1.b.cfg P q0 ⟨z, none, dset⟩ →
          z.k = k1 → I z →
          b'.cfg = σ1.b.cfg ∧
            ∃ y', KDReach σ1.b.cfg P q0 ⟨y', none, dset⟩ ∧ y'.k = b'.kernel ∧ I y' := by
        intro z hz hzk hiz
        subst hzk
        obtain ⟨z1, hs1, hz1k, hz1⟩ := Fn.settle z rr bm.kernel hiz g2 hset
        rw [c] at hs1
        obtain ⟨c', z2, hs2, hz2k, hz2⟩ :=
          en_follows_q hb Fm henq hGm false hz1 hz1k (fun e => by cases e)
        rw [cm, c] at hs2
        exact ⟨(c'.trans cm).trans c, z2, hs2.kdreach (hs1.kdreach hz), hz2k, hz2⟩
      rcases hdk with rfl | ⟨hst, hel, hdk⟩
      · obtain ⟨c', y', hr', hyk, hy'⟩ := rest x hdrop hk hix
        exact fin y' hr' hyk hy' c'
      · have g := gd hst hdk
        rw [← hk] at hst hel hdk
        rw [c] at hel hdk
        obtain ⟨x1, cc, hs1, hx1k, hx1ks, hcc, hix1⟩ :=
          FD.late.ldisp x t pc k1 hix g hst hel hdk
        have hr1 := hs1.kdreach hy
        have hr2 := KDReach.step _ _ hr1
          (KDStep.ldisp x1 t pc cc k1 dset hx1ks (hx1k ▸ hel) hcc (hx1k ▸ hdk))
        obtain ⟨c', y', hr', hyk, hy'⟩ := rest _ hr2 rfl hix1
        exact fin y' hr' hyk hy' c'

/-- **An execution of the machine with the window is followed by the run
with the deferred entries**: `execl_klreach` for `MStepD`, with the Tasks
whose vector was deferred in the window carried along (`DsOff`: each such
vector is disabled, so the controller does not take it again). Stated for
the run that follows every call the Kernel accepts (the relation
`fun _ _ => True`); `execd_kdreach_g` is the statement for the calls an
execution makes. -/
theorem execd_kdreach [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P)
    (FD : FollowsDefer I (fun _ _ => True) σ1.b.cfg P q0)
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecD ki ai ti tables hv pv group σ1 τ) :
    τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KDSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 y ∧ y.x.k = τ.σ.b.kernel ∧ I y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n) ∧
        DsOff ti tables pv τ.σ y.ds) := by
  induction h with
  | first a0 =>
    exact ⟨rfl, new_quieted h1, ⟨KSt.boot σ1.b.kernel, none, ∅⟩, KDReach.boot σ1.b.kernel h1, rfl, hI,
      fun _ => ⟨rfl, fun _ => hi1⟩, (fun n hn => by cases hn)⟩
  | step τ τ' hex hs ih =>
    exact mstepd_follows hb hNT hq0 hl hvo htab hbt F FD hs eokd_true ih

/-- **The same for an execution whose calls are named** (2026-12-11): an
execution of `m` steps of the machine `MStepD` from `σ1`, each with its
calls in `G` and its states handed on (`StepOk`), under
`FollowsHw (I n) (G n)` and `FollowsDefer (I n) (G n)` for each position. -/
theorem execd_kdreach_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P)
    (FD : ∀ n, FollowsDefer (I n) (G n) σ1.b.cfg P q0)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepD ki ai ti tables hv pv group)
      (fun n τ τ' => StepOk I G σ1.b.cfg n τ.σ.b.kernel τ'.σ.b.kernel) ⟨σ1, none, a0⟩ m τ) :
    τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KDSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 y ∧ y.x.k = τ.σ.b.kernel ∧ I m y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n) ∧
        DsOff ti tables pv τ.σ y.ds) := by
  induction h with
  | first =>
    exact ⟨rfl, new_quieted h1, ⟨KSt.boot σ1.b.kernel, none, ∅⟩, KDReach.boot σ1.b.kernel h1, rfl, hI,
      fun _ => ⟨rfl, fun _ => hi1⟩, (fun n hn => by cases hn)⟩
  | next n τ τ' _ hs ho ih =>
    obtain ⟨c, q, y, hy, hk, hi, r⟩ :=
      mstepd_follows hb hNT hq0 hl hvo htab hbt (F n) (FD n) hs ho.1 ih
    exact ⟨c, q, y, hy, hk, ho.2 y.x hi hk, r⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window, the deferred entries charged.** As `property18_window`, for the
machine `MStepD` and the model's side `FollowsDefer`: a nested entry of a
dispatch vector whose Task has a pending Release is a `defer` transition
of the run, which takes up to Δ_dispatch, and the bound is the response
time `analyse_all` reports. -/
theorem property18_window_charged [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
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
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val))
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecD ki ai ti tables hv pv group σ1 τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execd_kdreach hb hNT (by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega) hl hvec htab hbt h1 hi1 F FD hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18D_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window, the deferred entries charged, whose calls are named**
(2026-12-11). As `property18_window_charged`, for an execution of `m`
steps each with its calls in `G` and its states handed on (`StepOk`). -/
theorem property18_window_charged_g [HSpec ai hv] [PSpec ai pv]
    {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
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
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : ∀ n, FollowsDefer (I n) (G n) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepD ki ai ti tables hv pv group)
      (fun n τ τ' => StepOk I G σ1.b.cfg n τ.σ.b.kernel τ'.σ.b.kernel) ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execd_kdreach_g hb hNT (by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega) hl hvec htab hbt h1 hi1 F FD hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18D_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

end P18
