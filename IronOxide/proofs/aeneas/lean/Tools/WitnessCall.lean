import Tools.WitnessCallRun
import Tools.LinkThumbProofs32
open Aeneas Aeneas.Std Result

/-! # A closed run of two functions with a call that returns (2026-12-30)

Audit of 2026-12-22, M7. Until this date the theorems on machine runs with
calls (`mret_returns`, `mbody_within_frame`, `minside_chain` of
`Tools/LinkCallRun.lean`) had no instance in which a function called by
`bl` returns by `bx lr`, and with the statement they had none existed:
the callee ended at the odd address `bl` leaves in LR and the caller's
`call` step asked for the even one.

Here the program has two functions.

- The callee is the body of `Tools/WitnessFlow.lean`: `bx lr` at 256.
- The caller is six bytes at 264: `bl 256` (`FF F7 FA FF`, the halfwords
  `0xF7FF`, `0xFFFA`) and `bx lr` (`70 47`), with the list of the two
  instructions, no `it` mark, no function that does not return, the
  heights 0 and 0, a frame of 0 bytes. `caller_flow_ok` is the compiled
  flow check's answer on it, `true`, computed through every function it
  calls (the 32-bit decoder on the two halfwords among them), and
  `caller_FlowL` is `flow_ok_sound` of it.

`call_mret` is a run `MRet` of the caller from a state at its first
instruction: the `bl` executed by the semantics (LR becomes 269, odd),
the callee's run from that state, whose exit `bx lr` loads 269 and which
has returned at 268 (`Returned`), the caller's `bx lr` at 268, and the
caller's own return. `call_returns` is `mret_returns` applied to it, and
`call_within_frame` is `mbody_within_frame` applied to the caller's steps
up to its second instruction, after the call has returned.

The bodies are not the Kernel's. Handwritten; no `sorry`. -/

namespace rsk_link
namespace FlowP

/-- The caller's body: `bl 256`, `bx lr`. -/
def cCode : Slice U8 :=
  (alloc.vec.Vec.from [255#u8, 247#u8, 250#u8, 255#u8, 112#u8, 71#u8] (by scalar_tac)).slice

/-- The call: at 264, four bytes long, to 256. -/
def cA : thumb.Insn := ⟨264#u32, 4#u32, thumb.Effect.Call 256#u32⟩

/-- The return: at 268, two bytes long. -/
def cB : thumb.Insn := ⟨268#u32, 2#u32, thumb.Effect.Return⟩

def cInsns : alloc.vec.Vec thumb.Insn := alloc.vec.Vec.from [cA, cB] (by scalar_tac)
def cCond : alloc.vec.Vec Bool := alloc.vec.Vec.from [false, false] (by scalar_tac)
def cD : alloc.vec.Vec I64 := alloc.vec.Vec.from [0#i64, 0#i64] (by scalar_tac)

theorem c_len : Slice.len cCode = 6#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [cCode])

theorem c_ilen : alloc.vec.Vec.len cInsns = 2#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [cInsns])

theorem c_clen : alloc.vec.Vec.len cCond = 2#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [cCond])

theorem c_dlen : alloc.vec.Vec.len cD = 2#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [cD])

theorem c_nlen : alloc.vec.Vec.len wNo = 0#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [wNo])

theorem c_ix0 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice thumb.Insn) cInsns
    0#usize = ok cA := by
  first | rfl | simp [cInsns, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_ix1 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice thumb.Insn) cInsns
    1#usize = ok cB := by
  first | rfl | simp [cInsns, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_cx0 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice Bool) cCond
    0#usize = ok false := by
  first | rfl | simp [cCond, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_cx1 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice Bool) cCond
    1#usize = ok false := by
  first | rfl | simp [cCond, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_dx0 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice I64) cD
    0#usize = ok 0#i64 := by
  first | rfl | simp [cD, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_dx1 : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice I64) cD
    1#usize = ok 0#i64 := by
  first | rfl | simp [cD, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem c_hw0 : flow_v.hw cCode 0#usize = ok 63487#u32 := by
  unfold flow_v.hw
  have i0 : Slice.index_usize cCode 0#usize = ok 255#u8 := by rfl
  have a1 := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have i1 : Slice.index_usize cCode 1#usize = ok 247#u8 := by rfl
  have c0 : UScalar.cast .U32 255#u8 = 255#u32 := by rfl
  have c1 : UScalar.cast .U32 247#u8 = 247#u32 := by rfl
  have sh : (247#u32 <<< 8#u32 : Result U32) = ok 63232#u32 := by rfl
  have o : (255#u32 ||| 63232#u32) = 63487#u32 := by rfl
  repeat (first | simp only [i0, a1, i1, c0, c1, sh, o, lift, bind_ok] | dsimp only | simp [i0, a1, i1, c0, c1, sh, o, lift, bind_ok])
  fin

theorem c_hw2 : flow_v.hw cCode 2#usize = ok 65530#u32 := by
  unfold flow_v.hw
  have i0 : Slice.index_usize cCode 2#usize = ok 250#u8 := by rfl
  have a1 := usize_add_eq 2#usize 1#usize 3#usize (by scalar_tac)
  have i1 : Slice.index_usize cCode 3#usize = ok 255#u8 := by rfl
  have c0 : UScalar.cast .U32 250#u8 = 250#u32 := by rfl
  have c1 : UScalar.cast .U32 255#u8 = 255#u32 := by rfl
  have sh : (255#u32 <<< 8#u32 : Result U32) = ok 65280#u32 := by rfl
  have o : (250#u32 ||| 65280#u32) = 65530#u32 := by rfl
  repeat (first | simp only [i0, a1, i1, c0, c1, sh, o, lift, bind_ok] | dsimp only | simp [i0, a1, i1, c0, c1, sh, o, lift, bind_ok])
  fin

theorem c_hw4 : flow_v.hw cCode 4#usize = ok 18288#u32 := by
  unfold flow_v.hw
  have i0 : Slice.index_usize cCode 4#usize = ok 112#u8 := by rfl
  have a1 := usize_add_eq 4#usize 1#usize 5#usize (by scalar_tac)
  have i1 : Slice.index_usize cCode 5#usize = ok 71#u8 := by rfl
  have c0 : UScalar.cast .U32 112#u8 = 112#u32 := by rfl
  have c1 : UScalar.cast .U32 71#u8 = 71#u32 := by rfl
  have sh : (71#u32 <<< 8#u32 : Result U32) = ok 18176#u32 := by rfl
  have o : (112#u32 ||| 18176#u32) = 18288#u32 := by rfl
  repeat (first | simp only [i0, a1, i1, c0, c1, sh, o, lift, bind_ok] | dsimp only | simp [i0, a1, i1, c0, c1, sh, o, lift, bind_ok])
  fin

theorem c_len_of4 : flow_v.len_of 63487#u32 = ok 4#u32 := by
  unfold flow_v.len_of
  have s : (63487#u32 >>> 11#u32 : Result U32) = ok 30#u32 := by rfl
  have n : (30#u32 ≥ 29#u32) := by scalar_tac
  repeat (first | simp only [s, bind_ok, if_pos n] | dsimp only | simp [s, bind_ok, if_pos n])
  fin

theorem c_subA : (264#u32 - 264#u32 : Result U32) = ok 0#u32 := by rfl
theorem c_subB : (268#u32 - 264#u32 : Result U32) = ok 4#u32 := by rfl

theorem c_off4 : UScalar.cast .Usize 4#u32 = 4#usize := by
  first | rfl | scalar_tac

theorem c_off2 : UScalar.cast .Usize 2#u32 = 2#usize := by
  first | rfl | scalar_tac

theorem c_placedA : flow_v.placed_check cCode 264#u32 cA = ok true := by
  unfold flow_v.placed_check
  have n0 : ¬ (cA.address < 264#u32) := by simp [cA]
  have n1 : (cA.len != 2#u32) = true := by simp [cA]
  have n1' : ¬ (cA.len != 4#u32) = true := by simp [cA]
  have ea : cA.address = 264#u32 := rfl
  have el : cA.len = 4#u32 := rfl
  have n2 : ¬ (0#usize > 6#usize) := by scalar_tac
  have s2 := usize_sub_eq 6#usize 0#usize 6#usize (by scalar_tac)
  have n3 : ¬ (4#usize > 6#usize) := by scalar_tac
  repeat (first | simp only [if_neg n0, n1, n1', ea, el, c_subA, w_off, c_len, lift, bind_ok, if_neg n2, c_off4, s2,
    if_neg n3, c_hw0, c_len_of4] | dsimp only | simp [if_neg n0, n1, n1', ea, el, c_subA, w_off, c_len, lift, bind_ok, if_neg n2, c_off4, s2,
    if_neg n3, c_hw0, c_len_of4])
  fin

theorem c_placedB : flow_v.placed_check cCode 264#u32 cB = ok true := by
  unfold flow_v.placed_check
  have n0 : ¬ (cB.address < 264#u32) := by simp [cB]
  have n1 : ¬ (cB.len != 2#u32) = true := by simp [cB]
  have ea : cB.address = 268#u32 := rfl
  have el : cB.len = 2#u32 := rfl
  have n2 : ¬ (4#usize > 6#usize) := by scalar_tac
  have s2 := usize_sub_eq 6#usize 4#usize 2#usize (by scalar_tac)
  have n3 : ¬ (2#usize > 2#usize) := by scalar_tac
  repeat (first | simp only [if_neg n0, n1, ea, el, c_subB, c_off4, c_len, lift, bind_ok, if_neg n2, c_off2, s2,
    if_neg n3, c_hw4, w_len_of] | dsimp only | simp [if_neg n0, n1, ea, el, c_subB, c_off4, c_len, lift, bind_ok, if_neg n2, c_off2, s2,
    if_neg n3, c_hw4, w_len_of])
  fin

theorem c_halvesA : flow_v.halves cCode 264#u32 cA = ok (63487#u32, 65530#u32) := by
  unfold flow_v.halves
  have ea : cA.address = 264#u32 := rfl
  have el : cA.len = 4#u32 := rfl
  have s2 := usize_sub_eq 6#usize 0#usize 6#usize (by scalar_tac)
  have g : (6#usize ≥ 4#usize) := by scalar_tac
  have a2 := usize_add_eq 0#usize 2#usize 2#usize (by scalar_tac)
  repeat (first | simp only [ea, el, c_subA, w_off, c_hw0, c_len, lift, bind_ok, if_true, s2, if_pos g, a2, c_hw2] | dsimp only | simp [ea, el, c_subA, w_off, c_hw0, c_len, lift, bind_ok, s2, if_pos g, a2, c_hw2])
  fin

theorem c_halvesB : flow_v.halves cCode 264#u32 cB = ok (18288#u32, 0#u32) := by
  unfold flow_v.halves
  have ea : cB.address = 268#u32 := rfl
  have n : ¬ (cB.len = 4#u32) := by simp [cB]
  repeat (first | simp only [ea, c_subB, c_off4, c_hw4, lift, bind_ok, if_neg n] | dsimp only | simp [ea, c_subB, c_off4, c_hw4, lift, bind_ok, if_neg n])
  fin

/-- The reading `D32` of the two halfwords of `bl 256` at 264. -/
theorem c_D32 : LinkThumb.D32 63487 65530 264 = some (.call 256) := by rfl

/-- The 32-bit decoder as compiled on the two halfwords of `bl 256` at
264: by its specification (`decode32_spec`) it returns, and its answer
reads as a call to 256, which only `Effect.Call 256` does. -/
theorem c_dec32 : thumb.decode32_static 63487#u16 65530#u16 264#u32
    = ok (thumb.Decoded.Is (thumb.Effect.Call 256#u32)) := by
  have h := decode32_spec 63487#u16 65530#u16 264#u32 (by scalar_tac)
  obtain ⟨d, hd, hx⟩ := spec_returns h
  have ha := hx _ c_D32
  rw [hd]
  cases d with
  | Literal a b => simp [absD] at ha
  | Is e =>
    cases e <;> simp [absD, absE] at ha
    have : ‹U32› = 256#u32 := by apply UScalar.eq_of_val_eq; simpa using ha
    rw [this]

theorem c_dec16 : thumb.decode16_static 18288#u16 268#u32
    = ok (thumb.Decoded.Is thumb.Effect.Return) := by
  unfold thumb.decode16_static
  have c : UScalar.cast .U32 18288#u16 = 18288#u32 := by rfl
  have a1 : (18288#u32 &&& 65024#u32) = 17920#u32 := by rfl
  have a2 : (18288#u32 &&& 65408#u32) = 18176#u32 := by rfl
  have a3 : (18288#u32 &&& 65415#u32) = 18176#u32 := by rfl
  have s : (18288#u32 >>> 3#i32 : Result U32) = ok 2286#u32 := by rfl
  have a4 : (2286#u32 &&& 15#u32) = 14#u32 := by rfl
  have c8 : UScalar.cast .U8 14#u32 = 14#u8 := by rfl
  have n1 : ¬ (17920#u32 = 46080#u32) := by decide
  have n2 : ¬ (17920#u32 = 48128#u32) := by decide
  have n3 : ¬ (18176#u32 = 45056#u32) := by decide
  have n4 : ¬ (18176#u32 = 45184#u32) := by decide
  repeat (first | simp only [c, a1, a2, a3, s, a4, c8, lift, bind_ok, if_neg n1, if_neg n2, if_neg n3,
    if_neg n4, if_true] | dsimp only | simp [c, a1, a2, a3, s, a4, c8, lift, bind_ok, if_neg n1, if_neg n2, if_neg n3,
    if_neg n4, if_true])
  fin

theorem c_decodedA : flow_v.decoded_check cCode 264#u32 cA = ok true := by
  unfold flow_v.decoded_check
  have ea : cA.address = 264#u32 := rfl
  have el : cA.len = 4#u32 := rfl
  have ee : cA.effect = thumb.Effect.Call 256#u32 := rfl
  have n0 : ¬ (264#u32 ≥ 1073741824#u32) := by scalar_tac
  have n1 : ¬ (63487#u32 > 65535#u32) := by scalar_tac
  have n2 : ¬ (65530#u32 > 65535#u32) := by scalar_tac
  have n3 : ¬ (4#u32 = 2#u32) := by decide
  have c1 : UScalar.cast .U16 63487#u32 = 63487#u16 := by rfl
  have c2 : UScalar.cast .U16 65530#u32 = 65530#u16 := by rfl
  repeat (first | simp only [ea, el, ee, if_neg n0, c_halvesA, bind_ok, if_neg n1, if_neg n2, if_neg n3, lift, c1, c2,
    flow_v.decode32_x, c_dec32, flow_v.reads_check, flow_v.same_effect] | dsimp only | simp [ea, el, ee, if_neg n0, c_halvesA, bind_ok, if_neg n1, if_neg n2, if_neg n3, lift, c1, c2,
    flow_v.decode32_x, c_dec32, flow_v.reads_check, flow_v.same_effect])
  fin

theorem c_decodedB : flow_v.decoded_check cCode 264#u32 cB = ok true := by
  unfold flow_v.decoded_check
  have ea : cB.address = 268#u32 := rfl
  have el : cB.len = 2#u32 := rfl
  have ee : cB.effect = thumb.Effect.Return := rfl
  have n0 : ¬ (268#u32 ≥ 1073741824#u32) := by scalar_tac
  have n1 : ¬ (18288#u32 > 65535#u32) := by scalar_tac
  have n2 : ¬ (0#u32 > 65535#u32) := by scalar_tac
  have c : UScalar.cast .U16 18288#u32 = 18288#u16 := by rfl
  repeat (first | simp only [ea, el, ee, if_neg n0, c_halvesB, bind_ok, if_neg n1, if_neg n2, lift, c, if_true,
    flow_v.decode16_x, c_dec16, flow_v.reads_check, flow_v.same_effect] | dsimp only | simp [ea, el, ee, if_neg n0, c_halvesB, bind_ok, if_neg n1, if_neg n2, lift, c, if_true,
    flow_v.decode16_x, c_dec16, flow_v.reads_check, flow_v.same_effect])
  fin

/-- 256 is not in the empty list of functions that do not return. -/
theorem c_has : flow_v.has wNo 256#u32 = ok false := by
  unfold flow_v.has flow_v.has_loop
  have b : flow_v.has_loop.body wNo 256#u32 0#usize = ok (ControlFlow.done false) := by
    unfold flow_v.has_loop.body
    have l : ¬ (0#usize < 0#usize) := by scalar_tac
    repeat (first | simp only [c_nlen, if_neg l] | dsimp only | simp [c_nlen, if_neg l])
    fin
  rw [loop_done b]

theorem c_hardA : flow_v.hard_of cA 63487#u32 65530#u32 wNo = ok false := by
  unfold flow_v.hard_of
  have ee : cA.effect = thumb.Effect.Call 256#u32 := rfl
  repeat (first | simp only [ee, c_has] | dsimp only | simp [ee, c_has])
  fin

theorem c_hardB : flow_v.hard_of cB 18288#u32 0#u32 wNo = ok true := by
  unfold flow_v.hard_of
  rfl

theorem c_u64base : UScalar.cast .U64 264#u32 = 264#u64 := by first | rfl | scalar_tac
theorem c_u64len : UScalar.cast .U64 6#usize = 6#u64 := by first | rfl | scalar_tac
theorem c_u64b : UScalar.cast .U64 268#u32 = 268#u64 := by first | rfl | scalar_tac
theorem c_u64four : UScalar.cast .U64 4#u32 = 4#u64 := by first | rfl | scalar_tac
theorem c_end : (264#u64 + 6#u64 : Result U64) = ok 270#u64 := by rfl
theorem c_nextA : (264#u64 + 4#u64 : Result U64) = ok 268#u64 := by rfl
theorem c_nextB : (268#u64 + 2#u64 : Result U64) = ok 270#u64 := by rfl
theorem c_max : UScalar.cast .U64 core.num.U32.MAX = 4294967295#u64 := by
  first | rfl | scalar_tac
theorem c_back : UScalar.cast .U32 268#u64 = 268#u32 := by first | rfl | scalar_tac

/-- The instruction after the call is in the list with the height asked. -/
theorem c_lands : flow_v.lands_check cInsns cD 268#u32 0#i64 1#usize = ok true := by
  unfold flow_v.lands_check
  have at1 : flow_v.lands_at cInsns cD 268#u32 0#i64 1#usize = ok true := by
    unfold flow_v.lands_at
    have l : (1#usize < 2#usize) := by scalar_tac
    have ea : cB.address = 268#u32 := rfl
    have g : (0#i64 ≥ 0#i64) := by scalar_tac
    repeat (first | simp only [c_ilen, if_pos l, c_ix1, bind_ok, ea, if_true, c_dx1, g] | dsimp only | simp [c_ilen, if_pos l, c_ix1, bind_ok, ea, c_dx1, g])
    fin
  have b : flow_v.lands_check_loop.body cInsns cD 268#u32 0#i64 true 0#usize
      = ok (ControlFlow.done true) := by
    unfold flow_v.lands_check_loop.body
    have l : (0#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [c_ilen, if_pos l, if_true] | dsimp only | simp [c_ilen, if_pos l])
    fin
  rw [at1]
  simp only [bind_ok]
  unfold flow_v.lands_check_loop
  rw [loop_done b]

theorem c_fallA : flow_v.fall_check cCode 264#u32 cInsns cCond wNo cD 0#usize 0#i64 = ok true := by
  unfold flow_v.fall_check
  have ea : cA.address = 264#u32 := rfl
  have el : cA.len = 4#u32 := rfl
  have ee : cA.effect = thumb.Effect.Call 256#u32 := rfl
  have ne : ¬ (268#u64 = 270#u64) := by decide
  have n1 : ¬ (268#u64 > 4294967295#u64) := by scalar_tac
  have s := usize_sub_eq 2#usize 1#usize 1#usize (by scalar_tac)
  have l : (0#usize < 1#usize) := by scalar_tac
  have a := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  repeat (first | simp only [c_ix0, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_halvesA, ea, el, ee, c_u64four,
    c_nextA, c_cx0, c_hardA, ne, c_max, if_neg n1, c_ilen, s, if_pos l, a, c_back, c_lands] | dsimp only | simp [c_ix0, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_halvesA, ea, el, ee, c_u64four,
    c_nextA, c_cx0, c_hardA, ne, c_max, if_neg n1, c_ilen, s, if_pos l, a, c_back, c_lands])
  fin

theorem c_fallB : flow_v.fall_check cCode 264#u32 cInsns cCond wNo cD 1#usize 0#i64 = ok true := by
  unfold flow_v.fall_check
  have ea : cB.address = 268#u32 := rfl
  have el : cB.len = 2#u32 := rfl
  repeat (first | simp only [c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_halvesB, ea, el, c_u64b, w_u64b,
    c_nextB, c_cx1, c_hardB, if_true] | dsimp only | simp [c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_halvesB, ea, el, c_u64b, w_u64b,
    c_nextB, c_cx1, c_hardB, if_true])
  fin

theorem c_branchA : flow_v.branch_check cCode 264#u32 cInsns cD 0#usize 0#i64 = ok true := by
  unfold flow_v.branch_check
  have s := usize_sub_eq 2#usize 1#usize 1#usize (by scalar_tac)
  have l : (0#usize < 1#usize) := by scalar_tac
  have a := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have ee : cA.effect = thumb.Effect.Call 256#u32 := rfl
  repeat (first | simp only [c_ix0, c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_ilen, s, if_pos l, a, ee] | dsimp only | simp [c_ix0, c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_ilen, s, if_pos l, a, ee])
  fin

theorem c_branchB : flow_v.branch_check cCode 264#u32 cInsns cD 1#usize 0#i64 = ok true := by
  unfold flow_v.branch_check
  have s := usize_sub_eq 2#usize 1#usize 1#usize (by scalar_tac)
  have n : ¬ (1#usize < 1#usize) := by scalar_tac
  have ee : cB.effect = thumb.Effect.Return := rfl
  repeat (first | simp only [c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_ilen, s, if_neg n, ee] | dsimp only | simp [c_ix1, bind_ok, lift, c_u64base, c_len, c_u64len, c_end, c_ilen, s, if_neg n, ee])
  fin

theorem c_nodeA : flow_v.node_check cCode 264#u32 cInsns cCond wNo cD 0#u32 0#usize = ok true := by
  unfold flow_v.node_check
  have ee : cA.effect = thumb.Effect.Call 256#u32 := rfl
  have ng : (-. flow_v.BIG : Result I64) = ok (-1099511627776)#i64 := by
    unfold flow_v.BIG; rfl
  have n1 : ¬ (0#i64 < (-1099511627776)#i64) := by scalar_tac
  have n2 : ¬ (0#i64 > flow_v.BIG) := by unfold flow_v.BIG; scalar_tac
  have z : (0#i64 + 0#i64 : Result I64) = ok 0#i64 := by rfl
  have hc : UScalar.hcast .I64 0#u32 = 0#i64 := by first | rfl | scalar_tac
  have n3 : ¬ (0#i64 > 0#i64) := by scalar_tac
  have dl : flow_v.delta_of (thumb.Effect.Call 256#u32) false = ok 0#i64 := by
    unfold flow_v.delta_of; rfl
  repeat (first | simp only [c_ix0, bind_ok, c_placedA, if_true, c_decodedA, c_dx0, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, c_cx0, dl, c_fallA, c_branchA] | dsimp only | simp [c_ix0, bind_ok, c_placedA, if_true, c_decodedA, c_dx0, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, c_cx0, dl, c_fallA, c_branchA])
  fin

theorem c_nodeB : flow_v.node_check cCode 264#u32 cInsns cCond wNo cD 0#u32 1#usize = ok true := by
  unfold flow_v.node_check
  have ee : cB.effect = thumb.Effect.Return := rfl
  have ng : (-. flow_v.BIG : Result I64) = ok (-1099511627776)#i64 := by
    unfold flow_v.BIG; rfl
  have n1 : ¬ (0#i64 < (-1099511627776)#i64) := by scalar_tac
  have n2 : ¬ (0#i64 > flow_v.BIG) := by unfold flow_v.BIG; scalar_tac
  have z : (0#i64 + 0#i64 : Result I64) = ok 0#i64 := by rfl
  have hc : UScalar.hcast .I64 0#u32 = 0#i64 := by first | rfl | scalar_tac
  have n3 : ¬ (0#i64 > 0#i64) := by scalar_tac
  have dl : flow_v.delta_of thumb.Effect.Return false = ok 0#i64 := by
    unfold flow_v.delta_of; rfl
  repeat (first | simp only [c_ix1, bind_ok, c_placedB, if_true, c_decodedB, c_dx1, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, c_cx1, dl, c_fallB, c_branchB] | dsimp only | simp [c_ix1, bind_ok, c_placedB, if_true, c_decodedB, c_dx1, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, c_cx1, dl, c_fallB, c_branchB])
  fin

theorem c_nodes : flow_v.nodes_check cCode 264#u32 cInsns cCond wNo cD 0#u32 = ok true := by
  unfold flow_v.nodes_check flow_v.nodes_check_loop
  rw [c_ilen]
  have a0 := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have a1 := usize_add_eq 1#usize 1#usize 2#usize (by scalar_tac)
  have b0 : flow_v.nodes_check_loop.body cCode 264#u32 cInsns cCond wNo cD 0#u32 2#usize 0#usize
      = ok (ControlFlow.cont 1#usize) := by
    unfold flow_v.nodes_check_loop.body
    have l : (0#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, c_nodeA, bind_ok, if_true, a0] | dsimp only | simp [if_pos l, c_nodeA, bind_ok, if_true, a0])
    fin
  have b1 : flow_v.nodes_check_loop.body cCode 264#u32 cInsns cCond wNo cD 0#u32 2#usize 1#usize
      = ok (ControlFlow.cont 2#usize) := by
    unfold flow_v.nodes_check_loop.body
    have l : (1#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, c_nodeB, bind_ok, if_true, a1] | dsimp only | simp [if_pos l, c_nodeB, bind_ok, if_true, a1])
    fin
  have b2 : flow_v.nodes_check_loop.body cCode 264#u32 cInsns cCond wNo cD 0#u32 2#usize 2#usize
      = ok (ControlFlow.done true) := by
    unfold flow_v.nodes_check_loop.body
    have l : ¬ (2#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_neg l] | dsimp only | simp [if_neg l])
    fin
  rw [loop_cont b0, loop_cont b1, loop_done b2]

theorem c_order : flow_v.order_check cInsns = ok true := by
  unfold flow_v.order_check flow_v.order_check_loop
  rw [c_ilen]
  have s := usize_sub_eq 2#usize 1#usize 1#usize (by scalar_tac)
  have a := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have b0 : flow_v.order_check_loop.body cInsns 2#usize 0#usize = ok (ControlFlow.cont 1#usize) := by
    unfold flow_v.order_check_loop.body
    have l : (0#usize < 1#usize) := by scalar_tac
    have ea : cA.address = 264#u32 := rfl
    have eb : cB.address = 268#u32 := rfl
    have n : ¬ (264#u32 ≥ 268#u32) := by scalar_tac
    repeat (first | simp only [s, bind_ok, if_pos l, c_ix0, a, c_ix1, ea, eb, if_neg n] | dsimp only | simp [s, bind_ok, if_pos l, c_ix0, a, c_ix1, ea, eb, if_neg n])
    fin
  have b1 : flow_v.order_check_loop.body cInsns 2#usize 1#usize = ok (ControlFlow.done true) := by
    unfold flow_v.order_check_loop.body
    have l : ¬ (1#usize < 1#usize) := by scalar_tac
    repeat (first | simp only [s, bind_ok, if_neg l] | dsimp only | simp [s, bind_ok, if_neg l])
    fin
  rw [loop_cont b0, loop_done b1]

theorem c_itA : flow_v.it_check cCode 264#u32 cInsns cCond 0#usize = ok true := by
  unfold flow_v.it_check
  have el : cA.len = 4#u32 := rfl
  have n : ¬ (4#u32 = 2#u32) := by decide
  repeat (first | simp only [c_ix0, bind_ok, c_halvesA, el, if_neg n] | dsimp only | simp [c_ix0, bind_ok, c_halvesA, el, if_neg n])
  fin

theorem c_itB : flow_v.it_check cCode 264#u32 cInsns cCond 1#usize = ok true := by
  unfold flow_v.it_check
  have el : cB.len = 2#u32 := rfl
  have a : (18288#u32 &&& 65280#u32) = 18176#u32 := by rfl
  have n : ¬ (18176#u32 = 48896#u32) := by decide
  repeat (first | simp only [c_ix1, bind_ok, c_halvesB, el, if_true, lift, a, if_neg n] | dsimp only | simp [c_ix1, bind_ok, c_halvesB, el, if_true, lift, a, if_neg n])
  fin

theorem c_marks : flow_v.marks_check cCode 264#u32 cInsns cCond = ok true := by
  unfold flow_v.marks_check flow_v.marks_check_loop
  rw [c_ilen]
  have a0 := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have a1 := usize_add_eq 1#usize 1#usize 2#usize (by scalar_tac)
  have b0 : flow_v.marks_check_loop.body cCode 264#u32 cInsns cCond 2#usize 0#usize
      = ok (ControlFlow.cont 1#usize) := by
    unfold flow_v.marks_check_loop.body
    have l : (0#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, c_itA, bind_ok, if_true, a0] | dsimp only | simp [if_pos l, c_itA, bind_ok, if_true, a0])
    fin
  have b1 : flow_v.marks_check_loop.body cCode 264#u32 cInsns cCond 2#usize 1#usize
      = ok (ControlFlow.cont 2#usize) := by
    unfold flow_v.marks_check_loop.body
    have l : (1#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, c_itB, bind_ok, if_true, a1] | dsimp only | simp [if_pos l, c_itB, bind_ok, if_true, a1])
    fin
  have b2 : flow_v.marks_check_loop.body cCode 264#u32 cInsns cCond 2#usize 2#usize
      = ok (ControlFlow.done true) := by
    unfold flow_v.marks_check_loop.body
    have l : ¬ (2#usize < 2#usize) := by scalar_tac
    repeat (first | simp only [if_neg l] | dsimp only | simp [if_neg l])
    fin
  rw [loop_cont b0, loop_cont b1, loop_done b2]

/-- **The compiled flow check accepts the caller's body with its
certificate.** -/
theorem caller_flow_ok : flow_v.flow_ok cCode 264#u32 cInsns cCond wNo cD 0#u32 = ok true := by
  unfold flow_v.flow_ok
  have n0 : ¬ (2#usize < 1#usize) := by scalar_tac
  have n1 : ¬ ((2#usize != 2#usize) = true) := by simp
  have n2 : ¬ (6#u64 > 4294967295#u64) := by scalar_tac
  have n3 : ¬ (270#u64 > 4294967295#u64) := by scalar_tac
  have ea : cA.address = 264#u32 := rfl
  have n4 : ¬ ((264#u32 != 264#u32) = true) := by simp
  have n5 : ¬ ((0#i64 != 0#i64) = true) := by simp
  repeat (first | simp only [c_ilen, c_clen, c_dlen, if_neg n0, n1, c_len, lift, bind_ok, c_u64len, c_max, if_neg n2,
    c_u64base, c_end, if_neg n3, c_ix0, ea, n4, c_dx0, n5, c_order, if_true, c_nodes, c_marks] | dsimp only | simp [c_ilen, c_clen, c_dlen, if_neg n0, n1, c_len, lift, bind_ok, c_u64len, c_max, if_neg n2,
    c_u64base, c_end, if_neg n3, c_ix0, ea, n4, c_dx0, n5, c_order, if_true, c_nodes, c_marks])
  fin

/-- `FlowL` of the caller's body. -/
theorem caller_FlowL : FlowL cCode 264#u32 cInsns.val cCond.val wNo cD.val 0#u32 :=
  flow_ok_sound caller_flow_ok

end FlowP

open LinkThumb FlowP

/-- The program of two functions: `true` the caller, `false` the callee. -/
def cProg : Bool → Body := fun f =>
  if f then
    { code := cCode, base := 264#u32, insns := cInsns.val, cond := cCond.val, noreturn := wNo,
      d := cD.val, frame := 0#u32 }
  else wProg ()

theorem call_body_ok : ∀ f, (cProg f).Ok := by
  intro f
  cases f
  · exact witness_FlowL
  · exact caller_FlowL

theorem call_balanced : ∀ f, MBalanced (cProg f) := by
  intro f
  cases f
  · exact witness_balanced ()
  · intro k h1 h2 instr hk _ _ _
    have hl : (cProg true).insns.length = 2 := rfl
    have hd : ((cProg true).d[k]!).val = 0 := by
      have : k = 0 ∨ k = 1 := by omega
      rcases this with rfl | rfl <;> rfl
    rw [hd]
    exact Int.natCast_nonneg _

/-- A state at the caller's first instruction, the IT state clear, LR odd. -/
def cS : Arm.St :=
  { r := fun _ => 0#32, sp := 4096#32, lr := 1001#32, pc := 264#32, psp := 0#32,
    n := false, z := false, c := false, v := false, it := 0#8, primask := false,
    faultmask := false, control := 0#32, ipsr := 0#32, s := fun _ => 0#32, fpscr := 0#32,
    mem := fun _ => 0#8, hfnmi := false, lspact := false, aspen := true }

/-- The state the callee starts in: after the `bl`, LR 269 and the PC 256. -/
def cS1 : Arm.St := { cS with lr := 269#32, pc := 256#32 }

/-- The callee's exit `bx lr` loads LR: the PC is 269. -/
def cS2 : Arm.St := { cS1 with pc := 269#32 }

/-- The callee has returned: the PC is 268, the caller's second instruction. -/
def cS3 : Arm.St := { cS1 with pc := 268#32 }

/-- The caller's exit `bx lr` loads LR. -/
def cS4 : Arm.St := { cS3 with pc := 269#32 }

/-- The state in which the caller has returned. -/
def cS5 : Arm.St := { cS3 with pc := 268#32 }

/-- **The callee's run from the state the `bl` gives**, returned at the
instruction after the call. -/
theorem callee_mret : MRet cProg 8192 1 false cS1 cS3 := by
  refine ⟨rfl, 0, cS1, cS2, .nil 0 cS1, ⟨by decide, 18288#u32, 0#u32, .bx 14, w_halves,
    Or.inl ⟨rfl, rfl⟩, Or.inl ⟨14, rfl⟩, rfl, rfl, by decide⟩, cS3, Or.inl ⟨by decide, ?_⟩, Or.inl rfl⟩
  simp [cS3, cS2]

/-- The caller's steps up to its second instruction: the `bl`, and the
callee's run as the call's effect, the calls' effect being any relation
`R` that holds of the callee's run. -/
theorem caller_steps_of {R : Arm.St → Arm.St → Prop} (hR : R cS1 cS3) :
    MRunR (cProg true).code (cProg true).base (cProg true).insns
      (cProg true).noreturn 8192 R 0 cS 1 cS3 := by
  refine MRunR.call (i := 0) (j := 1) (s1 := cS1) (t := cS3) (h1 := 63487#u32) (h2 := 65530#u32)
    (off := Arm.brOff 63487 65530) (by decide) (by decide) c_halvesA (Or.inr ⟨rfl, rfl⟩) ?_ rfl rfl ?_
    hR rfl rfl (.nil 1 cS3)
  · show flow_v.hard_of cA 63487#u32 65530#u32 wNo ≠ ok true
    rw [c_hardA]; simp
  · show Arm.execI (.bl (Arm.brOff 63487 65530)) _ cS = some cS1
    rfl

theorem caller_steps : MRunR (cProg true).code (cProg true).base (cProg true).insns
    (cProg true).noreturn 8192 (fun a b => ∃ g, MRet cProg 8192 1 g a b) 0 cS 1 cS3 :=
  caller_steps_of ⟨false, callee_mret⟩

/-- **A run of the caller with a call that returns.** -/
theorem call_mret : MRet cProg 8192 2 true cS cS5 := by
  refine ⟨rfl, 1, cS3, cS4, caller_steps, ⟨by decide, 18288#u32, 0#u32, .bx 14, c_halvesB,
    Or.inl ⟨rfl, rfl⟩, Or.inl ⟨14, rfl⟩, rfl, rfl, by decide⟩, cS5, Or.inl ⟨by decide, ?_⟩, Or.inl rfl⟩
  simp [cS5, cS4]

/-- **`mret_returns` applied to a run with a call that returns.** -/
theorem call_returns : MRet cProg 8192 2 true cS cS5 ∧ cS.sp.toNat ≤ cS5.sp.toNat :=
  ⟨call_mret, mret_returns (by decide) call_body_ok call_balanced 2 true cS cS5 call_mret⟩

/-- **`mbody_within_frame` applied after a call that has returned**: SP at
the caller's second instruction is within the caller's frame of SP at its
first. -/
theorem call_within_frame : (cS.sp.toNat : Int) ≤ cS3.sp.toNat + (cProg true).frame.val :=
  mbody_within_frame (by decide) call_body_ok call_balanced
    (caller_steps_of (R := MRan cProg 8192) ⟨1, false, callee_mret⟩) rfl

/-- **`minside_chain` applied inside the call**: SP at the callee's first
instruction is within the sum of the two frames of SP at the caller's
first. -/
theorem call_inside_chain : (cS.sp.toNat : Int) ≤ cS1.sp.toNat +
    ([true, false].map (fun g => ((cProg g).frame.val : Int))).sum := by
  have h : MInside cProg 8192 true cS cS1 [true, false] := by
    refine MInside.down true false cS cS cS1 cS1 0 [false] (.nil 0 cS) rfl rfl ?_
    exact MInside.here false cS1 cS1 0 (.nil 0 cS1) rfl
  exact minside_chain (by decide) call_body_ok call_balanced h

end rsk_link
