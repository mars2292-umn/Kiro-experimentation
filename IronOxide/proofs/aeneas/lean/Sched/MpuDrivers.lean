-- The definitions Aeneas gives for
-- `crate::arch::cm4::drivers::mpu::mpu_load` (proofs/aeneas/README.md) that
-- no other translation has: the number of regions, the three register
-- addresses, the two encoders and the load of a view. The run's other
-- definitions are ones already translated, and stand where they were: the
-- types `Interval`, `Region` and `View` in `Sched/Kernel.lean`, the trait
-- `Regs` in `Hw/Drivers.lean` (the same text). Not written by hand.
module
public import Sched.Kernel
public import Hw.Drivers
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false

namespace rsk_kernel

/-- [rsk_logic::logic::mpu::MPU_REGIONS]
    Source: 'crates/rsk-logic/src/logic/mpu.rs', lines 40:0-40:28
    Name pattern: [rsk_logic::logic::mpu::MPU_REGIONS]
    Visibility: public -/
@[global_simps, irreducible, rust_const "rsk_logic::logic::mpu::MPU_REGIONS"]
def rsk_logic.logic.mpu.MPU_REGIONS : Std.Usize := 8#usize

/-- [rsk_kernel::arch::cm4::drivers::mpu::MPU_RNR]
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 627:4-627:41
    Visibility: public -/
@[global_simps, irreducible]
def arch.cm4.drivers.mpu.MPU_RNR : Std.U32 := 3758157208#u32

/-- [rsk_kernel::arch::cm4::drivers::mpu::MPU_RBAR]
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 628:4-628:42
    Visibility: public -/
@[global_simps, irreducible]
def arch.cm4.drivers.mpu.MPU_RBAR : Std.U32 := 3758157212#u32

/-- [rsk_kernel::arch::cm4::drivers::mpu::MPU_RASR]
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 629:4-629:42
    Visibility: public -/
@[global_simps, irreducible]
def arch.cm4.drivers.mpu.MPU_RASR : Std.U32 := 3758157216#u32

/-- [rsk_kernel::arch::cm4::drivers::mpu::rasr_encode]:
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 668:4-683:5
    Visibility: public -/
def arch.cm4.drivers.mpu.rasr_encode
  (r : rsk_logic.logic.mpu.Region) : Result Std.U32 := do
  if r.enabled
  then
    let i ← lift (UScalar.cast .U32 r.interval.size_log2)
    let i1 ← lift (core.num.U32.saturating_sub i 1#u32)
    let i2 ← lift (i1 &&& 31#u32)
    let size ← i2 <<< 1#i32
    let i3 ← lift (UScalar.cast .U32 r.srd)
    let srd ← i3 <<< 8#i32
    let attrs ←
      if r.device
      then ok 0#u32
      else
        do
        let i4 ← 1#u32 <<< 17#i32
        let i5 ← 1#u32 <<< 16#i32
        ok (i4 ||| i5)
    let ap ← if r.write
               then 3#u32 <<< 24#i32
               else 2#u32 <<< 24#i32
    let xn ← if r.xn
               then 1#u32 <<< 28#i32
               else ok 0#u32
    let i4 ← lift (1#u32 ||| size)
    let i5 ← lift (i4 ||| srd)
    let i6 ← lift (i5 ||| attrs)
    let i7 ← lift (i6 ||| ap)
    ok (i7 ||| xn)
  else ok 0#u32

/-- [rsk_kernel::arch::cm4::drivers::mpu::rbar_encode]:
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 686:4-690:5
    Visibility: public -/
def arch.cm4.drivers.mpu.rbar_encode
  (number : Std.U32) (r : rsk_logic.logic.mpu.Region) : Result Std.U32 := do
  let i ← lift (~~~ 31#u32)
  let i1 ← lift (r.interval.base &&& i)
  let i2 ← 1#u32 <<< 4#i32
  let i3 ← lift (i1 ||| i2)
  let i4 ← lift (number &&& 15#u32)
  ok (i3 ||| i4)

/-- [rsk_kernel::arch::cm4::drivers::mpu::mpu_load]: loop body 0:
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 706:8-716:9
    Visibility: public -/
@[rust_loop_body]
def arch.cm4.drivers.mpu.mpu_load_loop.body
  {R : Type _} (RegsInst : arch.cm4.drivers.Regs R)
  (view : rsk_logic.logic.mpu.View) (r : R) (i : Std.Usize) :
  Result (ControlFlow (R × Std.Usize) R)
  := do
  if i < rsk_logic.logic.mpu.MPU_REGIONS
  then
    let region ← Array.index_usize view.regions i
    let i1 ← lift (UScalar.cast .U32 i)
    let r1 ← RegsInst.write r arch.cm4.drivers.mpu.MPU_RNR i1
    let r2 ← RegsInst.write r1 arch.cm4.drivers.mpu.MPU_RASR 0#u32
    let i2 ← lift (UScalar.cast .U32 i)
    let i3 ← arch.cm4.drivers.mpu.rbar_encode i2 region
    let r3 ← RegsInst.write r2 arch.cm4.drivers.mpu.MPU_RBAR i3
    let i4 ← arch.cm4.drivers.mpu.rasr_encode region
    let r4 ← RegsInst.write r3 arch.cm4.drivers.mpu.MPU_RASR i4
    let i5 ← i + 1#usize
    ok (cont (r4, i5))
  else ok (done r)

/-- [rsk_kernel::arch::cm4::drivers::mpu::mpu_load]: loop 0:
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 706:8-716:9
    Visibility: public -/
@[rust_loop]
def arch.cm4.drivers.mpu.mpu_load_loop
  {R : Type _} (RegsInst : arch.cm4.drivers.Regs R) (r : R)
  (view : rsk_logic.logic.mpu.View) (i : Std.Usize) :
  Result R
  := do
  loop
    (fun (r1, i1) => arch.cm4.drivers.mpu.mpu_load_loop.body RegsInst view r1
      i1)
    (r, i)

/-- [rsk_kernel::arch::cm4::drivers::mpu::mpu_load]:
    Source: 'crates/rsk-kernel/src/arch/cm4/drivers.rs', lines 702:4-717:5
    Visibility: public -/
@[reducible]
def arch.cm4.drivers.mpu.mpu_load
  {R : Type _} (RegsInst : arch.cm4.drivers.Regs R) (r : R)
  (view : rsk_logic.logic.mpu.View) :
  Result R
  := do
  arch.cm4.drivers.mpu.mpu_load_loop RegsInst r view 0#usize

end rsk_kernel
