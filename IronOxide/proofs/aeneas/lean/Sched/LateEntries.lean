import Sched.NvicLate
import Sched.Entries
import Sched.LateChecked
open Aeneas Aeneas.Std Result

/-! # The run with a late dispatch, cut into the Kernel's entries (2026-11-30)

`Sched/Entries.lean` cuts the run of `Sched/KRun.lean` into the Kernel's
entries and derives, at every entry boundary, the premise `Quieted` that
the run's four Budget-event transitions ask. This file does the same for
the run with the 5.8a entry window (`KLStep`, `Sched/LateK.lean`).

- `ELStep`: one step of that run cut into entries.
  - `out`: a transition that leaves the Kernel's state, with or without a
    stub waiting.
  - `entry`: a whole entry while no stub waits (as `EStep.entry`).
  - `take`: a dispatch stub is taken (as `KLStep.take`).
  - `nested`: a whole entry while a stub waits: an entry of a Kernel-level
    interrupt nested at the stub's entry instruction. Its transitions are
    those of an entry, each leaving the stack of Jobs and the lock stack
    no deeper (what `KLStep.ev` asks).
  - `core`: the stub's core dispatches its Task (as `KLStep.ldisp`); the
    Kernel state it leaves is what an entry core of the linked Kernel
    returned (`EntryOf`).
  - `stale`: the stub's core dispatches nothing (as `KLStep.drop`).
- `elreach_klreach`: every state that run reaches at an entry boundary is
  a state of the run of `Sched/LateK.lean`, and the Kernel is quieted
  there. A boundary is the state before or after an entry, including the
  states inside a window between two nested entries.
- `property18L_entries`, `property18L_entries_checked`: Property 18 over
  it, with the hypothesis of `property18L`.

What is stated and not derived is what `Sched/Entries.lean` states
(`EntryOf`, `QBound`). Handwritten; no statement of another file is
changed. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The transitions before a nested entry's first, while a stub waits. -/
theorem EPre.klreach_w {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (h : EPre cfg P x y) {t : Nat}
    (hx : KLReach cfg P ⟨x, some t⟩) (hq : Quieted cfg x.k) :
    KLReach cfg P ⟨y, some t⟩ ∧ Quieted cfg y.k := by
  induction h with
  | refl => exact ⟨hx, hq⟩
  | step y z _ hs hsc hsl ih =>
    exact ⟨KLReach.step _ _ ih.1 (KLStep.ev y z t hs (by rw [hsc]) (by rw [hsc])),
      Quieted.frame hsc hsl ih.2⟩

section run
variable {A T : Type _}
  (ki : _root_.rsk_kernel.arch.bound.KernelOps (_root_.rsk_kernel.arch.bound.Bound NT NR NP NL NS NE))
  (ai : _root_.rsk_kernel.arch.cm4.entry.KernelArch A) (ti : _root_.rsk_kernel.arch.cm4.entry.Tables T)

/-- One step of the run with a late dispatch, cut into the Kernel's
entries. -/
inductive ELStep (cfg : logic.Config NT NR NP) (P : Params) :
    KLSt NT NR NP NL NS NE → KLSt NT NR NP NL NS NE → Prop
  | out (x y : KSt NT NR NP NL NS NE) (l : Option Nat) (h : KStep cfg P x y) (hk : y.k = x.k) :
      ELStep cfg P ⟨x, l⟩ ⟨y, l⟩
  | entry (x x1 y z : KSt NT NR NP NL NS NE)
      (hpre : EPre cfg P x x1) (hhead : EHead cfg P x1 y) (htail : KSteps cfg P y z)
      (hcode : EntryOf ki ai ti cfg x.k z.k) : ELStep cfg P ⟨x, none⟩ ⟨z, none⟩
  | take (x : KSt NT NR NP NL NS NE) (t : Nat) (hk : x.ks = 0)
      (htk : Tk cfg (prio cfg t) x.k.sched)
      (hmax : ∀ u, Elig cfg x.k.sched u → prio cfg u ≤ prio cfg t) :
      ELStep cfg P ⟨x, none⟩ ⟨x, some t⟩
  | nested (x x1 y z : KSt NT NR NP NL NS NE) (t : Nat)
      (hpre : EPre cfg P x x1) (hhead : EHead cfg P x1 y)
      (hdp : y.k.sched.depth.val ≤ x1.k.sched.depth.val)
      (hlk : y.k.sched.lock_len.val ≤ x1.k.sched.lock_len.val)
      (htail : KWSteps cfg P y z)
      (hcode : EntryOf ki ai ti cfg x.k z.k) : ELStep cfg P ⟨x, some t⟩ ⟨z, some t⟩
  | core (x : KSt NT NR NP NL NS NE) (t : U8) (pc : U32) (c : Nat)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE)
      (hk : x.ks = 0) (he : Elig cfg x.k.sched t.val) (hc : c ≤ P.Kd)
      (hs : logic.kernel.Kernel.dispatch x.k cfg t pc = ok k')
      (hcode : EntryOf ki ai ti cfg x.k k') :
      ELStep cfg P ⟨x, some t.val⟩ ⟨{ x with
        k := k', run := Function.update x.run t.val (x.pend t.val),
        pend := Function.update x.pend t.val 0,
        ks := c, kp := t.val,
        rl := Function.update x.rl t.val (P.S t.val),
        ru := Function.update x.ru t.val (P.S t.val),
        re := Function.update x.re t.val (P.EP t.val),
        rb := Function.update x.rb t.val 1 }, none⟩
  | stale (x : KSt NT NR NP NL NS NE) (t : Nat) : ELStep cfg P ⟨x, some t⟩ ⟨x, none⟩

/-- The states at the entry boundaries of such a run from the boot. -/
inductive ELReach (cfg : logic.Config NT NR NP) (P : Params) : KLSt NT NR NP NL NS NE → Prop
  | boot (k0 : logic.kernel.Kernel NT NR NP NL NS NE)
      (h : logic.sched.Sched.new NL cfg = ok k0.sched) : ELReach cfg P ⟨KSt.boot k0, none⟩
  | step (y y' : KLSt NT NR NP NL NS NE) (h : ELReach cfg P y)
      (hs : ELStep ki ai ti cfg P y y') : ELReach cfg P y'

/-- **The cut run is a run of `Sched/LateK.lean`, and the Kernel is
quieted at every entry boundary**, inside a window too
(`ereach_kreach` over the run with the window). -/
theorem elreach_klreach (hb : QBound ki) {cfg : logic.Config NT NR NP} {P : Params}
    {y : KLSt NT NR NP NL NS NE} (h : ELReach ki ai ti cfg P y) :
    KLReach cfg P y ∧ Quieted cfg y.x.k := by
  induction h with
  | boot k0 h0 => exact ⟨KLReach.boot k0 h0, new_quieted h0⟩
  | step y y' _ hs ih =>
    cases hs with
    | out x y l h hk =>
      refine ⟨KLReach.step _ _ ih.1 ?_, by dsimp only; rw [hk]; exact ih.2⟩
      cases l with
      | none => exact KLStep.base x y h
      | some t => exact KLStep.ev x y t h (by rw [hk]) (by rw [hk])
    | entry x x1 y z hpre hhead htail hcode =>
      obtain ⟨hr1, hq1⟩ : KLReach cfg P ⟨x1, none⟩ ∧ Quieted cfg x1.k := by
        clear hhead hcode
        induction hpre with
        | refl => exact ih
        | step y1 z1 _ hs hsc hsl ih1 =>
          exact ⟨KLReach.step _ _ ih1.1 (KLStep.base y1 z1 hs), Quieted.frame hsc hsl ih1.2⟩
      exact ⟨htail.klreach (KLReach.step _ _ hr1 (KLStep.base _ _ (hhead.kstep hq1))),
        entryof_quieted ki ai ti hb hcode ih.2⟩
    | take x t hk htk hmax => exact ⟨KLReach.step _ _ ih.1 (KLStep.take x t hk htk hmax), ih.2⟩
    | nested x x1 y z t hpre hhead hdp hlk htail hcode =>
      obtain ⟨hr1, hq1⟩ := hpre.klreach_w ih.1 ih.2
      exact ⟨htail.klreach (KLReach.step _ _ hr1 (KLStep.ev _ _ t (hhead.kstep hq1) hdp hlk)),
        entryof_quieted ki ai ti hb hcode ih.2⟩
    | core x t pc c k' hk he hc hs hcode =>
      exact ⟨KLReach.step _ _ ih.1 (KLStep.ldisp x t pc c k' hk he hc hs),
        entryof_quieted ki ai ti hb hcode ih.2⟩
    | stale x t => exact ⟨KLReach.step _ _ ih.1 (KLStep.drop x t), ih.2⟩

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 over the run with a late dispatch, cut into the Kernel's
entries.** `property18_entries` for the run with the window, with the
hypothesis of `property18L`. No transition of this run asks that the
Kernel state it starts from is quieted. -/
theorem property18L_entries (hb : QBound ki) {cfg : logic.Config NT NR NP}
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
    {y : KLSt NT NR NP NL NS NE}
    (hreach : ELReach ki ai ti cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val :=
  property18L_kernel tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT hsok hwl hprio
    hbud hDT hKd hL i v hv hsched (elreach_klreach ki ai ti hb hreach).1 hpos

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- `property18L_entries` for the inputs the Analyzer's checks accept. -/
theorem property18L_entries_checked (hb : QBound ki) {cfg : logic.Config NT NR NP}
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
    {y : KLSt NT NR NP NL NS NE}
    (hreach : ELReach ki ai ti cfg (runParams NT.val tasks.val sites.val p windows.val L) y)
    (hpos : 0 < y.x.pend i + y.x.run i) :
    ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val := by
  obtain ⟨hsok, hwl, hbud, hDT, hpp⟩ := rsk_analyzer.checked_inputs hcheck
  exact property18L_entries ki ai ti hb tasks sites p any_fpu windows ds vs tss quiet L hall hlen
    hNT hsok hwl (checked_prio hpp hcfg) hbud hDT (rsk_analyzer.checked_params hparams) hL i v hv
    hsched hreach hpos

end run

end P18
