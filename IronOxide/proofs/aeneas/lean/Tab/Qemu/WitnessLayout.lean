import Tab.Qemu.Validate
import Sched.Isolation
open Aeneas Aeneas.Std Result ControlFlow

/-! # The layout structures on this configuration's `LAYOUT` (2026-12-10)

`LayoutOk`, `PartOk` and `PairOk` (`Sched/Isolation.lean`) are the
disjointness clauses of `Layout::wf`: what Property 12 (no Partition's
view grants another's memory or the Kernel's) takes of the layout. They
hold of a layout the validation accepts (`validate_layoutok`), and the
register of witnesses listed them as open because `Layout::validate` is
not evaluated on a generated layout in Lean.

They need no evaluation: each clause is a comparison of two intervals of
the generated `LAYOUT`, whose bases and sizes are literals. This file
proves the three structures of the QEMU demo's `LAYOUT`, read as a value
of the Kernel's type (`toKL`, as `toK` reads `CONFIG`), clause by clause.

Not here: that `Layout::validate` answers `true` on it (the structures are
what that answer gives, proven here without it; since 2026-12-16 it is
`validate_layout`, `Tab/Qemu/WitnessBoot.lean`), and so not `BT` or `BX`,
which are of a `Bound` whose `validate` passed. One configuration only.
Handwritten; no `sorry`. -/

namespace rsk_system
open P18

abbrev KIv := _root_.rsk_kernel.rsk_logic.logic.mpu.Interval
abbrev KPL := _root_.rsk_kernel.rsk_logic.logic.mpu.PartitionLayout

def toKIv (i : rsk_logic.logic.mpu.Interval) : KIv := { base := i.base, size_log2 := i.size_log2 }

def toKPL (p : rsk_logic.logic.mpu.PartitionLayout) : KPL :=
  { code := toKIv p.code, code_srd := p.code_srd, ram := toKIv p.ram, ram_srd := p.ram_srd,
    stack_size := p.stack_size,
    windows := Array.make 5#usize (p.windows.val.map toKIv) (by rw [List.length_map]; exact p.windows.property),
    window_count := p.window_count, windows_ro := p.windows_ro }

def toKL {n : Usize} (l : rsk_logic.logic.mpu.Layout n) : _root_.rsk_kernel.rsk_logic.logic.mpu.Layout n :=
  { shared_code := toKIv l.shared_code, kernel_flash := toKIv l.kernel_flash,
    kernel_ram := toKIv l.kernel_ram,
    kernel_windows := Array.make 8#usize (l.kernel_windows.val.map toKIv)
      (by rw [List.length_map]; exact l.kernel_windows.property),
    kernel_window_count := l.kernel_window_count,
    partitions := Array.make n (l.partitions.val.map toKPL)
      (by rw [List.length_map]; exact l.partitions.property) }

/-- Closes a goal about intervals of the generated layout once every
index is a literal. -/
macro "lay" : tactic =>
  `(tactic| simp [idisj, isz, icontains, LAYOUT, NO_WINDOW, toKL, toKPL, toKIv, Array.make, Array.repeat])

theorem kwc : (toKL LAYOUT).kernel_window_count.val = 3 := by simp [LAYOUT, toKL]
theorem wc0 : ((toKL LAYOUT).partitions.val[0]!).window_count.val = 0 := by simp [LAYOUT, toKL, toKPL, Array.make]
theorem wc1 : ((toKL LAYOUT).partitions.val[1]!).window_count.val = 1 := by simp [LAYOUT, toKL, toKPL, Array.make]
theorem wc2 : ((toKL LAYOUT).partitions.val[2]!).window_count.val = 1 := by simp [LAYOUT, toKL, toKPL, Array.make]

/-- **`PartOk` of each Partition of this configuration's generated
`LAYOUT`**, read as a value of the Kernel's type. -/
theorem partW (p : Nat) (hp : p < 3) : PartOk (toKL LAYOUT) ((toKL LAYOUT).partitions.val[p]!) := by
  obtain rfl | rfl | rfl : p = 0 ∨ p = 1 ∨ p = 2 := by omega
  · refine ⟨by lay, ?_, ?_, ?_, ?_, by lay, by lay, ?_, ?_, ?_, ?_⟩
    · intro w hw; rw [wc0] at hw; omega
    · intro w hw; rw [wc0] at hw; omega
    · intro v w hv hw; rw [wc0] at hw; omega
    · intro w a hw; rw [wc0] at hw; omega
    · intro w hw; rw [wc0] at hw; omega
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro w k hw; rw [wc0] at hw; omega
  · refine ⟨by lay, ?_, ?_, ?_, ?_, by lay, by lay, ?_, ?_, ?_, ?_⟩
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc1] at hw; omega
    · intro w a hw ha; rw [wc1] at hw; obtain rfl : w = 0 := (by omega)
      simp [icontains, isz, LAYOUT, NO_WINDOW, toKL, toKPL, toKIv, Array.make, Array.repeat] at ha ⊢
      omega
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro w k hw hk; rw [wc1] at hw; rw [kwc] at hk; obtain rfl : w = 0 := by omega
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
  · refine ⟨by lay, ?_, ?_, ?_, ?_, by lay, by lay, ?_, ?_, ?_, ?_⟩
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc2] at hw; omega
    · intro w a hw ha; rw [wc2] at hw; obtain rfl : w = 0 := (by omega)
      simp [icontains, isz, LAYOUT, NO_WINDOW, toKL, toKPL, toKIv, Array.make, Array.repeat] at ha ⊢
      omega
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro k hk; rw [kwc] at hk
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay
    · intro w k hw hk; rw [wc2] at hw; rw [kwc] at hk; obtain rfl : w = 0 := by omega
      obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
      all_goals lay

/-- **`PairOk` of every two different Partitions of it.** -/
theorem pairW (p q : Nat) (hp : p < 3) (hq : q < 3) (hne : p ≠ q) :
    PairOk ((toKL LAYOUT).partitions.val[p]!) ((toKL LAYOUT).partitions.val[q]!) := by
  obtain rfl | rfl | rfl : p = 0 ∨ p = 1 ∨ p = 2 := by omega
  all_goals obtain rfl | rfl | rfl : q = 0 ∨ q = 1 ∨ q = 2 := by omega
  all_goals try exact absurd rfl hne
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc0] at hw; omega
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc0] at hv; omega
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc0] at hw; omega
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc0] at hv; omega
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc0] at hw; omega
    · intro v w hv hw; rw [wc0] at hw; omega
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc1] at hv; rw [wc2] at hw; obtain rfl : v = 0 := (by omega); obtain rfl : w = 0 := (by omega); lay
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc0] at hw; omega
    · intro v w hv hw; rw [wc0] at hw; omega
  · refine ⟨by lay, by lay, by lay, by lay, ?_, ?_, ?_⟩
    · intro w hw; rw [wc2] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro w hw; rw [wc1] at hw; obtain rfl : w = 0 := (by omega); lay
    · intro v w hv hw; rw [wc2] at hv; rw [wc1] at hw; obtain rfl : v = 0 := (by omega); obtain rfl : w = 0 := (by omega); lay

/-- **`LayoutOk` of it.** -/
theorem witness_LayoutOk : LayoutOk (toKL LAYOUT) where
  shared_kernel := ⟨by lay, by lay⟩
  shared_kw := fun k hk => by
    rw [kwc] at hk
    obtain rfl | rfl | rfl : k = 0 ∨ k = 1 ∨ k = 2 := by omega
    all_goals lay
  part := fun p hp => partW p hp
  pair := fun p q hp hq hne => pairW p q hp hq hne

theorem witness_PartOk : PartOk (toKL LAYOUT) ((toKL LAYOUT).partitions.val[1]!) := partW 1 (by omega)

theorem witness_PairOk :
    PairOk ((toKL LAYOUT).partitions.val[1]!) ((toKL LAYOUT).partitions.val[2]!) :=
  pairW 1 2 (by omega) (by omega) (by omega)

end rsk_system
