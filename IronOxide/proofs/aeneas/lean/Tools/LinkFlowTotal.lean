import Tools.LinkFlowProofs
import Tools.LinkThumbProofs32
open Aeneas Aeneas.Std Result

/-! # The compiled flow check returns (2026-11-27)

`Tools/LinkFlowProofs.lean` proves what the compiled `flow_v::flow_ok`'s
true says. This file proves that it returns for every input
(`flow_ok_total`): no index out of range and no arithmetic out of its
type, in any of the twenty functions under it, each under what its caller
has checked (the lengths of the marks and heights, the body's end within
32 bits, the instruction placed, the table's bounds and alignment). With
the other file: `flow_ok_spec`, the function returns and its true is
`FlowL`. Handwritten; no `sorry`. -/

namespace rsk_link
namespace FlowP

theorem spec_returns {α} {x : Result α} {p : α → Prop} (h : x ⦃ p ⦄) :
    ∃ r, x = ok r ∧ p r := by
  cases x with
  | ret v => exact ⟨v, rfl, (WP.spec_ok v).mp h⟩
  | vis e k => exact absurd h (by simp [WP.spec_vis])
  | div => exact absurd h (by simp [WP.spec_div])

/-- A function that returns, with what its result says. -/
theorem spec_of_total {α} {x : Result α} {P : α → Prop} (ht : x ⦃ _ => True ⦄)
    (h : ∀ r, x = ok r → P r) : x ⦃ P ⦄ := by
  obtain ⟨r, hr, _⟩ := spec_returns ht
  rw [hr]
  exact (WP.spec_ok r).mpr (h r hr)

theorem tt {α} (x : α) : (ok x : Result α) ⦃ _ => True ⦄ := (WP.spec_ok x).mpr trivial

/-- A bind whose first part returns: the first part, then the rest for any
value of it. -/
macro "mbind" : tactic =>
  `(tactic| refine WP.spec_bind (Pₘ := fun _ => True) ?_ (fun _ _ => ?_))

@[step] theorem hw_t (code : Slice U8) (off : Usize) (h : off.val + 1 < code.val.length) :
    flow_v.hw code off ⦃ _ => True ⦄ := by
  unfold flow_v.hw
  step*

@[step] theorem len_of_t (h : U32) : flow_v.len_of h ⦃ r => r.val = 2 ∨ r.val = 4 ⦄ := by
  unfold flow_v.len_of
  step*

/-- `placed_check` returns, and its true is `PlacedL`. -/
@[step] theorem placed_check_s (code : Slice U8) (base : U32) (x : thumb.Insn) :
    flow_v.placed_check code base x ⦃ b => b = true → PlacedL code base x ⦄ := by
  refine spec_of_total ?_ (fun r hr hb => placed_check_ok (hb ▸ hr))
  unfold flow_v.placed_check
  step*

@[step] theorem halves_t (code : Slice U8) (base : U32) (x : thumb.Insn)
    (hp : PlacedL code base x) : flow_v.halves code base x ⦃ _ => True ⦄ := by
  obtain ⟨h1, h2, h3, _⟩ := hp
  unfold flow_v.halves
  step*
  all_goals (rw [off_post, U32.cast_Usize_val_eq]; omega)

@[step] theorem same_class_t (a b : thumb.FpClass) : flow_v.same_class a b ⦃ _ => True ⦄ := by
  unfold flow_v.same_class
  cases a <;> cases b <;> exact tt _

@[step] theorem same_effect_t (a b : thumb.Effect) : flow_v.same_effect a b ⦃ _ => True ⦄ := by
  unfold flow_v.same_effect
  cases a <;> cases b <;> first | exact tt _ | step*

@[step] theorem reads_check_t (d : thumb.Decoded) (e : thumb.Effect) :
    flow_v.reads_check d e ⦃ _ => True ⦄ := by
  unfold flow_v.reads_check
  cases d
  · step*
  · cases e <;> exact tt _

@[step] theorem decoded_check_t (code : Slice U8) (base : U32) (x : thumb.Insn)
    (hp : PlacedL code base x) : flow_v.decoded_check code base x ⦃ _ => True ⦄ := by
  unfold flow_v.decoded_check
  split
  · exact tt _
  rename_i ha
  have hpc : x.address.val < 1073741824 := by scalar_tac
  step as ⟨ h1, h2 ⟩
  split
  · exact tt _
  split
  · exact tt _
  split
  · simp only [lift, bind_ok]
    unfold flow_v.decode16_x
    refine WP.spec_bind (Pₘ := fun _ => True)
      (WP.spec_mono (decode16_spec _ x.address hpc) (fun _ _ => trivial)) (fun d _ => ?_)
    exact reads_check_t d x.effect
  · simp only [lift, bind_ok]
    unfold flow_v.decode32_x
    refine WP.spec_bind (Pₘ := fun _ => True)
      (WP.spec_mono (decode32_spec _ _ x.address hpc) (fun _ _ => trivial)) (fun d _ => ?_)
    exact reads_check_t d x.effect

@[step] theorem has_t (v : alloc.vec.Vec U32) (c : U32) : flow_v.has v c ⦃ _ => True ⦄ := by
  unfold flow_v.has flow_v.has_loop
  apply loop.spec_decr_nat (fun (i : Usize) => v.val.length - i.val) (fun _ => True)
  · intro i _
    unfold flow_v.has_loop.body
    step*
  · trivial

@[step] theorem hard_of_t (x : thumb.Insn) (h1 h2 : U32) (noreturn : alloc.vec.Vec U32) :
    flow_v.hard_of x h1 h2 noreturn ⦃ _ => True ⦄ := by
  unfold flow_v.hard_of
  cases x.effect <;> step*

theorem delta_of_t (e : thumb.Effect) (c : Bool) : flow_v.delta_of e c ⦃ _ => True ⦄ := by
  unfold flow_v.delta_of
  cases e <;> try exact (WP.spec_ok _).mpr trivial
  case SpUp n =>
    cases c
    · simp only [Bool.false_eq_true, ite_false, lift, bind_ok]
      have hne : ((UScalar.hcast .I64 n).val : Int) ≠ IScalar.min .I64 := by
        rw [hcast64]; scalar_tac
      exact WP.spec_mono (IScalar.neg_step _ hne) (fun _ _ => trivial)
    · exact (WP.spec_ok _).mpr trivial

/-- `delta_of` returns a value of 33 bits. -/
@[step] theorem delta_of_s (e : thumb.Effect) (c : Bool) :
    flow_v.delta_of e c ⦃ r => -4294967295 ≤ r.val ∧ r.val ≤ 4294967295 ⦄ := by
  refine spec_of_total (delta_of_t e c) (fun r hr => ?_)
  rw [delta_of_ok hr]
  cases e <;> simp only [deltaL] <;> (try split) <;> scalar_tac

@[step] theorem lands_at_t (insns : alloc.vec.Vec thumb.Insn) (d : alloc.vec.Vec I64) (t : U32)
    (need : I64) (j : Usize) (hd : d.val.length = insns.val.length) :
    flow_v.lands_at insns d t need j ⦃ _ => True ⦄ := by
  unfold flow_v.lands_at
  step*

@[step] theorem lands_check_t (insns : alloc.vec.Vec thumb.Insn) (d : alloc.vec.Vec I64) (t : U32)
    (need : I64) (hint : Usize) (hd : d.val.length = insns.val.length) :
    flow_v.lands_check insns d t need hint ⦃ _ => True ⦄ := by
  unfold flow_v.lands_check
  step as ⟨ found ⟩
  unfold flow_v.lands_check_loop
  apply loop.spec_decr_nat (fun (s : Bool × Usize) => insns.val.length - s.2.val) (fun _ => True)
  · intro s _
    obtain ⟨f, j⟩ := s
    dsimp only
    unfold flow_v.lands_check_loop.body
    step*
  · trivial

@[step] theorem slot_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (d : alloc.vec.Vec I64) (a : U32) (wide : Bool) (lim pos : U32) (need : I64)
    (hd : d.val.length = insns.val.length) (hend : base.val + code.val.length ≤ 4294967295)
    (hb : base.val ≤ pos.val) (hpl : pos.val < lim.val)
    (hle : lim.val ≤ base.val + code.val.length) (hw : wide = true → pos.val + 2 ≤ lim.val) :
    flow_v.slot_check code base insns d a wide lim pos need ⦃ _ => True ⦄ := by
  unfold flow_v.slot_check
  have c2 := len64 code
  cases wide
  · simp only [Bool.false_eq_true, ↓reduceIte]
    step*
    by_cases hx : x = lim <;> simp only [hx, ↓reduceIte, lift, bind_ok] <;> step*
  · simp only [↓reduceIte]
    have := hw rfl
    step*

@[step] theorem table_loop_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (d : alloc.vec.Vec I64) (lim a : U32) (wide : Bool) (sz : U32) (need : I64) (pos : U32)
    (good : Bool)
    (hd : d.val.length = insns.val.length) (hend : base.val + code.val.length ≤ 4294967295)
    (hsz : sz.val = if wide = true then 2 else 1)
    (hle : lim.val ≤ base.val + code.val.length)
    (hb : base.val ≤ pos.val) (hp : pos.val ≤ lim.val) (hal : (lim.val - pos.val) % sz.val = 0) :
    flow_v.table_check_loop code base insns d lim a wide sz need pos good ⦃ _ => True ⦄ := by
  unfold flow_v.table_check_loop
  apply loop.spec_decr_nat (fun (s : U32 × Bool) => lim.val - s.1.val)
    (fun s => base.val ≤ s.1.val ∧ s.1.val ≤ lim.val ∧ (lim.val - s.1.val) % sz.val = 0)
  · intro s hs
    obtain ⟨p, g⟩ := s
    obtain ⟨i1, i2, i3⟩ := hs
    dsimp only at i1 i2 i3 ⊢
    unfold flow_v.table_check_loop.body
    have hsz12 : sz.val = 1 ∨ sz.val = 2 := by rw [hsz]; split <;> simp
    by_cases hlt : p.val < lim.val
    · have hlt' : p < lim := by scalar_tac
      simp only [hlt', ite_true]
      cases g
      · simp only [Bool.false_eq_true, ite_false]
        exact (WP.spec_ok _).mpr trivial
      · simp only [ite_true]
        have hstep : p.val + sz.val ≤ lim.val := by
          rcases hsz12 with e | e <;> rw [e] at i3 ⊢ <;> omega
        have hw : wide = true → p.val + 2 ≤ lim.val := by
          intro hwt
          rw [hwt] at hsz
          simp only [ite_true] at hsz
          omega
        step as ⟨ g1 ⟩
        step as ⟨ p1, hp1 ⟩
        refine ⟨by omega, by omega, ?_, ?_⟩
        · rcases hsz12 with e | e <;> rw [e] at i3 hp1 ⊢ <;> omega
        · rcases hsz12 with e | e <;> omega
    · have hlt' : ¬ p < lim := by scalar_tac
      simp only [hlt', ite_false]
      exact (WP.spec_ok _).mpr trivial
  · exact ⟨hb, hp, hal⟩

@[step] theorem table_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (d : alloc.vec.Vec I64) (i : Usize) (lim : U32)
    (hd : d.val.length = insns.val.length) (hend : base.val + code.val.length ≤ 4294967295)
    (hi : i.val < insns.val.length) (hp : PlacedL code base (insns.val[i.val]!)) :
    flow_v.table_check code base insns d i lim ⦃ _ => True ⦄ := by
  unfold flow_v.table_check
  have c2 := len64 code
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[i.val]! := by
    rw [hx]; exact (getElem!_pos insns.val i.val hi).symm
  subst ex
  have hbase := hp.1
  step as ⟨ h1, h2 ⟩
  split
  · exact (WP.spec_ok _).mpr trivial
  split
  · exact (WP.spec_ok _).mpr trivial
  step*
  by_cases hs : (i8 != 0#u32) = true <;> simp only [hs, ↓reduceIte, Bool.false_eq_true, bind_ok] <;> step*

@[step] theorem fall_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (i : Usize) (need : I64)
    (hd : d.val.length = insns.val.length) (hc : cond.val.length = insns.val.length)
    (hend : base.val + code.val.length ≤ 4294967295)
    (hi : i.val < insns.val.length) (hp : PlacedL code base (insns.val[i.val]!)) :
    flow_v.fall_check code base insns cond noreturn d i need ⦃ _ => True ⦄ := by
  unfold flow_v.fall_check
  have c2 := len64 code
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[i.val]! := by
    rw [hx]; exact (getElem!_pos insns.val i.val hi).symm
  subst ex
  step*
  mbind
  · split <;> step*
  split
  · exact tt _
  mbind
  · cases (insns.val[i.val]!).effect <;> exact tt _
  step*
  mbind
  · split <;> step*
  step*

@[step] theorem branch_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (d : alloc.vec.Vec I64) (i : Usize) (need : I64)
    (hd : d.val.length = insns.val.length) (hend : base.val + code.val.length ≤ 4294967295)
    (hi : i.val < insns.val.length) (hp : PlacedL code base (insns.val[i.val]!)) :
    flow_v.branch_check code base insns d i need ⦃ _ => True ⦄ := by
  unfold flow_v.branch_check
  have c2 := len64 code
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[i.val]! := by
    rw [hx]; exact (getElem!_pos insns.val i.val hi).symm
  subst ex
  step*
  mbind
  · split <;> step*
  cases he : (insns.val[i.val]!).effect <;> simp only [] <;> step*

@[step] theorem node_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (frame : U32) (i : Usize)
    (hd : d.val.length = insns.val.length) (hc : cond.val.length = insns.val.length)
    (hend : base.val + code.val.length ≤ 4294967295) (hi : i.val < insns.val.length) :
    flow_v.node_check code base insns cond noreturn d frame i ⦃ _ => True ⦄ := by
  unfold flow_v.node_check
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[i.val]! := by
    rw [hx]; exact (getElem!_pos insns.val i.val hi).symm
  subst ex
  step as ⟨ b, hb ⟩
  cases b
  · simp only [Bool.false_eq_true, ↓reduceIte]
    exact tt _
  · have hp := hb rfl
    simp only [↓reduceIte]
    have hbig := big_val
    step as ⟨ bd ⟩
    cases bd
    · simp only [Bool.false_eq_true, ↓reduceIte]
      exact tt _
    simp only [↓reduceIte]
    step*
    refine WP.spec_bind (Pₘ := fun p : thumb.Effect × I64 => 0 ≤ p.2.val ∧ p.2.val ≤ 4294967295)
      ?_ (fun p hp2 => ?_)
    · cases (insns.val[i.val]!).effect <;> simp only [lift, bind_ok, WP.spec_ok] <;>
        first
        | exact ⟨by decide, by decide⟩
        | (rw [hcast64]; scalar_tac)
    obtain ⟨e, dn⟩ := p
    dsimp only at hp2 ⊢
    step*

/-- `node_check` returns, and its true is `NodeOk`. -/
theorem node_check_s (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (frame : U32) (i : Usize)
    (hd : d.val.length = insns.val.length) (hc : cond.val.length = insns.val.length)
    (hend : base.val + code.val.length ≤ 4294967295) (hi : i.val < insns.val.length) :
    flow_v.node_check code base insns cond noreturn d frame i
      ⦃ b => b = true → NodeOk code base insns.val cond.val noreturn d.val frame i.val ∧
        DecodedL code base (insns.val[i.val]!) ⦄ :=
  spec_of_total (node_check_t code base insns cond noreturn d frame i hd hc hend hi)
    (fun _ hr hb => node_check_ok hd hc hend hi (hb ▸ hr))

/-- `nodes_check` returns, and its true is `NodeOk` of every instruction. -/
@[step] theorem nodes_check_s (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (frame : U32)
    (hd : d.val.length = insns.val.length) (hc : cond.val.length = insns.val.length)
    (hend : base.val + code.val.length ≤ 4294967295) :
    flow_v.nodes_check code base insns cond noreturn d frame
      ⦃ b => b = true → ∀ k, k < insns.val.length →
        NodeOk code base insns.val cond.val noreturn d.val frame k ∧
          DecodedL code base (insns.val[k]!) ⦄ := by
  refine spec_of_total ?_ (fun _ hr hb => nodes_check_ok hd hc hend (hb ▸ hr))
  unfold flow_v.nodes_check flow_v.nodes_check_loop
  dsimp only
  apply loop.spec_decr_nat (fun (i : Usize) => insns.val.length - i.val) (fun _ => True)
  · intro i _
    unfold flow_v.nodes_check_loop.body
    have hvl : (alloc.vec.Vec.len insns).val = insns.val.length := by simp [alloc.vec.Vec.len]
    by_cases hlt : i.val < insns.val.length
    · have hlt' : i < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_true]
      step as ⟨ b ⟩
      cases b
      · simp only [Bool.false_eq_true, ↓reduceIte]; simp [WP.spec_ok]
      · simp only [↓reduceIte]
        step*
    · have hlt' : ¬ i < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_false]
      simp [WP.spec_ok]
  · trivial

@[step] theorem order_check_t (insns : alloc.vec.Vec thumb.Insn) (hn : 1 ≤ insns.val.length) :
    flow_v.order_check insns ⦃ _ => True ⦄ := by
  unfold flow_v.order_check flow_v.order_check_loop
  dsimp only
  apply loop.spec_decr_nat (fun (i : Usize) => insns.val.length - i.val) (fun _ => True)
  · intro i _
    unfold flow_v.order_check_loop.body
    have hvl : (alloc.vec.Vec.len insns).val = insns.val.length := by simp [alloc.vec.Vec.len]
    step*
  · trivial

@[step] theorem ctl_of_t (e : thumb.Effect) : flow_v.ctl_of e ⦃ _ => True ⦄ := by
  rw [ctl_of_ok]; exact tt _

@[step] theorem calm_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (j : Usize) (last : Bool)
    (hc : cond.val.length = insns.val.length) (hj : j.val < insns.val.length)
    (hp : PlacedL code base (insns.val[j.val]!)) :
    flow_v.calm_check code base insns cond j last ⦃ _ => True ⦄ := by
  unfold flow_v.calm_check
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[j.val]! := by
    rw [hx]; exact (getElem!_pos insns.val j.val hj).symm
  subst ex
  step*

@[step] theorem marked_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (q : U64) (last : Bool)
    (hc : cond.val.length = insns.val.length)
    (hpl : ∀ k, k < insns.val.length → PlacedL code base (insns.val[k]!)) :
    flow_v.marked code base insns cond q last ⦃ _ => True ⦄ := by
  unfold flow_v.marked flow_v.marked_loop
  apply loop.spec_decr_nat (fun (j : Usize) => insns.val.length - j.val) (fun _ => True)
  · intro j _
    unfold flow_v.marked_loop.body
    have hvl : (alloc.vec.Vec.len insns).val = insns.val.length := by simp [alloc.vec.Vec.len]
    by_cases hlt : j.val < insns.val.length
    · have hlt' : j < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_true]
      have := hpl j.val hlt
      step*
    · have hlt' : ¬ j < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_false]
      simp [WP.spec_ok]
  · trivial

theorem usize_of_u64 (code : Slice U8) (x : U64) (h : x.val < code.val.length) :
    (UScalar.cast .Usize x).val = x.val := by
  have e : (UScalar.cast .Usize x).val = x.val % 2 ^ System.Platform.numBits :=
    UScalar.cast_val_eq .Usize x
  have hq := (Slice.len code).hBounds
  simp only [UScalarTy.numBits] at hq
  have hsl : (Slice.len code).val = code.val.length := by simp
  rw [e, Nat.mod_eq_of_lt (by omega)]

@[step] theorem it_loop_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (count : Usize) (q : U64) (m : Usize)
    (hc : cond.val.length = insns.val.length) (hcount : count.val ≤ 4)
    (hpl : ∀ k, k < insns.val.length → PlacedL code base (insns.val[k]!))
    (hq : q.val ≤ 4294967295 + 2 + 4 * m.val) :
    flow_v.it_check_loop code base insns cond count q m ⦃ _ => True ⦄ := by
  unfold flow_v.it_check_loop
  apply loop.spec_decr_nat (fun (s : U64 × Usize) => count.val - s.2.val)
    (fun s => s.1.val ≤ 4294967295 + 2 + 4 * s.2.val)
  · intro s hs
    obtain ⟨q1, m1⟩ := s
    dsimp only at hs ⊢
    unfold flow_v.it_check_loop.body
    have c2 := len64 code
    by_cases hlt : m1.val < count.val
    · have hlt' : m1 < count := by scalar_tac
      simp only [hlt', ite_true]
      step as ⟨ i0, hi0 ⟩
      step as ⟨ b ⟩
      cases b
      · simp only [Bool.false_eq_true, ↓reduceIte]; simp [WP.spec_ok]
      · simp only [↓reduceIte]
        step*
        refine WP.spec_bind (Pₘ := fun st : U64 => st.val = 2 ∨ st.val = 4) ?_ (fun st hst => ?_)
        · (step*)
          · have h35 : i4.val < i6.val := by scalar_tac
            rw [i6_post, c2] at h35
            rw [i2_post] at i3_post
            rw [i7_post] at i8_post
            have h7 : i8.val + 1 < code.val.length := by omega
            rw [i9_post, usize_of_u64 code i8 (by omega)]
            exact h7
        · (step*)
          all_goals (rcases hst with e | e <;> scalar_tac)
    · have hlt' : ¬ m1 < count := by scalar_tac
      simp only [hlt', ite_false]
      simp [WP.spec_ok]
  · exact hq

@[step] theorem it_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (p : Usize)
    (hc : cond.val.length = insns.val.length) (hp : p.val < insns.val.length)
    (hpl : ∀ k, k < insns.val.length → PlacedL code base (insns.val[k]!)) :
    flow_v.it_check code base insns cond p ⦃ _ => True ⦄ := by
  have hpp := hpl p.val hp
  unfold flow_v.it_check
  step as ⟨ x, hx ⟩
  have ex : x = insns.val[p.val]! := by
    rw [hx]; exact (getElem!_pos insns.val p.val hp).symm
  subst ex
  step as ⟨ h1, h2 ⟩
  split
  · simp only [lift, bind_ok]
    split
    · split
      · refine WP.spec_bind (Pₘ := fun c : Usize => c.val ≤ 4) ?_ (fun count hcount => ?_)
        · split
          · exact (WP.spec_ok _).mpr (by decide)
          · split
            · exact (WP.spec_ok _).mpr (by decide)
            · split
              · exact (WP.spec_ok _).mpr (by decide)
              · exact (WP.spec_ok _).mpr (by decide)
        · (step*)
      · exact tt _
    · exact tt _
  · exact tt _

@[step] theorem marks_check_t (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool)
    (hc : cond.val.length = insns.val.length)
    (hpl : ∀ k, k < insns.val.length → PlacedL code base (insns.val[k]!)) :
    flow_v.marks_check code base insns cond ⦃ _ => True ⦄ := by
  unfold flow_v.marks_check flow_v.marks_check_loop
  dsimp only
  apply loop.spec_decr_nat (fun (p : Usize) => insns.val.length - p.val) (fun _ => True)
  · intro p _
    unfold flow_v.marks_check_loop.body
    have hvl : (alloc.vec.Vec.len insns).val = insns.val.length := by simp [alloc.vec.Vec.len]
    by_cases hlt : p.val < insns.val.length
    · have hlt' : p < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_true]
      step as ⟨ b ⟩
      cases b
      · simp only [Bool.false_eq_true, ↓reduceIte]; simp [WP.spec_ok]
      · simp only [↓reduceIte]
        step*
    · have hlt' : ¬ p < alloc.vec.Vec.len insns := by scalar_tac
      simp only [hlt', ite_false]
      simp [WP.spec_ok]
  · trivial

/-- **The compiled `flow_ok` returns for every input.** -/
theorem flow_ok_total (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (frame : U32) : flow_v.flow_ok code base insns cond noreturn d frame ⦃ _ => True ⦄ := by
  unfold flow_v.flow_ok
  dsimp only
  have hvl : (alloc.vec.Vec.len insns).val = insns.val.length := by simp [alloc.vec.Vec.len]
  have hcl : (alloc.vec.Vec.len cond).val = cond.val.length := by simp [alloc.vec.Vec.len]
  have hdl : (alloc.vec.Vec.len d).val = d.val.length := by simp [alloc.vec.Vec.len]
  have c2 := len64 code
  split
  · exact tt _
  rename_i hn1
  have hn : 1 ≤ insns.val.length := by
    have : ¬ (alloc.vec.Vec.len insns).val < 1 := by clear * - hn1; scalar_tac
    omega
  split
  · exact tt _
  rename_i hc0
  have hc : cond.val.length = insns.val.length := by
    have : alloc.vec.Vec.len cond = alloc.vec.Vec.len insns :=
      Decidable.byContradiction fun hne => hc0 (bne_iff_ne.mpr hne)
    rw [← hcl, ← hvl, this]
  split
  · exact tt _
  rename_i hd0
  have hd : d.val.length = insns.val.length := by
    have : alloc.vec.Vec.len d = alloc.vec.Vec.len insns :=
      Decidable.byContradiction fun hne => hd0 (bne_iff_ne.mpr hne)
    rw [← hdl, ← hvl, this]
  have hm : (UScalar.cast .U64 core.num.U32.MAX).val = 4294967295 := by
    rw [U32.cast_U64_val_eq]; rfl
  simp only [lift, bind_ok]
  split
  · exact tt _
  rename_i hbig
  have hcl2 : code.val.length ≤ 4294967295 := by
    have : ¬ (UScalar.cast .U64 (Slice.len code)).val > (UScalar.cast .U64 core.num.U32.MAX).val := by
      clear * - hbig; scalar_tac
    omega
  have c1 : (UScalar.cast .U64 base).val = base.val := U32.cast_U64_val_eq _
  step as ⟨ i8, hi8 ⟩
  split
  · exact tt _
  rename_i hfit
  have hend : base.val + code.val.length ≤ 4294967295 := by
    have : ¬ i8.val > (UScalar.cast .U64 core.num.U32.MAX).val := by clear * - hfit; scalar_tac
    omega
  step as ⟨ x0 ⟩
  split
  · exact tt _
  step as ⟨ d0 ⟩
  split
  · exact tt _
  step as ⟨ b ⟩
  cases b
  · simp only [Bool.false_eq_true, ↓reduceIte]; exact tt _
  simp only [↓reduceIte]
  step as ⟨ b1, hb1 ⟩
  cases b1
  · simp only [Bool.false_eq_true, ↓reduceIte]; exact tt _
  simp only [↓reduceIte]
  exact marks_check_t code base insns cond hc (fun k hk => (hb1 rfl k hk).1.1)

/-- **The compiled `flow_ok` returns, and its true is `FlowL`.** -/
theorem flow_ok_spec (code : Slice U8) (base : U32) (insns : alloc.vec.Vec thumb.Insn)
    (cond : alloc.vec.Vec Bool) (noreturn : alloc.vec.Vec U32) (d : alloc.vec.Vec I64)
    (frame : U32) :
    flow_v.flow_ok code base insns cond noreturn d frame
      ⦃ r => r = true → FlowL code base insns.val cond.val noreturn d.val frame ⦄ :=
  spec_of_total (flow_ok_total code base insns cond noreturn d frame)
    (fun _ hr hb => flow_ok_sound (hb ▸ hr))

theorem sidx_lt {code : Slice U8} {i : Usize} {x : U8}
    (h : Slice.index_usize code i = ok x) : i.val < code.val.length := by
  unfold Slice.index_usize at h
  split at h
  · simp at h
  · rename_i y hy
    simp only [Slice.getElem?_Usize_eq] at hy
    exact (List.getElem?_eq_some_iff.mp hy).1

/-- The halfword the compiled reader returns is below 2^16. -/
theorem hw_lt {code : Slice U8} {off : Usize} {h : U32} (hh : flow_v.hw code off = ok h) :
    h.val < 65536 := by
  have hin : off.val + 1 < code.val.length := by
    unfold flow_v.hw at hh
    simp only [bind_eq_ok, lift, bind_ok] at hh
    obtain ⟨_, _, i2, hi2, _, hi3, _⟩ := hh
    have := sidx_lt hi3
    have e := uadd hi2
    have o1 : (1#usize).val = 1 := rfl
    omega
  have hs : flow_v.hw code off ⦃ r => r.val < 65536 ⦄ := by
    unfold flow_v.hw
    step*
    have e1 : i1.val = i.val := by rw [i1_post]; exact U8.cast_U32_val_eq i
    have e4 : i4.val = i3.val := by rw [i4_post]; exact U8.cast_U32_val_eq i3
    have b1 : i.val < 256 := by scalar_tac
    have b3 : i3.val < 256 := by scalar_tac
    have hsz : U32.size = 4294967296 := by scalar_tac
    have e5 : i5.val = i4.val * 256 := by
      rw [i5_post, Nat.shiftLeft_eq, hsz]
      omega
    have ho : (i1 ||| i5).val = i1.val ||| i5.val := UScalar.val_or i1 i5
    rw [ho]
    exact Nat.or_lt_two_pow (n := 16) (by omega) (by omega)
  exact of_spec (P := fun r : U32 => r.val < 65536) hs hh

/-- Both halfwords `halves` returns are below 2^16. -/
theorem halves_lt {code : Slice U8} {base : U32} {x : thumb.Insn} {h1 h2 : U32}
    (h : flow_v.halves code base x = ok (h1, h2)) : h1.val < 65536 ∧ h2.val < 65536 := by
  unfold flow_v.halves at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨i, _, a, ha, h⟩ := h
  try dsimp only at h
  split at h
  · simp only [bind_eq_ok] at h
    obtain ⟨i1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨i2, _, b, hb, h⟩ := h
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (ok_inj h)
      exact ⟨hw_lt ha, hw_lt hb⟩
    · obtain ⟨rfl, rfl⟩ := Prod.mk.inj (ok_inj h)
      exact ⟨hw_lt ha, by decide⟩
  · obtain ⟨rfl, rfl⟩ := Prod.mk.inj (ok_inj h)
    exact ⟨hw_lt ha, by decide⟩

end FlowP




end rsk_link
