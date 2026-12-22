import Sched.EntryCalls
import Sched.RestoreK
import Sched.WitnessRelease
open Aeneas Aeneas.Std Result

/-! # The `Follows*` structures for a whole Job (2026-12-15)

`Sched/FollowsWitness.lean` satisfies the eight structures with a relation
that holds only observations of the time base. This file satisfies them
with the calls of a whole Job in the relation: the Releases a timer entry
makes, the dispatch, a granted lock, its unlock, and the Job's end.

The execution is divided in phases (`JPh`): `rel` (the timer entry),
`disp` (the dispatch), `lock`, `unlock`, `fin` (the Job's end) and `idle`.
For each phase `JI` is the invariant and `JG` the relation:

- `JQuiet cfg a b`: `b` is what `settle`, `observe`, the Budget's charge or
  an acknowledgement returns on `a`. Each leaves the scheduler state
  (`jquiet_sched`), and is in the relation of every phase.
- `JBig cfg t0 ph a b`: the call of the phase that changes the scheduler
  state: in `rel` a periodic Release that is made, of a Task that held
  none; in `disp` the dispatch of `t0`, which `Sched::select` returns; in
  `lock` a granted lock with no Resource held and no Task selected; in
  `unlock` a granted unlock with no Task selected; in `fin` the return of
  the Job, with no Resource held and no Task selected; in `idle` none.
- `JI P t0 ph x`: what the states of the run satisfy in the phase, before
  its call or after it: the accounts of the released Tasks in `rel`, of the
  Job of `t0` after its dispatch.

`follows_job`, `follows_job_late` and `follows_job_defer`: for every
configuration, every phase and every parameters of the model under which
each Task has an event source of its own and two units of work
(`JobP`), `Follows`, `FollowsLate` and `FollowsDefer` hold of
`JI ph` and `JG ph`, with every cost of a Kernel section 0 and each Job's
work two units, of which the lock takes one (since 2026-12-22 a lock
takes at least one unit of the Job's execution, `KStep.lock`; until then
the work was one unit and `JobP` asked for a lock site). The other five structures follow (`Follows.sel`,
`FollowsSel.hw`, `toFollowsNone`, `toFollowsRest`, `FollowsLate.win`).
`jobp_runparams`: the parameters the Analyzer's link gives
(`runParams`) are such parameters.

Costs of 0 are values the model allows (its premises bound a Kernel
section from above), and the hypothesis of the theorems is that some state
of the run follows, so they make the structures hold; they are not the
costs of the hardware. `Tab/Qemu/WitnessJob.lean` has the execution.
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## No call beside the dispatch and the lock grows a stack -/

theorem rsteps_shrink {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL}
    (h : RSteps cfg s s') : s'.depth.val ≤ s.depth.val ∧ s'.lock_len.val ≤ s.lock_len.val :=
  ⟨(rsteps_sp h).1, (down_rsteps h).1⟩

theorem make_pending_shape {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL} {t : U8}
    (h : logic.sched.Sched.make_pending s cfg t = ok s') :
    s'.depth = s.depth ∧ s'.lock_len = s.lock_len := by
  obtain ⟨_, rfl⟩ := make_pending_ok h; exact ⟨rfl, rfl⟩

theorem serve_slot_shrink {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {i : Usize}
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') :
    k'.sched.depth.val ≤ k.sched.depth.val ∧ k'.sched.lock_len.val ≤ k.sched.lock_len.val := by
  refine ⟨(serve_slot_sp h).1, ?_⟩
  cases serve_slot_cases h with
  | release _ h =>
    rcases periodic_release_eff h with ⟨_, hm⟩ | hr
    · rw [(make_pending_shape hm).2]
    · exact (rsteps_shrink hr).2
  | defer _ h =>
    rcases deferred_release_eff h with ⟨_, hm⟩ | hr
    · rw [(make_pending_shape hm).2]
    · exact (rsteps_shrink hr).2
  | deadline _ h => exact (rsteps_shrink (deadline_miss_eff h)).2
  | budget _ h => exact (rsteps_shrink (budget_event_eff h)).2
  | opend _ h => exact (rsteps_shrink h).2
  | quiet _ _ h => rw [h]
  | kept _ _ h => rw [h]

theorem kin_shrink {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KIn cfg k k') :
    k'.sched.depth.val ≤ k.sched.depth.val ∧ k'.sched.lock_len.val ≤ k.sched.lock_len.val := by
  have eq : k'.sched = k.sched → k'.sched.depth.val ≤ k.sched.depth.val ∧
      k'.sched.lock_len.val ≤ k.sched.lock_len.val := fun e => by rw [e]; exact ⟨le_rfl, le_rfl⟩
  cases h
  case settle r h => exact eq (settle_sched h)
  case ret ec hd h =>
    obtain ⟨r, hf⟩ := job_return_eff h
    refine ⟨?_, (down_finish_top hf).1⟩
    obtain ⟨_, _, _, d, n, c, hd, _, _, _, _, e⟩ := finish_top_ok hf
    rw [e]; dsimp only; omega
  case observe now h => exact eq (observe_sched h)
  case charge t rc b h => exact ⟨le_rfl, le_rfl⟩
  case served i hdue h => exact serve_slot_shrink h
  case deadline t sd h => exact rsteps_shrink (deadline_miss_eff h)
  case intake t sp now off h =>
    rcases intake_release_eff h with ⟨_, hm⟩ | ⟨s1, _, hdf, hrs⟩ | hrs
    · obtain ⟨a, b⟩ := make_pending_shape hm
      rw [a, b]; exact ⟨le_rfl, le_rfl⟩
    · obtain ⟨a, b⟩ := rsteps_shrink hrs
      obtain ⟨_, rfl⟩ := defer_ok hdf
      exact ⟨a, b⟩
    · exact rsteps_shrink hrs
  case fault kind kn h => exact rsteps_shrink (fault_r h)
  case fault_of kind t h => exact rsteps_shrink (fault_of_r h)
  case record kind t h => exact eq (record_event_sched h)
  case ack_stop p h => exact eq (ack_stop_dma_frame h).1
  case ack_reinit p h => exact eq (ack_reinit_frame h).1

/-! ## The phases -/

/-- The phases of the execution. -/
inductive JPh | rel | disp | lock | unlock | fin | idle
  deriving DecidableEq

/-- The calls that leave the scheduler state and that the run follows with
no premise. -/
inductive JQuiet (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | settle (a b : logic.kernel.Kernel NT NR NP NL NS NE) (r : Option U8 × Bool)
      (h : logic.kernel.Kernel.settle a cfg = ok (r, b)) : JQuiet cfg a b
  | observe (a b : logic.kernel.Kernel NT NR NP NL NS NE) (now : U64)
      (h : logic.kernel.Kernel.observe a cfg now = ok b) : JQuiet cfg a b
  | charge (a : logic.kernel.Kernel NT NR NP NL NS NE) (t : U8) (rc : U32)
      (b : logic.budget.Budget NT) (h : logic.budget.Budget.charge a.budget t rc = ok b) :
      JQuiet cfg a { a with budget := b }
  | ack_stop (a b : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_stop_dma a cfg p = ok b) : JQuiet cfg a b
  | ack_reinit (a b : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_reinit a cfg p = ok b) : JQuiet cfg a b

/-- The call of each phase that changes the scheduler state. -/
def JBig (cfg : logic.Config NT NR NP) (t0 : U8) :
    JPh → logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | .rel, a, b => ∃ (t : U8) (i : Usize), rel a.sched t.val = 0 ∧
      logic.kernel.Kernel.periodic_release a cfg t i = ok b ∧
      logic.sched.Sched.make_pending a.sched cfg t = ok b.sched
  | .disp, a, b => ∃ pc, a.sched.depth.val = 0 ∧ logic.sched.Sched.select a.sched cfg = ok (some t0) ∧
      logic.kernel.Kernel.dispatch a cfg t0 pc = ok b
  | .lock, a, b => ∃ r, a.sched.lock_len.val = 0 ∧
      logic.sched.Sched.select a.sched cfg = ok none ∧
      logic.kernel.Kernel.svc_lock a cfg r = ok (true, b)
  | .unlock, a, b => ∃ r, logic.sched.Sched.select a.sched cfg = ok none ∧
      logic.kernel.Kernel.svc_unlock a cfg r = ok (true, b)
  | .fin, a, b => ∃ ec, 0 < a.sched.depth.val ∧
      logic.sched.Sched.select a.sched cfg = ok none ∧
      logic.kernel.Kernel.job_return a cfg ec = ok b
  | .idle, _, _ => False

/-- The relation of a phase. -/
def JG (cfg : logic.Config NT NR NP) (t0 : U8) (ph : JPh)
    (a b : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  JQuiet cfg a b ∨ JBig cfg t0 ph a b

/-- No Kernel section in progress, no Release and no event awaiting its
entry. -/
def JW (x : KSt NT NR NP NL NS NE) : Prop :=
  x.ks = 0 ∧ (∀ k, x.jwait k = false) ∧ ∀ q, x.ewait q = false

/-- Before the dispatch: no Job; each Task has had no Release, or has one
pending with two units of work. -/
def JIdle (x : KSt NT NR NP NL NS NE) : Prop :=
  JW x ∧ x.k.sched.depth.val = 0 ∧ x.k.sched.lock_len.val = 0 ∧
  ∀ t, t < NT.val →
    (rel x.k.sched t = 0 ∧ x.jl t = none ∧ x.el t = none ∧ x.pend t = 0) ∨
    (rel x.k.sched t = 1 ∧ x.pend t = 2)

/-- The Job of `t0` in progress, alone, with `r` units of work left. -/
def JJob (t0 : U8) (r : Nat) (x : KSt NT NR NP NL NS NE) : Prop :=
  JW x ∧ x.k.sched.depth.val = 1 ∧ x.top = t0.val ∧ x.run t0.val = r

/-- The invariant of a phase. -/
def JI (t0 : U8) : JPh → KSt NT NR NP NL NS NE → Prop
  | .rel, x => JIdle x
  | .disp, x => JIdle x ∨ (JJob t0 2 x ∧ x.k.sched.lock_len.val = 0)
  | .lock, x => (JJob t0 2 x ∧ x.k.sched.lock_len.val = 0) ∨
      (JJob t0 1 x ∧ x.k.sched.lock_len.val = 1)
  | .unlock, x => JJob t0 1 x ∧
      (x.k.sched.lock_len.val = 1 ∨ x.k.sched.lock_len.val = 0)
  | .fin, x => (JJob t0 1 x ∧ x.k.sched.lock_len.val = 0) ∨
      (JW x ∧ x.k.sched.depth.val = 0)
  | .idle, x => JW x ∧ x.k.sched.depth.val = 0

/-- What is asked of the model's parameters: Task `t` has the event source
`t`, which releases it and is no deadline's, and two units of work (one
for the lock of `t0`'s Job, which takes at least one, and one to end with).
Until 2026-12-22 one unit, and a lock site of `t0` (`1 ≤ P.S t0`). -/
structure JobP (P : Params) (nt t0 : Nat) : Prop where
  src : ∀ t, t < nt → t < P.NQ ∧ P.relOf t = some t ∧ P.dlOf t = none ∧ 2 ≤ P.C t

section
variable {cfg : logic.Config NT NR NP} {P : Params} {t0 : U8} {ph : JPh}

theorem jquiet_sched {a b : logic.kernel.Kernel NT NR NP NL NS NE} (h : JQuiet cfg a b) :
    b.sched = a.sched := by
  cases h
  case settle r h => exact settle_sched h
  case observe now h => exact observe_sched h
  case charge t rc b h => rfl
  case ack_stop p h => exact (ack_stop_dma_frame h).1
  case ack_reinit p h => exact (ack_reinit_frame h).1

theorem jquiet_kin {a b : logic.kernel.Kernel NT NR NP NL NS NE} (h : JQuiet cfg a b) :
    KIn cfg a b := by
  cases h
  case settle r h => exact .settle _ _ r h
  case observe now h => exact .observe _ _ now h
  case charge t rc b h => exact .charge _ t rc b h
  case ack_stop p h => exact .ack_stop _ _ p h
  case ack_reinit p h => exact .ack_reinit _ _ p h

theorem jquiet_step {x : KSt NT NR NP NL NS NE} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : JQuiet cfg x.k k') : KStep cfg P x { x with k := k' } := by
  generalize hk : x.k = k at h
  cases h <;> subst hk
  case settle r h => exact KStep.settle x r k' h
  case observe now h => exact KStep.observed x now k' h
  case charge t rc b h => exact KStep.charged x t rc b h
  case ack_stop p h => exact KStep.acked_stop x p k' h
  case ack_reinit p h => exact KStep.acked_reinit x p k' h

/-- The invariants read the Kernel state only in the scheduler state. -/
theorem ji_congr {x : KSt NT NR NP NL NS NE} {k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (hI : JI t0 ph x) (h : k'.sched = x.k.sched) : JI t0 ph { x with k := k' } := by
  cases ph <;> simp only [JI, JIdle, JJob, JW, KSt.top, h] at hI ⊢ <;> exact hI

theorem KWSteps.ksteps {x y : KSt NT NR NP NL NS NE} (h : KWSteps cfg P x y) : KSteps cfg P x y := by
  induction h with
  | refl => exact .refl _
  | step y z _ hs _ _ ih => exact .step _ _ _ ih hs

theorem stk_start {s s' : logic.sched.Sched NT NR NL} {t : U8}
    (h : logic.sched.Sched.start s cfg t = ok s') :
    s'.depth.val = s.depth.val + 1 ∧ stk s' s.depth.val = t.val ∧ s'.lock_len = s.lock_len := by
  obtain ⟨_, hd, d, hd', rfl⟩ := start_ok h
  refine ⟨hd', ?_, rfl⟩
  unfold stk
  dsimp only
  rw [get_set _ _ _ _ hd]
  simp

/-- The state after the dispatch. -/
theorem jdisp_post (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} {pc : U32} (hI : JIdle x)
    (hsel : logic.sched.Sched.select x.k.sched cfg = ok (some t0))
    (hd : logic.kernel.Kernel.dispatch x.k cfg t0 pc = ok k') :
    JI t0 .disp { x with
        k := k', run := Function.update x.run t0.val (x.pend t0.val),
        pend := Function.update x.pend t0.val 0,
        ks := 0, kp := t0.val,
        re := Function.update x.re t0.val (P.EP t0.val),
        rb := Function.update x.rb t0.val 1 } := by
  obtain ⟨⟨_, hj, he⟩, hdep, hlk, hall⟩ := hI
  obtain ⟨hdd, hst, hll⟩ := stk_start (dispatch_eff hd)
  obtain ⟨hlt, hr, _⟩ := elig_views.mp (select_some hNT hsel).1
  have hp : x.pend t0.val = 2 := by
    rcases hall t0.val hlt with ⟨h, _⟩ | ⟨_, h⟩
    · rw [h] at hr; cases hr
    · exact h
  refine Or.inr ⟨⟨⟨rfl, hj, he⟩, ?_, ?_, ?_⟩, ?_⟩
  · show k'.sched.depth.val = 1
    omega
  · show stk k'.sched (k'.sched.depth.val - 1) = t0.val
    rw [show k'.sched.depth.val - 1 = x.k.sched.depth.val by omega]; exact hst
  · simp [hp]
  · show k'.sched.lock_len.val = 0
    rw [hll]; exact hlk

set_option maxHeartbeats 1600000 in
/-- **The run follows the call of a phase**: transitions that leave the
Kernel state, then one to the call's result. -/
theorem jbig_follow (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : JI t0 ph x) (g : JBig cfg t0 ph x.k k') :
    ∃ y z : KSt NT NR NP NL NS NE, KWSteps cfg P x y ∧ y.k = x.k ∧ KStep cfg P y z ∧ z.k = k' ∧
      JI t0 ph z := by
  cases ph with
  | rel =>
    obtain ⟨t, i, hr, hs, hm⟩ := g
    obtain ⟨⟨hks, hj, he⟩, hdep, hlk, hall⟩ := hI
    obtain ⟨hlt, _⟩ := make_pending_ok hm
    have hr1 := made_rel hm
    obtain ⟨hjl, hel, hpd⟩ : x.jl t.val = none ∧ x.el t.val = none ∧ x.pend t.val = 0 := by
      rcases hall t.val hlt with ⟨_, h⟩ | ⟨h, _⟩
      · exact h
      · rw [hr] at h; cases h
    obtain ⟨hq, hrq, hnd, hC⟩ := hP.src t.val hlt
    let x1 : KSt NT NR NP NL NS NE := { x with
      jl := Function.update x.jl t.val (some x.now),
      jwait := Function.update x.jwait t.val true }
    let x2 : KSt NT NR NP NL NS NE := { x1 with
      el := Function.update x1.el t.val (some x1.now),
      ewait := Function.update x1.ewait t.val true }
    have s1 : KStep cfg P x x1 := KStep.jarrive x t.val hlt (by intro r hr; rw [hjl] at hr; cases hr)
    have s2 : KStep cfg P x1 x2 := KStep.earrive x1 t.val hq (by
      intro r hr
      have : x.el t.val = some r := hr
      rw [hel] at this; cases this)
    have s3 := KStep.periodic (P := P) x2 t.val t i 2 0 k' hq hks
      (by simp [x2]) hrq hnd (Nat.zero_le _) hs
      (fun _ _ => ⟨by simp [x2, x1], by omega, hC⟩)
    rw [ite_eq_left (show rel x2.k.sched t.val = 0 ∧ rel k'.sched t.val = 1 from ⟨hr, hr1⟩)] at s3
    refine ⟨x2, _, .step _ _ _ (.step _ _ _ (.refl x) s1 le_rfl le_rfl) s2 le_rfl le_rfl, rfl, s3,
      rfl, ⟨rfl, ?_, ?_⟩, ?_, ?_, ?_⟩
    · intro k
      by_cases e : k = t.val
      · subst e; simp
      · simp [x2, x1, e, hj k]
    · intro k
      by_cases e : k = t.val
      · subst e; simp
      · simp [x2, x1, e, he k]
    · show k'.sched.depth.val = 0
      rw [(make_pending_shape hm).1]; exact hdep
    · show k'.sched.lock_len.val = 0
      rw [(make_pending_shape hm).2]; exact hlk
    · intro u hu
      by_cases e : u = t.val
      · subst e
        exact Or.inr ⟨hr1, by simp [x2, x1, hpd]⟩
      · have hru : rel k'.sched u = rel x.k.sched u := by
          rw [(make_pending_views hm).2.1]; simp [e]
        simpa [x2, x1, e, hru] using hall u hu
  | disp =>
    obtain ⟨pc, hd0, hsel, hd⟩ := g
    rcases hI with hI | ⟨⟨_, hdep, htop, _⟩, _⟩
    · refine ⟨x, _, .refl x, rfl, KStep.dispatch x t0 pc 0 k' hI.1.1 hsel (Nat.zero_le _) hd, rfl,
        jdisp_post hNT hP hI hsel hd⟩
    · omega
  | lock =>
    obtain ⟨r, hl0, hsel, hs⟩ := g
    rcases hI with ⟨⟨⟨hks, hj, he⟩, hdep, htop, hrun⟩, _⟩ | ⟨_, h1⟩
    swap
    · omega
    have hm : max 0 1 = 1 := rfl
    obtain ⟨_, _, n, d, c, hn, _, _, e⟩ := lock_ok (svc_lock_eff hs)
    have s1 := KStep.lock (P := P) x hsel hks r 0 0 k' (by rw [htop]; omega) (by rw [htop]; omega)
      (Nat.zero_le _) (Nat.zero_le _) (fun _ _ => Nat.zero_le _) hs
    refine ⟨x, _, .refl x, rfl, s1, rfl, Or.inr ⟨⟨⟨rfl, hj, he⟩, ?_, ?_, ?_⟩, ?_⟩⟩
    · show k'.sched.depth.val = 1
      rw [e]; exact hdep
    · show stk k'.sched (k'.sched.depth.val - 1) = t0.val
      rw [e]; exact htop
    · show Function.update x.run x.top (x.run x.top - max 0 1) t0.val = 1
      rw [htop, Function.update_self, hrun, hm]
    · show k'.sched.lock_len.val = 1
      rw [e]; dsimp only; omega
  | unlock =>
    obtain ⟨r, hsel, hs⟩ := g
    obtain ⟨⟨⟨hks, hj, he⟩, hdep, htop, hrun⟩, hc⟩ := hI
    obtain ⟨hl1, _, _, _, n, c, hn, _, e⟩ := unlock_ok (svc_unlock_eff hs)
    have hl : x.k.sched.lock_len.val = 1 := by
      rcases hc with h | h
      · exact h
      · omega
    have s1 := KStep.unlock (P := P) x hsel hks r 0 k' (by rw [htop]; omega) (by rw [htop]; omega)
      (Nat.zero_le _) (fun _ _ => Nat.zero_le _) hs
    refine ⟨x, _, .refl x, rfl, s1, rfl, ⟨⟨rfl, hj, he⟩, ?_, ?_, ?_⟩, Or.inr ?_⟩
    · show k'.sched.depth.val = 1
      rw [e]; exact hdep
    · show stk k'.sched (k'.sched.depth.val - 1) = t0.val
      rw [e]; exact htop
    · show Function.update x.run x.top (x.run x.top - 0) t0.val = 1
      rw [htop, Function.update_self, hrun]
    · show k'.sched.lock_len.val = 0
      rw [e]; dsimp only; omega
  | fin =>
    obtain ⟨ec, hd, hsel, hs⟩ := g
    rcases hI with ⟨⟨⟨hks, hj, he⟩, hdep, htop, hrun⟩, hl⟩ | ⟨_, h⟩
    swap
    · omega
    obtain ⟨r, hf⟩ := job_return_eff hs
    obtain ⟨_, _, _, d, n, c, hd', _, _, _, _, e⟩ := finish_top_ok hf
    have s1 := KStep.finish (P := P) x hsel hks
      ⟨fun k a h => (by have h' : x.jwait k = true := h; rw [hj k] at h'; cases h'),
       fun k a h => (by have h' : x.ewait k = true := h; rw [he k] at h'; cases h')⟩
      ec 0 k' hd (by rw [htop]; omega) (by rw [htop]; omega) (Nat.zero_le _)
      (fun p hp => by obtain ⟨h, _⟩ := hp; omega) hs
    refine ⟨x, _, .refl x, rfl, s1, rfl, Or.inr ⟨⟨rfl, hj, he⟩, ?_⟩⟩
    show k'.sched.depth.val = 0
    rw [e]; dsimp only; omega
  | idle => exact absurd g id

/-! ## The structures -/

/-- The run follows every transition of a phase's relation, whichever call
it is read as. -/
theorem jfol (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : JI t0 ph x) (g : JG cfg t0 ph x.k k') :
    Fol (JI t0 ph) cfg P x k' := by
  rcases g with g | g
  · exact ⟨_, .step _ _ _ (.refl x) (jquiet_step g), rfl, ji_congr hI (jquiet_sched g)⟩
  · obtain ⟨y, z, h1, _, h2, h3, h4⟩ := jbig_follow hNT hP hI g
    exact ⟨z, .step _ _ _ h1.ksteps h2, h3, h4⟩

/-- The same by transitions that grow no stack, for a call that grows
none. -/
theorem jfolw (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) {x : KSt NT NR NP NL NS NE}
    {k' : logic.kernel.Kernel NT NR NP NL NS NE} (hI : JI t0 ph x) (g : JG cfg t0 ph x.k k')
    (h : KIn cfg x.k k') : FolW (JI t0 ph) cfg P x k' := by
  obtain ⟨hd, hl⟩ := kin_shrink h
  rcases g with g | g
  · exact ⟨_, .step _ _ _ (.refl x) (jquiet_step g) hd hl, rfl, ji_congr hI (jquiet_sched g)⟩
  · obtain ⟨y, z, h1, hy, h2, h3, h4⟩ := jbig_follow hNT hP hI g
    exact ⟨z, .step _ _ _ h1 h2 (by rw [h3, hy]; exact hd) (by rw [h3, hy]; exact hl), h3, h4⟩

/-- **`Follows` holds of each phase.** -/
theorem follows_job (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) (ph : JPh) :
    Follows (JI t0 ph) (JG (NL := NL) (NS := NS) (NE := NE) cfg t0 ph) cfg P where
  start := fun _ _ hI g _ _ => jfol hNT hP hI g
  settle := fun _ _ _ hI g _ => jfol hNT hP hI g
  ret := fun _ _ _ hI g _ _ => jfol hNT hP hI g
  lock := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  unlock := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  observe := fun _ _ _ hI g _ => jfol hNT hP hI g
  charge := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  served := fun _ _ _ _ hI g _ _ _ => jfol hNT hP hI g
  deadline := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  intake := fun _ _ _ _ _ _ hI g _ => jfol hNT hP hI g
  fault := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  fault_of := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  record := fun _ _ _ _ hI g _ => jfol hNT hP hI g
  ack_stop := fun _ _ _ hI g _ => jfol hNT hP hI g
  ack_reinit := fun _ _ _ hI g _ => jfol hNT hP hI g
  dispatch := fun _ _ _ _ hI g _ _ => jfol hNT hP hI g

/-- `FollowsWin` holds of each phase. -/
theorem follows_job_win (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) (ph : JPh) :
    FollowsWin (JI t0 ph) (JG (NL := NL) (NS := NS) (NE := NE) cfg t0 ph) cfg P where
  settle := fun _ r _ hI g h => jfolw hNT hP hI g (.settle _ _ r h)
  ret := fun _ ec _ hI g hd h => jfolw hNT hP hI g (.ret _ _ ec hd h)
  observe := fun _ now _ hI g h => jfolw hNT hP hI g (.observe _ _ now h)
  charge := fun _ t rc b hI g h => jfolw hNT hP hI g (.charge _ t rc b h)
  served := fun _ _ i _ hI g _ hdue h => jfolw hNT hP hI g (.served _ _ i hdue h)
  deadline := fun _ t sd _ hI g h => jfolw hNT hP hI g (.deadline _ _ t sd h)
  intake := fun _ t sp now off _ hI g h => jfolw hNT hP hI g (.intake _ _ t sp now off h)
  fault := fun _ kind kn _ hI g h => jfolw hNT hP hI g (.fault _ _ kind kn h)
  fault_of := fun _ kind t _ hI g h => jfolw hNT hP hI g (.fault_of _ _ kind t h)
  record := fun _ kind t _ hI g h => jfolw hNT hP hI g (.record _ _ kind t h)
  ack_stop := fun _ p _ hI g h => jfolw hNT hP hI g (.ack_stop _ _ p h)
  ack_reinit := fun _ p _ hI g h => jfolw hNT hP hI g (.ack_reinit _ _ p h)

theorem ji_ks {x : KSt NT NR NP NL NS NE} (hI : JI t0 ph x) : x.ks = 0 := by
  cases ph
  · exact hI.1.1
  · rcases hI with h | h
    · exact h.1.1
    · exact h.1.1.1
  · rcases hI with h | h <;> exact h.1.1.1
  · exact hI.1.1.1
  · rcases hI with h | h
    · exact h.1.1.1
    · exact h.1.1
  · exact hI.1.1

/-- The invariants do not read whose Kernel section came last. -/
theorem ji_kp {x : KSt NT NR NP NL NS NE} (hI : JI t0 ph x) (p : Nat) :
    JI t0 ph { x with ks := 0, kp := p } := by
  have h := ji_ks hI
  cases ph <;> simpa only [JI, JIdle, JJob, JW, KSt.top, h] using hI

set_option maxHeartbeats 1600000 in
/-- **`FollowsLate` holds of each phase.** The dispatch of an eligible Task
that is in the relation is the phase's: every other call of the relations
grows no stack. -/
theorem follows_job_late (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) (ph : JPh) :
    FollowsLate (JI t0 ph) (JG (NL := NL) (NS := NS) (NE := NE) cfg t0 ph) cfg P where
  win := follows_job_win hNT hP ph
  rest := fun x _ hI _ => ⟨x, .refl x, rfl, hI, ji_ks hI⟩
  ldisp := by
    intro x t pc k' hI g _ _ hd
    obtain ⟨hdd, hst, _⟩ := stk_start (dispatch_eff hd)
    have grow : ¬ k'.sched.depth.val ≤ x.k.sched.depth.val := by omega
    rcases g with g | g
    · exact absurd (kin_shrink (jquiet_kin g)).1 grow
    cases ph with
    | rel =>
      obtain ⟨_, _, _, _, hm⟩ := g
      rw [(make_pending_shape hm).1] at grow
      exact absurd le_rfl grow
    | disp =>
      obtain ⟨pc', hd0, hsel, hd'⟩ := g
      obtain ⟨_, hst', _⟩ := stk_start (dispatch_eff hd')
      have ht : t = t0 := by
        rw [hst] at hst'
        exact UScalar.eq_of_val_eq hst'
      subst ht
      rcases hI with hI | ⟨⟨_, hdep, _⟩, _⟩
      · exact ⟨x, 0, .refl x, rfl, hI.1.1, Nat.zero_le _, jdisp_post hNT hP hI hsel hd⟩
      · omega
    | lock =>
      obtain ⟨r, _, _, hs⟩ := g
      obtain ⟨_, _, n, d, c, _, _, _, e⟩ := lock_ok (svc_lock_eff hs)
      rw [e] at grow
      exact absurd le_rfl grow
    | unlock =>
      obtain ⟨r, _, hs⟩ := g
      obtain ⟨_, _, _, _, n, c, _, _, e⟩ := unlock_ok (svc_unlock_eff hs)
      rw [e] at grow
      exact absurd le_rfl grow
    | fin =>
      obtain ⟨ec, hd0, _, hs⟩ := g
      exact absurd (kin_shrink (.ret _ _ ec (by scalar_tac) hs)).1 grow
    | idle => exact absurd g id

/-- **`FollowsDefer` holds of each phase**, for every event source. -/
theorem follows_job_defer (hNT : NT.val ≤ 256) (hP : JobP P NT.val t0.val) (ph : JPh) (q0 : Nat) :
    FollowsDefer (JI t0 ph) (JG (NL := NL) (NS := NS) (NE := NE) cfg t0 ph) cfg P q0 where
  late := follows_job_late hNT hP ph
  defer := fun x _ hI _ => ⟨x, 0, .refl x, rfl, ji_ks hI, Nat.zero_le _, ji_kp hI _⟩

/-! ## From one phase to the next, and the first state -/

/-- The boot state is a state of the first phase. -/
theorem ji_boot {k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.sched.Sched.new NL cfg = ok k0.sched) : JI t0 .rel (KSt.boot k0) := by
  obtain ⟨hr, _, hd, _, hl⟩ := new_views h
  exact ⟨⟨rfl, fun _ => rfl, fun _ => rfl⟩, hd, hl, fun t ht => Or.inl ⟨hr t ht, rfl, rfl, rfl⟩⟩

/-- The phase after a phase. -/
def JPh.next : JPh → JPh
  | .rel => .disp | .disp => .lock | .lock => .unlock | .unlock => .fin | .fin => .idle
  | .idle => .idle

/-- What the Kernel state shows when a phase's call was made. -/
def JDone : JPh → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | .rel, _ => True
  | .disp, k => k.sched.depth.val = 1
  | .lock, k => k.sched.lock_len.val = 1
  | .unlock, k => k.sched.lock_len.val = 0
  | .fin, k => k.sched.depth.val = 0
  | .idle, _ => True

/-- **The states are handed on**: a state of a phase whose Kernel state
shows that the phase's call was made is a state of the next. -/
theorem ji_next {x : KSt NT NR NP NL NS NE} (hI : JI t0 ph x) (h : JDone ph x.k) :
    JI t0 ph.next x := by
  cases ph with
  | rel => exact Or.inl hI
  | disp =>
    simp only [JDone] at h
    rcases hI with ⟨_, hd, _⟩ | hI
    · omega
    · exact Or.inl hI
  | lock =>
    simp only [JDone] at h
    rcases hI with ⟨_, h0⟩ | ⟨hj, hl⟩
    · omega
    · exact ⟨hj, Or.inl hl⟩
  | unlock =>
    simp only [JDone] at h
    exact Or.inl ⟨hI.1, h⟩
  | fin =>
    simp only [JDone] at h
    rcases hI with ⟨⟨_, hd, _⟩, _⟩ | hI
    · omega
    · exact hI
  | idle => exact hI

end

/-- The parameters of the Analyzer's link are such parameters, when every
Task has a Budget of two units or more. -/
theorem jobp_runparams {n t0 : Nat} {tasks : List rsk_analyzer.terms.TaskIn}
    {sites : List rsk_analyzer.terms.Site} {p : rsk_analyzer.terms.Params}
    {windows : List rsk_analyzer.terms.Window} {L : Nat → Nat → Nat} (hlen : tasks.length = n)
    (hbud : ∀ t ∈ tasks, 1 < t.budget.val) :
    JobP (runParams n tasks sites p windows L) n t0 := by
  refine ⟨fun t ht => ⟨?_, ?_, ?_, ?_⟩⟩
  · show t < n + (n + (n + (n + 1)))
    omega
  · show (if srcKind n t = 0 ∨ srcKind n t = 3 then some (srcTask n t) else none) = some t
    rw [(kind0 ht).1, (kind0 ht).2]; rfl
  · show (if srcKind n t = 1 then some (srcTask n t) else none) = none
    rw [(kind0 ht).1]; rfl
  · show 2 ≤ (match tasks[t]? with | some t => t.budget.val | none => 0)
    rw [List.getElem?_eq_getElem (by omega)]
    exact hbud _ (List.getElem_mem _)

end P18
