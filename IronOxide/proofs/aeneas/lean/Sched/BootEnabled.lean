import Sched.BootStart
import Sched.ArchHwBootRet
open Aeneas Aeneas.Std Result

/-! # The dispatch vectors are enabled after the boot (2026-12-03)

`property18_from_boot` and `property18_window_from_boot`
(`Sched/BootStart.lean`) ask that the start entry finds every dispatch
vector enabled (`hen`). `Sched/ArchHwBoot.lean` proves that `boot_vectors`
enables them on another reading of the hardware (`HV2`). This file proves
it on the reading the pending-bit machine uses (`PV`, `PSpec`) and carries
it to `boot_core`'s return:

- `boot_vectors_en`: after `boot_vectors` every exception number from 16
  up to the board's count that the tables bind to a dispatch is enabled.
- `boot_core_en`: **a boot that passes its checks returns with every
  dispatch vector enabled**, given that the tables bind a dispatch only to
  an exception number from 16 up to the board's count (`hrange`). The
  actions `boot_core` applies after `boot_vectors` disable no line.
- `property18_from_reset`, `property18_window_from_reset`: the two
  theorems of `Sched/BootStart.lean` with `hen` discharged.

`hrange` is a statement about the tables. It is proven of the generated
`binding` of each configuration (`Tab/<Configuration>/Proofs.lean`:
`binding_dispatch_range`) and meets this hypothesis by name. Still
assumed: `TabOk`, `hbt` (both proven per configuration, by name), the
classes of the hardware (`HSpec`, `PSpec`), and the machine's steps. No
statement of another file is changed. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

section
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV}

/-- Every exception number from `lo` up to `hi` that the tables bind to a
dispatch is enabled. -/
def BootEn (ti : arch.cm4.entry.Tables T) (tables : T) (p : PV) (lo hi : Nat) : Prop :=
  ∀ n : U16, lo ≤ n.val → n.val < hi →
    ∀ t, ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) → p.en n.val = true

theorem boot_en_step {tables : T} {p p' : PV} {n : U16} {b0 : arch.cm4.entry.Binding}
    (hinv : BootEn ti tables p 16 n.val) (hb0 : ti.binding tables n = ok b0)
    (hfr : ∀ x, x ≠ n.val → p'.en x = p.en x)
    (hn : ∀ t, b0 = arch.cm4.entry.Binding.Dispatch t → p'.en n.val = true) :
    BootEn ti tables p' 16 (n.val + 1) := by
  intro v hlo hhi t hb
  by_cases e : v.val = n.val
  · have ev : v = n := by scalar_tac
    subst ev
    rw [hb0] at hb
    exact hn t (ok_inj hb)
  · rw [hfr _ e]
    exact hinv v hlo (by omega) t hb

theorem boot_vectors_loop_en [PSpec ai pv] {k : K} {hw hw' : A} {tables : T} {e n : U16}
    (h : arch.cm4.entry.boot_vectors_loop ki ai ti k hw tables e n = ok hw')
    (hinv : BootEn ti tables (pv hw) 16 n.val) (hne : n.val ≤ e.val) :
    BootEn ti tables (pv hw') 16 e.val := by
  unfold arch.cm4.entry.boot_vectors_loop at h
  refine loop_inv _ (fun x => BootEn ti tables (pv x.1) 16 x.2.val ∧ x.2.val ≤ e.val)
    (fun r => BootEn ti tables (pv r) 16 e.val) ?_ ?_ _ hw' ⟨hinv, hne⟩ h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ ⟨hi, hle⟩ hb
    dsimp only at hi hle hb ⊢
    unfold arch.cm4.entry.boot_vectors_loop.body at hb
    rcases ite_cases hb with ⟨hlt, hb⟩ | ⟨_, hb⟩
    · have hlt' : c.val < e.val := by scalar_tac
      peel hb
      all_goals
        have hc := u16_add_one ‹c + 1#u16 = ok _›
        rw [hc]
        refine ⟨?_, by omega⟩
        refine boot_en_step hi ‹ti.binding tables c = ok _› ?_ ?_
      all_goals
        repeat rw [PSpec.apply (pv := pv) ‹ai.apply _ (arch.cm4.entry.Action.Enable _) = ok _›]
        repeat rw [PSpec.apply (pv := pv) ‹ai.apply _ (arch.cm4.entry.Action.SetPriority _ _) = ok _›]
        repeat rw [PSpec.apply (pv := pv) ‹ai.apply _ (arch.cm4.entry.Action.Disable _) = ok _›]
      all_goals first
        | (intro x hx; simp [pstep, Function.update, hx]; done)
        | (intro t ht; simp [pstep, Function.update]; done)
        | (intro t ht; cases ht)
    · peel hb
  · rintro ⟨hw1, c⟩ hw2 ⟨hi, hle⟩ hb
    dsimp only at hi hle hb ⊢
    unfold arch.cm4.entry.boot_vectors_loop.body at hb
    rcases ite_cases hb with ⟨hlt, hb⟩ | ⟨hge, hb⟩
    · peel hb
    · have hce : c.val = e.val := by scalar_tac
      peel hb
      all_goals (rw [← hce]; exact hi)

/-- After `boot_vectors` every dispatch line among the board's is enabled. -/
theorem boot_vectors_en [PSpec ai pv] {k : K} {hw hw' : A} {tables : T} {irqs : U16}
    (h : arch.cm4.entry.boot_vectors ki ai ti k hw tables irqs = ok hw') :
    BootEn ti tables (pv hw') 16 (16 + irqs.val) := by
  unfold arch.cm4.entry.boot_vectors at h
  peel h
  have hev := u16_add_ok ‹16#u16 + irqs = ok _›
  have h16 : (16#u16).val = 16 := rfl
  rw [h16] at hev
  rw [← hev]
  refine boot_vectors_loop_en (by assumption) ?_ ?_
  · intro v hlo hhi
    rw [h16] at hhi
    omega
  · rw [hev, h16]
    omega

theorem BootEn.keep {tables : T} {hw hw' : A} {lo hi : Nat}
    (hpk : PK (DV ti tables) pv hw' hw) (hb : BootEn ti tables (pv hw) lo hi) :
    BootEn ti tables (pv hw') lo hi :=
  fun n hlo hhi t hbd => (hpk n.val ⟨n, t, rfl, hbd⟩).2 (hb n hlo hhi t hbd)

syntax "booten_close" : tactic
macro_rules
  | `(tactic| booten_close) => `(tactic| repeat (first
      | exact PK.refl _ _ _
      | refine PK.trans ?_ (PK.apply (by assumption) (by exact True.intro))))

set_option maxHeartbeats 8000000 in
/-- The dispatch lines at `boot_core`'s return. -/
theorem boot_core_booten [PSpec ai pv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {b : Bool}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (b, k', hw', s')) :
    b = true → ∃ irqs, ti.irq_count tables = ok irqs ∧
      BootEn ti tables (pv hw') 16 (16 + irqs.val) := by
  unfold arch.cm4.entry.boot_core at h
  peel h
  all_goals first
    | (intro hb; cases hb; done)
    | (intro _
       refine ⟨_, ‹ti.irq_count tables = ok _›,
         BootEn.keep ?_ (boot_vectors_en (pv := pv) (by assumption))⟩
       booten_close)

/-- **A boot that passes its checks returns with every dispatch vector
enabled**, when the tables bind a dispatch only to an exception number
among the board's lines. -/
theorem boot_core_en [PSpec ai pv] {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s'))
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val) :
    ∀ n, DV ti tables n → (pv hw').en n = true := by
  intro n hn
  obtain ⟨m, t, hm, hb⟩ := hn
  obtain ⟨i2, hi2, hen⟩ := boot_core_booten (pv := pv) h rfl
  rw [hirq] at hi2
  have := ok_inj hi2
  subst this
  have hr := hrange m t hb
  rw [← hm]
  exact hen m hr.1 hr.2 t hb

end

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 from a boot that passed its checks, the enables proven**
(the pending-bit machine, entries from Thread mode): `property18_from_boot`
without its premise that the start entry finds every dispatch vector
enabled. In its place: the tables bind a dispatch only to an exception
number among the board's lines (`hrange`, proven of each generated
configuration: `binding_dispatch_range`). -/
theorem property18_from_reset [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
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
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecP ki ai ti tables hv pv group ⟨b1, hw1, false⟩ σ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_pending (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hL i v hvd hsched hl hvec htab
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F hI h


open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **The same for the machine with the window**:
`property18_window_from_boot` without its premise on the enable bits. -/
theorem property18_window_from_reset [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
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
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (F : FollowsHw I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FL : FollowsLate I (fun _ _ => True) b1.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (hI : I (KSt.boot b1.kernel))
    (h : ExecL ki ai ti tables hv pv group ⟨b1, hw1, false⟩ τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window (σ1 := ⟨b1, hw1, false⟩) hb tasks sites p any_fpu windows ds vs tss quiet L
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt
    (start_first hb (boot_core_sched_new hbi hbb hboot) hstart).2 (start_inv hb hNT htab hstart (boot_core_en hboot hirq hrange)) F FL hI h


end P18
