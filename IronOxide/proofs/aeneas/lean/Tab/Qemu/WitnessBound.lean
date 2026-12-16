import Tab.Qemu.WitnessMore
import Tab.Qemu.WitnessLayout
import Sched.BoundAll
open Aeneas Aeneas.Std Result ControlFlow

/-! # `BT` and `BX` on this configuration (2026-12-10)

`BT` and `BX` (`Sched/TotalBound.lean`, `Sched/BoundAll.lean`) are the
invariants of the linked Kernel's state (`Bound`: the configuration, the
Kernel state, the layout, the views) under which its methods return. They
hold after a boot whose `validate` passed (`bound_init_bt`,
`bound_init_bx`), and the register of witnesses listed them as open
because `Bound::validate` runs `Layout::validate`, which was not evaluated
on a generated layout in Lean then (it is since 2026-12-16,
`Tab/Qemu/WitnessBoot.lean`).

Their fields need no evaluation of it. Here they are proven of the `Bound`
made of the QEMU demo's generated `CONFIG` (validated in Lean,
`Tab/Qemu/Validate.lean`), the Kernel state `Kernel::init` returns on it,
and the generated `LAYOUT`: the Kernel state's invariant and depth from
`init` (`new_ok`), the configuration's from the validation, the layout's
bounds (`LOk`) from its literal intervals, the System_Ceiling from
`init`'s text.

The views of this `Bound` are a default value, not the ones `Bound::init`
computes: neither structure mentions them. Not here: that
`Bound::validate` answers `true` on it. One configuration only.
Handwritten; no `sorry`. -/

deriving instance Inhabited for rsk_kernel.rsk_logic.logic.mpu.View

namespace rsk_system
open P18

/-- The linked Kernel's state on this configuration at boot: the validated
configuration, the Kernel state `Kernel::init` returns, the generated
layout. -/
def boundW (g : rsk_logic.logic.Config 7#usize 3#usize 3#usize) (k : KW) :
    _root_.rsk_kernel.arch.bound.Bound 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize :=
  { cfg := toK g, kernel := k, layout := toKL LAYOUT, views := default }

/-- The bounds of the generated layout (`LOk`): every size exponent in
use is at most 31 and the window counts are within the arrays. -/
theorem lok_layout : LOk (toKL LAYOUT) := by
  refine ⟨fun j hj _ => ?_, by simp [LAYOUT, toKL], fun j hj hlt => ?_⟩
  · have hlen : (toKL LAYOUT).partitions.val.length = 3 := by simp [toKL, LAYOUT, Array.make]
    have hj3 : j < 3 := by omega
    obtain rfl | rfl | rfl : j = 0 ∨ j = 1 ∨ j = 2 := by omega
    all_goals
      refine ⟨by simp [LAYOUT, toKL, toKPL, toKIv, Array.make],
        by simp [LAYOUT, toKL, toKPL, toKIv, Array.make],
        by simp [LAYOUT, toKL, toKPL, toKIv, Array.make], fun w hw hlt => ?_⟩
      have hw1 : w < 1 := by
        first
          | (simp [LAYOUT, toKL, toKPL, toKIv, Array.make] at hlt; done)
          | (simp [LAYOUT, toKL, toKPL, toKIv, Array.make] at hlt; omega)
      obtain rfl : w = 0 := (by omega)
      simp [LAYOUT, NO_WINDOW, toKL, toKPL, toKIv, Array.make, Array.repeat]
  · have hk : j < 3 := by simpa [LAYOUT, toKL] using hlt
    obtain rfl | rfl | rfl : j = 0 ∨ j = 1 ∨ j = 2 := by omega
    all_goals simp [LAYOUT, toKL, toKIv, Array.make]

/-- **`BT` and `BX` of the linked Kernel's state on this configuration at
boot.** -/
theorem bound_config : ∃ g, ∃ k : KW, CONFIG = ok g ∧ P18.BX (boundW g k) ∧
    k.safe_state = false := by
  obtain ⟨g, hg, hv⟩ := validate_config
  have hw := P18.validate_ok hv
  obtain ⟨k, hk, _⟩ := spec_returns
    (P18.kernel_new_t (P18.nohist 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize) default (toK g))
  obtain ⟨hkt, hd⟩ := P18.new_ok hw (by constructor <;> scalar_tac) hk
  have hs : (toK g).slot_count.val = (23#usize).val := by
    have hns : UScalar.cast .U8 NS = 23#u8 := by unfold NS; scalar_tac
    unfold CONFIG at hg
    simp only [lift, bind_ok, hns] at hg
    have hg := ok_inj hg
    subst hg
    rfl
  have hrc : P18.RC (toK g) := by
    have hr := P18.config_validate_t (toK g)
    rw [hv] at hr
    simp only [WP.spec_ok] at hr
    exact P18.rc_of_rck (hr trivial).1
  have hboth : k.sched.ceiling.val ≤ 8 ∧ k.safe_state = false := by
    unfold _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init
      _root_.rsk_kernel.rsk_logic.logic.sched.Sched.new
      _root_.rsk_kernel.rsk_logic.logic.time.Slots.new
      _root_.rsk_kernel.rsk_logic.logic.log.Log.new at hk
    simp only [bind_eq_ok, lift, bind_ok] at hk
    obtain ⟨tm, htm, bg, hbg, gh, hgh, hk⟩ := hk
    have hk := ok_inj hk
    subst hk
    refine ⟨?_, rfl⟩
    show _root_.rsk_kernel.rsk_logic.logic.IDLE_CEILING.val ≤ 8
    rw [P18.idle_ceiling]
    decide
  obtain ⟨hceil, hsafe⟩ := hboth
  have hbt : P18.BT (boundW g k) :=
    ⟨hkt, P18.cfgw_ct hw hs, by
        have := hw.sc
        show 2 ≤ (toK g).slot_count.val ∧ (toK g).slot_count.val ≤ (23#usize).val
        omega,
      P18.cfgw_okb (b := boundW g k) hw hd⟩
  exact ⟨g, k, hg, ⟨hbt, lok_layout, hrc, hceil, by decide⟩, hsafe⟩

theorem witness_BX : ∃ g, ∃ k : KW, P18.BX (boundW g k) := by
  obtain ⟨g, k, _, h, _⟩ := bound_config
  exact ⟨g, k, h⟩

theorem witness_BT : ∃ g, ∃ k : KW, P18.BT (boundW g k) := by
  obtain ⟨g, k, h⟩ := witness_BX
  exact ⟨g, k, h.bt⟩

end rsk_system
