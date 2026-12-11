import Tab.Qemu.WitnessInv
import Sched.WitnessesLast
open Aeneas Aeneas.Std Result

/-!
# `TablesSame` and `LayoutSame` of the QEMU demo's tables (2026-12-11)

The closed instances of the two premises of the checksum join
(`Sched/CrcJoin.lean`), on the QEMU demo's validated `CONFIG` and its
generated `LAYOUT`: the Config_Checker's tables and layout image that hold
their values (`P18.tables_same_ex`, `P18.layout_same_ex`).
-/

namespace rsk_system
open P18

theorem witness_TablesSame :
    ∃ g, ∃ t : rsk_confcheck.image_v.Tables, CONFIG = ok g ∧ P18.TablesSame (toK g) t := by
  obtain ⟨g, hg, _⟩ := witness_CfgW
  obtain ⟨t, ht⟩ := P18.tables_same_ex (toK g)
  exact ⟨g, t, hg, ht⟩

theorem witness_LayoutSame :
    ∃ t : rsk_confcheck.image_v.LayoutImg, P18.LayoutSame (toKL LAYOUT) t :=
  P18.layout_same_ex _

end rsk_system
