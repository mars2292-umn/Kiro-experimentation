import Sched.NvicPending
import Sched.SafeLoop
import Sched.LateK
import Sched.Deferred
open Aeneas Aeneas.Std Result

/-! # The entry window in the pending-bit machine (2026-11-30)

`Sched/NvicPending.lean`'s machine takes every entry from Thread mode and
calls its core on the Kernel state the exception was taken on. Here the
machine has the execution of Verification_Plan 5.8a as well (`MStepL`):

- `wtake`: the controller takes a dispatch vector from Thread mode, as in
  `irq`; its core is not called yet (the stub is at its entry instruction).
- `wnest`: while the stub waits, an interrupt entry taken from Handler
  mode: the exception entry clears the pending bit of its number and no
  other bit of a dispatch vector (`TakeHw`), and `irq_entry_core` is called
  with bit 3 of the return word clear, on the Kernel state and the record
  of deferred vectors as they stand.
- `wcore`: the stub's core: `irq_entry_core` with the stub's exception
  number and a return word that says Thread mode, on the Kernel state and
  the record the nested entries left, after what the peripherals did to
  the hardware meanwhile (`EnvHw`).
- `plain`: every step of `MStep` while no stub waits.

A machine state carries the record of deferred dispatch vectors
(`ArchState`) through the window: a dispatch vector taken inside it is
disabled and recorded, and the stub's core enables and pends every
recorded vector before anything else (`Sched/Deferred.lean`).

**Derived.**
- `take_of_inv`: where the invariant of `NvicPending.lean` holds, the
  vector the controller selects from Thread mode is one it can take
  (`Tk`), and no eligible Task has a Priority above its Task's: what
  `KLStep.take` asks. The Task need not be eligible.
- `InvW`, the invariant inside the window (`invw_take`, `invw_nest`):
  BASEPRI is the Kernel state's; the Kernel is started and not in the safe
  state; every dispatch vector is enabled or recorded; the vector of the
  Task `Sched::select` returns is pending, or recorded, or the stub's own.
- `inv_core`: **the invariant of `NvicPending.lean` holds again at the
  state the stub's core leaves.** After its loop every dispatch vector is
  enabled and the selection's vector is pending or the stub's own; if the
  core dispatches its Task, `Sched::select` then returns the Task it
  returned before, or none (`select_after_start`).
- `execl_klreach`: the run of `Sched/LateK.lean` follows every execution
  of this machine, and the invariants hold at every state of it.
- `property18_window`: Property 18 at every state of such an execution.

**Assumed beside what `NvicPending.lean` assumes.**
- `FollowsLate`: the model's side of the window, call by call, as
  `FollowsHw` is for the other entries: the calls of a nested entry are
  followed by transitions after which the stack and the lock stack have
  not grown (`win`); the Kernel section in progress ends before the stub
  is taken (`rest`); the stub's dispatch is at most Δ_dispatch (`ldisp`).
- `hbt`: the tables bind dispatch vectors to Tasks of the configuration.
- The steps' statements about the hardware (`TakeHw` at `wtake` and
  `wnest`, `EnvHw` at `wcore`), that no exception has the number 0, and
  that the entries of an execution are these steps. `wnest` says nothing
  of which exception the controller takes inside the window; nothing here
  depends on it.

The calls asked of the run (2026-12-11, evening): the `Follows*`
structures take a relation `G` of the transitions asked of the run
(`Sched/EntryRun.lean`). The theorems stated before that date are stated
with every transition in `G` (`fun _ _ => True`) and say what they said;
`execl_klreach_g`, `property18_window_g` are the theorems for one execution, with an invariant and a
relation for each position (`RunG`, `StepOk`), from one step lemma that
serves both.

Handwritten; `mstep_follows_w` is `mstep_follows` with the structure
invariant given in place of the run's reachability; the `_w` lemmas are
those of `NvicPending.lean` for `FolW`; `last_sel` is the body of
`inv_last`. No `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-! ## The take -/

/-- **What the controller's choice says of the stub's Task.** Where the
invariant holds, the dispatch vector the controller selects against the
execution priority of Thread mode is one whose Task's Priority is above
the System_Ceiling and the Job on top, and no eligible Task has a higher
Priority (its vector would be pending, enabled and more urgent). -/
theorem take_of_inv {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    {σ : MS NT NR NP NL NS NE A} (hNT : NT.val ≤ 256) (w : Wf cfg P st)
    (hs : st.s = σ.b.kernel.sched) (hc : σ.b.cfg = cfg) (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (hi : Inv ti tables hv pv vector σ)
    {t : U8} (ht : t.val < NT.val)
    (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) (vector t.val)) :
    Tk cfg (prio cfg t.val) st.s ∧ ∀ u, Elig cfg st.s u → prio cfg u ≤ prio cfg t.val := by
  have e := bpB_dispatchExec w hc hs hl
  unfold thrExec at hsel
  rw [hi.a1, e, ← hs] at hsel
  obtain ⟨_, htk, hbest⟩ := hsel
  obtain ⟨hp1, hp7⟩ := hl.1 t.val ht
  have htk' := htk
  rw [hvo.2 t.val ht] at htk'
  unfold Nv.dispatchExec at htk'
  have h2 := (Nv.takes_iff_above hp1 hp7 (Nv.jobLevel_le w hl) (Nv.ceiling_le w hl)).mp htk'
  refine ⟨⟨h2.1, ?_⟩, ?_⟩
  · have h3 := h2.2
    unfold Nv.jobLevel at h3
    by_cases hd : st.s.depth.val = 0
    · exact Or.inl hd
    · right; simpa [hd] using h3
  · intro u hu
    obtain ⟨o, ho⟩ := select_returns st.s cfg w.depth_le w.stk_lt hNT
    cases o with
    | none => exact absurd hu (select_none hNT ho (wf_below_top w) u)
    | some us =>
      obtain ⟨hes, hmaxs⟩ := select_some hNT ho
      have hun : us.val < NT.val := hes.1
      have hrel := (elig_views.mp hes).2.1
      have ho' : logic.sched.Sched.select σ.b.kernel.sched σ.b.cfg = ok (some us) := by
        rw [← hs, hc]; exact ho
      obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel us ho'
      have hpe : PE pv σ.hw (vector us.val) := by
        rw [← hv1]; exact ⟨hv3, hi.en _ ⟨v, us, rfl, hv2⟩⟩
      have htk2 : Nv.nvicTakes (group (vector us.val)) (Nv.dispatchExec cfg st.s) := by
        rw [hvo.2 us.val hun]; exact (Nv.dispatch_takes_iff_elig w hl hun hrel).mpr hes
      have hb := hbest _ hpe htk2
      rw [hvo.2 t.val ht, hvo.2 us.val hun] at hb
      have hmu := hmaxs u hu
      obtain ⟨q1, q7⟩ := hl.1 us.val hun
      have key : prio cfg us.val ≤ prio cfg t.val := by
        by_contra hlt
        have := (Nv.encode_lt q1 q7 hp1 hp7).mpr (by omega)
        rcases hb with h | ⟨h, _⟩ <;> omega
      omega

/-! ## The run follows a nested entry by transitions that grow no stack -/

/-- Transitions of the run after each of which the stack and the lock stack
are no longer than before. -/
inductive KWSteps (cfg : logic.Config NT NR NP) (P : Params) :
    KSt NT NR NP NL NS NE → KSt NT NR NP NL NS NE → Prop
  | refl (x : KSt NT NR NP NL NS NE) : KWSteps cfg P x x
  | step (x y z : KSt NT NR NP NL NS NE) (h : KWSteps cfg P x y) (hs : KStep cfg P y z)
      (hdp : z.k.sched.depth.val ≤ y.k.sched.depth.val)
      (hlk : z.k.sched.lock_len.val ≤ y.k.sched.lock_len.val) : KWSteps cfg P x z

theorem KWSteps.trans {cfg : logic.Config NT NR NP} {P : Params}
    {x y z : KSt NT NR NP NL NS NE} (h1 : KWSteps cfg P x y) (h2 : KWSteps cfg P y z) :
    KWSteps cfg P x z := by
  induction h2 with
  | refl => exact h1
  | step y z _ hs hdp hlk ih => exact .step _ _ _ ih hs hdp hlk

/-- While a stub waits, the run with a late dispatch follows them. -/
theorem KWSteps.klreach {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (h : KWSteps cfg P x y) {t : Nat}
    (hx : KLReach cfg P ⟨x, some t⟩) : KLReach cfg P ⟨y, some t⟩ := by
  induction h with
  | refl => exact hx
  | step y z _ hs hdp hlk ih => exact KLReach.step _ _ ih (KLStep.ev y z t hs hdp hlk)

/-- While no stub waits, it follows any transitions of the run. -/
theorem KSteps.klreach {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (h : KSteps cfg P x y)
    (hx : KLReach cfg P ⟨x, none⟩) : KLReach cfg P ⟨y, none⟩ := by
  induction h with
  | refl => exact hx
  | step y z _ hs ih => exact KLReach.step _ _ ih (KLStep.base y z hs)

/-- `Fol` by transitions that grow no stack. -/
def FolW (I : KSt NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP) (P : Params)
    (x : KSt NT NR NP NL NS NE) (k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∃ y, KWSteps cfg P x y ∧ y.k = k' ∧ I y

theorem FolW.here {I : KSt NT NR NP NL NS NE → Prop} {cfg : logic.Config NT NR NP} {P : Params}
    {x : KSt NT NR NP NL NS NE} (h : I x) : FolW I cfg P x x.k := ⟨x, .refl x, rfl, h⟩

theorem FolW.then {I : KSt NT NR NP NL NS NE → Prop} {cfg : logic.Config NT NR NP} {P : Params}
    {x : KSt NT NR NP NL NS NE} {k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h1 : FolW I cfg P x k1) (h2 : ∀ y, I y → y.k = k1 → FolW I cfg P y k2) :
    FolW I cfg P x k2 := by
  obtain ⟨y, hs, hk, hi⟩ := h1
  obtain ⟨z, hs2, hk2, hi2⟩ := h2 y hi hk
  exact ⟨z, hs.trans hs2, hk2, hi2⟩

/-- **The model's side of a nested entry, call by call**: the fields of
`FollowsNone` for the calls an interrupt entry makes (no start of the
Kernel, no lock, no unlock), each followed by transitions that grow no
stack. `G` is the relation of the transitions asked of the run, as in
`Follows` (2026-12-11). -/
structure FollowsWin (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (P : Params) : Prop where
  settle : ∀ (x : KSt NT NR NP NL NS NE) r k', I x → G x.k k' →
    logic.kernel.Kernel.settle x.k cfg = ok (r, k') → FolW I cfg P x k'
  ret : ∀ (x : KSt NT NR NP NL NS NE) ec k', I x → G x.k k' → x.k.sched.depth > 0#usize →
    logic.kernel.Kernel.job_return x.k cfg ec = ok k' → FolW I cfg P x k'
  observe : ∀ (x : KSt NT NR NP NL NS NE) now k', I x → G x.k k' →
    logic.kernel.Kernel.observe x.k cfg now = ok k' → FolW I cfg P x k'
  charge : ∀ (x : KSt NT NR NP NL NS NE) t rc b, I x → G x.k { x.k with budget := b } →
    logic.budget.Budget.charge x.k.budget t rc = ok b → FolW I cfg P x { x.k with budget := b }
  served : ∀ (x : KSt NT NR NP NL NS NE) (first : Bool) i k', I x → G x.k k' →
    (first = true → Quieted cfg x.k) → SlotDue x.k i →
    logic.kernel.Kernel.serve_slot x.k cfg i = ok k' → FolW I cfg P x k'
  deadline : ∀ (x : KSt NT NR NP NL NS NE) t sd k', I x → G x.k k' →
    logic.kernel.Kernel.deadline_miss x.k cfg t sd = ok k' → FolW I cfg P x k'
  intake : ∀ (x : KSt NT NR NP NL NS NE) t sp now off k', I x → G x.k k' →
    logic.kernel.Kernel.intake_release x.k cfg t sp now off = ok k' → FolW I cfg P x k'
  fault : ∀ (x : KSt NT NR NP NL NS NE) kind kn k', I x → G x.k k' →
    logic.kernel.Kernel.fault x.k cfg kind kn = ok k' → FolW I cfg P x k'
  fault_of : ∀ (x : KSt NT NR NP NL NS NE) kind t k', I x → G x.k k' →
    logic.kernel.Kernel.fault_of x.k cfg kind t = ok k' → FolW I cfg P x k'
  record : ∀ (x : KSt NT NR NP NL NS NE) kind t k', I x → G x.k k' →
    logic.kernel.Kernel.record_event x.k cfg kind t = ok k' → FolW I cfg P x k'
  ack_stop : ∀ (x : KSt NT NR NP NL NS NE) p k', I x → G x.k k' →
    logic.kernel.Kernel.ack_stop_dma x.k cfg p = ok k' → FolW I cfg P x k'
  ack_reinit : ∀ (x : KSt NT NR NP NL NS NE) p k', I x → G x.k k' →
    logic.kernel.Kernel.ack_reinit x.k cfg p = ok k' → FolW I cfg P x k'

/-- **The model's side of the window.** `G` is the relation of the
transitions asked of the run (2026-12-11); `rest` names no call of the
Kernel and has no such premise. -/
structure FollowsLate (I : KSt NT NR NP NL NS NE → Prop)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (P : Params) : Prop where
  win : FollowsWin I G cfg P
  /-- The Kernel section in progress ends before the stub is taken. -/
  rest : ∀ (x : KSt NT NR NP NL NS NE) (t : Nat), I x → Tk cfg (prio cfg t) x.k.sched →
    ∃ y, KSteps cfg P x y ∧ y.k = x.k ∧ I y ∧ y.ks = 0
  /-- The stub's core dispatches its Task with no Kernel section in
  progress, in at most Δ_dispatch. -/
  ldisp : ∀ (x : KSt NT NR NP NL NS NE) (t : U8) pc k', I x → G x.k k' → x.k.started = true →
    Elig cfg x.k.sched t.val → logic.kernel.Kernel.dispatch x.k cfg t pc = ok k' →
    ∃ (x1 : KSt NT NR NP NL NS NE) (c : Nat), KWSteps cfg P x x1 ∧ x1.k = x.k ∧ x1.ks = 0 ∧
      c ≤ P.Kd ∧ I { x1 with
        k := k', run := Function.update x1.run t.val (x1.pend t.val),
        pend := Function.update x1.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x1.rl t.val (P.S t.val),
        ru := Function.update x1.ru t.val (P.S t.val),
        re := Function.update x1.re t.val (P.EP t.val),
        rb := Function.update x1.rb t.val 1 }

section followsw
variable {I : KSt NT NR NP NL NS NE → Prop}
  {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {cfg : logic.Config NT NR NP} {P : Params}

/-- The run follows, by transitions that grow no stack, a passage read
directly, by the field for `observe`. -/
theorem Direct.folw {x : KSt NT NR NP NL NS NE} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : Direct G cfg x.k k')
    (obs : ∀ (x : KSt NT NR NP NL NS NE) now k', I x → G x.k k' →
      logic.kernel.Kernel.observe x.k cfg now = ok k' → FolW I cfg P x k')
    (hI : I x) : FolW I cfg P x k' := by
  rcases h with rfl | ⟨g, now, ho⟩
  · exact FolW.here hI
  · exact obs x now k' hI g ho

theorem served_fol_w (F : FollowsWin I G cfg P) {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : ServedChain cfg k k') :
    ∀ (x : KSt NT NR NP NL NS NE) (first : Bool), I x → x.k = k →
      (∀ a b, OnServed cfg k k' a b → G a b) →
      (first = true → Quieted cfg k) → FolW I cfg P x k' := by
  induction h with
  | done k => intro x _ hI hk _ _; subst hk; exact FolW.here hI
  | serve k k1 k' i hdue hs rest ih =>
    intro x first hI hk hG hq
    subst hk
    exact (F.served x first i k1 hI (hG _ _ (.here _ _ _ i hdue hs rest)) hq hdue hs).then
      fun y hy hyk => ih y false hy hyk (fun a b h => hG a b (.later _ _ _ i hdue hs h))
        (fun e => by cases e)

theorem kacks_fol_w (F : FollowsWin I G cfg P) {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : KAcks cfg k k') :
    ∀ (x : KSt NT NR NP NL NS NE), I x → x.k = k →
      (∀ a b, OnAcks cfg k k' a b → G a b) → FolW I cfg P x k' := by
  induction h with
  | done k => intro x hI hk _; subst hk; exact FolW.here hI
  | step k k1 k2 k' h1 h2 rest ih =>
    intro x hI hk hG
    subst hk
    have f1 : FolW I cfg P x k1 := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact FolW.here hI
      · exact F.ack_stop x p k1 hI (hG _ _ (.stop _ _ _ _ p h h2 rest)) h
    refine f1.then fun y hy hyk => ?_
    subst hyk
    have f2 : FolW I cfg P y k2 := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact FolW.here hy
      · exact F.ack_reinit y p k2 hy (hG _ _ (.reinit _ _ _ _ p h1 h rest)) h
    exact f2.then fun z hz hzk => ih z hz hzk (fun a b h => hG a b (.later _ _ _ _ h1 h2 h))

theorem kapplied_fol_w (F : FollowsWin I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (h : KApplied cfg x.k k')
    (hG : ∀ a b, OnApplied cfg x.k k' a b → G a b) :
    FolW I cfg P x k' := by
  obtain ⟨r, k1, hs, ha⟩ := h
  exact (F.settle x r k1 hI (hG _ _ (.settle _ _ _ r hs ha)) hs).then fun y hy hyk =>
    kacks_fol_w F ha y hy hyk (fun a b h => hG a b (.acks _ _ _ r hs h))

/-- The run follows, by transitions that grow no stack, the calls of a
method other than `start`, `dispatch`, `lock` and `unlock`. -/
theorem kw_fol_w (F : FollowsWin I G cfg P) {l : Lbl} (hl : l ≠ .dispatch) (hs0 : l ≠ .start)
    (hl1 : l ≠ .lock) (hl2 : l ≠ .unlock)
    {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (first : Bool) (hI : I x)
    (hq : first = true → Quieted cfg x.k)
    (h : KW cfg l x.k k') (hG : ∀ a b, OnKW cfg l x.k k' a b → G a b) :
    FolW I cfg P x k' := by
  cases l with
  | start => exact absurd rfl hs0
  | dispatch => exact absurd rfl hl
  | ret =>
    rcases h with rfl | ⟨hd, ec, h⟩
    · exact FolW.here hI
    · exact F.ret x ec k' hI (hG _ _ (.ret _ _ ec hd h)) hd h
  | lock => exact absurd rfl hl1
  | unlock => exact absurd rfl hl2
  | intake =>
    rcases h with rfl | ⟨t, sp, now, off, k1, k2, hobs, hk2, hrel⟩
    · exact FolW.here hI
    · have g1 := hG _ _ (.iobs _ k1 k2 _ t sp now off hobs hk2 hrel)
      have g3 := hG _ _ (.irel _ k1 k2 _ t sp now off hobs hk2 hrel)
      have g2 : ∀ sd, logic.kernel.Kernel.deadline_miss k1 cfg t sd = ok k2 → G k1 k2 :=
        fun sd hd => hG _ _ (.idl _ k1 k2 _ t sp now off sd hobs hd hrel)
      refine (F.observe x now k1 hI g1 hobs).then fun y hy hyk => ?_
      subst hyk
      have f2 : FolW I cfg P y k2 := by
        rcases hk2 with rfl | ⟨sd, hd⟩
        · exact FolW.here hy
        · exact F.deadline y t sd k2 hy (g2 sd hd) hd
      refine f2.then fun z hz hzk => ?_
      subst hzk
      exact F.intake z t sp now off k' hz g3 hrel
  | timer =>
    obtain ⟨now, k0, hobs, h⟩ := h
    have g0 := hG _ _ (.tobs _ k0 _ now hobs h)
    refine (F.observe x now k0 hI g0 hobs).then fun y hy hyk => ?_
    subst hyk
    have hq0 : first = true → Quieted cfg y.k := fun e => observe_quieted hobs (hq e)
    rcases h with rfl | ⟨kc, hc, hch⟩
    · exact FolW.here hy
    · have f2 : FolW I cfg P y kc := by
        rcases hc with rfl | ⟨t, rc, b, hc, rfl⟩
        · exact FolW.here hy
        · exact F.charge y t rc b hy (hG _ _ (.tcharge _ _ _ now t rc b hobs hc hch)) hc
      have hqc : first = true → Quieted cfg kc := by
        intro e
        rcases hc with rfl | ⟨t, rc, b, hc, rfl⟩
        · exact hq0 e
        · exact Quieted.frame rfl rfl (hq0 e)
      exact f2.then fun z hz hzk => served_fol_w F hch z first hz hzk
        (fun a b h => hG a b (.tserved _ _ kc _ now hobs hc h)) hqc
  | fault =>
    obtain ⟨kind, kn, h⟩ := h
    exact F.fault x kind kn k' hI (hG _ _ (.fault _ _ kind kn h)) h
  | fault_of =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact FolW.here hI
    · exact F.fault_of x kind t k' hI (hG _ _ (.fault_of _ _ kind t h)) h
  | record =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact FolW.here hI
    · exact F.record x kind t k' hI (hG _ _ (.record _ _ kind t h)) h
  | apply => exact kapplied_fol_w F hI h (fun a b h => hG a b (.apply _ _ h))

theorem ksh_fol_w0 (F : FollowsWin I G cfg P) {ls : List Lbl}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KSh cfg ls k k') :
    ∀ (x : KSt NT NR NP NL NS NE) (first : Bool),
      (Lbl.dispatch ∉ ls ∧ Lbl.start ∉ ls ∧ Lbl.lock ∉ ls ∧ Lbl.unlock ∉ ls) → I x → x.k = k →
      (∀ a b, OnKSh cfg ls k k' a b → G a b) →
      (first = true → Quieted cfg k) → FolW I cfg P x k' := by
  induction h with
  | nil k => intro x _ _ hI hk _ _; subst hk; exact FolW.here hI
  | cons l ls k k1 k' h1 hrest ih =>
    intro x first hnd hI hk hG hq
    subst hk
    have hl : l ≠ .dispatch := fun e => hnd.1 (by rw [e]; exact List.mem_cons_self)
    have hl0 : l ≠ .start := fun e => hnd.2.1 (by rw [e]; exact List.mem_cons_self)
    have hl1 : l ≠ .lock := fun e => hnd.2.2.1 (by rw [e]; exact List.mem_cons_self)
    have hl2 : l ≠ .unlock := fun e => hnd.2.2.2 (by rw [e]; exact List.mem_cons_self)
    exact (kw_fol_w F hl hl0 hl1 hl2 first hI hq h1
      (fun a b h => hG a b (.head _ _ _ k1 _ h hrest))).then fun y hy hyk =>
      ih y false ⟨fun m => hnd.1 (List.mem_cons_of_mem _ m),
        fun m => hnd.2.1 (List.mem_cons_of_mem _ m),
        fun m => hnd.2.2.1 (List.mem_cons_of_mem _ m),
        fun m => hnd.2.2.2 (List.mem_cons_of_mem _ m)⟩ hy hyk
        (fun a b h => hG a b (.tail _ _ _ k1 _ h1 h)) (fun e => by cases e)

end followsw

theorem entryq_okw : ∀ ls, ls ∈ ENTRYQ →
    Lbl.dispatch ∉ ls ∧ Lbl.start ∉ ls ∧ Lbl.lock ∉ ls ∧ Lbl.unlock ∉ ls := by decide

theorem en_follows_qw {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {P : Params} (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} (F : FollowsWin I G b.cfg P)
    (h : En ki ENTRYQ b b') (hG : EOk G b.cfg b.kernel b'.kernel)
    {x : KSt NT NR NP NL NS NE} (first : Bool) (hI : I x)
    (hx : x.k = b.kernel) (hq : first = true → Quieted b.cfg b.kernel) :
    b'.cfg = b.cfg ∧ FolW I b.cfg P x b'.kernel := by
  obtain ⟨ls, hm, hs⟩ := h
  obtain ⟨c, d⟩ := sh_ksh hb hs
  exact ⟨c, ksh_fol_w0 F d x first (entryq_okw ls hm) hI hx (hG ls) hq⟩

set_option maxHeartbeats 1600000 in
/-- `mstep_follows` from any state with the run's structure invariant (not
only from a state the run of `Sched/KRun.lean` reaches). -/
theorem mstep_follows_w [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP} (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (F : FollowsHw I G cfg P) {σ σ' : MS NT NR NP NL NS NE A}
    {x : KSt NT NR NP NL NS NE} (w : Wf cfg P x.st) (hk : x.k = σ.b.kernel)
    (hc : σ.b.cfg = cfg) (hI : I x) (hq : Quieted cfg σ.b.kernel)
    (hi : Inv ti tables hv pv vector σ) (h : MStep ki ai ti tables hv pv group σ σ')
    (hG : EOkD G cfg σ.b.kernel σ'.b.kernel) :
    σ'.b.cfg = cfg ∧ Fol I cfg P x σ'.b.kernel := by
  have hws : x.st.s = σ.b.kernel.sched := by rw [← hk]
  subst hc
  rcases hG with hG | hG
  swap
  · refine ⟨?_, Direct.fol (by rw [hk]; exact hG) F.toFollowsNone.observe hI⟩
    rcases mstep_coreret h with e | hcr
    · rw [e]
    · exact (coreret_ksh (ai := ai) (ti := ti) hb hcr).1
  cases h with
  | env hw1 hs he => exact ⟨rfl, hk ▸ Fol.here hI⟩
  | obs hs b' he =>
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _, _, n1, _, _, hko⟩ := bobserve_k ho
    have g : G x.k b'.kernel := by
      rw [hk]
      exact hG [.timer] _ _ (.head _ _ _ b'.kernel _ (.tobs _ _ _ n1 hko (Or.inl rfl)) (.nil _))
    exact ⟨hcf, F.toFollowsNone.observe x n1 b'.kernel hI g (by rw [hk]; exact hko)⟩
  | svc hs hqq state st2 frame frame' number r safe b' hw' he =>
    have hn := none_of_quiet hNT w hws rfl hl hvo hi hqq
    exact en_follows_svc hb F.toFollowsNone ((svc_core_sh ki ai ti he).mono (by decide)) hG hI hk
      hq hn
  | fault hs state st2 kind ink r safe b' hw' he =>
    exact en_follows_q hb F.toFollowsNone ((fault_core_sh ki ai ti he).mono (by decide)) hG true
      hI hk (fun _ => hq)
  | epi hs state st2 n plan safe b' hw' he =>
    exact en_follows_q hb F.toFollowsNone ((epilogue_core_sh ki ai ti he).mono (by decide)) hG
      true hI hk (fun _ => hq)
  | irq hs n hn0 hsel hw1 ht state st2 ipsr psp control er plan safe b' hw' hip her he =>
    rcases irq_entry_core_task ki ai ti he with hen | ⟨t, hbnd, hthr, pc, bm, hd, hen⟩
    · exact en_follows_q hb F.toFollowsNone (hen.mono (by decide)) hG true hI hk (fun _ => hq)
    · obtain ⟨cm, k1, rr, hdk, hset⟩ := bound_dispatch_elig hb hd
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
        exact fun ls a b h => hG (.dispatch :: ls) a b (.tail _ _ _ bm.kernel _ kw h)
      have f1 : Fol I σ.b.cfg P x k1 := by
        rcases hdk with rfl | ⟨hst, hel, hdk⟩
        · exact hk ▸ Fol.here hI
        · obtain ⟨pending, hpp, hsl⟩ := taken_of_inv (group := group) w hws rfl hl hi hsel
          have g : G x.k k1 := by
            rw [hk]
            exact hG (.dispatch :: ls0) _ _
              (.head _ _ _ bm.kernel _ (.dispatch _ k1 _ rr t pc hst hdk hset) d0)
          have hvt : vector t.val = n := (htab.bind_vec _ _ hbnd).trans hip
          rw [← hvt, ← hws] at hsl
          rw [← hws] at hpp hel
          have hs := Nv.taken_is_select w hNT hl hvo hpp hel hsl
          rw [← hk] at hst hdk
          exact F.dispatch x t pc k1 hI g hst hs hdk
      have g2 : G k1 bm.kernel :=
        hG (.dispatch :: ls0) _ _ (.head _ _ _ bm.kernel _ (.dsettle _ k1 _ rr hd' hset) d0)
      have f2 : Fol I σ.b.cfg P x bm.kernel := f1.then fun y hy hyk => by
        subst hyk
        exact F.settle y rr bm.kernel hy g2 hset
      obtain ⟨y, hs1, hyk, hy⟩ := f2
      have Fm : FollowsNone I G bm.cfg P := cm ▸ F.toFollowsNone
      obtain ⟨c', z, hs2, hzk, hz⟩ :=
        en_follows_q hb Fm henq hGm false hy hyk (fun e => by cases e)
      rw [cm] at hs2
      exact ⟨c'.trans cm, z, hs1.trans hs2, hzk, hz⟩

/-! ## The machine with the window -/

/-- A machine state, the exception number of a dispatch stub taken and not
yet run, and (while one waits) the record of deferred dispatch vectors. -/
structure MSL (NT NR NP NL NS NE : Usize) (A : Type) where
  σ : MS NT NR NP NL NS NE A
  w : Option Nat
  ast : arch.cm4.plan.ArchState

/-- One step of the machine with the window. -/
inductive MStepL (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop
  | plain (σ σ' : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (h : MStep ki ai ti tables hv pv group σ σ') :
      MStepL ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨σ', none, a'⟩
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hdv : DV ti tables n) (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) :
      MStepL ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨{ σ with hw := hw1 }, some n, a'⟩
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st')) :
      MStepL ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, some n, st'⟩
  | wcore (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a')) :
      MStepL ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, none, a'⟩
  -- 2026-12-03: the entry's observation of the time base (`observe_core`),
  -- taken by the shell of an entry inside the window before its core.
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStepL ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', σ.hw, false⟩, some n, a⟩
  -- 2026-12-16: the hardware changes while the stub waits (time passes, the
  -- peripherals run, an entry's last step writes the compare): BASEPRI and
  -- the dispatch vectors' bits as in `MStep.env`.
  | wenv (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A) (hev : EnvHw hv pv (DV ti tables) σ.hw hw1) :
      MStepL ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨{ σ with hw := hw1 }, some n, a⟩

/-- The states an execution of that machine reaches from `σ1`. -/
inductive ExecL (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Prop
  | first (a : arch.cm4.plan.ArchState) : ExecL ki ai ti tables hv pv group σ1 ⟨σ1, none, a⟩
  | step (τ τ' : MSL NT NR NP NL NS NE A) (h : ExecL ki ai ti tables hv pv group σ1 τ)
      (hs : MStepL ki ai ti tables hv pv group τ τ') : ExecL ki ai ti tables hv pv group σ1 τ'

/-- Every execution of `NvicPending.lean`'s machine is one of this. -/
theorem ExecP.execl {σ1 σ : MS NT NR NP NL NS NE A}
    (h : ExecP ki ai ti tables hv pv group σ1 σ) (a : arch.cm4.plan.ArchState) :
    ExecL ki ai ti tables hv pv group σ1 ⟨σ, none, a⟩ := by
  induction h with
  | first => exact .first a
  | step σ σ' _ hs ih => exact .step _ _ ih (.plain σ σ' a a hs)

/-! ## The invariant inside the window -/

/-- **The invariant while a stub of exception number `n` waits**: BASEPRI
is the value the Kernel's state calls for; the Kernel is started and not in
the safe state; every dispatch vector is enabled or recorded as deferred;
the vector of the Task `Sched::select` returns is pending, or recorded, or
the stub's own. -/
structure InvW (ti : arch.cm4.entry.Tables T) (tables : T) (hv : A → HV) (pv : A → PV)
    (vector : Nat → Nat) (σ : MS NT NR NP NL NS NE A) (a : arch.cm4.plan.ArchState)
    (n : Nat) : Prop where
  a1 : (hv σ.hw).basepri = bpB σ.b
  n0 : n ≠ 0
  ns : σ.b.kernel.safe_state = false
  st : σ.b.kernel.started = true
  en : ∀ v, DV ti tables v → (pv σ.hw).en v = true ∨ Dfd a v
  sel : ∀ t : U8, logic.sched.Sched.select σ.b.kernel.sched σ.b.cfg = ok (some t) →
    ∃ v : U16, v.val = vector t.val ∧
      ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t) ∧
      ((pv σ.hw).pend v.val = true ∨ Dfd a v.val ∨ v.val = n)

/-- The invariant of `NvicPending.lean` gives the window's at the take. -/
theorem invw_take {σ : MS NT NR NP NL NS NE A} (hi : Inv ti tables hv pv vector σ) {n : Nat}
    {hw1 : A} (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) (hn0 : n ≠ 0)
    {a : arch.cm4.plan.ArchState} :
    InvW ti tables hv pv vector { σ with hw := hw1 } a n := by
  refine ⟨ht.1.trans hi.a1, hn0, hi.ns, hi.st, fun v hv' => Or.inl ((ht.2 v hv').2 (hi.en v hv')),
    fun t hsel => ?_⟩
  obtain ⟨v, hv1, hv2, hv3⟩ := hi.sel t hsel
  refine ⟨v, hv1, hv2, ?_⟩
  by_cases e : v.val = n
  · exact Or.inr (Or.inr e)
  · exact Or.inl ((ht.2 v.val ⟨v, t, rfl, hv2⟩).1 e hv3)

/-- **The entry's observation keeps the window's invariant** (2026-12-03):
the hardware is as it was, and of the Kernel only the reading changed. -/
theorem obs_invw {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState} {n : Nat}
    {b' : arch.bound.Bound NT NR NP NL NS NE} {now : U64}
    (hW : InvW ti tables hv pv vector σ a n)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe σ.b now = ok b') :
    InvW ti tables hv pv vector ⟨b', σ.hw, false⟩ a n := by
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k h
  have hs := observe_sched hk
  refine ⟨?_, hW.n0, ?_, ?_, hW.en, fun t ht => ?_⟩
  · show (hv σ.hw).basepri = bpB b'
    rw [bobserve_bpB h]; exact hW.a1
  · show b'.kernel.safe_state = false
    rw [observe_safe hk]; exact hW.ns
  · show b'.kernel.started = true
    rw [observe_sk hk]; exact hW.st
  · dsimp only at ht ⊢
    rw [hs, hc] at ht
    exact hW.sel t ht

/-- **A change of the hardware keeps the window's invariant** (2026-12-16):
BASEPRI is as it was and no bit of a dispatch vector is cleared. -/
theorem env_invw {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState} {n : Nat} {hw1 : A}
    (hW : InvW ti tables hv pv vector σ a n) (hev : EnvHw hv pv (DV ti tables) σ.hw hw1) :
    InvW ti tables hv pv vector { σ with hw := hw1 } a n := by
  refine ⟨hev.1.trans hW.a1, hW.n0, hW.ns, hW.st,
    fun v hv' => (hW.en v hv').imp_left (hev.2 v hv').2, fun t ht => ?_⟩
  obtain ⟨v, h1, h2, h3⟩ := hW.sel t ht
  exact ⟨v, h1, h2, h3.imp_left (hev.2 v.val ⟨v, t, rfl, h2⟩).1⟩

/-- A fault attributed to the Kernel leaves it in the safe state. -/
theorem fault_kernel_safe {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {kind : U8}
    (h : logic.kernel.Kernel.fault k cfg kind true = ok k') : k'.safe_state = true := by
  unfold logic.kernel.Kernel.fault at h
  simp only [↓reduceIte] at h
  peel h
  have h := enter_safe_state_old h
  peel h <;> rfl

/-- The entry that found the record of deferred vectors full ends in the
safe state. -/
theorem overflow_safe [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {safe : Bool}
    (h : Overflow ki ai ti tables b b' safe) : safe = true := by
  obtain ⟨k1, hwa, hwb, sa, sb, hf, happ⟩ := h
  obtain ⟨_, hsafe, _⟩ :=
    apply_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) (dv_selected hb hNT htab) happ
  obtain ⟨hcfg, r, kk, hset, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, kk, hset, hacks⟩
  rw [hb.safe_state] at hsafe
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.safe_state at hsafe
  have e := ok_inj hsafe
  rw [hb.fault] at hf
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault at hf
  simp only [bind_eq_ok] at hf
  obtain ⟨kf, hkf, hf⟩ := hf
  have hf := ok_inj hf
  have hs := fault_kernel_safe hkf
  rw [← e, hfl.2, ← hf]
  exact hs

/-- At a state whose Kernel state the last `apply_core` of an entry
returned, not in the safe state: the Kernel is not in the safe state and
the vector of the Task `Sched::select` returns is pending (the body of
`inv_last`). -/
theorem last_sel [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (hla : LastApply ki ai ti (DV ti tables) pv tables false b' hw')
    (hst : b'.kernel.started = true) :
    b'.kernel.safe_state = false ∧
    ∀ t : U8, logic.sched.Sched.select b'.kernel.sched b'.cfg = ok (some t) →
      ∃ v : U16, v.val = vector t.val ∧
        ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t) ∧
        (pv hw').pend v.val = true := by
  obtain ⟨ka, hwa, hwb, sa, sb, happ, hpk⟩ := hla
  obtain ⟨_, hsafe, sel, q, kb1, hsetb, hp⟩ :=
    apply_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) (dv_selected hb hNT htab) happ
  obtain ⟨hcfg, r, k1, hset, hacks⟩ := applied_kapplied hb (apply_core_applied ki ai ti happ)
  have hfl := kapplied_flags ⟨r, k1, hset, hacks⟩
  have hsch : b'.kernel.sched = ka.kernel.sched := kapplied_sched ⟨r, k1, hset, hacks⟩
  rw [hb.safe_state] at hsafe
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.safe_state at hsafe
  have hns : b'.kernel.safe_state = false := ok_inj hsafe
  rw [hb.settle] at hsetb
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at hsetb
  simp only [bind_eq_ok] at hsetb
  obtain ⟨⟨x, k1'⟩, hk1, hsetb⟩ := hsetb
  have hsetb := ok_inj hsetb
  have ex : x = (sel, q) := congrArg Prod.fst hsetb
  subst ex
  have hsel := settle_sel hk1 (hfl.2 ▸ hns) (hfl.1 ▸ hst)
  refine ⟨hns, fun t ht => ?_⟩
  have hlt : t.val < NT.val := sel_lt hNT ht rfl
  rw [hsch, hcfg, hsel] at ht
  obtain ⟨v, hv1, hv2⟩ := hp t (ok_inj ht)
  have hbd := htab.vec_bind t v hlt hv1
  exact ⟨v, (htab.bind_vec v t hbd).symm, hbd, (hpk v.val ⟨v, t, rfl, hbd⟩).1 hv2⟩

/-- **After the start of a Task that the eligibility test accepts,
`Sched::select` returns only a Task it returned before**, and not the one
started: a Task selected after the start has a Priority above the started
Task's, so it was eligible before and had the highest Priority among the
pending Releases then too. -/
theorem select_after_start {cfg : logic.Config NT NR NP} {P : Params} {st : St NT NR NL}
    (hNT : NT.val ≤ 256) (w : Wf cfg P st) {s1 : logic.sched.Sched NT NR NL} {t u : U8}
    (he : Elig cfg st.s t.val) (hs : logic.sched.Sched.start st.s cfg t = ok s1)
    (hu : logic.sched.Sched.select s1 cfg = ok (some u)) :
    logic.sched.Sched.select st.s cfg = ok (some u) ∧ u.val ≠ t.val := by
  obtain ⟨hes, hmx, htie⟩ := select_srp hNT hu
  obtain ⟨_, _, hrl, hjob, hstk, hdep, hlr, hld, hll, hlc⟩ := start_views hs
  obtain ⟨hun, hur, huj, huc, hut⟩ := elig_views.mp hes
  obtain ⟨htn, htr, htj, htc, htt⟩ := elig_views.mp he
  have hne : u.val ≠ t.val := by
    intro e
    rw [hrl, e] at hur
    simp at hur
  rw [hrl] at hur
  simp only [hne, ite_false] at hur
  rw [hjob] at huj
  simp only [hne, ite_false] at huj
  have hpt : prio cfg t.val < prio cfg u.val := by
    rcases hut with h0 | h1
    · omega
    · rw [hdep, Nat.add_sub_cancel, hstk] at h1
      simpa using h1
  rw [hlc] at huc
  refine ⟨select_of_srp w hNT ⟨elig_views.mpr ⟨hun, hur, huj, huc, ?_⟩, ?_, ?_⟩, hne⟩
  · rcases htt with h0 | h1
    · exact Or.inl h0
    · right; omega
  · intro x hx hrx
    by_cases e : x = t.val
    · rw [e]; omega
    · exact hmx x hx (by rw [hrl]; simp only [e, ite_false]; exact hrx)
  · intro x hx hrx hpx
    have e : x ≠ t.val := by
      intro e; rw [e] at hpx; omega
    exact htie x hx (by rw [hrl]; simp only [e, ite_false]; exact hrx) hpx

/-- **A nested entry keeps the window's invariant**, unless it ends in the
safe state. -/
theorem invw_nest [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    (htab : TabOk ti tables vector NT.val)
    {σ : MS NT NR NP NL NS NE A} {a st' : arch.cm4.plan.ArchState} {n : Nat}
    (hW : InvW ti tables hv pv vector σ a n)
    {hw1 hw' : A} {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan}
    {b' : arch.bound.Bound NT NR NP NL NS NE}
    (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
    (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, false), b', hw', st')) :
    InvW ti tables hv pv vector ⟨b', hw', false⟩ st' n := by
  have : KBp ki bpB := bound_kbp hb
  have ha := (irq_entry_core_a1 (hv := hv) (bp := bpB) he).2 rfl (ht.1.trans hW.a1)
  have hstd : b'.kernel.started = true :=
    coreret_started (ai := ai) (ti := ti) hb
      (Or.inr (Or.inl ⟨hw1, hw', tables, a, st', ipsr, psp, control, er, (plan, false), he⟩))
      hW.st
  rcases irq_entry_core_nested (D := DV ti tables) (pv := pv) (dv_intake htab)
    (fun m hm => dv_bound m hm) her he with ho | ⟨hk, hd, hbits, hown⟩
  · exact absurd (overflow_safe (pv := pv) hb hNT htab ho) (by decide)
  · have hen : ∀ v, DV ti tables v → (pv hw').en v = true ∨ Dfd st' v := by
      intro v hv'
      rcases hW.en v hv' with h | h
      · rcases (hbits v hv').2 ((ht.2 v hv').2 h) with h1 | ⟨_, h2⟩
        · exact Or.inl h1
        · exact Or.inr (h2 hm0)
      · exact Or.inr (hd v h)
    rcases hk with e | hla
    · subst e
      refine ⟨ha, hW.n0, hW.ns, hW.st, hen, fun u hu => ?_⟩
      obtain ⟨v, hv1, hv2, hv3⟩ := hW.sel u hu
      refine ⟨v, hv1, hv2, ?_⟩
      have hdv : DV ti tables v.val := ⟨v, u, rfl, hv2⟩
      rcases hv3 with h | h | h
      · by_cases hvm : v.val = (vecOf ipsr).val
        · have ev : v = vecOf ipsr := by scalar_tac
          exact Or.inr (Or.inl (hvm ▸ hown u (ev ▸ hv2) hm0 rfl))
        · exact Or.inl ((hbits v.val hdv).1 ((ht.2 v.val hdv).1 hvm h))
      · exact Or.inr (Or.inl (hd _ h))
      · exact Or.inr (Or.inr h)
    · obtain ⟨hns, hsel⟩ := last_sel (pv := pv) hb hNT htab hla hstd
      refine ⟨ha, hW.n0, hns, hstd, hen, fun u hu => ?_⟩
      obtain ⟨v, hv1, hv2, hv3⟩ := hsel u hu
      exact ⟨v, hv1, hv2, Or.inl hv3⟩

set_option maxHeartbeats 1600000 in
/-- **The invariant of `NvicPending.lean` holds again at the state the
stub's core leaves**, unless it ends in the safe state. -/
theorem inv_core [HSpec ai hv] [PSpec ai pv] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP} {P : Params}
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    {σ : MS NT NR NP NL NS NE A} {st : St NT NR NL}
    (w : Wf cfg P st) (hws : st.s = σ.b.kernel.sched) (hc : σ.b.cfg = cfg)
    {a a' : arch.cm4.plan.ArchState} {n : Nat} (hW : InvW ti tables hv pv vector σ a n)
    {hw1 hw' : A} (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
    {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan}
    {b' : arch.bound.Bound NT NR NP NL NS NE}
    (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, false), b', hw', a')) :
    Inv ti tables hv pv vector ⟨b', hw', false⟩ := by
  have : KBp ki bpB := bound_kbp hb
  subst hc
  obtain ⟨hwa, hwb, s1, hloop, hpre, hmid⟩ :=
    irq_entry_core_thread (D := DV ti tables) (pv := pv) (dv_intake htab)
      (fun m hm => dv_bound m hm) her he
  have hsets := irq_entry_core_loop_sets (pv := pv) hloop
  have hlpk : PK (DV ti tables) pv hwb hwa :=
    irq_entry_core_loop_pk (D := DV ti tables) (pv := pv) (dv_intake htab) hloop
  have hto : PK (DV ti tables) pv hwb σ.hw := (PK.trans hev.2 hpre).trans hlpk
  have ha := (irq_entry_core_a1 (hv := hv) (bp := bpB) he).2 rfl (hev.1.trans hW.a1)
  have hstd : b'.kernel.started = true :=
    coreret_started (ai := ai) (ti := ti) hb
      (Or.inr (Or.inl ⟨hw1, hw', tables, a, a', ipsr, psp, control, er, (plan, false), he⟩))
      hW.st
  have henb : ∀ v, DV ti tables v → (pv hwb).en v = true := by
    intro v hv'
    rcases hW.en v hv' with h | h
    · exact (hto v hv').2 h
    · exact (hsets v h).1
  have hen : ∀ v, DV ti tables v → (pv hw').en v = true :=
    fun v hv' => (hmid.1 v hv').2 (henb v hv')
  have hpw : ∀ t : U8, logic.sched.Sched.select σ.b.kernel.sched σ.b.cfg = ok (some t) →
      ∃ v : U16, v.val = vector t.val ∧
        ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t) ∧
        ((pv hwb).pend v.val = true ∨ v.val = n) := by
    intro t ht
    obtain ⟨v, h1, h2, h3⟩ := hW.sel t ht
    refine ⟨v, h1, h2, ?_⟩
    rcases h3 with h | h | h
    · exact Or.inl ((hto v.val ⟨v, t, rfl, h2⟩).1 h)
    · exact Or.inl (hsets _ h).2
    · exact Or.inr h
  rcases hmid.2 with hla | ⟨e, hun⟩ | ⟨t, pc, d0, d1, hbnd, hd, hd0, hd1, hne⟩
  · exact inv_last hb hNT htab hla hstd hen ha
  · subst e
    refine ⟨ha, hen, hW.ns, hW.st, fun u hu => ?_⟩
    obtain ⟨v, hv1, hv2, hv3⟩ := hpw u hu
    refine ⟨v, hv1, hv2, ?_⟩
    have hdv : DV ti tables v.val := ⟨v, u, rfl, hv2⟩
    rcases hv3 with hp | hvn
    · exact (hmid.1 v.val hdv).1 hp
    · have ev : v = vecOf ipsr := by scalar_tac
      rcases hun u (ev ▸ hv2) with hpd | h0 | hel
      · show (pv hw').pend v.val = true
        rw [hvn, ← hip]; exact hpd
      · exfalso; apply hW.n0; rw [← hip, h0]; rfl
      · exfalso
        rw [hb.eligible] at hel
        have hne := (eligible_ok (matches_self σ.b) hel).mpr (select_srp hNT hu).1
        cases hne
  · obtain ⟨cm, k1, rr, hdk, hset⟩ := bound_dispatch_elig hb hd
    have hsch : b'.kernel.sched = k1.sched := settle_sched hset
    rw [hb.depth] at hd0 hd1
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.depth at hd0 hd1
    have hd0 := ok_inj hd0
    have hd1 := ok_inj hd1
    rcases hdk with e | ⟨hstt, hel, hdk⟩
    · exfalso
      apply hne
      rw [← hd1, ← hd0, hsch, e]
    · have hns : b'.kernel.safe_state = false := by
        rw [(settle_flags hset).2, dispatch_safe hdk]
        exact hW.ns
      refine ⟨ha, hen, hns, hstd, fun u hu => ?_⟩
      dsimp only at hu ⊢
      rw [hsch, cm] at hu
      have hst := dispatch_eff hdk
      rw [← hws] at hst hel
      obtain ⟨hsu, hut⟩ := select_after_start hNT w hel hst hu
      rw [hws] at hsu
      obtain ⟨v, hv1, hv2, hv3⟩ := hpw u hsu
      refine ⟨v, hv1, hv2, ?_⟩
      have hdv : DV ti tables v.val := ⟨v, u, rfl, hv2⟩
      rcases hv3 with hp | hvn
      · exact (hmid.1 v.val hdv).1 hp
      · exfalso
        have hvt : vector t.val = n := (htab.bind_vec _ _ hbnd).trans hip
        have hvv : vector u.val = vector t.val := by rw [← hv1, hvn, hvt]
        have hun : u.val < NT.val := (select_some hNT hsu).1.1
        have htn : t.val < NT.val := hel.1
        rcases Nat.lt_trichotomy u.val t.val with h | h | h
        · have := hvo.1 _ _ h htn; omega
        · exact hut h
        · have := hvo.1 _ _ h hun; omega

set_option maxHeartbeats 3200000 in
/-- **The run with a late dispatch follows one step of the machine with
the window** whose calls are in `G`: what `execl_klreach` states of a
state of an execution holds of the next. -/
theorem mstepl_follows [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ τ' : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (F : FollowsHw I G σ1.b.cfg P) (FL : FollowsLate I G σ1.b.cfg P)
    (hs : MStepL ki ai ti tables hv pv group τ τ')
    (hG : EOkD G σ1.b.cfg τ.σ.b.kernel τ'.σ.b.kernel)
    (ih : τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KLSt NT NR NP NL NS NE, KLReach σ1.b.cfg P y ∧ y.x.k = τ.σ.b.kernel ∧ I y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n))) :
    τ'.σ.b.cfg = σ1.b.cfg ∧ Quieted τ'.σ.b.cfg τ'.σ.b.kernel ∧
    ∃ y : KLSt NT NR NP NL NS NE, KLReach σ1.b.cfg P y ∧ y.x.k = τ'.σ.b.kernel ∧ I y.x ∧
      (τ'.w = none → y.late = none ∧ (τ'.σ.safe = false → Inv ti tables hv pv vector τ'.σ)) ∧
      (∀ n, τ'.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ'.σ.safe = false → InvW ti tables hv pv vector τ'.σ τ'.ast n)) := by
  obtain ⟨c, q, ⟨x, late⟩, hy, hk, hix, hnone, hsome⟩ := ih
  dsimp only at hk hix hnone hsome
  have wf : Wf σ1.b.cfg P x.st := lreach_wf (klsim hNT hy)
  cases hs with
  | plain σ σ' a a' hm =>
    obtain ⟨hlate, hinv⟩ := hnone rfl
    dsimp only at hlate c q hk hinv hG
    subst hlate
    have hsafe : σ.safe = false := by cases hm <;> assumption
    have hi := hinv hsafe
    obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
      mstep_follows_w hb hNT hl hvo htab F wf hk c hix (c ▸ q) hi hm hG
    have hr' := hsteps.klreach hy
    have q' : Quieted σ'.b.cfg σ'.b.kernel := by
      rcases mstep_coreret hm with e | hcr
      · rw [e]; exact q
      · exact coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    refine ⟨c', q', ⟨y', none⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
      (fun n hn => by cases hn)⟩
    have w' : Wf σ1.b.cfg P y'.st := lreach_wf (klsim hNT hr')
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
    obtain ⟨y1, hs1, hk1, hi1', hks⟩ := FL.rest x t.val hix htk
    have hr1 := hs1.klreach hy
    have hr2 : KLReach σ1.b.cfg P ⟨y1, some t.val⟩ :=
      KLReach.step _ _ hr1 (KLStep.take y1 t.val hks (hk1 ▸ htk) (hk1 ▸ hmax))
    exact ⟨c, q, ⟨y1, some t.val⟩, hr2, hk1.trans hk, hi1', (fun hn => by cases hn),
      (fun n' hn' => by cases hn'; exact ⟨m, t, hmn, hbnd, rfl, fun _ => invw_take hi ht hn0⟩)⟩
  | wobs σ n a hsf b' he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hG
    subst hlate
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _, _, n1, _, _, hko⟩ := bobserve_k ho
    have Fw : FollowsWin I G σ.b.cfg P := c ▸ FL.win
    have hko' : logic.kernel.Kernel.observe σ.b.kernel σ1.b.cfg n1 = ok b'.kernel := by
      rw [← c]; exact hko
    have fw : FolW I σ.b.cfg P x b'.kernel := by
      rcases hG.observe hko' with e | g
      · rw [e, ← hk]; exact FolW.here hix
      · exact Fw.observe x n1 b'.kernel hix (by rw [hk]; exact g) (by rw [hk]; exact hko)
    obtain ⟨y', hsteps, hyk, hy'⟩ := fw
    rw [c] at hsteps
    exact ⟨hcf.trans c, bobserve_quieted ho q, ⟨y', some t.val⟩, hsteps.klreach hy, hyk, hy',
      (fun hn => by cases hn), (fun n' hn' => by
        cases hn'
        exact ⟨m, t, hmn, hbnd, rfl, fun _ => obs_invw (hW hsf) ho⟩)⟩
  | wenv σ n a hsf hw1 hev =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW⟩ := hsome n rfl
    exact ⟨c, q, ⟨x, late⟩, hy, hk, hix, (fun hn => by cases hn), (fun n' hn' => by
      cases hn'
      exact ⟨m, t, hmn, hbnd, hlate, fun _ => env_invw (hW hsf) hev⟩)⟩
  | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hG
    subst hlate
    have hen : En ki ENTRYQ σ.b b' := by
      rcases irq_entry_core_task ki ai ti he with hen | ⟨_, _, hthr, _⟩
      · exact hen.mono (by decide)
      · exact absurd her hthr
    have Fw : FollowsWin I G σ.b.cfg P := c ▸ FL.win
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
    exact ⟨c'.trans c, q', ⟨y', some t.val⟩, hsteps.klreach hy, hyk, hy',
      (fun hn => by cases hn), (fun n' hn' => by
        cases hn'
        refine ⟨m, t, hmn, hbnd, rfl, fun hs' => ?_⟩
        dsimp only at hs'
        subst hs'
        exact invw_nest hb hNT htab (hW hsf) ht hm0 her he)⟩
  | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hG
    subst hlate
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, a', ipsr, psp, control, er, _, he⟩)
    have q' : Quieted b'.cfg b'.kernel :=
      coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    have Fn : FollowsNone I G σ.b.cfg P := c ▸ F.toFollowsNone
    have hdrop : KLReach σ1.b.cfg P ⟨x, none⟩ := KLReach.step _ _ hy (KLStep.drop x t.val)
    have fin : ∀ (y' : KSt NT NR NP NL NS NE), KLReach σ1.b.cfg P ⟨y', none⟩ →
        y'.k = b'.kernel → I y' → b'.cfg = σ1.b.cfg →
        b'.cfg = σ1.b.cfg ∧ Quieted b'.cfg b'.kernel ∧
        ∃ y : KLSt NT NR NP NL NS NE, KLReach σ1.b.cfg P y ∧ y.x.k = b'.kernel ∧ I y.x ∧
          ((none : Option Nat) = none → y.late = none ∧
            (safe = false → Inv ti tables hv pv vector ⟨b', hw', safe⟩)) ∧
          (∀ n, (none : Option Nat) = some n → ∃ (m : U16) (t : U8), m.val = n ∧
            ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧
            y.late = some t.val ∧
            (safe = false → InvW ti tables hv pv vector ⟨b', hw', safe⟩ a' n)) := by
      intro y' hr' hyk hy' c'
      refine ⟨c', q', ⟨y', none⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
        (fun n hn => by cases hn)⟩
      subst hs'
      exact inv_core hb hNT hvo htab wf (by rw [← hk]) c (hW hsf) hev hip her he
    rcases hG with hG | hG
    swap
    · obtain ⟨y', hsteps, hyk, hy'⟩ :=
        Direct.fol (by rw [hk, c]; exact hG) Fn.observe hix
      rw [c] at hsteps
      exact fin y' (hsteps.klreach hdrop) hyk hy'
        ((coreret_ksh (ai := ai) (ti := ti) hb hcr).1.trans c)
    have hG' : EOk G σ.b.cfg σ.b.kernel b'.kernel := by rw [c]; exact hG
    rcases irq_entry_core_task ki ai ti he with hen | ⟨t', hbnd', hthr, pc, bm, hd, hen⟩
    · obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
        en_follows_q hb Fn (hen.mono (by decide)) hG' true hix hk (fun _ => q)
      rw [c] at hsteps
      exact fin y' (hsteps.klreach hdrop) hyk hy' (c'.trans c)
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
      have Fm : FollowsNone I G bm.cfg P := cm ▸ Fn
      have rest : ∀ (z : KSt NT NR NP NL NS NE), KLReach σ1.b.cfg P ⟨z, none⟩ →
          z.k = k1 → I z →
          b'.cfg = σ1.b.cfg ∧ ∃ y', KLReach σ1.b.cfg P ⟨y', none⟩ ∧ y'.k = b'.kernel ∧ I y' := by
        intro z hz hzk hiz
        subst hzk
        obtain ⟨z1, hs1, hz1k, hz1⟩ := Fn.settle z rr bm.kernel hiz g2 hset
        rw [c] at hs1
        obtain ⟨c', z2, hs2, hz2k, hz2⟩ :=
          en_follows_q hb Fm henq hGm false hz1 hz1k (fun e => by cases e)
        rw [cm, c] at hs2
        exact ⟨(c'.trans cm).trans c, z2, hs2.klreach (hs1.klreach hz), hz2k, hz2⟩
      have gd : σ.b.kernel.started = true →
          logic.kernel.Kernel.dispatch σ.b.kernel σ.b.cfg t pc = ok k1 → G x.k k1 := by
        intro hst hdk
        rw [hk]
        exact hG' (.dispatch :: ls0) _ _
          (.head _ _ _ bm.kernel _ (.dispatch _ k1 _ rr t pc hst hdk hset) d0)
      rcases hdk with rfl | ⟨hst, hel, hdk⟩
      · obtain ⟨c', y', hr', hyk, hy'⟩ := rest x hdrop hk hix
        exact fin y' hr' hyk hy' c'
      · have g := gd hst hdk
        rw [← hk] at hst hel hdk
        rw [c] at hel hdk
        obtain ⟨x1, cc, hs1, hx1k, hx1ks, hcc, hix1⟩ := FL.ldisp x t pc k1 hix g hst hel hdk
        have hr1 := hs1.klreach hy
        have hr2 := KLReach.step _ _ hr1
          (KLStep.ldisp x1 t pc cc k1 hx1ks (hx1k ▸ hel) hcc (hx1k ▸ hdk))
        obtain ⟨c', y', hr', hyk, hy'⟩ := rest _ hr2 rfl hix1
        exact fin y' hr' hyk hy' c'

/-- **The run with a late dispatch follows every execution of the machine
with the window.** At every state of an execution from `σ1`: the
configuration is `σ1`'s, the Kernel is quieted, a state the run of
`Sched/LateK.lean` reaches has the machine's Kernel state and satisfies
`I`; where no stub waits the run has none waiting and the invariant holds
(unless the last entry ended in the safe state); where a stub waits, the
run has the Task of its vector waiting. Stated for the run that follows
every call the Kernel accepts (the relation `fun _ _ => True`);
`execl_klreach_g` is the statement for the calls an execution makes. -/
theorem execl_klreach [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg P)
    (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg P)
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecL ki ai ti tables hv pv group σ1 τ) :
    τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KLSt NT NR NP NL NS NE, KLReach σ1.b.cfg P y ∧ y.x.k = τ.σ.b.kernel ∧ I y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n)) := by
  induction h with
  | first a0 =>
    exact ⟨rfl, new_quieted h1, ⟨KSt.boot σ1.b.kernel, none⟩, KLReach.boot σ1.b.kernel h1, rfl, hI,
      fun _ => ⟨rfl, fun _ => hi1⟩, (fun n hn => by cases hn)⟩
  | step τ τ' hex hs ih =>
    exact mstepl_follows hb hNT hl hvo htab hbt F FL hs eokd_true ih

/-- **The same for an execution whose calls are named** (2026-12-11): an
execution of `m` steps of the machine with the window from `σ1`, each with
its calls in `G` and its states handed on (`StepOk`), under
`FollowsHw (I n) (G n)` and `FollowsLate (I n) (G n)` for each position. -/
theorem execl_klreach_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {m : Nat} {a0 : arch.cm4.plan.ArchState}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P)
    (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg P)
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOk I G σ1.b.cfg n τ.σ.b.kernel τ'.σ.b.kernel) ⟨σ1, none, a0⟩ m τ) :
    τ.σ.b.cfg = σ1.b.cfg ∧ Quieted τ.σ.b.cfg τ.σ.b.kernel ∧
    ∃ y : KLSt NT NR NP NL NS NE, KLReach σ1.b.cfg P y ∧ y.x.k = τ.σ.b.kernel ∧ I m y.x ∧
      (τ.w = none → y.late = none ∧ (τ.σ.safe = false → Inv ti tables hv pv vector τ.σ)) ∧
      (∀ n, τ.w = some n → ∃ (m : U16) (t : U8), m.val = n ∧
        ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ y.late = some t.val ∧
        (τ.σ.safe = false → InvW ti tables hv pv vector τ.σ τ.ast n)) := by
  induction h with
  | first =>
    exact ⟨rfl, new_quieted h1, ⟨KSt.boot σ1.b.kernel, none⟩, KLReach.boot σ1.b.kernel h1, rfl, hI,
      fun _ => ⟨rfl, fun _ => hi1⟩, (fun n hn => by cases hn)⟩
  | next n τ τ' _ hs ho ih =>
    obtain ⟨c, q, y, hy, hk, hi, r⟩ :=
      mstepl_follows hb hNT hl hvo htab hbt (F n) (FL n) hs ho.1 ih
    exact ⟨c, q, y, hy, hk, ho.2 y.x hi hk, r⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window.** As `property18_pending`, for the machine in which a dispatch
stub can be interrupted at its entry instruction, with the hypothesis of
`property18L` (Δ_dispatch ≤ L_kernel) and what `execl_klreach` assumes. -/
theorem property18_window [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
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
    (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecL ki ai ti tables hv pv group σ1 τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execl_klreach hb hNT hl hvec htab hbt h1 hi1 F FL hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18L_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window whose calls are named** (2026-12-11). As `property18_window`, for an
execution of `m` steps each with its calls in `G` and its states handed on
(`StepOk`). -/
theorem property18_window_g [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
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
    (FL : ∀ n, FollowsLate (I n) (G n) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStepL ki ai ti tables hv pv group)
      (fun n τ τ' => StepOk I G σ1.b.cfg n τ.σ.b.kernel τ'.σ.b.kernel) ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execl_klreach_g hb hNT hl hvec htab hbt h1 hi1 F FL hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18L_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

end P18
