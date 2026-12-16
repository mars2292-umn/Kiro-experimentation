-- The definitions Aeneas gives for `crate::image_v::priorities_agree` of
-- `rsk-analyzer` (proofs/aeneas/README.md) that `Rta/Rta.lean` does not
-- have: the two sizes, the loop and the function. The run's definition of
-- `TaskIn` is `Rta/Rta.lean`'s, the same text, and stands there. Not
-- written by hand.
module
public import Aeneas
public import Rta.Rta
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false

/- You can set the `maxHeartbeats` value with the `-max-heartbeats` CLI option -/
set_option maxHeartbeats 1000000

/- You can set the `maxRecDepth` value with the `-max-recdepth` CLI option -/
set_option maxRecDepth 2048

namespace rsk_analyzer

/-- [rsk_analyzer::image_v::HEAD]
    Source: 'crates/rsk-analyzer/src/image_v.rs', lines 26:0-26:27
    Visibility: public -/
@[global_simps, irreducible] def image_v.HEAD : Std.Usize := 12#usize

/-- [rsk_analyzer::image_v::TASK]
    Source: 'crates/rsk-analyzer/src/image_v.rs', lines 28:0-28:27
    Visibility: public -/
@[global_simps, irreducible] def image_v.TASK : Std.Usize := 33#usize

/-- [rsk_analyzer::image_v::priorities_agree]: loop body 0:
    Source: 'crates/rsk-analyzer/src/image_v.rs', lines 60:4-78:1
    Visibility: public -/
@[rust_loop_body]
def image_v.priorities_agree_loop.body
  (tasks : alloc.vec.Vec terms.TaskIn) (image : Slice Std.U8) (n : Std.Usize)
  (k : Std.Usize) («at» : Std.Usize) :
  Result (ControlFlow (Std.Usize × Std.Usize) Bool)
  := do
  if k < n
  then
    let i ← Slice.index_usize image «at»
    let ti ←
      alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice terms.TaskIn)
        tasks k
    if i != ti.priority
    then ok (done false)
    else
      let k1 ← k + 1#usize
      let at1 ← «at» + image_v.TASK
      ok (cont (k1, at1))
  else ok (done true)

/-- [rsk_analyzer::image_v::priorities_agree]: loop 0:
    Source: 'crates/rsk-analyzer/src/image_v.rs', lines 60:4-78:1
    Visibility: public -/
@[rust_loop]
def image_v.priorities_agree_loop
  (tasks : alloc.vec.Vec terms.TaskIn) (image : Slice Std.U8) (n : Std.Usize)
  (k : Std.Usize) («at» : Std.Usize) :
  Result Bool
  := do
  loop
    (fun (k1, at1) => image_v.priorities_agree_loop.body tasks image n k1 at1)
    (k, «at»)

/-- [rsk_analyzer::image_v::priorities_agree]:
    Source: 'crates/rsk-analyzer/src/image_v.rs', lines 44:0-78:1
    Visibility: public -/
def image_v.priorities_agree
  (tasks : alloc.vec.Vec terms.TaskIn) (image : Slice Std.U8) :
  Result Bool
  := do
  let n := alloc.vec.Vec.len tasks
  let i := Slice.len image
  if i < image_v.HEAD
  then ok false
  else
    let i1 := Slice.len image
    let i2 ← i1 - image_v.HEAD
    let i3 ← i2 / image_v.TASK
    if n > i3
    then ok false
    else
      let i4 ← Slice.index_usize image 0#usize
      let i5 ← lift (UScalar.cast .U64 i4)
      let i6 ← Slice.index_usize image 1#usize
      let i7 ← lift (UScalar.cast .U64 i6)
      let i8 ← 256#u64 * i7
      let i9 ← i5 + i8
      let i10 ← Slice.index_usize image 2#usize
      let i11 ← lift (UScalar.cast .U64 i10)
      let i12 ← 65536#u64 * i11
      let i13 ← i9 + i12
      let i14 ← Slice.index_usize image 3#usize
      let i15 ← lift (UScalar.cast .U64 i14)
      let i16 ← 16777216#u64 * i15
      let count ← i13 + i16
      let i17 ← lift (UScalar.cast .U64 n)
      if count != i17
      then ok false
      else image_v.priorities_agree_loop tasks image n 0#usize image_v.HEAD

end rsk_analyzer
