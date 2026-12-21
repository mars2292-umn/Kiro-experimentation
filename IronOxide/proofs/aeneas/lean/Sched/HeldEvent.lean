import Sched.HeldSlot
open Aeneas Aeneas.Std Result

/-! # The entries between a pended dispatch and its withdrawal (2026-12-16)

`withdrawn_event_restored` (`Sched/Withdrawn.lean`) supposed that the
entries between the pending of a dispatch and its withdrawal leave the
executing Job's Budget slot alone. That is proven here, of the Kernel's
functions as extracted, for any sequence of them without a dispatch, and
for any sequence of the linked Kernel's entries in which no Job is
dispatched.

- `NCl`, `NPath`: one call that is not `dispatch`; a sequence of them.
- `Pended cfg k k1`: what is assumed of the start. `Config::validate`
  accepts `cfg`, `k` is reached by the Kernel's calls from a state with no
  slot armed (`Kernel::init`'s, `init_noarm`), and `settle` made a dispatch
  pending in `k` and left `k1`.
- `held_or_put_back`: after any such sequence from `k1` the Job that was
  executing has ended; or it is on top of the same stack with the slot as
  `k1` has it; or a `settle` in the sequence that admitted no Task put the
  slot back to what it was in `k`.
- `event_comes_back`: the first call that arms the slot again, with no Job
  ended, is such a `settle`, and the instant is that of `k`.
- `withdrawal_restores`: `withdrawn_event_restored` without its premises on
  the slot, its kind, its Task and the stack.
- `entries_leave_slot`: `held_or_put_back` of the linked Kernel's entries;
  `coreret_nodisp`: every entry dispatches no Job, or is the interrupt
  entry of a dispatch vector.

What stays a premise of `withdrawal_restores`: the Job on top is in
progress, with no Overrun reported, on a started Kernel outside its safe
state; in the other cases `settle` is meant to leave the event out of
service. After a dispatch the Job is preempted, and its event is armed anew
from its Budget account when it resumes: that case is not this file's.
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The calls that are not a dispatch -/

/-- One call of a Kernel function that is not `dispatch`: those of `KIn`
(`Sched/EntryCalls.lean`), the start, a lock and an unlock. `deadline_miss`
is called with the deadline slot of its Task, as `Kernel::intake` calls it;
a deadline the timer serves is under `served`. -/
inductive NCl (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | settle (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : Option U8 × Bool)
      (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : NCl cfg k k'
  | ret (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (ec : U32) (hd : k.sched.depth > 0#usize)
      (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : NCl cfg k k'
  | observe (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (now : U64)
      (h : logic.kernel.Kernel.observe k cfg now = ok k') : NCl cfg k k'
  | charge (k : logic.kernel.Kernel NT NR NP NL NS NE) (t : U8) (rc : U32)
      (b : logic.budget.Budget NT)
      (h : logic.budget.Budget.charge k.budget t rc = ok b) : NCl cfg k { k with budget := b }
  | served (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize) (hdue : SlotDue k i)
      (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : NCl cfg k k'
  | deadline (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t i : U8)
      (hi : cfg.slot_deadline.index_usize (UScalar.cast .Usize t) = ok i)
      (h : logic.kernel.Kernel.deadline_miss k cfg t (UScalar.cast .Usize i) = ok k') :
      NCl cfg k k'
  | intake (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t sp : U8) (now : U64) (off : U8)
      (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') : NCl cfg k k'
  | fault (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind : U8) (kn : Bool)
      (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : NCl cfg k k'
  | fault_of (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind t : U8)
      (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : NCl cfg k k'
  | record (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (kind t : U8)
      (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') : NCl cfg k k'
  | ack_stop (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_stop_dma k cfg p = ok k') : NCl cfg k k'
  | ack_reinit (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (p : U8)
      (h : logic.kernel.Kernel.ack_reinit k cfg p = ok k') : NCl cfg k k'
  | start (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (hs : k.started = false)
      (h : logic.kernel.Kernel.start k cfg = ok k') : NCl cfg k k'
  | lock (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : U8) (v : Bool)
      (h : logic.kernel.Kernel.svc_lock k cfg r = ok (v, k')) : NCl cfg k k'
  | unlock (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (r : U8) (v : Bool)
      (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (v, k')) : NCl cfg k k'

/-- A sequence of calls, none of them `dispatch`. -/
abbrev NPath (cfg : logic.Config NT NR NP) :
    logic.kernel.Kernel NT NR NP NL NS NE → logic.kernel.Kernel NT NR NP NL NS NE → Prop :=
  GPath (NCl cfg) (fun _ _ => True)

theorem NPath.one {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : NCl cfg k k') : NPath cfg k k' := GPath.one h trivial

/-! ## The Budget slots hold Budget events, from the boot on -/

/-- The Budget slots' invariants: an armed slot of the Budget kind is the
Budget slot of the Job on top (`BO`), and an armed Budget slot has the
Budget kind and its Task (`KB`). -/
def Own2 (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  BO cfg k.sched k.slots ∧ KB cfg k.slots

theorem own2_boot {cfg : logic.Config NT NR NP} {k : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : NoArm k.slots) : Own2 cfg k :=
  ⟨BO.of_nob (fun i _ ha => by rw [h i] at ha; cases ha),
    fun t _ ha => by rw [h] at ha; cases ha⟩

/-- `Kernel::init` leaves no slot armed. -/
theorem init_noarm {cfg : logic.Config NT NR NP}
    {kold k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : logic.kernel.Kernel.init kold cfg = ok k0) : NoArm k0.slots := by
  unfold logic.kernel.Kernel.init at h
  peel h
  intro i
  dsimp only
  by_cases hi : i < NS.val
  · simp [slotAt, Array.repeat, hi]
  · simp [slotAt, Array.repeat, hi]
    rfl

section own
variable {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}

theorem svc_lock_bok {r : U8} {x : Bool}
    (h : logic.kernel.Kernel.svc_lock k cfg r = ok (x, k')) : BOK cfg k k' := by
  show BOX _ _ _ _ _
  rw [svc_lock_slots h]
  exact box_sched ⟨(svc_lock_ss h).2, (svc_lock_ss h).1⟩ (fun h => h)

theorem svc_unlock_bok {r : U8} {x : Bool}
    (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (x, k')) : BOK cfg k k' := by
  show BOX _ _ _ _ _
  rw [svc_unlock_slots h]
  exact box_sched ⟨(svc_unlock_ss h).2, (svc_unlock_ss h).1⟩ (fun h => h)

/-- `BO` through any call that is not a dispatch. -/
theorem ncl_bo (h : NCl cfg k k') (hb : BO cfg k.sched k.slots) : BO cfg k'.sched k'.slots := by
  cases h
  case settle r h => exact settle_box h hb
  case ret ec hd h => exact job_return_box h hb
  case observe now h => exact observe_box h hb
  case charge t rc b h => exact hb
  case served i hdue h => exact serve_slot_box h hb
  case deadline t i hi h => exact deadline_miss_box h hb
  case intake t sp now off h => exact intake_release_box h hb
  case fault kind kn h => exact fault_box h hb
  case fault_of kind t h => exact fault_of_box h hb
  case record kind t h => exact record_event_box h hb
  case ack_stop p h => obtain ⟨a, rfl⟩ := ack_stop_dma_upd h; exact hb
  case ack_reinit p h => obtain ⟨a, rfl⟩ := ack_reinit_upd h; exact hb
  case start hs h => exact start_box h hb
  case lock r v h => exact svc_lock_bok h hb
  case unlock r v h => exact svc_unlock_bok h hb

variable {d : Nat} {S : Nat → Nat} {v : logic.time.Slot}

/-- `Wt` through every call that is neither a dispatch nor `settle`. -/
theorem ncl_wt (ha : BudApart cfg) (hv : v.armed = false) (hb : BO cfg k.sched k.slots)
    (h : NCl cfg k k') :
    (∃ r, logic.kernel.Kernel.settle k cfg = ok (r, k')) ∨ WtK cfg d S v k k' := by
  cases h
  case settle r h => exact Or.inl ⟨r, h⟩
  case ret ec hd h => exact Or.inr (job_return_wt ha h)
  case observe now h => exact Or.inr (observe_wt h)
  case charge t rc b h => exact Or.inr (fun h => h)
  case served i hdue h => exact Or.inr (serve_slot_wt ha hv hb hdue h)
  case deadline t i hi h => exact Or.inr (deadline_miss_wt ha (nb_d ha hi) h)
  case intake t sp now off h => exact Or.inr (intake_release_wt ha h)
  case fault kind kn h => exact Or.inr (fault_wt ha h)
  case fault_of kind t h => exact Or.inr (fault_of_wt ha h)
  case record kind t h => exact Or.inr (record_event_wt h)
  case ack_stop p h => obtain ⟨a, rfl⟩ := ack_stop_dma_upd h; exact Or.inr (fun h => h)
  case ack_reinit p h => obtain ⟨a, rfl⟩ := ack_reinit_upd h; exact Or.inr (fun h => h)
  case start hs h => exact Or.inr (start_wt ha h)
  case lock r v h => exact Or.inr (svc_lock_wt h)
  case unlock r v h => exact Or.inr (svc_unlock_wt h)

/-- The Budget slots' invariants through any call. -/
theorem cany_own2 (ha : BudApart cfg) (h : CAny cfg k k') (hi : Own2 cfg k) : Own2 cfg k' := by
  obtain ⟨hb, hk⟩ := hi
  have wt : ∀ {x y : logic.kernel.Kernel NT NR NP NL NS NE}, KB cfg x.slots →
      WtK cfg (x.sched.depth.val + 1) (fun _ => 0) { armed := false, «at» := 0#u64, kind := 0#u8, task := 0#u8 } x y →
      KB cfg y.slots := fun hx g => (g (Wt.less hx (Nat.lt_succ_self _))).1
  cases h
  case inner h =>
    cases h
    case settle r h => exact ⟨settle_box h hb, settle_kb ha h hk⟩
    case ret ec hd h => exact ⟨job_return_box h hb, job_return_kb ha h hk⟩
    case observe now h => exact ⟨observe_box h hb, wt hk (observe_wt h)⟩
    case charge t rc b h => exact ⟨hb, hk⟩
    case served i hdue h => exact ⟨serve_slot_box h hb, wt hk (serve_slot_wt ha rfl hb hdue h)⟩
    case deadline t sd h => exact ⟨deadline_miss_box h hb, deadline_miss_kb ha h hk⟩
    case intake t sp now off h => exact ⟨intake_release_box h hb, wt hk (intake_release_wt ha h)⟩
    case fault kind kn h => exact ⟨fault_box h hb, wt hk (fault_wt ha h)⟩
    case fault_of kind t h => exact ⟨fault_of_box h hb, wt hk (fault_of_wt ha h)⟩
    case record kind t h => exact ⟨record_event_box h hb, wt hk (record_event_wt h)⟩
    case ack_stop p h => obtain ⟨a, rfl⟩ := ack_stop_dma_upd h; exact ⟨hb, hk⟩
    case ack_reinit p h => obtain ⟨a, rfl⟩ := ack_reinit_upd h; exact ⟨hb, hk⟩
  case start hs h => exact ⟨start_box h hb, start_kb ha h hk⟩
  case dispatch t pc hst hD h => exact ⟨dispatch_box h hb, dispatch_kb ha h hk⟩
  case lock r v hN h => exact ⟨svc_lock_bok h hb, wt hk (svc_lock_wt h)⟩
  case unlock r v hN h => exact ⟨svc_unlock_bok h hb, wt hk (svc_unlock_wt h)⟩

theorem cpath_own2 (ha : BudApart cfg) (h : GPath (CAny cfg) (fun _ _ => True) k k')
    (hi : Own2 cfg k) : Own2 cfg k' := by
  induction h with
  | done => exact hi
  | step k k1 k' h _ _ ih => exact ih (cany_own2 ha h hi)

end own

/-! ## The held event, from the pending of the dispatch on -/

/-- The event `e` of the Job on top of the stack `S` of `d` Jobs is held: it
is in that Job's Budget slot, not armed, or that Job has ended. -/
def HeldEv (cfg : logic.Config NT NR NP) (d : Nat) (S : Nat → Nat) (e : logic.time.Slot)
    (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  BO cfg k.sched k.slots ∧ Wt cfg d S { e with armed := false } k.sched k.slots

/-- `settle` took `k` to `k'`, admitted no Task, the Jobs in progress are
the `d` of `S`, the event was held before and the slot of the Job on top is
`e` after. -/
def PutBack (cfg : logic.Config NT NR NP) (d : Nat) (S : Nat → Nat) (e : logic.time.Slot)
    (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  (∃ r, logic.kernel.Kernel.settle k cfg = ok (r, k')) ∧
  logic.sched.Sched.select k.sched cfg = ok none ∧
  HeldEv cfg d S e k ∧ k'.sched.depth.val = d ∧ (∀ p, stk k'.sched p = S p) ∧
  slotAt k'.slots (bslot cfg (S (d - 1))) = e

section held
variable {cfg : logic.Config NT NR NP} {d : Nat} {S : Nat → Nat} {e : logic.time.Slot}
  {k k' : logic.kernel.Kernel NT NR NP NL NS NE}

set_option maxHeartbeats 4000000 in
/-- `settle` on a held event leaves it held or puts it back. -/
theorem settle_held {r : Option U8 × Bool} (ha : BudApart cfg)
    (hea : e.armed = true) (hek : e.kind = logic.time.SLOT_BUDGET)
    (het : e.task.val = S (d - 1))
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) (h0 : HeldEv cfg d S e k) :
    HeldEv cfg d S e k' ∨ PutBack cfg d S e k k' := by
  have hb' := settle_box h h0.1
  have hk' := settle_kb ha h h0.2.1
  have hs := settle_sched h
  rcases h0.2.2 with hc | ⟨c1, c2, c3, c4⟩
  · exact Or.inl ⟨hb', hk', Or.inl (by rw [hs]; exact hc)⟩
  have same : k'.slots = k.slots → HeldEv cfg d S e k' := fun es =>
    ⟨hb', hk', Or.inr ⟨by rw [hs]; exact c1, fun p => by rw [hs]; exact c2 p, c3,
      by rw [es]; exact c4⟩⟩
  have h1 := h
  unfold logic.kernel.Kernel.settle at h1
  simp only [bind_eq_ok, lift, bind_ok] at h1
  obtain ⟨adm, hadm, sel0, _, h1⟩ := h1
  split at h1
  · have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)
  · simp only [bind_eq_ok] at h1
    obtain ⟨i, hi, t, ht, i2, hi2, h1⟩ := h1
    have htop : S (d - 1) = t.val := by rw [← c2, ← c1]; exact (top_of hi ht).2
    have hidx : bslot cfg (S (d - 1)) = (UScalar.cast .Usize i2 : Usize).val := by
      rw [htop]; exact slot_budget_idx hi2
    have sa : ∀ {s : logic.time.Slot}, k.slots.slots.index_usize (UScalar.cast .Usize i2) = ok s →
        s = { e with armed := false } := fun hs0 => by
      rw [← c4, hidx]; exact (index_ok hs0).2
    cases adm with
    | some u =>
      dsimp only at h1
      simp only [bind_eq_ok] at h1
      obtain ⟨s, hs0, h1⟩ := h1
      rw [ite_eq_right (by rw [sa hs0]; simp)] at h1
      have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)
    | none =>
      dsimp only at h1
      split at h1
      · split at h1
        · have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)
        · simp only [bind_eq_ok] at h1
          obtain ⟨s, hs0, h1⟩ := h1
          have es := sa hs0
          rw [ite_eq_right (by rw [es]; simp)] at h1
          simp only [bind_eq_ok] at h1
          obtain ⟨j, hj, h1⟩ := h1
          split at h1
          · simp only [bind_eq_ok] at h1
            obtain ⟨rp, hrp, h1⟩ := h1
            split at h1
            · have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)
            · rw [ite_eq_left (by rw [es]; exact hek),
                ite_eq_left (by rw [es]; exact UScalar.eq_of_val_eq (het.trans htop))] at h1
              simp only [bind_eq_ok] at h1
              obtain ⟨s1, hs1, h1⟩ := h1
              have h1 := ok_inj h1; cases h1
              refine Or.inr ⟨⟨_, h⟩, hadm, h0, c1, c2, ?_⟩
              dsimp only
              rw [(restore_at hs1 _).2, ite_eq_left hidx, ← hidx, c4]
              cases e
              simp_all
          · have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)
      · have h1 := ok_inj h1; cases h1; exact Or.inl (same rfl)

/-- **One call.** A call that is not a dispatch leaves the event held, or it
is the `settle` that puts it back. -/
theorem ncl_held (ha : BudApart cfg)
    (hea : e.armed = true) (hek : e.kind = logic.time.SLOT_BUDGET)
    (het : e.task.val = S (d - 1)) (h : NCl cfg k k') (h0 : HeldEv cfg d S e k) :
    HeldEv cfg d S e k' ∨ PutBack cfg d S e k k' := by
  rcases ncl_wt (d := d) (S := S) (v := { e with armed := false }) ha rfl h0.1 h with ⟨r, hs⟩ | g
  · exact settle_held ha hea hek het hs h0
  · exact Or.inl ⟨ncl_bo h h0.1, g h0.2⟩

/-- **Any sequence of calls without a dispatch.** The event is still held at
the end, or a `settle` in the sequence, the first that armed the slot, put
it back. -/
theorem npath_held (ha : BudApart cfg)
    (hea : e.armed = true) (hek : e.kind = logic.time.SLOT_BUDGET)
    (het : e.task.val = S (d - 1)) (h : NPath cfg k k') (h0 : HeldEv cfg d S e k) :
    HeldEv cfg d S e k' ∨
    ∃ ka kb, NPath cfg k ka ∧ PutBack cfg d S e ka kb ∧ NPath cfg kb k' := by
  induction h with
  | done => exact Or.inl h0
  | step k k1 k' h _ hr ih =>
    rcases ncl_held ha hea hek het h h0 with h1 | h1
    · rcases ih h1 with h2 | ⟨ka, kb, p1, pb, p2⟩
      · exact Or.inl h2
      · exact Or.inr ⟨ka, kb, .step _ _ _ h trivial p1, pb, p2⟩
    · exact Or.inr ⟨k, k1, .done _, h1, hr⟩

end held

/-- **The entry that makes a dispatch pending leaves the event held.** `k`
is a state in which the Budget slots' invariants hold (every state reached
from the boot, `cpath_own2`). -/
theorem settle_pends {cfg : logic.Config NT NR NP}
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {sel : Option U8}
    (ha : BudApart cfg) (hi : Own2 cfg k)
    (h : logic.kernel.Kernel.settle k cfg = ok ((sel, true), k1)) :
    ∃ e, e = slotAt k.slots (topBud cfg k) ∧
      e.armed = true ∧ e.kind = logic.time.SLOT_BUDGET ∧
      e.task.val = stk k.sched (k.sched.depth.val - 1) ∧
      HeldEv cfg k.sched.depth.val (stk k.sched) e k1 := by
  obtain ⟨h1, h2⟩ := settle_holds h
  have hs := settle_sched h
  have htop : stk k.sched (k.sched.depth.val - 1) < NT.val := by
    unfold logic.kernel.Kernel.settle at h
    simp only [bind_eq_ok, lift, bind_ok] at h
    obtain ⟨_, _, _, _, h⟩ := h
    split at h
    · have h := ok_inj h; simp at h
    · simp only [bind_eq_ok] at h
      obtain ⟨i, hi, t, ht, i2, hi2, _⟩ := h
      rw [(top_of hi ht).2]
      have := (index_ok hi2).1
      rwa [U8.cast_Usize_val_eq] at this
  obtain ⟨g1, g2⟩ := hi.2 _ htop h1
  exact ⟨_, rfl, h1, g1, g2, settle_box h hi.1, settle_kb ha h hi.2,
    Or.inr ⟨by rw [hs], fun p => by rw [hs], htop, h2⟩⟩

/-- The states `k` (the dispatch is made pending there) and `k1` (what that
`settle` left) of an execution of the Kernel: `cfg` is a configuration
`Config::validate` accepts and `k` is reached by any calls from a state `k0`
with no slot armed, such as the one `Kernel::init` returns. -/
structure Pended (cfg : logic.Config NT NR NP)
    (k k1 : logic.kernel.Kernel NT NR NP NL NS NE) : Prop where
  cfg_ok : logic.Config.validate cfg = ok true
  boot : ∃ k0 : logic.kernel.Kernel NT NR NP NL NS NE, NoArm k0.slots ∧
    GPath (CAny cfg) (fun _ _ => True) k0 k
  pend : ∃ sel, logic.kernel.Kernel.settle k cfg = ok ((sel, true), k1)

/-- **The Kernel calls between the pending of a dispatch and its withdrawal
leave the event alone.** From `k1` any calls but a dispatch lead to `k2`.
Then the Job that was executing has ended; or it is on top with the same
stack and its Budget slot is what the pending `settle` left there; or a
`settle` in between, which admitted no Task, put the slot back to what it
was in `k`. -/
theorem held_or_put_back {cfg : logic.Config NT NR NP}
    {k k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE} (hp : Pended cfg k k1)
    (hpath : NPath cfg k1 k2) :
    k2.sched.depth.val < k.sched.depth.val ∨
    (k2.sched.depth.val = k.sched.depth.val ∧ (∀ p, stk k2.sched p = stk k.sched p) ∧
      slotAt k2.slots (topBud cfg k) = slotAt k1.slots (topBud cfg k)) ∨
    ∃ ka kb, NPath cfg k1 ka ∧ NPath cfg kb k2 ∧
      (∃ r, logic.kernel.Kernel.settle ka cfg = ok (r, kb)) ∧
      logic.sched.Sched.select ka.sched cfg = ok none ∧
      kb.sched.depth.val = k.sched.depth.val ∧ (∀ p, stk kb.sched p = stk k.sched p) ∧
      slotAt kb.slots (topBud cfg k) = slotAt k.slots (topBud cfg k) := by
  have ha := validate_budapart hp.cfg_ok
  obtain ⟨k0, hn, hb⟩ := hp.boot
  obtain ⟨sel, hs⟩ := hp.pend
  obtain ⟨e, he, h1, h2, h3, h4⟩ := settle_pends ha (cpath_own2 ha hb (own2_boot hn)) hs
  have e1 : slotAt k1.slots (topBud cfg k) = { e with armed := false } := by
    rw [he]; exact (settle_holds hs).2
  rcases npath_held ha h1 h2 h3 hpath h4 with h5 | ⟨ka, kb, p1, ⟨g1, g2, _, g4, g5, g6⟩, p2⟩
  · rcases h5.2.2 with h6 | ⟨c1, c2, _, c4⟩
    · exact Or.inl h6
    · exact Or.inr (Or.inl ⟨c1, c2, c4.trans e1.symm⟩)
  · exact Or.inr (Or.inr ⟨ka, kb, p1, p2, g1, g2, g4, g5, g6.trans he⟩)

/-- As long as the slot is not armed, the event of `k` is held. -/
theorem pended_held {cfg : logic.Config NT NR NP}
    {k k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE} (hp : Pended cfg k k1)
    (hpath : GPath (NCl cfg) (fun _ b => (slotAt b.slots (topBud cfg k)).armed = false) k1 k2) :
    ∃ e, e = slotAt k.slots (topBud cfg k) ∧ e.armed = true ∧
      e.kind = logic.time.SLOT_BUDGET ∧ e.task.val = stk k.sched (k.sched.depth.val - 1) ∧
      HeldEv cfg k.sched.depth.val (stk k.sched) e k2 := by
  have ha := validate_budapart hp.cfg_ok
  obtain ⟨k0, hn, hb⟩ := hp.boot
  obtain ⟨sel, hs⟩ := hp.pend
  obtain ⟨e, he, h1, h2, h3, h4⟩ := settle_pends ha (cpath_own2 ha hb (own2_boot hn)) hs
  refine ⟨e, he, h1, h2, h3, ?_⟩
  clear hs hp
  induction hpath with
  | done => exact h4
  | step a a1 b h g _ ih =>
    rcases ncl_held ha h1 h2 h3 h h4 with h5 | ⟨_, _, _, _, _, g6⟩
    · exact ih h5
    · exfalso
      have g7 : slotAt a1.slots (topBud cfg k) = e := g6
      rw [g7, h1] at g
      cases g

/-- **However the event comes back, it comes back at its instant.** `k2` is
reached from `k1` by calls that are not a dispatch, the slot not armed after
any of them; `k3` is what one more call leaves, with the slot armed and no
Job ended. Then that call is a `settle` that admitted no Task, and the slot
is what it was in `k`, before the dispatch was made pending. -/
theorem event_comes_back {cfg : logic.Config NT NR NP}
    {k k1 k2 k3 : logic.kernel.Kernel NT NR NP NL NS NE} (hp : Pended cfg k k1)
    (hpath : GPath (NCl cfg) (fun _ b => (slotAt b.slots (topBud cfg k)).armed = false) k1 k2)
    (hcall : NCl cfg k2 k3) (harm : (slotAt k3.slots (topBud cfg k)).armed = true)
    (hdep : k.sched.depth.val ≤ k3.sched.depth.val) :
    (∃ r, logic.kernel.Kernel.settle k2 cfg = ok (r, k3)) ∧
    logic.sched.Sched.select k2.sched cfg = ok none ∧
    (∀ p, stk k3.sched p = stk k.sched p) ∧
    slotAt k3.slots (topBud cfg k) = slotAt k.slots (topBud cfg k) := by
  have ha := validate_budapart hp.cfg_ok
  obtain ⟨e, he, h1, h2, h3, key⟩ := pended_held hp hpath
  rcases ncl_held ha h1 h2 h3 hcall key with h5 | ⟨g1, g2, _, _, g5, g6⟩
  · exfalso
    rcases h5.2.2 with h6 | ⟨_, _, _, c4⟩
    · omega
    · have c5 : slotAt k3.slots (topBud cfg k) = { e with armed := false } := c4
      rw [c5] at harm
      cases harm
  · exact ⟨g1, g2, g5, g6.trans he⟩

/-- **The withdrawal puts the Budget event back where it was**, with
nothing supposed of the slot: `withdrawn_event_restored`
(`Sched/Withdrawn.lean`) without its premises on the stack, the slot's kind,
its Task and the slot in `k2`. `k2` is reached from `k1` by calls that are
not a dispatch, with the slot not armed after any of them, and no Job has
ended; `settle` admits no Task there and the Job is in progress with no
Overrun reported. -/
theorem withdrawal_restores {cfg : logic.Config NT NR NP}
    {k k1 k2 k3 : logic.kernel.Kernel NT NR NP NL NS NE} (hp : Pended cfg k k1)
    (hpath : GPath (NCl cfg) (fun _ b => (slotAt b.slots (topBud cfg k)).armed = false) k1 k2)
    (hdep : k2.sched.depth.val = k.sched.depth.val)
    (hadm : logic.sched.Sched.select k2.sched cfg = ok none)
    (hst : k2.started = true) (hsafe : k2.safe_state = false)
    (hjob : k2.sched.job.val[(k2.sched.stack.val[k2.sched.depth.val - 1]!).val]!
      = logic.sched.JOB_RUNNING)
    (hrep : k2.budget.reported.val[(k2.sched.stack.val[k2.sched.depth.val - 1]!).val]! = false)
    {r : Option U8 × Bool} (h3' : logic.kernel.Kernel.settle k2 cfg = ok (r, k3)) :
    slotAt k3.slots (topBud cfg k) = slotAt k.slots (topBud cfg k) := by
  obtain ⟨e, he, h1, h2, h3, key⟩ := pended_held hp hpath
  rcases key.2.2 with h5 | ⟨c1, c2, _, c4⟩
  · omega
  have c5 : slotAt k2.slots (topBud cfg k) = { e with armed := false } := c4
  have hd2 : 0 < k2.sched.depth.val := by
    by_contra h0
    obtain ⟨sel, hs⟩ := hp.pend
    unfold logic.kernel.Kernel.settle at hs
    simp only [bind_eq_ok, lift, bind_ok] at hs
    obtain ⟨_, _, _, _, hs⟩ := hs
    rw [ite_eq_left (by scalar_tac)] at hs
    have hs := ok_inj hs; simp at hs
  have etop : k2.sched.stack.val[k2.sched.depth.val - 1]!
      = k.sched.stack.val[k.sched.depth.val - 1]! := by
    have := c2 (k.sched.depth.val - 1)
    rw [hdep]
    exact UScalar.eq_of_val_eq this
  have et : topBud cfg k2 = topBud cfg k := by unfold topBud; rw [etop]
  have hr := settle_restores h3' hadm hst hsafe hd2 hjob hrep (by rw [et, c5])
    (by rw [et, c5]; exact h2)
    (by rw [et, c5, etop]; exact UScalar.eq_of_val_eq h3)
  rw [et, c5] at hr
  rw [hr, ← he]
  cases e
  simp_all

/-! ## When `settle` makes a dispatch pending

Used by the instance in `Tab/Qemu/WitnessHeld.lean`. -/

section pending
variable {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}

/-- `arm_budget` arms its Task's Budget slot. -/
theorem arm_budget_armed {t : U8} (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') :
    (slotAt k'.slots (bslot cfg t.val)).armed = true := by
  unfold logic.kernel.Kernel.arm_budget at h
  peel h
  all_goals
    dsimp only
    have hidx : bslot cfg t.val = _ := slot_budget_idx (cfg := cfg) (by assumption)
    rw [(arm_at (by assumption) _).2, ite_eq_left hidx]

/-- `dispatch` arms the Budget slot of the Task it starts. -/
theorem dispatch_armed {t : U8} {pc : U32}
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') :
    (slotAt k'.slots (bslot cfg t.val)).armed = true := by
  unfold logic.kernel.Kernel.dispatch at h
  peel h
  all_goals exact arm_budget_armed h

/-- `settle` makes a dispatch pending when a Task is selected and the Budget
slot of the Job on top is armed. -/
theorem settle_pending {t u : U8} {r : Option U8 × Bool}
    (hsel : logic.sched.Sched.select k.sched cfg = ok (some u)) (hd : k.sched.depth.val ≠ 0)
    (ht : stk k.sched (k.sched.depth.val - 1) = t.val)
    (ha : (slotAt k.slots (bslot cfg t.val)).armed = true)
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : r.2 = true := by
  unfold logic.kernel.Kernel.settle at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨adm, hadm, sel0, _, h⟩ := h
  cases ok_inj (hadm.symm.trans hsel)
  rw [ite_eq_right (by scalar_tac)] at h
  simp only [bind_eq_ok] at h
  obtain ⟨i, hi, t1, ht1, i2, hi2, s, hs, h⟩ := h
  have e : t.val = t1.val := ht.symm.trans (top_of hi ht1).2
  have es : s.armed = true := by
    rw [(index_ok hs).2, ← slot_budget_idx hi2, ← e]; exact ha
  rw [ite_eq_left es] at h
  simp only [bind_eq_ok] at h
  obtain ⟨s1, _, h⟩ := h
  cases ok_inj h
  rfl

end pending

/-! ## The entries of the linked Kernel -/

section entries
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

theorem served_npath {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : ServedChain cfg k k') :
    NPath cfg k k' := by
  induction h with
  | done k => exact .done _
  | serve k k1 k' i hdue hs _ ih => exact .step _ _ _ (.served _ _ i hdue hs) trivial ih

theorem kacks_npath {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : KAcks cfg k k') : NPath cfg k k' := by
  induction h with
  | done k => exact .done _
  | step k k1 k2 k' h1 h2 _ ih =>
    have p1 : NPath cfg k k1 := by
      rcases h1 with rfl | ⟨p, h⟩
      · exact .done _
      · exact NPath.one (.ack_stop _ _ p h)
    have p2 : NPath cfg k1 k2 := by
      rcases h2 with rfl | ⟨p, h⟩
      · exact .done _
      · exact NPath.one (.ack_reinit _ _ p h)
    exact (p1.trans p2).trans ih

/-- `Kernel::intake`: the reading of the time base, the Task's deadline
slot when it is due, the Release. -/
theorem intake_npath {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake k cfg t sp now off = ok k') : NPath cfg k k' := by
  unfold logic.kernel.Kernel.intake at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨k1, hobs, i1, hi1, s, _, k2, hk2, h⟩ := h
  have p2 : NPath cfg k1 k2 := by
    split at hk2
    · split at hk2
      · split at hk2
        · exact NPath.one (.deadline _ _ t i1 hi1 hk2)
        · have e := ok_inj hk2; subst e; exact .done _
      · have e := ok_inj hk2; subst e; exact .done _
    · have e := ok_inj hk2; subst e; exact .done _
  exact .step _ _ _ (.observe _ _ now hobs) trivial (p2.trans (NPath.one (.intake _ _ t sp now off h)))

/-- A method of the interface other than `dispatch` is calls other than
`Kernel::dispatch`. -/
theorem wr_npath (hb : IsBoundT ki) {l : Lbl} {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (hl : l ≠ .dispatch) (h : Wr ki l b b') :
    b'.cfg = b.cfg ∧ NPath b.cfg b.kernel b'.kernel := by
  by_cases hi : l = .intake
  · subst hi
    cases h with
    | intake _ _ t sp now off h =>
      rw [hb.intake] at h
      obtain ⟨hc, e | ⟨_, off1, _, hk⟩⟩ := bound_intake h
      · exact ⟨hc, by rw [e]; exact .done _⟩
      · exact ⟨hc, intake_npath hk⟩
  obtain ⟨hc, h⟩ := wr_kw hb h
  refine ⟨hc, ?_⟩
  cases l with
  | start =>
    rcases h with e | ⟨hs, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.start _ _ hs h)
  | dispatch => exact absurd rfl hl
  | ret =>
    rcases h with e | ⟨hd, ec, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.ret _ _ ec hd h)
  | lock =>
    rcases h with e | ⟨r, v, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.lock _ _ r v h)
  | unlock =>
    rcases h with e | ⟨r, v, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.unlock _ _ r v h)
  | intake => exact absurd rfl hi
  | timer =>
    obtain ⟨now, k0, hobs, h⟩ := h
    refine .step _ k0 _ (.observe _ _ now hobs) trivial ?_
    rcases h with e | ⟨kc, hcg, hch⟩
    · rw [e]; exact .done _
    · rcases hcg with rfl | ⟨t, rc, b, hcg, rfl⟩
      · exact served_npath hch
      · exact .step _ _ _ (.charge _ t rc b hcg) trivial (served_npath hch)
  | fault =>
    obtain ⟨kind, kn, h⟩ := h
    exact NPath.one (.fault _ _ kind kn h)
  | fault_of =>
    rcases h with e | ⟨kind, t, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.fault_of _ _ kind t h)
  | record =>
    rcases h with e | ⟨kind, t, h⟩
    · rw [e]; exact .done _
    · exact NPath.one (.record _ _ kind t h)
  | apply =>
    obtain ⟨r, k1, hs, hk⟩ := h
    exact .step _ _ _ (.settle _ _ r hs) trivial (kacks_npath hk)

/-- A path of an entry without the item `dispatch` is calls other than
`Kernel::dispatch`. -/
theorem sh_npath (hb : IsBoundT ki) {ls : List Lbl}
    {b b' : arch.bound.Bound NT NR NP NL NS NE} (h : Sh ki ls b b') (hl : Lbl.dispatch ∉ ls) :
    b'.cfg = b.cfg ∧ NPath b.cfg b.kernel b'.kernel := by
  induction h with
  | nil b => exact ⟨rfl, .done _⟩
  | cons l ls b b1 b' h1 _ ih =>
    obtain ⟨c1, p1⟩ := wr_npath hb (fun e => hl (by rw [e]; exact List.mem_cons_self)) h1
    obtain ⟨c2, p2⟩ := ih (fun e => hl (List.mem_cons_of_mem _ e))
    rw [c1] at c2 p2
    exact ⟨c2, p1.trans p2⟩

/-- An entry that dispatched no Job: it called the interface's methods
along one of the paths of `ENTRY` (`Sched/EntryRun.lean`) that has no
`dispatch`, or it is the observation of the time base that precedes each
entry core. -/
def NoDisp (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (b b' : arch.bound.Bound NT NR NP NL NS NE) : Prop :=
  (∃ ls, ls ∈ ENTRY ∧ Lbl.dispatch ∉ ls ∧ Sh ki ls b b') ∨
  ∃ now, arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b'

/-- **Which entries dispatch.** Every entry of the linked Kernel is one that
dispatched no Job, or it is the interrupt entry along a path with the call
of `dispatch` (the dispatch vector taken). The supervisor call, the start,
the fault entry, the epilogue and the observation of the time base never
dispatch. -/
theorem coreret_nodisp (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (h : CoreRet ki ai ti b b') :
    NoDisp ki b b' ∨
    ((∃ (hw hw' : A) (tables : T) (state st' : arch.cm4.plan.ArchState)
        (ipsr psp control er : U32), ∃ r,
      arch.cm4.entry.irq_entry_core ki ai ti b hw tables state ipsr psp control er
        = ok (r, b', hw', st')) ∧
      ∃ ls, ls ∈ ENTRY ∧ Lbl.dispatch ∈ ls ∧ Sh ki ls b b') := by
  have none : ∀ {L : List (List Lbl)}, En ki L b b' →
      (∀ x, x ∈ L → x ∈ ENTRY ∧ Lbl.dispatch ∉ x) → NoDisp ki b b' := by
    rintro L ⟨ls, hm, hs⟩ hL
    exact Or.inl ⟨ls, (hL ls hm).1, (hL ls hm).2, hs⟩
  rcases h with ⟨_, _, _, _, _, _, _, _, _, h⟩ | ⟨hw, hw', tb, st, st', a1, a2, a3, a4, r, h⟩ |
    ⟨_, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, h⟩ | ⟨_, h⟩
  · exact Or.inl (none (svc_core_sh ki ai ti h) (by decide))
  · obtain ⟨ls, hm, hs⟩ := (irq_entry_core_sh ki ai ti h).mono
      (by decide : ∀ x, _ → x ∈ ENTRY)
    by_cases hd : Lbl.dispatch ∈ ls
    · exact Or.inr ⟨⟨hw, hw', tb, st, st', a1, a2, a3, a4, r, h⟩, ls, hm, hd, hs⟩
    · exact Or.inl (Or.inl ⟨ls, hm, hd, hs⟩)
  · exact Or.inl (none (start_core_sh ki ai ti h) (by decide))
  · exact Or.inl (none (fault_core_sh ki ai ti h) (by decide))
  · exact Or.inl (none (epilogue_core_sh ki ai ti h) (by decide))
  · obtain ⟨now, _, ho⟩ := observe_core_k hb.observe h
    exact Or.inl (Or.inr ⟨now, ho⟩)

/-- Entries one after the other, none of which dispatched. -/
inductive NoDispRun (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)) :
    arch.bound.Bound NT NR NP NL NS NE → arch.bound.Bound NT NR NP NL NS NE → Prop
  | done (b : arch.bound.Bound NT NR NP NL NS NE) : NoDispRun ki b b
  | step (b b1 b' : arch.bound.Bound NT NR NP NL NS NE) (h : NoDisp ki b b1)
      (rest : NoDispRun ki b1 b') : NoDispRun ki b b'

theorem nodisprun_npath (hb : IsBoundT ki) {b b' : arch.bound.Bound NT NR NP NL NS NE}
    (h : NoDispRun ki b b') : b'.cfg = b.cfg ∧ NPath b.cfg b.kernel b'.kernel := by
  induction h with
  | done b => exact ⟨rfl, .done _⟩
  | step b b1 b' h _ ih =>
    obtain ⟨c1, p1⟩ : b1.cfg = b.cfg ∧ NPath b.cfg b.kernel b1.kernel := by
      rcases h with ⟨ls, _, hl, hs⟩ | ⟨now, ho⟩
      · exact sh_npath hb hs hl
      · obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k ho
        exact ⟨hc, NPath.one (.observe _ _ n1 hk)⟩
    obtain ⟨c2, p2⟩ := ih
    rw [c1] at c2 p2
    exact ⟨c2, p1.trans p2⟩

/-- **The entries between the pending of a dispatch and its withdrawal
leave the executing Job's Budget slot alone.** `k1` is what the `settle`
that made the dispatch pending left, `b` the Kernel at the end of that
entry (its acknowledgements only, `KAcks`), and any entries that dispatch no
Job lead from `b` to `b'`. Then in `b'` the Job that was executing has
ended; or it is on top of the same stack and its Budget slot is what the
pending `settle` left there; or a `settle` in between that admitted no Task
put the slot back to what it was in `k`. -/
theorem entries_leave_slot (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE}
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} (hp : Pended b.cfg k k1)
    (hack : KAcks b.cfg k1 b.kernel) (h : NoDispRun ki b b') :
    b'.kernel.sched.depth.val < k.sched.depth.val ∨
    (b'.kernel.sched.depth.val = k.sched.depth.val ∧
      (∀ p, stk b'.kernel.sched p = stk k.sched p) ∧
      slotAt b'.kernel.slots (topBud b.cfg k) = slotAt k1.slots (topBud b.cfg k)) ∨
    ∃ ka kb, NPath b.cfg k1 ka ∧ NPath b.cfg kb b'.kernel ∧
      (∃ r, logic.kernel.Kernel.settle ka b.cfg = ok (r, kb)) ∧
      logic.sched.Sched.select ka.sched b.cfg = ok none ∧
      kb.sched.depth.val = k.sched.depth.val ∧ (∀ p, stk kb.sched p = stk k.sched p) ∧
      slotAt kb.slots (topBud b.cfg k) = slotAt k.slots (topBud b.cfg k) :=
  held_or_put_back hp ((kacks_npath hack).trans (nodisprun_npath hb h).2)

end entries

end P18
