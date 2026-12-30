import Tools.LinkTableRun
import Tools.LinkCalls
open Aeneas Aeneas.Std Result

/-! # Calls of a machine run that return by the callee's own run

Audit of 2026-12-20, M5, limit 2 (2026-12-22). `MRun.call` supposes of a
call that it returns to the next instruction with SP as it was. Here the
SP half is proven for machine runs, by the induction over the nesting of
calls that `Tools/LinkCalls.lean` makes on paths:

- `MRunR`: a run of the machine on a body, as `MRun`, whose direct calls
  are the `bl` executed by the semantics followed by a state the relation
  `R` gives for the callee (and likewise a call through a register, whose
  own step is not in the semantics: SP is supposed unchanged by it).
- `mrunr_cpath`: when `R` never lowers SP, such a run is a path with
  calls of the body's certificate (`CPath`).
- `MRet`: a run of a function of a program from its first instruction to
  the state in which it has returned, the exit an instruction the
  semantics executes (`bx`, `pop` with the PC, `ldr pc, [sp], #imm`, or a
  branch out of the body), with calls nested to a bounded depth and a tail
  call's callee run after the exit.
- `Returned` (audit of 2026-12-22, M7): **the return's rule for bit 0.**
  The three instructions that load the PC write it with `BXWritePC` or
  `LoadWritePC` (Armv7-M A2.3.1): outside an exception return, bit 0 of
  the value is the Thumb state and the branch is to the value with bit 0
  clear; a value with bit 0 clear is a fault (INVSTATE). `Arm.execI`
  leaves the PC as the value loaded (the stub proofs read the
  exception-return word there), and `bl` leaves LR odd, so until this
  date a function that returned by `bx lr` ended at an odd PC, the
  constructor `call` asked for the even address after the `bl`, and no run
  `MRet` of a callee fitted a `call` of `MRunR`: `mret_returns`,
  `mbody_within_frame` and `minside_chain` said nothing of a call that
  returns normally. A function has returned in the state the exit gave
  with bit 0 of the PC clear, when the exit loaded a value with bit 0 set.
  `Tools/WitnessCallRun.lean` has a closed run with such a call in it.
- `mret_returns`: **such a run ends with SP not lower than it began**,
  when every body satisfies the compiled check's `FlowL` and is balanced
  at its exits (`MBalanced`).
- `mbody_within_frame`, `minside_chain`: SP at an instruction of a body
  after any number of returned calls is within the body's frame, and
  inside nested calls within the sum of the frames on the call chain.

What stays supposed: that the state after the callee is at the
instruction after the call with the IT state clear (the callee leaves its
return address intact: the calling convention), `MBalanced` (false of a
conditional return under an `it` that follows a conditional increment,
see `Tools/LinkCalls.lean`), a supervisor call's return (`svc`, as
`MRun.svc`), and what `MRun` supposes elsewhere. Handwritten; no `sorry`. -/

namespace rsk_link

open LinkThumb FlowP

/-- A run of the machine on the list, as `MRun`, with the calls' effect
on the state given by `R`: the state the callee starts in and the state
in which it has returned. The constructors other than `call`, `cskip` and
`icall` are `MRun`'s. -/
inductive MRunR (code : Slice U8) (base : U32) (insns : List thumb.Insn)
    (noreturn : alloc.vec.Vec U32) (top : Nat) (R : Arm.St → Arm.St → Prop) :
    Nat → Arm.St → Nat → Arm.St → Prop
  | nil (i : Nat) (s : Arm.St) : MRunR code base insns noreturn top R i s i s
  | step {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {instr : Arm.Instr} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → Decodes (insns[i]!) h1 h2 instr →
      ¬ CallOrRet instr → (∀ rm half, instr ≠ .tb rm half) →
      s.pc = BitVec.ofNat 32 (insns[i]!).address.val →
      Arm.execI instr (BitVec.ofNat 32 (insns[i]!).len.val) s = some t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      (∀ n, absE (insns[i]!).effect = .spUp n → s.sp.toNat + n ≤ top) →
      absE (insns[i]!).effect ≠ .spDynamic → absE (insns[i]!).effect ≠ .spUnread →
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
  /-- A call that is taken: the `bl` at `i` executed by the semantics with
  its condition passed gives `s1`, the state the callee starts in; `R`
  relates it to `t`, the state in which the callee has returned.
  Supposed of `t`: the PC at the instruction after the call and the IT
  state clear. Nothing is supposed of its SP. -/
  | call {i j k : Nat} {s s1 t u : Arm.St} {h1 h2 : U32} {off : Arm.W} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → Decodes (insns[i]!) h1 h2 (.bl off) →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      Arm.condHolds (Arm.curCond s) s = true →
      Arm.execI (.bl off) (BitVec.ofNat 32 (insns[i]!).len.val) s = some s1 →
      R s1 t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val → t.it.toNat % 16 = 0 →
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
  /-- A call under an `it` whose condition failed: the step of the
  semantics, which goes on to the next instruction. -/
  | cskip {i j k : Nat} {s t u : Arm.St} {h1 h2 : U32} {off : Arm.W} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → Decodes (insns[i]!) h1 h2 (.bl off) →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      s.pc = BitVec.ofNat 32 (insns[i]!).address.val →
      Arm.condHolds (Arm.curCond s) s = false →
      Arm.execI (.bl off) (BitVec.ofNat 32 (insns[i]!).len.val) s = some t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val →
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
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
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
  /-- A call through a register (`blx rm`, which has no instruction in the
  semantics): `s1` is the state the callee starts in, supposed to have
  the SP of the call, and `R` relates it to `t` as for `call`. -/
  | icall {i j k : Nat} {s s1 t u : Arm.St} {h1 h2 : U32} :
      i < insns.length → j < insns.length →
      flow_v.halves code base (insns[i]!) = ok (h1, h2) → (insns[i]!).len = 2#u32 →
      h1.val / 128 = 143 → h1.val % 8 = 0 →
      flow_v.hard_of (insns[i]!) h1 h2 noreturn ≠ ok true →
      (insns[j]!).address.val = (insns[i]!).address.val + (insns[i]!).len.val →
      s1.sp = s.sp → R s1 t →
      t.pc = BitVec.ofNat 32 (insns[j]!).address.val → t.it.toNat % 16 = 0 →
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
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
  table. -/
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
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u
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
      MRunR code base insns noreturn top R j t k u → MRunR code base insns noreturn top R i s k u


/-- **A run of the machine whose calls never lower SP is a path with
calls of the certificate.** -/
theorem mrunr_cpath {code : Slice U8} {base : U32} {insns : List thumb.Insn}
    {cond : List Bool} {noreturn : alloc.vec.Vec U32} {d : List I64} {frame : U32}
    (F : FlowL code base insns cond noreturn d frame) {top : Nat} (htop : top < 4294967296)
    {R : Arm.St → Arm.St → Prop} (hR : ∀ a b, R a b → a.sp.toNat ≤ b.sp.toNat)
    {i k : Nat} {s u : Arm.St} (h : MRunR code base insns noreturn top R i s k u) :
    ItInv code base insns i s.it →
      CPath (certOf F) top (fun a b => a.sp.toNat ≤ b.sp.toNat) i s k u := by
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
    refine CPath.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass
      (ih (it_inv_step F hi hj hh hdec hntb hpc hx htpc hinv))
    · rw [heff]; exact hspc
    · rw [heff]; exact hnd
    · rw [heff]; exact hnu
    · rw [heff]; exact hup
  | @call i j k s s1 t u h1 h2 off hi hj hh hdec hnh haddr hc hx hr htpc hit0 _ ih =>
    intro _
    obtain ⟨hsp, tt, hab, _⟩ := decoded_agrees F hi hh hdec
    have heff : (certOf F).eff i = .call tt := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, hab]
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨_, g1, g2, hg, hhard⟩
      rw [hh] at hg
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
      exact hnh hhard
    have hnp : NoPopPc (Arm.Instr.bl off) :=
      ⟨fun _ e => (by cases e), fun _ e => (by cases e)⟩
    have h1sp : s1.sp = s.sp := by
      have := sp_step (absE (insns[i]!).effect) _ hsp hnp _ s s1 hx
      rw [hab] at this
      exact this
    refine CPath.call (j := j) (t := t) ?_ ?_ hpass (ih (Or.inl hit0))
    · rw [heff]; rfl
    · show s.sp.toNat ≤ t.sp.toNat
      rw [← h1sp]
      exact hR _ _ hr
  | @cskip i j k s t u h1 h2 off hi hj hh hdec hnh haddr hpc hc hx htpc _ ih =>
    intro hinv
    obtain ⟨hsp, tt, hab, _⟩ := decoded_agrees F hi hh hdec
    have heff : (certOf F).eff i = .call tt := by
      show (if i < insns.length then absE (insns[i]!).effect else AEff.plain) = _
      rw [if_pos hi, hab]
    have hpass : Pass code base insns cond noreturn i j := by
      refine ⟨hi, hj, Or.inl ⟨?_, haddr⟩⟩
      rintro ⟨_, g1, g2, hg, hhard⟩
      rw [hh] at hg
      obtain ⟨rfl, rfl⟩ := Prod.mk.inj (FlowP.ok_inj hg)
      exact hnh hhard
    have hnp : NoPopPc (Arm.Instr.bl off) :=
      ⟨fun _ e => (by cases e), fun _ e => (by cases e)⟩
    have hspc : SpStepC (AEff.call tt) (cond[i]!) s t := by
      have := sp_step (absE (insns[i]!).effect) _ hsp hnp _ s t hx
      rw [hab] at this
      exact ⟨this, fun _ n he => (by cases he)⟩
    refine CPath.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass
      (ih (it_inv_step F hi hj hh hdec (fun _ _ e => (by cases e)) hpc hx htpc hinv))
    · rw [heff]; exact hspc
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
    refine CPath.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl hit0))
    · rw [heff]
      exact ⟨hsp, fun _ n he => by cases he⟩
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he
  | @icall i j k s s1 t u h1 h2 hi hj hh hl hb1 hb2 hnh haddr h1sp hr htpc hit0 _ ih =>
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
    refine CPath.call (j := j) (t := t) ?_ ?_ hpass (ih (Or.inl hit0))
    · rw [heff]; rfl
    · show s.sp.toNat ≤ t.sp.toNat
      rw [← h1sp]
      exact hR _ _ hr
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
    refine CPath.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl ht0))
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
    refine CPath.cons (j := j) (t := t) ?_ ?_ ?_ ?_ htop hpass (ih (Or.inl ht0))
    · rw [heff]; exact hspc
    · rw [heff]; intro he; cases he
    · rw [heff]; intro he; cases he
    · rw [heff]; intro n he; cases he


/-! ## A program's functions and their runs -/

/-- A function's body as the compiled check is given it. -/
structure Body where
  code : Slice U8
  base : U32
  insns : List thumb.Insn
  cond : List Bool
  noreturn : alloc.vec.Vec U32
  d : List I64
  frame : U32

/-- What the compiled `flow_ok` answers true for (`flow_ok_sound`). -/
def Body.Ok (b : Body) : Prop := FlowL b.code b.base b.insns b.cond b.noreturn b.d b.frame

/-- The instruction `instr` at `k` leaves the body: `bx`, a `pop` with the
PC, `ldr pc, [sp], #imm`, or a branch to an address that is no
instruction of the list (a tail call). -/
def ExitKind (b : Body) (k : Nat) (instr : Arm.Instr) : Prop :=
  (∃ rm, instr = .bx rm) ∨ (∃ r, instr = .poppc r) ∨ (∃ m, instr = .ldrpc m) ∨
  ∃ off, instr = .b off ∧ ∀ j, j < b.insns.length →
    BitVec.ofNat 32 (b.insns[j]!).address.val ≠
      BitVec.ofNat 32 (b.insns[k]!).address.val + 4#32 + off

/-- The bytes an exit raises SP by at least: the words a `pop` with the PC
pops, the immediate of the post-indexed load down to a multiple of 4. -/
def popsI : Arm.Instr → Nat
  | .poppc regs => 4 * ((Arm.maskRegs regs).length + 1)
  | .ldrpc imm => imm.toNat / 4 * 4
  | _ => 0

/-- The bytes an exit adds to SP before the write (for the bound that
keeps the sum below 2^32). -/
def raiseI : Arm.Instr → Nat
  | .poppc regs => 4 * ((Arm.maskRegs regs).length + 1)
  | .ldrpc imm => imm.toNat
  | _ => 0

/-- The exit at `k`, executed with its condition passed from `u`, gives
`t0`. -/
def Exits (b : Body) (top : Nat) (k : Nat) (u t0 : Arm.St) : Prop :=
  k < b.insns.length ∧ ∃ (h1 h2 : U32) (instr : Arm.Instr),
    flow_v.halves b.code b.base (b.insns[k]!) = ok (h1, h2) ∧
    Decodes (b.insns[k]!) h1 h2 instr ∧ ExitKind b k instr ∧
    Arm.condHolds (Arm.curCond u) u = true ∧
    Arm.execI instr (BitVec.ofNat 32 (b.insns[k]!).len.val) u = some t0 ∧
    u.sp.toNat + raiseI instr ≤ top

/-- At each exit the height is at most what the exit pops (`Balanced` of
`Tools/LinkCalls.lean`, with the exits and their pops read from the
instructions). -/
def MBalanced (b : Body) : Prop :=
  ∀ k (h1 h2 : U32) (instr : Arm.Instr), k < b.insns.length →
    flow_v.halves b.code b.base (b.insns[k]!) = ok (h1, h2) →
    Decodes (b.insns[k]!) h1 h2 instr → ExitKind b k instr →
    (b.d[k]!).val ≤ (popsI instr : Int)

/-- **An exit raises SP by at least what it pops.** -/
theorem exits_sp {b : Body} (F : b.Ok) {top : Nat} (htop : top < 4294967296) {k : Nat}
    {u t0 : Arm.St} (h : Exits b top k u t0) :
    ∃ (h1 h2 : U32) (instr : Arm.Instr),
      flow_v.halves b.code b.base (b.insns[k]!) = ok (h1, h2) ∧
      Decodes (b.insns[k]!) h1 h2 instr ∧ ExitKind b k instr ∧
      u.sp.toNat + popsI instr ≤ t0.sp.toNat := by
  obtain ⟨hk, h1, h2, instr, hh, hdec, hkind, hc, hx, hup⟩ := h
  refine ⟨h1, h2, instr, hh, hdec, hkind, ?_⟩
  obtain ⟨hsp, htg⟩ := decoded_agrees F hk hh hdec
  rcases hkind with ⟨rm, rfl⟩ | ⟨r, rfl⟩ | ⟨m, rfl⟩ | ⟨off, rfl, _⟩
  · simp only [Arm.execI, hc, ite_true, Option.map_eq_some_iff] at hx
    obtain ⟨u', hu, rfl⟩ := hx
    have a := hsp _ u u' hu
    simp only [TargetAgrees] at htg
    have e : u'.sp = u.sp := by
      split at htg
      · rw [htg] at a; exact a
      · rw [htg] at a; exact a
    simp only [popsI]
    show u.sp.toNat + 0 ≤ u'.sp.toNat
    rw [e]; omega
  · simp only [Arm.execI, hc, ite_true, Option.map_eq_some_iff] at hx
    obtain ⟨u', hu, rfl⟩ := hx
    have a := hsp _ u u' hu
    simp only [TargetAgrees] at htg
    rw [htg] at a
    have e : u'.sp = u.sp + BitVec.ofNat 32 (4 * ((Arm.maskRegs r).length + 1)) := a
    simp only [popsI, raiseI] at hup ⊢
    show _ ≤ u'.sp.toNat
    rw [e]
    simp only [BitVec.toNat_add, BitVec.toNat_ofNat]
    omega
  · simp only [Arm.execI, hc, ite_true, Option.map_eq_some_iff] at hx
    obtain ⟨u', hu, rfl⟩ := hx
    have a := hsp _ u u' hu
    simp only [TargetAgrees] at htg
    rw [htg] at a
    have e : u'.sp = Arm.spWr u.sp (u.sp + m) := a
    simp only [popsI, raiseI] at hup ⊢
    show _ ≤ u'.sp.toNat
    rw [e]
    simp only [Arm.spWr, BitVec.toNat_add, BitVec.toNat_ofNat]
    omega
  · simp only [Arm.execI, hc, ite_true, Option.map_eq_some_iff] at hx
    obtain ⟨u', hu, rfl⟩ := hx
    have a := hsp _ u u' hu
    simp only [TargetAgrees] at htg
    obtain ⟨tt, he, _⟩ := htg
    rw [he] at a
    have e : u'.sp = u.sp := a
    simp only [popsI]
    show u.sp.toNat + 0 ≤ u'.sp.toNat
    rw [e]; omega

/-- The exit at `k` is a branch (`b`): a tail call, when it leaves the
body. -/
def ExitB (b : Body) (k : Nat) : Prop :=
  ∃ (h1 h2 : U32) (off : Arm.W),
    flow_v.halves b.code b.base (b.insns[k]!) = ok (h1, h2) ∧ Decodes (b.insns[k]!) h1 h2 (.b off)

/-- **The return's rule for bit 0** (Armv7-M A2.3.1, `BXWritePC` and
`LoadWritePC` outside an exception return): the exit left `t0` with the
value it loaded as the PC; that value has bit 0 set (the Thumb state; with
it clear the processor takes a fault and nothing has returned), and the
function has returned in `t`, which is `t0` with bit 0 of the PC clear. -/
def Returned (t0 t : Arm.St) : Prop :=
  t0.pc.getLsbD 0 = true ∧ t = { t0 with pc := t0.pc &&& ~~~1#32 }

theorem Returned.sp {t0 t : Arm.St} (h : Returned t0 t) : t.sp = t0.sp := by
  rw [h.2]

/-- The state `t1` in which the exit at `k`, which gave `t0`, has left the
body: by the rule of `Returned` for the three instructions that load the
PC, and `t0` itself for a branch. -/
def Left (b : Body) (k : Nat) (t0 t1 : Arm.St) : Prop :=
  Returned t0 t1 ∨ (ExitB b k ∧ t1 = t0)

theorem Left.sp {b : Body} {k : Nat} {t0 t1 : Arm.St} (h : Left b k t0 t1) : t1.sp = t0.sp := by
  rcases h with h | ⟨_, rfl⟩
  · exact h.sp
  · rfl

/-- A run of function `f` from its first instruction in state `s`, the IT
state clear, to the state `t` in which it has returned, with calls nested
to a depth below `m`: a machine run of its body whose calls are such runs,
to an exit, the exit's step, the state in which that step has left the
body (`Left`: audit of 2026-12-22, M7), and after a tail call the run of
the function it enters. Until 2026-12-22 the state after the exit was the
exit's own, with the PC as loaded. -/
def MRet {ι : Type} (P : ι → Body) (top : Nat) : Nat → ι → Arm.St → Arm.St → Prop
  | 0, _, _, _ => False
  | m + 1, f, s, t =>
    s.it.toNat % 16 = 0 ∧ ∃ k u t0,
      MRunR (P f).code (P f).base (P f).insns (P f).noreturn top
        (fun a b => ∃ g, MRet P top m g a b) 0 s k u ∧
      Exits (P f) top k u t0 ∧ ∃ t1, Left (P f) k t0 t1 ∧
        (t1 = t ∨ ∃ g, MRet P top m g t1 t)

/-- **A machine run of a function ends with SP not lower than it began**,
when every body is one the compiled check accepts and is balanced at its
exits. -/
theorem mret_returns {ι : Type} {P : ι → Body} {top : Nat} (htop : top < 4294967296)
    (hF : ∀ f, (P f).Ok) (hb : ∀ f, MBalanced (P f)) :
    ∀ m f s t, MRet P top m f s t → s.sp.toNat ≤ t.sp.toNat := by
  intro m
  induction m with
  | zero => intro f s t h; exact h.elim
  | succ m ih =>
    intro f s t h
    obtain ⟨h0, k, u, t0, hrun, hex, hafter⟩ := h
    have hp := mrunr_cpath (hF f) htop (fun a b ⟨g, hg⟩ => ih g a b hg) hrun (Or.inl h0)
    have a := cpath_height (fun _ _ h => h) hp
    have hk := hex.1
    obtain ⟨h1, h2, instr, hh, hdec, hkind, hsp⟩ := exits_sp (hF f) htop hex
    have bal := hb f k h1 h2 instr hk hh hdec hkind
    have c := (certOf (hF f)).first
    have dk : (certOf (hF f)).d k = ((P f).d[k]!).val := by
      show (if k < (P f).insns.length then ((P f).d[k]!).val else 0) = _
      rw [if_pos hk]
    rw [dk, c] at a
    have s0 : s.sp.toNat ≤ t0.sp.toNat := by omega
    obtain ⟨t1, hl, hafter⟩ := hafter
    have s1 : s.sp.toNat ≤ t1.sp.toNat := by rw [hl.sp]; exact s0
    rcases hafter with rfl | ⟨g, hg⟩
    · exact s1
    · have := ih g t1 t hg
      omega

/-- A run of some function, at any depth. -/
def MRan {ι : Type} (P : ι → Body) (top : Nat) (a b : Arm.St) : Prop :=
  ∃ m g, MRet P top m g a b

theorem mran_returns {ι : Type} {P : ι → Body} {top : Nat} (htop : top < 4294967296)
    (hF : ∀ f, (P f).Ok) (hb : ∀ f, MBalanced (P f)) (a b : Arm.St) (h : MRan P top a b) :
    a.sp.toNat ≤ b.sp.toNat := by
  obtain ⟨m, g, h⟩ := h
  exact mret_returns htop hF hb m g a b h

/-- **SP at an instruction of a body, in a machine run from its first
instruction through any number of calls that returned by their own runs,
is within the body's frame of where the body began.** Nothing is supposed
here of a call's SP. -/
theorem mbody_within_frame {ι : Type} {P : ι → Body} {top : Nat} (htop : top < 4294967296)
    (hF : ∀ f, (P f).Ok) (hb : ∀ f, MBalanced (P f)) {f : ι} {k : Nat} {s u : Arm.St}
    (h : MRunR (P f).code (P f).base (P f).insns (P f).noreturn top (MRan P top) 0 s k u)
    (h0 : s.it.toNat % 16 = 0) :
    (s.sp.toNat : Int) ≤ u.sp.toNat + (P f).frame.val :=
  cpath_within_frame (fun _ _ h => h)
    (mrunr_cpath (hF f) htop (mran_returns htop hF hb) h (Or.inl h0))

/-- A state inside nested calls of machine runs: reached in the body of
`f`, or in a callee entered with the SP of a state reached in the body of
`f` and the IT state clear, and so on along `chain`. -/
inductive MInside {ι : Type} (P : ι → Body) (top : Nat) : ι → Arm.St → Arm.St → List ι → Prop
  | here (f : ι) (s u : Arm.St) (k : Nat) :
      MRunR (P f).code (P f).base (P f).insns (P f).noreturn top (MRan P top) 0 s k u →
      s.it.toNat % 16 = 0 → MInside P top f s u [f]
  | down (f g : ι) (s a a' u : Arm.St) (k : Nat) (chain : List ι) :
      MRunR (P f).code (P f).base (P f).insns (P f).noreturn top (MRan P top) 0 s k a →
      s.it.toNat % 16 = 0 → a'.sp = a.sp →
      MInside P top g a' u chain → MInside P top f s u (f :: chain)

/-- **SP anywhere inside nested calls of machine runs is within the sum
of the frames of the bodies on the call chain** of where the outermost
body began. -/
theorem minside_chain {ι : Type} {P : ι → Body} {top : Nat} (htop : top < 4294967296)
    (hF : ∀ f, (P f).Ok) (hb : ∀ f, MBalanced (P f))
    {f : ι} {s u : Arm.St} {chain : List ι} (h : MInside P top f s u chain) :
    (s.sp.toNat : Int) ≤ u.sp.toNat + (chain.map (fun g => ((P g).frame.val : Int))).sum := by
  induction h with
  | here f s u k hp h0 =>
    have := mbody_within_frame htop hF hb hp h0
    simpa using this
  | down f g s a a' u k chain hp h0 hsp _ ih =>
    have h1 := mbody_within_frame htop hF hb hp h0
    rw [hsp] at ih
    simp only [List.map_cons, List.sum_cons]
    omega

end rsk_link
