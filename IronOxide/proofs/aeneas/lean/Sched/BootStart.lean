import Sched.LateStart
import Sched.Boot
open Aeneas Aeneas.Std Result

/-! # Property 18 from the boot (2026-12-02)

`property18_from_start` and `property18_window_from_start` ask of the
state the start entry finds that its scheduler state is the one
`Sched::new` returns. This file proves that of the state `boot_core`
returns when its checks pass, and restates the two theorems from there.

- `init_info_new`: the linked `init` followed by the linked `boot_info`
  leaves the scheduler state `Sched::new` returns for the configuration
  (`new_eff`, `boot_info_sched`; neither changes the configuration).
- `boot_core_sched_new`: **a boot that passes its checks returns a Kernel
  state whose scheduler state is `Sched::new`'s.** The Kernel state it
  returns is the one `boot_info` left.
- `property18_from_boot`, `property18_window_from_boot`: the two theorems
  with that premise discharged.

Still asked of the state the start finds: every dispatch vector enabled
(`hen`; the boot's `boot_vectors` enables them on another reading of the
same bits, `boot_core_vectors`, not joined here), and the tables (`TabOk`,
`hbt`). That the start entry runs on the state the boot returned, with
nothing between, is the reset shell's (`Sched/ResetShell.lean`), stated
here by the hypotheses' shape. No statement of another file is changed.
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The linked `init` and `boot_info` leave the scheduler state
`Sched::new` returns. -/
theorem init_info_new (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {k k1 k2 : arch.bound.Bound NT NR NP NL NS NE} {x y : Bool}
    (h1 : ki.init k = ok k1) (h2 : ki.boot_info k1 x y = ok k2) :
    logic.sched.Sched.new NL k2.cfg = ok k2.kernel.sched := by
  rw [hbb.init] at h1
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.init at h1
  simp only [bind_eq_ok] at h1
  obtain ⟨kk, hkk, a, ha, h1⟩ := h1
  have h1 := ok_inj h1
  subst h1
  rw [hbi.boot_info] at h2
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info at h2
  simp only [bind_eq_ok] at h2
  obtain ⟨kb, hkb, h2⟩ := h2
  have h2 := ok_inj h2
  subst h2
  dsimp only at hkb ⊢
  rw [boot_info_sched hkb]
  exact new_eff hkk

set_option maxHeartbeats 16000000 in
/-- **A boot that passes its checks returns a Kernel state whose scheduler
state is `Sched::new`'s.** -/
theorem boot_core_sched_new (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s')) :
    logic.sched.Sched.new NL k'.cfg = ok k'.kernel.sched := by
  unfold arch.cm4.entry.boot_core at h
  peel h
  all_goals exact init_info_new hbi hbb (by assumption) (by assumption)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks** (the pending-bit
machine, entries from Thread mode): `property18_from_start` with the
state the start entry finds the one `boot_core` returned with `true`. -/
theorem property18_from_boot [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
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
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecP ki ai ti tables hv pv group ⟨b1, hw1, false⟩ σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart hen) F hI h


open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, for the machine with
the window.** `property18_window_from_start` with the state the start
entry finds the one `boot_core` returned with `true`: that its scheduler
state is `Sched::new`'s is proven (`boot_core_sched_new`), not assumed. -/
theorem property18_window_from_boot [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {b0 b1 : arch.bound.Bound NT NR NP NL NS NE} {hw0 hw1 : A}
    {s0 s1 : arch.cm4.plan.ArchState} {τ : MSL NT NR NP NL NS NE A}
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
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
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
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {kr : arch.bound.Bound NT NR NP NL NS NE} {hwr : A} {sr : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti kr hwr tables sr = ok (true, b0, hw0, s0))
    (hstart : arch.cm4.entry.start_core ki ai ti b0 hw0 tables s0 = ok (false, b1, hw1, s1))
    (hen : ∀ n, DV ti tables n → (pv hw0).en n = true)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FL : FollowsLate I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecL ki ai ti tables hv pv group ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart hen) F FL hI h


end P18
