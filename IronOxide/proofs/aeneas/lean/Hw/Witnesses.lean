import Hw.ExtendTotal
open Aeneas Aeneas.Std Result

/-! # Witnesses of the hardware library's hypothesis classes (2026-12-03)

`RegsT` of the register model and `ExtendT` of the Kernel's wrap
extension, each with no hypothesis (`docs/proof_witnesses.toml`). -/

namespace Hw

theorem witness_ExtendT : ExtendT archExtend := archExtend_t
theorem witness_RegsT : RegsT model := model_regst_tb

end Hw
