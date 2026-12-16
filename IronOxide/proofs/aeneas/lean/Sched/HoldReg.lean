import Sched.BudgetHold
import Sched.ApplyPend
import Sched.Witnesses
import Sched.WitnessesLast
import Hw.IsPending
open Aeneas Aeneas.Std Result

/-! # The last step's hardware contracts on the register model (2026-12-16)

`Sched/HoldSpec.lean` states what `hold_core` does over two contracts of
the hardware beside `HSpec` and `PSpec`: `CSpec`, the instant the compare is
armed for, and `PRead`, that the Kernel's reading of a line's pending bit is
the line's bit. This file proves both for `archP`, the hardware whose
`apply` is the compiled `apply_on` on the register model:

- `pendP`: the implementation of `PendRead` the Target has: the compiled
  register driver `drivers::nvic_is_pending`, on the register file with the
  read rule of ISPR (`Hw.modelR`). `pendP_pread`: **it meets `PRead`.**
- `LSpecCmp`, `RSpecCmp`: what is asked of the operations that are not
  register drivers, for the compare: `timebase::arm` and `timebase::rearm`
  arm it for the instant they are given, `timebase::cancel` turns it off,
  and nothing else writes it. On the Target these are functions of the
  Kernel_Unsafe_Module; this is their contract and is not proven (HW-12).
  `archP_cspec`: **`CSpec` from those two.**
- `linkedH`, `linkedH_isholdt`: the linked Kernel with the compiled
  `budget_next` meets `IsHoldT`.
- `property18B_reg`: **`property18B_machine` on the register model**, with
  none of the four contracts as a hypothesis.
- `start_core_covers`, `line_of_facts`: two premises of the theorems of
  `Sched/BudgetHold.lean` discharged: the start leaves the compare armed
  for the earliest event, and a generated configuration's dispatch vectors
  are interrupt lines (of the QEMU demo: `Tab/Qemu/WitnessHold.lean`).

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV} {lc : L → Option Nat}

/-! ## The reading of the pending bits -/

/-- `PendRead` as the Target has it: the compiled driver, on the register
file. -/
noncomputable def pendP (li : arch.cm4.apply.Leaves L) (rs : Rest L) (lv : L → LV) [LSpec li lv]
    [RSpec rs lv] [RSpecP rs] : arch.cm4.entry.PendRead (MP lv) where
  KernelArchInst := archP li rs lv
  pending := fun m n => do
    let (b, _) ← arch.cm4.drivers.nvic_is_pending Hw.modelR m.1.reg n
    ok b

/-- **What the Kernel reads is the line's pending bit.** -/
instance pendP_pread {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] :
    PRead (pendP li rs lv) (pvP (lv := lv)) where
  pending := fun {m n b} h hn => by
    simp only [pendP, Hw.bind_eq_ok] at h
    obtain ⟨⟨b1, r1⟩, h1, h⟩ := h
    cases Hw.ok_inj h
    rw [(Hw.is_pending_spec h1).2.1 hn]
    exact mp_pend m hn

/-! ## The compare -/

/-- The contract of `Leaves` for the instant the compare is armed for. -/
class LSpecCmp (li : arch.cm4.apply.Leaves L) (lc : L → Option Nat) : Prop where
  write_basepri : ∀ {l v l'}, li.write_basepri l v = ok l' →
    lc l' = lc l
  primask_set : ∀ {l l'}, li.primask_set l = ok l' → lc l' = lc l
  primask_clear : ∀ {l l'}, li.primask_clear l = ok l' → lc l' = lc l
  barrier : ∀ {l l'}, li.barrier l = ok l' → lc l' = lc l
  timebase_arm : ∀ {l a l'}, li.timebase_arm l a = ok l' → lc l' = some a.val
  timebase_rearm : ∀ {l a l'}, li.timebase_rearm l a = ok l' → lc l' = some a.val
  timebase_cancel : ∀ {l l'}, li.timebase_cancel l = ok l' → lc l' = none
  timebase_ack : ∀ {l l'}, li.timebase_ack l = ok l' → lc l' = lc l
  timebase_init : ∀ {l l'}, li.timebase_init l = ok l' → lc l' = lc l
  mpu_load : ∀ {l v l'}, li.mpu_load l v = ok l' → lc l' = lc l
  fpu_set_access : ∀ {l b l'}, li.fpu_set_access l b = ok l' → lc l' = lc l
  write_frame : ∀ {l a b l'}, li.write_frame l a b = ok l' → lc l' = lc l
  clear_fault_status : ∀ {l l'}, li.clear_fault_status l = ok l' → lc l' = lc l
  dma_program : ∀ {l a b c d l'}, li.dma_program l a b c d = ok l' → lc l' = lc l
  dma_stop : ∀ {l a l'}, li.dma_stop l a = ok l' → lc l' = lc l
  dma_list_off : ∀ {l a l'}, li.dma_list_off l a = ok l' → lc l' = lc l
  dma_write : ∀ {l a b l'}, li.dma_write l a b = ok l' → lc l' = lc l
  ppi_disable_all : ∀ {l l'}, li.ppi_disable_all l = ok l' → lc l' = lc l
  partition_reinit : ∀ {l p l'}, li.partition_reinit l p = ok l' → lc l' = lc l
  watchdog_start : ∀ {l a l'}, li.watchdog_start l a = ok l' → lc l' = lc l
  watchdog_feed : ∀ {l l'}, li.watchdog_feed l = ok l' → lc l' = lc l
  copy_words : ∀ {l a b c l'}, li.copy_words l a b c = ok l' → lc l' = lc l
  trace : ∀ {l a b l'}, li.trace l a b = ok l' → lc l' = lc l

/-- The contract of the trait's other methods for it. -/
class RSpecCmp (rs : Rest L) (lc : L → Option Nat) : Prop where
  svc_clear_pending : ∀ {r l r' l'}, rs.svc_clear_pending r l = ok (r', l') → lc l' = lc l
  stacking_fault_discard : ∀ {r l r' l'}, rs.stacking_fault_discard r l = ok (r', l') →
    lc l' = lc l
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') → lc l' = lc l
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') → lc l' = lc l

/-- One action steps the compare as the model does. -/
theorem apply_on_cmp [hc : LSpecCmp li lc] {r r' : Hw.RegFile} {l l' : L}
    {act : arch.cm4.entry.Action}
    (h : arch.cm4.apply.apply_on Hw.model li r l act = ok (r', l')) :
    lc l' = cstep (lc l) act := by
  cases act <;> simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
  all_goals first
    | (obtain ⟨r1, h1, l1, hl1, h⟩ := h
       obtain ⟨rfl, rfl⟩ := pair_ok h
       exact hc.barrier hl1)
    | (obtain ⟨l1, h1, h⟩ := h
       obtain ⟨rfl, rfl⟩ := pair_ok h
       first
         | exact hc.write_basepri h1
         | exact hc.primask_set h1
         | exact hc.primask_clear h1
         | exact hc.barrier h1
         | exact hc.timebase_arm h1
         | exact hc.timebase_rearm h1
         | exact hc.timebase_cancel h1
         | exact hc.timebase_ack h1
         | exact hc.timebase_init h1
         | exact hc.mpu_load h1
         | exact hc.fpu_set_access h1
         | exact hc.write_frame h1
         | exact hc.clear_fault_status h1
         | exact hc.dma_program h1
         | exact hc.dma_stop h1
         | exact hc.dma_list_off h1
         | exact hc.dma_write h1
         | exact hc.ppi_disable_all h1
         | exact hc.partition_reinit h1
         | exact hc.watchdog_start h1
         | exact hc.watchdog_feed h1
         | exact hc.copy_words h1
         | exact hc.trace h1
         | rfl)

theorem mkeepP_run {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l r' l'}, f r l = ok (r', l') → ∀ x, Hw.linePend r' x = Hw.linePend r x}
    {m m' : MP lv} (h : mkeepP lv f hf hp m = ok m') :
    f m.1.reg m.1.leaf = ok (m'.1.reg, m'.1.leaf) := by
  unfold mkeepP at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    subst e
    exact he.choose_spec
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeepwP_run {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l x r' l'}, f r l = ok (x, r', l') → ∀ y, Hw.linePend r' y = Hw.linePend r y}
    {m m' : MP lv} {x : U32} (h : mkeepwP lv f hf hp m = ok (x, m')) :
    f m.1.reg m.1.leaf = ok (x, m'.1.reg, m'.1.leaf) := by
  unfold mkeepwP at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    have e1 := congrArg Prod.fst e
    have e2 := congrArg Prod.snd e
    dsimp only at e1 e2
    subst e2
    rw [← e1]
    exact he.choose_spec
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

/-- The instant the compare of the hardware is armed for. -/
def cvP (lc : L → Option Nat) (m : MP lv) : Option Nat := lc m.1.leaf

/-- **The hardware meets the contract for the compare.** -/
theorem archP_cspec {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] [LSpecCmp li lc]
    [hr : RSpecCmp rs lc] : CSpec (archP li rs lv) (cvP (lv := lv) lc) where
  apply := fun {_ _ _} h => apply_on_cmp (li := li) (lc := lc) (mapplyP_ok h).1
  svc_clear_pending := fun h => hr.svc_clear_pending
    (mkeepP_run (hf := RSpec.svc_clear_pending) (hp := RSpecP.svc_clear_pending) h)
  stacking_fault_discard := fun h => hr.stacking_fault_discard
    (mkeepP_run (hf := RSpec.stacking_fault_discard) (hp := RSpecP.stacking_fault_discard) h)
  copy_in := fun {_ a b c _ _} h => hr.copy_in
    (mkeepwP_run (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in)
      (hp := RSpecP.copy_in) h)
  copy_out := fun {_ a b c _ _} h => hr.copy_out
    (mkeepwP_run (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out)
      (hp := RSpecP.copy_out) h)

/-! ## The linked Kernel -/

section linked
variable {NT NR NL NP NS NE : Usize}

/-- The linked Kernel with the compiled reading of the Budget event. -/
def linkedH (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE) where
  KernelOpsInst := linked ki
  budget_next := arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next

theorem linkedH_isholdt (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    IsHoldT (linkedH ki) := ⟨linked_isboundt _, rfl⟩

end linked

/-! ## Property 18 on the register model -/

section reg
variable {NT NR NL NP NS NE : Usize}
variable {T : Type} {ti : arch.cm4.entry.Tables T} {tables : T} {vector group : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **`property18B_machine` for the linked Kernel on the register model**:
the hardware whose actions are the compiled `apply_on` and whose pending
bits the Kernel reads with the compiled driver. No contract of the
Kernel's interface or of the register drivers is a hypothesis; asked are
the contracts of the operations that are not register drivers (`LSpec`,
`LSpecCmp`, `RSpec`, `RSpecP`, `RSpecCmp`). -/
theorem property18B_reg
    (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] [LSpecCmp li lc] [RSpecCmp rs lc]
    {σ1 : MS NT NR NP NL NS NE (MP lv)} {τ : MSL NT NR NP NL NS NE (MP lv)}
    {ph : Option (Bool × Bool)} {y : KNSt NT NR NP NL NS NE}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L' : Nat → Nat → Nat)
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
      L' k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L' k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hvP pvP vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pvP σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JRB (linkedH ki) (pendP li rs lv) ti tables hvP pvP (cvP lc) vector group
      (runParams3 NT.val tasks.val sites.val p windows.val L') (hkSrc NT.val) σ1 τ ph y) :
    y.x.k = τ.σ.b.kernel ∧
      (0 < y.x.pend i + y.x.run i → ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val) := by
  have : HSpec (pendP li rs lv).KernelArchInst (hvP (lv := lv)) := archP_hspec
  have : PSpec (pendP li rs lv).KernelArchInst (pvP (lv := lv)) := archP_pspec
  have : CSpec (pendP li rs lv).KernelArchInst (cvP (lv := lv) lc) := archP_cspec
  exact property18B_machine (linkedH_isholdt ki) tasks sites p any_fpu windows ds vs tss quiet L'
    hall hlen hNT hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hln hbt hdvt h1 hi1
    hpd1 h

end reg

/-! ## The premises of `jrb_covered` and `hln` -/

section prem
variable {NT NR NL NP NS NE : Usize} {A T : Type} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- **The start leaves the compare armed for the earliest event** (`hc1` of
`jrb_covered`). -/
theorem start_core_covers {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    (hb : IsBoundT ki) {cv : A → Option Nat} [CSpec ai cv]
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.start_core ki ai ti b hw tables s = ok (safe, b', hw', s')) :
    CoversAll ai cv b' hw' := by
  unfold arch.cm4.entry.start_core at h
  peel h
  · exact (apply_core_covers hb (by assumption)).of_slots rfl (CSpec.apply (by assumption))
  · exact (apply_core_covers hb (by assumption)).of_slots rfl
      ((CSpec.apply ‹ai.apply _ .PrimaskClear = _›).trans
        (CSpec.apply ‹ai.apply _ (.Trace _ _) = _›))

/-- **Every dispatch vector is an interrupt line** (`hln`), from what is
proven of each generated configuration's tables (`tables_facts`) and a line
count of at most 496, the architecture's. -/
theorem line_of_facts {tables : T} {vector : Nat → Nat} {nt : Nat} {irqs : U16}
    (hf : TablesFacts ti tables vector nt irqs) (hnt : nt ≤ 256) (hi : irqs.val ≤ 496) :
    ∀ u, u < nt → Line (vector u) := by
  intro u hu
  obtain ⟨v, t, hv, hb⟩ := dvt_of_facts hf hnt u hu
  have hr := hf.range v t hb
  unfold Line
  omega

end prem

/-! ## The contracts can be met -/

/-- Leaves that keep the three values and nothing else. -/
def leavesCmp : arch.cm4.apply.Leaves (LV × Option Nat) where
  write_basepri := fun l v => ok ({ l.1 with basepri := v.val }, l.2)
  primask_set := fun l => ok ({ l.1 with primask := true }, l.2)
  primask_clear := fun l => ok ({ l.1 with primask := false }, l.2)
  barrier := fun l => ok l
  timebase_arm := fun l a => ok (l.1, some a.val)
  timebase_rearm := fun l a => ok (l.1, some a.val)
  timebase_cancel := fun l => ok (l.1, none)
  timebase_ack := fun l => ok l
  timebase_init := fun l => ok l
  mpu_load := fun l _ => ok l
  fpu_set_access := fun l _ => ok l
  write_frame := fun l _ _ => ok l
  clear_fault_status := fun l => ok l
  dma_program := fun l _ _ _ _ => ok l
  dma_stop := fun l _ => ok l
  dma_list_off := fun l _ => ok l
  dma_write := fun l _ _ => ok l
  ppi_disable_all := fun l => ok l
  partition_reinit := fun l _ => ok l
  watchdog_start := fun l _ => ok l
  watchdog_feed := fun l => ok l
  copy_words := fun l _ _ _ => ok l
  trace := fun l _ _ => ok l

instance leavesCmp_spec : LSpec leavesCmp Prod.fst where
  write_basepri := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  primask_set := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  primask_clear := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  barrier := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  timebase_arm := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  timebase_rearm := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  timebase_cancel := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  timebase_ack := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  timebase_init := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  mpu_load := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  fpu_set_access := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  write_frame := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  clear_fault_status := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  dma_program := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  dma_stop := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  dma_list_off := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  dma_write := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  ppi_disable_all := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  partition_reinit := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  watchdog_start := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  watchdog_feed := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  copy_words := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm
  trace := fun h => (congrArg Prod.fst (Hw.ok_inj h)).symm

instance leavesCmp_cmp : LSpecCmp leavesCmp Prod.snd where
  write_basepri := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  primask_set := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  primask_clear := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  barrier := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  timebase_arm := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  timebase_rearm := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  timebase_cancel := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  timebase_ack := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  timebase_init := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  mpu_load := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  fpu_set_access := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  write_frame := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  clear_fault_status := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  dma_program := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  dma_stop := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  dma_list_off := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  dma_write := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  ppi_disable_all := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  partition_reinit := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  watchdog_start := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  watchdog_feed := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  copy_words := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm
  trace := fun h => (congrArg Prod.snd (Hw.ok_inj h)).symm

instance restId_cmp : RSpecCmp (restId L) lc where
  svc_clear_pending := fun h => by rw [(pair_ok h).2]
  stacking_fault_discard := fun h => by rw [(pair_ok h).2]
  copy_in := fun h => by have e := congrArg (fun q => q.2.2) (Hw.ok_inj h); dsimp only at e; rw [e]
  copy_out := fun h => by have e := congrArg (fun q => q.2.2) (Hw.ok_inj h); dsimp only at e; rw [e]

theorem witness_LSpecCmp : LSpecCmp leavesCmp Prod.snd := leavesCmp_cmp
theorem witness_RSpecCmp : RSpecCmp (restId (LV × Option Nat)) Prod.snd := restId_cmp
theorem witness_IsHoldT {NT NR NL NP NS NE : Usize} :
    ∃ bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE), IsHoldT bi :=
  ⟨linkedH default, linkedH_isholdt _⟩
theorem witness_CSpec :
    CSpec (archP leavesCmp (restId (LV × Option Nat)) Prod.fst) (cvP Prod.snd) := archP_cspec
theorem witness_PRead :
    PRead (pendP leavesCmp (restId (LV × Option Nat)) Prod.fst) (pvP (lv := Prod.fst)) :=
  pendP_pread

end P18
