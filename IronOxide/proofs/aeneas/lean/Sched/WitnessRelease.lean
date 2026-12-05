import Sched.FollowsExec
import Sched.TotalAll
import Sched.SelectLow
import Sched.Calls
open Aeneas Aeneas.Std Result

/-! # A witness of `Along` with a Release and a dispatch (2026-12-04)

`Sched/AlongWitness.lean` gives an execution a run of the model follows in
which one entry observes the time base. The audit's finding asked for one
in which a Job is released, dispatched or takes a lock. This file gives an
execution with a Release and a dispatch, at the level of the Kernel's
functions as extracted (`KCall`: a boundary is the state before and after
one call of `Kernel::periodic_release` or `Kernel::dispatch`), from the
boot state of a run:

- `periodic_release_made`: a periodic release event of a Periodic_Task
  whose Partition is not stopped, whose Deadline from the nominal instant
  is within the operating duration and of which no Release is held makes
  the Release, outside the safe state. The lemmas before this date say what the function did
  whenever it returned (`periodic_release_eff`: the Release was made or
  the scheduler state changed by a response only); this one says which.
- `witness_release_dispatch`: from the boot state, the Task's arrival, its
  release event's arrival, the release event (`KStep.periodic`, the Release
  made: the Task's account holds one unit of work), then `Sched::select`
  returns a Task and `Kernel::dispatch` starts its Job (`KStep.dispatch`:
  one Job on the stack, the Task's Job in progress, its work in `run`).
  Both functions return by the totality theorems (`periodic_release_kt`,
  `dispatch_kt`).
- `witness_along_release_dispatch`: the same as two boundaries of `Along`.
- `witness_from_init`: for the state `Kernel::init` builds on a
  configuration the validation accepts (`CfgW`).

What is supposed, and stays a hypothesis: the configuration (`CfgW`, a
Periodic_Task `t` of non-zero Priority whose first Deadline is within the
operating duration; no configuration is evaluated here, so that one
exists is the validation's and the Generator's business), and of the
model's parameters that an event source `q` releases `t` and `t` has work
(`1 ≤ P.C t`). What it is not: an execution of the entry cores on the
register model (the steps here are the Kernel's functions, not
`timer_core` and `irq_entry_core`), and no lock is taken in it.
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP NL NS NE : Usize}

theorem res_same {α} {r : Result α} {x y : α} (h1 : r = ok x) (h2 : r = ok y) : x = y := by
  rw [h1] at h2; exact ok_inj h2

set_option maxHeartbeats 4000000 in
/-- **A periodic release event makes the Release**: `Kernel::periodic_release`
of a Periodic_Task whose Partition is not stopped, whose Deadline from the
nominal instant is within the operating duration and of which no Release
is held, makes the Release (`Sched::make_pending` on the scheduler state it
was given). -/
theorem periodic_release_made {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k')
    (hkind : ∀ tc, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      tc.kind = logic.KIND_PERIODIC)
    (hstop : ∀ tc b, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      k.stopped.index_usize (UScalar.cast .Usize tc.partition) = ok b → b = false)
    (hod : ∀ tc n d, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      k.timing.nominal.index_usize (UScalar.cast .Usize t) = ok n → n + tc.deadline = ok d →
      d ≤ cfg.operating_duration)
    (hrel : rel k.sched t.val = 0) (hsafe : k.safe_state = false) :
    logic.sched.Sched.make_pending k.sched cfg t = ok k'.sched := by
  unfold logic.kernel.Kernel.periodic_release at h
  peel h
  all_goals first
    | (exfalso
       rename_i h1 _ _ _ _
       have := hkind _ (by assumption)
       simp_all
       done)
    | (have hp := push_event_sched (by assumption)
       dsimp only
       rwa [← hp])
    | (dsimp only
       assumption)
    | (exfalso
       have hr := rel_of_index (by assumption)
       rw [hrel] at hr
       have key : ∀ w : U8, (0 : Nat) = w.val → w = logic.sched.REL_NONE := by
         intro w h
         rw [rel_none]
         apply UScalar.eq_of_val_eq
         simp only [← h]
         rfl
       have hz := key _ hr
       subst hz
       exact absurd (by assumption : (logic.sched.REL_NONE != logic.sched.REL_NONE) = true)
         (by simp))

/-- `make_pending` leaves the Task's Release pending. -/
theorem made_rel {s s' : logic.sched.Sched NT NR NL} {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.sched.Sched.make_pending s cfg t = ok s') : rel s' t.val = 1 := by
  obtain ⟨ht, he⟩ := make_pending_ok h
  rw [he]
  unfold rel
  dsimp only
  rw [get_set _ _ _ _ (by scalar_tac), rel_pending]
  simp

set_option maxHeartbeats 4000000 in
/-- **A run from boot with a Release made and a Job dispatched**, on the
Kernel's functions as extracted. -/
theorem witness_release_dispatch {cfg : logic.Config NT NR NP} {P : Params}
    {k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (hnew : logic.sched.Sched.new NL cfg = ok k0.sched)
    (hk : KT k0) (hc : CT cfg NS) (hNT : NT.val ≤ 256)
    {t : U8} (ht : t.val < NT.val) {i : Usize} (hi : i.val < NS.val)
    (hkind : ∀ tc, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      tc.kind = logic.KIND_PERIODIC)
    (hstop : ∀ tc b, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      k0.stopped.index_usize (UScalar.cast .Usize tc.partition) = ok b → b = false)
    (hod : ∀ tc n d, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      k0.timing.nominal.index_usize (UScalar.cast .Usize t) = ok n → n + tc.deadline = ok d →
      d ≤ cfg.operating_duration)
    (hprio : 0 < prio cfg t.val) (hsafe : k0.safe_state = false)
    {q : Nat} (hq : q < P.NQ) (hrq : P.relOf q = some t.val) (hnd : P.dlOf q = none)
    (hC : 1 ≤ P.C t.val) (pc : U32) :
    ∃ (y z : KSt NT NR NP NL NS NE) (u : U8),
      KSteps cfg P (KSt.boot k0) y ∧
      logic.kernel.Kernel.periodic_release k0 cfg t i = ok y.k ∧
      rel y.k.sched t.val = 1 ∧ y.pend t.val = 1 ∧
      logic.sched.Sched.select y.k.sched cfg = ok (some u) ∧
      logic.kernel.Kernel.dispatch y.k cfg u pc = ok z.k ∧
      KStep cfg P y z ∧ z.run u.val = y.pend u.val ∧
      z.k.sched.depth.val = 1 ∧ job z.k.sched u.val = 1 := by
  obtain ⟨hrel0, hjob0, hdep0, hceil0, _⟩ := new_views hnew
  obtain ⟨k1, h1, hk1⟩ := spec_returns (periodic_release_kt (k := k0) (cfg := cfg) t i hk hc ht hi)
  have hmp := periodic_release_made h1 hkind hstop hod (hrel0 _ ht) hsafe
  have hr1 : rel k1.sched t.val = 1 := made_rel hmp
  obtain ⟨_, he⟩ := make_pending_ok hmp
  let x0 : KSt NT NR NP NL NS NE := KSt.boot k0
  let x1 : KSt NT NR NP NL NS NE := { x0 with
    jl := Function.update x0.jl t.val (some x0.now),
    jwait := Function.update x0.jwait t.val true }
  let x2 : KSt NT NR NP NL NS NE := { x1 with
    el := Function.update x1.el q (some x1.now),
    ewait := Function.update x1.ewait q true }
  let y : KSt NT NR NP NL NS NE := { x2 with
    k := k1, ewait := Function.update x2.ewait q false,
    jwait := Function.update x2.jwait t.val false,
    pend := Function.update x2.pend t.val (x2.pend t.val + 1),
    ks := 0, kp := NT.val + q }
  have s1 : KStep cfg P x0 x1 := KStep.jarrive x0 t.val ht (by intro r hr; cases hr)
  have s2 : KStep cfg P x1 x2 := KStep.earrive x1 q hq (by intro r hr; cases hr)
  have s3 : KStep cfg P x2 y := by
    have h := KStep.periodic (P := P) x2 q t i 1 0 k1 hq rfl
      (by simp [x2]) hrq hnd (Nat.zero_le _) h1
      (fun _ _ => ⟨by simp [x2, x1], le_refl 1, hC⟩)
    simp only [show rel x2.k.sched t.val = 0 ∧ rel k1.sched t.val = 1 from ⟨hrel0 _ ht, hr1⟩] at h
    exact h
  have hs1 : SInv k1.sched := hk1.ki.s
  obtain ⟨o, ho⟩ := select_returns k1.sched cfg hs1.1 hs1.2.1 hNT
  have hjob1 : ∀ k, k < NT.val → job k1.sched k = 0 := by
    intro k hk'; rw [he]; exact hjob0 k hk'
  have hd1 : k1.sched.depth.val = 0 := by rw [he]; exact hdep0
  have hc1 : k1.sched.ceiling.val = 0 := by rw [he]; exact hceil0
  have helig : Elig cfg k1.sched t.val :=
    elig_views.mpr ⟨ht, hr1, hjob1 _ ht, by omega, Or.inl hd1⟩
  cases o with
  | none =>
    exact absurd helig (select_none hNT ho (fun k hk' hj => absurd (hjob1 k hk') hj) t.val)
  | some u =>
    obtain ⟨hu, _⟩ := select_some hNT ho
    have hun : u.val < NT.val := (elig_views.mp hu).1
    obtain ⟨k2, h2, _⟩ := spec_returns
      (dispatch_kt k1 cfg u pc hk1 hc hun (by omega))
    obtain ⟨_, _, d, hd, he2⟩ := start_ok (dispatch_eff h2)
    have s4 := KStep.dispatch (P := P) y u pc 0 k2 rfl ho (Nat.zero_le _) h2
    refine ⟨y, _, u, .step _ _ _ (.step _ _ _ (.step _ _ _ (.refl x0) s1) s2) s3, h1, hr1, ?_,
      ho, h2, s4, ?_, ?_, ?_⟩
    · simp [y, x2, x1, x0, KSt.boot]
    · simp
    · show k2.sched.depth.val = 1
      rw [he2]; dsimp only; omega
    · show job k2.sched u.val = 1
      rw [he2]
      unfold job
      dsimp only
      rw [get_set _ _ _ _ (by scalar_tac), job_running]
      simp

/-- The Kernel's functions as the steps of an execution: a periodic release
event, or the dispatch of the Task `Sched::select` returns, on the Kernel
state of a boundary, the configuration kept. -/
def KCall (b b' : arch.bound.Bound NT NR NP NL NS NE) : Prop :=
  b'.cfg = b.cfg ∧
  ((∃ (t : U8) (i : Usize),
      logic.kernel.Kernel.periodic_release b.kernel b.cfg t i = ok b'.kernel) ∨
   (∃ (u : U8) (pc : U32), logic.sched.Sched.select b.kernel.sched b.cfg = ok (some u) ∧
      logic.kernel.Kernel.dispatch b.kernel b.cfg u pc = ok b'.kernel))

/-- **A witness of `Along` in which a Job is released and dispatched.** -/
theorem witness_along_release_dispatch {P : Params}
    (b1 : arch.bound.Bound NT NR NP NL NS NE)
    (hnew : logic.sched.Sched.new NL b1.cfg = ok b1.kernel.sched)
    (hk : KT b1.kernel) (hc : CT b1.cfg NS) (hNT : NT.val ≤ 256)
    {t : U8} (ht : t.val < NT.val) {i : Usize} (hi : i.val < NS.val)
    (hkind : ∀ tc, b1.cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      tc.kind = logic.KIND_PERIODIC)
    (hstop : ∀ tc b, b1.cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      b1.kernel.stopped.index_usize (UScalar.cast .Usize tc.partition) = ok b → b = false)
    (hod : ∀ tc n d, b1.cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      b1.kernel.timing.nominal.index_usize (UScalar.cast .Usize t) = ok n →
      n + tc.deadline = ok d → d ≤ b1.cfg.operating_duration)
    (hprio : 0 < prio b1.cfg t.val) (hsafe : b1.kernel.safe_state = false)
    {q : Nat} (hq : q < P.NQ) (hrq : P.relOf q = some t.val) (hnd : P.dlOf q = none)
    (hC : 1 ≤ P.C t.val) (pc : U32) :
    ∃ (b2 b3 : arch.bound.Bound NT NR NP NL NS NE) (y z : KSt NT NR NP NL NS NE) (u : U8),
      Along KCall b1.cfg P b1 (KSt.boot b1.kernel) b2 y ∧
      Along KCall b1.cfg P b1 (KSt.boot b1.kernel) b3 z ∧
      rel b2.kernel.sched t.val = 1 ∧ y.pend t.val = 1 ∧
      b3.kernel.sched.depth.val = 1 ∧ job b3.kernel.sched u.val = 1 ∧
      z.run u.val = y.pend u.val := by
  obtain ⟨y, z, u, hsteps, h1, hr1, hp, hsel, h2, s4, hrun, hdep, hjob⟩ :=
    witness_release_dispatch hnew hk hc hNT ht hi hkind hstop hod hprio hsafe hq hrq hnd hC pc
  have a2 : Along KCall b1.cfg P b1 (KSt.boot b1.kernel) { b1 with kernel := y.k } y :=
    .next b1 _ _ y .first ⟨rfl, Or.inl ⟨t, i, h1⟩⟩ hsteps rfl
  have a3 : Along KCall b1.cfg P b1 (KSt.boot b1.kernel) { b1 with kernel := z.k } z :=
    .next _ _ y z a2 ⟨rfl, Or.inr ⟨u, pc, hsel, h2⟩⟩ (.step _ _ _ (.refl y) s4) rfl
  exact ⟨_, _, y, z, u, a2, a3, hr1, hp, hdep, hjob, hrun⟩

/-- `Kernel::init` does not leave the safe state entered. -/
theorem init_safe {cfg : logic.Config NT NR NP} {k0 kold : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.kernel.Kernel.init kold cfg = ok k0) : k0.safe_state = false := by
  unfold logic.kernel.Kernel.init at h
  peel h
  rfl

/-- `Kernel::init` leaves no Partition stopped. -/
theorem init_stopped {cfg : logic.Config NT NR NP} {k0 kold : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.kernel.Kernel.init kold cfg = ok k0) : k0.stopped = Array.repeat NP false := by
  unfold logic.kernel.Kernel.init at h
  peel h
  rfl

/-- **The witness from the state `Kernel::init` builds**, for a
configuration the validation accepts (`CfgW`). -/
theorem witness_from_init {P : Params} (b1 : arch.bound.Bound NT NR NP NL NS NE)
    {kold : logic.kernel.Kernel NT NR NP NL NS NE}
    (hinit : logic.kernel.Kernel.init kold b1.cfg = ok b1.kernel)
    (hw : CfgW b1.cfg) (hns : b1.cfg.slot_count.val = NS.val)
    (hne : 0 < NE.val ∧ NE.val < 1073741824)
    {t : U8} (ht : t.val < NT.val) {i : Usize} (hi : i.val < NS.val)
    (hkind : ∀ tc, b1.cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      tc.kind = logic.KIND_PERIODIC)
    (hod : ∀ tc n d, b1.cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc →
      b1.kernel.timing.nominal.index_usize (UScalar.cast .Usize t) = ok n →
      n + tc.deadline = ok d → d ≤ b1.cfg.operating_duration)
    (hprio : 0 < prio b1.cfg t.val)
    {q : Nat} (hq : q < P.NQ) (hrq : P.relOf q = some t.val) (hnd : P.dlOf q = none)
    (hC : 1 ≤ P.C t.val) (pc : U32) :
    ∃ (b2 b3 : arch.bound.Bound NT NR NP NL NS NE) (y z : KSt NT NR NP NL NS NE) (u : U8),
      Along KCall b1.cfg P b1 (KSt.boot b1.kernel) b2 y ∧
      Along KCall b1.cfg P b1 (KSt.boot b1.kernel) b3 z ∧
      rel b2.kernel.sched t.val = 1 ∧ y.pend t.val = 1 ∧
      b3.kernel.sched.depth.val = 1 ∧ job b3.kernel.sched u.val = 1 ∧
      z.run u.val = y.pend u.val := by
  refine witness_along_release_dispatch b1 (new_eff hinit) (new_ok hw hne hinit).1
    (cfgw_ct hw hns) (by have := hw.nt.2; omega) ht hi hkind ?_ hod hprio (init_safe hinit) hq hrq hnd hC pc
  intro tc b _ hb
  rw [init_stopped hinit] at hb
  obtain ⟨hlt, rfl⟩ := index_ok hb
  simp

end P18
