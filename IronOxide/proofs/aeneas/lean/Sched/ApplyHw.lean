import Sched.ArchHwBootRet
import Sched.ApplyOn
import Hw.Lines
open Aeneas Aeneas.Std Result

/-! # The hardware trait's contract on the register model (2026-11-27)

The statements about what the entry cores write to the hardware
(`Sched/ArchHw.lean` and the files after it) are over any implementation
of `KernelArch` that meets the trait's contract: an action steps the
hardware model (`HSpec`, `HSpec2`). The register drivers are proven on a
register file (`Hw/Model.lean`, `Hw/Lines.lean`). Until this date the two
were joined by reading: `Cm4Hw::apply`, the Target's `match` from an
action to a driver, was inside a trusted body and in no translation.

Since this date that `match` is `apply::apply_on`, a function of a
register file and of the operations that are not register drivers (the
trait `Leaves`), translated in `Sched/ApplyOn.lean`. This file proves the
contract of it:

- `LSpec`: what is asked of an implementation of `Leaves`, for the two
  values these statements read off it (`LV`: BASEPRI and PRIMASK): `msr
  BASEPRI` sets the first, `cpsid i` and `cpsie i` the second, and no
  other operation changes either. On the Target each is one instruction
  or one function of the Kernel_Unsafe_Module; this is their contract and
  is not proven (hardware).
- `apply_on_agree`: **one action on the register model keeps the hardware
  model in agreement with the hardware** (`Agree`): the model's BASEPRI
  and PRIMASK are the leaves', and for every exception number that names
  an interrupt line the model's enable bit is the line's bit of the
  register file and the model's priority, where it has one, is the line's
  priority byte. For the lines this is the drivers' theorems; for the
  other drivers, that they write no register of a line.
- `archM`: the hardware as the Kernel has it, as an implementation of
  `KernelArch`: the register file, the leaves, and the model the Kernel's
  actions have stepped (ghost in the Rust source), kept in agreement.
  Its `apply` is the compiled `apply_on` on the register model.
  `archM_hspec`, `archM_hspec2`: **it meets the trait's contract.**
- `apply_core_a1_reg`, `boot_core_vectors_reg`: two of the statements
  proven over the contract, read off the registers: after the last steps
  of an entry the BASEPRI the leaves hold is the value the Kernel's state
  calls for, and after a boot that passes its checks every bound
  interrupt line's enable bit and priority byte in the register file are
  as its binding says. Any other statement over `HSpec` or `HSpec2`
  transfers the same way (`ma_basepri`, `ma_primask`, `ma_enabled`,
  `ma_prio`).

Taken as given, and said here: `LSpec`; that the trait's other methods
keep those values and the lines (`RSpec`: on the Target the clearing of a
pending supervisor call, the discard of a stacking fault and the two
copies are trusted functions that write SHCSR, CFSR and RAM; the four
readings return a value and no state); that the memory-mapped registers
behave as the register file (`Hw.RegFile.write`: HW-05); that the model
agrees with the hardware when the Kernel starts (the model's first value
is not constrained: it can be taken from the hardware). The model's
record of an action on a number that names no line says nothing of the
hardware (`Hw.not_a_line`), nor does its floating-point access flag: the
Target keeps the coprocessor enabled (`hw::fpu_set_access` writes
nothing), and the flag is the Link_Checker's. Whether the watchdog has
been fed and whether PRIMASK has been cleared are histories, which only
the model holds. Handwritten; no `sorry`.

Since 2026-12-02 (`Sched/RestHw.lean`): `RSpec`'s clauses for the clearing
of a pending supervisor call and the discard of a stacking fault are
theorems of the compiled register drivers; the copies' clauses follow
from `LSpec` given their shape; and a model in agreement exists for every
hardware state. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {L : Type}

/-- What these statements read off the operations that are not register
drivers: BASEPRI and PRIMASK. -/
structure LV where
  basepri : Nat
  primask : Bool

/-- The contract of `Leaves` for those two values. -/
class LSpec (li : arch.cm4.apply.Leaves L) (lv : L → LV) : Prop where
  write_basepri : ∀ {l v l'}, li.write_basepri l v = ok l' →
    lv l' = { lv l with basepri := v.val }
  primask_set : ∀ {l l'}, li.primask_set l = ok l' → lv l' = { lv l with primask := true }
  primask_clear : ∀ {l l'}, li.primask_clear l = ok l' → lv l' = { lv l with primask := false }
  barrier : ∀ {l l'}, li.barrier l = ok l' → lv l' = lv l
  timebase_arm : ∀ {l a l'}, li.timebase_arm l a = ok l' → lv l' = lv l
  timebase_rearm : ∀ {l a l'}, li.timebase_rearm l a = ok l' → lv l' = lv l
  timebase_cancel : ∀ {l l'}, li.timebase_cancel l = ok l' → lv l' = lv l
  timebase_ack : ∀ {l l'}, li.timebase_ack l = ok l' → lv l' = lv l
  timebase_init : ∀ {l l'}, li.timebase_init l = ok l' → lv l' = lv l
  mpu_load : ∀ {l v l'}, li.mpu_load l v = ok l' → lv l' = lv l
  fpu_set_access : ∀ {l b l'}, li.fpu_set_access l b = ok l' → lv l' = lv l
  write_frame : ∀ {l a b l'}, li.write_frame l a b = ok l' → lv l' = lv l
  clear_fault_status : ∀ {l l'}, li.clear_fault_status l = ok l' → lv l' = lv l
  dma_program : ∀ {l a b c d l'}, li.dma_program l a b c d = ok l' → lv l' = lv l
  dma_stop : ∀ {l a l'}, li.dma_stop l a = ok l' → lv l' = lv l
  dma_list_off : ∀ {l a l'}, li.dma_list_off l a = ok l' → lv l' = lv l
  dma_write : ∀ {l a b l'}, li.dma_write l a b = ok l' → lv l' = lv l
  ppi_disable_all : ∀ {l l'}, li.ppi_disable_all l = ok l' → lv l' = lv l
  partition_reinit : ∀ {l p l'}, li.partition_reinit l p = ok l' → lv l' = lv l
  watchdog_start : ∀ {l a l'}, li.watchdog_start l a = ok l' → lv l' = lv l
  watchdog_feed : ∀ {l l'}, li.watchdog_feed l = ok l' → lv l' = lv l
  copy_words : ∀ {l a b c l'}, li.copy_words l a b c = ok l' → lv l' = lv l
  trace : ∀ {l a b l'}, li.trace l a b = ok l' → lv l' = lv l

variable {li : arch.cm4.apply.Leaves L} {lv : L → LV}

/-- The hardware model agrees with the hardware: BASEPRI and PRIMASK are
the leaves', and for a number that names an interrupt line the enable bit
is the register file's and the priority, where the model has one, is the
line's priority byte. -/
def Agree (lv : L → LV) (r : Hw.RegFile) (l : L) (g : HV) (g2 : HV2) : Prop :=
  (lv l).basepri = g.basepri ∧ (lv l).primask = g.primask ∧
  ∀ x, Hw.IsLine x → Hw.lineEn r x = g2.enabled x ∧
    ∀ p, g2.prio x = some p → (Hw.linePrio r x).val = p

/-- A step that changes none of what `Agree` reads. -/
theorem Agree.keep {r r' : Hw.RegFile} {l l' : L} {g g' : HV} {g2 g2' : HV2}
    (ha : Agree lv r l g g2) (hl : lv l' = lv l) (hb : g'.basepri = g.basepri)
    (hp : g'.primask = g.primask) (he : g2'.enabled = g2.enabled) (hpr : g2'.prio = g2.prio)
    (hr : ∀ x, Hw.lineEn r' x = Hw.lineEn r x ∧ Hw.linePrio r' x = Hw.linePrio r x) :
    Agree lv r' l' g' g2' := by
  obtain ⟨a1, a2, a3⟩ := ha
  refine ⟨by rw [hl, hb]; exact a1, by rw [hl, hp]; exact a2, fun x hx => ?_⟩
  rw [(hr x).1, (hr x).2, he, hpr]
  exact a3 x hx

theorem same_lines (r : Hw.RegFile) :
    ∀ x, Hw.lineEn r x = Hw.lineEn r x ∧ Hw.linePrio r x = Hw.linePrio r x :=
  fun _ => ⟨rfl, rfl⟩

/-- A driver that writes plain registers only. -/
theorem mem_lines {r r' : Hw.RegFile} {m : Nat → U32} (h : (ok { r with mem := m } : Result _) = ok r') :
    ∀ x, Hw.lineEn r' x = Hw.lineEn r x ∧ Hw.linePrio r' x = Hw.linePrio r x := by
  have e := Hw.ok_inj h
  subst e
  exact fun _ => ⟨rfl, rfl⟩

theorem pair_ok {α β} {a a' : α} {b b' : β} (h : (ok (a, b) : Result (α × β)) = ok (a', b')) :
    a = a' ∧ b = b' := by
  have e := Hw.ok_inj h
  exact ⟨congrArg Prod.fst e, congrArg Prod.snd e⟩

set_option maxHeartbeats 4000000 in
/-- **One action on the register model keeps the hardware model in
agreement with the hardware.** -/
theorem apply_on_agree [LSpec li lv] {r r' : Hw.RegFile} {l l' : L}
    {act : arch.cm4.entry.Action} {g : HV} {g2 : HV2}
    (h : arch.cm4.apply.apply_on Hw.model li r l act = ok (r', l'))
    (ha : Agree lv r l g g2) : Agree lv r' l' (hstep g act) (hstep2 g2 act) := by
  cases act
  case SetBasepri v =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    exact ⟨by rw [LSpec.write_basepri (lv := lv) h1]; rfl,
      by rw [LSpec.write_basepri (lv := lv) h1]; exact a2, a3⟩
  case PrimaskSet =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    exact ⟨by rw [LSpec.primask_set (lv := lv) h1]; exact a1,
      by rw [LSpec.primask_set (lv := lv) h1]; rfl, a3⟩
  case PrimaskClear =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    exact ⟨by rw [LSpec.primask_clear (lv := lv) h1]; exact a1,
      by rw [LSpec.primask_clear (lv := lv) h1]; rfl, a3⟩
  case Enable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    refine ⟨a1, a2, fun x hx => ?_⟩
    by_cases hn : Hw.IsLine n.val
    · obtain ⟨e1, e2⟩ := Hw.enable_lines h1 hn x hx
      rw [e1, e2]
      refine ⟨?_, (a3 x hx).2⟩
      simp only [hstep2]
      split
      · rfl
      · exact (a3 x hx).1
    · have e := (Hw.not_a_line (p := 0#u8) hn).1 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      refine ⟨?_, (a3 x hx).2⟩
      simp only [hstep2, hne, ite_false]
      exact (a3 x hx).1
  case Disable n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    refine ⟨a1, a2, fun x hx => ?_⟩
    by_cases hn : Hw.IsLine n.val
    · obtain ⟨e1, e2⟩ := Hw.disable_lines h1 hn x hx
      rw [e1, e2]
      refine ⟨?_, (a3 x hx).2⟩
      simp only [hstep2]
      split
      · rfl
      · exact (a3 x hx).1
    · have e := (Hw.not_a_line (p := 0#u8) hn).2.1 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      refine ⟨?_, (a3 x hx).2⟩
      simp only [hstep2, hne, ite_false]
      exact (a3 x hx).1
  case SetPriority n v =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    obtain ⟨a1, a2, a3⟩ := ha
    refine ⟨a1, a2, fun x hx => ?_⟩
    by_cases hn : Hw.IsLine n.val
    · obtain ⟨e1, e2⟩ := Hw.set_priority_lines h1 hn x hx
      rw [e1, e2]
      refine ⟨(a3 x hx).1, fun p hp => ?_⟩
      simp only [hstep2] at hp
      split at hp
      · rename_i hxn
        rw [if_pos hxn]
        exact Option.some.inj hp
      · rename_i hxn
        rw [if_neg hxn]
        exact (a3 x hx).2 p hp
    · have e := (Hw.not_a_line hn).2.2 h1
      subst e
      have hne : x ≠ n.val := fun e => hn (e ▸ hx)
      refine ⟨(a3 x hx).1, fun p hp => ?_⟩
      simp only [hstep2, hne, ite_false] at hp
      exact (a3 x hx).2 p hp
  case Pend n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (Hw.set_pending_lines h1)
  case ClearPending n =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (Hw.clear_pending_lines h1)
  case DwtEnable =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.dwt_enable_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (mem_lines h1)
  case PrigroupAllPreempt =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_prigroup_all_preempt_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (mem_lines h1)
  case Nonbasethrdena on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_nonbasethrdena_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (mem_lines h1)
  case Disdefwbuf on =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_disdefwbuf_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (mem_lines h1)
  case KernelExceptionPriorities =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.set_kernel_exception_priorities_spec] at h
    obtain ⟨r1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep rfl rfl rfl rfl rfl (mem_lines h1)
  case FpuEager fz =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.fpu_configure_eager_spec] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (LSpec.barrier (lv := lv) hl1) rfl rfl rfl rfl (mem_lines h1)
  case MpuEnableBackground =>
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok, Hw.mpu_enable_background_spec] at h
    obtain ⟨r1, h1, l1, hl1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    exact ha.keep (LSpec.barrier (lv := lv) hl1) rfl rfl rfl rfl (mem_lines h1)
  all_goals
    simp only [arch.cm4.apply.apply_on, Hw.bind_eq_ok] at h
    obtain ⟨l1, h1, h⟩ := h
    obtain ⟨rfl, rfl⟩ := pair_ok h
    refine ha.keep ?_ rfl rfl rfl rfl (same_lines _)
    first
      | exact LSpec.timebase_arm (lv := lv) h1
      | exact LSpec.timebase_rearm (lv := lv) h1
      | exact LSpec.timebase_cancel (lv := lv) h1
      | exact LSpec.timebase_ack (lv := lv) h1
      | exact LSpec.timebase_init (lv := lv) h1
      | exact LSpec.mpu_load (lv := lv) h1
      | exact LSpec.fpu_set_access (lv := lv) h1
      | exact LSpec.write_frame (lv := lv) h1
      | exact LSpec.clear_fault_status (lv := lv) h1
      | exact LSpec.dma_program (lv := lv) h1
      | exact LSpec.dma_stop (lv := lv) h1
      | exact LSpec.dma_list_off (lv := lv) h1
      | exact LSpec.dma_write (lv := lv) h1
      | exact LSpec.ppi_disable_all (lv := lv) h1
      | exact LSpec.partition_reinit (lv := lv) h1
      | exact LSpec.watchdog_start (lv := lv) h1
      | exact LSpec.watchdog_feed (lv := lv) h1
      | exact LSpec.copy_words (lv := lv) h1
      | exact LSpec.trace (lv := lv) h1

/-! ## The hardware as an implementation of `KernelArch` -/

/-- The trait's methods that are not `apply`, on the register file and the
leaves. On the Target they are trusted functions of the
Kernel_Unsafe_Module. -/
structure Rest (L : Type) where
  svc_clear_pending : Hw.RegFile → L → Result (Hw.RegFile × L)
  stacking_fault_discard : Hw.RegFile → L → Result (Hw.RegFile × L)
  copy_in : Hw.RegFile → L → U32 → U32 → U32 → Result (U32 × Hw.RegFile × L)
  copy_out : Hw.RegFile → L → U32 → U32 → U32 → Result (U32 × Hw.RegFile × L)
  now : Hw.RegFile → L → Result U64
  cycles : Hw.RegFile → L → Result U32
  boot_checks : Hw.RegFile → L → arch.cm4.plan.BootExpect → Result U32
  boot_info : Hw.RegFile → L → Result U32

/-- From `(r, l)` to `(r', l')` the leaves' two values and every line's
enable bit and priority are as they were. -/
def KeptHw (lv : L → LV) (r : Hw.RegFile) (l : L) (r' : Hw.RegFile) (l' : L) : Prop :=
  lv l' = lv l ∧ ∀ x, Hw.lineEn r' x = Hw.lineEn r x ∧ Hw.linePrio r' x = Hw.linePrio r x

/-- What is asked of those methods: the four that return the hardware
keep BASEPRI, PRIMASK and the lines. -/
class RSpec (rs : Rest L) (lv : L → LV) : Prop where
  svc_clear_pending : ∀ {r l r' l'}, rs.svc_clear_pending r l = ok (r', l') → KeptHw lv r l r' l'
  stacking_fault_discard : ∀ {r l r' l'}, rs.stacking_fault_discard r l = ok (r', l') →
    KeptHw lv r l r' l'
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') → KeptHw lv r l r' l'
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') → KeptHw lv r l r' l'

theorem Agree.kept {r r' : Hw.RegFile} {l l' : L} {g : HV} {g2 : HV2}
    (ha : Agree lv r l g g2) (hk : KeptHw lv r l r' l') : Agree lv r' l' g g2 :=
  ha.keep hk.1 rfl rfl rfl rfl hk.2

/-- The register file, the leaves, and the model the Kernel's actions have
stepped. -/
structure Mach (L : Type) where
  reg : Hw.RegFile
  leaf : L
  g : HV
  g2 : HV2

/-- The hardware with its model in agreement. -/
def MA (lv : L → LV) : Type := { m : Mach L // Agree lv m.reg m.leaf m.g m.g2 }

/-- `apply`: the compiled `apply_on` on the register model; the model
takes the action's step. (`Result` has no pattern matching: where
`apply_on` returns, the result is rebuilt with the proof of agreement;
where it does not, the bind returns its failure.) -/
noncomputable def mapply (li : arch.cm4.apply.Leaves L) (lv : L → LV) [LSpec li lv] (m : MA lv)
    (act : arch.cm4.entry.Action) : Result (MA lv) :=
  open Classical in
  if h : ∃ p, arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act = ok p then
    ok ⟨⟨h.choose.1, h.choose.2, hstep m.1.g act, hstep2 m.1.g2 act⟩,
      apply_on_agree h.choose_spec m.2⟩
  else Std.bind (arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act) (fun _ => fail .panic)

/-- A method that returns the hardware. -/
noncomputable def mkeep (lv : L → LV) (f : Hw.RegFile → L → Result (Hw.RegFile × L))
    (hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l') (m : MA lv) : Result (MA lv) :=
  open Classical in
  if h : ∃ p, f m.1.reg m.1.leaf = ok p then
    ok ⟨⟨h.choose.1, h.choose.2, m.1.g, m.1.g2⟩, m.2.kept (hf h.choose_spec)⟩
  else Std.bind (f m.1.reg m.1.leaf) (fun _ => fail .panic)

/-- A method that returns a word and the hardware. -/
noncomputable def mkeepw (lv : L → LV) (f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L))
    (hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l') (m : MA lv) :
    Result (U32 × MA lv) :=
  open Classical in
  if h : ∃ p, f m.1.reg m.1.leaf = ok p then
    ok (h.choose.1, ⟨⟨h.choose.2.1, h.choose.2.2, m.1.g, m.1.g2⟩, m.2.kept (hf h.choose_spec)⟩)
  else Std.bind (f m.1.reg m.1.leaf) (fun _ => fail .panic)

/-- **The hardware as the Kernel has it**, as an implementation of
`KernelArch`. -/
noncomputable def archM (li : arch.cm4.apply.Leaves L) (rs : Rest L) (lv : L → LV) [LSpec li lv] [RSpec rs lv] :
    arch.cm4.entry.KernelArch (MA lv) where
  apply := mapply li lv
  svc_clear_pending := mkeep lv rs.svc_clear_pending RSpec.svc_clear_pending
  stacking_fault_discard := mkeep lv rs.stacking_fault_discard RSpec.stacking_fault_discard
  copy_in := fun m a b c => mkeepw lv (fun r l => rs.copy_in r l a b c) RSpec.copy_in m
  copy_out := fun m a b c => mkeepw lv (fun r l => rs.copy_out r l a b c) RSpec.copy_out m
  now := fun m => rs.now m.1.reg m.1.leaf
  cycles := fun m => rs.cycles m.1.reg m.1.leaf
  boot_checks := fun m e => rs.boot_checks m.1.reg m.1.leaf e
  boot_info := fun m => rs.boot_info m.1.reg m.1.leaf

theorem mapply_ok [LSpec li lv] {m m' : MA lv} {act : arch.cm4.entry.Action}
    (h : mapply li lv m act = ok m') :
    arch.cm4.apply.apply_on Hw.model li m.1.reg m.1.leaf act = ok (m'.1.reg, m'.1.leaf) ∧
    m'.1.g = hstep m.1.g act ∧ m'.1.g2 = hstep2 m.1.g2 act := by
  unfold mapply at h
  split at h
  · rename_i he
    have e := Hw.ok_inj h
    subst e
    exact ⟨he.choose_spec, rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeep_ok {f : Hw.RegFile → L → Result (Hw.RegFile × L)}
    {hf : ∀ {r l r' l'}, f r l = ok (r', l') → KeptHw lv r l r' l'} {m m' : MA lv}
    (h : mkeep lv f hf m = ok m') : m'.1.g = m.1.g ∧ m'.1.g2 = m.1.g2 := by
  unfold mkeep at h
  split at h
  · have e := Hw.ok_inj h
    subst e
    exact ⟨rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

theorem mkeepw_ok {f : Hw.RegFile → L → Result (U32 × Hw.RegFile × L)}
    {hf : ∀ {r l x r' l'}, f r l = ok (x, r', l') → KeptHw lv r l r' l'} {m m' : MA lv} {x : U32}
    (h : mkeepw lv f hf m = ok (x, m')) : m'.1.g = m.1.g ∧ m'.1.g2 = m.1.g2 := by
  unfold mkeepw at h
  split at h
  · have e := congrArg Prod.snd (Hw.ok_inj h)
    dsimp only at e
    subst e
    exact ⟨rfl, rfl⟩
  · simp only [Hw.bind_eq_ok] at h
    obtain ⟨_, _, h⟩ := h
    simp at h

/-- The model of the hardware (`hw()` in the Rust source). -/
def hvM (m : MA lv) : HV := m.1.g
def hv2M (m : MA lv) : HV2 := m.1.g2

/-- **The hardware meets the trait's contract** for BASEPRI, PRIMASK and
the two histories. -/
instance archM_hspec {rs : Rest L} [LSpec li lv] [RSpec rs lv] :
    HSpec (archM li rs lv) (hvM (lv := lv)) where
  apply := fun h => (mapply_ok h).2.1
  svc_clear_pending := fun h => (mkeep_ok (hf := RSpec.svc_clear_pending) h).1
  stacking_fault_discard := fun h => (mkeep_ok (hf := RSpec.stacking_fault_discard) h).1
  copy_in := fun {_ a b c _ _} h =>
    (mkeepw_ok (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in) h).1
  copy_out := fun {_ a b c _ _} h =>
    (mkeepw_ok (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out) h).1

/-- **The hardware meets the trait's contract** for the lines and the
floating-point access. -/
instance archM_hspec2 {rs : Rest L} [LSpec li lv] [RSpec rs lv] :
    HSpec2 (archM li rs lv) (hv2M (lv := lv)) where
  apply := fun h => (mapply_ok h).2.2
  svc_clear_pending := fun h => (mkeep_ok (hf := RSpec.svc_clear_pending) h).2
  stacking_fault_discard := fun h => (mkeep_ok (hf := RSpec.stacking_fault_discard) h).2
  copy_in := fun {_ a b c _ _} h =>
    (mkeepw_ok (f := fun r l => rs.copy_in r l a b c) (hf := RSpec.copy_in) h).2
  copy_out := fun {_ a b c _ _} h =>
    (mkeepw_ok (f := fun r l => rs.copy_out r l a b c) (hf := RSpec.copy_out) h).2

/-! ## The model's values on the hardware -/

/-- BASEPRI as the leaves hold it is the model's. -/
theorem ma_basepri (m : MA lv) : (lv m.1.leaf).basepri = (hvM m).basepri := m.2.1

/-- PRIMASK as the leaves hold it is the model's. -/
theorem ma_primask (m : MA lv) : (lv m.1.leaf).primask = (hvM m).primask := m.2.2.1

/-- A line's enable bit in the register file is the model's. -/
theorem ma_enabled (m : MA lv) {x : Nat} (hx : Hw.IsLine x) :
    Hw.lineEn m.1.reg x = (hv2M m).enabled x := (m.2.2.2 x hx).1

/-- A line's priority byte in the register file is the model's, where the
model has one. -/
theorem ma_prio (m : MA lv) {x p : Nat} (hx : Hw.IsLine x) (hp : (hv2M m).prio x = some p) :
    (Hw.linePrio m.1.reg x).val = p := (m.2.2.2 x hx).2 p hp

variable {K T : Type} {ki : arch.bound.KernelOps K} {ti : arch.cm4.entry.Tables T}

/-- **A1 after the last steps of an entry, on the hardware**: unless the
Kernel is in its safe state, the BASEPRI the leaves hold is the value the
state `apply_core` returns calls for; in the safe state it is 0. -/
theorem apply_core_a1_reg {rs : Rest L} [LSpec li lv] [RSpec rs lv] {bp : K → Nat} [KBp ki bp]
    {k k' : K} {hw hw' : MA lv} {tables : T} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki (archM li rs lv) ti k hw tables s = ok (safe, k', hw', s')) :
    (safe = false → (lv hw'.1.leaf).basepri = bp k') ∧
    (safe = true → (lv hw'.1.leaf).basepri = 0) := by
  rw [ma_basepri]
  exact apply_core_a1 (hv := hvM (lv := lv)) h

/-- Line `v` of the register file is as its binding says. -/
def VecReg (ki : arch.bound.KernelOps K) (k : K) (r : Hw.RegFile) (v : Nat) :
    arch.cm4.entry.Binding → Prop
  | .Dispatch t => ∀ ji i, ki.job_info k t = ok ji → arch.bound.encode_level ji.priority = ok i →
      (Hw.linePrio r v).val = i.val ∧ Hw.lineEn r v = true
  | .Unbound => Hw.lineEn r v = false
  | _ => ∀ i, arch.bound.encode_level 0#u8 = ok i →
      (Hw.linePrio r v).val = i.val ∧ Hw.lineEn r v = true

theorem vec_reg (m : MA lv) {k : K} {v : Nat} {b : arch.cm4.entry.Binding} (hx : Hw.IsLine v)
    (h : VecOk ki k (hv2M m) v b) : VecReg ki k m.1.reg v b := by
  cases b <;> simp only [VecOk, VecReg] at h ⊢
  all_goals first
    | (rw [ma_enabled m hx]; exact h)
    | (intro ji i h1 h2
       obtain ⟨e1, e2⟩ := h ji i h1 h2
       exact ⟨ma_prio m hx e1, by rw [ma_enabled m hx]; exact e2⟩)
    | (intro i h1
       obtain ⟨e1, e2⟩ := h i h1
       exact ⟨ma_prio m hx e1, by rw [ma_enabled m hx]; exact e2⟩)

/-- **The vector lines at `boot_core`'s return, in the register file**
(A3, R19.5): after a boot that passes its checks, every exception number
from 16 up to the board's count that names a line and has a binding has
the enable bit and the priority byte its binding says. -/
theorem boot_core_vectors_reg {rs : Rest L} [LSpec li lv] [RSpec rs lv]
    {k k' : K} {hw hw' : MA lv} {tables : T} {s s' : arch.cm4.plan.ArchState} {b : Bool}
    (h : arch.cm4.entry.boot_core ki (archM li rs lv) ti k hw tables s = ok (b, k', hw', s')) :
    b = true → ∃ irqs, ti.irq_count tables = ok irqs ∧
      ∀ n : U16, 16 ≤ n.val → n.val < 16 + irqs.val → Hw.IsLine n.val →
        ∀ bd, ti.binding tables n = ok bd → VecReg ki k' hw'.1.reg n.val bd := by
  intro hb
  obtain ⟨irqs, hi, hv⟩ := boot_core_vectors (h2 := hv2M (lv := lv)) h hb
  exact ⟨irqs, hi, fun n hlo hhi hx bd hbd => vec_reg hw' hx (hv n hlo hhi bd hbd)⟩

/-! ## The two contracts can be met

An implementation of `Leaves` that holds the two values and nothing else,
and methods that return the hardware as it was: `LSpec` and `RSpec` are
not statements only a contradiction satisfies. -/

/-- Leaves that hold BASEPRI and PRIMASK and nothing else. -/
def leavesLV : arch.cm4.apply.Leaves LV where
  write_basepri := fun l v => ok { l with basepri := v.val }
  primask_set := fun l => ok { l with primask := true }
  primask_clear := fun l => ok { l with primask := false }
  barrier := fun l => ok l
  timebase_arm := fun l _ => ok l
  timebase_rearm := fun l _ => ok l
  timebase_cancel := fun l => ok l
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

instance leavesLV_spec : LSpec leavesLV id where
  write_basepri := fun h => (Hw.ok_inj h).symm
  primask_set := fun h => (Hw.ok_inj h).symm
  primask_clear := fun h => (Hw.ok_inj h).symm
  barrier := fun h => (Hw.ok_inj h).symm
  timebase_arm := fun h => (Hw.ok_inj h).symm
  timebase_rearm := fun h => (Hw.ok_inj h).symm
  timebase_cancel := fun h => (Hw.ok_inj h).symm
  timebase_ack := fun h => (Hw.ok_inj h).symm
  timebase_init := fun h => (Hw.ok_inj h).symm
  mpu_load := fun h => (Hw.ok_inj h).symm
  fpu_set_access := fun h => (Hw.ok_inj h).symm
  write_frame := fun h => (Hw.ok_inj h).symm
  clear_fault_status := fun h => (Hw.ok_inj h).symm
  dma_program := fun h => (Hw.ok_inj h).symm
  dma_stop := fun h => (Hw.ok_inj h).symm
  dma_list_off := fun h => (Hw.ok_inj h).symm
  dma_write := fun h => (Hw.ok_inj h).symm
  ppi_disable_all := fun h => (Hw.ok_inj h).symm
  partition_reinit := fun h => (Hw.ok_inj h).symm
  watchdog_start := fun h => (Hw.ok_inj h).symm
  watchdog_feed := fun h => (Hw.ok_inj h).symm
  copy_words := fun h => (Hw.ok_inj h).symm
  trace := fun h => (Hw.ok_inj h).symm

/-- Methods that return the hardware as it was. -/
def restId (L : Type) : Rest L where
  svc_clear_pending := fun r l => ok (r, l)
  stacking_fault_discard := fun r l => ok (r, l)
  copy_in := fun r l _ _ _ => ok (0#u32, r, l)
  copy_out := fun r l _ _ _ => ok (0#u32, r, l)
  now := fun _ _ => ok 0#u64
  cycles := fun _ _ => ok 0#u32
  boot_checks := fun _ _ _ => ok 0#u32
  boot_info := fun _ _ => ok 0#u32

theorem kept_of_eq {r r' : Hw.RegFile} {l l' : L} (h : (r, l) = (r', l')) : KeptHw lv r l r' l' := by
  cases h
  exact ⟨rfl, fun _ => ⟨rfl, rfl⟩⟩

instance restId_spec : RSpec (restId L) lv where
  svc_clear_pending := fun h => kept_of_eq (Hw.ok_inj h)
  stacking_fault_discard := fun h => kept_of_eq (Hw.ok_inj h)
  copy_in := fun h => kept_of_eq (congrArg Prod.snd (Hw.ok_inj h))
  copy_out := fun h => kept_of_eq (congrArg Prod.snd (Hw.ok_inj h))

/-- A hardware value exists for any register file: its model read off
it. -/
def maOf (r : Hw.RegFile) (l : L) : MA lv :=
  ⟨⟨r, l, ⟨(lv l).basepri, (lv l).primask, false, false⟩,
    ⟨false, fun x => some (Hw.linePrio r x).val, fun x => Hw.lineEn r x⟩⟩,
   rfl, rfl, fun _ _ => ⟨rfl, fun _ hp => (Option.some.inj hp)⟩⟩

end P18
