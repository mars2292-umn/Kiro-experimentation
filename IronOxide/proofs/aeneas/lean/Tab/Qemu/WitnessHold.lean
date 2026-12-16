import Tab.Qemu.Witness
import Sched.HoldReg
open Aeneas Aeneas.Std Result

/-! # The dispatch vectors of this configuration are interrupt lines (2026-12-16)

The premise `hln` of the theorems of `Sched/BudgetHold.lean`, of the QEMU
demo's generated tables, with no hypothesis. The same follows for every
other configuration from its `tables_facts` by `P18.line_of_facts`. No
`sorry`. -/

namespace rsk_system

theorem witness_lines (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    ∀ u, u < NT.val → P18.Line (vectorOf u) :=
  P18.line_of_facts (witness_TablesFacts tables) (by rw [nt_eq]; scalar_tac)
    (by rw [Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT]; scalar_tac)

end rsk_system
