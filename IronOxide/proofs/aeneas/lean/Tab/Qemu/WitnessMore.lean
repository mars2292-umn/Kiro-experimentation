import Tab.Qemu.Validate
import Sched.LevelsVectors
import Sched.SlotsApart
import Sched.GhostTotal
import Sched.Defer
open Aeneas Aeneas.Std Result ControlFlow

/-! # More witnesses on this configuration (2026-12-10)

With `Config::validate` evaluated on the QEMU demo's generated `CONFIG`
(`Tab/Qemu/Validate.lean`), the hypothesis structures that hold of a
validated configuration, and of the Kernel state its boot builds, have
closed witnesses here (`docs/proof_witnesses.toml`):

- of the configuration: `Nv.LevelsOk`, `SlotsApart`;
- of the state `Kernel::init` returns on it, from a default Kernel value,
  with the demo's lock capacity (6), timer slots (23) and log capacity
  (32): `KT`, `KI`, and `TmI` of its timing state;
- of the scheduler state `Sched::new` returns on it: `Wf` (for every
  parameter set of the analysis) and `DBasic` of the run's first state.

These are witnesses of the *boot* state: they show the invariants have an
instance on a generated configuration, which is what a hypothesis needs
not to be vacuous. The states reached later are the invariants' own
theorems (`Wf.step`, `dreach_basic`, the `k*_t` theorems).

The layout structures (`LayoutOk`, `PairOk`, `PartOk`) are proven of the
generated `LAYOUT` clause by clause in `Tab/Qemu/WitnessLayout.lean`, `BT`
and `BX` of the linked Kernel's state at boot in
`Tab/Qemu/WitnessBound.lean`, and `Inv`, `InvW`, `VectorsOk`, `KP` and `Tr`
in `Tab/Qemu/WitnessInv.lean`.
Handwritten; no `sorry`. -/

deriving instance Inhabited for rsk_kernel.verus_builtin.Ghost
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.sched.Sched
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.time.Timing
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.time.Slots
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.budget.Budget
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.log.Log
deriving instance Inhabited for rsk_kernel.rsk_logic.logic.kernel.Kernel

namespace rsk_system
open P18

/-- The Kernel state's type for this configuration: 7 Tasks, 3 Resources,
3 Partitions, and the demo's lock capacity, timer slots and log capacity
(`apps/p1-demo/gen/system_manifest.rs`). -/
abbrev KW := _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel 7#usize 3#usize 3#usize 6#usize 23#usize
  32#usize

/-- **`Nv.LevelsOk` of this configuration.** -/
theorem witness_LevelsOk : ∃ g, CONFIG = ok g ∧ Nv.LevelsOk (toK g) := by
  obtain ⟨g, hg, hv⟩ := validate_config
  exact ⟨g, hg, P18.levels_of_validate hv⟩

/-- **`SlotsApart` of this configuration.** -/
theorem witness_SlotsApart : ∃ g, CONFIG = ok g ∧ P18.SlotsApart (toK g) := by
  obtain ⟨g, hg, hv⟩ := validate_config
  exact ⟨g, hg, P18.validate_apart hv⟩

/-- `Kernel::init` returns on this configuration, and the state it returns
has the invariant the Kernel's functions need to return. -/
theorem init_config : ∃ g, ∃ k : KW, CONFIG = ok g ∧
    _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init default (toK g) = ok k ∧ P18.KT k := by
  obtain ⟨g, hg, hw⟩ := witness_CfgW
  obtain ⟨k, hk, _⟩ := spec_returns
    (P18.kernel_new_t (P18.nohist 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize) default (toK g))
  exact ⟨g, k, hg, hk, (P18.new_ok hw (by constructor <;> scalar_tac) hk).1⟩

/-- **`KT` of the Kernel state this configuration boots into.** -/
theorem witness_KT : ∃ k : KW, P18.KT k := by
  obtain ⟨_, k, _, _, hk⟩ := init_config
  exact ⟨k, hk⟩

/-- **`KI` of that state.** -/
theorem witness_KI : ∃ k : KW, P18.KI k := by
  obtain ⟨k, hk⟩ := witness_KT
  exact ⟨k, hk.ki⟩

/-- **`TmI` of that state's timing.** -/
theorem witness_TmI : ∃ k : KW, P18.TmI k.timing := by
  obtain ⟨k, hk⟩ := witness_KT
  exact ⟨k, hk.tm⟩

/-- **`Wf` of the scheduler state this configuration boots into**, for
every parameter set of the analysis. -/
theorem witness_Wf : ∃ g, ∃ s0 : _root_.rsk_kernel.rsk_logic.logic.sched.Sched 7#usize 3#usize 6#usize,
    CONFIG = ok g ∧ ∀ P : P18.Params, P18.Wf (toK g) P (P18.St.boot s0) := by
  obtain ⟨g, hg, _⟩ := witness_CfgW
  exact ⟨g, _, hg, fun _ => P18.Wf.boot (NL := 6#usize) rfl⟩

/-- A parameter set with one event queue, for the witness below. -/
def paramsW : P18.Params :=
  { T := fun _ => 0, C := fun _ => 0, J := fun _ => 0, D := fun _ => 0, S := fun _ => 0,
    EP := fun _ => 0, stop := fun _ => false, L := fun _ _ => 0, Kd := 0, Kc := 0, Kin := 0,
    Kout := 0, Kt := 0, Kov := 0, NQ := 1, ET := fun _ => 0, EC := fun _ => 0, EJ := fun _ => 0,
    relOf := fun _ => none, dlOf := fun _ => none }

/-- **`DBasic` of the first state of the run with deferred dispatch
vectors on this configuration.** -/
theorem witness_DBasic : ∃ g, ∃ x : P18.DSt 7#usize 3#usize 6#usize,
    CONFIG = ok g ∧ P18.DBasic (toK g) paramsW (fun _ => 0) x := by
  obtain ⟨g, hg, _⟩ := witness_CfgW
  exact ⟨g, _, hg, P18.dreach_basic (q0 := 0) (by decide) (P18.DReach.boot _ rfl)⟩

end rsk_system
