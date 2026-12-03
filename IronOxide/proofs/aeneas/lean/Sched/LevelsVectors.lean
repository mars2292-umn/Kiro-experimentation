import Sched.BootEnabled
import Sched.ArchHwBootRet
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-!
# `LevelsOk` and `VectorsOk` from the boot (2026-12-03)

The Property 18 theorems of the machine take two premises on the
configuration and the interrupt controller: `Nv.LevelsOk` (every Task's
Priority is a level 1 to 7, every Ceiling at most 7) and `Nv.VectorsOk`
(the dispatch vectors ascend in Task order, and each has the group
priority that encodes its Task's Priority). This file derives both for a
boot that passed its checks:

- `levels_of_validate`: `Config::validate` returning `true` gives
  `LevelsOk`.
- `boot_core_levels`: **a boot that passes returns a Kernel state whose
  configuration has `LevelsOk`** (`boot_core` returns `true` only when the
  linked `validate` did; `init` and `boot_info` keep the configuration).
- `groupOf`: the group priority of an exception number as the hardware
  holds it at the boot's return (the reading `HV2` of
  `Sched/ArchHwBoot.lean`).
- `boot_core_group`: **at the boot's return each Task's dispatch vector
  has the group priority that encodes the Task's Priority**
  (`boot_core_vectors`, the tables' `TabOk`, `encode_level`).
- `vectors_ok_of_boot`: `VectorsOk` for `groupOf`, given that the tables'
  dispatch vectors ascend in Task order (`hasc`, a fact of the generated
  tables, proven per configuration: `dispatch_vector_ascending`).

Assumed: the tables' statements (`TabOk`, `hrange`, `hasc`, that
`dispatch_vector` returns for a Task; each proven per configuration, by
name), and the hardware's contract for the priority and enable fields
(`HSpec2`). Not here: that the controller arbitrates by the priorities the
boot wrote for the rest of the execution (the machine's `group` is one
function; no entry core applies `SetPriority`, by reading). Handwritten;
no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

theorem spec_ok_ex' {α : Type} {m : Result α} {p : α → Prop} (h : WP.spec m p) :
    ∃ v, m = ok v ∧ p v := by
  cases m <;> simp_all

/-- **`Config::validate` returning `true` gives `LevelsOk`.** -/
theorem levels_of_validate {cfg : logic.Config NT NR NP}
    (h : logic.Config.validate cfg = ok true) : Nv.LevelsOk cfg := by
  have hw := validate_ok h
  have hr := config_validate_t cfg
  rw [h] at hr
  simp only [WP.spec_ok] at hr
  obtain ⟨hrc, _⟩ := hr trivial
  refine ⟨fun k hk => ?_, fun r => ?_⟩
  · have hlen : cfg.tasks.val.length = NT.val := cfg.tasks.property
    have hg : cfg.tasks.val[k]? = some cfg.tasks.val[k] := List.getElem?_eq_getElem (by omega)
    have := hw.task k _ hg
    unfold prio
    rw [hg]
    exact ⟨this.1, this.2.1⟩
  · unfold ceil
    cases hg : cfg.resources.val[r]? with
    | none => simp
    | some rc =>
      obtain ⟨hlt, e⟩ := List.getElem?_eq_some_iff.mp hg
      have := hrc r hlt (by have := cfg.resources.property; scalar_tac)
      rw [e] at this
      exact this

/-- The linked `validate` returning `true` is `Config::validate`
returning `true` of the configuration. -/
theorem bound_validate_cfg {b : arch.bound.Bound NT NR NP NL NS NE}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.validate b = ok true) :
    logic.Config.validate b.cfg = ok true := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.validate at h
  peel h
  all_goals simp_all

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T}

/-- The linked `init` and `boot_info` keep the configuration. -/
theorem init_info_cfg (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {k k1 k2 : arch.bound.Bound NT NR NP NL NS NE} {x y : Bool}
    (h1 : ki.init k = ok k1) (h2 : ki.boot_info k1 x y = ok k2) : k2.cfg = k.cfg := by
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
  rfl

set_option maxHeartbeats 16000000 in
/-- **A boot that passes its checks returns a configuration with
`LevelsOk`.** -/
theorem boot_core_levels (hbi : IsBound ki) (hbb : IsBoundBoot ki)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s')) :
    Nv.LevelsOk k'.cfg := by
  unfold arch.cm4.entry.boot_core at h
  peel h
  all_goals
    rw [init_info_cfg hbi hbb (by assumption) (by assumption)]
    have hv : ∃ w, ki.validate k = ok w ∧ w = true := ⟨_, by assumption, by assumption⟩
    obtain ⟨w, hv, rfl⟩ := hv
    rw [hbb.validate] at hv
    exact levels_of_validate (bound_validate_cfg hv)

/-! ## The group priorities the boot wrote -/

variable {h2 : A → HV2} {vector : Nat → Nat}

/-- The group priority of exception number `n` as the hardware holds it
(256, below every level, where no priority was written). -/
def groupOf (h2 : A → HV2) (hw : A) (n : Nat) : Nat := ((h2 hw).prio n).getD 256

/-- **At the boot's return each Task's dispatch vector has the group
priority that encodes the Task's Priority.** -/
theorem boot_core_group [HSpec2 ai h2] (hb : IsBoundT ki)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s'))
    (hl : Nv.LevelsOk k'.cfg) (htab : TabOk ti tables vector NT.val)
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (t : U8) (ht : t.val < NT.val) {v : U16} (hdv : ti.dispatch_vector tables t = ok v) :
    groupOf h2 hw' (vector t.val) = Nv.encodeLevel (prio k'.cfg t.val) := by
  have hbv := htab.vec_bind t v ht hdv
  have hvt := htab.bind_vec v t hbv
  obtain ⟨hr1, hr2⟩ := hrange v t hbv
  obtain ⟨i2, hi2, hbvs⟩ := boot_core_vectors (h2 := h2) h rfl
  rw [hirq] at hi2
  have := ok_inj hi2
  subst this
  have hvo := hbvs v hr1 hr2 _ hbv
  obtain ⟨ji, hji, _⟩ := spec_ok_ex' (bjob_info_total (b := k') t)
  have hjp := (bound_job_info hji).1
  have hpe : (kvB k').prio t.val = prio k'.cfg t.val := rfl
  rw [hpe] at hjp
  have hp7 := (hl.1 t.val ht).2
  obtain ⟨i, hi, _⟩ := spec_ok_ex' (encode_level_total ji.priority (by omega))
  have hio := encode_level_ok hi
  have hv' := hvo ji i (by rw [hb.job_info]; exact hji) hi
  unfold groupOf
  rw [hvt, hv'.1]
  show i.val = _
  rw [hio, hjp]
  rfl

/-- **`VectorsOk` for the group priorities at the boot's return**, given
that the tables' dispatch vectors ascend in Task order. -/
theorem vectors_ok_of_boot [HSpec2 ai h2] (hb : IsBoundT ki) (hNT : NT.val ≤ 256)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw', s'))
    (hl : Nv.LevelsOk k'.cfg) (htab : TabOk ti tables vector NT.val)
    {irqs : U16} (hirq : ti.irq_count tables = ok irqs)
    (hrange : ∀ (n : U16) (t : U8),
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) →
        16 ≤ n.val ∧ n.val < 16 + irqs.val)
    (hdvt : ∀ t : U8, t.val < NT.val → ∃ v, ti.dispatch_vector tables t = ok v)
    (hasc : ∀ (t u : U8) (a b : U16), t.val < u.val → u.val < NT.val →
      ti.dispatch_vector tables t = ok a → ti.dispatch_vector tables u = ok b → a.val < b.val) :
    Nv.VectorsOk k'.cfg vector (groupOf h2 hw') := by
  have u8 : ∀ n, n < NT.val → ∃ t : U8, t.val = n := fun n hn =>
    ⟨UScalar.ofNatCore n (by simp [UScalarTy.numBits]; omega), UScalar.ofNatCore_val_eq _⟩
  have vec : ∀ t : U8, t.val < NT.val → ∀ v, ti.dispatch_vector tables t = ok v →
      vector t.val = v.val := fun t ht v hv => htab.bind_vec v t (htab.vec_bind t v ht hv)
  refine ⟨fun t u htu hu => ?_, fun t ht => ?_⟩
  · obtain ⟨t8, rfl⟩ := u8 t (by omega)
    obtain ⟨u8', rfl⟩ := u8 u hu
    obtain ⟨a, ha⟩ := hdvt t8 (by omega)
    obtain ⟨b, hb'⟩ := hdvt u8' hu
    rw [vec t8 (by omega) a ha, vec u8' hu b hb']
    exact hasc t8 u8' a b htu hu ha hb'
  · obtain ⟨t8, rfl⟩ := u8 t ht
    obtain ⟨v, hv⟩ := hdvt t8 ht
    exact boot_core_group hb h hl htab hirq hrange t8 ht hv

end P18
