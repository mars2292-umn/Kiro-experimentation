import Sched.ApplyPend
import Sched.HwTotal
import Hw.Shcsr
open Aeneas Aeneas.Std Result

/-! # The trait's other methods on the register model (2026-12-02)

`Sched/ApplyHw.lean` and `Sched/ApplyPend.lean` prove the hardware
trait's contract of `apply` on the register model, and take as given what
the trait's four other methods that return the hardware do to it
(`RSpec`, `RSpecP`: they leave BASEPRI, PRIMASK and every interrupt
line's enable bit, priority and pending bit), and that a hardware model
in agreement exists when the Kernel starts. This file proves the parts of
that which are statements about code or about the definitions:

- `drvRest rs0`: the methods with `svc_clear_pending` and
  `stacking_fault_discard` the compiled register drivers on the register
  model (`Hw/Shcsr.lean`; register drivers since this date), the leaves
  untouched.
- `drv_rspec`, `drv_rspecp`: **`RSpec` and `RSpecP` hold of it, given
  only their two clauses for the copies** (`RSpecC`, `RSpecPC`). The two
  clauses for the register-writing methods are theorems now.
- `drv_restt`: the two drivers return, so `RestT`'s clauses for them
  (`Sched/HwTotal.lean`) are theorems as well.
- `copy_leaf_rspecc`, `copy_leaf_rspecpc`: the copies' clauses follow
  from `LSpec` when a copy changes the hardware only by the leaf
  `copy_words` and leaves the register file (`CopyLeaf`). That shape is
  read off `Cm4Hw::copy_in` and `copy_out` (one `copy_words`, and a read
  that returns a value); those two methods are proven in Verus and are
  in no translation.
- `agree_exists`, `agreeP_exists`: **for every state of the register
  file and the leaves there is a hardware model in agreement**, with any
  value for what only the model holds (the two histories and the
  floating-point access flag): the model's first value can be taken from
  the hardware, so agreement at the start is no assumption about the
  reset values. What the statements over the contract assume of the
  first state beyond agreement is in each statement.

Not proven, and why: the leaves (`LSpec`: one instruction or one trusted
function each); the shape `CopyLeaf` (above); that `Mmio` is the register
file (HW-05). Not joined, and why: the timer compare and the MPU view.
`apply_on` reaches the time base through the leaves `timebase_*`, which
the board chooses (TIMER0's drivers exist and are proven in
`Hw/Model.lean`, the QEMU board's time base is other code), and the MPU
load through the leaf `mpu_load`, which is volatile writes in a loop in
the Kernel_Unsafe_Module and no register driver; joining either means
passing the register file to those leaves, a change of `apply_on`'s
interface in the Kernel source, not made here. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {L : Type} {li : arch.cm4.apply.Leaves L} {lv : L → LV}

/-- The trait's other methods with the two register-writing ones the
compiled drivers on the register model. -/
def drvRest (rs0 : Rest L) : Rest L :=
  { rs0 with
    svc_clear_pending := fun r l => do
      let r' ← arch.cm4.drivers.svc_clear_pending Hw.model r
      ok (r', l)
    stacking_fault_discard := fun r l => do
      let r' ← arch.cm4.drivers.stacking_fault_discard Hw.model r
      ok (r', l) }

/-- `RSpec`'s clauses for the two copies. -/
class RSpecC (rs : Rest L) (lv : L → LV) : Prop where
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') → KeptHw lv r l r' l'
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') → KeptHw lv r l r' l'

/-- `RSpecP`'s clauses for the two copies. -/
class RSpecPC (rs : Rest L) : Prop where
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') →
    ∀ y, Hw.linePend r' y = Hw.linePend r y
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') →
    ∀ y, Hw.linePend r' y = Hw.linePend r y

theorem drv_svc {rs0 : Rest L} {r r' : Hw.RegFile} {l l' : L}
    (h : (drvRest rs0).svc_clear_pending r l = ok (r', l')) :
    arch.cm4.drivers.svc_clear_pending Hw.model r = ok r' ∧ l' = l := by
  simp only [drvRest, Hw.bind_eq_ok] at h
  obtain ⟨r1, h1, h⟩ := h
  obtain ⟨rfl, rfl⟩ := pair_ok h
  exact ⟨h1, rfl⟩

theorem drv_sfd {rs0 : Rest L} {r r' : Hw.RegFile} {l l' : L}
    (h : (drvRest rs0).stacking_fault_discard r l = ok (r', l')) :
    arch.cm4.drivers.stacking_fault_discard Hw.model r = ok r' ∧ l' = l := by
  simp only [drvRest, Hw.bind_eq_ok] at h
  obtain ⟨r1, h1, h⟩ := h
  obtain ⟨rfl, rfl⟩ := pair_ok h
  exact ⟨h1, rfl⟩

/-- **`RSpec` of the methods with the compiled drivers**, from the
copies' clauses alone. -/
theorem drv_rspec (rs0 : Rest L) [RSpecC rs0 lv] : RSpec (drvRest rs0) lv where
  svc_clear_pending := fun h => by
    obtain ⟨h1, rfl⟩ := drv_svc h
    exact ⟨rfl, fun x => ⟨(Hw.svc_clear_pending_lines h1 x).1, (Hw.svc_clear_pending_lines h1 x).2.1⟩⟩
  stacking_fault_discard := fun h => by
    obtain ⟨h1, rfl⟩ := drv_sfd h
    exact ⟨rfl, fun x =>
      ⟨(Hw.stacking_fault_discard_lines h1 x).1, (Hw.stacking_fault_discard_lines h1 x).2.1⟩⟩
  copy_in := fun h => RSpecC.copy_in (rs := rs0) h
  copy_out := fun h => RSpecC.copy_out (rs := rs0) h

/-- **`RSpecP` of the methods with the compiled drivers**, from the
copies' clauses alone. -/
theorem drv_rspecp (rs0 : Rest L) [RSpecPC rs0] : RSpecP (drvRest rs0) where
  svc_clear_pending := fun h x => by
    obtain ⟨h1, _⟩ := drv_svc h
    exact (Hw.svc_clear_pending_lines h1 x).2.2
  stacking_fault_discard := fun h x => by
    obtain ⟨h1, _⟩ := drv_sfd h
    exact (Hw.stacking_fault_discard_lines h1 x).2.2
  copy_in := fun h => RSpecPC.copy_in (rs := rs0) h
  copy_out := fun h => RSpecPC.copy_out (rs := rs0) h

/-- **The two drivers return on the register model**, so the methods
return when `rs0`'s do (`RestT`, the assumption `Sched/HwTotal.lean` puts
in the place of `HwT`: its two clauses for these methods are theorems). -/
theorem drv_restt (rs0 : Rest L) [RestT rs0] : RestT (drvRest rs0) where
  svc_clear_pending := fun r l => by
    obtain ⟨r', h, _⟩ := spec_returns (Hw.svc_clear_pending_t (ri := Hw.model) r)
    simp [drvRest, h]
  stacking_fault_discard := fun r l => by
    obtain ⟨r', h, _⟩ := spec_returns (Hw.stacking_fault_discard_t (ri := Hw.model) r)
    simp [drvRest, h]
  copy_in := RestT.copy_in (rs := rs0)
  copy_out := RestT.copy_out (rs := rs0)
  now := RestT.now (rs := rs0)
  cycles := RestT.cycles (rs := rs0)
  boot_checks := RestT.boot_checks (rs := rs0)
  boot_info := RestT.boot_info (rs := rs0)

/-- A copy changes the hardware only by the leaf `copy_words`, and leaves
the register file (read off `Cm4Hw::copy_in` and `copy_out`). -/
structure CopyLeaf (li : arch.cm4.apply.Leaves L) (rs : Rest L) : Prop where
  copy_in : ∀ {r l a b c x r' l'}, rs.copy_in r l a b c = ok (x, r', l') →
    r' = r ∧ li.copy_words l a b c = ok l'
  copy_out : ∀ {r l a b c x r' l'}, rs.copy_out r l a b c = ok (x, r', l') →
    r' = r ∧ li.copy_words l a b c = ok l'

theorem copy_leaf_rspecc [LSpec li lv] {rs : Rest L} (h : CopyLeaf li rs) : RSpecC rs lv where
  copy_in := fun hc => by
    obtain ⟨rfl, hl⟩ := h.copy_in hc
    exact ⟨LSpec.copy_words (lv := lv) hl, same_lines _⟩
  copy_out := fun hc => by
    obtain ⟨rfl, hl⟩ := h.copy_out hc
    exact ⟨LSpec.copy_words (lv := lv) hl, same_lines _⟩

theorem copy_leaf_rspecpc {rs : Rest L} (h : CopyLeaf li rs) : RSpecPC rs where
  copy_in := fun hc y => by
    obtain ⟨rfl, _⟩ := h.copy_in hc
    rfl
  copy_out := fun hc y => by
    obtain ⟨rfl, _⟩ := h.copy_out hc
    rfl

/-- **A hardware model in agreement exists for every hardware state**,
whatever is said of the two histories and the floating-point flag. -/
theorem agree_exists (lv : L → LV) (r : Hw.RegFile) (l : L) (pcl wfed fpu : Bool) :
    ∃ g g2, Agree lv r l g g2 ∧ g.pcl = pcl ∧ g.wfed = wfed ∧ g2.fpu = fpu :=
  ⟨{ basepri := (lv l).basepri, primask := (lv l).primask, pcl := pcl, wfed := wfed },
    { fpu := fpu, prio := fun x => some (Hw.linePrio r x).val, enabled := Hw.lineEn r },
    ⟨rfl, rfl, fun _ _ => ⟨rfl, fun _ hp => (Option.some.inj hp)⟩⟩, rfl, rfl, rfl⟩

/-- **A model of the pending and enable bits in agreement exists for
every register file.** -/
theorem agreeP_exists (r : Hw.RegFile) : ∃ p, AgreeP r p :=
  ⟨{ pend := Hw.linePend r, en := Hw.lineEn r }, fun _ _ => ⟨rfl, rfl⟩⟩

end P18
