import Sched.NvicDefer
open Aeneas Aeneas.Std Result

/-! # The entries of an execution, by the calls they made (2026-12-15)

`EOk` (`Sched/EntryRun.lean`) asks that every transition of every reading
of an entry as a path be in the relation `G`: an entry is known there by
the Kernel states before and after it, so every path between the two has to
be excluded or allowed. Of an entry that releases, dispatches or locks that
cannot be shown. This file states the condition on the calls themselves.

- `KIn cfg k k'`: `k'` is the result on `k` of one of the Kernel's
  functions an interrupt entry calls beside `dispatch` (`settle`,
  `job_return`, `observe`, the charge of the Budget, a served slot that is
  due, `deadline_miss`, `intake_release`, `fault`, `fault_of`,
  `record_event`, the two acknowledgements).
- `KCl cfg D N k k'`: the same, or the start, or the dispatch of a Task
  `D k` admits, or a lock or an unlock on a state `N` admits. Three
  classes: `CAny` (no restriction), `CSel` (the dispatch is of the Task
  `Sched::select` returns), `CHw` (that, and a lock or an unlock only where
  `Sched::select` returns no Task).
- `GPath C G k k'`: calls of the class `C`, each a transition in `G`, lead
  from `k` to `k'`.
- `EOkC C G cfg k k'`: the condition of 2026-12-11 (`EOkD`), or such a
  sequence of calls. It is the weaker condition, so the theorems below say
  more than the `_g` theorems and follow from them where the old condition
  holds. `EOkL` is the same for the machines with the window, where the
  calls allowed depend on whether a stub waits.

The theorems (`exec_kreach_c`, `execn_kreach_c`, `execp_kreach_c`,
`execl_klreach_c`, `execd_kdreach_c`, and `property18_exec_c`,
`property18_pending_c`, `property18_from_start_c`, `property18_window_c`,
`property18_window_charged_c`) are those of 2026-12-11 under it: one
sequence of calls from the Kernel state an entry found to the one it left
is enough, whichever it is, because the run is asked for the Kernel state
only.

`coreret_gpath`: every entry of the linked Kernel has such a sequence (of
the class `CAny`, with no relation), so the condition excludes no entry by
its form; what it asks is that the calls be in `G`.

`Sched/FollowsJob.lean` has an invariant and a relation under which the
structures hold with a Release, a dispatch, a lock, an unlock and the end
of a Job in the relation, and `Tab/Qemu/WitnessJob.lean` the execution of
the entry cores that makes those calls. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## One call, and a sequence of calls -/

/-- One call of a Kernel function that an interrupt entry makes beside
`dispatch`. -/
inductive KIn (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | settle (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : Option U8 × Bool)
      (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : KIn cfg k k'
  | ret (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (ec : U32) (hd : k.sched.depth > 0#usize)
      (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : KIn cfg k k'
  | observe (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (now : U64)
      (h : logic.kernel.Kernel.observe k cfg now = ok k') : KIn cfg k k'
  | charge (k : logic.kernel.Kernel NT NR NP NL NS NE) (t : U8) (rc : U32)
      (b : logic.budget.Budget NT)
      (h : logic.budget.Budget.charge k.budget t rc = ok b) : KIn cfg k { k with budget := b }
  | served (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize) (hdue : SlotDue k i)
      (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : KIn cfg k k'
  | deadline (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t : U8) (sd : Usize)
      (h : logic.kernel.Kernel.deadline_miss k cfg t sd = ok k') : KIn cfg k k'
  | intake (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t sp : U8) (now : U64) (off : U8)
      (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') : KIn cfg k k'
  | fault (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind : U8) (kn : Bool)
      (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : KIn cfg k k'
  | fault_of (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind t : U8)
      (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : KIn cfg k k'
  | record (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind t : U8)
      (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') : KIn cfg k k'
  | ack_stop (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_stop_dma k cfg p = ok k') : KIn cfg k k'
  | ack_reinit (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_reinit k cfg p = ok k') : KIn cfg k k'

/-- One call of a Kernel function: one of `KIn`, the start, the dispatch of
a Task `D` admits, a lock or an unlock on a state `N` admits. -/
inductive KCl (cfg : logic.Config NT NR NP)
    (D : logic.kernel.Kernel NT NR NP NL NS NE → U8 → Prop)
    (N : logic.kernel.Kernel NT NR NP NL NS NE → Prop) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | inner (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (h : KIn cfg k k') : KCl cfg D N k k'
  | start (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (hs : k.started = false)
      (h : logic.kernel.Kernel.start k cfg = ok k') : KCl cfg D N k k'
  | dispatch (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t : U8) (pc : U32)
      (hst : k.started = true) (hD : D k t)
      (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') : KCl cfg D N k k'
  | lock (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : U8) (v : Bool) (hN : N k)
      (h : logic.kernel.Kernel.svc_lock k cfg r = ok (v, k')) : KCl cfg D N k k'
  | unlock (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : U8) (v : Bool) (hN : N k)
      (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (v, k')) : KCl cfg D N k k'

/-- Any call. -/
def CAny (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop :=
  KCl cfg (fun _ _ => True) (fun _ => True)

/-- Any call, the dispatch only of the Task `Sched::select` returns. -/
def CSel (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop :=
  KCl cfg (fun k t => logic.sched.Sched.select k.sched cfg = ok (some t)) (fun _ => True)

/-- As `CSel`, a lock and an unlock only where `Sched::select` returns no
Task. -/
def CHw (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop :=
  KCl cfg (fun k t => logic.sched.Sched.select k.sched cfg = ok (some t))
    (fun k => logic.sched.Sched.select k.sched cfg = ok none)

/-- A sequence of calls of the class `C`, each in `G`. -/
inductive GPath (C G : logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | done (k : logic.kernel.Kernel NT NR NP NL NS NE) : GPath C G k k
  | step (k k1 k' : logic.kernel.Kernel NT NR NP NL NS NE) (h : C k k1) (g : G k k1)
      (rest : GPath C G k1 k') : GPath C G k k'

section paths
variable {C C' G G' : logic.kernel.Kernel NT NR NP NL NS NE →
  logic.kernel.Kernel NT NR NP NL NS NE → Prop}

theorem GPath.trans {a b c : logic.kernel.Kernel NT NR NP NL NS NE}
    (h1 : GPath C G a b) (h2 : GPath C G b c) : GPath C G a c := by
  induction h1 with
  | done => exact h2
  | step k k1 k' h g _ ih => exact .step _ _ _ h g (ih h2)

theorem GPath.one {a b : logic.kernel.Kernel NT NR NP NL NS NE} (h : C a b) (g : G a b) :
    GPath C G a b := .step _ _ _ h g (.done _)

theorem GPath.mono (hC : ∀ a b, C a b → C' a b) (hG : ∀ a b, G a b → G' a b)
    {a b : logic.kernel.Kernel NT NR NP NL NS NE} (h : GPath C G a b) : GPath C' G' a b := by
  induction h with
  | done => exact .done _
  | step k k1 k' h g _ ih => exact .step _ _ _ (hC _ _ h) (hG _ _ g) ih

end paths

theorem CHw.sel {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : CHw cfg k k') : CSel cfg k k' := by
  cases h with
  | inner h => exact .inner _ _ h
  | start hs h => exact .start _ _ hs h
  | dispatch t pc hst hD h => exact .dispatch _ _ t pc hst hD h
  | lock r v hN h => exact .lock _ _ r v trivial h
  | unlock r v hN h => exact .unlock _ _ r v trivial h

theorem CSel.any {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : CSel cfg k k') : CAny cfg k k' := by
  cases h with
  | inner h => exact .inner _ _ h
  | start hs h => exact .start _ _ hs h
  | dispatch t pc hst hD h => exact .dispatch _ _ t pc hst trivial h
  | lock r v hN h => exact .lock _ _ r v trivial h
  | unlock r v hN h => exact .unlock _ _ r v trivial h

/-- The condition on an entry: the one of 2026-12-11, or calls of the class
`C`, each in `G`, that lead from the Kernel state it found to the one it
left. -/
def EOkC (C G : logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop) (cfg : logic.Config NT NR NP)
    (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  EOkD G cfg k k' ∨ GPath C G k k'

/-- The condition on the entry at position `n`: `EOkC`, and the states of
`I n` at the Kernel state it leaves are states of `I (n + 1)`. -/
def StepOkC (C : logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop)
    (I : Nat → KSt NT NR NP NL NS NE → Prop)
    (G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (n : Nat) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  EOkC C (G n) cfg k k' ∧ ∀ y, I n y → y.k = k' → I (n + 1) y

/-- `StepOk` is the stronger condition. -/
theorem StepOk.calls {C : logic.kernel.Kernel NT NR NP NL NS NE →
      logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {n : Nat} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : StepOk I G cfg n k k') : StepOkC C I G cfg n k k' := ⟨Or.inl h.1, h.2⟩

/-! ## The run follows the calls -/

section follows
variable {I : KSt NT NR NP NL NS NE → Prop}
  {C G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
  {cfg : logic.Config NT NR NP} {P : Params}

theorem gpath_fol (hC : ∀ (x : KSt NT NR NP NL NS NE) k', I x → G x.k k' → C x.k k' →
      Fol I cfg P x k') {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : GPath C G k k') :
    ∀ x : KSt NT NR NP NL NS NE, I x → x.k = k → Fol I cfg P x k' := by
  induction h with
  | done k => intro x hI hk; subst hk; exact Fol.here hI
  | step k k1 k' h g _ ih =>
    intro x hI hk; subst hk
    exact (hC x k1 hI g h).then fun y hy hyk => ih y hy hyk

theorem gpath_folw (hC : ∀ (x : KSt NT NR NP NL NS NE) k', I x → G x.k k' → C x.k k' →
      FolW I cfg P x k') {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : GPath C G k k') :
    ∀ x : KSt NT NR NP NL NS NE, I x → x.k = k → FolW I cfg P x k' := by
  induction h with
  | done k => intro x hI hk; subst hk; exact FolW.here hI
  | step k k1 k' h g _ ih =>
    intro x hI hk; subst hk
    exact (hC x k1 hI g h).then fun y hy hyk => ih y hy hyk

theorem kin_fol (F : FollowsNone I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (g : G x.k k') (h : KIn cfg x.k k') :
    Fol I cfg P x k' := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case settle r h => exact F.settle x r k' hI g h
  case ret ec hd h => exact F.ret x ec k' hI g hd h
  case observe now h => exact F.observe x now k' hI g h
  case charge t rc b h => exact F.charge x t rc b hI g h
  case served i hdue h => exact F.served x false i k' hI g (fun e => by cases e) hdue h
  case deadline t sd h => exact F.deadline x t sd k' hI g h
  case intake t sp now off h => exact F.intake x t sp now off k' hI g h
  case fault kind kn h => exact F.fault x kind kn k' hI g h
  case fault_of kind t h => exact F.fault_of x kind t k' hI g h
  case record kind t h => exact F.record x kind t k' hI g h
  case ack_stop p h => exact F.ack_stop x p k' hI g h
  case ack_reinit p h => exact F.ack_reinit x p k' hI g h

theorem kin_folw (F : FollowsWin I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (g : G x.k k') (h : KIn cfg x.k k') :
    FolW I cfg P x k' := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case settle r h => exact F.settle x r k' hI g h
  case ret ec hd h => exact F.ret x ec k' hI g hd h
  case observe now h => exact F.observe x now k' hI g h
  case charge t rc b h => exact F.charge x t rc b hI g h
  case served i hdue h => exact F.served x false i k' hI g (fun e => by cases e) hdue h
  case deadline t sd h => exact F.deadline x t sd k' hI g h
  case intake t sp now off h => exact F.intake x t sp now off k' hI g h
  case fault kind kn h => exact F.fault x kind kn k' hI g h
  case fault_of kind t h => exact F.fault_of x kind t k' hI g h
  case record kind t h => exact F.record x kind t k' hI g h
  case ack_stop p h => exact F.ack_stop x p k' hI g h
  case ack_reinit p h => exact F.ack_reinit x p k' hI g h

theorem chw_fol (F : FollowsHw I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (g : G x.k k') (h : CHw cfg x.k k') :
    Fol I cfg P x k' := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case inner h => exact kin_fol F.toFollowsNone hI g h
  case start hs h => exact F.start x k' hI g hs h
  case dispatch t pc hst hD h => exact F.dispatch x t pc k' hI g hst hD h
  case lock r v hN h => exact F.lock x r v k' hI g hN h
  case unlock r v hN h => exact F.unlock x r v k' hI g hN h

theorem csel_fol (F : FollowsSel I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (g : G x.k k') (h : CSel cfg x.k k') :
    Fol I cfg P x k' := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case inner h => exact kin_fol F.hw.toFollowsNone hI g h
  case start hs h => exact F.start x k' hI g hs h
  case dispatch t pc hst hD h => exact F.dispatch x t pc k' hI g hst hD h
  case lock r v hN h => exact F.lock x r v k' hI g h
  case unlock r v hN h => exact F.unlock x r v k' hI g h

theorem cany_fol (F : Follows I G cfg P) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : I x) (g : G x.k k') (h : CAny cfg x.k k') :
    Fol I cfg P x k' := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case inner h => exact kin_fol F.sel.hw.toFollowsNone hI g h
  case start hs h => exact F.start x k' hI g hs h
  case dispatch t pc hst hD h => exact F.dispatch x t pc k' hI g (by assumption) h
  case lock r v hN h => exact F.lock x r v k' hI g h
  case unlock r v hN h => exact F.unlock x r v k' hI g h

end follows

/-! ## Every entry is such a sequence -/

section every
variable {cfg : logic.Config NT NR NP}

theorem served_gpath {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : ServedChain cfg k k') :
    GPath (CAny cfg) (fun _ _ => True) k k' := by
  induction h with
  | done k => exact .done _
  | serve k k1 k' i hdue hs _ ih => exact .step _ _ _ (.inner _ _ (.served _ _ i hdue hs)) trivial ih

theorem kacks_gpath {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KAcks cfg k k') :
    GPath (CAny cfg) (fun _ _ => True) k k' := by
  induction h with
  | done k => exact .done _
  | step k k1 k2 k' h1 h2 _ ih =>
    have p1 : GPath (CAny cfg) (fun _ _ => True) k k1 := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact .done _
      · exact .one (.inner _ _ (.ack_stop _ _ p h)) trivial
    have p2 : GPath (CAny cfg) (fun _ _ => True) k1 k2 := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact .done _
      · exact .one (.inner _ _ (.ack_reinit _ _ p h)) trivial
    exact (p1.trans p2).trans ih

theorem kw_gpath {l : Lbl} {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KW cfg l k k') :
    GPath (CAny cfg) (fun _ _ => True) k k' := by
  cases l with
  | start =>
    rcases h with rfl | ⟨hs, h⟩
    · exact .done _
    · exact .one (.start _ _ hs h) trivial
  | dispatch =>
    obtain ⟨k1, r, hd, hs⟩ := h
    have p2 : GPath (CAny cfg) (fun _ _ => True) k1 k' := .one (.inner _ _ (.settle _ _ r hs)) trivial
    rcases hd with rfl | ⟨hst, t, pc, hd⟩
    · exact p2
    · exact .step _ _ _ (.dispatch _ _ t pc hst trivial hd) trivial p2
  | ret =>
    rcases h with rfl | ⟨hd, ec, h⟩
    · exact .done _
    · exact .one (.inner _ _ (.ret _ _ ec hd h)) trivial
  | lock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact .done _
    · exact .one (.lock _ _ r v trivial h) trivial
  | unlock =>
    rcases h with rfl | ⟨r, v, h⟩
    · exact .done _
    · exact .one (.unlock _ _ r v trivial h) trivial
  | intake =>
    rcases h with rfl | ⟨t, sp, now, off, k1, k2, hobs, hk2, hrel⟩
    · exact .done _
    · refine .step _ k1 _ (.inner _ _ (.observe _ _ now hobs)) trivial ?_
      have p3 : GPath (CAny cfg) (fun _ _ => True) k2 k' :=
        .one (.inner _ _ (.intake _ _ t sp now off hrel)) trivial
      rcases hk2 with rfl | ⟨sd, hd⟩
      · exact p3
      · exact .step _ _ _ (.inner _ _ (.deadline _ _ t sd hd)) trivial p3
  | timer =>
    obtain ⟨now, k0, hobs, h⟩ := h
    refine .step _ k0 _ (.inner _ _ (.observe _ _ now hobs)) trivial ?_
    rcases h with rfl | ⟨kc, hc, hch⟩
    · exact .done _
    · rcases hc with rfl | ⟨t, rc, b, hc, rfl⟩
      · exact served_gpath hch
      · exact .step _ _ _ (.inner _ _ (.charge _ t rc b hc)) trivial (served_gpath hch)
  | fault =>
    obtain ⟨kind, kn, h⟩ := h
    exact .one (.inner _ _ (.fault _ _ kind kn h)) trivial
  | fault_of =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact .done _
    · exact .one (.inner _ _ (.fault_of _ _ kind t h)) trivial
  | record =>
    rcases h with rfl | ⟨kind, t, h⟩
    · exact .done _
    · exact .one (.inner _ _ (.record _ _ kind t h)) trivial
  | apply =>
    obtain ⟨r, k1, hs, ha⟩ := h
    exact .step _ _ _ (.inner _ _ (.settle _ _ r hs)) trivial (kacks_gpath ha)

theorem ksh_gpath {ls : List Lbl} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : KSh cfg ls k k') : GPath (CAny cfg) (fun _ _ => True) k k' := by
  induction h with
  | nil k => exact .done _
  | cons l ls k k1 k' h1 _ ih => exact (kw_gpath h1).trans ih

end every

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

/-- **Every entry of the linked Kernel is a sequence of calls.** -/
theorem coreret_gpath (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (h : CoreRet ki ai ti b b') :
    GPath (CAny b.cfg) (fun _ _ => True) b.kernel b'.kernel := by
  obtain ⟨_, ls, _, d⟩ := coreret_ksh (ai := ai) (ti := ti) hb h
  exact ksh_gpath d

/-! ## The entry cores -/

/-- **The run follows an execution whose entries are given by their
calls.** As `exec_kreach_g` (`Sched/EntryRun.lean`), under `StepOkC`. -/
theorem exec_kreach_c {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {P : Params}
    (hb : IsBoundT ki) {b1 b : arch.bound.Bound NT NR NP NL NS NE} {n : Nat}
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (F : ∀ n, Follows (I n) (G n) b1.cfg P) (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (CoreRet ki ai ti)
      (fun n b b' => StepOkC (CAny b1.cfg) I G b1.cfg n b.kernel b'.kernel) b1 n b) :
    ∃ x : KSt NT NR NP NL NS NE, KReach b1.cfg P x ∧ x.k = b.kernel ∧ I n x := by
  obtain ⟨_, x, hs, hk, hx⟩ := rung_follows (cfg := b1.cfg) (P := P) (I := I)
    (inv := fun b => b.cfg = b1.cfg ∧ Quieted b.cfg b.kernel) (kern := fun b => b.kernel)
    (fun n b b' x hi he ho hx hk => by
      obtain ⟨c, q⟩ := hi
      have c' := (coreret_ksh (ai := ai) (ti := ti) hb he).1
      have q' : Quieted b'.cfg b'.kernel := coreret_quieted ki ai ti (isboundt_qbound hb) he q
      have f' : Fol (I n) b1.cfg P x b'.kernel := by
        rcases ho.1 with hG | hG
        · have F' : Follows (I n) (G n) b.cfg P := c ▸ F n
          obtain ⟨_, _, f'⟩ := entry_follows (ai := ai) (ti := ti) hb F' he (c ▸ hG) hx hk q
          rwa [c] at f'
        · exact gpath_fol (fun x k' hI g h => cany_fol (F n) hI g h) hG x hx hk
      obtain ⟨w, hs2, hk2, hw⟩ := f'
      exact ⟨⟨c'.trans c, q'⟩, w, hs2, hk2, ho.2 w hw hk2⟩) h
    (⟨rfl, new_quieted h1⟩ : b1.cfg = b1.cfg ∧ Quieted b1.cfg b1.kernel) hI rfl
  exact ⟨x, hs.reach (KReach.boot b1.kernel h1), hk, hx⟩

/-- **The same for the entries with the controller's statement**
(`StepN`, `Sched/NvicRun.lean`): the structure asks a dispatch only of the
Task `Sched::select` returns, and so does the class of the calls. -/
theorem execn_kreach_c {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {P : Params}
    (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {tables : T} {vector group : Nat → Nat}
    {b1 b : arch.bound.Bound NT NR NP NL NS NE} {n : Nat}
    (hl : Nv.LevelsOk b1.cfg) (hv : Nv.VectorsOk b1.cfg vector group)
    (hbind : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) → vector t.val = n.val)
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (F : ∀ n, FollowsSel (I n) (G n) b1.cfg P) (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (StepN ki ai ti tables vector group)
      (fun n b b' => StepOkC (CSel b1.cfg) I G b1.cfg n b.kernel b'.kernel) b1 n b) :
    ∃ x : KSt NT NR NP NL NS NE, KReach b1.cfg P x ∧ x.k = b.kernel ∧ I n x := by
  obtain ⟨_, x, _, hk, hr, hx⟩ := rung_follows (cfg := b1.cfg) (P := P)
    (I := fun n x => KReach b1.cfg P x ∧ I n x)
    (inv := fun b => b.cfg = b1.cfg ∧ Quieted b.cfg b.kernel) (kern := fun b => b.kernel)
    (fun n b b' x hi he ho hx hk => by
      obtain ⟨c, q⟩ := hi
      have hcr : CoreRet ki ai ti b b' := by
        cases he with
        | other he => exact he.coreret
        | irq hw hw' state st' ipsr psp control er r he hn =>
          exact Or.inr (Or.inl ⟨hw, hw', tables, state, st', ipsr, psp, control, er, r, he⟩)
      have c' := (coreret_ksh (ai := ai) (ti := ti) hb hcr).1
      have q' : Quieted b'.cfg b'.kernel := coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
      have f' : Fol (I n) b1.cfg P x b'.kernel := by
        rcases ho.1 with hG | hG
        · exact (stepn_follows hb hNT hl hv hbind (F n) he hG c q hx.1 hk hx.2).2.2
        · exact gpath_fol (fun x k' hI g h => csel_fol (F n) hI g h) hG x hx.2 hk
      obtain ⟨w, hs2, hk2, hw⟩ := f'
      exact ⟨⟨c'.trans c, q'⟩, w, hs2, hk2, hs2.reach hx.1, ho.2 w hw hk2⟩) h
    (⟨rfl, new_quieted h1⟩ : b1.cfg = b1.cfg ∧ Quieted b1.cfg b1.kernel)
    ⟨KReach.boot b1.kernel h1, hI⟩ rfl
  exact ⟨x, hr, hk, hx⟩

/-! ## The machine of `Sched/NvicPending.lean` -/

variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- `mstep_follows_w` under the condition on the calls. -/
theorem mstep_follows_c [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {cfg : logic.Config NT NR NP} (hl : Nv.LevelsOk cfg)
    (hvo : Nv.VectorsOk cfg vector group) (htab : TabOk ti tables vector NT.val)
    (F : FollowsHw I G cfg P) {σ σ' : MS NT NR NP NL NS NE A}
    {x : KSt NT NR NP NL NS NE} (w : Wf cfg P x.st) (hk : x.k = σ.b.kernel)
    (hc : σ.b.cfg = cfg) (hI : I x) (hq : Quieted cfg σ.b.kernel)
    (hi : Inv ti tables hv pv vector σ) (h : MStep ki ai ti tables hv pv group σ σ')
    (hG : EOkC (CHw cfg) G cfg σ.b.kernel σ'.b.kernel) :
    σ'.b.cfg = cfg ∧ Fol I cfg P x σ'.b.kernel := by
  rcases hG with hG | hG
  · exact mstep_follows_w hb hNT hl hvo htab F w hk hc hI hq hi h hG
  · refine ⟨?_, gpath_fol (fun x k' hI g h => chw_fol F hI g h) hG x hI hk⟩
    rcases mstep_coreret h with e | hcr
    · rw [e]; exact hc
    · exact (coreret_ksh (ai := ai) (ti := ti) hb hcr).1.trans hc

/-- **The run follows every execution of the machine whose steps are given
by their calls, and the invariant holds at every state of it.** As
`execp_kreach_g`, under `StepOkC`. -/
theorem execp_kreach_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 σ : MS NT NR NP NL NS NE A}
    {m : Nat}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg P) (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOkC (CHw σ1.b.cfg) I G σ1.b.cfg n σ.b.kernel σ'.b.kernel) σ1 m σ) :
    σ.b.cfg = σ1.b.cfg ∧ Quieted σ.b.cfg σ.b.kernel ∧
    ∃ x : KSt NT NR NP NL NS NE, KReach σ1.b.cfg P x ∧ x.k = σ.b.kernel ∧ I m x ∧
      (σ.safe = false → Inv ti tables hv pv vector σ) := by
  have := rung_follows (cfg := σ1.b.cfg) (P := P)
    (I := fun n x => KReach σ1.b.cfg P x ∧ I n x)
    (inv := fun σ => σ.b.cfg = σ1.b.cfg ∧ Quieted σ.b.cfg σ.b.kernel ∧
      (σ.safe = false → Inv ti tables hv pv vector σ))
    (kern := fun σ => σ.b.kernel)
    (fun n σ σ' x hinv hs ho hx hk => by
      obtain ⟨c, q, hinv⟩ := hinv
      have hsafe : σ.safe = false := by cases hs <;> assumption
      have hi := hinv hsafe
      have w : Wf σ1.b.cfg P x.st := reach_wf (ksim hNT hx.1)
      obtain ⟨c', y, hsteps, hyk, hy⟩ :=
        mstep_follows_c hb hNT hl hvo htab (F n) w hk c hx.2 (c ▸ q) hi hs ho.1
      have hy' : KReach σ1.b.cfg P y := hsteps.reach hx.1
      have q' : Quieted σ'.b.cfg σ'.b.kernel := by
        rcases mstep_coreret hs with e | hcr
        · rw [e]; exact q
        · exact coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
      have w' : Wf σ1.b.cfg P y.st := reach_wf (ksim hNT hy')
      exact ⟨⟨c', q', fun hs' =>
        mstep_inv hb hNT hl hvo htab w (by rw [← hk]) c w' (by rw [← hyk]) hi hs hs'⟩,
        y, hsteps, hyk, hy', ho.2 y hy hyk⟩) h
    ⟨rfl, new_quieted h1, fun _ => hi1⟩ ⟨KReach.boot σ1.b.kernel h1, hI⟩ rfl
  obtain ⟨⟨c, q, hinv⟩, y, _, hyk, hr, hy⟩ := this
  exact ⟨c, q, y, hr, hyk, hy, hinv⟩

/-! ## The machines with the window -/

/-- The condition on a step of the machines with the window, by whether a
stub waits before and after it. None before: as the machine without the
window. One before and after: calls an interrupt entry makes beside the
dispatch. One before and none after (the stub's core): any calls of the
class `CHw` (the stub dispatched nothing), or first the dispatch of an
eligible Task bound to the stub's exception number, then such calls. -/
def EOkL (ti : arch.cm4.entry.Tables T) (tables : T)
    (G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (w w' : Option Nat)
    (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  EOkD G cfg k k' ∨
  (w = none ∧ GPath (CHw cfg) G k k') ∨
  ((∃ n, w = some n) ∧ (∃ n', w' = some n') ∧ GPath (KIn cfg) G k k') ∨
  (∃ n, w = some n ∧ w' = none ∧ (GPath (CHw cfg) G k k' ∨
    ∃ (m : U16) (t : U8) (pc : U32) (k1 : logic.kernel.Kernel NT NR NP NL NS NE), m.val = n ∧
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) ∧ k.started = true ∧
      Elig cfg k.sched t.val ∧ logic.kernel.Kernel.dispatch k cfg t pc = ok k1 ∧ G k k1 ∧
      GPath (CHw cfg) G k1 k'))

/-- `EOkL`, and the states handed on. -/
def StepOkL (ti : arch.cm4.entry.Tables T) (tables : T)
    (I : Nat → KSt NT NR NP NL NS NE → Prop)
    (G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop)
    (cfg : logic.Config NT NR NP) (n : Nat) (τ τ' : MSL NT NR NP NL NS NE A) : Prop :=
  EOkL ti tables (G n) cfg τ.w τ'.w τ.σ.b.kernel τ'.σ.b.kernel ∧
  ∀ y, I n y → y.k = τ'.σ.b.kernel → I (n + 1) y


set_option maxHeartbeats 3200000 in
/-- `mstepl_follows` under the condition on the calls. -/
theorem mstepl_follows_c [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) {σ1 : MS NT NR NP NL NS NE A}
    {τ τ' : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (F : FollowsHw I G σ1.b.cfg P) (FL : FollowsLate I G σ1.b.cfg P)
    (hs : MStepL ki ai ti tables hv pv group τ τ')
    (hG : EOkL ti tables G σ1.b.cfg τ.w τ'.w τ.σ.b.kernel τ'.σ.b.kernel)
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
  rcases hG with hG | hG
  · exact mstepl_follows hb hNT hl hvo htab hbt F FL hs hG ih
  have hs0 := hs
  have ih0 := ih
  obtain ⟨c, q, ⟨x, late⟩, hy, hk, hix, hnone, hsome⟩ := ih
  dsimp only at hk hix hnone hsome
  have wf : Wf σ1.b.cfg P x.st := lreach_wf (klsim hNT hy)
  cases hs with
  | plain σ σ' a a' hm =>
    obtain ⟨hlate, hinv⟩ := hnone rfl
    dsimp only at hlate c q hk hinv hG
    subst hlate
    have hp : GPath (CHw σ1.b.cfg) G σ.b.kernel σ'.b.kernel := by
      rcases hG with ⟨_, p⟩ | ⟨⟨n, e⟩, _⟩ | ⟨n, e, _⟩
      · exact p
      · cases e
      · cases e
    have hsafe : σ.safe = false := by cases hm <;> assumption
    have hi := hinv hsafe
    obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
      mstep_follows_c hb hNT hl hvo htab F wf hk c hix (c ▸ q) hi hm (Or.inr hp)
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
    exact mstepl_follows hb hNT hl hvo htab hbt F FL hs0 (Or.inr (Or.inl rfl)) ih0
  | wobs σ n a hsf b' he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hG
    subst hlate
    have hp : GPath (KIn σ1.b.cfg) G σ.b.kernel b'.kernel := by
      rcases hG with ⟨e, _⟩ | ⟨_, _, p⟩ | ⟨_, _, e, _⟩
      · cases e
      · exact p
      · cases e
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _⟩ := bobserve_k ho
    obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_folw (fun x k' hI g h => kin_folw FL.win hI g h) hp x hix hk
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
    have hp : GPath (KIn σ1.b.cfg) G σ.b.kernel b'.kernel := by
      rcases hG with ⟨e, _⟩ | ⟨_, _, p⟩ | ⟨_, _, e, _⟩
      · cases e
      · exact p
      · cases e
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, st2, ipsr, psp, control, er, _, he⟩)
    have c' := (coreret_ksh (ai := ai) (ti := ti) hb hcr).1
    obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_folw (fun x k' hI g h => kin_folw FL.win hI g h) hp x hix hk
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
    have c' := (coreret_ksh (ai := ai) (ti := ti) hb hcr).1.trans c
    have hdrop : KLReach σ1.b.cfg P ⟨x, none⟩ := KLReach.step _ _ hy (KLStep.drop x t.val)
    have fin : ∃ y' : KSt NT NR NP NL NS NE, KLReach σ1.b.cfg P ⟨y', none⟩ ∧
        y'.k = b'.kernel ∧ I y' := by
      rcases hG with ⟨e, _⟩ | ⟨_, ⟨_, e⟩, _⟩ | ⟨n', e, _, hp⟩
      · cases e
      · cases e
      cases e
      rcases hp with hp | ⟨m', t', pc, k1, hmn', hbnd', hst, hel, hdk, g, hp⟩
      · obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_fol (fun x k' hI g h => chw_fol F hI g h) hp x hix hk
        exact ⟨y', hsteps.klreach hdrop, hyk, hy'⟩
      · have hmm : m' = m := by scalar_tac
        subst hmm
        have htt : t = t' := by
          rw [hbnd] at hbnd'
          have e := ok_inj hbnd'
          injection e with e
        subst htt
        rw [← hk] at hst hel hdk g
        obtain ⟨x1, cc, hs1, hx1k, hx1ks, hcc, hix1⟩ := FL.ldisp x t pc k1 hix g hst hel hdk
        have hr1 := hs1.klreach hy
        have hr2 := KLReach.step _ _ hr1
          (KLStep.ldisp x1 t pc cc k1 hx1ks (hx1k ▸ hel) hcc (hx1k ▸ hdk))
        obtain ⟨y', hsteps, hyk, hy'⟩ :=
          gpath_fol (fun x k' hI g h => chw_fol F hI g h) hp _ hix1 rfl
        exact ⟨y', hsteps.klreach hr2, hyk, hy'⟩
    obtain ⟨y', hr', hyk, hy'⟩ := fin
    refine ⟨c', q', ⟨y', none⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
      (fun n hn => by cases hn)⟩
    dsimp only at hs'
    subst hs'
    exact inv_core hb hNT hvo htab wf (by rw [← hk]) c (hW hsf) hev hip her he

/-- **The run with a late dispatch follows every execution of the machine
with the window whose steps are given by their calls.** As
`execl_klreach_g`, under `StepOkL`. -/
theorem execl_klreach_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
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
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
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
      mstepl_follows_c hb hNT hl hvo htab hbt (F n) (FL n) hs ho.1 ih
    exact ⟨c, q, y, hy, hk, ho.2 y.x hi hk, r⟩

set_option maxHeartbeats 3200000 in
/-- `mstepd_follows` under the condition on the calls. -/
theorem mstepd_follows_c [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    {G : logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop}
    {P : Params} {q0 : Nat} (hb : IsBoundT ki) (hNT : NT.val ≤ 256) (hq0 : q0 < P.NQ) {σ1 : MS NT NR NP NL NS NE A}
    {τ τ' : MSL NT NR NP NL NS NE A}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (F : FollowsHw I G σ1.b.cfg P) (FD : FollowsDefer I G σ1.b.cfg P q0)
    (hs : MStepD ki ai ti tables hv pv group τ τ')
    (hG : EOkL ti tables G σ1.b.cfg τ.w τ'.w τ.σ.b.kernel τ'.σ.b.kernel)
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
  rcases hG with hG | hG
  · exact mstepd_follows hb hNT hq0 hl hvo htab hbt F FD hs hG ih
  have hs0 := hs
  have ih0 := ih
  obtain ⟨c, q, ⟨x, late, dset⟩, hy, hk, hix, hnone, hsome⟩ := ih
  dsimp only at hk hix hnone hsome
  have wf : Wf σ1.b.cfg P x.st := kdreach_wf hNT hq0 hy
  cases hs with
  | plain σ σ' a a' hm =>
    obtain ⟨hlate, hinv⟩ := hnone rfl
    dsimp only at hlate c q hk hinv hG
    subst hlate
    have hp : GPath (CHw σ1.b.cfg) G σ.b.kernel σ'.b.kernel := by
      rcases hG with ⟨_, p⟩ | ⟨⟨n, e⟩, _⟩ | ⟨n, e, _⟩
      · exact p
      · cases e
      · cases e
    have hsafe : σ.safe = false := by cases hm <;> assumption
    have hi := hinv hsafe
    obtain ⟨c', y', hsteps, hyk, hy'⟩ :=
      mstep_follows_c hb hNT hl hvo htab F wf hk c hix (c ▸ q) hi hm (Or.inr hp)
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
    exact mstepd_follows hb hNT hq0 hl hvo htab hbt F FD hs0 (Or.inr (Or.inl rfl)) ih0
  | wobs σ n a hsf b' he =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hD⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hD hG
    subst hlate
    have hp : GPath (KIn σ1.b.cfg) G σ.b.kernel b'.kernel := by
      rcases hG with ⟨e, _⟩ | ⟨_, _, p⟩ | ⟨_, _, e, _⟩
      · cases e
      · exact p
      · cases e
    obtain ⟨_, _, ho⟩ := observe_core_k hb.observe he
    obtain ⟨hcf, _⟩ := bobserve_k ho
    obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_folw (fun x k' hI g h => kin_folw FD.late.win hI g h) hp x hix hk
    exact ⟨hcf.trans c, bobserve_quieted ho q, ⟨y', some t.val, dset⟩, hsteps.kdreach hy, hyk, hy',
      (fun hn => by cases hn), (fun n' hn' => by
        cases hn'
        exact ⟨m, t, hmn, hbnd, rfl, (fun _ => obs_invw (hW hsf) ho),
          (fun u hu => by
            obtain ⟨v, u8, e1, e2, e3⟩ := hD u hu
            exact ⟨v, u8, e1, e2, fun _ => e3 hsf⟩)⟩)⟩
  | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he hen' hne habove =>
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hD⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hD hG
    subst hlate
    have hp : GPath (KIn σ1.b.cfg) G σ.b.kernel b'.kernel := by
      rcases hG with ⟨e, _⟩ | ⟨_, _, p⟩ | ⟨_, _, e, _⟩
      · cases e
      · exact p
      · cases e
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, st2, ipsr, psp, control, er, _, he⟩)
    have c' := (coreret_ksh (ai := ai) (ti := ti) hb hcr).1
    obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_folw (fun x k' hI g h => kin_folw FD.late.win hI g h) hp x hix hk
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
    obtain ⟨m, t, hmn, hbnd, hlate, hW, hD⟩ := hsome n rfl
    dsimp only at hlate c q hk hW hD hG
    subst hlate
    have hcr : CoreRet ki ai ti σ.b b' :=
      Or.inr (Or.inl ⟨hw1, hw', tables, a, a', ipsr, psp, control, er, _, he⟩)
    have q' : Quieted b'.cfg b'.kernel :=
      coreret_quieted ki ai ti (isboundt_qbound hb) hcr q
    have c' := (coreret_ksh (ai := ai) (ti := ti) hb hcr).1.trans c
    have hdrop : KDReach σ1.b.cfg P q0 ⟨x, none, dset⟩ := KDReach.step _ _ hy (KDStep.drop x t.val dset)
    have fin : ∃ y' : KSt NT NR NP NL NS NE, KDReach σ1.b.cfg P q0 ⟨y', none, dset⟩ ∧
        y'.k = b'.kernel ∧ I y' := by
      rcases hG with ⟨e, _⟩ | ⟨_, ⟨_, e⟩, _⟩ | ⟨n', e, _, hp⟩
      · cases e
      · cases e
      cases e
      rcases hp with hp | ⟨m', t', pc, k1, hmn', hbnd', hst, hel, hdk, g, hp⟩
      · obtain ⟨y', hsteps, hyk, hy'⟩ := gpath_fol (fun x k' hI g h => chw_fol F hI g h) hp x hix hk
        exact ⟨y', hsteps.kdreach hdrop, hyk, hy'⟩
      · have hmm : m' = m := by scalar_tac
        subst hmm
        have htt : t = t' := by
          rw [hbnd] at hbnd'
          have e := ok_inj hbnd'
          injection e with e
        subst htt
        rw [← hk] at hst hel hdk g
        obtain ⟨x1, cc, hs1, hx1k, hx1ks, hcc, hix1⟩ := FD.late.ldisp x t pc k1 hix g hst hel hdk
        have hr1 := hs1.kdreach hy
        have hr2 := KDReach.step _ _ hr1
          (KDStep.ldisp x1 t pc cc k1 dset hx1ks (hx1k ▸ hel) hcc (hx1k ▸ hdk))
        obtain ⟨y', hsteps, hyk, hy'⟩ :=
          gpath_fol (fun x k' hI g h => chw_fol F hI g h) hp _ hix1 rfl
        exact ⟨y', hsteps.kdreach hr2, hyk, hy'⟩
    obtain ⟨y', hr', hyk, hy'⟩ := fin
    refine ⟨c', q', ⟨y', none, dset⟩, hr', hyk, hy', fun _ => ⟨rfl, fun hs' => ?_⟩,
      (fun n hn => by cases hn)⟩
    dsimp only at hs'
    subst hs'
    exact inv_core hb hNT hvo htab wf (by rw [← hk]) c (hW hsf) hev hip her he

/-- **The same for the machine with the deferred entries**
(`Sched/NvicDefer.lean`). As `execd_kdreach_g`, under `StepOkL`. -/
theorem execd_kdreach_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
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
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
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
      mstepd_follows_c hb hNT hq0 hl hvo htab hbt (F n) (FD n) hs ho.1 ih
    exact ⟨c, q, y, hy, hk, ho.2 y.x hi hk, r⟩

/-! ## Property 18 -/

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every boundary of an execution whose entries are given
by their calls.** As `property18_exec_g`, under `StepOkC`. -/
theorem property18_exec_c {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {n : Nat}
    (hb : IsBoundT ki) {b1 b : arch.bound.Bound NT NR NP NL NS NE}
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
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hv : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (h1 : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (F : ∀ n, Follows (I n) (G n) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (CoreRet ki ai ti) (fun n b b' => StepOkC (CAny b1.cfg) I G b1.cfg n b.kernel b'.kernel) b1 n b) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = b.kernel ∧ I n x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨x, hx, hk, hi⟩ := exec_kreach_c (ai := ai) (ti := ti) hb h1 F hI h
  exact ⟨x, hk, hi, fun hpos =>
    property18_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hL i v hv hsched hx hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine whose steps
are given by their calls.** As `property18_pending_g`, under `StepOkC`. -/
theorem property18_pending_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
    (hb : IsBoundT ki) {σ1 σ : MS NT NR NP NL NS NE A}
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
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : ∀ n, FollowsHw (I n) (G n) σ1.b.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot σ1.b.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOkC (CHw σ1.b.cfg) I G σ1.b.cfg n σ.b.kernel σ'.b.kernel) σ1 m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, x, hx, hk, hi, _⟩ := execp_kreach_c hb hNT hl hvec htab h1 hi1 F hI h
  exact ⟨x, hk, hi, fun hpos =>
    property18_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hL i v hvd hsched hx hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **The same from the start entry.** As `property18_from_start_g`. -/
theorem property18_from_start_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
    {G : Nat → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop} {m : Nat}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {σ : MS NT NR NP NL NS NE A}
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
      0 < t.priority.val ∧ prio b1.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio b1.cfg k < prio b1.cfg i →
      prio b1.cfg i ≤ ceil b1.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk b1.cfg) (hvec : Nv.VectorsOk b1.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (h0 : logic.sched.Sched.new NL b0.cfg = ok b0.kernel.sched)
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : ∀ n, FollowsHw (I n) (G n) b1.cfg
      (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I 0 (KSt.boot b1.kernel))
    (h : RunG (MStep ki ai ti tables hv pv group)
      (fun n σ σ' => StepOkC (CHw b1.cfg) I G b1.cfg n σ.b.kernel σ'.b.kernel) ⟨b1, hw1, false⟩ m σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending_c (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb h0 hstart).2 (start_inv hb hNT htab hstart hen) F hI h

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **The same for the machine with the window.** As `property18_window_g`,
under `StepOkL`. -/
theorem property18_window_c [HSpec ai hv] [PSpec ai pv] {I : Nat → KSt NT NR NP NL NS NE → Prop}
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
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execl_klreach_c hb hNT hl hvec htab hbt h1 hi1 F FL hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18L_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **The same with the deferred entries charged.** As
`property18_window_charged_g`, under `StepOkL`. -/
theorem property18_window_charged_c [HSpec ai hv] [PSpec ai pv]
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
      (fun n τ τ' => StepOkL ti tables I G σ1.b.cfg n τ τ') ⟨σ1, none, a0⟩ m τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I m x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) := by
  obtain ⟨_, _, y, hy, hk, hi, _⟩ := execd_kdreach_c hb hNT (by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega) hl hvec htab hbt h1 hi1 F FD hI h
  exact ⟨y.x, hk, hi, fun hpos =>
    property18D_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl
      hprio hbud hDT hKd hL i v hvd hsched hy hpos⟩

end P18
