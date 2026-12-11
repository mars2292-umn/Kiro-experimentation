import Sched.Witnesses
import Sched.ArchHwSvcCheck
import Sched.SvcCall
import Sched.World
open Aeneas Aeneas.Std Result

/-! # More witnesses of the hypothesis structures (2026-12-10)

Closed witnesses of four structures that `docs/proof_witnesses.toml`
listed as open:

- `KInitT`, of the linked Kernel: `Bound::init` returns once `validate`
  accepted the tables (`bound_kinit_nh`), the ghost history's constructor
  returning being proven since 2026-11-20 (`nohist`);
- `HwDiscardT`, of the register model's machine: the discard of a pending
  stacking fault returns, which `HwT` lists since 2026-12-03;
- `R`, the refinement relation between the Armv7-M machine and the stub
  model: of a machine state in Handler mode with every register zero and
  FPCCR.ASPEN set, and its reading (`r_mOf`);
- `World`, the agreement of the main stack with the level records: of a
  level table with no active level and no register record on the stack,
  which is the state the boot leaves.

The witnesses on a generated configuration are in
`Tab/Qemu/Witness.lean` and `Tab/Qemu/WitnessMore.lean`. Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
variable {NT NR NL NP NS NE : Usize}

theorem witness_KInitT : ∃ ki : KO NT NR NP NL NS NE, KInitT ki BX :=
  ⟨linked default, bound_kinit_nh (linked_isboundt _) (nohist NT NR NP NL NS NE)⟩

theorem witness_HwDiscardT : HwDiscardT (archM leavesLV (restId LV) id) :=
  ⟨fun hw => HwT.stacking_fault_discard hw⟩

/-- A level record that is not active. -/
def recW : arch.cm4.plan.LevelRecord := { (default : arch.cm4.plan.LevelRecord) with active := false }

theorem recW_active : recW.active = false := rfl

/-- A level table with no active level. -/
def lvW : LA := Array.repeat 8#usize recW

theorem witness_World : World lvW (fun _ => 0) 0 [] false where
  frames := trivial
  desc := List.Pairwise.nil
  act := fun l => by
    simp only [List.map_nil, List.not_mem_nil, iff_false]
    show ¬ ((decide (l < 8) && (lvW.val[l]!).active) = true)
    by_cases hl : l < 8
    · have e : lvW.val[l]! = recW := repeat_get 8#usize recW l (by scalar_tac)
      rw [e, recW_active]; simp
    · simp [hl]
  ok := trivial
  tp := fun h => absurd rfl h

end P18

namespace Stub
open Arm

/-- A machine state in Handler mode with every register zero, an empty
memory, no fault active, no lazy state preservation pending and
FPCCR.ASPEN set. -/
def stW : Arm.St :=
  { r := fun _ => 0#32, sp := 0#32, lr := 0#32, pc := 0#32, psp := 0#32, n := false, z := false,
    c := false, v := false, it := 0#8, primask := false, faultmask := false, control := 0#32,
    ipsr := 0#32, s := fun _ => 0#32, fpscr := 0#32, mem := fun _ => 0#8, hfnmi := false,
    lspact := false, aspen := true }

theorem witness_R : R 0 (fun _ => 0) stW (mOf stW) :=
  r_mOf stW (by decide) rfl rfl rfl (by decide)

end Stub
