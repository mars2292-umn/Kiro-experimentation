import Tab.Qemu.Join
import Tab.Qemu.Witness
import Sched.WorldTop
import Sched.OneFile
import Sched.Witnesses
import Sched.WitnessesMore
open Aeneas Aeneas.Std Result

/-! # `MspRoom`, `WorldT`, `RSpecOne`, `TSpec` have instances (2026-12-15)

The hypothesis structures of `Sched/WorldTop.lean` and `Sched/OneFile.lean`
(R44.6). `MspRoom`: the QEMU demo's generated stack regions and Kernel RAM,
the linked tables, eight levels with records of 104 bytes, frames of up to
108 and the main stack from the top of that RAM. These are the generated
layout's numbers, not a linked binary's `_stack_start`. `WorldT`: the idle
activity before the first dispatch. The other two: the register model with
the hardware of one file. Handwritten; no `sorry`. -/

namespace rsk_system

theorem witness_MspRoom (tables : _root_.rsk_kernel.arch.cm4.SysTables Unit) :
    P18.MspRoom tiW tables 104 108
      (((LAYOUT.kernel_ram.base.val + 2 ^ LAYOUT.kernel_ram.size_log2.val : Nat)) : Int)
      LAYOUT.kernel_ram.base.val
      (LAYOUT.kernel_ram.base.val + 2 ^ LAYOUT.kernel_ram.size_log2.val) 8 where
  apart := witness_StackApart tables
  low := by
    have h : 2 ^ 15 = 2 ^ LAYOUT.kernel_ram.size_log2.val := by simp [LAYOUT]
    rw [← h]; push_cast; omega
  high := Int.le_refl _
  recs := by decide
  gap := by decide

end rsk_system

namespace P18
open rsk_kernel

theorem witness_WorldT (R G top : Int) : WorldT R G top lvW (fun _ => 0) top [] false :=
  worldT_boot fun l => by
    have h := (witness_World.act l).not.mpr (by simp)
    simpa using h

theorem witness_RSpecOne (E L : Type) (lv : L → LV) : RSpecOne (restOneId E L) lv := restOneId_spec

/-- An extension of the 32-bit counter that counts no wraps. -/
def extW : arch.cm4.drivers.Extend Unit where
  extend := fun _ c => ok (UScalar.cast .U64 c, ())

theorem witness_TSpec :
    TSpec (archOne extW leavesLV (restOneId Unit LV) id) (tvO (E := Unit) (lv := id)) := inferInstance

end P18
