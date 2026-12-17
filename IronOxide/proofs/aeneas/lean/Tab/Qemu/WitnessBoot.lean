import Tab.Qemu.WitnessAnalysis
import Tab.Qemu.WitnessLayout
import Sched.BootOk
import Sched.CrcImage
open Aeneas Aeneas.Std Result ControlFlow Compute

/-! # This configuration boots (2026-12-16)

The Property 18 theorems from the Reset suppose that `boot_core` returned
`true`. Here it is proven to (`witness_boot`), for the QEMU demo: the
linked Kernel, the generated `CONFIG` and `LAYOUT`, the generated tables
(`stiT`, `Tab/Qemu/WitnessTabT.lean`) and the register model's hardware.

What the boot checks, each evaluated here on the compiled functions:

- `validate_layout`: `Layout::validate` accepts the generated `LAYOUT`.
- `config_crc_ok`, `layout_crc_ok`: the checksums of the two tables are
  the two constants the generated system crate holds.
- `dma_ok`: the DMA channel's two registers lie in Partition 2's
  read-only peripheral window.
- `vectors_okQ`: each Task's dispatch vector is bound to its dispatch and
  its intake vector, where it has one, to its intake.

The platform's own checks (the processor's identity, the clock, the MPU's
size) and the Reset's cause are not evaluated: the model's hardware
(`restId`) answers "no failure" to them. One configuration. No `sorry`. -/

namespace rsk_system
open P18

set_option maxHeartbeats 4000000 in
open _root_.rsk_kernel.rsk_logic.logic in
mirror mpu.pow2_u32_loop.body mpu.pow2_u32_loop mpu.pow2_u32 mpu.Interval.check_rules
  mpu.Interval.check_disjoint mpu.Layout.check_apart_loop.body mpu.Layout.check_apart_loop
  mpu.Layout.check_apart mpu.Layout.validate_kernel_windows_loop.body
  mpu.Layout.validate_kernel_windows_loop mpu.Layout.validate_kernel_windows
  mpu.Layout.validate_partition_loop0_loop0.body mpu.Layout.validate_partition_loop0_loop0
  mpu.Layout.validate_partition_loop0.body mpu.Layout.validate_partition_loop0
  mpu.Layout.validate_partition mpu.Layout.validate_pair_loop0_loop0.body
  mpu.Layout.validate_pair_loop0_loop0 mpu.Layout.validate_pair_loop0.body
  mpu.Layout.validate_pair_loop0 mpu.Layout.validate_pair_loop1.body
  mpu.Layout.validate_pair_loop1 mpu.Layout.validate_pair mpu.Layout.validate_loop0_loop0.body
  mpu.Layout.validate_loop0_loop0 mpu.Layout.validate_loop0.body mpu.Layout.validate_loop0
  mpu.Layout.validate mpu.PartitionLayout.in_ro_window_exec_loop.body
  mpu.PartitionLayout.in_ro_window_exec_loop mpu.PartitionLayout.in_ro_window_exec

set_option maxRecDepth 100000 in
/-- **`Layout::validate` accepts this configuration's `LAYOUT`.** -/
theorem validate_layout :
    _root_.rsk_kernel.rsk_logic.logic.mpu.Layout.validate (toKL LAYOUT) = ok true :=
  Agrees.rsk_kernel.rsk_logic.logic.mpu.Layout.validate _ _ (by decide +kernel)

/-! ## The checksums -/

theorem crc_eq {x : Result U32} {v : BitVec 32} {c : U32} (h : x ⦃ r => r.bv = v ⦄) (hc : v = c.bv) :
    x = ok c := by
  obtain ⟨r, hr, hv⟩ := spec_returns h
  rw [hr]
  congr 1
  apply UScalar.eq_of_val_eq
  show r.bv.toNat = c.bv.toNat
  rw [hv, hc]

set_option maxRecDepth 100000 in
theorem config_crc_ok {g} (hg : CONFIG = ok g) :
    _root_.rsk_kernel.arch.bound.config_crc (toK g) = ok 0x5d04f26b#u32 := by
  refine crc_eq (config_crc_image _) ?_
  obtain ⟨g', hg', hi⟩ := config_image
  cases ok_inj (hg'.symm.trans hg)
  rw [hi]
  decide +kernel

set_option maxRecDepth 100000 in
theorem layout_crc_ok :
    _root_.rsk_kernel.arch.bound.layout_crc (toKL LAYOUT) = ok 0xc63f4c0d#u32 :=
  crc_eq (layout_crc_image _) (by decide +kernel)

/-! ## The DMA registers -/

set_option maxRecDepth 100000 in
theorem ro_ptr : ∃ pl, Array.index_usize (toKL LAYOUT).partitions 2#usize = ok pl ∧
    _root_.rsk_kernel.rsk_logic.logic.mpu.PartitionLayout.in_ro_window_exec pl 1073807364#u32 = ok true ∧
    _root_.rsk_kernel.rsk_logic.logic.mpu.PartitionLayout.in_ro_window_exec pl 1073807376#u32 = ok true :=
  ⟨(toKL LAYOUT).partitions.val[2]!, by simp [Array.index_usize, toKL, LAYOUT, Array.make],
    Agrees.rsk_kernel.rsk_logic.logic.mpu.PartitionLayout.in_ro_window_exec _ _ _ (by decide +kernel),
    Agrees.rsk_kernel.rsk_logic.logic.mpu.PartitionLayout.in_ro_window_exec _ _ _ (by decide +kernel)⟩

theorem dma0 : ∃ d, Sys.Insts.Rsk_kernelArchSystemTables.dma 0#usize = ok d ∧
    d.partition = 2#u8 ∧ d.ptr = 1073807364#u32 ∧ d.maxcnt = 1073807376#u32 := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.dma
  rw [ite_eq_left (by unfold ND; decide)]
  unfold DMA
  exact ⟨_, by simp [Array.index_usize, Array.make]; rfl, rfl, rfl, rfl⟩

theorem in_ro {b : BW} (hl : b.layout = toKL LAYOUT) {a : U32}
    (h : a = 1073807364#u32 ∨ a = 1073807376#u32) : kiJ.in_ro_window b 2#u8 a = ok true := by
  obtain ⟨pl, h0, h1, h2⟩ := ro_ptr
  show _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.in_ro_window b 2#u8 a = _
  unfold _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.in_ro_window
  have e : (UScalar.cast .Usize (2#u8 : U8) : Usize) = 2#usize := by
    apply UScalar.eq_of_val_eq; simp
  simp only [lift, bind_ok, e, hl, h0]
  rw [ite_eq_right (by scalar_tac)]
  rcases h with rfl | rfl
  · exact h1
  · exact h2

theorem dma_ok (tb : TbJ) {b : BW} (hl : b.layout = toKL LAYOUT) :
    _root_.rsk_kernel.arch.cm4.entry.dma_windows_ok kiJ tiT b tb = ok true := by
  obtain ⟨d, hd, h1, h2, h3⟩ := dma0
  have hd' : tiT.dma tb 0#usize = ok (toKDma d) := by
    show Std.bind (Sys.Insts.Rsk_kernelArchSystemTables.dma 0#usize) (fun d => ok (toKDma d)) = _
    rw [hd, bind_ok]
  have hc : tiT.dma_count tb = ok 1#usize := by
    show ok ND = _
    unfold ND; rfl
  have r1 : kiJ.in_ro_window b (toKDma d).partition (toKDma d).ptr = ok true := by
    show kiJ.in_ro_window b d.partition d.ptr = _
    rw [h1]; exact in_ro hl (Or.inl h2)
  have r2 : kiJ.in_ro_window b (toKDma d).partition (toKDma d).maxcnt = ok true := by
    show kiJ.in_ro_window b d.partition d.maxcnt = _
    rw [h1]; exact in_ro hl (Or.inr h3)
  unfold _root_.rsk_kernel.arch.cm4.entry.dma_windows_ok
    _root_.rsk_kernel.arch.cm4.entry.dma_windows_ok_loop
  rw [hc, bind_ok, loop]
  unfold _root_.rsk_kernel.arch.cm4.entry.dma_windows_ok_loop.body
  have hm : (toKDma d).maxcnt = 1073807376#u32 := h3
  rw [ite_eq_left (by decide), hd', bind_ok, r1, bind_ok, ite_eq_left rfl, r2,
    ite_eq_left (by rw [hm]; decide), bind_ok, ite_eq_left rfl, usize_add_eq 0#usize 1#usize 1#usize rfl, bind_ok, bind_ok]
  simp only
  rw [loop, ite_eq_right (by decide), bind_ok]

/-! ## The vectors -/

/-- A round of `vectors_ok`'s loop on the generated tables. -/
def vecRound (n t : Usize) : Result (ControlFlow Usize Bool) := do
  if t < n
  then
    let i ← lift (UScalar.cast .U8 t)
    let i1 ← Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector i
    let b ← Sys.Insts.Rsk_kernelArchSystemTables.binding i1
    match b with
    | _root_.rsk_kernel.arch.cm4.entry.Binding.Dispatch u =>
      let i2 ← lift (UScalar.cast .Usize u)
      if i2 != t
      then ok (done false)
      else
        let i3 ← lift (UScalar.cast .U8 t)
        let o ← Sys.Insts.Rsk_kernelArchSystemTables.intake_vector i3
        match o with
        | none => let t1 ← t + 1#usize
                  ok (cont t1)
        | some v =>
          let b1 ← Sys.Insts.Rsk_kernelArchSystemTables.binding v
          match b1 with
          | _root_.rsk_kernel.arch.cm4.entry.Binding.Dispatch _ => ok (done false)
          | _root_.rsk_kernel.arch.cm4.entry.Binding.Intake task _ =>
            let i4 ← lift (UScalar.cast .Usize task)
            if i4 != t
            then ok (done false)
            else let t1 ← t + 1#usize
                 ok (cont t1)
          | _root_.rsk_kernel.arch.cm4.entry.Binding.Kernel => ok (done false)
          | _root_.rsk_kernel.arch.cm4.entry.Binding.Unbound => ok (done false)
    | _root_.rsk_kernel.arch.cm4.entry.Binding.Intake _ _ => ok (done false)
    | _root_.rsk_kernel.arch.cm4.entry.Binding.Kernel => ok (done false)
    | _root_.rsk_kernel.arch.cm4.entry.Binding.Unbound => ok (done false)
  else ok (done true)

/-- All its rounds. -/
def vecLoop (n : Usize) : Result Bool := loop (fun t => vecRound n t) 0#usize

open Sys.Insts.Rsk_kernelArchSystemTables in
set_option maxHeartbeats 4000000 in
mirror CONFIG TIMER_VECTOR dispatch_vector intake_vector binding_loop.body binding_loop binding
  vecRound vecLoop

set_option maxRecDepth 100000 in
theorem vecLoop_ok : vecLoop 7#usize = ok true := Agrees.rsk_system.vecLoop _ _ (by decide +kernel)

theorem vectors_okQ (tb : TbJ) (b : BW) :
    _root_.rsk_kernel.arch.cm4.entry.vectors_ok kiJ tiT b tb = ok true := by
  unfold _root_.rsk_kernel.arch.cm4.entry.vectors_ok
  have e : kiJ.task_count b = ok 7#usize := rfl
  rw [e, bind_ok]
  exact vecLoop_ok

/-! ## The boot -/

/-- The Kernel's static before the boot: the generated tables, and any
Kernel state and any views. -/
def coldW (g : rsk_logic.logic.Config 7#usize 3#usize 3#usize) (k : KW)
    (v : Array _root_.rsk_kernel.rsk_logic.logic.mpu.View 3#usize) :
    _root_.rsk_kernel.arch.bound.Bound 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize :=
  { cfg := toK g, kernel := k, layout := toKL LAYOUT, views := v }

theorem validate_ok_boot {g} (hg : CONFIG = ok g) (k : KW) (v) : kiJ.validate (coldW g k v) = ok true := by
  obtain ⟨g', hg', hv⟩ := validate_config
  cases ok_inj (hg'.symm.trans hg)
  obtain ⟨g', hg', _, hs⟩ := config_slots
  cases ok_inj (hg'.symm.trans hg)
  show _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.validate (coldW g k v) = _
  unfold _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.validate
  have e : (UScalar.cast .Usize (toK g).slot_count : Usize) = 23#usize := by
    apply UScalar.eq_of_val_eq; rw [U8.cast_Usize_val_eq]; exact hs
  simp only [coldW, hv, bind_ok, lift, e]
  simp only [ite_true]
  rw [ite_eq_left (by unfold _root_.rsk_kernel.arch.bound.MAX_PARTITIONS; decide),
    ite_eq_left (by decide), ite_eq_left (by decide), ite_eq_left (by decide)]
  exact validate_layout

/-- What `init` and then `boot_info` leave, when the Reset was an ordinary
one. -/
theorem init_info {b b1 b2 : BW} (h1 : kiJ.init b = ok b1) (h2 : kiJ.boot_info b1 false false = ok b2) :
    b2 = b1 ∧ b1.cfg = b.cfg ∧ b1.layout = b.layout ∧
    _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init b.kernel b.cfg = ok b1.kernel := by
  have h1 : _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.init b = ok b1 := h1
  have h2 : _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info b1 false false = ok b2 := h2
  unfold _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.init at h1
  simp only [bind_eq_ok] at h1
  obtain ⟨k, hk, v, _, h1⟩ := h1
  cases ok_inj h1
  unfold _root_.rsk_kernel.arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info
    _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.boot_info at h2
  simp only [Bool.false_eq_true, ite_false, bind_ok] at h2
  cases ok_inj h2
  exact ⟨rfl, rfl, rfl, hk⟩

/-- **The boot succeeds**, from every Kernel state in its static, every
hardware state of the model and every architecture state; and it leaves
the state `Kernel::init` builds for `CONFIG`. -/
theorem witness_boot (tb : TbJ) {g} (hg : CONFIG = ok g) (k : KW) (v) (hwr : HWJ)
    (sr : _root_.rsk_kernel.arch.cm4.plan.ArchState) :
    ∃ b0 hw0 s0, _root_.rsk_kernel.arch.cm4.entry.boot_core kiJ aiJ tiT (coldW g k v) hwr tb sr
        = ok (true, b0, hw0, s0) ∧ BX b0 ∧ b0.cfg = toK g ∧
      _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init k (toK g) = ok b0.kernel := by
  have := witness_TabT
  have : TabT tiT (7#usize : Usize).val (3#usize : Usize).val := tabtJ
  obtain ⟨⟨b, b0, hw0, s0⟩, h, hx⟩ := spec_returns
    (boot_core_real (ai := aiJ) (ti := tiT) isb (coldW g k v) hwr tb sr)
  have hi : tiT.irq_count tb = ok 32#u16 := by
    show ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT = _
    unfold Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT; rfl
  obtain ⟨rfl, b1, h1, h2⟩ := boot_core_true h (validate_ok_boot hg k v)
    (fun _ => rfl) (fun _ _ => rfl) (c := 0x5d04f26b#u32) (l := 0xc63f4c0d#u32) rfl rfl hi (by decide)
    (fun k1 k2 h1 h2 => by
      obtain ⟨rfl, hc, hl, _⟩ := init_info h1 h2
      refine ⟨?_, ?_, dma_ok tb hl, vectors_okQ tb _⟩
      · show _root_.rsk_kernel.arch.bound.config_crc k2.cfg = _
        rw [hc]; exact config_crc_ok hg
      · show _root_.rsk_kernel.arch.bound.layout_crc k2.layout = _
        rw [hl]; exact layout_crc_ok)
  obtain ⟨rfl, hc, _, hk⟩ := init_info h1 h2
  exact ⟨b0, hw0, s0, h, hx rfl, hc, hk⟩

end rsk_system
