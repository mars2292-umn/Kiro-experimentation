import Tools.LinkStepPass
open Aeneas Aeneas.Std Result

namespace rsk_link

open LinkThumb FlowP

/-! # The IT state along a run, and a run of the machine (2026-11-27)

`Tools/LinkStepPass.lean` shows that one step of the machine follows a
passage of the body certificate and changes SP as it says, given that the
processor's IT state is clear at an instruction the list does not mark.
This file derives that along a run, and puts the pieces together.

- `ItInv`: ITSTATE's low nibble is clear, or the instruction is the one
  `m` places after an `it` of the list, inside its block, with the low
  five bits those of that `it` advanced `m` times.
- `it_inv_step`: one step keeps it. The check (`flow_v::calm`, since
  2026-11-27) refuses a list in which an instruction under an `it` is
  itself an `it`, or transfers control before the block's last place, so
  a block is left only at its end (`block_len`: the low nibble is clear
  after as many advances as the block has instructions, by enumeration of
  the 32 values of the five bits).
- `it_inv_hit`: where ITSTATE is not clear the instruction is marked.
- `MRun`, `mrun_path`, `mrun_within_frame`: **when the compiled `flow_ok`
  answers true, a run of the machine on the body from its first
  instruction, with the IT state clear at the start, never has SP more
  than the frame below where it started.** The run's steps are
  instructions the semantics has, decoded from the bytes the check read;
  nothing is assumed of their readings, their successors or the IT
  state. A return ends a run. A call does not since 2026-12-21: the run
  goes on from a state in which the callee has returned to the next
  instruction with SP as it was and the IT state clear (`MRun.call`; what
  the callee does is supposed, not proven here), and the same holds of a
  call through a register (`MRun.icall`) and of `svc` and `bkpt`
  (`MRun.svc`); a table branch is a step of the semantics whose landing on
  an entry of its table is supposed (`MRun.table`), or, at the end of an
  IT block with its condition failed, a step to the next instruction
  (`MRun.tskip`). Each step is taken at an
  instruction's address and to an instruction's address.

Handwritten; no `sorry`. -/

/-- A halfword 1011 1111 with a mask is `it`, or nothing. -/
theorem decode16_of_itbits {h : Nat} {instr : Arm.Instr} (h1 : h / 256 = 191) (h2 : h % 16 ≠ 0)
    (hd : Arm.decode16 h = some instr) : instr = .it (h / 16 % 16) (h % 16) := by
  unfold Arm.decode16 at hd
  by_cases c3 : h / 256 = 0xBF ∧ h % 16 ≠ 0 ∧ h / 16 % 16 ≠ 15 ∧ (h / 16 % 16 = 14 → h % 16 = 8)
  · rw [if_neg (by omega), if_neg (by omega), if_pos c3] at hd
    exact (Option.some.inj hd).symm
  · rw [if_neg (by omega), if_neg (by omega), if_neg c3] at hd
    exfalso
    revert hd
    ifs
    simp

theorem ite_ne {α : Type} {c : Prop} [Decidable c] {x y v : α} (hx : x ≠ v) (hy : y ≠ v) :
    (if c then x else y) ≠ v := by
  split <;> assumption

/-- Closes a leaf of a decoder's conditionals: the instruction there is
not the one asked for. -/
macro "leaf" : tactic =>
  `(tactic| first
      | (intro hd; cases hd; done)
      | (intro hd; obtain ⟨_, _, hq⟩ := bind_some' hd; first | (cases hq; done) | (split at hq <;> cases hq))
      | (intro hd; obtain ⟨_, _, hq⟩ := map_some hd; cases hq; done)
      | (simp; done))

set_option maxHeartbeats 4000000 in
/-- `it` is decoded only from 1011 1111 with a mask. -/
theorem decode16_it_bits {h fc m : Nat} (hd : Arm.decode16 h = some (.it fc m)) :
    h / 256 = 191 ∧ h % 16 ≠ 0 := by
  by_contra hn
  have hc3 : ¬ (h / 256 = 0xBF ∧ h % 16 ≠ 0 ∧ h / 16 % 16 ≠ 15 ∧ (h / 16 % 16 = 14 → h % 16 = 8)) := by
    omega
  revert hd
  unfold Arm.decode16
  rw [if_neg hc3]
  repeat' (apply ite_ne)
  all_goals leaf

set_option maxHeartbeats 4000000 in
theorem decode32_no_it (a b fc m : Nat) : Arm.decode32 a b ≠ some (.it fc m) := by
  unfold Arm.decode32
  repeat' (apply ite_ne)
  all_goals leaf

/-! ## ITSTATE's low five bits -/

/-- `ITAdvance` on the low five bits of ITSTATE. -/
def advN (x : Nat) : Nat := if x % 8 = 0 then 0 else (x * 2) % 32

/-- The number of instructions an `it` governs, from its low five bits. -/
def cnt (x : Nat) : Nat :=
  if x % 2 = 1 then 4 else if x / 2 % 2 = 1 then 3 else if x / 4 % 2 = 1 then 2 else 1

theorem itAdvance_low (it : BitVec 8) :
    (Arm.itAdvance it).toNat % 32 = advN (it.toNat % 32) := by
  unfold Arm.itAdvance advN
  have := it.isLt
  split
  · rename_i h
    rw [if_pos (by omega)]
    rfl
  · rename_i h
    rw [if_neg (by omega), BitVec.toNat_ofNat]
    omega

theorem adv5 : ∀ x, x < 32 → advN^[5] x = 0 := by decide

theorem adv_zero (m : Nat) : advN^[m] 0 = 0 := by
  induction m with
  | zero => rfl
  | succ m ih => rw [Function.iterate_succ_apply', ih]; rfl

theorem block_small : ∀ x0, x0 < 32 → ∀ m, m < 4 → x0 % 16 ≠ 0 → (advN^[m + 1] x0) % 16 ≠ 0 →
    m + 1 < cnt x0 := by decide

/-- **An IT block ends when its count is up**: if the low nibble of
ITSTATE is not clear after `m + 1` advances, the block governs more than
`m + 1` instructions. -/
theorem block_len (x0 : Nat) (hx : x0 < 32) (hm0 : x0 % 16 ≠ 0) (m : Nat)
    (h : (advN^[m + 1] x0) % 16 ≠ 0) : m + 1 < cnt x0 := by
  by_cases hm : m < 4
  · exact block_small x0 hx m hm hm0 h
  · exfalso
    apply h
    have e : m + 1 = (m + 1 - 5) + 5 := by omega
    rw [e, Function.iterate_add_apply, adv5 x0 hx, adv_zero]

/-! ## The check's count and the bits -/

theorem and_2 (x : Nat) (hx : x < 65536) : x &&& 2 = x / 2 % 2 * 2 := by mask16 hx
theorem and_4 (x : Nat) (hx : x < 65536) : x &&& 4 = x / 4 % 2 * 4 := by mask16 hx

theorem bne0 (a : U32) : (a != 0#u32) = true ↔ a.val ≠ 0 := by
  rw [bne_iff_ne]
  constructor
  · intro h hv; exact h (UScalar.eq_of_val_eq hv)
  · intro h he; rw [he] at h; exact h rfl

theorem itCount_eq (x : thumb.Insn) (h1 : U32) (hlt : h1.val < 65536) :
    itCount x h1 = if x.len = 2#u32 ∧ h1.val / 256 = 191 ∧ h1.val % 16 ≠ 0 then cnt (h1.val % 32)
      else 0 := by
  have e1 : ((h1 &&& 65280#u32) = 48896#u32) ↔ h1.val / 256 = 191 := by
    constructor
    · intro h
      have := congrArg UScalar.val h
      rw [and_val] at this
      have hv : h1.val &&& 65280 = 48896 := this
      rw [and_FF00 _ hlt] at hv
      omega
    · intro h
      apply UScalar.eq_of_val_eq
      rw [and_val]
      show h1.val &&& 65280 = 48896
      rw [and_FF00 _ hlt]; omega
  have e2 : ((h1 &&& 15#u32 != 0#u32) = true) ↔ h1.val % 16 ≠ 0 := by
    rw [bne0, and_val]
    show h1.val &&& 15 ≠ 0 ↔ _
    rw [and_F _ hlt]
  have e3 : ((h1 &&& 1#u32 != 0#u32) = true) ↔ h1.val % 2 = 1 := by
    rw [bne0, and_val]
    show h1.val &&& 1 ≠ 0 ↔ _
    rw [and_1 _ hlt]; omega
  have e4 : ((h1 &&& 2#u32 != 0#u32) = true) ↔ h1.val / 2 % 2 = 1 := by
    rw [bne0, and_val]
    show h1.val &&& 2 ≠ 0 ↔ _
    rw [and_2 _ hlt]; omega
  have e5 : ((h1 &&& 4#u32 != 0#u32) = true) ↔ h1.val / 4 % 2 = 1 := by
    rw [bne0, and_val]
    show h1.val &&& 4 ≠ 0 ↔ _
    rw [and_4 _ hlt]; omega
  unfold itCount cnt
  simp only [e1, e2, e3, e4, e5]
  split_ifs <;> omega

/-! ## The invariant -/

/-- ITSTATE at instruction `j` of the list: its low nibble is clear, or
`j` is the instruction `m` places after an `it` of the list, within the
block, and the low five bits are those of that `it` advanced `m` times. -/
def ItInv (code : Slice U8) (base : U32) (insns : List thumb.Insn) (j : Nat) (it : BitVec 8) :
    Prop :=
  it.toNat % 16 = 0 ∨ ∃ (p : Nat) (h1 h2 : U32) (m : Nat), p < insns.length ∧
    flow_v.halves code base (insns[p]!) = ok (h1, h2) ∧ m < itCount (insns[p]!) h1 ∧
    Chain code base ((insns[p]!).address.val + 2) m (insns[j]!).address.val ∧
    it.toNat % 32 = advN^[m] (h1.val % 32)

/-- **Where ITSTATE is not clear, the instruction is marked**: what
`step_follows` and `step_spc` ask (`hit`). -/
theorem it_inv_hit {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {j : Nat} (hj : j < insns.length)
    {it : BitVec 8} (h : ItInv code base insns j it) (hc : cond[j]! = false) :
    it.toNat % 16 = 0 := by
  rcases h with h | ⟨p, g1, g2, m, hp, hg, hm, hch, _⟩
  · exact h
  · have := (F.marks p hp g1 g2 hg m _ hm hch j hj rfl).1
    rw [hc] at this
    cases this

theorem chain_snoc {code : Slice U8} {base : U32} {q k q1 l : Nat}
    (h : Chain code base q k q1) (hl : LenAt code base q1 l) : Chain code base q (k + 1) (q1 + l) := by
  induction h with
  | zero q => exact .step q l 0 (q + l) hl (.zero _)
  | step q l0 k q' hl0 _ ih => exact .step q l0 (k + 1) (q' + l) hl0 (ih hl)

theorem lenat_of_placed {code : Slice U8} {base : U32} {x : thumb.Insn}
    (hp : PlacedL code base x) : LenAt code base x.address.val x.len.val := by
  obtain ⟨hb, hl, hfit, off, h, l, ho, hh, hlen, he⟩ := hp
  unfold LenAt
  rw [if_pos ⟨hb, by omega⟩]
  exact ⟨off, h, l, ho, hh, hlen, by rw [he]⟩

/-- ITSTATE after one step of an instruction other than `it`. -/
theorem execI_it_of {i : Arm.Instr} {len : Arm.W} {s t : Arm.St}
    (hn : ∀ fc mk, i ≠ .it fc mk) (hx : Arm.execI i len s = some t) :
    t.it = Arm.itAdvance s.it ∨ (t.it = s.it ∧ s.it.toNat % 16 = 0) := by
  unfold Arm.execI at hx
  cases i
  case it fc mk => exact absurd rfl (hn fc mk)
  case bcond c off =>
    dsimp only at hx
    rcases ite_some_cases hx with ⟨_, hx⟩ | ⟨h0, hx⟩
    · cases hx
    · right
      rw [← Option.some.inj hx]
      exact ⟨rfl, by omega⟩
  all_goals
    (try dsimp only at hx)
    left
    rcases ite_some_cases hx with ⟨_, hx⟩ | ⟨_, hx⟩
    · obtain ⟨u, _, e⟩ := map_some hx
      rw [← e]
    · rw [← Option.some.inj hx]

/-- A reading that transfers no control is of an instruction that does
not: one that goes to the next address when it is executed. -/
theorem noctl_instr {e : thumb.Effect} {i : Arm.Instr} {pc : Nat} (hc : ctlL e = false)
    (h : TargetAgrees (absE e) i pc) :
    ¬ CallOrRet i ∧ (∀ off, i ≠ .b off) ∧ (∀ c o, i ≠ .bcond c o) ∧
      ∀ nz rn off, i ≠ .cbz nz rn off := by
  have key : ¬ ((∃ t, absE e = .branch t) ∨ (∃ t, absE e = .cbranch t) ∨ (∃ t, absE e = .call t) ∨
      absE e = .ret ∨ ∃ r, absE e = .ibranch r) := by
    cases e <;> simp [absE, ctlL] at hc ⊢
  refine ⟨?_, ?_, ?_, ?_⟩
  · rintro (⟨off, rfl⟩ | ⟨rm, rfl⟩ | ⟨r, rfl⟩ | ⟨m, rfl⟩)
    · obtain ⟨t, ht, _⟩ := h
      exact key (Or.inr (Or.inr (Or.inl ⟨t, ht⟩)))
    · have h' : (if rm = 14 then absE e = .ret else absE e = .ibranch rm) := h
      split at h'
      · exact key (Or.inr (Or.inr (Or.inr (Or.inl h'))))
      · exact key (Or.inr (Or.inr (Or.inr (Or.inr ⟨rm, h'⟩))))
    · have h' : absE e = .ret := h
      exact key (Or.inr (Or.inr (Or.inr (Or.inl h'))))
    · have h' : absE e = .ret := h
      exact key (Or.inr (Or.inr (Or.inr (Or.inl h'))))
  · rintro off rfl
    obtain ⟨t, ht, _⟩ := h
    exact key (Or.inl ⟨t, ht⟩)
  · rintro c o rfl
    obtain ⟨t, ht, _⟩ := h
    exact key (Or.inl ⟨t, ht⟩)
  · rintro nz rn off rfl
    obtain ⟨t, ht, _⟩ := h
    exact key (Or.inr (Or.inl ⟨t, ht⟩))

theorem ofnat_inj {a b : Nat} (ha : a < 4294967296) (hb : b < 4294967296)
    (h : BitVec.ofNat 32 a = BitVec.ofNat 32 b) : a = b := by
  have := congrArg BitVec.toNat h
  simp only [BitVec.toNat_ofNat] at this
  omega

/-- **One step keeps the invariant.** For an instruction `i` of a list
that satisfies `FlowL`, decoded by the semantics, not a call or a return,
executed at its address with the invariant, that leaves the PC at
instruction `j` of the list: the invariant holds at `j`. -/
theorem it_inv_step {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i j : Nat} (hi : i < insns.length)
    (hj : j < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    {instr : Arm.Instr} (hdec : Decodes (insns[i]!) h1 h2 instr)
    (hntb : ∀ rm half, instr ≠ .tb rm half)
    {s t : Arm.St} (hpc : s.pc = BitVec.ofNat 32 (insns[i]!).address.val)
    (hx : Arm.execI instr (BitVec.ofNat 32 (insns[i]!).len.val) s = some t)
    (htpc : t.pc = BitVec.ofNat 32 (insns[j]!).address.val)
    (hinv : ItInv code base insns i s.it) : ItInv code base insns j t.it := by
  have htg := (decoded_agrees F hi hh hdec).2
  obtain ⟨hlt1, _⟩ := halves_lt hh
  obtain ⟨hpl, _⟩ := F.nodes i hi
  obtain ⟨⟨pj1, pj2, pj3, _⟩, _⟩ := F.nodes j hj
  have hfit := F.fits
  have hpl' := hpl
  obtain ⟨pi1, pi2, pi3, _⟩ := hpl'
  have aj : (insns[j]!).address.val < 4294967296 := by scalar_tac
  -- the next address, as a number
  have nextaddr : t.pc = s.pc + BitVec.ofNat 32 (insns[i]!).len.val →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val := by
    intro hn
    rw [hn, hpc, ← BitVec.ofNat_add] at htpc
    exact (ofnat_inj (by omega) aj htpc).symm
  -- governed instructions are calm
  have calm : ∀ (p : Nat) (g1 g2 : U32) (m : Nat), p < insns.length →
      flow_v.halves code base (insns[p]!) = ok (g1, g2) → m < itCount (insns[p]!) g1 →
      Chain code base ((insns[p]!).address.val + 2) m (insns[i]!).address.val →
      CalmL code base insns cond i (decide (m + 1 = itCount (insns[p]!) g1)) :=
    fun p g1 g2 m hp hg hm hch => F.marks p hp g1 g2 hg m _ hm hch i hi rfl
  by_cases hisit : ∃ fc mk, instr = .it fc mk
  · obtain ⟨fc, mk, rfl⟩ := hisit
    rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
    swap
    · exact absurd hd (decode32_no_it _ _ _ _)
    obtain ⟨hb1, hb2⟩ := decode16_it_bits hd
    have hins := decode16_of_itbits hb1 hb2 hd
    injection hins with efc emk
    have hl2 : (insns[i]!).len = 2#u32 := by scalar_tac
    have hic : itCount (insns[i]!) h1 = cnt (h1.val % 32) := by
      rw [itCount_eq _ _ hlt1, if_pos ⟨hl2, hb1, hb2⟩]
    have hpos : 0 < cnt (h1.val % 32) := by unfold cnt; split_ifs <;> omega
    have h0 : s.it.toNat % 16 = 0 := by
      rcases hinv with h | ⟨p, g1, g2, m, hp, hg, hm, hch, _⟩
      · exact h
      · have := (calm p g1 g2 m hp hg hm hch).2.1 h1 h2 hh
        omega
    unfold Arm.execI at hx
    dsimp only at hx
    have ht := Option.some.inj hx
    have hn : t.pc = s.pc + BitVec.ofNat 32 (insns[i]!).len.val := by rw [← ht]
    have ea := nextaddr hn
    right
    refine ⟨i, h1, h2, 0, hi, hh, by omega, ?_, ?_⟩
    · rw [ea, hl]; exact .zero _
    · rw [← ht]
      show (BitVec.ofNat 8 (fc * 16 + mk)).toNat % 32 = h1.val % 32
      rw [BitVec.toNat_ofNat, efc, emk]
      omega
  · have hn1 : ∀ fc mk, instr ≠ .it fc mk := fun fc mk e => hisit ⟨fc, mk, e⟩
    by_cases h0 : t.it.toNat % 16 = 0
    · exact Or.inl h0
    have hti := execI_it_of hn1 hx
    have hlow := itAdvance_low s.it
    rcases hinv with hs0 | ⟨p, g1, g2, m, hp, hg, hm, hch, hl5⟩
    · exfalso
      rcases hti with e | ⟨e, _⟩
      · rw [← e] at hlow
        have : advN (s.it.toNat % 32) = 0 := by unfold advN; rw [if_pos (by omega)]
        omega
      · rw [e] at h0; exact h0 hs0
    · have hlt' := (halves_lt hg).1
      have hcount := itCount_eq (insns[p]!) g1 hlt'
      have hbits : (insns[p]!).len = 2#u32 ∧ g1.val / 256 = 191 ∧ g1.val % 16 ≠ 0 := by
        by_contra hne
        rw [if_neg hne] at hcount
        omega
      rw [if_pos hbits] at hcount
      have hte : t.it = Arm.itAdvance s.it := by
        rcases hti with e | ⟨e, hz⟩
        · exact e
        · exfalso; rw [e] at h0; exact h0 hz
      have hl5' : t.it.toNat % 32 = advN^[m + 1] (g1.val % 32) := by
        rw [hte, hlow, hl5, Function.iterate_succ_apply']
      have hmore : m + 1 < cnt (g1.val % 32) :=
        block_len _ (by omega) (by omega) m (by rw [← hl5']; omega)
      have hcalm := calm p g1 g2 m hp hg hm hch
      have hnl : decide (m + 1 = itCount (insns[p]!) g1) = false := by
        rw [decide_eq_false_iff_not]; omega
      have hctl := hcalm.2.2 hnl
      obtain ⟨hcr, hb, hbc, hz⟩ := noctl_instr hctl htg
      have hn : t.pc = s.pc + BitVec.ofNat 32 (insns[i]!).len.val := by
        rcases execI_pc instr _ s t hx with ⟨hnext, _⟩ | hpa | ⟨c, off, hins, _⟩
        · exact hnext
        · exact pcafter_next hcr hb hz hntb hpa
        · exact absurd hins (hbc c off)
      have ea := nextaddr hn
      right
      refine ⟨p, g1, g2, m + 1, hp, hg, by omega, ?_, hl5'⟩
      rw [ea]
      exact chain_snoc hch (lenat_of_placed hpl)

/-- **After a table branch the IT state is clear** (2026-12-22): the check
accepts a table branch under an `it` only as the block's last instruction
(`CalmL`: an instruction that is not the last transfers no control), and
after the last instruction of a block, as outside any, ITSTATE's low
nibble is zero. Whether the branch was taken or skipped by its condition
does not matter. -/
theorem it_tb_clear {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    (heffS : (insns[i]!).effect = .SwitchTable)
    {rm : Nat} {half : Bool} {len : Arm.W} {s t : Arm.St}
    (hx : Arm.execI (.tb rm half) len s = some t)
    (hinv : ItInv code base insns i s.it) : t.it.toNat % 16 = 0 := by
  by_contra h0
  have hn1 : ∀ fc mk, Arm.Instr.tb rm half ≠ .it fc mk := fun _ _ e => (by cases e)
  have hti := execI_it_of hn1 hx
  have hlow := itAdvance_low s.it
  rcases hinv with hs0 | ⟨p, g1, g2, m, hp, hg, hm, hch, hl5⟩
  · rcases hti with e | ⟨e, _⟩
    · rw [← e] at hlow
      have : advN (s.it.toNat % 32) = 0 := by unfold advN; rw [if_pos (by omega)]
      omega
    · rw [e] at h0; exact h0 hs0
  · have hlt' := (halves_lt hg).1
    have hcount := itCount_eq (insns[p]!) g1 hlt'
    have hbits : (insns[p]!).len = 2#u32 ∧ g1.val / 256 = 191 ∧ g1.val % 16 ≠ 0 := by
      by_contra hne
      rw [if_neg hne] at hcount
      omega
    rw [if_pos hbits] at hcount
    have hte : t.it = Arm.itAdvance s.it := by
      rcases hti with e | ⟨e, hz⟩
      · exact e
      · exfalso; rw [e] at h0; exact h0 hz
    have hl5' : t.it.toNat % 32 = advN^[m + 1] (g1.val % 32) := by
      rw [hte, hlow, hl5, Function.iterate_succ_apply']
    have hmore : m + 1 < cnt (g1.val % 32) :=
      block_len _ (by omega) (by omega) m (by rw [← hl5']; omega)
    have hcalm := F.marks p hp g1 g2 hg m _ hm hch i hi rfl
    have hnl : decide (m + 1 = itCount (insns[p]!) g1) = false := by
      rw [decide_eq_false_iff_not]; omega
    have hctl := hcalm.2.2 hnl
    rw [heffS] at hctl
    cases hctl

/-! ## A run of the machine -/

/-- An `it` is read as nothing that moves SP. -/
theorem d16_it_plain (h pc : Nat) (h1 : h / 256 = 191) : D16 h pc = .plain := by
  unfold D16
  ifs

/-- The reading stored for a 16-bit instruction of the list is the
abstract decoder's (`decode16_spec`). -/
theorem decoded_D16 {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {i : Nat} (hi : i < insns.length)
    {h1 h2 : U32} (hh : flow_v.halves code base (insns[i]!) = ok (h1, h2))
    (hl : (insns[i]!).len = 2#u32) :
    absE (insns[i]!).effect = D16 h1.val (insns[i]!).address.val := by
  obtain ⟨hpc, g1, g2, dd, hg, hb1, hb2, hdd, hr⟩ := F.decoded i hi
  rw [hh] at hg
  obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
  rw [if_pos hl] at hdd
  rw [reads_abs hr]
  have := FlowP.of_spec (P := fun d => absD d = D16 (UScalar.cast .U16 h1).val (insns[i]!).address.val)
    (decode16_spec _ _ hpc) hdd
  rw [this, cast16 h1 hb1]

/-- A run of the machine on the list: steps of instructions other than
calls and returns, and (`call`) calls that return, each executed at an instruction's address and leaving
the PC at an instruction's address; no step dynamic or unread, and no
increment taking SP above `top` (as `Path`). -/
inductive MRun (code : Slice U8) (base : U32) (insns : List thumb.Insn)
    (noreturn : alloc.vec.Vec U32) (top : Nat) :
    Nat → Arm.St → Nat → Arm.St → Prop
  | nil (i : Nat) (s : Arm.St) : MRun code base insns noreturn top i s i s
  | step {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {instr : Arm.Instr} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → Decodes (insns[i]!) h1 h2 instr →
      ¬ CallOrRet instr → (∀ rm half, instr ≠ .tb rm half) →
      s.pc = BitVec.ofNat 32 (insns[i]!).address.val →
      Arm.execI instr (BitVec.ofNat 32 (insns[i]!).len.val) s = some t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      (∀ n, absE (insns[i]!).effect = .spUp n → s.sp.toNat + n ≤ top) →
      absE (insns[i]!).effect ≠ .spDynamic → absE (insns[i]!).effect ≠ .spUnread →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u
  /-- A call that returns (2026-12-21; audit of 2026-12-20, M5): the
  instruction at `i` is a `bl` to a function the check was not told never
  returns, and `t` is a state in which the callee has returned: the PC at
  the instruction after the call, SP as it was at the call, the IT state
  clear. What the callee did in between is not the body's and is not
  stated here: these three facts of its return are what the constructor
  supposes of it. Since 2026-12-22 `Tools/LinkCallRun.lean` has the run
  whose calls are the callee's own machine run (`MRunR`, `MRet`), where
  the fact about SP is proven and not supposed (`mret_returns`). -/
  | call {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {off : Arm.W} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → Decodes (insns[i]!) h1 h2 (.bl off) →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      t.sp = s.sp → t.it.toNat % 16 = 0 →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u
  /-- A supervisor call or a breakpoint that returns (the fourth batch of
  2026-12-21): the instruction at `i` is `svc` (1101 1111 imm8) or `bkpt`
  (1011 1110 imm8; the semihosting request of the QEMU builds), and `t` is
  a state in which the exception or the debug event it takes has
  returned: the PC at the next instruction, SP as it was, the IT state
  clear. What the handler or the debugger did in between is the exception
  model's and the Kernel's; these three facts of its return are what the
  constructor supposes. -/
  | svc {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → (insns[i]!).len = 2#u32 →
      (h1.val / 256 = 223 ∨ h1.val / 256 = 190) →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      t.sp = s.sp → t.it.toNat % 16 = 0 →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u
  /-- A call through a register that returns (the fourth batch of
  2026-12-21): the instruction at `i` is `blx rm` (0100 0111 1 Rm 000),
  and `t` is a state in which the callee has returned, as for `call`. -/
  | icall {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → (insns[i]!).len = 2#u32 →
      h1.val / 128 = 143 → h1.val % 8 = 0 →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      t.sp = s.sp → t.it.toNat % 16 = 0 →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u
  /-- A table branch (the fourth batch of 2026-12-21): the instruction at
  `i` is `tbb` or `tbh` on the PC, read by the check as a table, executed
  by the semantics (`execI`), which gives the state `t`; outside an IT
  block or, since 2026-12-22, as the last instruction of one (until then
  the constructor asked that the IT state be clear; the check accepts a
  table branch nowhere else in a block). Supposed, and proven of nothing here: that the PC it leaves is the
  address of instruction `j`, and that this is the target of an entry `e`
  of the body's bytes at a position `pos` inside the table (below the next
  instruction of the list), which is to say that the memory the
  instruction read holds the body's bytes and that its index is inside the
  table. Since 2026-12-22 `Tools/LinkTableRun.lean` proves the landing from
  those two facts (`table_lands`, `mrun_table_mem`). -/
  | table {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {rm : Nat} {half : Bool} {pos e : Nat} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) →
      Decodes (insns[i]!) h1 h2 (.tb rm half) → (insns[i]!).effect = .SwitchTable →
      s.pc = BitVec.ofNat 32 (insns[i]!).address.val →
      Arm.execI (.tb rm half) (BitVec.ofNat 32 (insns[i]!).len.val) s = some t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      (insns[i]!).address.val + 4 ≤ pos →
      pos < limOf insns i (base.val + code.val.length) →
      (pos - (insns[i]!).address.val - 4) % (if (h2 &&& 16#u32 != 0#u32) = true then 2 else 1) = 0 →
      EntryAt code base (h2 &&& 16#u32 != 0#u32) pos e →
      (insns[j]!).address.val = (insns[i]!).address.val + 4 + 2 * e →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u
  /-- A table branch that ends an IT block and goes on to the next
  instruction (2026-12-22): its condition failed, so the step of the
  semantics leaves the PC at the next address. -/
  | tskip {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {rm : Nat} {half : Bool} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) →
      Decodes (insns[i]!) h1 h2 (.tb rm half) → (insns[i]!).effect = .SwitchTable →
      s.pc = BitVec.ofNat 32 (insns[i]!).address.val → s.it.toNat % 16 ≠ 0 →
      Arm.execI (.tb rm half) (BitVec.ofNat 32 (insns[i]!).len.val) s = some t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      MRun code base insns noreturn top j t k u → MRun code base insns noreturn top i s k u

/-- **A run of the machine is a path of the certificate.** -/
theorem mrun_path {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {top : Nat} (htop : top < 4294967296)
    {i k : Nat} {s u : Arm.St} (h : MRun code base insns noreturn top i s k u) :
    ItInv code base insns i s.it → Path (certOf F) top i s k u := by
  induction h with
  | nil i s => intro _; exact .nil i s
  | @step i j k s t u h1 h2 instr hi hj hh hdec hncr hntb hpc hx htpc hup hnd hnu _ ih =>
    intro hinv
    have hit := it_inv_hit F hi hinv
    obtain ⟨hsp, htg⟩ := decoded_agrees F hi hh hdec
    have hnp : NoPopPc instr :=
      ⟨fun r e => hncr (Or.inr (Or.inr (Or.inl ⟨r, e⟩))), fun m e => hncr (Or.inr (Or.inr (Or.inr ⟨m, e⟩)))⟩
    -- the step's SP
    have hspc : SpStepC (absE (insns[i]!).effect) (cond[i]!) s t := by
      by_cases hisit : ∃ fc mk, instr = .it fc mk
      · obtain ⟨fc, mk, rfl⟩ := hisit
        refine ⟨sp_step _ _ hsp hnp _ s t hx, fun _ n he => ?_⟩
        exfalso
        rcases hdec with ⟨hl, hd⟩ | ⟨hl, hd⟩
        · have hb := (decode16_it_bits hd).1
          have hl2 : (insns[i]!).len = 2#u32 := by scalar_tac
          rw [decoded_D16 F hi hh hl2, d16_it_plain _ _ hb] at he
          cases he
        · exact absurd hd (decode32_no_it _ _ _ _)
      · by_cases hbc : ∃ c o, instr = .bcond c o
        · obtain ⟨c, o, rfl⟩ := hbc
          refine ⟨sp_step _ _ hsp hnp _ s t hx, fun _ n he => ?_⟩
          exfalso
          obtain ⟨tt, hab, _⟩ := htg
          rw [he] at hab
          cases hab
        · exact step_spc hsp hnp (fun fc mk e => hisit ⟨fc, mk, e⟩)
            (fun c o e => hbc ⟨c, o, e⟩) hit hx
    -- the passage
    have hpass : Pass code base insns cond noreturn i j := by
      rcases step_follows F hi hh hdec hntb hpc hit hx with hc | ⟨a, ha, halt, hout⟩ | ⟨j', hp, hj'⟩
      · exact absurd hc hncr
      · exfalso
        obtain ⟨⟨pj1, pj2, pj3, _⟩, _⟩ := F.nodes j hj
        have aj : (insns[j]!).address.val < 4294967296 := by scalar_tac
        rw [htpc] at ha
        have := ofnat_inj aj halt ha
        apply hout
        rw [← this]
        omega
      · have aj : (insns[j]!).address.val < 4294967296 := by scalar_tac
        have aj' : (insns[j']!).address.val < 4294967296 := by scalar_tac
        rw [htpc] at hj'
        have e := ofnat_inj aj aj' hj'
        have := ordered_inj F.ordered hj hp.2.1 e
        rw [this]
        exact hp
    have heff : (certOf F).eff i = absE (insns[i]!).effect := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi]
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass
      (ih (it_inv_step F hi hj hh hdec hntb hpc hx htpc hinv))
    · rw [heff]; exact hspc
    · rw [heff]; exact hnd
    · rw [heff]; exact hnu
    · rw [heff]; exact hup
  | @call i j k s t u h1 h2 off hi hj hh hdec hnh haddr htpc hsp hit0 _ ih =>
    intro _
    obtain ⟨_, tt, hab, _⟩ := decoded_agrees F hi hh hdec
    have heff : (certOf F).eff i = .call tt := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, hab]
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨_, g1, g2, hg, hhard⟩
      rw [hh] at hg
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
      exact hnh hhard
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl hit0))
    · rw [heff]
      exact ⟨hsp, fun _ n he => by cases he⟩
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he
  | @svc i j k s t u h1 h2 hi hj hh hl hsvc hnh haddr htpc hsp hit0 _ ih =>
    intro _
    have hpl : D16 h1.val (insns[i]!).address.val = .plain := by
      unfold D16
      rcases hsvc with hsvc | hsvc <;> ifs
    have heff : (certOf F).eff i = .plain := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, decoded_D16 F hi hh hl, hpl]
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨_, g1, g2, hg, hhard⟩
      rw [hh] at hg
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
      exact hnh hhard
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl hit0))
    · rw [heff]
      exact ⟨hsp, fun _ n he => by cases he⟩
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he
  | @icall i j k s t u h1 h2 hi hj hh hl hb1 hb2 hnh haddr htpc hsp hit0 _ ih =>
    intro _
    have hpl : D16 h1.val (insns[i]!).address.val = .icall (h1.val / 8 % 16) := by
      unfold D16
      ifs
    have heff : (certOf F).eff i = .icall (h1.val / 8 % 16) := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, decoded_D16 F hi hh hl, hpl]
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨_, g1, g2, hg, hhard⟩
      rw [hh] at hg
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
      exact hnh hhard
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl hit0))
    · rw [heff]
      exact ⟨hsp, fun _ n he => by cases he⟩
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he
  | @table i j k s t u h1 h2 rm half pos e hi hj hh hdec heffS hpc hx htpc hlo hhi hal hent haddr _ ih =>
    intro hinv
    have hsp := (decoded_agrees F hi hh hdec).1
    have heff : (certOf F).eff i = .plain := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, heffS]
      rfl
    have hspc : SpStepC AEff.plain (cond[i]!) s t := by
      have hnp : NoPopPc (Arm.Instr.tb rm half) :=
        ⟨fun _ e => (by cases e), fun _ e => (by cases e)⟩
      have := sp_step (absE (insns[i]!).effect) _ hsp hnp _ s t hx
      rw [heffS] at this
      exact ⟨this, fun _ n he => (by cases he)⟩
    have ht0 : t.it.toNat % 16 = 0 := it_tb_clear F hi heffS hx hinv
    -- the target is not inside the table: it is an instruction of the list
    have hnot : ¬ ((h2 &&& 16#u32 != 0#u32) = false ∧
        pos + 1 = limOf insns i (base.val + code.val.length) ∧
        (insns[i]!).address.val + 4 + 2 * e < limOf insns i (base.val + code.val.length)) := by
      rintro ⟨_, _, hlt⟩
      rw [← haddr] at hlt
      have hij : i < j := by
        rcases Nat.lt_or_ge i j with h | h
        · exact h
        · exfalso
          rcases Nat.lt_or_ge j i with h' | h'
          · have := ordered_lt F.ordered i j h' hi; omega
          · have : j = i := by omega
            subst this; omega
      unfold limOf at hlt
      rw [if_pos (by omega)] at hlt
      rcases Nat.lt_or_ge (i + 1) j with h | h
      · have := ordered_lt F.ordered j (i + 1) h hj; omega
      · have : j = i + 1 := by omega
        subst this; omega
    have hpass : Pass code base insns cond noreturn i j :=
      ⟨hi, hj, Or.inr (Or.inr ⟨heffS, h1, h2, pos, e, hh, hlo, hhi, hal, hent, hnot, haddr⟩)⟩
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl ht0))
    · rw [heff]; exact hspc
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he
  | @tskip i j k s t u h1 h2 rm half hi hj hh hdec heffS hpc hnz hx htpc haddr _ ih =>
    intro hinv
    have hsp := (decoded_agrees F hi hh hdec).1
    have heff : (certOf F).eff i = .plain := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, heffS]
      rfl
    have hspc : SpStepC AEff.plain (cond[i]!) s t := by
      have hnp : NoPopPc (Arm.Instr.tb rm half) :=
        ⟨fun _ e => (by cases e), fun _ e => (by cases e)⟩
      have := sp_step (absE (insns[i]!).effect) _ hsp hnp _ s t hx
      rw [heffS] at this
      exact ⟨this, fun _ n he => (by cases he)⟩
    have ht0 : t.it.toNat % 16 = 0 := it_tb_clear F hi heffS hx hinv
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨hc, _⟩
      exact hnz (it_inv_hit F hi hinv hc)
    refine Path.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl ht0))
    · rw [heff]; exact hspc
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he

/-- **When the compiled `flow_ok` answers true, a run of the machine on
the body from its first instruction, with the IT state clear at the
start, never has SP more than the frame below where it started.** The run
is of the instructions the semantics has, read from the body's bytes. A
return ends it. Since 2026-12-21 a call does not: the run goes on from a
state in which the callee has returned to the next instruction with SP as
it was and the IT state clear (`MRun.call`), which is supposed of the
callee and proven of nothing here; until then a call ended the run. -/
theorem mrun_within_frame {code : Slice U8} {base : U32} {insns : alloc.vec.Vec thumb.Insn}
    {cond : alloc.vec.Vec Bool} {noreturn : alloc.vec.Vec U32} {d : alloc.vec.Vec I64}
    {frame : U32}
    (h : flow_v.flow_ok code base insns cond noreturn d frame = ok true)
    {top : Nat} (htop : top < 4294967296) {k : Nat} {s u : Arm.St}
    (hrun : MRun code base insns.val noreturn top 0 s k u) (h0 : s.it.toNat % 16 = 0) :
    (s.sp.toNat : Int) ≤ u.sp.toNat + frame.val :=
  path_within_frame (mrun_path (flow_ok_sound h) htop hrun (Or.inl h0))

end rsk_link
