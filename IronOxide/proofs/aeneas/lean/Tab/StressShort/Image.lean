import Tab.StressShort.Proofs
import Sched.CrcImage
open Aeneas Aeneas.Std Result

/-! # `RSK_CONFIG_IMAGE` is the image of `CONFIG`: `nrf52840_stress_short` (2026-12-04)

The generated system crate holds the configuration twice: `CONFIG`, the
tables the Kernel reads, and `RSK_CONFIG_IMAGE`, their byte encoding,
which the Config_Checker decodes from the binary and compares with the
tables it expects (R26.4). The crate asserts at compile time that the one
is the encoding of the other. Here it is proven of the two constants as
rustc compiled them (`Tab/StressShort/Tables.lean`):

- `toK`: the generated tables as a value of the Kernel's own `Config`
  type (a table translation has its own copy of the type), field for
  field.
- `config_image`: **the image the Kernel hashes of `CONFIG`
  (`P18.kImage`, `Sched/CrcImage.lean`) is `RSK_CONFIG_IMAGE`, byte for
  byte.**

With `Sched/PrioJoin.lean` (`hprio_of_checked`) this meets the premise
`himg` for a Kernel whose configuration is `CONFIG` read through `toK`.
That the Kernel's configuration is that value, and that the bytes the
Config_Checker reads from the ELF file are this constant's, are outside
(the system crate's `static`s; the ELF reader). Generated from one
template for every configuration; no `sorry`. -/

namespace rsk_system

abbrev KTask := _root_.rsk_kernel.rsk_logic.logic.TaskCfg
abbrev KRes := _root_.rsk_kernel.rsk_logic.logic.ResourceCfg
abbrev KPart := _root_.rsk_kernel.rsk_logic.logic.PartitionCfg

def toKTask (t : rsk_logic.logic.TaskCfg) : KTask :=
  { priority := t.priority, partition := t.partition, kind := t.kind, offset := t.offset,
    period := t.period, deadline := t.deadline, budget := t.budget, mit_policy := t.mit_policy,
    fpu := t.fpu }

def toKRes (r : rsk_logic.logic.ResourceCfg) : KRes :=
  { ceiling := r.ceiling, partition := r.partition }

def toKPart (p : rsk_logic.logic.PartitionCfg) : KPart :=
  { level := p.level, fault_response := p.fault_response, overrun_response := p.overrun_response,
    deadline_response := p.deadline_response, mit_threshold := p.mit_threshold }

/-- The generated tables as a value of the Kernel's `Config` type. -/
def toK {a b c : Usize} (g : rsk_logic.logic.Config a b c) :
    _root_.rsk_kernel.rsk_logic.logic.Config a b c :=
  { tasks := Array.make a (g.tasks.val.map toKTask) (by rw [List.length_map]; exact g.tasks.property),
    resources := Array.make b (g.resources.val.map toKRes) (by rw [List.length_map]; exact g.resources.property),
    access := g.access,
    partitions := Array.make c (g.partitions.val.map toKPart) (by rw [List.length_map]; exact g.partitions.property),
    operating_duration := g.operating_duration,
    slot_release := g.slot_release, slot_deadline := g.slot_deadline,
    slot_budget := g.slot_budget, slot_count := g.slot_count }

/-- The Priority of a Task is the same on both sides. -/
theorem toK_priority {a b c : Usize} (g : rsk_logic.logic.Config a b c) (k : Nat) :
    P18.prio (toK g) k = match g.tasks.val[k]? with
      | some t => t.priority.val
      | none => 0 := by
  have e : (toK g).tasks.val = g.tasks.val.map toKTask := by simp [toK, Array.make]
  unfold P18.prio
  rw [e, List.getElem?_map]
  cases g.tasks.val[k]? <;> rfl

set_option maxRecDepth 100000 in
set_option maxHeartbeats 4000000 in
/-- **`RSK_CONFIG_IMAGE` is the image of `CONFIG`.** -/
theorem config_image : ∃ g, CONFIG = ok g ∧
    P18.kImage (toK g) = RSK_CONFIG_IMAGE.val.map (·.bv) := by
  have hns : UScalar.cast .U8 NS = 23#u8 := by unfold NS; scalar_tac
  unfold CONFIG
  simp only [lift, bind_ok, hns]
  refine ⟨_, rfl, ?_⟩
  decide +kernel

end rsk_system
