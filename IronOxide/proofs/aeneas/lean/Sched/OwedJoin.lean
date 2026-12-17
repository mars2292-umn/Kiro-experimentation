import Sched.OwedRun
import Sched.OwedPay
import Sched.StaleDeferLink
open Aeneas Aeneas.Std Result

/-!
# The owed unwinds counted on the machine and in the run, step by step (2026-12-16)

`Sched/OwedRun.lean` counts the stub entries over an owed unwind on the
machine; `Sched/OwedPay.lean` counts those the stale stub's run charges to
a Release. This file carries both counts through one joint run (`JR`,
`Sched/NvicStaleRun.lean`), per Task and per Release, and proves that they
agree at every step.

- `Cts`: the counts since a Task's last Release. `kstep_made`: a pending
  allowance that grows is the Kernel's Release of that Task, so this is
  where the counts start again.
- `JRC`: the joint run with the counts, constructor for constructor and
  premise for premise `JR`; `JRC.jr` and `JR.counted`: the same runs. Its
  parameter `Rule` (2026-12-17) names what more a run keeps to; with
  `Rule.any` it is nothing. `strict` below is `Rule.strict`; `full`, `nobev`
  and `taken` are used by `Sched/OwedFree.lean`.
- `Cts.aft`, `Cts.idle` (2026-12-17): the same counts after the Release
  ended or was dropped. `jrc_oexec_all`: `own` and `aft` together are
  entries over an owed unwind of the machine.
- `counts_agree`: the entries counted on the machine are those counted in
  the run, with and without time. `counts_le_responses`: each entry over an
  owed unwind has its response inside a window that ended a Job.
- `counts_paid`: where the run takes with time every entry the Release can
  pay (`strict`), all of them are paid and the Job's own need is left.
  `counts_pay_step`: the step `strict` asks for is there while the Release
  can pay.
- `owed_one_paid_machine`: the same under `runParams3`, the parameters the
  Analyzer's output is linked to, with at most one entry per Release.

What is not derived here: that at most one such entry falls on one Release
(the user accepted it as an assumption, 2026-12-15); that a Release's
deferred entries take no more than the Analyzer's deferral term (a premise
of `owed_one_paid_machine`); and which transitions accompany each step of
the machine, which is `JR`'s own assumption. `oth` counts the entries that
dispatched nothing over a pending Release with no unwind owed (a stub whose
core found a stack violation); they are in the same bound.

Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The counts -/

/-- The counts of each Task's last Release: `dem`, the execution demand it
was given; on the machine, the entries of the Task's stub that dispatched
nothing while the Release was pending, `own` over an owed unwind and `oth`
the others; in the run, `run` of those entries that took time, paid from
the Release, and `un` that took none; `dfr`, the time its deferred entries
took. Of the entries after that Release ended or was dropped, with no
Release pending (2026-12-17): `aft`, those over an owed unwind, and `idle`,
those whose vector was pending again and that took no time in the run. -/
structure Cts where
  dem : Nat → Nat
  own : Nat → Nat
  oth : Nat → Nat
  run : Nat → Nat
  un : Nat → Nat
  dfr : Nat → Nat
  aft : Nat → Nat
  idle : Nat → Nat

def Cts.zero : Cts :=
  ⟨fun _ => 0, fun _ => 0, fun _ => 0, fun _ => 0, fun _ => 0, fun _ => 0, fun _ => 0, fun _ => 0⟩

/-- The counts after a transition that took the pending allowances from
`f` to `g`: a Task whose allowance grew has a new Release (`kstep_made`),
and its counts start again. -/
def Cts.rel (κ : Cts) (f g : Nat → Nat) : Cts where
  dem := fun t => if f t < g t then g t else κ.dem t
  own := fun t => if f t < g t then 0 else κ.own t
  oth := fun t => if f t < g t then 0 else κ.oth t
  run := fun t => if f t < g t then 0 else κ.run t
  un := fun t => if f t < g t then 0 else κ.un t
  dfr := fun t => if f t < g t then 0 else κ.dfr t
  aft := fun t => if f t < g t then 0 else κ.aft t
  idle := fun t => if f t < g t then 0 else κ.idle t

/-- The entries of `t`'s stub since its last Release that the assumption of
2026-12-15 is about: at most one. -/
def Cts.all (κ : Cts) (t : Nat) : Nat := κ.own t + κ.oth t + κ.aft t

/-- One entry of `t`'s stub on the machine, called with the record `a`. -/
def Cts.entry (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ with
    own := Function.update κ.own t (κ.own t + owes a)
    oth := Function.update κ.oth t (κ.oth t + (1 - owes a)) }

/-- The entry took time, paid from the Release. -/
def Cts.charge (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ.entry t a with run := Function.update κ.run t (κ.run t + 1) }

/-- The entry took no time. -/
def Cts.free (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ.entry t a with un := Function.update κ.un t (κ.un t + 1) }

/-- An entry beside which the run dispatched the Task: were an unwind owed
at it, it is counted, as one that took none. -/
def Cts.lost (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ with
    own := Function.update κ.own t (κ.own t + owes a)
    un := Function.update κ.un t (κ.un t + owes a) }

/-- An entry of `t`'s stub with no Release of `t` pending. -/
def Cts.after (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ with aft := Function.update κ.aft t (κ.aft t + owes a) }

/-- Such an entry that returned with its vector pending and took no time. -/
def Cts.skip (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) : Cts :=
  { κ.after t a with idle := Function.update κ.idle t (κ.idle t + 1) }

/-- A deferred entry of `u` took `c`. -/
def Cts.defer (κ : Cts) (u c : Nat) : Cts :=
  { κ with dfr := Function.update κ.dfr u (κ.dfr u + c) }

/-! ## What a transition does to a pending allowance -/

theorem normPend_pend (s : logic.sched.Sched NT NR NL) (f : Nat → Nat) (t : Nat) :
    normPend s f t = f t ∨ normPend s f t = 0 := by
  unfold normPend; split <;> simp

set_option maxHeartbeats 4000000 in
/-- **A transition keeps a pending allowance, ends it, or makes a Release**:
no transition of `KStep` takes a part of one, and one that grows is the
Kernel's Release of that Task. -/
theorem kstep_made {cfg : logic.Config NT NR NP} {P : Params} {x x' : KSt NT NR NP NL NS NE}
    (h : KStep cfg P x x') (t : Nat) :
    x'.pend t = x.pend t ∨ x'.pend t = 0 ∨
      (x.pend t < x'.pend t ∧ rel x.k.sched t ≠ 1 ∧ rel x'.k.sched t = 1) := by
  have nrm : ∀ (s : logic.sched.Sched NT NR NL),
      normPend s x.pend t = x.pend t ∨ normPend s x.pend t = 0 ∨
        (x.pend t < normPend s x.pend t ∧ rel x.k.sched t ≠ 1 ∧ rel s t = 1) := fun s =>
    (normPend_pend s x.pend t).imp id Or.inl
  have made : ∀ (u d : Nat) (s : logic.sched.Sched NT NR NL), rel x.k.sched u ≠ 1 → rel s u = 1 →
      Function.update x.pend u (x.pend u + d) t = x.pend t ∨
      Function.update x.pend u (x.pend u + d) t = 0 ∨
      (x.pend t < Function.update x.pend u (x.pend u + d) t ∧ rel x.k.sched t ≠ 1 ∧
        rel s t = 1) := by
    intro u d s h1 h2
    by_cases e : t = u
    · subst e
      rw [Function.update_self]
      by_cases hd : d = 0
      · left; omega
      · right; right; exact ⟨by omega, h1, h2⟩
    · left; rw [Function.update_of_ne e]
  cases h with
  | periodic q u i d c k' hq hk hw hrel hnd hc hs hmade
  | intake q u sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i e; exact made _ _ _ (by rw [e.1]; decide) e.2
    · exact nrm _
  | deferred q u i d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i e; exact made _ _ _ (by rw [e.1]; decide) e.2
    · exact nrm _
  | dispatch u pc c k' hk hsel hc hs =>
    dsimp only
    by_cases e : t = u.val
    · right; left; rw [e, Function.update_self]
    · left; rw [Function.update_of_ne e]
  | _ => first | exact Or.inl rfl | exact nrm _

/-! ## Segments with the counts -/

/-- `Seg` with the counts: each transition of the run may make a Release.
`nb`: no Budget event ahead of an owed vector, the one transition beside
those of the Kernel's functions that takes a Budget allowance. -/
inductive SegC (nb : Prop) (cfg : logic.Config NT NR NP) (P : Params) (want : Nat → Bool)
    (G : KNSt NT NR NP NL NS NE → Prop) (y : KNSt NT NR NP NL NS NE) (κ : Cts) :
    KNSt NT NR NP NL NS NE → Cts → Prop
  | refl : SegC nb cfg P want G y κ y κ
  | k (x x' : KSt NT NR NP NL NS NE) (l : Option Nat) (owe bud rep : Nat → Bool) (κ1 : Cts)
      (h : SegC nb cfg P want G y κ ⟨x, l, owe, bud, rep⟩ κ1) (hs : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : l ≠ none → x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val)
      (hj : KJob cfg P x x' → G ⟨x, l, owe, bud, rep⟩) :
      SegC nb cfg P want G y κ ⟨x', l, oweK owe want x.k.sched x'.k.sched,
        oweK bud want x.k.sched x'.k.sched, oweK rep want x.k.sched x'.k.sched⟩
        (κ1.rel x.pend x'.pend)
  | ext (y1 y2 : KNSt NT NR NP NL NS NE) (κ1 : Cts) (h : SegC nb cfg P want G y κ y1 κ1)
      (hs : ExtStep cfg P y1 y2) (hnb : nb → y2.bud = y1.bud) : SegC nb cfg P want G y κ y2 κ1

section seg
variable {nb : Prop} {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
  {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE} {κ κ' : Cts}

theorem SegC.seg (h : SegC nb cfg P want G y κ y' κ') : Seg cfg P want G y y' := by
  induction h with
  | refl => exact .refl _
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih => exact .k _ _ _ _ _ _ _ ih hs hdp hlk hj
  | ext y1 y2 κ1 _ hs _ ih => exact .ext _ _ _ ih hs

theorem Seg.counted (h : Seg cfg P want G y y') (κ : Cts) : ∃ κ', SegC False cfg P want G y κ y' κ' := by
  induction h with
  | refl => exact ⟨_, .refl⟩
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    obtain ⟨κ1, h1⟩ := ih
    exact ⟨_, .k _ _ _ _ _ _ _ h1 hs hdp hlk hj⟩
  | ext y1 y2 _ hs ih =>
    obtain ⟨κ1, h1⟩ := ih
    exact ⟨_, .ext _ _ _ h1 hs (fun f => f.elim)⟩

/-- A segment counts no entry: a count stays or starts again. -/
theorem SegC.own_le (h : SegC nb cfg P want G y κ y' κ') (t : Nat) : κ'.own t ≤ κ.own t := by
  induction h with
  | refl => exact Nat.le_refl _
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    refine Nat.le_trans ?_ ih
    simp only [Cts.rel]
    first | exact Nat.le_refl _ | (split <;> omega)
  | ext y1 y2 κ1 _ hs _ ih => exact ih

theorem SegC.cnt_le (h : SegC nb cfg P want G y κ y' κ') (t : Nat) :
    κ'.own t + κ'.aft t ≤ κ.own t + κ.aft t := by
  induction h with
  | refl => exact Nat.le_refl _
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    refine Nat.le_trans ?_ ih
    simp only [Cts.rel]
    by_cases e : x.pend t < x'.pend t
    · simp only [e, ↓reduceIte]; omega
    · simp only [e, ↓reduceIte]; exact Nat.le_refl _
  | ext y1 y2 κ1 _ hs _ ih => exact ih

end seg

/-! What one entry adds to a Task's entries over an owed unwind. -/

theorem upd_add_le (f : Nat → Nat) (u w v : Nat) : Function.update f u (f u + w) v ≤ f v + w := by
  by_cases e : v = u
  · subst e; rw [Function.update_self]
  · rw [Function.update_of_ne e]; omega

theorem Cts.entry_le (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) (v : Nat) :
    (κ.entry t a).own v + (κ.entry t a).aft v ≤ κ.own v + κ.aft v + owes a := by
  have := upd_add_le κ.own t (owes a) v
  simp only [Cts.entry]; omega

theorem Cts.after_le (κ : Cts) (t : Nat) (a : arch.cm4.plan.ArchState) (v : Nat) :
    (κ.after t a).own v + (κ.after t a).aft v ≤ κ.own v + κ.aft v + owes a := by
  have := upd_add_le κ.aft t (owes a) v
  simp only [Cts.after]; omega

/-! ## How the counts agree -/

/-- **The two counts agree**, and the Release's allowance is what its
demand leaves after them. `count`: the entries of a Task's stub over its
pending Release, counted on the machine, are those the run takes with and
without time. `left`: a pending Release still holds its demand but one `Kd`
for each entry the run took with time and what its deferred entries took.
`spent`: where the run takes every such entry with time that the Release
can pay (`strict`), one taken without left at most one `Kd`. -/
def Good (strict : Prop) (P : Params) (pend : Nat → Nat) (κ : Cts) : Prop :=
  (∀ t, κ.run t + κ.un t = κ.own t + κ.oth t) ∧
  (∀ t, 0 < pend t → κ.dem t ≤ pend t + κ.run t * P.Kd + κ.dfr t) ∧
  (strict → ∀ t, 0 < pend t → 0 < κ.un t → pend t ≤ P.Kd)

section good
variable {strict : Prop} {P : Params} {f g : Nat → Nat} {κ : Cts}

theorem good_zero (strict : Prop) (P : Params) : Good strict P (fun _ => 0) Cts.zero :=
  ⟨fun _ => rfl, fun _ h => absurd h (by simp), fun _ _ h => absurd h (by simp)⟩

theorem Good.rel (h : Good strict P f κ) (hg : ∀ t, g t = f t ∨ g t = 0 ∨ f t < g t) :
    Good strict P g (κ.rel f g) := by
  obtain ⟨h1, h2, h3⟩ := h
  refine ⟨fun t => ?_, fun t ht => ?_, fun hs t ht hu => ?_⟩ <;>
    simp only [Cts.rel] at * <;> by_cases hc : f t < g t
  · simp only [ite_eq_left hc]
  · simp only [ite_eq_right hc]; exact h1 t
  · simp only [ite_eq_left hc]; omega
  · simp only [ite_eq_right hc]
    have e : g t = f t := by have := hg t; omega
    rw [e] at ht ⊢; exact h2 t ht
  · simp [hc] at hu
  · simp only [ite_eq_right hc] at hu
    have e : g t = f t := by have := hg t; omega
    rw [e] at ht ⊢; exact h3 hs t ht hu

theorem Good.charge (h : Good strict P f κ) (t : Nat) (a : arch.cm4.plan.ArchState)
    (hp : P.Kd < f t) : Good strict P (Function.update f t (f t - P.Kd)) (κ.charge t a) := by
  obtain ⟨h1, h2, h3⟩ := h
  have ho := owes_le a
  refine ⟨fun u => ?_, fun u hu => ?_, fun hs u hu hn => ?_⟩ <;>
    simp only [Cts.charge, Cts.entry] at * <;> by_cases e : u = t
  · subst e; simp only [Function.update_self]; have := h1 u; omega
  · simp only [Function.update_of_ne e]; exact h1 u
  · subst e; simp only [Function.update_self] at *
    have := h2 u (by omega)
    rw [Nat.succ_mul]; omega
  · simp only [Function.update_of_ne e] at *; exact h2 u hu
  · subst e; simp only [Function.update_self] at *
    have := h3 hs u (by omega) hn; omega
  · simp only [Function.update_of_ne e] at *; exact h3 hs u hu hn

theorem Good.free (h : Good strict P f κ) (t : Nat) (a : arch.cm4.plan.ArchState)
    (hp : strict → f t ≤ P.Kd) : Good strict P f (κ.free t a) := by
  obtain ⟨h1, h2, h3⟩ := h
  have ho := owes_le a
  refine ⟨fun u => ?_, fun u hu => h2 u hu, fun hs u hu hn => ?_⟩ <;>
    simp only [Cts.free, Cts.entry] at * <;> by_cases e : u = t
  · subst e; simp only [Function.update_self]; have := h1 u; omega
  · simp only [Function.update_of_ne e]; exact h1 u
  · subst e; exact hp hs
  · simp only [Function.update_of_ne e] at *; exact h3 hs u hu hn

theorem Good.lost (h : Good strict P f κ) (t : Nat) (a : arch.cm4.plan.ArchState) :
    Good strict P (Function.update f t 0) (κ.lost t a) := by
  obtain ⟨h1, h2, h3⟩ := h
  refine ⟨fun u => ?_, fun u hu => ?_, fun hs u hu hn => ?_⟩ <;>
    simp only [Cts.lost] at * <;> by_cases e : u = t
  · subst e; simp only [Function.update_self]; have := h1 u; omega
  · simp only [Function.update_of_ne e]; exact h1 u
  · subst e; simp at hu
  · simp only [Function.update_of_ne e] at *; exact h2 u hu
  · subst e; simp at hu
  · simp only [Function.update_of_ne e] at *; exact h3 hs u hu hn

theorem Good.defer (h : Good strict P f κ) {u c : Nat} (hp : c < f u) :
    Good strict P (Function.update f u (f u - c)) (κ.defer u c) := by
  obtain ⟨h1, h2, h3⟩ := h
  refine ⟨h1, fun t ht => ?_, fun hs t ht hn => ?_⟩ <;>
    simp only [Cts.defer] at * <;> by_cases e : t = u
  · subst e; simp only [Function.update_self] at *; have := h2 t (by omega); omega
  · simp only [Function.update_of_ne e] at *; exact h2 t ht
  · subst e; simp only [Function.update_self] at *
    have := h3 hs t (by omega) hn; omega
  · simp only [Function.update_of_ne e] at *; exact h3 hs t ht hn

theorem SegC.good {nb : Prop} {cfg : logic.Config NT NR NP} {want : Nat → Bool}
    {G : KNSt NT NR NP NL NS NE → Prop} {y y' : KNSt NT NR NP NL NS NE} {κ' : Cts}
    (h : SegC nb cfg P want G y κ y' κ') (hg : Good strict P y.x.pend κ) :
    Good strict P y'.x.pend κ' := by
  induction h with
  | refl => exact hg
  | k x x' l owe bud rep κ1 _ hs hdp hlk hj ih =>
    exact ih.rel (fun t => (kstep_made hs t).imp id (Or.imp id (fun h => h.1)))
  | ext y1 y2 κ1 _ hs _ ih =>
    cases hs <;> exact ih

/-- **Every entry is paid.** Where the run takes with time each entry the
Release can pay, a pending Release whose demand holds `e ≥ 1`, `m` times
`Kd` and what its deferred entries took, and over which the machine counts
at most `m` entries, has none taken without time: the run's count is the
machine's, and the `e` is left with what the entries not used hold. -/
theorem Good.paid (h : Good strict P f κ) (hs : strict) {t e m : Nat} (ht : 0 < f t)
    (he : 1 ≤ e) (hd : e + m * P.Kd + κ.dfr t ≤ κ.dem t) (hm : κ.own t + κ.oth t ≤ m) :
    κ.un t = 0 ∧ κ.run t = κ.own t + κ.oth t ∧ e + (m - κ.run t) * P.Kd ≤ f t := by
  obtain ⟨h1, h2, h3⟩ := h
  have e1 := h1 t
  have e2 := h2 t ht
  have key : ∀ j, m = κ.run t + j → m * P.Kd = κ.run t * P.Kd + j * P.Kd := by
    intro j hj; rw [hj]; ring
  by_cases hu : κ.un t = 0
  · refine ⟨hu, by omega, ?_⟩
    have := key (m - κ.run t) (by omega)
    omega
  · exfalso
    have e3 := h3 hs t ht (by omega)
    have hk := key (m - κ.run t - 1 + 1) (by omega)
    rw [Nat.succ_mul] at hk
    omega

/-- **The next entry can be paid**: while fewer than `m` have been taken
with time, the Release holds more than one `Kd`, the one premise of the
timed step `wcoreP` that is of the accounts. -/
theorem Good.next (h : Good strict P f κ) {t e m : Nat} (ht : 0 < f t)
    (he : 1 ≤ e) (hd : e + m * P.Kd + κ.dfr t ≤ κ.dem t) (hm : κ.run t < m) : P.Kd < f t := by
  have e2 := h.2.1 t ht
  have hk : m * P.Kd = κ.run t * P.Kd + P.Kd + (m - κ.run t - 1) * P.Kd := by
    obtain ⟨j, hj⟩ : ∃ j, m = κ.run t + 1 + j := ⟨m - κ.run t - 1, by omega⟩
    have : m - κ.run t - 1 = j := by omega
    rw [this, hj]; ring
  omega

end good

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-! ## The joint run with the counts -/

/-- What a counted run keeps to. `strict`: an entry over a pending Release
is taken without time only with no Kernel section in progress and where the
Release cannot pay. `full` (2026-12-17), for the entries with no Release
pending that return with their vector pending: one is taken without time
only with no section in progress and where neither of the dropped Release's
allowances pays it; one over no owed unwind takes the Budget event's
allowance where that pays; and a Job dispatched with its own vector pending
again sets a dispatch aside (`ExtStep.sav`) while no entry has been counted
for its Release. `nobev`: no Budget event ahead of an owed dispatch, as the
last step of every entry ensures (`Sched/BudgetHold.lean`). `taken`: the
controller clears a dispatch vector's pending bit when it takes the vector
(the architecture's exception entry; hardware, not derived here). -/
structure Rule where
  strict : Prop
  full : Prop
  nobev : Prop
  taken : Prop

/-- No condition. -/
def Rule.any : Rule := ⟨False, False, False, False⟩

/-- The Task `t` in progress with its vector owed sets one dispatch aside
(`ExtStep.sav`). -/
def savSt (P : Params) (t : Nat) (y : KNSt NT NR NP NL NS NE) : KNSt NT NR NP NL NS NE :=
  ⟨{ y.x with run := Function.update y.x.run t (y.x.run t - P.Kd) }, none, y.owe, y.bud,
    Function.update y.rep t true⟩

/-- The run's state after a stub's core dispatched its Task (`JR.wcoreD`):
`sec` where its own vector is pending, `sv` where a dispatch is set aside. -/
def postD (P : Params) (y1 : KNSt NT NR NP NL NS NE) (t : U8) (c : Nat)
    (k1 : logic.kernel.Kernel NT NR NP NL NS NE) (sec : Bool) : KNSt NT NR NP NL NS NE :=
  if sec then
    ⟨{ dispSt P y1.x t c k1 with
        re := Function.update (dispSt P y1.x t c k1).re t.val
          ((dispSt P y1.x t c k1).re t.val - P.Kd) }, none,
      Function.update y1.owe t.val true, y1.bud, y1.rep⟩
  else ⟨dispSt P y1.x t c k1, none, y1.owe, y1.bud, y1.rep⟩

/-- **The joint run with the counts**: `JR` (`Sched/NvicStaleRun.lean`),
constructor for constructor and premise for premise, with the counts beside
it. Each stub core's step counts its entry once on the machine, by the
record it was called with, and once in the run, by the transition taken
there. `ρ`: what it keeps to (`Rule`). -/
inductive JRC (ρ : Rule) (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (vector group : Nat → Nat) (P : Params) (q0 : Nat)
    (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → KNSt NT NR NP NL NS NE → Cts → Prop
  | first (a : arch.cm4.plan.ArchState) (ha : ∀ v, ¬ Dfd a v) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ1, none, a⟩ (KNSt.boot σ1.b.kernel) Cts.zero
  /-- Thread mode executes: no pending enabled exception outranks it. -/
  | thr (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector σ.hw) (GThr σ.b.kernel.sched y.owe) y κ0 y' κ1)
      (hk : y'.x.k = σ.b.kernel) (haa : a' = a) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a'⟩ y' κ1
  /-- The peripherals change the hardware. -/
  | env (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE)
      (κ0 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (he : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (haa : a' = a) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, none, a'⟩ y κ0
  | svc (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (state st' : arch.cm4.plan.ArchState) (frame frame' : Array U32 8#usize) (number : U8)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.svc_core ki ai ti σ.b σ.hw tables state frame number
        = ok ((r, safe), b', hw', st', frame'))
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GThr σ.b.kernel.sched y.owe) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ1
  | fault (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (kind : U8) (ink : Bool)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.fault_core ki ai ti σ.b σ.hw tables state kind ink
        = ok ((r, safe), b', hw', st'))
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ1
  | epi (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (n : U32)
      (plan : U32 × U32 × U32 × U32) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.epilogue_core ki ai ti σ.b σ.hw tables state n
        = ok ((plan, safe), b', hw', st'))
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ1
  | obs (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b')
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector σ.hw) (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) (haa : a' = a) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, none, a'⟩ y' κ1
  /-- An interrupt entry of no dispatch vector, taken from Thread mode. -/
  | irq (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hnd : ¬ DV ti tables n)
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (state st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables state ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hsa : state = a) (hsa' : a' = st')
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ1
  /-- The controller takes the dispatch vector of Task `t` from Thread
  mode; the Kernel section in progress ends first. -/
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y κ0) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (m : U16) (t : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hcl : ρ.taken → (pv hw1).pend n = false)
      (haa : a' = a)
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantP pv vector σ.hw) (fun _ => False) y κ0 y1 κ1)
      (hk : y1.x.k = σ.b.kernel) (hks : y1.x.ks = 0) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a'⟩
        ⟨y1.x, some t.val, y1.owe, y1.bud, y1.rep⟩ κ1
  /-- An interrupt entry taken from Handler mode while a stub waits. -/
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantW pv vector hw' st' n) (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩ y' κ1
  /-- A dispatch vector taken from Handler mode while a stub waits, and
  deferred, with its time (`KXStep.defer`): the vector was enabled when
  taken (`hen`), its group priority is more urgent than the waiting
  stub's, which is active (`htk`: the controller's rule for a nested
  exception, HW-05), and its Task has a Release pending, whose execution
  allowance pays the section. -/
  | wdefer (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hen : (pv σ.hw).en (vecOf ipsr).val = true)
      (m : U16) (t u : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hbu : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch u))
      (htk : Nv.nvicTakes (group (vecOf ipsr).val) (group n))
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantW pv vector hw' st' n) (GHeld σ1.b.cfg) y κ0 y1 κ1)
      (hk : y1.x.k = b'.kernel) (hks : y1.x.ks = 0)
      (c : Nat) (hc : c ≤ P.Kd) (hrel : rel y1.x.k.sched u.val = 1)
      (hpd : c < y1.x.pend u.val) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩
        ⟨{ y1.x with
            pend := Function.update y1.x.pend u.val (y1.x.pend u.val - c),
            ks := c, kp := NT.val + q0 }, y1.late, y1.owe, y1.bud, y1.rep⟩ (κ1.defer u.val c)
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b')
      (hseg : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (GHeld σ1.b.cfg) y κ0 y' κ1)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, some n, a⟩ y' κ1
  | wenv (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE) (κ0 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a⟩ y κ0
  /-- The stub's core dispatches its Task. `sec`: its own vector is
  pending when the core returns (pended again inside the window); the
  vector is owed from here on, on the Job's account. -/
  | wcoreD (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (pc : U32) (c : Nat) (k1 : logic.kernel.Kernel NT NR NP NL NS NE) (hc : c ≤ P.Kd)
      (hel : Elig σ1.b.cfg y1.x.k.sched t.val)
      (hdk : logic.kernel.Kernel.dispatch y1.x.k σ1.b.cfg t pc = ok k1)
      (sec : Bool) (hsec : (pv hw').pend n = sec)
      (sv : Bool) (hsv : sv = true → sec = true ∧ P.Kd < y1.x.pend t.val)
      (hfd : ρ.full → sec = true → (κ1.lost t.val a).all t.val = 0 → sv = true)
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        (if sv then savSt P t.val (postD P y1 t c k1 sec) else postD P y1 t c k1 sec)
        (κ1.lost t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2
  /-- The stub's core dispatches nothing, its Task has no Release
  pending, and its vector is not pending when it returns: the stale
  entry, with its time. -/
  | wcoreS (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = false)
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, Function.update y1.owe t.val false,
          Function.update y1.bud t.val false, Function.update y1.rep t.val false⟩ (κ1.after t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2
  /-- The stub's core dispatches nothing and returns with its own vector
  pending again, or with its Task's Release still pending: no time. -/
  | wcoreR (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (hr : rel y1.x.k.sched t.val = 1 ∨ (pv hw').pend n = true)
      (hst : ρ.strict → rel y1.x.k.sched t.val = 1 → y1.x.ks = 0 ∧ ¬ P.Kd < y1.x.pend t.val)
      (hfr : ρ.full → rel y1.x.k.sched t.val ≠ 1 → y1.x.ks = 0 ∧
        ¬ (y1.bud t.val = true ∧ P.Kd ≤ P.Kt) ∧ ¬ (y1.rep t.val = true ∧ P.Kd ≤ P.EP t.val))
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨y1.x, none, y1.owe, y1.bud, y1.rep⟩ (if rel y1.x.k.sched t.val = 1 then κ1.free t.val a
          else κ1.skip t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2

  /-- The stub's core dispatches nothing while its Task's Release is still
  pending (it pends its own vector again over an owed unwind), with its
  time: a section of at most `Kd` on the Task's account, paid from the
  pending Release's execution allowance (`KNStep.rdrop`). -/
  | wcoreP (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val = 1) (hpd : P.Kd < y1.x.pend t.val)
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with
            pend := Function.update y1.x.pend t.val (y1.x.pend t.val - P.Kd),
            ks := c, kp := t.val }, none, y1.owe, y1.bud, y1.rep⟩ (κ1.charge t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2

  /-- The core of a stub taken for an owed vector returns with the vector
  pending again, with its time (`KNStep.rept`): the dropped Release's
  allowance for one Budget event is unused and `Kd ≤ Kt`. -/
  | wcoreQ (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hbd : y1.bud t.val = true) (hkt : P.Kd ≤ P.Kt)
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe,
          Function.update y1.bud t.val false, y1.rep⟩ (κ1.after t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2
  /-- The core of a stub taken for an owed vector returns with the vector
  pending again, with its time, paid from the dropped Release's third
  allowance (`KNStep.rept2`, since 2026-12-12): that allowance is unused and
  the Task's Endpoint allowance holds a dispatch. -/
  | wcoreQ2 (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (κ0 κ1 κ2 : Cts)
      (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ0) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ0 y1 κ1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hrp : y1.rep t.val = true) (hep : P.Kd ≤ P.EP t.val)
      (hfq : ρ.full → owes a = 0 → ¬ (y1.bud t.val = true ∧ P.Kd ≤ P.Kt))
      (hpost : SegC ρ.nobev σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe, y1.bud,
          Function.update y1.rep t.val false⟩ (κ1.after t.val a) y' κ2)
      (hk : y'.x.k = b'.kernel) :
      JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ y' κ2

/-! ## The counted run is the joint run -/

/-- The state with a dispatch set aside is one transition after the state
without (`ExtStep.sav`). -/
theorem postD_sav {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
    {G : KNSt NT NR NP NL NS NE → Prop} {y1 : KNSt NT NR NP NL NS NE} {t : U8} {pc : U32}
    {c : Nat} {k1 : logic.kernel.Kernel NT NR NP NL NS NE} {sec sv : Bool}
    (hel : Elig cfg y1.x.k.sched t.val)
    (hdk : logic.kernel.Kernel.dispatch y1.x.k cfg t pc = ok k1)
    (hsv : sv = true → sec = true ∧ P.Kd < y1.x.pend t.val) :
    Seg cfg P want G (postD P y1 t c k1 sec)
      (if sv then savSt P t.val (postD P y1 t c k1 sec) else postD P y1 t c k1 sec) := by
  cases sv with
  | false => exact .refl _
  | true =>
    obtain ⟨h1, h2⟩ := hsv rfl
    subst h1
    obtain ⟨_, _, _, hj, _⟩ := start_views (dispatch_eff hdk)
    refine .ext _ _ _ (.refl _) (.sav _ _ _ _ t.val hel.1 (Function.update_self ..) ?_ ?_)
    · show job k1.sched t.val = 1
      rw [hj t.val]; simp
    · show P.Kd < Function.update y1.x.run t.val (y1.x.pend t.val) t.val
      rw [Function.update_self]; exact h2

/-- Forgetting the counts gives the joint run. -/
theorem JRC.jr {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    JR ki ai ti tables hv pv vector group P q0 σ1 τ y := by
  induction h with
  | first a ha =>
    exact .first a ha
  | thr σ a a' y y' κ0 κ1 h hs hq hseg hk haa ih =>
    exact .thr σ a a' y y' ih hs hq hseg.seg hk haa
  | env σ a a' y κ0 h hs hw1 he hfr haa ih =>
    exact .env σ a a' y ih hs hw1 he hfr haa
  | svc σ a a' y y' κ0 κ1 h hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    exact .svc σ a a' y y' ih hs hq state st' frame frame' number r safe b' hw' he hseg.seg hk hsa hsa'
  | fault σ a a' y y' κ0 κ1 h hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    exact .fault σ a a' y y' ih hs state st' kind ink r safe b' hw' he hseg.seg hk hsa hsa'
  | epi σ a a' y y' κ0 κ1 h hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    exact .epi σ a a' y y' ih hs state st' n plan safe b' hw' he hseg.seg hk hsa hsa'
  | obs σ a a' y y' κ0 κ1 h hs b' he hseg hk haa ih =>
    exact .obs σ a a' y y' ih hs b' he hseg.seg hk haa
  | irq σ a a' y y' κ0 κ1 h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg hk ih =>
    exact .irq σ a a' y y' ih hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg.seg hk
  | wtake σ a a' y y1 κ0 κ1 h hs n hn0 hsel m t hmn hbnd hw1 ht hfr hcl haa hseg hk hks ih =>
    exact .wtake σ a a' y y1 ih hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg.seg hk hks
  | wnest σ n a y y' κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg hk ih =>
    exact .wnest σ n a y y' ih hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg.seg hk
  | wdefer σ n a y y1 κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    exact .wdefer σ n a y y1 ih hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk hseg.seg hk hks c hc hrel hpd
  | wobs σ n a y y' κ0 κ1 h hs b' he hseg hk ih =>
    exact .wobs σ n a y y' ih hs b' he hseg.seg hk
  | wenv σ n a y κ0 h hs hw1 hev hfr hne ih =>
    exact .wenv σ n a y ih hs hw1 hev hfr hne
  | wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt pc c k1 hc hel hdk sec hsec sv hsv hfd hpost hk ih =>
    exact .wcoreD σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg hks t hbt pc c k1 hc hel hdk sec hsec
      ((postD_sav hel hdk hsv).trans hpost.seg) hk
  | wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hpost hk ih =>
    exact .wcoreS σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg hks t hbt c hc hr hp hpost.seg hk
  | wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest t hbt hr hst hfr hpost hk ih =>
    exact .wcoreR σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg t hbt hr hpost.seg hk
  | wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hpd hpost hk ih =>
    exact .wcoreP σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg hks t hbt c hc hr hpd hpost.seg hk
  | wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hbd hkt hpost hk ih =>
    exact .wcoreQ σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg hks t hbt c hc hr hp hbd hkt hpost.seg hk
  | wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hrp hep hfq hpost hk ih =>
    exact .wcoreQ2 σ n a a' y y1 y' ih hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest.seg hks t hbt c hc hr hp hrp hep hpost.seg hk

/-- **Every joint run is counted**, with no condition on the entries taken
without time. -/
theorem JR.counted {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE}
    (h : JR ki ai ti tables hv pv vector group P q0 σ1 τ y) :
    ∃ κ, JRC Rule.any ki ai ti tables hv pv vector group P q0 σ1 τ y κ := by
  induction h with
  | first a ha => exact ⟨_, .first a ha⟩
  | thr σ a a' y y' h hs hq hseg hk haa ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .thr σ a a' y y' κ0 κ1 h0 hs hq g1 hk haa⟩
  | env σ a a' y h hs hw1 he hfr haa ih =>
    obtain ⟨κ0, h0⟩ := ih
    exact ⟨_, .env σ a a' y κ0 h0 hs hw1 he hfr haa⟩
  | svc σ a a' y y' h hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .svc σ a a' y y' κ0 κ1 h0 hs hq state st' frame frame' number r safe b' hw' he g1 hk hsa hsa'⟩
  | fault σ a a' y y' h hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .fault σ a a' y y' κ0 κ1 h0 hs state st' kind ink r safe b' hw' he g1 hk hsa hsa'⟩
  | epi σ a a' y y' h hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .epi σ a a' y y' κ0 κ1 h0 hs state st' n plan safe b' hw' he g1 hk hsa hsa'⟩
  | obs σ a a' y y' h hs b' he hseg hk haa ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .obs σ a a' y y' κ0 κ1 h0 hs b' he g1 hk haa⟩
  | irq σ a a' y y' h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .irq σ a a' y y' κ0 κ1 h0 hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' g1 hk⟩
  | wtake σ a a' y y1 h hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .wtake σ a a' y y1 κ0 κ1 h0 hs n hn0 hsel m t hmn hbnd hw1 ht hfr (fun f => f.elim) haa g1 hk hks⟩
  | wnest σ n a y y' h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .wnest σ n a y y' κ0 κ1 h0 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne g1 hk⟩
  | wdefer σ n a y y1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .wdefer σ n a y y1 κ0 κ1 h0 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk g1 hk hks c hc hrel hpd⟩
  | wobs σ n a y y' h hs b' he hseg hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hseg.counted κ0
    exact ⟨_, .wobs σ n a y y' κ0 κ1 h0 hs b' he g1 hk⟩
  | wenv σ n a y h hs hw1 hev hfr hne ih =>
    obtain ⟨κ0, h0⟩ := ih
    exact ⟨_, .wenv σ n a y κ0 h0 hs hw1 hev hfr hne⟩
  | wcoreD σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt pc c k1 hc hel hdk sec hsec hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted _
    exact ⟨_, .wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt pc c k1 hc hel hdk sec hsec false (by simp) (fun f => f.elim) g2 hk⟩
  | wcoreS σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted _
    exact ⟨_, .wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt c hc hr hp g2 hk⟩
  | wcoreR σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest t hbt hr hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted (if rel y1.x.k.sched t.val = 1 then κ1.free t.val a
      else κ1.skip t.val a)
    exact ⟨_, .wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 t hbt hr (fun f => f.elim) (fun f => f.elim) g2 hk⟩
  | wcoreP σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hpd hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted _
    exact ⟨_, .wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt c hc hr hpd g2 hk⟩
  | wcoreQ σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hbd hkt hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted _
    exact ⟨_, .wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt c hc hr hp hbd hkt g2 hk⟩
  | wcoreQ2 σ n a a' y y1 y' h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hrp hep hpost hk ih =>
    obtain ⟨κ0, h0⟩ := ih
    obtain ⟨κ1, g1⟩ := hrest.counted κ0
    obtain ⟨κ2, g2⟩ := hpost.counted _
    exact ⟨_, .wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h0 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe g1 hks t hbt c hc hr hp hrp hep (fun f => f.elim) g2 hk⟩

/-- **The two counts of a joint run agree** (`Good`). -/
theorem jrc_good {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    Good ρ.strict P y.x.pend κ := by
  induction h with
  | first a ha => exact good_zero _ _
  | thr σ a a' y y' κ0 κ1 h hs hq hseg hk haa ih =>
    exact hseg.good ih
  | env σ a a' y κ0 h hs hw1 he hfr haa ih =>
    exact ih
  | svc σ a a' y y' κ0 κ1 h hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    exact hseg.good ih
  | fault σ a a' y y' κ0 κ1 h hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    exact hseg.good ih
  | epi σ a a' y y' κ0 κ1 h hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    exact hseg.good ih
  | obs σ a a' y y' κ0 κ1 h hs b' he hseg hk haa ih =>
    exact hseg.good ih
  | irq σ a a' y y' κ0 κ1 h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg hk ih =>
    exact hseg.good ih
  | wtake σ a a' y y1 κ0 κ1 h hs n hn0 hsel m t hmn hbnd hw1 ht hfr hcl haa hseg hk hks ih =>
    exact hseg.good ih
  | wnest σ n a y y' κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg hk ih =>
    exact hseg.good ih
  | wdefer σ n a y y1 κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    exact (hseg.good ih).defer hpd
  | wobs σ n a y y' κ0 κ1 h hs b' he hseg hk ih =>
    exact hseg.good ih
  | wenv σ n a y κ0 h hs hw1 hev hfr hne ih =>
    exact ih
  | wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt pc c k1 hc hel hdk sec hsec sv hsv hfd hpost hk ih =>
    refine hpost.good ?_
    have := (hrest.good ih).lost t.val a
    cases sv <;> cases sec <;> exact this
  | wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hpost hk ih =>
    exact hpost.good (hrest.good ih)
  | wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest t hbt hr hst hfr hpost hk ih =>
    refine hpost.good ?_
    split
    · rename_i e
      exact (hrest.good ih).free t.val a (fun s => by have := (hst s e).2; omega)
    · exact hrest.good ih
  | wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hpd hpost hk ih =>
    exact hpost.good ((hrest.good ih).charge t.val a hpd)
  | wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hbd hkt hpost hk ih =>
    exact hpost.good (hrest.good ih)
  | wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hrp hep hfq hpost hk ih =>
    exact hpost.good (hrest.good ih)

/-! ## The machine's count and the responses -/

/-- **The entries counted for a Release are entries over an owed unwind of
the execution**: the counted joint run beside the machine's counted
execution (`OExec`, `Sched/OwedRun.lean`), step by step, with `own t`
and `aft t` together at most the entries over an owed unwind so far. -/
theorem jrc_oexec_all {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    ∃ (a0 : arch.cm4.plan.ArchState) (r o d : Nat), (∀ v, ¬ Dfd a0 v) ∧
      OExec ki ai ti tables hv pv group ⟨σ1, none, a0⟩ τ r o d ∧ ∀ t, κ.own t + κ.aft t ≤ o := by
  have fr : ∀ {s s' : arch.cm4.plan.ArchState}, Frame s' s → owes s' ≤ owes s :=
    fun h => Nat.le_of_eq (owes_eq h.2.2)
  have nn : ∀ {s s' : arch.cm4.plan.ArchState},
      (s.pending_unwind = 0#u32 → s'.pending_unwind = 0#u32) → owes s' ≤ owes s := by
    intro s s' h
    by_cases e : s.pending_unwind = 0#u32
    · rw [owes_zero (h e)]; exact Nat.zero_le _
    · have := owes_le s'
      unfold owes at this ⊢
      rw [ite_eq_right e]; exact this
  induction h with
  | first a ha => exact ⟨a, 0, 0, 0, ha, .first, fun _ => Nat.le_refl _⟩
  | thr σ a a' y y' κ0 κ1 h hs hq hseg hk haa ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    exact ⟨a0, _, _, _, ha, hx, fun v => Nat.le_trans (hseg.cnt_le v) (hm v)⟩
  | env σ a a' y κ0 h hs hw1 he hfr haa ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.env σ hw1 hs he)) (fun _ => Nat.le_refl _), fun v => ?_⟩
    exact Nat.le_trans (hm v) (Nat.le_add_right _ _)
  | svc σ a a' y y' κ0 κ1 h hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa
    subst hsa'
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.svc σ hs hq _ _ _ _ _ _ _ _ _ he)) (fun _ => fr (svc_core_frame he)), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | fault σ a a' y y' κ0 κ1 h hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa
    subst hsa'
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.fault σ hs _ _ _ _ _ _ _ _ he)) (fun _ => fr (fault_core_frame he)), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | epi σ a a' y y' κ0 κ1 h hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa
    subst hsa'
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.epi σ hs _ _ _ _ _ _ _ he)) (fun _ => nn (fun e => epilogue_core_none e he)), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | obs σ a a' y y' κ0 κ1 h hs b' he hseg hk haa ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.obs σ hs b' he)) (fun _ => Nat.le_refl _), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | irq σ a a' y y' κ0 κ1 h hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he hpt hsa hsa' hseg hk ih =>
    subst hsa
    subst hsa'
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.irq σ hs n hn0 hsel hw1 ht _ _ _ _ _ _ _ _ _ _ hip her he)) (fun _ => nn (fun e => irq_thread_none her e he)), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | wtake σ a a' y y1 κ0 κ1 h hs n hn0 hsel m t hmn hbnd hw1 ht hfr hcl haa hseg hk hks ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wtake σ _ _ hs n hn0 hsel ⟨m, t, hmn, hbnd⟩ hw1 ht) (fun _ => Nat.le_refl _), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | wnest σ n a y y' κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hseg hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wnest σ n a hs hw1 _ _ _ _ _ _ _ _ _ ht hm0 her he) (fun e => by cases e), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | wdefer σ n a y y1 κ0 κ1 h hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wnest σ n a hs hw1 _ _ _ _ _ _ _ _ _ ht hm0 her he) (fun e => by cases e), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | wobs σ n a y y' κ0 κ1 h hs b' he hseg hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wobs σ n a hs b' he) (fun e => by cases e), fun v => ?_⟩
    exact Nat.le_trans (Nat.le_trans (hseg.cnt_le v) (hm v)) (Nat.le_add_right _ _)
  | wenv σ n a y κ0 h hs hw1 hev hfr hne ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wenv σ n a hs hw1 hev) (fun e => by cases e), fun v => ?_⟩
    exact Nat.le_trans (hm v) (Nat.le_add_right _ _)
  | wcoreD σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt pc c k1 hc hel hdk sec hsec sv hsv hfd hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := hpost.cnt_le v
    have e3 : (κ1.lost t.val a).own v + (κ1.lost t.val a).aft v ≤ κ1.own v + κ1.aft v + owes a :=
      κ1.entry_le t.val a v
    omega
  | wcoreS σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := Nat.le_trans (hpost.cnt_le v) (κ1.after_le t.val a v)
    omega
  | wcoreR σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest t hbt hr hst hfr hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := hpost.cnt_le v
    have e4 : κ2.own v + κ2.aft v ≤ κ1.own v + κ1.aft v + owes a := by
      split at e2
      · exact Nat.le_trans e2 (κ1.entry_le t.val a v)
      · exact Nat.le_trans e2 (κ1.after_le t.val a v)
    omega
  | wcoreP σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hpd hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := hpost.cnt_le v
    have e3 := Nat.le_trans e2 (κ1.entry_le t.val a v)
    omega
  | wcoreQ σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hbd hkt hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := Nat.le_trans (hpost.cnt_le v) (κ1.after_le t.val a v)
    omega
  | wcoreQ2 σ n a a' y y1 y' κ0 κ1 κ2 h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe hrest hks t hbt c hc hr hp hrp hep hfq hpost hk ih =>
    obtain ⟨a0, r, o, d, ha, hx, hm⟩ := ih
    refine ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e), fun v => ?_⟩
    rw [owedAt_core (by simp) rfl]
    show κ2.own v + κ2.aft v ≤ o + owes a
    have e0 := hm v
    have e1 := hrest.cnt_le v
    have e2 := Nat.le_trans (hpost.cnt_le v) (κ1.after_le t.val a v)
    omega

/-- `jrc_oexec_all` for the entries over a pending Release alone. -/
theorem jrc_oexec {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    ∃ (a0 : arch.cm4.plan.ArchState) (r o d : Nat), (∀ v, ¬ Dfd a0 v) ∧
      OExec ki ai ti tables hv pv group ⟨σ1, none, a0⟩ τ r o d ∧ ∀ t, κ.own t ≤ o := by
  obtain ⟨a0, r, o, d, h1, h2, h3⟩ := jrc_oexec_all h
  exact ⟨a0, r, o, d, h1, h2, fun t => Nat.le_trans (Nat.le_add_right _ _) (h3 t)⟩

/-! ## What the joint run says of the two counts -/

section joined
variable {ρ : Rule} {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
  {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}

/-- **The two counts agree at every step.** For every Task, the entries of
its stub that dispatched nothing over its last Release, counted on the
machine, are those counted in the run. -/
theorem counts_agree (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) (t : Nat) :
    κ.run t + κ.un t = κ.own t + κ.oth t := (jrc_good h).1 t

/-- **Each entry counted has its response**: from a first state with
nothing owed, the entries over an owed unwind counted for a Task's Release
are at most the entries inside a window whose response ended a Job. -/
theorem counts_le_responses (hb : IsBoundT ki) (hok : okB σ1.b)
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ) :
    ∃ (a0 : arch.cm4.plan.ArchState) (r o d : Nat),
      OExec ki ai ti tables hv pv group ⟨σ1, none, a0⟩ τ r o d ∧
      (a0.pending_unwind = 0#u32 → ∀ t, κ.own t ≤ r) := by
  obtain ⟨a0, r, o, d, _, hx, hm⟩ := jrc_oexec h
  exact ⟨a0, r, o, d, hx, fun h0 t =>
    Nat.le_trans (hm t) (owed_le_responses hb hok rfl h0 hx)⟩

/-- **What the machine counts, the run pays.** A pending Release whose
demand holds its Job's `e`, one `Kd` for each of `m` entries and what its
deferred entries took, and over which the machine has had at most `m`
entries that dispatched nothing: the run took every one of them with time
(`un t = 0`, `run t` is the machine's count) and the Job's `e` is left. -/
theorem counts_paid (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 τ y κ)
    (hs : ρ.strict) {t e m : Nat} (ht : 0 < y.x.pend t) (he : 1 ≤ e)
    (hd : e + m * P.Kd + κ.dfr t ≤ κ.dem t) (hm : κ.own t + κ.oth t ≤ m) :
    κ.un t = 0 ∧ κ.run t = κ.own t + κ.oth t ∧ e + (m - κ.run t) * P.Kd ≤ y.x.pend t :=
  (jrc_good h).paid hs ht he hd hm

/-- **The charged step is there when the Release can pay**: at a stub's
core that dispatches nothing over its Task's pending Release, with no
Kernel section in progress and the Kernel state the core left, while fewer
than `m` entries have been charged, the run has the step that takes this
one with any time up to `Kd`, and counts it. So `strict` asks of a run only
a step it has. -/
theorem counts_pay_step
    {σ : MS NT NR NP NL NS NE A} {n : Nat} {a a' : arch.cm4.plan.ArchState}
    {y1 : KNSt NT NR NP NL NS NE} {κ1 : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨σ, some n, a⟩ y κ)
    (hs : σ.safe = false) {hw1 : A} {ipsr psp control er : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
    (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
    (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
      = ok ((plan, safe), b', hw', a'))
    (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
      (pv σ.hw).pend (vector u) = true)
    (hrest : SegC ρ.nobev σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y κ y1 κ1)
    (hks : y1.x.ks = 0) {t : U8}
    (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
    (hr : rel y1.x.k.sched t.val = 1) (hk : y1.x.k = b'.kernel)
    {e m : Nat} (ht : 0 < y1.x.pend t.val) (h1 : 1 ≤ e)
    (hd : e + m * P.Kd + κ1.dfr t.val ≤ κ1.dem t.val) (hm : κ1.run t.val < m)
    {c : Nat} (hc : c ≤ P.Kd) :
    JRC ρ ki ai ti tables hv pv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩
      ⟨{ y1.x with
          pend := Function.update y1.x.pend t.val (y1.x.pend t.val - P.Kd),
          ks := c, kp := t.val }, none, y1.owe, y1.bud, y1.rep⟩ (κ1.charge t.val a) :=
  .wcoreP σ n a a' y y1 _ κ κ1 _ h hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
    hrest hks t hbt c hc hr ((hrest.good (jrc_good h)).next ht h1 hd hm) .refl hk

end joined

/-- **R29.3's Δ_dispatch pays the machine's owed entry.** Under the
parameters the Analyzer's output is linked to (`runParams3`), the demand of
the Job's own `e`, at most its Budget, with one Δ_dispatch and the Task's
deferral term is one a Release may have. If the machine has had at most one
entry over the Release (accepted as an assumption by the user,
2026-12-15) and its deferred entries took no more than that term, the run
charged that entry in full, none was taken without time, and the Job's `e`
is left. -/
theorem owed_one_paid_machine {ρ : Rule} (tasks : List rsk_analyzer.terms.TaskIn)
    (sites : List rsk_analyzer.terms.Site) (p : rsk_analyzer.terms.Params)
    (windows : List rsk_analyzer.terms.Window) (L : Nat → Nat → Nat)
    {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE} {κ : Cts}
    (h : JRC ρ ki ai ti tables hv pv vector group (runParams3 NT.val tasks sites p windows L)
      q0 σ1 τ y κ) (hs : ρ.strict)
    {ta : rsk_analyzer.terms.TaskIn} {t : Nat} (hta : tasks[t]? = some ta)
    {e : Nat} (he : 1 ≤ e) (heb : e ≤ ta.budget.val)
    (hd : κ.dem t = e + p.dispatch.val + gOf tasks p t)
    (hg : κ.dfr t ≤ gOf tasks p t) (hone : κ.own t + κ.oth t ≤ 1) (ht : 0 < y.x.pend t) :
    κ.dem t ≤ (runParams3 NT.val tasks sites p windows L).C t ∧
    κ.un t = 0 ∧ κ.run t = κ.own t + κ.oth t ∧ e ≤ y.x.pend t := by
  have hK : (runParams3 NT.val tasks sites p windows L).Kd = p.dispatch.val := rfl
  obtain ⟨h1, h2, h3⟩ := counts_paid h hs (m := 1) ht he (by rw [hK, hd]; omega) hone
  refine ⟨?_, h1, h2, by omega⟩
  rw [rp3_C _ _ _ _ _ _ hta, hd, gOf_eq hta]
  omega

end P18
