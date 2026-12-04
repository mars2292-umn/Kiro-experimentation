import Tab.Qemu.Image
import Sched.Boot
open Aeneas Aeneas.Std Result ControlFlow


/-! # The validation evaluated on this configuration (2026-12-04)

`Config::validate` run in Lean on the QEMU demo's generated `CONFIG`: it
answers `true` (`validate_config`). The function's loops are fixpoints the
kernel does not reduce and `Usize` is not kernel-evaluable, so the proof
unrolls each loop by rewriting with its definition and closes the
arithmetic with the two literal lemmas below. From it the hypothesis
structures that hold of a validated configuration have closed witnesses on
this one: `CfgW`, `CI`, `CT` (`docs/proof_witnesses.toml`).

Not here: `Layout::validate` on the generated `LAYOUT` (its power-of-two
and modulo loops need per-value lemmas of their own), and the invariants of
the Kernel states reached from this configuration's boot. One
configuration only: each other needs its own copy of this file. -/

namespace P18
/-- Addition of two `usize` values whose sum is a third's. -/
theorem usize_add_eq (a b c : Usize) (h : a.val + b.val = c.val) : (a + b : Result Usize) = ok c := by
  have hs := UScalar.add_spec (x := a) (y := b) (by scalar_tac)
  obtain ⟨z, hz, hv⟩ := spec_returns hs
  rw [hz]; congr 1; scalar_tac
/-- Subtraction of two `u8` values whose difference is a third's. -/
theorem u8_sub_eq (a b c : U8) (h : a.val = c.val + b.val) : (a - b : Result U8) = ok c := by
  have hs := UScalar.sub_spec (x := a) (y := b) (by scalar_tac)
  obtain ⟨z, hz, hv⟩ := spec_returns hs
  rw [hz]; congr 1; scalar_tac
end P18

namespace rsk_system
open P18

set_option linter.unusedSimpArgs false in
set_option maxRecDepth 100000 in
set_option maxHeartbeats 400000000 in
theorem validate_config : ∃ g, CONFIG = ok g ∧
    _root_.rsk_kernel.rsk_logic.logic.Config.validate (toK g) = ok true := by
  have hns : UScalar.cast .U8 NS = 23#u8 := by unfold NS; scalar_tac
  unfold CONFIG
  simp only [lift, bind_ok, hns]
  refine ⟨_, rfl, ?_⟩
  have s23 := u8_sub_eq 23#u8 2#u8 21#u8 (by scalar_tac)
  have a0 := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have a1 := usize_add_eq 1#usize 1#usize 2#usize (by scalar_tac)
  have a2 := usize_add_eq 2#usize 1#usize 3#usize (by scalar_tac)
  have a3 := usize_add_eq 3#usize 1#usize 4#usize (by scalar_tac)
  have a4 := usize_add_eq 4#usize 1#usize 5#usize (by scalar_tac)
  have a5 := usize_add_eq 5#usize 1#usize 6#usize (by scalar_tac)
  have a6 := usize_add_eq 6#usize 1#usize 7#usize (by scalar_tac)
  have a7 := usize_add_eq 7#usize 1#usize 8#usize (by scalar_tac)
  have a8 := usize_add_eq 8#usize 1#usize 9#usize (by scalar_tac)
  have a9 := usize_add_eq 9#usize 1#usize 10#usize (by scalar_tac)
  have a10 := usize_add_eq 10#usize 1#usize 11#usize (by scalar_tac)
  have a11 := usize_add_eq 11#usize 1#usize 12#usize (by scalar_tac)
  have a12 := usize_add_eq 12#usize 1#usize 13#usize (by scalar_tac)
  have a13 := usize_add_eq 13#usize 1#usize 14#usize (by scalar_tac)
  have a14 := usize_add_eq 14#usize 1#usize 15#usize (by scalar_tac)
  have a15 := usize_add_eq 15#usize 1#usize 16#usize (by scalar_tac)
  have a16 := usize_add_eq 16#usize 1#usize 17#usize (by scalar_tac)
  have a17 := usize_add_eq 17#usize 1#usize 18#usize (by scalar_tac)
  have a18 := usize_add_eq 18#usize 1#usize 19#usize (by scalar_tac)
  have a19 := usize_add_eq 19#usize 1#usize 20#usize (by scalar_tac)
  have a20 := usize_add_eq 20#usize 1#usize 21#usize (by scalar_tac)
  have a21 := usize_add_eq 21#usize 1#usize 22#usize (by scalar_tac)
  have a22 := usize_add_eq 22#usize 1#usize 23#usize (by scalar_tac)
  have a23 := usize_add_eq 23#usize 1#usize 24#usize (by scalar_tac)
  have a24 := usize_add_eq 24#usize 1#usize 25#usize (by scalar_tac)
  have a25 := usize_add_eq 25#usize 1#usize 26#usize (by scalar_tac)
  simp [s23, a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19, a20, a21, a22, a23, a24, a25, lift, _root_.rsk_kernel.rsk_logic.logic.IDLE_CEILING, _root_.rsk_kernel.rsk_logic.logic.NO_SLOT, _root_.rsk_kernel.rsk_logic.logic.RESP_END_JOB, _root_.rsk_kernel.rsk_logic.logic.RESP_RECORD_AND_CONTINUE, _root_.rsk_kernel.rsk_logic.logic.RESP_RECORD_ONLY, _root_.rsk_kernel.rsk_logic.logic.RESP_RESTART_PARTITION, _root_.rsk_kernel.rsk_logic.logic.RESP_SAFE_STATE, _root_.rsk_kernel.rsk_logic.logic.RESP_STOP_PARTITION, rsk_logic.logic.RESP_END_JOB, rsk_logic.logic.RESP_RECORD_AND_CONTINUE, rsk_logic.logic.RESP_RECORD_ONLY, rsk_logic.logic.RESP_RESTART_PARTITION, rsk_logic.logic.RESP_STOP_PARTITION, Array.index_usize, Array.make, toK, toKTask, toKRes, toKPart, rsk_logic.logic.KIND_PERIODIC, rsk_logic.logic.KIND_SPORADIC, rsk_logic.logic.MIT_DEFER, _root_.rsk_kernel.rsk_logic.logic.MAX_PRIORITY, _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC, _root_.rsk_kernel.rsk_logic.logic.KIND_SPORADIC, _root_.rsk_kernel.rsk_logic.logic.MIT_DEFER, _root_.rsk_kernel.rsk_logic.logic.MIT_DISCARD, _root_.rsk_kernel.rsk_logic.logic.Config.validate, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0_loop0.body]
  repeat
    rw [loop]
    simp [s23, a0, a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12, a13, a14, a15, a16, a17, a18, a19, a20, a21, a22, a23, a24, a25, lift, _root_.rsk_kernel.rsk_logic.logic.IDLE_CEILING, _root_.rsk_kernel.rsk_logic.logic.NO_SLOT, _root_.rsk_kernel.rsk_logic.logic.RESP_END_JOB, _root_.rsk_kernel.rsk_logic.logic.RESP_RECORD_AND_CONTINUE, _root_.rsk_kernel.rsk_logic.logic.RESP_RECORD_ONLY, _root_.rsk_kernel.rsk_logic.logic.RESP_RESTART_PARTITION, _root_.rsk_kernel.rsk_logic.logic.RESP_SAFE_STATE, _root_.rsk_kernel.rsk_logic.logic.RESP_STOP_PARTITION, rsk_logic.logic.RESP_END_JOB, rsk_logic.logic.RESP_RECORD_AND_CONTINUE, rsk_logic.logic.RESP_RECORD_ONLY, rsk_logic.logic.RESP_RESTART_PARTITION, rsk_logic.logic.RESP_STOP_PARTITION, Array.index_usize, Array.make, toK, toKTask, toKRes, toKPart, rsk_logic.logic.KIND_PERIODIC, rsk_logic.logic.KIND_SPORADIC, rsk_logic.logic.MIT_DEFER, _root_.rsk_kernel.rsk_logic.logic.MAX_PRIORITY, _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC, _root_.rsk_kernel.rsk_logic.logic.KIND_SPORADIC, _root_.rsk_kernel.rsk_logic.logic.MIT_DEFER, _root_.rsk_kernel.rsk_logic.logic.MIT_DISCARD, _root_.rsk_kernel.rsk_logic.logic.Config.validate, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_loop1_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_partitions_loop0_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0.body, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0_loop0, _root_.rsk_kernel.rsk_logic.logic.Config.validate_slots_loop0_loop0.body]

/-- **`CfgW` of this configuration**: no hypothesis left. -/
theorem witness_CfgW : ∃ g, CONFIG = ok g ∧ P18.CfgW (toK g) := by
  obtain ⟨g, hg, hv⟩ := validate_config
  exact ⟨g, hg, P18.validate_ok hv⟩

/-- The slot count of this configuration is 23. -/
theorem config_slots : ∃ g, CONFIG = ok g ∧ P18.CfgW (toK g) ∧ (toK g).slot_count.val = (23#usize).val := by
  obtain ⟨g, hg, hv⟩ := validate_config
  refine ⟨g, hg, P18.validate_ok hv, ?_⟩
  have hns : UScalar.cast .U8 NS = 23#u8 := by unfold NS; scalar_tac
  unfold CONFIG at hg
  simp only [lift, bind_ok, hns] at hg
  have hg := ok_inj hg
  subst hg
  rfl

/-- **`CI` and `CT` of this configuration**, with its 23 timer slots. -/
theorem witness_CI : ∃ g, CONFIG = ok g ∧ P18.CI (toK g) 23#usize := by
  obtain ⟨g, hg, hw, hs⟩ := config_slots
  exact ⟨g, hg, P18.cfgw_ci hw hs⟩

theorem witness_CT : ∃ g, CONFIG = ok g ∧ P18.CT (toK g) 23#usize := by
  obtain ⟨g, hg, hw, hs⟩ := config_slots
  exact ⟨g, hg, P18.cfgw_ct hw hs⟩

end rsk_system
