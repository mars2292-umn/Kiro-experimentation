import Sched.SvcCall
import Sched.SvcFrameWords
open Aeneas Aeneas.Std Result

set_option linter.deprecated false
set_option linter.unusedVariables false

/-! # A Job's supervisor call with the Rust half's extracted code (2026-12-15)

`svc_call_machine` (`Sched/SvcCall.lean`) takes `RustHalf`: that the Rust
half changes of the frame only the first word and returns the plan zero.
That is a supposition about the Kernel's code as well as about the
compiler, and for the reading of the time base it is false (the reply is
two words). Here the part about the Kernel's code is proven and the
supposition left is the compiler's:

- `CalleeKeeps`: the procedure call standard. The callee returns to the
  instruction after the call with the stack pointers, CONTROL, R5 to R11,
  S16 to S31 and the two words the stub pushed as they were.
- `Computes`: the compiled `rsk_svc_rust` computes what its source says:
  from the eight words at R0 it leaves the eight words, and in R0 the
  plan, that `svcRust` (the two translated shells,
  `Sched/SvcFrameWords.lean`) returns.

Proven from the two:

- `svc_call_served`: **a plan of zero: the Job resumes after its `svc`
  with R0 and R1 the first two words the service left**, and with the rest
  of its context as at the call; **R1 too, unless the service is the time
  base's**.
- `svc_call_unwinds`: **a plan that is not zero reaches `rsk_unwind`**
  with the plan in R0, the entry's EXC_RETURN in LR and the main stack
  pointer as at the stub's entry.
- `rust_half_of_computes`: `RustHalf` itself, for a plan of zero and any
  other service: what `svc_call_machine` supposed.
- `callee_exists`: for every state at the call and every run of `svcRust`
  there is a state at the return that meets both suppositions, so the
  theorems are not about nothing.

Handwritten; no `sorry`. -/

namespace Stub
open Arm P18
open rsk_kernel rsk_kernel.rsk_logic

/-- What a callee keeps under the procedure call standard, of what the
stub and the Job's context rest on. `c` is the state at the call, `b` the
one at the instruction after it. -/
def CalleeKeeps (base : W) (c b : Arm.St) : Prop :=
  b.it = 0#8 ∧ b.pc = base + 22#32 ∧ b.sp = c.sp ∧ b.psp = c.psp ∧ b.control = c.control ∧
  b.hfnmi = false ∧ b.lspact = false ∧ b.aspen = true ∧
  wv b.mem ((c.sp.toNat + 4) / 4) = wv c.mem ((c.sp.toNat + 4) / 4) ∧
  wv b.mem (c.sp.toNat / 4) = wv c.mem (c.sp.toNat / 4) ∧
  (∀ i, 5 ≤ i → i ≤ 11 → b.r i = c.r i) ∧
  (∀ i, i < 16 → b.s (16 + i) = c.s (16 + i))

/-- The eight words at the address `p` are `f`. -/
def FrameIs (m : Arm.St) (p : W) (f : Words) : Prop :=
  ∀ k, k < 8 → wv m.mem (p.toNat / 4 + k) = (f.val[k]!).bv

variable {K A T E : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {ei : arch.cm4.ShellEnv E} {num : U32 → Result U8}

/-- The compiled `rsk_svc_rust` computes what its source says: the run of
`svcRust` on R0, R1 and the frame at R0 gives the frame and the R0 at the
return. -/
def Computes (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (ei : arch.cm4.ShellEnv E) (num : U32 → Result U8)
    (tables : T) (env : E) (k : K) (hw : A) (s : arch.cm4.plan.ArchState)
    (k' : K) (hw' : A) (s' : arch.cm4.plan.ArchState) (f f' : Words) (c b : Arm.St) : Prop :=
  FrameIs c (c.r 0) f ∧ ∃ hop psp exc_return : U32, psp.bv = c.r 0 ∧ exc_return.bv = c.r 1 ∧
    svcRust ki ai ti ei num k hw tables s env psp exc_return f = ok (hop, k', hw', s', f') ∧
    b.r 0 = hop.bv ∧ FrameIs b (c.r 0) f'

theorem computes_words {tables : T} {env : E} {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {f f' : Words} {c b : Arm.St}
    (h : Computes ki ai ti ei num tables env k hw s k' hw' s' f f' c b) :
    (∀ j, 2 ≤ j → j < 8 → wv b.mem ((c.r 0).toNat / 4 + j) = wv c.mem ((c.r 0).toNat / 4 + j)) ∧
    (num f.val[6]! ≠ ok arch.cm4.entry.SVC_NOW →
      ∀ j, 1 ≤ j → j < 8 → wv b.mem ((c.r 0).toNat / 4 + j) = wv c.mem ((c.r 0).toNat / 4 + j)) := by
  obtain ⟨hf, hop, psp, er, _, _, hrun, _, hf'⟩ := h
  obtain ⟨h2, h1⟩ := svcRust_words hrun
  refine ⟨fun j hj hj8 => ?_, fun hn j hj hj8 => ?_⟩
  · rw [hf' j hj8, hf j hj8, h2 j hj]
  · rw [hf' j hj8, hf j hj8, h1 hn j hj]

/-- **`RustHalf` from the compiler's part**, for a plan of zero and any
service but the reading of the time base. -/
theorem rust_half_of_computes {base : W} {tables : T} {env : E} {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {f f' : Words} {c b : Arm.St}
    (hk : CalleeKeeps base c b)
    (h : Computes ki ai ti ei num tables env k hw s k' hw' s' f f' c b)
    (hz : b.r 0 = 0#32) (hn : num f.val[6]! ≠ ok arch.cm4.entry.SVC_NOW) : RustHalf base c b := by
  obtain ⟨a1, a2, a3, a4, a5, a6, a7, a8, a9, a10, a11, a12⟩ := hk
  exact ⟨a1, a2, a3, a4, a5, a6, a7, a8, hz, a9, (computes_words h).2 hn, a10, a11, a12⟩

/-- **The two suppositions can be met**: for every state at the call with
the frame at R0, aligned and apart from the two words the stub pushed, and
every run of `svcRust` on it, there is a state at the return that meets
both. -/
theorem callee_exists (base : W) {tables : T} {env : E} {k k' : K} {hw hw' : A}
    {s s' : arch.cm4.plan.ArchState} {f f' : Words} {hop psp er : U32} {c : Arm.St} {q : Nat}
    (hq : (c.r 0).toNat = 4 * q) (hqr : 4 * q + 32 < 4294967296)
    (hdis : 4 * q + 32 ≤ c.sp.toNat ∨ c.sp.toNat + 8 ≤ 4 * q)
    (hsp : c.sp.toNat + 8 < 4294967296) (hal : c.sp.toNat % 4 = 0)
    (hh : c.hfnmi = false) (hl : c.lspact = false) (ha : c.aspen = true)
    (hf : FrameIs c (c.r 0) f) (hp : psp.bv = c.r 0) (he : er.bv = c.r 1)
    (hrun : svcRust ki ai ti ei num k hw tables s env psp er f = ok (hop, k', hw', s', f')) :
    ∃ b, CalleeKeeps base c b ∧
      Computes ki ai ti ei num tables env k hw s k' hw' s' f f' c b := by
  have hlen : f'.val.length = 8 := by simp
  have hm : ∀ j, j < 1073741824 → wv (wrws c.mem (c.r 0) (f'.val.map (·.bv))) j =
      if q ≤ j ∧ j < q + 8 then (f'.val.map (·.bv))[j - q]! else wv c.mem j := by
    intro j hj
    have := wv_wrws (f'.val.map (·.bv)) c.mem (c.r 0) q hq (by simp; omega) j hj
    simpa using this
  let b : Arm.St :=
    { c with
      it := 0#8
      pc := base + 22#32
      mem := wrws c.mem (c.r 0) (f'.val.map (·.bv))
      r := fun i => if i = 0 then hop.bv else c.r i }
  refine ⟨b,
    ⟨rfl, rfl, rfl, rfl, rfl, hh, hl, ha, ?_, ?_, fun i h5 _ => if_neg (by omega), fun _ _ => rfl⟩,
    hf, hop, psp, er, hp, he, hrun, rfl, fun j hj => ?_⟩
  · show wv (wrws _ _ _) _ = _
    rw [hm _ (by omega), if_neg (by omega)]
  · show wv (wrws _ _ _) _ = _
    rw [hm _ (by omega), if_neg (by omega)]
  · show wv (wrws _ _ _) _ = _
    rw [hm _ (by omega), if_pos (by omega)]
    have e : (c.r 0).toNat / 4 + j - q = j := by omega
    rw [e, List.getElem!_eq_getElem?_getD, List.getElem!_eq_getElem?_getD, List.getElem?_map,
      List.getElem?_eq_getElem (by omega)]
    rfl

set_option maxHeartbeats 4000000 in
/-- **A Job's supervisor call, from the exception entry through the
extracted service.** The stub reaches its call with the Job's frame at R0.
Whatever the service then returns: with a plan of zero the Job resumes
with R0 and R1 the first two words of the frame it left, R1 the Job's own
unless the service is the time base's; with another plan the stub reaches
`rsk_unwind` with it. -/
theorem svc_call_served (base : W) (c1 c2 u1 u2 : Nat) (x : ExcIn) (a : Arm.St)
    (hth : x.thread = true) (hsp : spselSet a = true) (hfp : fpcaSet a = false)
    (hal : a.psp.toNat % 4 = 0) (hroom : 36 ≤ a.psp.toNat)
    (hvec : BitVec.ofNat 32 (x.vec.toNat / 2 * 2) = base + 0#32)
    (hmal : a.sp.toNat % 4 = 0) (hm8 : 8 ≤ a.sp.toNat)
    (hf : a.hfnmi = false) (hfat : x.fatal = false) (hl : a.lspact = false) (ha : a.aspen = true)
    (hdis : (framePtr x a).toNat + 32 + 8 ≤ a.sp.toNat ∨ a.sp.toNat ≤ (framePtr x a).toNat)
    (hu : IsBw u1 u2) :
    ∃ a6, run (codeAt base (svcCode c1 c2 u1 u2)) 6 (excEntry x a) = some a6 ∧
      a6.pc = base + 18#32 ∧ a6.r 0 = (excEntry x a).psp ∧ a6.r 1 = 0xFFFFFFFD#32 ∧
      (∀ f, FrameIs a6 (a6.r 0) f →
        (f.val[0]!).bv = a.r 0 ∧ (f.val[1]!).bv = a.r 1 ∧ (f.val[2]!).bv = a.r 2 ∧
        (f.val[3]!).bv = a.r 3 ∧ (f.val[6]!).bv = x.ret) ∧
      ∀ (tables : T) (env : E) (k k' : K) (hw hw' : A) (s s' : arch.cm4.plan.ArchState)
        (f f' : Words) (b : Arm.St), CalleeKeeps base a6 b →
        Computes ki ai ti ei num tables env k hw s k' hw' s' f f' a6 b →
        (b.r 0 = 0#32 →
          ∃ b3 c, run (codeAt base (svcCode c1 c2 u1 u2)) 4 b = some b3 ∧
            excReturnThread x.stkalign b3 = some c ∧
            c.r 0 = (f'.val[0]!).bv ∧ c.r 1 = (f'.val[1]!).bv ∧
            (num f.val[6]! ≠ ok arch.cm4.entry.SVC_NOW → c.r 1 = a.r 1) ∧
            c.r 2 = a.r 2 ∧ c.r 3 = a.r 3 ∧ c.r 12 = a.r 12 ∧
            c.lr = a.lr ∧ c.pc = BitVec.ofNat 32 (x.ret.toNat / 2 * 2) ∧ c.psp = a.psp ∧
            c.ipsr = BitVec.ofNat 32 (x.xpsr.toNat % 512) ∧
            spselSet c = true ∧ fpcaSet c = false ∧
            (∀ i, 4 ≤ i → i ≤ 11 → c.r i = a.r i) ∧
            (∀ i, i < 16 → c.s (16 + i) = a.s (16 + i))) ∧
        (b.r 0 ≠ 0#32 →
          ∃ b3, run (codeAt base (svcCode c1 c2 u1 u2)) 3 b = some b3 ∧
            b3.pc = base + (32#32 + brOff u1 u2) ∧ b3.r 0 = b.r 0 ∧ b3.lr = 0xFFFFFFFD#32 ∧
            b3.sp = a.sp ∧ b3.psp = (excEntry x a).psp) := by
  have hlt := a.psp.isLt
  have hslt := a.sp.isLt
  have hop : onPsp x a = true := by unfold onPsp; rw [hth, hsp]; rfl
  obtain ⟨q, hq, hcase⟩ := thread_frame x a hth hsp hfp hal hroom
  have hqr : 4 * q + 32 < 4294967296 := by rcases hcase with ⟨_, h⟩ | ⟨_, _, h, _⟩ <;> omega
  have hep : (excEntry x a).psp = framePtr x a := by simp [excEntry, hop]
  have hesp : (excEntry x a).sp = a.sp := by simp [excEntry, hop]
  have hlr : (excEntry x a).lr = 0xFFFFFFFD#32 := by
    show excReturn x a = _
    unfold excReturn
    rw [hfp, hth, hop]
    rfl
  have hctl : (excEntry x a).control.toNat < 8 ∧ (excEntry x a).control.toNat / 2 % 2 = 0 := by
    show (BitVec.ofNat 32 (a.control.toNat % 2)).toNat < 8 ∧
      (BitVec.ofNat 32 (a.control.toNat % 2)).toNat / 2 % 2 = 0
    have : (BitVec.ofNat 32 (a.control.toNat % 2)).toNat = a.control.toNat % 2 := by
      simp only [BitVec.toNat_ofNat]; omega
    rw [this]; omega
  have hhf : (excEntry x a).hfnmi = false := by
    show (a.hfnmi || x.fatal) = false
    rw [hf, hfat]; rfl
  obtain ⟨a6, hrun, hit6, hpc6, hr0, hr1, hsp6, hpsp6, hctl6, hf6, hl6, ha6, hkeep, hslot, hslot4,
      hreg6, hfp6⟩ :=
    svc_stub_to_call base c1 c2 u1 u2 (excEntry x a) rfl hvec (by rw [hesp]; exact hm8)
      (by rw [hesp]; exact hmal) hhf hl ha hctl hlr
  rw [hesp] at hsp6 hkeep hslot hslot4
  have her : ∀ i, 4 ≤ i → i ≤ 11 → (excEntry x a).r i = a.r i := by
    intro i h4 h11
    show (if i ≤ 3 ∨ i = 12 then x.unk.r i else a.r i) = a.r i
    rw [if_neg (by omega)]
  have hes : ∀ i, (excEntry x a).s i = a.s i := by
    intro i
    show (if fpcaSet a ∧ i < 16 then x.unk.s i else a.s i) = a.s i
    rw [if_neg (by rw [hfp]; simp)]
  have hr0n : (a6.r 0).toNat = 4 * q := by rw [hr0, hep, hq]
  have hr0q : (a6.r 0).toNat / 4 = q := by omega
  have hw : ∀ (mem : W → BitVec 8) (k : Nat), k < 8 →
      rdw mem (framePtr x a + BitVec.ofNat 32 (4 * k)) = wv mem (q + k) := by
    intro mem k hk
    refine rdw_wv mem _ (q + k) ?_
    rw [BitVec.toNat_add, hq, BitVec.toNat_ofNat]
    omega
  -- the words of the frame at the call
  have hfr : ∀ k, k < 8 → wv a6.mem (q + k) =
      [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
        BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
          x.xpsr.toNat % 512)][k]! := by
    intro k hk
    rw [hkeep (q + k) (by omega) (by rw [hq] at hdis; omega) (by rw [hq] at hdis; omega),
      ← hw _ k hk]
    exact thread_frame_words x a hfp hq hqr k hk
  refine ⟨a6, hrun, hpc6, hr0, hr1.trans hlr, fun f hfi => ?_,
    fun tables env k k' hw1 hw2 s s' f f' b hkp hcomp => ?_⟩
  · have g : ∀ k, k < 8 → (f.val[k]!).bv =
        [a.r 0, a.r 1, a.r 2, a.r 3, a.r 12, a.lr, x.ret,
          BitVec.ofNat 32 (x.xpsr.toNat / 1024 * 1024 + (if frameAlign x a then 512 else 0) +
            x.xpsr.toNat % 512)][k]! := fun k hk => by
      rw [← hfr k hk, ← hr0q, hfi k hk]
    exact ⟨g 0 (by omega), g 1 (by omega), g 2 (by omega), g 3 (by omega), g 6 (by omega)⟩
  obtain ⟨w2, w1⟩ := computes_words hcomp
  obtain ⟨_, _, _, _, _, _, _, _, hf'⟩ := hcomp
  obtain ⟨bit, bpc, bsp, bpsp, bctl, bhf, bl, ba, bslot, bslot4, breg, bfp⟩ := hkp
  have hbsp : b.sp.toNat + 8 = a.sp.toNat := by rw [bsp]; exact hsp6
  have hpush : ∀ q', 4 * q' = b.sp.toNat + 4 → wv b.mem q' = (excEntry x a).lr := fun q' hq' => by
    have e : q' = (a6.sp.toNat + 4) / 4 := by rw [bsp] at hq'; omega
    rw [e, bslot]
    exact hslot _ (by omega)
  refine ⟨fun hz => ?_, fun hnz => ?_⟩
  · obtain ⟨b3, hrun3, hpc3, hpsp3, hmem3, h34, h3r, h3s⟩ :=
      svc_stub_from_call base c1 c2 u1 u2 b (excEntry x a).lr bit bpc (by omega) (by omega) bhf bl ba
        (by rw [bctl, hctl6]; exact hctl) hz hpush
    -- the Job's state with the second word the service left in R1
    let a' : Arm.St := { a with r := fun i => if i = 1 then (f'.val[1]!).bv else a.r i }
    have hfp' : fpcaSet a' = false := hfp
    have hptr : framePtr x a' = framePtr x a := rfl
    have hep' : (excEntry x a').psp = framePtr x a := by
      have hop' : onPsp x a' = true := hop
      simp [excEntry, hop', hptr]
    have hlr' : (excEntry x a').lr = (excEntry x a).lr := rfl
    have hmem : ∀ j, 1 ≤ j → j < 8 →
        rdw b3.mem ((excEntry x a').psp + BitVec.ofNat 32 (4 * j)) =
          rdw (excEntry x a').mem ((excEntry x a').psp + BitVec.ofNat 32 (4 * j)) := by
      intro j h1 h8
      rw [hep', hw b3.mem j h8, hmem3 _ (by omega), ← hptr,
        thread_frame_words x a' hfp' (by rw [hptr]; exact hq) hqr j h8]
      by_cases hj : j = 1
      · subst hj
        have := hf' 1 (by omega)
        rw [hr0q] at this
        rw [this]; rfl
      · have := w2 j (by omega) h8
        rw [hr0q, hfr j h8] at this
        rw [this]
        have ha' : ∀ i, i ≠ 1 → a'.r i = a.r i := fun i hi => if_neg hi
        have hal' : frameAlign x a' = frameAlign x a := rfl
        interval_cases j <;> first | rfl | omega
    obtain ⟨c, hc, c0, c1', cr, c3, c4, c5, _, c7, _, _, _, _, c12, c13, _, cs⟩ :=
      svc_reply_roundtrip x a' b3 hth hsp hfp' hal hroom (by rw [hpc3, hlr'])
        (by rw [hpsp3, bpsp, hpsp6, hep, hep']) hmem
    have hc1 : c.r 1 = (f'.val[1]!).bv := c1' 1 (by omega)
    refine ⟨b3, c, hrun3, hc, ?_, hc1, fun hn => ?_, c1' 2 (by omega), c1' 3 (by omega),
      c1' 12 (by omega), c3, c4, c5, c7, c12, c13, fun i h4 h11 => ?_, fun i hi => ?_⟩
    · rw [c0, hep']
      have h0 := hw b3.mem 0 (by omega)
      simp only [Nat.mul_zero, Nat.add_zero] at h0
      have h0' : framePtr x a + BitVec.ofNat 32 0 = framePtr x a := by simp
      rw [h0'] at h0
      rw [h0, hmem3 q (by omega)]
      have := hf' 0 (by omega)
      rw [hr0q] at this
      exact this
    · have e1 := w1 hn 1 (by omega) (by omega)
      rw [hr0q, hfr 1 (by omega)] at e1
      have e2 := hf' 1 (by omega)
      rw [hr0q] at e2
      rw [hc1, ← e2, e1]; rfl
    · rw [cr i (by omega)]
      by_cases h : i = 4
      · subst h
        rw [h34, bsp, bslot4, hslot4 (a6.sp.toNat / 4) (by omega), her 4 (by omega) (by omega)]
      · rw [h3r i (by omega) h11, breg i (by omega) h11, hreg6 i h4 h11, her i h4 h11]
    · rw [cs, h3s i hi, bfp i hi, hfp6 i hi, hes]
  · obtain ⟨b3, hrun3, hpc3, h30, h3lr, h3sp, h3psp, _⟩ :=
      svc_stub_to_unwind base c1 c2 u1 u2 b (excEntry x a).lr bit bpc (by omega) (by omega) bhf bl ba
        (by rw [bctl, hctl6]; exact hctl) hnz hpush hu
    exact ⟨b3, hrun3, hpc3, h30, by rw [h3lr, hlr], BitVec.eq_of_toNat_eq (by omega),
      by rw [h3psp, bpsp, hpsp6]⟩

end Stub
