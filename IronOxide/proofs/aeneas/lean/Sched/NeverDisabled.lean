import Sched.HwKeep
import Sched.PendCores
import Sched.RestHw
import Hw.SysHandlers
open Aeneas Aeneas.Std Result

/-! # Never disabled after boot: the time base's vector, the dispatch vectors, the system handlers (2026-12-02)

Assumption A8 of the Verification_Plan (and the part of A3 that is about
later than the boot): the time base's vector, the dispatch vectors and
the system handlers are not disabled once the boot has enabled them, and
the system handlers keep the Kernel's priority. Until this date A8 was by
inspection of the cores, but for the dispatch vectors on an entry taken
from Thread mode (`Sched/PendCores.lean`). Here, on the extracted cores:

**The interrupt lines** (over `PSpec`, the trait's contract for the
pending and enable bits, for any implementor). `D` is a set of exception
numbers no intake vector of the tables is in.
- `irq_entry_core_en`: **an interrupt entry clears no pending bit and no
  enable bit of a number in `D`**, given that the entered number is not in
  `D` when the tables bind it to an intake or to nothing, nor when they
  bind it to a dispatch and the entry was taken from Handler mode (the
  deferral of 5.8a disables the entered dispatch vector, and nothing
  else). `PendCores` had this for an entry from Thread mode only.
- `start_core_pk`: the start clears none.
- `HwRet Q hw hw'`: `hw'` is the hardware one of the five entry cores
  or the start returned when called on `hw`, an interrupt entry's status
  word and return word satisfying `Q`; `hwret_en`: **no return of a
  core clears a bit of `D`**, and `hwrun_en` for any sequence of them with
  steps of the hardware between that clear none.
- `timer_vector_kept`: **the vectors the tables bind to the Kernel (the
  time base's is one) keep their enable bits over any such sequence,
  whatever the entries were taken from.** `dispatch_vectors_kept`: the
  dispatch vectors do, over a sequence whose interrupt entries are taken
  from Thread mode; an entry taken from Handler mode at a dispatch vector
  is the deferral, which disables that vector until the next entry from
  Thread mode enables it (A8's stated exception).
- `en_kept_reg`: on the register model (`archP`) the bit kept is the
  line's bit of the interrupt controller's enable registers.

**The system handlers** (MemManage, BusFault, UsageFault, SVCall), which
are no interrupt lines: their priorities are SHPR1 to SHPR3 and the three
fault handlers' enables SHCSR's bits 16 to 18 (`Hw.SysOk`,
`Hw/SysHandlers.lean`).
- `boot_core_sets`: **a boot that passes its checks returns with the
  hardware in a state `P`** that the action `KernelExceptionPriorities`
  establishes and every method of the trait keeps: the boot applies that
  action, and nothing it does after undoes `P`.
- `hwret_hkp`, `hwrun_hkp`, `boot_then_run`: every core keeps such a `P`
  (`Sched/HwKeep.lean`), so it holds after the boot and any sequence of
  core returns.
- `apply_on_sysok`, `apply_on_kep`, `drv_rsys`, `archM_keeps_sys`,
  `archM_kep`: **on the register model `Hw.SysOk` is such a `P`**: the
  compiled `apply_on` keeps it for every action and establishes it for
  `KernelExceptionPriorities`; the two SHCSR drivers keep it; the two
  copies leave the register file (`CopyLeaf`, read off the source).
- `sys_handlers_reg`: **after a boot that passed and any sequence of core
  returns on that hardware, the system handlers' priority registers are
  zero and the three fault handlers are enabled.**

What stays assumed or by reading: that between two cores' returns the
hardware changes no enable bit and none of the four registers (the `E` of
the run: the processor clears no enable bit by itself; the stubs and the
Applications write none, the first by their instructions
(`Sched/StubCode.lean`), the second by the MPU); that the leaves, which
on the Target write other registers (CFSR, the MPU's, the time base's),
write none of the four (they cannot in the model: a leaf has no access to
the register file); that the time base's own interrupt enable (TIMER0's
INTENSET) and its counter are not stopped (the time base is reached
through a board's leaves: not on the register model); the boot's lines
themselves are `Sched/ArchHwBootRet.lean`'s. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {pv : A → PV} {D : Nat → Prop} {tables : T}

/-! ## The interrupt lines -/

section lines
variable (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
include hint
set_option linter.unusedSectionVars false

set_option maxHeartbeats 16000000 in
/-- The dispatch of a vector that is not in `D`, whatever the entry was
taken from: its one `Disable` is of the entered vector. -/
theorem dispatch_vector_core_pk_n [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok (x, k', hw', s'))
    (hn : ¬ D n.val) : PK D pv hw' hw := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  pk_core h

pk_reg2 dispatch_vector_core_pk_n

theorem timer_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : U32 × Bool}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    PK D pv hw' hw := by
  obtain ⟨r, safe⟩ := x
  exact (timer_core_pends (D := D) (pv := pv) hint h).1

pk_reg timer_core_pk

set_option maxHeartbeats 32000000 in
/-- **An interrupt entry clears no pending bit and no enable bit of a
number in `D`**, whatever it was taken from, when the entered number is
not in `D` in the three cases in which the core disables it. -/
theorem irq_entry_core_en [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {x : arch.cm4.entry.DispatchPlan × Bool}
    (hni : ∀ t p, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Intake t p) →
      ¬ D (vecOf ipsr).val)
    (hnu : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Unbound →
      ¬ D (vecOf ipsr).val)
    (hdef : (er &&& 8#u32) = 0#u32 →
      ∀ t, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
        ¬ D (vecOf ipsr).val)
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (x, k', hw', s')) : PK D pv hw' hw := by
  unfold vecOf at hni hnu hdef
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  by_cases her : (er &&& 8#u32) ≠ 0#u32
  · peel h
    all_goals first
      | (pk_close; done)
      | (have hn := hni _ _ ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Intake _ _)›
         pk_close)
      | (have hn := hnu ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Unbound›
         pk_close)
  · have hd := hdef (not_not.mp her)
    peel h
    all_goals first
      | (pk_close; done)
      | (have hn := hd _ ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Dispatch _)›
         pk_close)
      | (have hn := hni _ _ ‹ti.binding tables _ = ok (arch.cm4.entry.Binding.Intake _ _)›
         pk_close)
      | (have hn := hnu ‹ti.binding tables _ = ok arch.cm4.entry.Binding.Unbound›
         pk_close)

set_option maxHeartbeats 8000000 in
/-- **The start clears no pending bit and no enable bit of a number in
`D`.** -/
theorem start_core_pk [PSpec ai pv] {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {x : Bool}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
    PK D pv hw' hw := by
  unfold arch.cm4.entry.start_core at h
  peel h
  pk_core h

end lines

/-- The hardware one of the five entry cores or the start returned,
called on `hw`; `Q` is asked of an interrupt entry's exception status
word and exception return word. -/
inductive HwRet (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (Q : U32 → U32 → Prop) : A → A → Prop
  | svc {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
      {frame frame' : Array U32 8#usize} {number : U8} {x : U32 × Bool}
      (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
        = ok (x, k', hw', s', frame')) : HwRet ki ai ti tables Q hw hw'
  | irq {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
      {x : arch.cm4.entry.DispatchPlan × Bool} (hq : Q ipsr er)
      (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
        = ok (x, k', hw', s')) : HwRet ki ai ti tables Q hw hw'
  | epilogue {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {n : U32}
      {x : (U32 × U32 × U32 × U32) × Bool}
      (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (x, k', hw', s')) :
      HwRet ki ai ti tables Q hw hw'
  | fault {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {kind : U8}
      {in_kernel : Bool} {x : U32 × Bool}
      (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind in_kernel
        = ok (x, k', hw', s')) : HwRet ki ai ti tables Q hw hw'
  | start {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {x : Bool}
      (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (x, k', hw', s')) :
      HwRet ki ai ti tables Q hw hw'

/-- A sequence of core returns, with steps `E` of the hardware between. -/
def HwRun (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (Q : U32 → U32 → Prop) (E : A → A → Prop) :
    A → A → Prop :=
  Relation.ReflTransGen (fun a b => HwRet ki ai ti tables Q a b ∨ E a b)

/-- **No return of a core clears a pending bit or an enable bit of a
number in `D`**: no intake vector is in `D`, no number the tables bind to
an intake or to nothing, and no dispatch vector entered from Handler
mode. -/
theorem hwret_en [PSpec ai pv] {Q : U32 → U32 → Prop} {hw hw' : A}
    (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
    (hni : ∀ (n : U16) t p, ti.binding tables n = ok (arch.cm4.entry.Binding.Intake t p) →
      ¬ D n.val)
    (hnu : ∀ n : U16, ti.binding tables n = ok arch.cm4.entry.Binding.Unbound → ¬ D n.val)
    (hq : ∀ ipsr er, Q ipsr er → (er &&& 8#u32) = 0#u32 →
      ∀ t, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
        ¬ D (vecOf ipsr).val)
    (h : HwRet ki ai ti tables Q hw hw') : PK D pv hw' hw := by
  cases h with
  | svc h => exact svc_core_pk hint h
  | irq hQ h => exact irq_entry_core_en hint (hni _) (hnu _) (hq _ _ hQ) h
  | epilogue h => exact epilogue_core_pk hint h
  | fault h => exact fault_core_pk hint h
  | start h => exact start_core_pk hint h

/-- The same over a sequence, the hardware's own steps clearing none. -/
theorem hwrun_en [PSpec ai pv] {Q : U32 → U32 → Prop} {E : A → A → Prop} {hw hw' : A}
    (hint : ∀ (t : U8) (v : U16), ti.intake_vector tables t = ok (some v) → ¬ D v.val)
    (hni : ∀ (n : U16) t p, ti.binding tables n = ok (arch.cm4.entry.Binding.Intake t p) →
      ¬ D n.val)
    (hnu : ∀ n : U16, ti.binding tables n = ok arch.cm4.entry.Binding.Unbound → ¬ D n.val)
    (hq : ∀ ipsr er, Q ipsr er → (er &&& 8#u32) = 0#u32 →
      ∀ t, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
        ¬ D (vecOf ipsr).val)
    (hE : ∀ a b, E a b → ∀ v, D v → (pv a).en v = true → (pv b).en v = true)
    (h : HwRun ki ai ti tables Q E hw hw') :
    ∀ v, D v → (pv hw).en v = true → (pv hw').en v = true := by
  induction h with
  | refl => exact fun _ _ h => h
  | tail _ hstep ih =>
    intro v hv he
    rcases hstep with hc | he'
    · exact ((hwret_en hint hni hnu hq hc) v hv).2 (ih v hv he)
    · exact hE _ _ he' v hv (ih v hv he)

/-- **The vectors the tables bind to the Kernel (the time base's) are not
disabled**: enabled before a sequence of core returns, enabled after it,
whatever the interrupt entries were taken from. Asked of the tables: no
intake vector is bound to the Kernel (`tables_wf`, the boot's check). -/
theorem timer_vector_kept [PSpec ai pv] {E : A → A → Prop} {hw hw' : A} {v : U16}
    (hk : ti.binding tables v = ok arch.cm4.entry.Binding.Kernel)
    (hint : ∀ (t : U8) (w : U16), ti.intake_vector tables t = ok (some w) →
      ti.binding tables w ≠ ok arch.cm4.entry.Binding.Kernel)
    (hE : ∀ a b, E a b → (pv a).en v.val = true → (pv b).en v.val = true)
    (h : HwRun ki ai ti tables (fun _ _ => True) E hw hw') :
    (pv hw).en v.val = true → (pv hw').en v.val = true := by
  have hD : ∀ n : U16, (n.val = v.val) → ti.binding tables n = ok arch.cm4.entry.Binding.Kernel := by
    intro n hn
    have : n = v := by scalar_tac
    rw [this]; exact hk
  refine hwrun_en (D := fun x => x = v.val) (fun t w hw hd => hint t w hw (hD w hd))
    (fun n t p hb hd => ?_) (fun n hb hd => ?_) (fun ipsr er _ _ t hb hd => ?_)
    (fun a b hab x hx => by subst hx; exact hE a b hab) h v.val rfl
  · rw [hD n hd] at hb; cases ok_inj hb
  · rw [hD n hd] at hb; cases ok_inj hb
  · rw [hD _ hd] at hb; cases ok_inj hb

/-- **The dispatch vectors are not disabled** over a sequence of core
returns whose interrupt entries are taken from Thread mode. -/
theorem dispatch_vectors_kept [PSpec ai pv] {E : A → A → Prop} {hw hw' : A} {v : U16} {t : U8}
    (hd : ti.binding tables v = ok (arch.cm4.entry.Binding.Dispatch t))
    (hint : ∀ (u : U8) (w : U16), ti.intake_vector tables u = ok (some w) →
      ∀ t', ti.binding tables w ≠ ok (arch.cm4.entry.Binding.Dispatch t'))
    (hE : ∀ a b, E a b → (pv a).en v.val = true → (pv b).en v.val = true)
    (h : HwRun ki ai ti tables (fun _ er => (er &&& 8#u32) ≠ 0#u32) E hw hw') :
    (pv hw).en v.val = true → (pv hw').en v.val = true := by
  have hD : ∀ n : U16, (n.val = v.val) →
      ti.binding tables n = ok (arch.cm4.entry.Binding.Dispatch t) := by
    intro n hn
    have : n = v := by scalar_tac
    rw [this]; exact hd
  refine hwrun_en (D := fun x => x = v.val) (fun u w hw hx => hint u w hw t (hD w hx))
    (fun n t' p hb hx => ?_) (fun n hb hx => ?_) (fun ipsr er hq he _ _ _ => absurd he hq)
    (fun a b hab x hx => by subst hx; exact hE a b hab) h v.val rfl
  · rw [hD n hx] at hb; cases ok_inj hb
  · rw [hD n hx] at hb; cases ok_inj hb

/-- On the register model the bit kept is the line's bit of the interrupt
controller's enable registers. -/
theorem en_kept_reg {L : Type} {lv : L → LV} {m m' : MP lv} {x : Nat} (hx : Hw.IsLine x)
    (h : (pvP m).en x = true → (pvP m').en x = true) :
    Hw.lineEn m.1.reg x = true → Hw.lineEn m'.1.reg x = true := by
  rw [mp_en m hx, mp_en m' hx]
  exact h

/-! ## A state of the hardware the boot establishes and every core keeps -/

variable {P : A → Prop}

theorem boot_vectors_loop_hkp [Keeps ai P] {k : K} {hw hw' : A} {e n : U16}
    (h : arch.cm4.entry.boot_vectors_loop ki ai ti k hw tables e n = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.boot_vectors_loop at h
  refine loop_inv _ (fun x => HKp P x.1 hw) (fun r => HKp P r hw) ?_ ?_ _ hw' (HKp.refl _ _) h
  · rintro ⟨hw1, c⟩ ⟨hw2, c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.boot_vectors_loop.body at hb
    peel hb
    hkp_core hb
  · rintro ⟨hw1, c⟩ hw2 hinv hb
    dsimp only at hinv hb ⊢
    unfold arch.cm4.entry.boot_vectors_loop.body at hb
    peel hb
    hkp_core hb

hkp_reg boot_vectors_loop_hkp

theorem boot_vectors_hkp [Keeps ai P] {k : K} {hw hw' : A} {irqs : U16}
    (h : arch.cm4.entry.boot_vectors ki ai ti k hw tables irqs = ok hw') : HKp P hw' hw := by
  unfold arch.cm4.entry.boot_vectors at h
  peel h
  hkp_core h

hkp_reg boot_vectors_hkp

set_option maxHeartbeats 8000000 in
/-- **A boot that passes its checks returns with the hardware in the
state `KernelExceptionPriorities` establishes**: the boot applies the
action and nothing it does after undoes `P`. -/
theorem boot_core_sets [Keeps ai P]
    (hkep : ∀ hw hw', ai.apply hw arch.cm4.entry.Action.KernelExceptionPriorities = ok hw' → P hw')
    {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {b : Bool}
    (h : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (b, k', hw', s')) :
    b = true → P hw' := by
  unfold arch.cm4.entry.boot_core at h
  peel h
  all_goals first
    | (intro hb; cases hb; done)
    | (intro _
       have h8 := hkep _ _ ‹ai.apply _ arch.cm4.entry.Action.KernelExceptionPriorities = ok _›
       revert h8
       show HKp P _ _
       hkp_close)

/-- Every core keeps what every method of the trait keeps. -/
theorem hwret_hkp [Keeps ai P] {Q : U32 → U32 → Prop} {hw hw' : A}
    (h : HwRet ki ai ti tables Q hw hw') : HKp P hw' hw := by
  cases h with
  | svc h => exact svc_core_hkp h
  | irq _ h => exact irq_entry_core_hkp h
  | epilogue h => exact epilogue_core_hkp h
  | fault h => exact fault_core_hkp h
  | start h => exact start_core_hkp h

theorem hwrun_hkp [Keeps ai P] {Q : U32 → U32 → Prop} {E : A → A → Prop} {hw hw' : A}
    (hE : ∀ a b, E a b → P a → P b) (h : HwRun ki ai ti tables Q E hw hw') : HKp P hw' hw := by
  induction h with
  | refl => exact id
  | tail _ hstep ih =>
    rcases hstep with hc | he
    · exact fun hp => hwret_hkp hc (ih hp)
    · exact fun hp => hE _ _ he (ih hp)

/-- **After a boot that passed and any sequence of core returns, `P`.** -/
theorem boot_then_run [Keeps ai P]
    (hkep : ∀ hw hw', ai.apply hw arch.cm4.entry.Action.KernelExceptionPriorities = ok hw' → P hw')
    {Q : U32 → U32 → Prop} {E : A → A → Prop} (hE : ∀ a b, E a b → P a → P b)
    {k k' : K} {hw hw0 hw' : A} {s s' : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki ai ti k hw tables s = ok (true, k', hw0, s'))
    (h : HwRun ki ai ti tables Q E hw0 hw') : P hw' :=
  hwrun_hkp hE h (boot_core_sets hkep hboot rfl)

/-! ## The system handlers on the register model -/

variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV}

/-- **One action on the register model keeps the system handlers'
priorities and enables.** -/
theorem apply_on_sysok {r r' : Hw.RegFile} {l l' : L} {act : arch.cm4.entry.Action}
    (h : arch.cm4.apply.apply_on Hw.model li r l act = ok (r', l')) (hs : Hw.SysOk r) :
    Hw.SysOk r' := by
  cases act
  case Enable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nvic_enable_sysok h1 hs
  case Disable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nvic_disable_sysok h1 hs
  case SetPriority n v =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nvic_set_priority_sysok h1 hs
  case Pend n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nvic_set_pending_sysok h1 hs
  case ClearPending n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nvic_clear_pending_sysok h1 hs
  case DwtEnable =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.dwt_sysok h1 hs
  case PrigroupAllPreempt =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.prigroup_sysok h1 hs
  case Nonbasethrdena on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.nonbasethrdena_sysok h1 hs
  case Disdefwbuf on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.disdefwbuf_sysok h1 hs
  case KernelExceptionPriorities =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.kep_sysok h1
  case FpuEager fz =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.fpu_eager_sysok h1 hs
  case MpuEnableBackground =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact Hw.mpu_background_sysok h1 hs
  all_goals
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact hs

/-- **`KernelExceptionPriorities` on the register model establishes
them**, from any state. -/
theorem apply_on_kep {r r' : Hw.RegFile} {l l' : L}
    (h : arch.cm4.apply.apply_on Hw.model li r l
      arch.cm4.entry.Action.KernelExceptionPriorities = ok (r', l')) : Hw.SysOk r' := by
  simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
  obtain ⟨r1, h1, h⟩ := h
  obtain ⟨rfl, rfl⟩ := pair_ok h
  exact Hw.kep_sysok h1

/-- What is asked of the trait's four other methods that return the
hardware: they keep the four registers so. -/
class RSys (rs : Rest L) : Prop where
  svc_clear_pending : ∀ {r l r' l'}, rs.svc_clear_pending r l = ok (r', l') →
    Hw.SysOk r → Hw.SysOk r'
  stacking_fault_discard : ∀ {r l r' l'}, rs.stacking_fault_discard r l = ok (r', l') →
    Hw.SysOk r → Hw.SysOk r'
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') → Hw.SysOk r → Hw.SysOk r'
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') →
    Hw.SysOk r → Hw.SysOk r'

/-- **`RSys` of the methods with the compiled drivers**: the two SHCSR
drivers by proof, the two copies because they leave the register file. -/
theorem drv_rsys (rs0 : Rest L) (hc : CopyLeaf li rs0) : RSys (drvRest rs0) where
  svc_clear_pending := fun h hs => Hw.svc_clear_pending_sysok (drv_svc h).1 hs
  stacking_fault_discard := fun h hs => Hw.stacking_fault_discard_sysok (drv_sfd h).1 hs
  copy_in := fun h hs => by
    obtain ⟨rfl, _⟩ := hc.copy_in (rs := rs0) h
    exact hs
  copy_out := fun h hs => by
    obtain ⟨rfl, _⟩ := hc.copy_out (rs := rs0) h
    exact hs

theorem mkeep_run {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'} {m m' : MA lv}
    (h : mkeep lv f hf m = ok m') : f m.1.reg m.1.leaf = ok (m'.1.reg, m'.1.leaf) := by
  unfold mkeep at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    subst e
    exact he.choose_spec
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeepw_run {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'} {m m' : MA lv} {x : U32}
    (h : mkeepw lv f hf m = ok (x, m')) : f m.1.reg m.1.leaf = ok (x, m'.1.reg, m'.1.leaf) := by
  unfold mkeepw at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    have e1 := congrArg Prod.fst e
    have e2 := congrArg Prod.snd e
    dsimp only at e1 e2
    subst e1 e2
    exact he.choose_spec
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

/-- **On the register model every method of the trait keeps the system
handlers' priorities and enables.** -/
instance archM_keeps_sys {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSys rs] :
    Keeps (archM li rs lv) (fun m => Hw.SysOk m.1.reg) where
  apply := fun h hs => apply_on_sysok (mapply_ok h).1 hs
  svc_clear_pending := fun h hs => RSys.svc_clear_pending (rs := rs)
    (mkeep_run (hf := RSpec.svc_clear_pending) h) hs
  stacking_fault_discard := fun h hs => RSys.stacking_fault_discard (rs := rs)
    (mkeep_run (hf := RSpec.stacking_fault_discard) h) hs
  copy_in := fun {_ a b c _ _} h hs => RSys.copy_in (rs := rs)
    (mkeepw_run (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in) h) hs
  copy_out := fun {_ a b c _ _} h hs => RSys.copy_out (rs := rs)
    (mkeepw_run (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out) h) hs

theorem archM_kep {rs : Rest L} [LSpec li lv] [RSpec rs lv] (m m' : MA lv)
    (h : (archM li rs lv).apply m arch.cm4.entry.Action.KernelExceptionPriorities = ok m') :
    Hw.SysOk m'.1.reg :=
  apply_on_kep (mapply_ok h).1

/-- **After a boot that passed and any sequence of core returns on the
register model, the system handlers have the Kernel's priority and the
three fault handlers are enabled** (A3 for the system handlers, A8),
given that the hardware's own steps between the returns keep the four
registers. -/
theorem sys_handlers_reg {rs : Rest L} [LSpec li lv] [RSpec rs lv] [RSys rs]
    {Q : U32 → U32 → Prop} {E : MA lv → MA lv → Prop}
    (hE : ∀ a b, E a b → Hw.SysOk a.1.reg → Hw.SysOk b.1.reg)
    {k k' : K} {hw hw0 hw' : MA lv} {s s' : arch.cm4.plan.ArchState}
    (hboot : arch.cm4.entry.boot_core ki (archM li rs lv) ti k hw tables s = ok (true, k', hw0, s'))
    (h : HwRun ki (archM li rs lv) ti tables Q E hw0 hw') : Hw.SysOk hw'.1.reg :=
  boot_then_run (P := fun m : MA lv => Hw.SysOk m.1.reg) archM_kep hE hboot h

end P18
