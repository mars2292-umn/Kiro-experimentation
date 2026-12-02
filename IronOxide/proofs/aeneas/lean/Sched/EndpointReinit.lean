import Sched.EndpointValue
import Sched.LoopInv
open Aeneas Aeneas.Std Result

/-! # Endpoints: re-initialization and the peer-state report (2026-11-29)

On the extracted Kernel (`Sched/Kernel.lean`): what a Partition's stop or
restart does to the Endpoints it has a role of (R14.10, R42.3, A-P6), what
the re-initialization of one Endpoint after a report does (R41.2, R42.4,
A-P7), and what a send or a receive reports about the peer afterwards,
exactly when, and when the flag is cleared (R42.3). Each statement is of
the form "if the function returns", and mirrors the Verus `ensures` of the
same function in `crates/rsk-kernel/src/arch/cm4/entry.rs`; the functions
return by `Sched/CoreTotal.lean`, with which the four `*_total` theorems at
the end join them.

The state is `ArchState`: the channels' index states `fifos` (128, sixteen
for each Endpoint: `e * 16 + from * 4 + to`), the delivery latches
`delivered` (the same indices), the peer-state flags `peer_changed` (32,
four for each Endpoint: `e * 4 + role`). `fifoAt`, `delivAt` and `peerAt`
read them at a natural index; `Rest s' s` says that every other field of
the state is as it was (Verus: `arch_frame` and the HW-13 clause, and the
fields those two do not name).

| Lean (this file) | Verus (`entry.rs` unless named) |
|---|---|
| `partition_in_spec` | `partition_in`: `r == spec_partition_in(*cfg, p)` |
| `clear_channels_spec` | `clear_channels`: `endpoint_cleared`, the other channels and latches, `peer_changed`, `arch_frame` |
| `oinv_step` | `lemma_reinit_round` |
| `endpoint_reinit_spec` (`ReinitSpec`: `Rest`, `ReinitDone` for every Endpoint of the configuration) | `endpoint_reinit`: `arch_frame`, `reinit_done` for `e < MAX_ENDPOINTS && e < endpoint_count`, `last_switch` |
| `endpoint_reinit_spec`, its last three clauses; `endpoint_reinit_chan` | not stated in Verus: the channels past the configuration's Endpoints are kept; no flag is cleared; a flag changes only for a role of another Partition on an Endpoint of the Partition; every channel is as it was or empty |
| `endpoint_reinit_one_spec` (`ReinitOne`) | `endpoint_reinit_one`: its six quantified clauses and `arch_frame`, `last_switch` (the Lean statement needs no `e < MAX_ENDPOINTS`) |
| `violation_core_state`, `violation_core_reinit`, `rejection_core_state` | the Endpoint-state half of `svc_abi::report_served` and of `rejection_core`'s `ensures` |
| `args_slot` | `spec_role_slot(arg)` is `role_slot(e, role)` for the accepted argument (in the cores' proofs) |
| `send_peer_report`, `recv_peer_report` (`PeerReport`, clauses 2 to 4) | the three `ENDPOINT_PEER` clauses of `endpoint_send_core` and `endpoint_recv_core` (2026-11-21) |
| `PeerReport`, clause 1 (an equivalence) | Verus states one direction only; the converse (an accepted argument with the flag set is answered with the report) is Lean's |
| `apply_loop1_body_state`, `apply_core_reinits`, `Reinits.keeps`, `reinit_stays` | `apply_core`'s loop calls `endpoint_reinit` under `take_stop_dma` (no `ensures` of `apply_core` says so; Verus has `arch_frame` there) |
| `bound_take_stop_dma`, `apply_turn_linked` | not stated in Verus: the trait's `ensures` of `take_stop_dma` are frames; that the answer is the Kernel's mark, which the call clears, is Lean's, on `Bound`'s extracted method |
| `send_after_reinit`, `recv_after_reinit`, `report_once_send`, `report_once_recv` | consequences, not stated in Verus |
| `endpoint_reinit_total`, `endpoint_reinit_one_total`, `send_peer_total`, `recv_peer_total` | Verus proves termination and the absence of overflow and of an index out of range with each function |

Verus's ranges `e * (MAX_ROLES * MAX_ROLES) <= i < (e + 1) * (MAX_ROLES *
MAX_ROLES)` are written `e * 16 ≤ i`, `i < e * 16 + 16` here, and its
`e * MAX_ROLES` ranges `e * 4 ≤ i`, `i < e * 4 + 4`.

Not here:

- **The message copy** (`copy_in`, `copy_out`, `Cm4Hw::copy_words`,
  `send_message_ok`, `recv_message_ok`): raw memory, which the extraction
  does not translate; it stays with Verus and Kani (`hw::copy_words`).
- **The state at reset**: `ArchState::new` is a `const fn` evaluated at
  compile time and is not in the translation; that every flag starts clear
  and every channel empty is read from the source (`plan.rs`).
- That no other entry core writes the flags or the channels between a
  re-initialization and the next operation of a role: the statements here
  are per function. Only these functions name `peer_changed` in `entry.rs`.
  Proven since 2026-12-01 in `Sched/EndpointFrame.lean`; the state at
  reset since then in Verus (`ArchState::new`'s `ensures`).
- The `PeerChanged` error the Partition library makes of the code
  (`rsk::channel::peer_told`, Creusot). -/

namespace P18.Ep
open rsk_kernel P18

abbrev ASt := arch.cm4.plan.ArchState
abbrev ECfg := arch.cm4.plan.EndpointCfg
abbrev Fifo := rsk_logic.logic.endpoint.Fifo

def emptyFifo : Fifo := { head := 0#u8, count := 0#u8 }
def fifoAt (s : ASt) (i : Nat) : Fifo := s.fifos.val.getD i emptyFifo
def delivAt (s : ASt) (i : Nat) : Bool := s.delivered.val.getD i false
def peerAt (s : ASt) (i : Nat) : Bool := s.peer_changed.val.getD i false
def partAt (cfg : ECfg) (q : Nat) : Nat := (cfg.partitions.val.getD q 0#u8).val

def Rest (s' s : ASt) : Prop :=
  s' = { s with fifos := s'.fifos, delivered := s'.delivered, peer_changed := s'.peer_changed }

theorem Rest.refl (s : ASt) : Rest s s := by cases s; rfl

theorem getD_set {α} {n : Usize} (v : Array α n) (i : Usize) (x d : α) (j : Nat)
    (h : i.val < n.val) :
    (v.set i x).val.getD j d = if j = i.val then x else v.val.getD j d := by
  have hl : i.val < v.val.length := by have := v.property; omega
  simp only [Array.set_val_eq, List.getD_eq_getElem?_getD]
  by_cases hj : j = i.val
  · subst hj
    rw [List.getElem?_set_self hl]; simp
  · rw [List.getElem?_set_ne (fun e => hj e.symm)]; simp [hj]

theorem fifo_clear_ok {f f' : Fifo} (h : rsk_logic.logic.endpoint.Fifo.clear f = ok f') :
    f' = emptyFifo := by
  unfold rsk_logic.logic.endpoint.Fifo.clear at h
  exact (ok_inj h).symm

theorem Rest.trans {a b c : ASt} (h1 : Rest a b) (h2 : Rest b c) : Rest a c := by
  unfold Rest at *
  rw [h1, h2]

theorem Rest.fd {st s : ASt} (h : Rest st s) (a : Array Fifo 128#usize) (b : Array Bool 128#usize) :
    Rest { st with fifos := a, delivered := b } s := by
  unfold Rest at *
  rw [h]

theorem Rest.pc {st s : ASt} (h : Rest st s) (a : Array Bool 32#usize) :
    Rest { st with peer_changed := a } s := by
  unfold Rest at *
  rw [h]

theorem Rest.f {st s : ASt} (h : Rest st s) (a : Array Fifo 128#usize) :
    Rest { st with fifos := a } s := by
  unfold Rest at *
  rw [h]

theorem Rest.d {st s : ASt} (h : Rest st s) (b : Array Bool 128#usize) :
    Rest { st with delivered := b } s := by
  unfold Rest at *
  rw [h]

/-- The invariant of the loop that empties the sixteen channels from index `b`. -/
def CInv (s0 : ASt) (b c : Nat) (st : ASt) : Prop :=
  Rest st s0 ∧ st.peer_changed = s0.peer_changed ∧
  (∀ j, b ≤ j → j < b + c → fifoAt st j = emptyFifo ∧ delivAt st j = false) ∧
  (∀ j, ¬ (b ≤ j ∧ j < b + c) → fifoAt st j = fifoAt s0 j ∧ delivAt st j = delivAt s0 j)

theorem cinv_zero (s0 : ASt) (b : Nat) : CInv s0 b 0 s0 :=
  ⟨Rest.refl _, rfl, fun j h1 h2 => by omega, fun _ _ => ⟨rfl, rfl⟩⟩

theorem cinv_step {s0 st : ASt} {b c : Nat} {i1 : Usize} (h : CInv s0 b c st)
    (hi : i1.val = b + c) (hlt : i1.val < 128) :
    CInv s0 b (c + 1)
      { st with fifos := st.fifos.set i1 emptyFifo, delivered := st.delivered.set i1 false } := by
  obtain ⟨hr, hp, hin, hout⟩ := h
  refine ⟨hr.fd _ _, hp, fun j h1 h2 => ?_, fun j hj => ?_⟩
  · simp only [fifoAt, delivAt]
    rw [getD_set _ _ _ _ _ (by scalar_tac), getD_set _ _ _ _ _ (by scalar_tac)]
    by_cases hj : j = i1.val
    · simp [hj]
    · simp only [hj, ite_false]
      exact hin j h1 (by omega)
  · simp only [fifoAt, delivAt]
    rw [getD_set _ _ _ _ _ (by scalar_tac), getD_set _ _ _ _ _ (by scalar_tac)]
    have hj' : j ≠ i1.val := by omega
    simp only [hj', ite_false]
    exact hout j (by omega)

theorem usize_mul_ok {a b c : Usize} (h : a * b = ok c) : c.val = a.val * b.val := by
  have h' : UScalar.mul a b = ok c := h
  have := UScalar.mul_equiv a b
  rw [h'] at this
  simp at this
  omega

theorem clear_loop_spec {i base c : Usize} {s0 s s' : ASt} (hi : i.val = 16)
    (_hb : base.val + 16 ≤ 128) (hc : c.val ≤ 16) (hinv : CInv s0 base.val c.val s)
    (h : arch.cm4.entry.clear_channels_loop i s base c = ok s') : CInv s0 base.val 16 s' := by
  unfold arch.cm4.entry.clear_channels_loop at h
  refine loop_inv _ (fun x => CInv s0 base.val x.2.val x.1 ∧ x.2.val ≤ 16)
    (fun r => CInv s0 base.val 16 r) ?_ ?_ _ _ ⟨hinv, hc⟩ h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ ⟨hinv, hc⟩ hb'
    dsimp only at hinv hc hb' ⊢
    unfold arch.cm4.entry.clear_channels_loop.body at hb'
    peel hb'
    have h1 := usize_add_ok ‹base + c = ok _›
    have h2 : c'.val = c.val + 1 := by have := usize_add_ok ‹c + 1#usize = ok _›; scalar_tac
    obtain ⟨hlt, rfl⟩ := index_mut_ok ‹st.fifos.index_mut_usize _ = ok _›
    obtain ⟨_, rfl⟩ := update_ok ‹st.delivered.update _ _ = ok _›
    have hcl : c.val < 16 := by scalar_tac
    refine ⟨?_, by omega⟩
    rw [h2]
    exact cinv_step hinv h1 (by scalar_tac)
  · rintro ⟨st, c⟩ y ⟨hinv, hc⟩ hb'
    dsimp only at hinv hc hb' ⊢
    unfold arch.cm4.entry.clear_channels_loop.body at hb'
    peel hb'
    have hc16 : c.val = 16 := by scalar_tac
    rw [← hc16]; exact hinv

/-- `clear_channels`, as the loop's invariant at its end. -/
theorem clear_channels_inv {s s' : ASt} {e : Usize} (he : e.val < 8)
    (h : arch.cm4.entry.clear_channels s e = ok s') : CInv s (e.val * 16) 16 s' := by
  unfold arch.cm4.entry.clear_channels at h
  simp only [max_roles, bind_eq_ok] at h
  obtain ⟨i, hi, base, hbase, h⟩ := h
  have hi' : i.val = 16 := by have := usize_mul_ok hi; scalar_tac
  have hb' : base.val = e.val * 16 := by have := usize_mul_ok hbase; rw [this, hi']
  rw [← hb']
  exact clear_loop_spec hi' (by omega) (by scalar_tac) (cinv_zero _ _) h

/-! ## `partition_in` -/

def PInUpTo (cfg : ECfg) (p m : Nat) : Prop :=
  ∃ i, i < m ∧ i < cfg.roles.val ∧ partAt cfg i = p

def PartitionIn (cfg : ECfg) (p : Nat) : Prop := PInUpTo cfg p 4

theorem pin_succ (cfg : ECfg) (p m : Nat) :
    PInUpTo cfg p (m + 1) ↔ PInUpTo cfg p m ∨ (m < cfg.roles.val ∧ partAt cfg m = p) := by
  constructor
  · rintro ⟨i, hi, h1, h2⟩
    by_cases him : i = m
    · subst him; exact Or.inr ⟨h1, h2⟩
    · exact Or.inl ⟨i, by omega, h1, h2⟩
  · rintro (⟨i, hi, h1, h2⟩ | ⟨h1, h2⟩)
    · exact ⟨i, by omega, h1, h2⟩
    · exact ⟨m, by omega, h1, h2⟩

theorem partAt_of {cfg : ECfg} {r : Usize} {x : U8}
    (h : cfg.partitions.index_usize r = ok x) : partAt cfg r.val = x.val := by
  have := (index_ok' h).2
  simp [partAt, List.getD_eq_getElem?_getD, this]

theorem cast_u8_small {r : Usize} (h : r.val < 256) : (UScalar.cast .U8 r).val = r.val := by
  rw [UScalar.cast_val_eq]
  simp only [UScalarTy.numBits]
  omega

theorem partition_in_loop_spec {cfg : ECfg} {p : U8} {i : Usize} {found b : Bool}
    (hi : i.val ≤ 4) (hf : found = true ↔ PInUpTo cfg p.val i.val)
    (h : arch.cm4.entry.partition_in_loop cfg p i found = ok b) :
    b = true ↔ PartitionIn cfg p.val := by
  unfold arch.cm4.entry.partition_in_loop at h
  refine loop_inv _ (fun x => (x.2 = true ↔ PInUpTo cfg p.val x.1.val) ∧ x.1.val ≤ 4)
    (fun r => r = true ↔ PartitionIn cfg p.val) ?_ ?_ _ _ ⟨hf, hi⟩ h
  · rintro ⟨i, f⟩ ⟨i', f'⟩ ⟨hinv, hi⟩ hb'
    dsimp only at hinv hi hb' ⊢
    unfold arch.cm4.entry.partition_in_loop.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    all_goals
      have h2 : i'.val = i.val + 1 := by have := usize_add_ok ‹i + 1#usize = ok _›; scalar_tac
      have hi4 : i.val < 4 := by scalar_tac
      refine ⟨?_, by omega⟩
      rw [h2, pin_succ]
    · have hp := partAt_of ‹cfg.partitions.index_usize i = ok _›
      have hc : i.val < cfg.roles.val := by
        have := cast_u8_small (r := i) (by omega); scalar_tac
      have : p.val = (‹U8› : U8).val := by scalar_tac
      exact ⟨fun _ => Or.inr ⟨hc, by omega⟩, fun _ => rfl⟩
    · have hp := partAt_of ‹cfg.partitions.index_usize i = ok _›
      have hne : partAt cfg i.val ≠ p.val := by rw [hp]; scalar_tac
      rw [hinv]
      exact ⟨Or.inl, fun h => h.elim id (fun h => absurd h.2 hne)⟩
    · have hc : ¬ i.val < cfg.roles.val := by
        have := cast_u8_small (r := i) (by omega); scalar_tac
      rw [hinv]
      exact ⟨Or.inl, fun h => h.elim id (fun h => absurd h.1 hc)⟩
  · rintro ⟨i, f⟩ y ⟨hinv, hi⟩ hb'
    dsimp only at hinv hi hb' ⊢
    unfold arch.cm4.entry.partition_in_loop.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    have hi4 : i.val = 4 := by scalar_tac
    rw [hinv, hi4]; rfl

/-- `partition_in` (Verus: `r == spec_partition_in(*cfg, p as int)`). -/
theorem partition_in_spec {cfg : ECfg} {p : U8} {b : Bool}
    (h : arch.cm4.entry.partition_in cfg p = ok b) : b = true ↔ PartitionIn cfg p.val :=
  partition_in_loop_spec (i := 0#usize) (by scalar_tac)
    ⟨fun h => (by cases h), fun ⟨i, hi, _⟩ => (by simp at hi)⟩ h

/-! ## The roles of the other Partitions are told -/

def peerSet (st : ASt) (i : Usize) (x : Bool) : ASt :=
  { st with peer_changed := st.peer_changed.set i x }

theorem peerAt_set_eq (st : ASt) (i : Usize) (x : Bool) (j : Nat) (h : i.val < 32)
    (hj : j = i.val) : peerAt (peerSet st i x) j = x := by
  simp only [peerAt, peerSet]
  rw [getD_set _ _ _ _ _ (by scalar_tac)]
  simp [hj]

theorem peerAt_set_ne (st : ASt) (i : Usize) (x : Bool) (j : Nat) (h : i.val < 32)
    (hj : j ≠ i.val) : peerAt (peerSet st i x) j = peerAt st j := by
  simp only [peerAt, peerSet]
  rw [getD_set _ _ _ _ _ (by scalar_tac)]
  simp [hj]

/-- The invariant of the loop over the roles of Endpoint `e`. -/
def TInv (s0 : ASt) (cfg : ECfg) (e p r : Nat) (st : ASt) : Prop :=
  Rest st s0 ∧ st.fifos = s0.fifos ∧ st.delivered = s0.delivered ∧
  (∀ q, q < r → q < cfg.roles.val → partAt cfg q ≠ p → peerAt st (e * 4 + q) = true) ∧
  (∀ i, peerAt st i = peerAt s0 i ∨
    (peerAt st i = true ∧ ∃ q, q < r ∧ q < 4 ∧ q < cfg.roles.val ∧ partAt cfg q ≠ p ∧ i = e * 4 + q))

theorem tinv_zero (s0 : ASt) (cfg : ECfg) (e p : Nat) : TInv s0 cfg e p 0 s0 :=
  ⟨Rest.refl _, rfl, rfl, fun q h => by omega, fun _ => Or.inl rfl⟩

theorem tinv_skip {s0 st : ASt} {cfg : ECfg} {e p r : Nat} (h : TInv s0 cfg e p r st)
    (hs : ¬ (r < cfg.roles.val ∧ partAt cfg r ≠ p)) : TInv s0 cfg e p (r + 1) st := by
  obtain ⟨hr, hf, hd, htold, hex⟩ := h
  refine ⟨hr, hf, hd, fun q hq hqr hqp => ?_, fun i => ?_⟩
  · by_cases hq' : q = r
    · subst hq'; exact absurd ⟨hqr, hqp⟩ hs
    · exact htold q (by omega) hqr hqp
  · rcases hex i with h | ⟨h, q, hq, rest⟩
    · exact Or.inl h
    · exact Or.inr ⟨h, q, by omega, rest⟩

theorem tinv_set {s0 st : ASt} {cfg : ECfg} {e p r : Nat} {i2 : Usize} (h : TInv s0 cfg e p r st)
    (hr4 : r < 4) (hrr : r < cfg.roles.val) (hrp : partAt cfg r ≠ p)
    (hi : i2.val = e * 4 + r) (hlt : i2.val < 32) :
    TInv s0 cfg e p (r + 1) (peerSet st i2 true) := by
  obtain ⟨hr, hf, hd, htold, hex⟩ := h
  refine ⟨hr.pc _, hf, hd, fun q hq hqr hqp => ?_, fun i => ?_⟩
  · by_cases hq' : e * 4 + q = i2.val
    · exact peerAt_set_eq _ _ _ _ hlt hq'
    · rw [peerAt_set_ne _ _ _ _ hlt hq']
      exact htold q (by omega) hqr hqp
  · by_cases hi' : i = i2.val
    · exact Or.inr ⟨peerAt_set_eq _ _ _ _ hlt hi', r, by omega, hr4, hrr, hrp, by omega⟩
    · rw [peerAt_set_ne _ _ _ _ hlt hi']
      rcases hex i with h | ⟨h, q, hq, rest⟩
      · exact Or.inl h
      · exact Or.inr ⟨h, q, by omega, rest⟩

theorem role_slot_ok {e r x : Usize} (h : arch.cm4.entry.role_slot e r = ok x) :
    x.val = e.val * 4 + r.val := by
  unfold arch.cm4.entry.role_slot at h
  simp only [max_roles, bind_eq_ok] at h
  obtain ⟨i, hi, h⟩ := h
  have h1 := usize_mul_ok hi
  have h2 := usize_add_ok h
  have h4 : (4#usize).val = 4 := rfl
  rw [h2, h1, h4]

theorem u8_ne_val {a b : U8} (h : a ≠ b) : a.val ≠ b.val := fun e => h (by scalar_tac)

theorem told_loop_spec {s0 s s' : ASt} {p : U8} {e r : Usize} {cfg : ECfg}
    (hr : r.val ≤ 4) (hinv : TInv s0 cfg e.val p.val r.val s)
    (h : arch.cm4.entry.endpoint_reinit_loop0_loop0 s p e cfg r = ok s') :
    TInv s0 cfg e.val p.val 4 s' := by
  unfold arch.cm4.entry.endpoint_reinit_loop0_loop0 at h
  refine loop_inv _ (fun x => TInv s0 cfg e.val p.val x.2.val x.1 ∧ x.2.val ≤ 4)
    (fun y => TInv s0 cfg e.val p.val 4 y) ?_ ?_ _ _ ⟨hinv, hr⟩ h
  · rintro ⟨st, r⟩ ⟨st', r'⟩ ⟨hinv, hr⟩ hb'
    dsimp only at hinv hr hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0_loop0.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    all_goals
      have h2 : r'.val = r.val + 1 := by have := usize_add_ok ‹r + 1#usize = ok _›; scalar_tac
      have hr4 : r.val < 4 := by scalar_tac
      refine ⟨?_, by omega⟩
      rw [h2]
    · have hp := partAt_of ‹cfg.partitions.index_usize r = ok _›
      have hne : partAt cfg r.val ≠ p.val := by
        rw [hp]; exact u8_ne_val (by simpa using ‹(_ != p) = true›)
      have hc : r.val < cfg.roles.val := by
        have := cast_u8_small (r := r) (by omega); scalar_tac
      have hs := role_slot_ok ‹arch.cm4.entry.role_slot e r = ok _›
      obtain ⟨hlt, rfl⟩ := update_ok ‹st.peer_changed.update _ true = ok _›
      exact tinv_set hinv hr4 hc hne hs (by scalar_tac)
    · have hp := partAt_of ‹cfg.partitions.index_usize r = ok _›
      have heq : (‹U8› : U8).val = p.val := by simpa using ‹¬ (_ != p) = true›
      exact tinv_skip hinv (fun h => h.2 (by rw [hp, heq]))
    · have hc : ¬ r.val < cfg.roles.val := by
        have := cast_u8_small (r := r) (by omega); scalar_tac
      exact tinv_skip hinv (fun h => hc h.1)
  · rintro ⟨st, r⟩ y ⟨hinv, hr⟩ hb'
    dsimp only at hinv hr hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0_loop0.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    have hr4 : r.val = 4 := by scalar_tac
    rw [← hr4]; exact hinv

/-! ## One Endpoint's round, and the loop over the Endpoints -/

/-- Verus `endpoint_cleared`. -/
def EndpointCleared (st : ASt) (e : Nat) : Prop :=
  ∀ i, e * 16 ≤ i → i < e * 16 + 16 → fifoAt st i = emptyFifo ∧ delivAt st i = false

/-- Verus `peers_told`. -/
def PeersTold (st : ASt) (cfg : ECfg) (e p : Nat) : Prop :=
  ∀ q, q < 4 → q < cfg.roles.val → partAt cfg q ≠ p → peerAt st (e * 4 + q) = true

/-- Verus `reinit_done`. -/
def ReinitDone (cfg : ECfg) (st s : ASt) (e p : Nat) : Prop :=
  (PartitionIn cfg p → EndpointCleared st e ∧ PeersTold st cfg e p) ∧
  (¬ PartitionIn cfg p → ∀ i, e * 16 ≤ i → i < e * 16 + 16 →
    fifoAt st i = fifoAt s i ∧ delivAt st i = delivAt s i)

/-- What the round for Endpoint `e` did (Verus: the premises of
`lemma_reinit_round`, with the flags' change stated exactly). -/
def Round (cfg : ECfg) (e p : Nat) (s2 s1 : ASt) : Prop :=
  Rest s2 s1 ∧
  (∀ i, ¬ (e * 16 ≤ i ∧ i < e * 16 + 16) → fifoAt s2 i = fifoAt s1 i ∧ delivAt s2 i = delivAt s1 i) ∧
  (PartitionIn cfg p → EndpointCleared s2 e ∧ PeersTold s2 cfg e p) ∧
  (¬ PartitionIn cfg p → s2 = s1) ∧
  (∀ i, peerAt s2 i = peerAt s1 i ∨
    (peerAt s2 i = true ∧ PartitionIn cfg p ∧
      ∃ q, q < 4 ∧ q < cfg.roles.val ∧ partAt cfg q ≠ p ∧ i = e * 4 + q))

theorem round_in {cfg : ECfg} {e p : Nat} {s1 sc s2 : ASt} (hc : CInv s1 (e * 16) 16 sc)
    (ht : TInv sc cfg e p 4 s2) (hin : PartitionIn cfg p) : Round cfg e p s2 s1 := by
  obtain ⟨hcr, hcp, hcin, hcout⟩ := hc
  obtain ⟨htr, htf, htd, htold, htex⟩ := ht
  have ef : ∀ i, fifoAt s2 i = fifoAt sc i := fun i => by simp only [fifoAt, htf]
  have ed : ∀ i, delivAt s2 i = delivAt sc i := fun i => by simp only [delivAt, htd]
  have ep : ∀ i, peerAt sc i = peerAt s1 i := fun i => by simp only [peerAt, hcp]
  refine ⟨htr.trans hcr, fun i hi => ?_, fun _ => ⟨fun i h1 h2 => ?_, fun q hq => htold q hq⟩,
    fun hn => absurd hin hn, fun i => ?_⟩
  · rw [ef, ed]; exact hcout i hi
  · rw [ef, ed]; exact hcin i h1 h2
  · rw [← ep]
    rcases htex i with h | ⟨h, q, _, rest⟩
    · exact Or.inl h
    · exact Or.inr ⟨h, hin, q, rest⟩

theorem round_out {cfg : ECfg} {e p : Nat} {s1 : ASt} (hn : ¬ PartitionIn cfg p) :
    Round cfg e p s1 s1 :=
  ⟨Rest.refl _, fun _ _ => ⟨rfl, rfl⟩, fun h => absurd h hn, fun _ => rfl, fun _ => Or.inl rfl⟩

variable {T : Type} {ti : arch.cm4.entry.Tables T}

/-- The invariant of the loop over the Endpoints, after the first `m`
(Verus: the invariant of `endpoint_reinit`'s loop). -/
def OInv (ti : arch.cm4.entry.Tables T) (tables : T) (s : ASt) (p m : Nat) (st : ASt) : Prop :=
  Rest st s ∧
  (∀ (f : Usize) cfg, f.val < m → ti.endpoint tables f = ok cfg → ReinitDone cfg st s f.val p) ∧
  (∀ i, m * 16 ≤ i → fifoAt st i = fifoAt s i ∧ delivAt st i = delivAt s i) ∧
  (∀ m', m' < m → ∃ (f : Usize) (cfg : ECfg), f.val = m' ∧ ti.endpoint tables f = ok cfg) ∧
  (∀ i, peerAt st i = peerAt s i ∨
    (peerAt st i = true ∧ ∃ (f : Usize) (cfg : ECfg), ∃ q, f.val < m ∧ ti.endpoint tables f = ok cfg ∧
      PartitionIn cfg p ∧ q < 4 ∧ q < cfg.roles.val ∧ partAt cfg q ≠ p ∧ i = f.val * 4 + q))

theorem oinv_zero (tables : T) (s : ASt) (p : Nat) : OInv ti tables s p 0 s :=
  ⟨Rest.refl _, fun f _ h => by omega, fun _ _ => ⟨rfl, rfl⟩, fun _ h => by omega,
    fun _ => Or.inl rfl⟩

/-- Verus `lemma_reinit_round`. -/
theorem oinv_step {tables : T} {s st st2 : ASt} {p m : Nat} {e : Usize} {cfg : ECfg}
    (h : OInv ti tables s p m st) (hr : Round cfg m p st2 st)
    (hcfg : ti.endpoint tables e = ok cfg) (he : e.val = m) : OInv ti tables s p (m + 1) st2 := by
  obtain ⟨h1, h2, h3, hx, h4⟩ := h
  obtain ⟨r1, r2, r3, r4, r5⟩ := hr
  refine ⟨r1.trans h1, fun f cfgf hf hcf => ?_, fun i hi => ?_, fun m' hm' => ?_, fun i => ?_⟩
  · by_cases hfm : f.val < m
    · obtain ⟨o1, o2⟩ := h2 f cfgf hfm hcf
      refine ⟨fun hin => ⟨fun i i1 i2 => ?_, fun q q1 q2 q3 => ?_⟩, fun hn i i1 i2 => ?_⟩
      · obtain ⟨a, b⟩ := r2 i (by omega)
        rw [a, b]; exact (o1 hin).1 i i1 i2
      · have := (o1 hin).2 q q1 q2 q3
        rcases r5 (f.val * 4 + q) with h | h
        · rw [h]; exact this
        · exact h.1
      · obtain ⟨a, b⟩ := r2 i (by omega)
        rw [a, b]; exact o2 hn i i1 i2
    · have hfe : f = e := by scalar_tac
      subst hfe
      have hcc : cfgf = cfg := by rw [hcf] at hcfg; exact ok_inj hcfg
      subst hcc
      have hfm' : f.val = m := he
      rw [hfm']
      refine ⟨r3, fun hn i i1 i2 => ?_⟩
      rw [r4 hn]; exact h3 i (by omega)
  · obtain ⟨a, b⟩ := r2 i (by omega)
    rw [a, b]; exact h3 i (by omega)
  · by_cases hmm : m' < m
    · exact hx m' hmm
    · exact ⟨e, cfg, by omega, hcfg⟩
  · rcases r5 i with h | ⟨ht, hin, q, q1, q2, q3, q4⟩
    · rw [h]
      rcases h4 i with h' | ⟨ht, f, cfgf, q, hf, rest⟩
      · exact Or.inl h'
      · exact Or.inr ⟨ht, f, cfgf, q, by omega, rest⟩
    · exact Or.inr ⟨ht, e, cfg, q, by omega, hcfg, hin, q1, q2, q3, by rw [he]; exact q4⟩

theorem reinit_loop_spec {tables : T} {s st s' : ASt} {p : U8} {n e : Usize}
    (he : e.val ≤ 8) (hen : e.val ≤ n.val) (hinv : OInv ti tables s p.val e.val st)
    (h : arch.cm4.entry.endpoint_reinit_loop0 ti tables st p n e = ok s') :
    OInv ti tables s p.val (min n.val 8) s' := by
  unfold arch.cm4.entry.endpoint_reinit_loop0 at h
  refine loop_inv _
    (fun x => OInv ti tables s p.val x.2.val x.1 ∧ x.2.val ≤ 8 ∧ x.2.val ≤ n.val)
    (fun y => OInv ti tables s p.val (min n.val 8) y) ?_ ?_ _ _ ⟨hinv, he, hen⟩ h
  · rintro ⟨st, e⟩ ⟨st', e'⟩ ⟨hinv, he, hen⟩ hb'
    dsimp only at hinv he hen hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0.body at hb'
    simp only [max_endpoints] at hb'
    peel hb'
    all_goals
      have h2 : e'.val = e.val + 1 := by have := usize_add_ok ‹e + 1#usize = ok _›; scalar_tac
      have he8 : e.val < 8 := by scalar_tac
      have hen' : e.val < n.val := by scalar_tac
      refine ⟨?_, by omega, by omega⟩
      rw [h2]
    · have hin := (partition_in_spec ‹arch.cm4.entry.partition_in _ p = ok _›).mp ‹_ = true›
      have hcc := clear_channels_inv he8 ‹arch.cm4.entry.clear_channels st e = ok _›
      have ht := told_loop_spec (by scalar_tac) (tinv_zero _ _ _ _)
        ‹arch.cm4.entry.endpoint_reinit_loop0_loop0 _ p e _ 0#usize = ok _›
      exact oinv_step hinv (round_in hcc ht hin) ‹ti.endpoint tables e = ok _› rfl
    · have hn : ¬ PartitionIn (‹ECfg› : ECfg) p.val := fun hin =>
        ‹¬ _ = true› ((partition_in_spec ‹arch.cm4.entry.partition_in _ p = ok _›).mpr hin)
      exact oinv_step hinv (round_out hn) ‹ti.endpoint tables e = ok _› rfl
  · rintro ⟨st, e⟩ y ⟨hinv, he, hen⟩ hb'
    dsimp only at hinv he hen hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_loop0.body at hb'
    simp only [max_endpoints] at hb'
    peel hb'
    · have : min n.val 8 = e.val := by scalar_tac
      rw [this]; exact hinv
    · have : min n.val 8 = e.val := by scalar_tac
      rw [this]; exact hinv

theorem endpoint_reinit_inv {tables : T} {s s' : ASt} {p : U8}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') :
    ∃ n, ti.endpoint_count tables = ok n ∧ OInv ti tables s p.val (min n.val 8) s' := by
  unfold arch.cm4.entry.endpoint_reinit at h
  simp only [bind_eq_ok] at h
  obtain ⟨n, hn, h⟩ := h
  exact ⟨n, hn, reinit_loop_spec (by scalar_tac) (by scalar_tac) (oinv_zero _ _ _) h⟩

/-! ## `endpoint_reinit_one` -/

theorem reinit_one_loop0_spec {i base c : Usize} {s0 s s' : ASt} (hi : i.val = 16)
    (hc : c.val ≤ 16) (hinv : CInv s0 base.val c.val s)
    (h : arch.cm4.entry.endpoint_reinit_one_loop0 i s base c = ok s') :
    CInv s0 base.val 16 s' := by
  unfold arch.cm4.entry.endpoint_reinit_one_loop0 at h
  refine loop_inv _ (fun x => CInv s0 base.val x.2.val x.1 ∧ x.2.val ≤ 16)
    (fun r => CInv s0 base.val 16 r) ?_ ?_ _ _ ⟨hinv, hc⟩ h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ ⟨hinv, hc⟩ hb'
    dsimp only at hinv hc hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop0.body at hb'
    peel hb'
    have h1 := usize_add_ok ‹base + c = ok _›
    have h2 : c'.val = c.val + 1 := by have := usize_add_ok ‹c + 1#usize = ok _›; scalar_tac
    obtain ⟨hlt, rfl⟩ := index_mut_ok ‹st.fifos.index_mut_usize _ = ok _›
    obtain ⟨_, rfl⟩ := update_ok ‹st.delivered.update _ _ = ok _›
    have hcl : c.val < 16 := by scalar_tac
    refine ⟨?_, by omega⟩
    rw [h2]
    exact cinv_step hinv h1 (by scalar_tac)
  · rintro ⟨st, c⟩ y ⟨hinv, hc⟩ hb'
    dsimp only at hinv hc hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop0.body at hb'
    peel hb'
    have hc16 : c.val = 16 := by scalar_tac
    rw [← hc16]; exact hinv

/-- The invariant of the loop that sets the four flags from index `rb`. -/
def FInv (s1 : ASt) (rb r : Nat) (st : ASt) : Prop :=
  Rest st s1 ∧ st.fifos = s1.fifos ∧ st.delivered = s1.delivered ∧
  (∀ i, rb ≤ i → i < rb + r → peerAt st i = true) ∧
  (∀ i, ¬ (rb ≤ i ∧ i < rb + r) → peerAt st i = peerAt s1 i)

theorem finv_zero (s1 : ASt) (rb : Nat) : FInv s1 rb 0 s1 :=
  ⟨Rest.refl _, rfl, rfl, fun i a b => by omega, fun _ _ => rfl⟩

theorem finv_step {s1 st : ASt} {rb r : Nat} {i : Usize} (h : FInv s1 rb r st)
    (hi : i.val = rb + r) (hlt : i.val < 32) : FInv s1 rb (r + 1) (peerSet st i true) := by
  obtain ⟨hr, hf, hd, hin, hout⟩ := h
  refine ⟨hr.pc _, hf, hd, fun j h1 h2 => ?_, fun j hj => ?_⟩
  · by_cases hj : j = i.val
    · exact peerAt_set_eq _ _ _ _ hlt hj
    · rw [peerAt_set_ne _ _ _ _ hlt hj]; exact hin j h1 (by omega)
  · rw [peerAt_set_ne _ _ _ _ hlt (by omega)]; exact hout j (by omega)

theorem reinit_one_loop1_spec {rbase r : Usize} {s1 s s' : ASt} (hr : r.val ≤ 4)
    (hinv : FInv s1 rbase.val r.val s)
    (h : arch.cm4.entry.endpoint_reinit_one_loop1 s rbase r = ok s') : FInv s1 rbase.val 4 s' := by
  unfold arch.cm4.entry.endpoint_reinit_one_loop1 at h
  refine loop_inv _ (fun x => FInv s1 rbase.val x.2.val x.1 ∧ x.2.val ≤ 4)
    (fun y => FInv s1 rbase.val 4 y) ?_ ?_ _ _ ⟨hinv, hr⟩ h
  · rintro ⟨st, r⟩ ⟨st', r'⟩ ⟨hinv, hr⟩ hb'
    dsimp only at hinv hr hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop1.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    have h1 := usize_add_ok ‹rbase + r = ok _›
    have h2 : r'.val = r.val + 1 := by have := usize_add_ok ‹r + 1#usize = ok _›; scalar_tac
    obtain ⟨hlt, rfl⟩ := update_ok ‹st.peer_changed.update _ true = ok _›
    refine ⟨?_, by scalar_tac⟩
    rw [h2]
    exact finv_step hinv h1 (by scalar_tac)
  · rintro ⟨st, r⟩ y ⟨hinv, hr⟩ hb'
    dsimp only at hinv hr hb' ⊢
    unfold arch.cm4.entry.endpoint_reinit_one_loop1.body at hb'
    simp only [max_roles] at hb'
    peel hb'
    have hr4 : r.val = 4 := by scalar_tac
    rw [← hr4]; exact hinv

/-- What `endpoint_reinit_one` leaves (Verus: its `ensures`). -/
def ReinitOne (s' s : ASt) (e : Nat) : Prop :=
  Rest s' s ∧
  (∀ i, e * 16 ≤ i → i < e * 16 + 16 → fifoAt s' i = emptyFifo ∧ delivAt s' i = false) ∧
  (∀ i, e * 4 ≤ i → i < e * 4 + 4 → peerAt s' i = true) ∧
  (∀ i, ¬ (e * 16 ≤ i ∧ i < e * 16 + 16) → fifoAt s' i = fifoAt s i ∧ delivAt s' i = delivAt s i) ∧
  (∀ i, ¬ (e * 4 ≤ i ∧ i < e * 4 + 4) → peerAt s' i = peerAt s i)

theorem endpoint_reinit_one_spec {s s' : ASt} {e : Usize}
    (h : arch.cm4.entry.endpoint_reinit_one s e = ok s') : ReinitOne s' s e.val := by
  unfold arch.cm4.entry.endpoint_reinit_one at h
  simp only [max_roles, bind_eq_ok] at h
  obtain ⟨i, hi, base, hbase, s1, h1, rbase, hrbase, h⟩ := h
  have hi' : i.val = 16 := by have := usize_mul_ok hi; scalar_tac
  have hb' : base.val = e.val * 16 := by have := usize_mul_ok hbase; rw [this, hi']
  have hrb : rbase.val = e.val * 4 := by have := usize_mul_ok hrbase; scalar_tac
  have c1 := reinit_one_loop0_spec hi' (by scalar_tac) (cinv_zero _ _) h1
  have f1 := reinit_one_loop1_spec (by scalar_tac) (finv_zero _ _) h
  rw [hb'] at c1
  rw [hrb] at f1
  obtain ⟨cr, cp, cin, cout⟩ := c1
  obtain ⟨fr, ff, fd, fin, fout⟩ := f1
  have ef : ∀ i, fifoAt s' i = fifoAt s1 i := fun i => by simp only [fifoAt, ff]
  have ed : ∀ i, delivAt s' i = delivAt s1 i := fun i => by simp only [delivAt, fd]
  have ep : ∀ i, peerAt s1 i = peerAt s i := fun i => by simp only [peerAt, cp]
  refine ⟨fr.trans cr, fun i a b => ?_, fin, fun i hi => ?_, fun i hi => ?_⟩
  · rw [ef, ed]; exact cin i a b
  · rw [ef, ed]; exact cout i hi
  · rw [fout i hi]; exact ep i

/-! ## The peer-state report -/

/-- Verus `spec_role_slot`: `(arg & 0xFF) * MAX_ROLES + ((arg >> 8) & 0xF)`. -/
def roleSlot (arg : U32) : Nat := arg.val % 256 * 4 + arg.val / 256 % 16

variable {K A : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}

theorem u32_shr8_ok {a c : U32} (h : a >>> 8#i32 = ok c) : c.val = a.val / 256 := by
  have hs := UScalar.ShiftRight_IScalar_spec a 8#i32 (by decide) (by decide)
  rw [h] at hs
  have := (by simpa [Aeneas.Std.WP.spec_ok] using hs : c.val = a.val >>> (8#i32).toNat ∧ _).1
  rw [this, Nat.shiftRight_eq_div_pow]
  rfl

theorem and255 (x : U32) : (x &&& 255#u32).val = x.val % 256 := by
  rw [UScalar.val_and]
  have h255 : (255#u32).val = 255 := rfl
  rw [h255]
  exact Nat.and_two_pow_sub_one_eq_mod x.val 8

theorem and15 (x : U32) : (x &&& 15#u32).val = x.val % 16 := by
  rw [UScalar.val_and]
  have h15 : (15#u32).val = 15 := rfl
  rw [h15]
  exact Nat.and_two_pow_sub_one_eq_mod x.val 4

theorem cast_usize_u32 (x : U32) : (UScalar.cast .Usize x).val = x.val := by scalar_tac

set_option maxHeartbeats 8000000 in
/-- An accepted argument's Endpoint and role are the fields of the argument
word (Verus: `spec_role_slot(arg)` is the slot `role_slot(e, role)`). -/
theorem args_slot {k : K} {tables : T} {arg ptr len : U32} {e role peer : Usize} {cfg : ECfg}
    (h : arch.cm4.entry.endpoint_args ki ti k tables arg ptr len = ok (some (e, role, peer, cfg))) :
    e.val = arg.val % 256 ∧ role.val = arg.val / 256 % 16 ∧
    ∃ n, ti.endpoint_count tables = ok n ∧ e.val < n.val := by
  unfold arch.cm4.entry.endpoint_args at h
  simp only [max_roles, max_endpoints, lift, bind_ok] at h
  simp only [bind_eq_ok] at h
  obtain ⟨i5, hi5, i12, hi12, i16, hi16, h⟩ := h
  ite1 h
  simp only [bind_eq_ok] at h
  obtain ⟨i6, hi6, h⟩ := h
  ite1 h
  ite1 h
  ite1 h
  ite1 h
  ite1 h
  simp only [bind_eq_ok] at h
  obtain ⟨c, hcfg, h⟩ := h
  ite1 h
  ite1 h
  ite1 h
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, ok1, hok1, h⟩ := h
  rcases ite_cases h with ⟨hok, h⟩ | ⟨_, h⟩
  · simp at h
    obtain ⟨rfl, rfl, rfl, rfl⟩ := h
    have h8 := u32_shr8_ok hi5
    exact ⟨by rw [cast_usize_u32, and255], by rw [cast_usize_u32, and15, h8], i6, hi6,
      by have := ‹¬ UScalar.cast .Usize (arg &&& 255#u32) ≥ i6›; scalar_tac⟩
  · simp at h

theorem codes_ne : arch.cm4.entry.ENDPOINT_OK ≠ arch.cm4.entry.ENDPOINT_PEER ∧
    arch.cm4.entry.ENDPOINT_FULL ≠ arch.cm4.entry.ENDPOINT_PEER ∧
    arch.cm4.entry.ENDPOINT_EMPTY ≠ arch.cm4.entry.ENDPOINT_PEER ∧
    arch.cm4.entry.ENDPOINT_REFUSED ≠ arch.cm4.entry.ENDPOINT_PEER := by
  rw [ep_codes.1, ep_codes.2.1, ep_codes.2.2.1, ep_codes.2.2.2.1, ep_codes.2.2.2.2]
  decide

theorem channel_push_keeps {st st1 : ASt} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_push st ch cap = ok (o, st1)) :
    st1.peer_changed = st.peer_changed ∧ st1.delivered = st.delivered ∧ Rest st1 st := by
  unfold arch.cm4.entry.channel_push at h
  peel h
  all_goals exact ⟨rfl, rfl, (Rest.refl _).f _⟩

theorem channel_pop_keeps {st st1 : ASt} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_pop st ch cap = ok (o, st1)) :
    st1.peer_changed = st.peer_changed ∧ st1.delivered = st.delivered ∧ Rest st1 st := by
  unfold arch.cm4.entry.channel_pop at h
  peel h
  all_goals exact ⟨rfl, rfl, (Rest.refl _).f _⟩

/-- The peer-state clauses of the two cores (Verus: the three `ENDPOINT_PEER`
clauses of `endpoint_send_core` and `endpoint_recv_core`, A-P6, R42.3), and
the converse of the first, which Verus does not state: the report is given
exactly when the argument was accepted and the role's flag was set. -/
def PeerReport (accepted : Prop) (code : U32) (arg : U32) (s s' : ASt) (same : Prop) : Prop :=
  (code = arch.cm4.entry.ENDPOINT_PEER ↔ accepted ∧ peerAt s (roleSlot arg) = true) ∧
  (code = arch.cm4.entry.ENDPOINT_PEER →
    peerAt s (roleSlot arg) = true ∧ peerAt s' (roleSlot arg) = false ∧
    (∀ i, i ≠ roleSlot arg → peerAt s' i = peerAt s i) ∧
    s'.fifos = s.fifos ∧ s'.delivered = s.delivered ∧ Rest s' s ∧ same) ∧
  (code ≠ arch.cm4.entry.ENDPOINT_PEER → code ≠ arch.cm4.entry.ENDPOINT_REFUSED →
    roleSlot arg < 32 ∧ peerAt s (roleSlot arg) = false) ∧
  (code ≠ arch.cm4.entry.ENDPOINT_PEER → s'.peer_changed = s.peer_changed)

/-- Whether `endpoint_args` accepted the argument. -/
def Accepted (ki : arch.bound.KernelOps K) (ti : arch.cm4.entry.Tables T) (k : K) (tables : T)
    (arg ptr len : U32) : Prop :=
  ∃ e role peer cfg,
    arch.cm4.entry.endpoint_args ki ti k tables arg ptr len = ok (some (e, role, peer, cfg))

set_option maxHeartbeats 8000000 in
theorem send_peer_report {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt}
    {arg ptr len code : U32}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len
      = ok (code, k', hw', s')) :
    PeerReport (Accepted ki ti k tables arg ptr len) code arg s s' (k' = k ∧ hw' = hw) := by
  unfold arch.cm4.entry.endpoint_send_core at h
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, h⟩ := h
  cases o with
  | none =>
    dsimp only at h
    simp only [bind_eq_ok] at h
    obtain ⟨k1, hk1, h⟩ := h
    have h := ok_inj h
    simp only [Prod.mk.injEq] at h
    obtain ⟨rfl, rfl, rfl, rfl⟩ := h
    refine ⟨⟨fun hc => absurd hc codes_ne.2.2.2, fun ⟨⟨e, role, peer, cfg, ha⟩, _⟩ => ?_⟩,
      fun hc => absurd hc codes_ne.2.2.2, fun _ hr => absurd rfl hr, fun _ => rfl⟩
    rw [ho] at ha; simp at ha
  | some a =>
    obtain ⟨e, role, peer, cfg⟩ := a
    dsimp only at h
    simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
    obtain ⟨rs, hrs, b, hb, h⟩ := h
    have hslot := args_slot ho
    have hrs' : rs.val = roleSlot arg := by
      rw [role_slot_ok hrs, hslot.1, hslot.2.1]; rfl
    obtain ⟨hlt, hbv⟩ := index_ok' hb
    have hpa : peerAt s (roleSlot arg) = b := by
      simp [peerAt, List.getD_eq_getElem?_getD, ← hrs', hbv]
    have hacc : Accepted ki ti k tables arg ptr len := ⟨_, _, _, _, ho⟩
    rcases ite_cases h with ⟨hbt, h⟩ | ⟨hbf, h⟩
    · simp only [bind_eq_ok] at h
      obtain ⟨a1, ha1, h⟩ := h
      obtain ⟨_, rfl⟩ := update_ok ha1
      have h := ok_inj h
      simp only [Prod.mk.injEq] at h
      obtain ⟨rfl, rfl, rfl, rfl⟩ := h
      have hp1 : peerAt s (roleSlot arg) = true := by rw [hpa]; exact hbt
      refine ⟨⟨fun _ => ⟨hacc, hp1⟩, fun _ => rfl⟩,
        fun _ => ⟨hp1, peerAt_set_eq s rs false _ (by scalar_tac) hrs'.symm,
          fun i hi => peerAt_set_ne s rs false i (by scalar_tac) (by omega), rfl, rfl,
          (Rest.refl _).pc _, rfl, rfl⟩,
        fun hc => absurd rfl hc, fun hc => absurd rfl hc⟩
    · have key : code ≠ arch.cm4.entry.ENDPOINT_PEER ∧ s'.peer_changed = s.peer_changed := by
        peel h
        all_goals
          have hk := (channel_push_keeps ‹arch.cm4.entry.channel_push _ _ _ = ok _›).1
          first
          | exact ⟨codes_ne.1, hk⟩
          | exact ⟨codes_ne.2.1, hk⟩
          | exact ⟨codes_ne.2.2.2, hk⟩
      have hp0 : peerAt s (roleSlot arg) = false := by rw [hpa]; simpa using hbf
      refine ⟨⟨fun hc => absurd hc key.1, fun ⟨_, hp⟩ => ?_⟩, fun hc => absurd hc key.1,
        fun _ _ => ⟨by rw [← hrs']; scalar_tac, hp0⟩, fun _ => key.2⟩
      rw [hp0] at hp; cases hp

set_option maxHeartbeats 8000000 in
theorem recv_peer_report {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt}
    {arg ptr len code : U32} {g : verus_builtin.Ghost verus_builtin.int}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len
      = ok ((code, g), k', hw', s')) :
    PeerReport (Accepted ki ti k tables arg ptr len) code arg s s' (k' = k ∧ hw' = hw) := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  simp only [bind_eq_ok] at h
  obtain ⟨o, ho, h⟩ := h
  cases o with
  | none =>
    dsimp only at h
    simp only [bind_eq_ok] at h
    obtain ⟨k1, hk1, g1, hg1, h⟩ := h
    have h := ok_inj h
    simp only [Prod.mk.injEq] at h
    obtain ⟨⟨rfl, rfl⟩, rfl, rfl, rfl⟩ := h
    refine ⟨⟨fun hc => absurd hc codes_ne.2.2.2, fun ⟨⟨e, role, peer, cfg, ha⟩, _⟩ => ?_⟩,
      fun hc => absurd hc codes_ne.2.2.2, fun _ hr => absurd rfl hr, fun _ => rfl⟩
    rw [ho] at ha; simp at ha
  | some a =>
    obtain ⟨e, role, peer, cfg⟩ := a
    dsimp only at h
    simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
    obtain ⟨rs, hrs, b, hb, h⟩ := h
    have hslot := args_slot ho
    have hrs' : rs.val = roleSlot arg := by
      rw [role_slot_ok hrs, hslot.1, hslot.2.1]; rfl
    obtain ⟨hlt, hbv⟩ := index_ok' hb
    have hpa : peerAt s (roleSlot arg) = b := by
      simp [peerAt, List.getD_eq_getElem?_getD, ← hrs', hbv]
    have hacc : Accepted ki ti k tables arg ptr len := ⟨_, _, _, _, ho⟩
    rcases ite_cases h with ⟨hbt, h⟩ | ⟨hbf, h⟩
    · simp only [bind_eq_ok] at h
      obtain ⟨a1, ha1, g1, hg1, h⟩ := h
      obtain ⟨_, rfl⟩ := update_ok ha1
      have h := ok_inj h
      simp only [Prod.mk.injEq] at h
      obtain ⟨⟨rfl, rfl⟩, rfl, rfl, rfl⟩ := h
      have hp1 : peerAt s (roleSlot arg) = true := by rw [hpa]; exact hbt
      refine ⟨⟨fun _ => ⟨hacc, hp1⟩, fun _ => rfl⟩,
        fun _ => ⟨hp1, peerAt_set_eq s rs false _ (by scalar_tac) hrs'.symm,
          fun i hi => peerAt_set_ne s rs false i (by scalar_tac) (by omega), rfl, rfl,
          (Rest.refl _).pc _, rfl, rfl⟩,
        fun hc => absurd rfl hc, fun hc => absurd rfl hc⟩
    · have key : code ≠ arch.cm4.entry.ENDPOINT_PEER ∧ s'.peer_changed = s.peer_changed := by
        peel h
        all_goals
          have hk := (channel_pop_keeps ‹arch.cm4.entry.channel_pop _ _ _ = ok _›).1
          first
          | exact ⟨codes_ne.1, hk⟩
          | exact ⟨codes_ne.2.2.1, hk⟩
          | exact ⟨codes_ne.2.2.2, hk⟩
      have hp0 : peerAt s (roleSlot arg) = false := by rw [hpa]; simpa using hbf
      refine ⟨⟨fun hc => absurd hc key.1, fun ⟨_, hp⟩ => ?_⟩, fun hc => absurd hc key.1,
        fun _ _ => ⟨by rw [← hrs']; scalar_tac, hp0⟩, fun _ => key.2⟩
      rw [hp0] at hp; cases hp

/-! ## What the statements say of the whole re-initialization -/

/-- Channel `i` is as it was. -/
def ChanKept (s' s : ASt) (i : Nat) : Prop := fifoAt s' i = fifoAt s i ∧ delivAt s' i = delivAt s i

/-- Channel `i` is empty and its delivery latch clear. -/
def ChanEmpty (s' : ASt) (i : Nat) : Prop := fifoAt s' i = emptyFifo ∧ delivAt s' i = false

/-- **`clear_channels` (Verus: its `ensures`)**: every channel of the
Endpoint empty and its latch clear, every other channel and latch as it
was, the flags and the other fields as they were. -/
theorem clear_channels_spec {s s' : ASt} {e : Usize} (he : e.val < 8)
    (h : arch.cm4.entry.clear_channels s e = ok s') :
    EndpointCleared s' e.val ∧
    (∀ i, ¬ (e.val * 16 ≤ i ∧ i < e.val * 16 + 16) → ChanKept s' s i) ∧
    s'.peer_changed = s.peer_changed ∧ Rest s' s := by
  obtain ⟨h1, h2, h3, h4⟩ := clear_channels_inv he h
  exact ⟨h3, h4, h2, h1⟩

/-- What `endpoint_reinit` for Partition `p` leaves (Verus: its `ensures`):
the other fields as they were; `reinit_done` for every Endpoint of the
configuration; and, beyond Verus's clauses, the channels past the
configuration's Endpoints as they were, no flag cleared, and a flag changed
only for a role of another Partition on an Endpoint of `p`. -/
def ReinitSpec (ti : arch.cm4.entry.Tables T) (tables : T) (s : ASt) (p : U8) (s' : ASt) : Prop :=
  ∃ n, ti.endpoint_count tables = ok n ∧ Rest s' s ∧
    (∀ (e : Usize) cfg, e.val < 8 → e.val < n.val → ti.endpoint tables e = ok cfg →
      ReinitDone cfg s' s e.val p.val) ∧
    (∀ i, min n.val 8 * 16 ≤ i → ChanKept s' s i) ∧
    (∀ i, peerAt s i = true → peerAt s' i = true) ∧
    (∀ i, peerAt s' i ≠ peerAt s i → ∃ (e : Usize) (cfg : ECfg), ∃ q, e.val < 8 ∧ e.val < n.val ∧
      ti.endpoint tables e = ok cfg ∧ PartitionIn cfg p.val ∧ q < 4 ∧ q < cfg.roles.val ∧
      partAt cfg q ≠ p.val ∧ i = e.val * 4 + q)

/-- **`endpoint_reinit` (Verus: its `ensures`, R14.10, R42.3, A-P6).** -/
theorem endpoint_reinit_spec {tables : T} {s s' : ASt} {p : U8}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') : ReinitSpec ti tables s p s' := by
  obtain ⟨n, hn, h1, h2, h3, _, h4⟩ := endpoint_reinit_inv h
  refine ⟨n, hn, h1, fun e cfg he8 hen hc => h2 e cfg (by omega) hc, h3, fun i hi => ?_,
    fun i hi => ?_⟩
  · rcases h4 i with h | h
    · rw [h]; exact hi
    · exact h.1
  · rcases h4 i with h | ⟨_, e, cfg, q, he, rest⟩
    · exact absurd h hi
    · exact ⟨e, cfg, q, by omega, by omega, rest⟩

/-- Every channel is as it was or empty after `endpoint_reinit`. -/
theorem endpoint_reinit_chan {tables : T} {s s' : ASt} {p : U8}
    (h : arch.cm4.entry.endpoint_reinit ti tables s p = ok s') (i : Nat) :
    ChanKept s' s i ∨ ChanEmpty s' i := by
  obtain ⟨n, hn, h1, h2, h3, hx, h4⟩ := endpoint_reinit_inv h
  by_cases hi : min n.val 8 * 16 ≤ i
  · exact Or.inl (h3 i hi)
  · obtain ⟨f, cfg, hf, hc⟩ := hx (i / 16) (by omega)
    obtain ⟨o1, o2⟩ := h2 f cfg (by omega) hc
    by_cases hin : PartitionIn cfg p.val
    · exact Or.inr ((o1 hin).1 i (by omega) (by omega))
    · exact Or.inl (o2 hin i (by omega) (by omega))

/-- What `Rest` keeps (Verus: `arch_frame` and the HW-13 clause). -/
theorem Rest.arch_frame {s' s : ASt} (h : Rest s' s) :
    s'.levels = s.levels ∧ s'.current_partition = s.current_partition ∧
    s'.pending_unwind = s.pending_unwind ∧ s'.chain = s.chain ∧
    s'.chain_levels = s.chain_levels ∧ s'.last_switch = s.last_switch := by
  unfold Rest at h
  rw [h]
  exact ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-! ## Where a Partition's stop or restart reaches the Endpoints: `apply_core` -/

/-- A sequence of re-initializations, each for a Partition whose DMA-stop
mark the Kernel interface gave up (`take_stop_dma` answered `true`; the
Kernel sets the mark on a Partition's stop and on its restart). -/
inductive Reinits (ki : arch.bound.KernelOps K) (ti : arch.cm4.entry.Tables T) (tables : T) :
    ASt → ASt → Prop
  | refl (s : ASt) : Reinits ki ti tables s s
  | step {s s1 s2 : ASt} {p : U8} {k k1 : K} (h : Reinits ki ti tables s s1)
      (hm : ki.take_stop_dma k p = ok (true, k1))
      (hr : arch.cm4.entry.endpoint_reinit ti tables s1 p = ok s2) : Reinits ki ti tables s s2

/-- **One Partition's turn in `apply_core`**: the Endpoint state is
re-initialized for the Partition exactly when its mark was taken, and is
as it was otherwise. -/
theorem apply_loop1_body_state {k k2 : K} {hw hw2 : A} {tables : T} {np p p1 : Usize}
    {st st1 : ASt}
    (h : arch.cm4.entry.apply_core_loop1.body ki ai ti tables np k hw st p
      = ok (ControlFlow.cont (k2, hw2, st1, p1))) :
    ∃ b k1, ki.take_stop_dma k (UScalar.cast .U8 p) = ok (b, k1) ∧
      (b = true → arch.cm4.entry.endpoint_reinit ti tables st (UScalar.cast .U8 p) = ok st1) ∧
      (b = false → st1 = st) := by
  unfold arch.cm4.entry.apply_core_loop1.body at h
  peel h
  all_goals
    refine ⟨_, _, ‹ki.take_stop_dma k _ = ok _›, ?_, ?_⟩
  all_goals first
    | (intro _; assumption)
    | (intro _; rfl)
    | (intro hb; simp_all)

theorem apply_loop1_reinits {k k' : K} {hw hw' : A} {tables : T} {np p : Usize} {s0 st st' : ASt}
    (hinv : Reinits ki ti tables s0 st)
    (h : arch.cm4.entry.apply_core_loop1 ki ai ti k hw tables st np p = ok (k', hw', st')) :
    Reinits ki ti tables s0 st' := by
  unfold arch.cm4.entry.apply_core_loop1 at h
  refine loop_inv _ (fun x => Reinits ki ti tables s0 x.2.2.1)
    (fun y => Reinits ki ti tables s0 y.2.2) ?_ ?_ _ _ hinv h
  · rintro ⟨k, hw, st, p⟩ ⟨k2, hw2, st1, p1⟩ hinv hb'
    dsimp only at hinv hb' ⊢
    obtain ⟨b, k1, hm, ht, hf⟩ := apply_loop1_body_state hb'
    cases b with
    | true => exact Reinits.step hinv hm (ht rfl)
    | false => rw [hf rfl]; exact hinv
  · rintro ⟨k, hw, st, p⟩ ⟨k2, hw2, st1⟩ hinv hb'
    dsimp only at hinv hb' ⊢
    unfold arch.cm4.entry.apply_core_loop1.body at hb'
    peel hb'
    exact hinv

set_option maxHeartbeats 4000000 in
/-- **`apply_core` changes the Endpoint state by such re-initializations
only.** -/
theorem apply_core_reinits {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    Reinits ki ti tables s s' := by
  unfold arch.cm4.entry.apply_core at h
  peel h
  all_goals exact apply_loop1_reinits (Reinits.refl _) (by assumption)

/-- Through any such sequence: the other fields are kept, no flag is
cleared, and every channel is as it was or empty. -/
theorem Reinits.keeps {tables : T} {s s' : ASt} (h : Reinits ki ti tables s s') :
    Rest s' s ∧ (∀ i, peerAt s i = true → peerAt s' i = true) ∧
    (∀ i, ChanKept s' s i ∨ ChanEmpty s' i) := by
  induction h with
  | refl => exact ⟨Rest.refl _, fun _ h => h, fun _ => Or.inl ⟨rfl, rfl⟩⟩
  | step _ _ hr ih =>
    obtain ⟨i1, i2, i3⟩ := ih
    obtain ⟨n, _, r1, _, _, r4, _⟩ := endpoint_reinit_spec hr
    refine ⟨r1.trans i1, fun i hi => r4 i (i2 i hi), fun i => ?_⟩
    rcases endpoint_reinit_chan hr i with ⟨a, b⟩ | he
    · rcases i3 i with ⟨c, d⟩ | ⟨c, d⟩
      · exact Or.inl ⟨a.trans c, b.trans d⟩
      · exact Or.inr ⟨a.trans c, b.trans d⟩
    · exact Or.inr he

/-- **A re-initialization is not undone by the ones after it** in the same
entry: the Endpoints of the Partition are still empty and its peers still
told when `apply_core` returns. -/
theorem reinit_stays {tables : T} {s1 s2 s' : ASt} {p : U8} {n : Usize}
    (hn : ti.endpoint_count tables = ok n)
    (hr : arch.cm4.entry.endpoint_reinit ti tables s1 p = ok s2)
    (hc : Reinits ki ti tables s2 s') {e : Usize} {cfg : ECfg} (he8 : e.val < 8)
    (hen : e.val < n.val) (hcfg : ti.endpoint tables e = ok cfg) (hin : PartitionIn cfg p.val) :
    EndpointCleared s' e.val ∧ PeersTold s' cfg e.val p.val := by
  obtain ⟨n', hn', _, r2, _⟩ := endpoint_reinit_spec hr
  have hnn : n' = n := by rw [hn] at hn'; exact (ok_inj hn').symm
  subst hnn
  obtain ⟨hcl, htold⟩ := (r2 e cfg he8 hen hcfg).1 hin
  obtain ⟨_, k2, k3⟩ := hc.keeps
  refine ⟨fun i a b => ?_, fun q q1 q2 q3 => k2 _ (htold q q1 q2 q3)⟩
  rcases k3 i with ⟨c, d⟩ | h
  · obtain ⟨x, y⟩ := hcl i a b
    exact ⟨c.trans x, d.trans y⟩
  · exact h

/-! ### The mark, for the Kernel `rsk-kernel` links -/

section Linked
variable {NT NR NP NL NS NE : Usize}

/-- The DMA-stop mark of Partition `p` in the Kernel's state (set by a
Partition's stop and by its restart: `Sched/Contain.lean`,
`stop_partition_flags`, `restart_partition_flags`). -/
def markAt (k : rsk_logic.logic.kernel.Kernel NT NR NP NL NS NE) (p : Nat) : Bool :=
  k.stop_dma.val.getD p false

/-- **`Bound::take_stop_dma` answers the mark**, and gives it up: `true`
exactly for a Partition of the configuration whose mark is set, which it
clears, writing nothing else; `false` leaves the Kernel as it was. -/
theorem bound_take_stop_dma {b b' : arch.bound.Bound NT NR NP NL NS NE} {p : U8} {x : Bool}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma b p = ok (x, b')) :
    (x = true ↔ p.val < NP.val ∧ markAt b.kernel p.val = true) ∧
    (x = true → markAt b'.kernel p.val = false ∧
      ∀ q, q ≠ p.val → markAt b'.kernel q = markAt b.kernel q) ∧
    (x = false → b' = b) := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma at h
  have hc : (UScalar.cast .Usize p).val = p.val := by scalar_tac
  peel h
  · refine ⟨⟨fun hx => (by cases hx), fun ⟨hp, _⟩ => ?_⟩, fun hx => (by cases hx), fun _ => rfl⟩
    exfalso; scalar_tac
  · have hx : x = true := ‹x = true›
    subst hx
    have hv := (index_ok' ‹b.kernel.stop_dma.index_usize _ = ok _›).2
    rw [hc] at hv
    have hm : markAt b.kernel p.val = true := by
      simp [markAt, List.getD_eq_getElem?_getD, hv]
    have hk := ‹rsk_logic.logic.kernel.Kernel.ack_stop_dma b.kernel b.cfg p = ok _›
    unfold rsk_logic.logic.kernel.Kernel.ack_stop_dma at hk
    simp only [lift, bind_ok, bind_eq_ok] at hk
    obtain ⟨a, ha, hk⟩ := hk
    obtain ⟨hlt, rfl⟩ := update_ok ha
    have hk := ok_inj hk
    subst hk
    refine ⟨⟨fun _ => ⟨by scalar_tac, hm⟩, fun _ => rfl⟩, fun _ => ⟨?_, fun q hq => ?_⟩,
      fun hx => (by cases hx)⟩
    · simp only [markAt]
      rw [getD_set _ _ _ _ _ hlt]; simp [hc]
    · simp only [markAt]
      rw [getD_set _ _ _ _ _ hlt]; simp [hc, hq]
  · have hx : x = false := by simpa using ‹¬ x = true›
    subst hx
    have hv := (index_ok' ‹b.kernel.stop_dma.index_usize _ = ok _›).2
    rw [hc] at hv
    have hm : markAt b.kernel p.val = false := by
      simp [markAt, List.getD_eq_getElem?_getD, hv]
    refine ⟨⟨fun hx => (by cases hx), fun ⟨_, h1⟩ => ?_⟩, fun hx => (by cases hx), fun _ => rfl⟩
    rw [hm] at h1; cases h1

/-- **One Partition's turn in `apply_core` on the linked Kernel**: the
Endpoint state is re-initialized for the Partition exactly when its mark
was set, and is as it was otherwise. -/
theorem apply_turn_linked {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    (hts : ∀ b p, ki.take_stop_dma b p =
      arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma b p)
    {k k2 : arch.bound.Bound NT NR NP NL NS NE} {hw hw2 : A} {tables : T} {np p p1 : Usize}
    {st st1 : ASt} (hp : p.val < NP.val) (hp8 : p.val < 256)
    (h : arch.cm4.entry.apply_core_loop1.body ki ai ti tables np k hw st p
      = ok (ControlFlow.cont (k2, hw2, st1, p1))) :
    (markAt k.kernel p.val = true →
      arch.cm4.entry.endpoint_reinit ti tables st (UScalar.cast .U8 p) = ok st1) ∧
    (markAt k.kernel p.val = false → st1 = st) := by
  obtain ⟨b, k1, hm, ht, hf⟩ := apply_loop1_body_state h
  rw [hts] at hm
  obtain ⟨m1, _, _⟩ := bound_take_stop_dma hm
  have hc := cast_u8_small hp8
  rw [hc] at m1
  refine ⟨fun hmk => ht (m1.mpr ⟨hp, hmk⟩), fun hmk => hf ?_⟩
  cases b with
  | false => rfl
  | true => have := (m1.mp rfl).2; rw [hmk] at this; cases this

end Linked

/-! ## The reports: A-P7 re-initialization of one Endpoint -/

theorem rejection_core_state {k k' : K} {s s' : ASt} {cfg : ECfg} {e role frm : Usize}
    (h : arch.cm4.entry.rejection_core ki k s cfg e role frm = ok (k', s')) :
    s' = s ∨ arch.cm4.entry.endpoint_reinit_one s e = ok s' := by
  unfold arch.cm4.entry.rejection_core at h
  peel h
  all_goals first
    | exact Or.inl rfl
    | exact Or.inr (by assumption)

theorem ite_ok {α} {c : Prop} [Decidable c] {a b : Result α} {r : α} {P : Prop}
    (h : (if c then a else b) = ok r) (h1 : a = ok r → P) (h2 : b = ok r → P) : P := by
  rcases ite_cases h with ⟨_, h⟩ | ⟨_, h⟩
  · exact h1 h
  · exact h2 h

theorem bind_ok_k {α β} {x : Result α} {f : α → Result β} {y : β} {P : Prop}
    (h : Std.bind x f = ok y) (h1 : ∀ a, x = ok a → f a = ok y → P) : P := by
  obtain ⟨a, ha, hf⟩ := (bind_eq_ok _ _ _).mp h
  exact h1 a ha hf

/-- One step into `h : (do ..) = ok y` with no pass of `simp` over the term
(the body of `violation_core` is too deep for `peel`): a conditional is
split, a bind taken apart. -/
syntax "cstep " ident : tactic
macro_rules
  | `(tactic| cstep $h:ident) =>
    `(tactic| first
        | (refine ite_ok $h:ident ?_ ?_ <;> clear $h:ident <;> intro $h:ident)
        | (refine bind_ok_k $h:ident ?_; clear $h:ident; intro _ _ $h:ident))

set_option maxHeartbeats 2000000 in
/-- **`violation_core`** (the Endpoint_Library's reports, R41.2 and R42.4)
leaves the Endpoint state as it was or is one call of `endpoint_reinit_one`
on it (Verus: the state half of `report_served`). -/
theorem violation_core_state {k k' : K} {tables : T} {s s' : ASt} {arg : U32}
    (h : arch.cm4.entry.violation_core ki ti k tables s arg = ok (k', s')) :
    s' = s ∨ ∃ e : Usize, arch.cm4.entry.endpoint_reinit_one s e = ok s' := by
  unfold arch.cm4.entry.violation_core at h
  cstep h
  rename_i o _
  cases o with
  | none =>
    have h := ok_inj h
    simp only [Prod.mk.injEq] at h
    exact Or.inl h.2.symm
  | some t =>
    dsimp only at h
    repeat' (cstep h)
    all_goals
      have h := ok_inj h
      simp only [Prod.mk.injEq] at h
      obtain ⟨_, rfl⟩ := h
      first
        | exact Or.inl rfl
        | exact Or.inr ⟨_, by assumption⟩

/-- So a report leaves the Endpoint state as it was or one Endpoint in the
initial configuration, every other Endpoint as it was. -/
theorem violation_core_reinit {k k' : K} {tables : T} {s s' : ASt} {arg : U32}
    (h : arch.cm4.entry.violation_core ki ti k tables s arg = ok (k', s')) :
    s' = s ∨ ∃ e : Usize, ReinitOne s' s e.val := by
  rcases violation_core_state h with h | ⟨e, h⟩
  · exact Or.inl h
  · exact Or.inr ⟨e, endpoint_reinit_one_spec h⟩

/-! ## The report after a restart, and once -/

/-- **After the re-initialization for Partition `p`, the next send of a
role of another Partition on one of `p`'s Endpoints is answered with the
peer-state report**, which clears the role's flag and changes nothing
else. -/
theorem send_after_reinit {k k' : K} {hw hw' : A} {tables : T} {s s1 s2 : ASt} {p : U8}
    {arg ptr len code : U32} {e role peer : Usize} {cfg : ECfg}
    (hr : arch.cm4.entry.endpoint_reinit ti tables s p = ok s1)
    (ha : arch.cm4.entry.endpoint_args ki ti k tables arg ptr len = ok (some (e, role, peer, cfg)))
    (hin : PartitionIn cfg p.val) (hq : partAt cfg role.val ≠ p.val)
    (hs : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s1 arg ptr len
      = ok (code, k', hw', s2)) :
    code = arch.cm4.entry.ENDPOINT_PEER ∧ peerAt s2 (roleSlot arg) = false ∧
    s2.fifos = s1.fifos ∧ s2.delivered = s1.delivered ∧ k' = k ∧ hw' = hw := by
  obtain ⟨h1, h2, n, hn, hen⟩ := args_slot ha
  obtain ⟨he8, hr4, _, _, hcfg, _, hrr, _⟩ := endpoint_args_some ha
  obtain ⟨n', hn', _, r2, _⟩ := endpoint_reinit_spec hr
  have hnn : n' = n := by rw [hn] at hn'; exact (ok_inj hn').symm
  subst hnn
  have htold := ((r2 e cfg he8 hen hcfg).1 hin).2 role.val hr4 hrr hq
  have hsl : roleSlot arg = e.val * 4 + role.val := by rw [h1, h2]; rfl
  obtain ⟨p1, p2, _, _⟩ := send_peer_report hs
  have hc := p1.mpr ⟨⟨_, _, _, _, ha⟩, by rw [hsl]; exact htold⟩
  obtain ⟨_, a, _, b, c, _, d, f⟩ := p2 hc
  exact ⟨hc, a, b, c, d, f⟩

/-- The same for a receive. -/
theorem recv_after_reinit {k k' : K} {hw hw' : A} {tables : T} {s s1 s2 : ASt} {p : U8}
    {arg ptr len code : U32} {e role peer : Usize} {cfg : ECfg}
    {g : verus_builtin.Ghost verus_builtin.int}
    (hr : arch.cm4.entry.endpoint_reinit ti tables s p = ok s1)
    (ha : arch.cm4.entry.endpoint_args ki ti k tables arg ptr len = ok (some (e, role, peer, cfg)))
    (hin : PartitionIn cfg p.val) (hq : partAt cfg role.val ≠ p.val)
    (hs : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s1 arg ptr len
      = ok ((code, g), k', hw', s2)) :
    code = arch.cm4.entry.ENDPOINT_PEER ∧ peerAt s2 (roleSlot arg) = false ∧
    s2.fifos = s1.fifos ∧ s2.delivered = s1.delivered ∧ k' = k ∧ hw' = hw := by
  obtain ⟨h1, h2, n, hn, hen⟩ := args_slot ha
  obtain ⟨he8, hr4, _, _, hcfg, _, hrr, _⟩ := endpoint_args_some ha
  obtain ⟨n', hn', _, r2, _⟩ := endpoint_reinit_spec hr
  have hnn : n' = n := by rw [hn] at hn'; exact (ok_inj hn').symm
  subst hnn
  have htold := ((r2 e cfg he8 hen hcfg).1 hin).2 role.val hr4 hrr hq
  have hsl : roleSlot arg = e.val * 4 + role.val := by rw [h1, h2]; rfl
  obtain ⟨p1, p2, _, _⟩ := recv_peer_report hs
  have hc := p1.mpr ⟨⟨_, _, _, _, ha⟩, by rw [hsl]; exact htold⟩
  obtain ⟨_, a, _, b, c, _, d, f⟩ := p2 hc
  exact ⟨hc, a, b, c, d, f⟩

/-- **The report is given once**: on the state a report left, an operation
of the same role (the same Endpoint and role fields of the argument) is
not answered with the report. -/
theorem report_once_send {k k' : K} {hw hw' : A} {tables : T} {s s1 s2 : ASt}
    {arg arg2 ptr len code : U32} (hrep : PeerReport (Accepted ki ti k tables arg ptr len)
      arch.cm4.entry.ENDPOINT_PEER arg s s1 (k' = k ∧ hw' = hw))
    {k2 k3 : K} {hw2 hw3 : A} {ptr2 len2 : U32} (hsame : roleSlot arg2 = roleSlot arg)
    (hs : arch.cm4.entry.endpoint_send_core ki ai ti k2 hw2 tables s1 arg2 ptr2 len2
      = ok (code, k3, hw3, s2)) : code ≠ arch.cm4.entry.ENDPOINT_PEER := by
  intro hc
  have h0 := (hrep.2.1 rfl).2.1
  have h1 := ((send_peer_report hs).1.mp hc).2
  rw [hsame, h0] at h1
  cases h1

theorem report_once_recv {k k' : K} {hw hw' : A} {tables : T} {s s1 s2 : ASt}
    {arg arg2 ptr len code : U32} (hrep : PeerReport (Accepted ki ti k tables arg ptr len)
      arch.cm4.entry.ENDPOINT_PEER arg s s1 (k' = k ∧ hw' = hw))
    {k2 k3 : K} {hw2 hw3 : A} {ptr2 len2 : U32} {g : verus_builtin.Ghost verus_builtin.int}
    (hsame : roleSlot arg2 = roleSlot arg)
    (hs : arch.cm4.entry.endpoint_recv_core ki ai ti k2 hw2 tables s1 arg2 ptr2 len2
      = ok ((code, g), k3, hw3, s2)) : code ≠ arch.cm4.entry.ENDPOINT_PEER := by
  intro hc
  have h0 := (hrep.2.1 rfl).2.1
  have h1 := ((recv_peer_report hs).1.mp hc).2
  rw [hsame, h0] at h1
  cases h1

/-! ## Totality -/

unseal Result in
theorem total_ok {α} {m : Result α} (h : m ⦃ _ => True ⦄) : ∃ v, m = ok v := by
  cases m with
  | ret v => exact ⟨v, rfl⟩
  | vis e k => exact absurd h (by simp)
  | div => exact absurd h (by simp)

/-- A function that returns, and satisfies `P` whenever it returns. -/
theorem spec_of_total {α} {m : Result α} {P : α → Prop} (ht : m ⦃ _ => True ⦄)
    (hp : ∀ r, m = ok r → P r) : m ⦃ r => P r ⦄ := by
  obtain ⟨v, hv⟩ := total_ok ht
  rw [hv]
  exact (WP.spec_ok _).mpr (hp v hv)

variable {okT : K → Prop} {TN TP : Nat}

/-- **`endpoint_reinit` returns, with its statement**, for tables whose
accessors return. -/
theorem endpoint_reinit_total [TabT ti TN TP] (tables : T) (s : ASt) (p : U8) :
    arch.cm4.entry.endpoint_reinit ti tables s p ⦃ s' => ReinitSpec ti tables s p s' ⦄ :=
  spec_of_total (endpoint_reinit_t tables s p) (fun _ h => endpoint_reinit_spec h)

/-- **`endpoint_reinit_one` returns, with its statement**, for an Endpoint
index below `MAX_ENDPOINTS`. -/
theorem endpoint_reinit_one_total (s : ASt) (e : Usize) (he : e.val < 8) :
    arch.cm4.entry.endpoint_reinit_one s e ⦃ s' => ReinitOne s' s e.val ⦄ :=
  spec_of_total (endpoint_reinit_one_t s e he) (fun _ h => endpoint_reinit_one_spec h)

/-- **`endpoint_send_core` returns, with the peer-state clauses**, from a
Kernel state that satisfies the interface's invariant. -/
theorem send_peer_total [HwT ai] [KOpsT ki okT TN TP] [TabT ti TN TP] [GhostT] (k : K) (hw : A)
    (tables : T) (s : ASt) (arg ptr len : U32) (hk : okT k) :
    arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s arg ptr len
      ⦃ r => PeerReport (Accepted ki ti k tables arg ptr len) r.1 arg s r.2.2.2
        (r.2.1 = k ∧ r.2.2.1 = hw) ⦄ :=
  spec_of_total (WP.spec_mono (endpoint_send_core_t k hw tables s arg ptr len hk) (fun _ _ => trivial))
    (fun ⟨_, _, _, _⟩ h => send_peer_report h)

/-- **`endpoint_recv_core` returns, with the peer-state clauses.** -/
theorem recv_peer_total [HwT ai] [KOpsT ki okT TN TP] [TabT ti TN TP] [GhostT] (k : K) (hw : A)
    (tables : T) (s : ASt) (arg ptr len : U32) (hk : okT k) :
    arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s arg ptr len
      ⦃ r => PeerReport (Accepted ki ti k tables arg ptr len) r.1.1 arg s r.2.2.2
        (r.2.1 = k ∧ r.2.2.1 = hw) ⦄ :=
  spec_of_total (WP.spec_mono (endpoint_recv_core_t k hw tables s arg ptr len hk) (fun _ _ => trivial))
    (fun ⟨⟨_, _⟩, _, _, _⟩ h => recv_peer_report h)

end P18.Ep
