import Sched.LinkedKernel
import Sched.EntryRun
import Sched.ApplyPend
import Sched.HwTotal
import Sched.NeverDisabled
import Sched.RestHw
import Sched.GhostTotal
import Sched.LastResortShell
open Aeneas Aeneas.Std Result

/-! # Witnesses of the hypothesis structures (2026-12-03)

A theorem that takes a structure or a class as a hypothesis says nothing
if nothing satisfies the hypothesis. Each theorem `witness_X` here is a
closed statement, with no hypothesis of its own, that the structure `X`
holds of a real object:

- of **the linked Kernel** (`linked`, `Sched/LinkedKernel.lean`: the
  extracted methods of `impl KernelOps for Bound`): `IsBoundT`, `IsBound`,
  `IsBoundBoot`, `QBound`, `KSpecD`, `KSpec`, `KBoot`, `KBp`, `KOpsT`,
  and `IsLast` of the extracted handler of last resort. The interface has
  methods the translation does not cover; `linked` takes those from any
  value of the interface's type, and one exists (`Inhabited`, derived);
- of **the register model's machine** over the leaves `leavesLV` and the
  identity rest `restId` (`Sched/ApplyHw.lean`, `Sched/ApplyPend.lean`:
  the compiled `apply_on` on the register file of `Hw/Model.lean`):
  `LSpec`, `RSpec`, `RSpecP`, `HSpec`, `HSpec2`, `PSpec`, `LeavesT`,
  `RestT`, `HwT`, `CopyLeaf`, `RSpecC`, `RSpecPC`, `RSys`, `Keeps`;
- `GhostT`, of the ghost constructors as compiled.

The witnesses of the table hypotheses are of a generated configuration
(`Tab/Qemu/Witness.lean`), those of the hardware library in
`Hw/Witnesses.lean`. `docs/proof_witnesses.toml` lists every hypothesis
structure with its witness, or the reason it has none; `cargo xtask
check` fails on a structure that is in neither state. Handwritten; no
`sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
variable {NT NR NL NP NS NE : Usize}

deriving instance Inhabited for arch.bound.KernelOps

abbrev KO (NT NR NP NL NS NE : Usize) := arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)

theorem witness_IsBoundT : ∃ ki : KO NT NR NP NL NS NE, IsBoundT ki := ⟨linked default, linked_isboundt _⟩
theorem witness_IsBound : ∃ ki : KO NT NR NP NL NS NE, IsBound ki := ⟨linked default, linked_isbound _⟩
theorem witness_IsBoundBoot : ∃ ki : KO NT NR NP NL NS NE, IsBoundBoot ki := ⟨linked default, linked_isboundboot _⟩
theorem witness_QBound : ∃ ki : KO NT NR NP NL NS NE, QBound ki := ⟨linked default, isboundt_qbound (linked_isboundt _)⟩
theorem witness_KSpecD : ∃ ki : KO NT NR NP NL NS NE, KSpecD ki kvB okB := ⟨linked default, linked_kspecd _⟩
theorem witness_KSpec : ∃ ki : KO NT NR NP NL NS NE, KSpec ki kvB okB := ⟨linked default, linked_kspec _⟩
theorem witness_KBoot : ∃ ki : KO NT NR NP NL NS NE, KBoot ki kvB okB := ⟨linked default, linked_kboot _⟩
theorem witness_KBp : ∃ ki : KO NT NR NP NL NS NE, KBp ki bpB := ⟨linked default, linked_kbp _⟩
theorem witness_KOpsT : ∃ ki : KO NT NR NP NL NS NE, KOpsT ki BX NT.val NP.val := ⟨linked default, bound_kopst (linked_isboundt _)⟩

theorem witness_GhostT : GhostT := ghostT
theorem witness_LSpec : LSpec leavesLV id := leavesLV_spec
theorem witness_RSpec : RSpec (restId LV) id := restId_spec
theorem witness_RSpecP : RSpecP (restId LV) := restId_specP
theorem witness_HSpec : HSpec (archP leavesLV (restId LV) id) (hvP (lv := id)) := inferInstance
theorem witness_HSpec2 : ∃ h2, HSpec2 (archP leavesLV (restId LV) id) h2 := ⟨_, archP_hspec2⟩
theorem witness_PSpec : PSpec (archP leavesLV (restId LV) id) (pvP (lv := id)) := inferInstance

instance leavesLV_t : LeavesT leavesLV := by
  constructor <;> intros <;> simp only [leavesLV, WP.spec_ok]
theorem witness_LeavesT : LeavesT leavesLV := leavesLV_t
instance restId_t : RestT (restId LV) := by
  constructor <;> intros <;> simp only [restId, WP.spec_ok]
theorem witness_RestT : RestT (restId LV) := restId_t
theorem witness_HwT : HwT (archM leavesLV (restId LV) id) := inferInstance
theorem witness_CopyLeaf : CopyLeaf leavesLV (restId LV) := by
  constructor <;> intro r l a b c x r' l' h <;> (have e := Hw.ok_inj h; simp only [Prod.mk.injEq] at e; obtain ⟨_, rfl, rfl⟩ := e; exact ⟨rfl, rfl⟩)
theorem witness_RSpecC : RSpecC (restId LV) id := copy_leaf_rspecc witness_CopyLeaf
theorem witness_RSpecPC : RSpecPC (restId LV) := copy_leaf_rspecpc (li := leavesLV) witness_CopyLeaf
instance restId_sys : RSys (restId LV) where
  svc_clear_pending := fun h hs => by
    have e := Hw.ok_inj h; simp only [restId, Prod.mk.injEq] at e; exact e.1 ▸ hs
  stacking_fault_discard := fun h hs => by
    have e := Hw.ok_inj h; simp only [restId, Prod.mk.injEq] at e; exact e.1 ▸ hs
  copy_in := fun h hs => by
    have e := Hw.ok_inj h; simp only [restId, Prod.mk.injEq] at e; exact e.2.1 ▸ hs
  copy_out := fun h hs => by
    have e := Hw.ok_inj h; simp only [restId, Prod.mk.injEq] at e; exact e.2.1 ▸ hs
theorem witness_RSys : RSys (restId LV) := restId_sys
theorem witness_Keeps :
    Keeps (archM leavesLV (restId LV) id) (fun m => Hw.SysOk m.1.reg) := inferInstance

deriving instance Inhabited for arch.cm4.LastResort
theorem witness_IsLast :
    ∃ li : arch.cm4.LastResort (arch.bound.Bound NT NR NP NL NS NE), IsLast li :=
  ⟨{ (default : arch.cm4.LastResort (arch.bound.Bound NT NR NP NL NS NE)) with
      kernel_fault := arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelLast.last_resort }, ⟨rfl⟩⟩

end P18
