import Tools.LinkFlowProofs
import Tools.LinkFlowTotal
open Aeneas Aeneas.Std Result

/-! # A witness of `FlowL` (2026-12-11)

`flow_ok_sound` (`Tools/LinkFlowProofs.lean`) gives `FlowL` of a body the
Link_Checker's compiled flow check accepts. No body with an accepted
certificate had been evaluated in Lean, so `FlowL` had no closed instance.

Here the compiled check is evaluated on the smallest body there is: the
two bytes `70 47` at address 256, which are the one instruction `bx lr`
(a return), with the list of that instruction, no `it` mark, no function
that does not return, the height 0 before it and a frame of 0 bytes.
`witness_flow_ok` is the check's answer, `true`, computed through every
function it calls (the decoder on the halfword `0x4770` among them), and
`witness_FlowL` is `flow_ok_sound` of it.

The body is not one of the Kernel's: the witness shows the structure is
satisfiable and the check accepts a certificate, on the code as compiled.
Handwritten; no `sorry`. -/

namespace rsk_link
namespace FlowP

/-- Close what the rewriting leaves: nothing, or an equation that holds by computation. -/
macro "fin" : tactic => `(tactic| first | done | rfl)

theorem usize_add_eq (a b c : Usize) (h : a.val + b.val = c.val) :
    (a + b : Result Usize) = ok c := by
  have hs := UScalar.add_spec (x := a) (y := b) (by scalar_tac)
  obtain ⟨z, hz, hv⟩ := spec_returns hs
  rw [hz]; congr 1; scalar_tac

theorem usize_sub_eq (a b c : Usize) (h : a.val = c.val + b.val) :
    (a - b : Result Usize) = ok c := by
  have hs := UScalar.sub_spec (x := a) (y := b) (by scalar_tac)
  obtain ⟨z, hz, hv⟩ := spec_returns hs
  rw [hz]; congr 1; scalar_tac

theorem loop_done {α β : Type} {body : α → Result (ControlFlow α β)} {x : α} {y : β}
    (h : body x = ok (ControlFlow.done y)) : loop body x = ok y := by
  rw [loop, h]; simp only [bind_ok]

theorem loop_cont {α β : Type} {body : α → Result (ControlFlow α β)} {x x' : α}
    (h : body x = ok (ControlFlow.cont x')) : loop body x = loop body x' := by
  rw [loop, h]; simp only [bind_ok]

/-- The body: the two bytes of `bx lr`. -/
def wCode : Slice U8 := (alloc.vec.Vec.from [112#u8, 71#u8] (by scalar_tac)).slice

/-- Its one instruction: at 256, two bytes long, a return. -/
def wX : thumb.Insn := ⟨256#u32, 2#u32, thumb.Effect.Return⟩

def wInsns : alloc.vec.Vec thumb.Insn := alloc.vec.Vec.from [wX] (by scalar_tac)
def wCond : alloc.vec.Vec Bool := alloc.vec.Vec.from [false] (by scalar_tac)
def wNo : alloc.vec.Vec U32 := alloc.vec.Vec.from [] (by scalar_tac)
def wD : alloc.vec.Vec I64 := alloc.vec.Vec.from [0#i64] (by scalar_tac)

theorem w_len : Slice.len wCode = 2#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [wCode])

theorem w_ilen : alloc.vec.Vec.len wInsns = 1#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [wInsns])

theorem w_clen : alloc.vec.Vec.len wCond = 1#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [wCond])

theorem w_dlen : alloc.vec.Vec.len wD = 1#usize := by
  first | rfl | scalar_tac | (apply UScalar.eq_of_val_eq; simp [wD])

theorem w_ix : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice thumb.Insn) wInsns
    0#usize = ok wX := by
  first | rfl | simp [wInsns, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem w_cx : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice Bool) wCond
    0#usize = ok false := by
  first | rfl | simp [wCond, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem w_dx : alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice I64) wD
    0#usize = ok 0#i64 := by
  first | rfl | simp [wD, alloc.vec.Vec.index, alloc.vec.Vec.from]

theorem w_hw : flow_v.hw wCode 0#usize = ok 18288#u32 := by
  unfold flow_v.hw
  have i0 : Slice.index_usize wCode 0#usize = ok 112#u8 := by rfl
  have a1 := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have i1 : Slice.index_usize wCode 1#usize = ok 71#u8 := by rfl
  have c0 : UScalar.cast .U32 112#u8 = 112#u32 := by rfl
  have c1 : UScalar.cast .U32 71#u8 = 71#u32 := by rfl
  have sh : (71#u32 <<< 8#u32 : Result U32) = ok 18176#u32 := by rfl
  have o : (112#u32 ||| 18176#u32) = 18288#u32 := by rfl
  repeat (first | simp only [i0, a1, i1, c0, c1, sh, o, lift, bind_ok] | dsimp only | simp [i0, a1, i1, c0, c1, sh, o, lift, bind_ok])
  fin

theorem w_len_of : flow_v.len_of 18288#u32 = ok 2#u32 := by
  unfold flow_v.len_of
  have s : (18288#u32 >>> 11#u32 : Result U32) = ok 8#u32 := by rfl
  have n : ¬ (8#u32 ≥ 29#u32) := by scalar_tac
  repeat (first | simp only [s, bind_ok, if_neg n] | dsimp only | simp [s, bind_ok, if_neg n])
  fin

theorem w_sub : (256#u32 - 256#u32 : Result U32) = ok 0#u32 := by rfl

theorem w_off : UScalar.cast .Usize 0#u32 = 0#usize := by
  first | rfl | scalar_tac

theorem w_placed : flow_v.placed_check wCode 256#u32 wX = ok true := by
  unfold flow_v.placed_check
  have n0 : ¬ (wX.address < 256#u32) := by simp [wX]
  have n1 : ¬ (wX.len != 2#u32) = true := by simp [wX]
  have ea : wX.address = 256#u32 := rfl
  have el : wX.len = 2#u32 := rfl
  have n2 : ¬ (0#usize > 2#usize) := by scalar_tac
  have c2 : UScalar.cast .Usize 2#u32 = 2#usize := by first | rfl | scalar_tac
  have s2 := usize_sub_eq 2#usize 0#usize 2#usize (by scalar_tac)
  have n3 : ¬ (2#usize > 2#usize) := by scalar_tac
  repeat (first | simp only [if_neg n0, n1, ea, el, w_sub, w_off, w_len, lift, bind_ok, if_neg n2, c2, s2,
    if_neg n3, w_hw, w_len_of] | dsimp only | simp [if_neg n0, n1, ea, el, w_sub, w_off, w_len, lift, bind_ok, if_neg n2, c2, s2,
    if_neg n3, w_hw, w_len_of])
  fin

theorem w_halves : flow_v.halves wCode 256#u32 wX = ok (18288#u32, 0#u32) := by
  unfold flow_v.halves
  have ea : wX.address = 256#u32 := rfl
  have n : ¬ (wX.len = 4#u32) := by simp [wX]
  repeat (first | simp only [ea, w_sub, w_off, w_hw, lift, bind_ok, if_neg n] | dsimp only | simp [ea, w_sub, w_off, w_hw, lift, bind_ok, if_neg n])
  fin

theorem w_dec : thumb.decode16_static 18288#u16 256#u32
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

theorem w_decoded : flow_v.decoded_check wCode 256#u32 wX = ok true := by
  unfold flow_v.decoded_check
  have ea : wX.address = 256#u32 := rfl
  have el : wX.len = 2#u32 := rfl
  have ee : wX.effect = thumb.Effect.Return := rfl
  have n0 : ¬ (256#u32 ≥ 1073741824#u32) := by scalar_tac
  have n1 : ¬ (18288#u32 > 65535#u32) := by scalar_tac
  have n2 : ¬ (0#u32 > 65535#u32) := by scalar_tac
  have c : UScalar.cast .U16 18288#u32 = 18288#u16 := by rfl
  repeat (first | simp only [ea, el, ee, if_neg n0, w_halves, bind_ok, if_neg n1, if_neg n2, lift, c, if_true,
    flow_v.decode16_x, w_dec, flow_v.reads_check, flow_v.same_effect] | dsimp only | simp [ea, el, ee, if_neg n0, w_halves, bind_ok, if_neg n1, if_neg n2, lift, c, if_true,
    flow_v.decode16_x, w_dec, flow_v.reads_check, flow_v.same_effect])
  fin

theorem w_hard : flow_v.hard_of wX 18288#u32 0#u32 wNo = ok true := by
  unfold flow_v.hard_of
  rfl

theorem w_u64a : UScalar.cast .U64 256#u32 = 256#u64 := by first | rfl | scalar_tac
theorem w_u64l : UScalar.cast .U64 2#usize = 2#u64 := by first | rfl | scalar_tac
theorem w_u64b : UScalar.cast .U64 2#u32 = 2#u64 := by first | rfl | scalar_tac
theorem w_end : (256#u64 + 2#u64 : Result U64) = ok 258#u64 := by rfl

theorem w_fall : flow_v.fall_check wCode 256#u32 wInsns wCond wNo wD 0#usize 0#i64 = ok true := by
  unfold flow_v.fall_check
  have ea : wX.address = 256#u32 := rfl
  have el : wX.len = 2#u32 := rfl
  repeat (first | simp only [w_ix, bind_ok, lift, w_u64a, w_len, w_u64l, w_end, w_halves, ea, el, w_u64b, w_cx,
    w_hard, if_true] | dsimp only | simp [w_ix, bind_ok, lift, w_u64a, w_len, w_u64l, w_end, w_halves, ea, el, w_u64b, w_cx,
    w_hard, if_true])
  fin

theorem w_branch : flow_v.branch_check wCode 256#u32 wInsns wD 0#usize 0#i64 = ok true := by
  unfold flow_v.branch_check
  have s := usize_sub_eq 1#usize 1#usize 0#usize (by scalar_tac)
  have n : ¬ (0#usize < 0#usize) := by scalar_tac
  have ee : wX.effect = thumb.Effect.Return := rfl
  repeat (first | simp only [w_ix, bind_ok, lift, w_u64a, w_len, w_u64l, w_end, w_ilen, s, if_neg n, ee] | dsimp only | simp [w_ix, bind_ok, lift, w_u64a, w_len, w_u64l, w_end, w_ilen, s, if_neg n, ee])
  fin

theorem w_node : flow_v.node_check wCode 256#u32 wInsns wCond wNo wD 0#u32 0#usize = ok true := by
  unfold flow_v.node_check
  have ee : wX.effect = thumb.Effect.Return := rfl
  have ng : (-. flow_v.BIG : Result I64) = ok (-1099511627776)#i64 := by
    unfold flow_v.BIG; rfl
  have n1 : ¬ (0#i64 < (-1099511627776)#i64) := by scalar_tac
  have n2 : ¬ (0#i64 > flow_v.BIG) := by unfold flow_v.BIG; scalar_tac
  have z : (0#i64 + 0#i64 : Result I64) = ok 0#i64 := by rfl
  have hc : UScalar.hcast .I64 0#u32 = 0#i64 := by first | rfl | scalar_tac
  have n3 : ¬ (0#i64 > 0#i64) := by scalar_tac
  have dl : flow_v.delta_of thumb.Effect.Return false = ok 0#i64 := by
    unfold flow_v.delta_of; rfl
  repeat (first | simp only [w_ix, bind_ok, w_placed, if_true, w_decoded, w_dx, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, w_cx, dl, w_fall, w_branch] | dsimp only | simp [w_ix, bind_ok, w_placed, if_true, w_decoded, w_dx, ng, if_neg n1, if_neg n2, ee, z,
    lift, hc, if_neg n3, w_cx, dl, w_fall, w_branch])
  fin

theorem w_nodes : flow_v.nodes_check wCode 256#u32 wInsns wCond wNo wD 0#u32 = ok true := by
  unfold flow_v.nodes_check flow_v.nodes_check_loop
  rw [w_ilen]
  have a := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have b0 : flow_v.nodes_check_loop.body wCode 256#u32 wInsns wCond wNo wD 0#u32 1#usize 0#usize
      = ok (ControlFlow.cont 1#usize) := by
    unfold flow_v.nodes_check_loop.body
    have l : (0#usize < 1#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, w_node, bind_ok, if_true, a] | dsimp only | simp [if_pos l, w_node, bind_ok, if_true, a])
    fin
  have b1 : flow_v.nodes_check_loop.body wCode 256#u32 wInsns wCond wNo wD 0#u32 1#usize 1#usize
      = ok (ControlFlow.done true) := by
    unfold flow_v.nodes_check_loop.body
    have l : ¬ (1#usize < 1#usize) := by scalar_tac
    repeat (first | simp only [if_neg l] | dsimp only | simp [if_neg l])
    fin
  rw [loop_cont b0, loop_done b1]

theorem w_order : flow_v.order_check wInsns = ok true := by
  unfold flow_v.order_check flow_v.order_check_loop
  rw [w_ilen]
  have s := usize_sub_eq 1#usize 1#usize 0#usize (by scalar_tac)
  have b : flow_v.order_check_loop.body wInsns 1#usize 0#usize = ok (ControlFlow.done true) := by
    unfold flow_v.order_check_loop.body
    have l : ¬ (0#usize < 0#usize) := by scalar_tac
    repeat (first | simp only [s, bind_ok, if_neg l] | dsimp only | simp [s, bind_ok, if_neg l])
    fin
  rw [loop_done b]

theorem w_it : flow_v.it_check wCode 256#u32 wInsns wCond 0#usize = ok true := by
  unfold flow_v.it_check
  have el : wX.len = 2#u32 := rfl
  have a : (18288#u32 &&& 65280#u32) = 18176#u32 := by rfl
  have n : ¬ (18176#u32 = 48896#u32) := by decide
  repeat (first | simp only [w_ix, bind_ok, w_halves, el, if_true, lift, a, if_neg n] | dsimp only | simp [w_ix, bind_ok, w_halves, el, if_true, lift, a, if_neg n])
  fin

theorem w_marks : flow_v.marks_check wCode 256#u32 wInsns wCond = ok true := by
  unfold flow_v.marks_check flow_v.marks_check_loop
  rw [w_ilen]
  have a := usize_add_eq 0#usize 1#usize 1#usize (by scalar_tac)
  have b0 : flow_v.marks_check_loop.body wCode 256#u32 wInsns wCond 1#usize 0#usize
      = ok (ControlFlow.cont 1#usize) := by
    unfold flow_v.marks_check_loop.body
    have l : (0#usize < 1#usize) := by scalar_tac
    repeat (first | simp only [if_pos l, w_it, bind_ok, if_true, a] | dsimp only | simp [if_pos l, w_it, bind_ok, if_true, a])
    fin
  have b1 : flow_v.marks_check_loop.body wCode 256#u32 wInsns wCond 1#usize 1#usize
      = ok (ControlFlow.done true) := by
    unfold flow_v.marks_check_loop.body
    have l : ¬ (1#usize < 1#usize) := by scalar_tac
    repeat (first | simp only [if_neg l] | dsimp only | simp [if_neg l])
    fin
  rw [loop_cont b0, loop_done b1]

/-- **The compiled flow check accepts the body `bx lr` with its
certificate.** -/
theorem witness_flow_ok : flow_v.flow_ok wCode 256#u32 wInsns wCond wNo wD 0#u32 = ok true := by
  unfold flow_v.flow_ok
  have n0 : ¬ (1#usize < 1#usize) := by scalar_tac
  have n1 : ¬ ((1#usize != 1#usize) = true) := by simp
  have cm : UScalar.cast .U64 core.num.U32.MAX = 4294967295#u64 := by
    first | rfl | scalar_tac
  have n2 : ¬ (2#u64 > 4294967295#u64) := by scalar_tac
  have n3 : ¬ (258#u64 > 4294967295#u64) := by scalar_tac
  have ea : wX.address = 256#u32 := rfl
  have n4 : ¬ ((256#u32 != 256#u32) = true) := by simp
  have n5 : ¬ ((0#i64 != 0#i64) = true) := by simp
  repeat (first | simp only [w_ilen, w_clen, w_dlen, if_neg n0, n1, w_len, lift, bind_ok, w_u64l, cm, if_neg n2,
    w_u64a, w_end, if_neg n3, w_ix, ea, n4, w_dx, n5, w_order, if_true, w_nodes, w_marks] | dsimp only | simp [w_ilen, w_clen, w_dlen, if_neg n0, n1, w_len, lift, bind_ok, w_u64l, cm, if_neg n2,
    w_u64a, w_end, if_neg n3, w_ix, ea, n4, w_dx, n5, w_order, if_true, w_nodes, w_marks])
  fin

/-- **`FlowL` has an instance**: of the body `bx lr` and the certificate the
compiled check accepts. -/
theorem witness_FlowL : FlowL wCode 256#u32 wInsns.val wCond.val wNo wD.val 0#u32 :=
  flow_ok_sound witness_flow_ok

end FlowP
end rsk_link
