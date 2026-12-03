import Sched.EndpointReinit
import Sched.BoundAll
import Sched.StartedKept
open Aeneas Aeneas.Std Result

set_option linter.unusedVariables false

/-! # `apply_core` re-initializes the Endpoints of every marked Partition (2026-12-03)

`Sched/EndpointReinit.lean` proves what `endpoint_reinit` does for one
Partition (`endpoint_reinit_spec`) and what one Partition's turn of
`apply_core`'s loop does on the linked Kernel (`apply_turn_linked`). That
`apply_core` runs the re-initialization for *each* Partition the Kernel
marked (a stop or a restart sets the DMA-stop mark, `Sched/Contain.lean`)
was the body of the function, read (R14.9, R14.10; the requirements
evidence row of R14). Here it is a statement of the whole function, on
the Kernel that is linked:

- `settle_stop`, `btake_reinit_stop`: neither the selection nor the
  acknowledgement of a memory re-initialization writes the marks.
- `Done`: every Endpoint with a role of Partition `p` is empty and its
  other Partitions' roles are told. `Done.keep`: a later re-initialization
  does not undo it.
- `apply_loop_marks`: the loop's invariant.
- `apply_core_reinit_all`: **when `apply_core` returns, for every
  Partition whose mark was set when it was called the Endpoints are
  re-initialized (`Done`), and no mark is left set; if no mark was set
  the Endpoint state is as it was.**

Assumed: the Partition count is at most 256 (a Partition's index is a
byte). Handwritten; no `sorry`. -/

namespace P18.Ep
open rsk_kernel rsk_kernel.rsk_logic P18

variable {NT NR NP NL NS NE : Usize}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}

set_option maxHeartbeats 4000000 in
theorem arm_budget_stop {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8}
    (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') : k'.stop_dma = k.stop_dma := by
  unfold logic.kernel.Kernel.arm_budget at h
  peel h
  all_goals rfl

set_option maxHeartbeats 16000000 in
/-- The selection writes no mark. -/
theorem settle_stop {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : Option U8 × Bool}
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : k'.stop_dma = k.stop_dma := by
  unfold logic.kernel.Kernel.settle at h
  peel h
  all_goals first
    | rfl
    | exact arm_budget_stop (by assumption)

theorem bsettle_stop {b b' : arch.bound.Bound NT NR NP NL NS NE} {r : Option U8 × Bool}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle b = ok (r, b')) :
    b'.kernel.stop_dma = b.kernel.stop_dma := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at h
  simp only [bind_eq_ok] at h
  obtain ⟨⟨p, k⟩, hk, h⟩ := h
  have h := ok_inj h
  cases h
  exact settle_stop hk

/-- The acknowledgement of a memory re-initialization writes no mark. -/
theorem btake_reinit_stop {b b' : arch.bound.Bound NT NR NP NL NS NE} {p : U8} {v : Bool}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit b p = ok (v, b')) :
    b'.kernel.stop_dma = b.kernel.stop_dma := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit at h
  simp only [lift, bind_ok] at h
  split at h
  · have h := ok_inj h; cases h; rfl
  · simp only [bind_eq_ok] at h
    obtain ⟨v1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨k, hk, h⟩ := h
      have h := ok_inj h; cases h
      obtain ⟨a, rfl⟩ := ack_reinit_upd hk
      rfl
    · have h := ok_inj h; cases h; rfl

/-- Every Endpoint of the table with a role of Partition `p` is empty,
its delivery latches clear, and its other Partitions' roles told. -/
def Done (ti : arch.cm4.entry.Tables T) (tables : T) (st : ASt) (p : Nat) : Prop :=
  ∀ (n e : Usize) (cfg : ECfg), ti.endpoint_count tables = ok n → e.val < 8 → e.val < n.val →
    ti.endpoint tables e = ok cfg → PartitionIn cfg p →
    EndpointCleared st e.val ∧ PeersTold st cfg e.val p

/-- The re-initialization for Partition `p` gives `Done` for `p`. -/
theorem Done.of_reinit {tables : T} {s s' : ASt} {p : U8}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') : Done ti tables s' p.val := by
  obtain ⟨n', hn', _, r2, _⟩ := endpoint_reinit_spec h
  intro n e cfg hn he8 hen hcfg hin
  have hnn : n' = n := by rw [hn] at hn'; exact (ok_inj hn').symm
  subst hnn
  exact (r2 e cfg he8 hen hcfg).1 hin

/-- **A later re-initialization does not undo it.** -/
theorem Done.keep {tables : T} {s s' : ASt} {p : U8} {q : Nat}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') (hd : Done ti tables s q) :
    Done ti tables s' q := by
  obtain ⟨_, _, _, _, _, r4, _⟩ := endpoint_reinit_spec h
  intro n e cfg hn he8 hen hcfg hin
  obtain ⟨hcl, htold⟩ := hd n e cfg hn he8 hen hcfg hin
  refine ⟨fun i a b => ?_, fun r r1 r2 r3 => r4 _ (htold r r1 r2 r3)⟩
  rcases endpoint_reinit_chan h i with ⟨c, d⟩ | he
  · obtain ⟨x, y⟩ := hcl i a b
    exact ⟨c.trans x, d.trans y⟩
  · exact he

/-- One Partition's turn, with both acknowledgements. -/
theorem apply_loop1_body_full {k k2 : arch.bound.Bound NT NR NP NL NS NE} {hw hw2 : A}
    {tables : T} {np p p1 : Usize} {st st1 : ASt}
    (h : arch.cm4.entry.apply_core_loop1.body ki ai ti tables np k hw st p
      = ok (ControlFlow.cont (k2, hw2, st1, p1))) :
    p.val < np.val ∧ p1.val = p.val + 1 ∧
    ∃ b ka b1, ki.take_stop_dma k (UScalar.cast .U8 p) = ok (b, ka) ∧
      ki.take_reinit ka (UScalar.cast .U8 p) = ok (b1, k2) ∧
      (b = true → arch.cm4.entry.endpoint_reinit ti tables st (UScalar.cast .U8 p) = ok st1) ∧
      (b = false → st1 = st) := by
  unfold arch.cm4.entry.apply_core_loop1.body at h
  peel h
  all_goals
    refine ⟨by scalar_tac, usize_add_ok (by assumption), _, _, _, ‹ki.take_stop_dma k _ = ok _›,
      ‹ki.take_reinit _ _ = ok _›, ?_, ?_⟩
  all_goals first
    | (intro _; assumption)
    | (intro _; rfl)
    | (intro hb; simp_all)

/-- The loop's invariant at Partition index `p`: the marks from `p` on
are those `k1` had, none is set below `p`, the Partitions below `p` that
were marked are re-initialized, and with none marked below `p` the
Endpoint state is `s`. -/
def LInv (ti : arch.cm4.entry.Tables T) (tables : T)
    (k1 : arch.bound.Bound NT NR NP NL NS NE) (s : ASt)
    (kc : arch.bound.Bound NT NR NP NL NS NE) (st : ASt) (p : Nat) : Prop :=
  p ≤ NP.val ∧
  (∀ q, p ≤ q → markAt kc.kernel q = markAt k1.kernel q) ∧
  (∀ q, q < p → markAt kc.kernel q = false) ∧
  (∀ q, q < p → markAt k1.kernel q = true → Done ti tables st q) ∧
  ((∀ q, q < p → markAt k1.kernel q = false) → st = s)

theorem apply_loop_marks (hb : IsBoundT ki) (hNP : NP.val ≤ 256)
    {k1 kc k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T} {p : Usize}
    {s st st' : ASt} (hinv : LInv ti tables k1 s kc st p.val)
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti kc hw tables st NP p = ok (k', hw', st')) :
    LInv ti tables k1 s k' st' NP.val := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => LInv ti tables k1 s x.1 x.2.2.1 x.2.2.2.val)
    (fun y => LInv ti tables k1 s y.1 y.2.2 NP.val) ?_ ?_ _ _ hinv h
  · rintro ⟨kc, hw, st, p⟩ ⟨k2, hw2, st1, p1⟩ ⟨i0, i1, i2, i3, i4⟩ hb'
    dsimp only at i0 i1 i2 i3 i4 hb' ⊢
    obtain ⟨hlt, hp1, b, ka, b1, hm, hr, ht, hf⟩ := apply_loop1_body_full hb'
    rw [hb.take_stop_dma] at hm
    rw [hb.take_reinit] at hr
    have hc : (UScalar.cast .U8 p).val = p.val := cast_u8_small (by omega)
    obtain ⟨m1, m2, m3⟩ := bound_take_stop_dma hm
    rw [hc] at m1 m2
    have hrs := btake_reinit_stop hr
    have mk2 : ∀ q, markAt k2.kernel q = markAt ka.kernel q := fun q => by
      simp only [markAt]; rw [hrs]
    rw [hp1]
    cases b with
    | true =>
      obtain ⟨_, hmk⟩ := m1.mp rfl
      obtain ⟨a1, a2⟩ := m2 rfl
      have hre := ht rfl
      refine ⟨by omega, fun q hq => ?_, fun q hq => ?_, fun q hq hmq => ?_, fun hall => ?_⟩
      · rw [mk2, a2 q (by omega)]; exact i1 q (by omega)
      · rw [mk2]
        by_cases e : q = p.val
        · rw [e]; exact a1
        · rw [a2 q e]; exact i2 q (by omega)
      · by_cases e : q = p.val
        · have := Done.of_reinit hre
          rw [hc] at this
          rw [e]; exact this
        · exact Done.keep hre (i3 q (by omega) hmq)
      · have := hall p.val (by omega)
        rw [← i1 p.val (Nat.le_refl _), hmk] at this
        cases this
    | false =>
      have e1 : ka = kc := m3 rfl
      have e2 : st1 = st := hf rfl
      subst e1 e2
      have hmk : markAt ka.kernel p.val = false := by
        cases hx : markAt ka.kernel p.val with
        | false => rfl
        | true => exact absurd (m1.mpr ⟨by omega, hx⟩) (by simp)
      refine ⟨by omega, fun q hq => ?_, fun q hq => ?_, fun q hq hmq => ?_, fun hall => ?_⟩
      · rw [mk2]; exact i1 q (by omega)
      · rw [mk2]
        by_cases e : q = p.val
        · rw [e]; exact hmk
        · exact i2 q (by omega)
      · by_cases e : q = p.val
        · rw [e, ← i1 p.val (Nat.le_refl _), hmk] at hmq; cases hmq
        · exact i3 q (by omega) hmq
      · exact i4 (fun q hq => hall q (by omega))
  · rintro ⟨kc, hw, st, p⟩ ⟨k2, hw2, st1⟩ ⟨i0, i1, i2, i3, i4⟩ hb'
    dsimp only at i0 i1 i2 i3 i4 hb' ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb'
    peel hb'
    have e : p.val = NP.val := by scalar_tac
    rw [e] at i1 i2 i3 i4
    exact ⟨Nat.le_refl _, i1, i2, i3, i4⟩

set_option maxHeartbeats 4000000 in
/-- **`apply_core` re-initializes the Endpoints of every marked
Partition** (R14.9, R14.10, R42.3): when it returns, every Partition of
the configuration whose DMA-stop mark was set when it was called has each
of its Endpoints empty and the other Partitions' roles told; no mark is
left set; and if no mark was set the Endpoint state is as it was. -/
theorem apply_core_reinit_all (hb : IsBoundT ki) (hNP : NP.val ≤ 256)
    {k k' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T} {s s' : ASt}
    {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    (∀ p, p < NP.val → markAt k.kernel p = true → Done ti tables s' p) ∧
    (∀ p, p < NP.val → markAt k'.kernel p = false) ∧
    ((∀ p, p < NP.val → markAt k.kernel p = false) → s' = s) := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  all_goals
    have hset := (by assumption : ki.settle k = ok _)
    have hpc := (by assumption : ki.partition_count _ = ok _)
    have hl := (by assumption :
      arch.cm4.entry.apply_core_loop1 ki ai ti _ _ tables s _ 0#usize = ok _)
    rw [hb.settle] at hset
    have hstop := bsettle_stop hset
    rw [hb.partition_count] at hpc
    unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.partition_count at hpc
    have e := ok_inj hpc
    subst e
    obtain ⟨_, _, j2, j3, j4⟩ := apply_loop_marks hb hNP
      (s := s) ⟨Nat.zero_le _, fun _ _ => rfl, fun q hq => absurd hq (by simp),
        fun q hq => absurd hq (by simp), fun _ => rfl⟩ hl
    have hmk : ∀ q, markAt _ q = markAt k.kernel q := fun q => by
      simp only [markAt]; rw [hstop]
    exact ⟨fun p hp hm => j3 p hp (by rw [hmk]; exact hm), fun p hp => j2 p hp,
      fun hall => j4 (fun q hq => by rw [hmk]; exact hall q hq)⟩

end P18.Ep
