import Sched.ApplyHw
import Sched.NvicLate
import Hw.LinePend
open Aeneas Aeneas.Std Result

/-! # The pending-bit contract on the register model (2026-12-01)

`Sched/ApplyHw.lean` proves two of the hardware trait's contracts on the
register model: an action steps the model of BASEPRI and PRIMASK (`HSpec`)
and of the lines' priorities and enable bits (`HSpec2`). The statements of
`Sched/NvicPending.lean` and `Sched/NvicLate.lean` are over a third,
`PSpec` (`Sched/PendModel.lean`): an action steps the model of the pending
and enable bits. Until this date `PSpec` was assumed. This file proves it
on the register model, for the same implementation of `KernelArch`:

- `AgreeP`: the model of the pending and enable bits agrees with the
  register file: for every exception number that names an interrupt line,
  the model's pending bit is the line's bit of the pending lines and its
  enable bit is the line's bit of the enabled lines.
- `apply_on_agreeP`: **one action on the register model keeps that
  agreement.** It asks nothing of the leaves: `apply_on` gives them no
  access to the register file.
- `archP`: the hardware as the Kernel has it, with the three models kept
  in agreement; its `apply` is the compiled `apply_on` on the register
  model. `archP_hspec`, `archP_hspec2`, `archP_pspec`: **it meets the three
  contracts.**
- `mp_pend`, `mp_en`: the model's two bits read off the register file.
- `property18_window_reg`: `property18_window` for that implementation,
  with neither contract as a hypothesis.

Taken as given, and said here: what `Sched/ApplyHw.lean` takes (`LSpec`,
`RSpec`, the register file's write rule), and `RSpecP`: the trait's four
other methods that return the hardware leave every line's pending bit (on
the Target the clearing of a pending supervisor call writes SHCSR, the
discard of a stacking fault CFSR, the two copies RAM). The model's record
for a number that names no line says nothing of the hardware. What the
hardware does to a pending bit by itself (an exception entry, a
peripheral's event) is not an action: it is the machine's step
(`TakeHw`, `EnvHw`), which stays assumed. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV}

/-- The model of the pending and enable bits agrees with the register
file on every interrupt line. -/
def AgreeP (r : Hw.RegFile) (p : PV) : Prop :=
  ∀ x, Hw.IsLine x → Hw.linePend r x = p.pend x ∧ Hw.lineEn r x = p.en x

/-- A step that changes neither bit of any line. -/
theorem AgreeP.keep {r r' : Hw.RegFile} {p : PV} (ha : AgreeP r p)
    (hr : ∀ x, Hw.linePend r' x = Hw.linePend r x ∧ Hw.lineEn r' x = Hw.lineEn r x) :
    AgreeP r' p := by
  intro x hx
  rw [(hr x).1, (hr x).2]
  exact ha x hx

/-- A driver that writes plain registers only. -/
theorem mem_pend {r r' : Hw.RegFile} {m : Nat → U32}
    (h : (ok { r with mem := m } : Result _) = ok r') :
    ∀ x, Hw.linePend r' x = Hw.linePend r x ∧ Hw.lineEn r' x = Hw.lineEn r x := by
  have e := Hw.ok_inj h
  subst e
  exact fun _ => ⟨rfl, rfl⟩

set_option maxHeartbeats 4000000 in
/-- **One action on the register model keeps the model of the pending and
enable bits in agreement with the register file.** -/
theorem apply_on_agreeP {r r' : Hw.RegFile} {l l' : L}
    {act : arch.cm4.entry.Action} {p : PV}
    (h : arch.cm4.apply.apply_on Hw.model li r l act = ok (r', l'))
    (ha : AgreeP r p) : AgreeP r' (pstep p act) := by
  cases act
  case Pend n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    intro x hx
    simp only [pstep]
    by_cases hn : Hw.IsLine n.val
    · rw [Hw.set_pending_pend h1 hn x hx, (Hw.set_pending_lines h1 x).1, Function.update_apply]
      refine ⟨?_, (ha x hx).2⟩
      by_cases e : x = n.val <;> simp [e, (ha x hx).1]
    · have e := (Hw.not_a_line_pend hn).1 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      rw [Function.update_of_ne hne]
      exact ha x hx
  case ClearPending n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    intro x hx
    simp only [pstep]
    by_cases hn : Hw.IsLine n.val
    · rw [Hw.clear_pending_pend h1 hn x hx, (Hw.clear_pending_lines h1 x).1,
        Function.update_apply]
      refine ⟨?_, (ha x hx).2⟩
      by_cases e : x = n.val <;> simp [e, (ha x hx).1]
    · have e := (Hw.not_a_line_pend hn).2 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      rw [Function.update_of_ne hne]
      exact ha x hx
  case Enable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    intro x hx
    simp only [pstep]
    by_cases hn : Hw.IsLine n.val
    · rw [(Hw.enable_lines h1 hn x hx).1, Hw.enable_pend h1 x, Function.update_apply]
      refine ⟨(ha x hx).1, ?_⟩
      by_cases e : x = n.val <;> simp [e, (ha x hx).2]
    · have e := (Hw.not_a_line (p := 0#u8) hn).1 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      rw [Function.update_of_ne hne]
      exact ha x hx
  case Disable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    intro x hx
    simp only [pstep]
    by_cases hn : Hw.IsLine n.val
    · rw [(Hw.disable_lines h1 hn x hx).1, Hw.disable_pend h1 x, Function.update_apply]
      refine ⟨(ha x hx).1, ?_⟩
      by_cases e : x = n.val <;> simp [e, (ha x hx).2]
    · have e := (Hw.not_a_line (p := 0#u8) hn).2.1 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      rw [Function.update_of_ne hne]
      exact ha x hx
  case SetPriority n v =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    refine ha.keep fun x => ⟨Hw.set_priority_pend h1 x, ?_⟩
    rcases Hw.nvic_set_priority_spec h1 with ⟨rfl, _⟩ | ⟨_, _, rfl⟩ <;> rfl
  case SetBasepri v =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha
  case PrimaskSet =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha
  case PrimaskClear =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha
  case DwtEnable =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.dwt_enable_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case PrigroupAllPreempt =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_prigroup_all_preempt_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case Nonbasethrdena on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_nonbasethrdena_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case Disdefwbuf on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_disdefwbuf_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case KernelExceptionPriorities =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_kernel_exception_priorities_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case FpuEager fz =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.fpu_configure_eager_spec] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  case MpuEnableBackground =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.mpu_enable_background_spec] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (mem_pend h1)
  all_goals
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha

/-! ## The hardware with the three models -/

/-- What is asked of the trait's methods that are not `apply`, for the
pending bits: the four that return the hardware leave every line's. -/
class RSpecP (rs : Rest L) : Prop where
  svc_clear_pending : ∀ {r l r' l'}, rs.svc_clear_pending r l = ok (r', l') →
    ∀ x, Hw.linePend r' x = Hw.linePend r x
  stacking_fault_discard : ∀ {r l r' l'}, rs.stacking_fault_discard r l = ok (r', l') →
    ∀ x, Hw.linePend r' x = Hw.linePend r x
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') →
    ∀ y, Hw.linePend r' y = Hw.linePend r y
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') →
    ∀ y, Hw.linePend r' y = Hw.linePend r y

/-- The register file, the leaves, and the three models the Kernel's
actions have stepped. -/
structure MachP (L : Type) where
  reg : Hw.RegFile
  leaf : L
  g : HV
  g2 : HV2
  p : PV

/-- The hardware with its models in agreement. -/
def MP (lv : L → LV) : Type :=
  { m : MachP L // Agree lv m.reg m.leaf m.g m.g2 ∧ AgreeP m.reg m.p }

/-- `apply`: the compiled `apply_on` on the register model; each model
takes the action's step. -/
noncomputable def mapplyP (li : arch.cm4.apply.Leaves L) (lv : L → LV) [LSpec li lv] (m : MP lv)
    (act : arch.cm4.entry.Action) : Result (MP lv) :=
  open Classical in
  if h : ∃ q, arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act = ok q then
    ok ⟨⟨h.choose.1, h.choose.2, hstep m.1.g act, hstep2 m.1.g2 act, pstep m.1.p act⟩,
      apply_on_agree h.choose_spec m.2.1, apply_on_agreeP h.choose_spec m.2.2⟩
  else Std.bind (arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act) (fun _ => fail .panic)

/-- A method that returns the hardware. -/
noncomputable def mkeepP (lv : L → LV) (f : Hw.RegFile → L → Result (Hw.RegFile × L))
    (hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l')
    (hp : ∀ {r l r' l'}, f r l = ok (r', l') → ∀ x, Hw.linePend r' x = Hw.linePend r x)
    (m : MP lv) : Result (MP lv) :=
  open Classical in
  if h : ∃ q, f m.1.reg m.1.leaf = ok q then
    ok ⟨⟨h.choose.1, h.choose.2, m.1.g, m.1.g2, m.1.p⟩, m.2.1.kept (hf h.choose_spec),
      m.2.2.keep fun x => ⟨hp h.choose_spec x, ((hf h.choose_spec).2 x).1⟩⟩
  else Std.bind (f m.1.reg m.1.leaf) (fun _ => fail .panic)

/-- A method that returns a word and the hardware. -/
noncomputable def mkeepwP (lv : L → LV) (f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L))
    (hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l')
    (hp : ∀ {r l x r' l'}, f r l = ok (x, r', l') → ∀ y, Hw.linePend r' y = Hw.linePend r y)
    (m : MP lv) : Result (U32 × MP lv) :=
  open Classical in
  if h : ∃ q, f m.1.reg m.1.leaf = ok q then
    ok (h.choose.1, ⟨⟨h.choose.2.1, h.choose.2.2, m.1.g, m.1.g2, m.1.p⟩,
      m.2.1.kept (hf h.choose_spec),
      m.2.2.keep fun x => ⟨hp h.choose_spec x, ((hf h.choose_spec).2 x).1⟩⟩)
  else Std.bind (f m.1.reg m.1.leaf) (fun _ => fail .panic)

/-- **The hardware as the Kernel has it, with the model of the pending
bits**, as an implementation of `KernelArch`. -/
noncomputable def archP (li : arch.cm4.apply.Leaves L) (rs : Rest L) (lv : L → LV) [LSpec li lv]
    [RSpec rs lv] [RSpecP rs] : arch.cm4.entry.KernelArch (MP lv) where
  apply := mapplyP li lv
  svc_clear_pending :=
    mkeepP lv rs.svc_clear_pending RSpec.svc_clear_pending RSpecP.svc_clear_pending
  stacking_fault_discard :=
    mkeepP lv rs.stacking_fault_discard RSpec.stacking_fault_discard RSpecP.stacking_fault_discard
  copy_in := fun m a b c =>
    mkeepwP lv (fun r l => rs.copy_in r l a b c) RSpec.copy_in RSpecP.copy_in m
  copy_out := fun m a b c =>
    mkeepwP lv (fun r l => rs.copy_out r l a b c) RSpec.copy_out RSpecP.copy_out m
  now := fun m => rs.now m.1.reg m.1.leaf
  cycles := fun m => rs.cycles m.1.reg m.1.leaf
  boot_checks := fun m e => rs.boot_checks m.1.reg m.1.leaf e
  boot_info := fun m => rs.boot_info m.1.reg m.1.leaf

theorem mapplyP_ok [LSpec li lv] {m m' : MP lv} {act : arch.cm4.entry.Action}
    (h : mapplyP li lv m act = ok m') :
    arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act = ok (m'.1.reg, m'.1.leaf) ∧
    m'.1.g = hstep m.1.g act ∧ m'.1.g2 = hstep2 m.1.g2 act ∧ m'.1.p = pstep m.1.p act := by
  unfold mapplyP at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    subst e
    exact ⟨he.choose_spec, rfl, rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeepP_ok {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l r' l'}, f r l = ok (r', l') → ∀ x, Hw.linePend r' x = Hw.linePend r x}
    {m m' : MP lv} (h : mkeepP lv f hf hp m = ok m') :
    m'.1.g = m.1.g ∧ m'.1.g2 = m.1.g2 ∧ m'.1.p = m.1.p := by
  unfold mkeepP at h
  split at h
  · have e := Hw.ok_inj h
    subst e
    exact ⟨rfl, rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeepwP_ok {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'}
    {hp : ∀ {r l x r' l'}, f r l = ok (x, r', l') → ∀ y, Hw.linePend r' y = Hw.linePend r y}
    {m m' : MP lv} {x : U32} (h : mkeepwP lv f hf hp m = ok (x, m')) :
    m'.1.g = m.1.g ∧ m'.1.g2 = m.1.g2 ∧ m'.1.p = m.1.p := by
  unfold mkeepwP at h
  split at h
  · have e := congrArg Prod.snd (Hw.ok_inj h)
    dsimp only at e
    subst e
    exact ⟨rfl, rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

/-- The three models of the hardware. -/
def hvP (m : MP lv) : HV := m.1.g
def hv2P (m : MP lv) : HV2 := m.1.g2
def pvP (m : MP lv) : PV := m.1.p

/-- **The hardware meets the trait's contract** for BASEPRI, PRIMASK and
the two histories. -/
instance archP_hspec {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] :
    HSpec (archP li rs lv) (hvP (lv := lv)) where
  apply := fun h => (mapplyP_ok h).2.1
  svc_clear_pending := fun h =>
    (mkeepP_ok (hf := RSpec.svc_clear_pending) (hp := RSpecP.svc_clear_pending) h).1
  stacking_fault_discard := fun h =>
    (mkeepP_ok (hf := RSpec.stacking_fault_discard) (hp := RSpecP.stacking_fault_discard) h).1
  copy_in := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in)
      (hp := RSpecP.copy_in) h).1
  copy_out := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out)
      (hp := RSpecP.copy_out) h).1

/-- **The hardware meets the trait's contract** for the lines' priorities
and enable bits and the floating-point access. -/
instance archP_hspec2 {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] :
    HSpec2 (archP li rs lv) (hv2P (lv := lv)) where
  apply := fun h => (mapplyP_ok h).2.2.1
  svc_clear_pending := fun h =>
    (mkeepP_ok (hf := RSpec.svc_clear_pending) (hp := RSpecP.svc_clear_pending) h).2.1
  stacking_fault_discard := fun h =>
    (mkeepP_ok (hf := RSpec.stacking_fault_discard) (hp := RSpecP.stacking_fault_discard) h).2.1
  copy_in := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in)
      (hp := RSpecP.copy_in) h).2.1
  copy_out := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out)
      (hp := RSpecP.copy_out) h).2.1

/-- **The hardware meets the trait's contract for the pending and enable
bits** (`PSpec`, which `Sched/NvicPending.lean` and `Sched/NvicLate.lean`
assume). -/
instance archP_pspec {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs] :
    PSpec (archP li rs lv) (pvP (lv := lv)) where
  apply := fun h => (mapplyP_ok h).2.2.2
  svc_clear_pending := fun h =>
    (mkeepP_ok (hf := RSpec.svc_clear_pending) (hp := RSpecP.svc_clear_pending) h).2.2
  stacking_fault_discard := fun h =>
    (mkeepP_ok (hf := RSpec.stacking_fault_discard) (hp := RSpecP.stacking_fault_discard) h).2.2
  copy_in := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in)
      (hp := RSpecP.copy_in) h).2.2
  copy_out := fun {_ a b c _ _} h =>
    (mkeepwP_ok (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out)
      (hp := RSpecP.copy_out) h).2.2

/-! ## The model's bits on the hardware -/

/-- A line's pending bit in the register file is the model's. -/
theorem mp_pend (m : MP lv) {x : Nat} (hx : Hw.IsLine x) :
    Hw.linePend m.1.reg x = (pvP m).pend x := (m.2.2 x hx).1

/-- A line's enable bit in the register file is the model's. -/
theorem mp_en (m : MP lv) {x : Nat} (hx : Hw.IsLine x) :
    Hw.lineEn m.1.reg x = (pvP m).en x := (m.2.2 x hx).2

/-- The two models of a line's enable bit are one. -/
theorem mp_en2 (m : MP lv) {x : Nat} (hx : Hw.IsLine x) :
    (pvP m).en x = (hv2P m).enabled x := by
  rw [← mp_en m hx]
  exact (m.2.1.2.2 x hx).1

/-! ## The contract can be met -/

instance restId_specP : RSpecP (restId L) where
  svc_clear_pending := fun h _ => by
    have e := congrArg Prod.fst (Hw.ok_inj h); dsimp only at e; rw [e]
  stacking_fault_discard := fun h _ => by
    have e := congrArg Prod.fst (Hw.ok_inj h); dsimp only at e; rw [e]
  copy_in := fun h _ => by
    have e := congrArg (fun q => q.2.1) (Hw.ok_inj h); dsimp only at e; rw [e]
  copy_out := fun h _ => by
    have e := congrArg (fun q => q.2.1) (Hw.ok_inj h); dsimp only at e; rw [e]

/-- A hardware value exists for any register file: its models read off
it. -/
def mpOf (r : Hw.RegFile) (l : L) : MP lv :=
  ⟨⟨r, l, ⟨(lv l).basepri, (lv l).primask, false, false⟩,
    ⟨false, fun x => some (Hw.linePrio r x).val, fun x => Hw.lineEn r x⟩,
    ⟨fun x => Hw.linePend r x, fun x => Hw.lineEn r x⟩⟩,
   ⟨rfl, rfl, fun _ _ => ⟨rfl, fun _ hp => (Option.some.inj hp)⟩⟩, fun _ _ => ⟨rfl, rfl⟩⟩

/-! ## Property 18 on that hardware -/

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {T : Type} {ti : arch.cm4.entry.Tables T} {tables : T} {vector group : Nat → Nat}

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window, on the register model.** `property18_window` for the hardware
`archP`, whose `apply` is the compiled `apply_on`: neither `HSpec` nor
`PSpec` is a hypothesis. -/
theorem property18_window_reg {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSpecP rs]
    {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE (MP lv)} {τ : MSL NT NR NP NL NS NE (MP lv)}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (Lk : Nat → Nat → Nat)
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
      Lk k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ Lk k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables (hvP (lv := lv)) (pvP (lv := lv)) vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val Lk))
    (FL : FollowsLate I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val Lk))
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecL ki (archP li rs lv) ti tables (hvP (lv := lv)) (pvP (lv := lv)) group σ1 τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window hb tasks sites p any_fpu windows ds vs tss quiet Lk hall hlen hNT hsok hwl
    hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FL hI h

end P18
