import Sched.EndpointReinit
open Aeneas Aeneas.Std Result

/-! # The Endpoint state across the other entry cores (2026-12-01)

`Sched/EndpointReinit.lean` states, function by function, what a
re-initialization, a send, a receive and a report do to the Endpoint state
of the Kernel_Arch state (the channels `fifos`, the delivery latches
`delivered`, the peer-state flags `peer_changed`). That no other entry
core writes them between a re-initialization and the next operation of a
role was read from the source ("only these functions name `peer_changed`
in `entry.rs`"). This file proves it on the cores as extracted, for any
implementor of the interfaces.

- `EpR`: the Endpoint state changed by `apply_core`'s re-initializations
  (`Reinits`: each for a Partition whose DMA-stop mark the Kernel gave up)
  and by nothing else.
- `irq_entry_core_ep`, `start_core_ep`, `fault_core_ep`,
  `epilogue_core_ep`: **an interrupt entry (a dispatch vector, a
  Release_Source, the time base, an unbound line), the start, a fault
  entry and an unwind change the Endpoint state by `EpR` only.**
- `svc_core_ep`: **an SVC changes it by one send, one receive or one
  report at most, followed by `EpR`** (`SvcEp`); an SVC whose number is
  none of the three (lock, unlock, the clock, an EasyDMA request, a raised
  Signal, the end of a Job, an unknown number), by `EpR` only.
- `EpR.keeps`: through `EpR` no flag is cleared and every channel is as
  it was or empty. `EpR.stays`: an Endpoint that is cleared with its peers
  told stays so.

So between a re-initialization and the next send, receive or report, in
any entries, the flags it set are set and the channels it emptied are
empty; `send_after_reinit` and `recv_after_reinit` then apply to the state
those entries leave. Not here: the boot (`boot_core`, which is not an
entry core and runs once before the start); the state at reset
(`ArchState::new`: Aeneas does not translate its body, tried this date);
and that the Kernel_Arch state an entry is given is the one the entry
before returned (the stubs' shells). Handwritten; no `sorry`. -/

namespace P18.Ep
open rsk_kernel P18

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- The Endpoint state of the Kernel_Arch state: the channels, the delivery
latches, the peer-state flags. -/
abbrev Tri := Array Fifo 128#usize × Array Bool 128#usize × Array Bool 32#usize

@[reducible] def ep (s : ASt) : Tri := (s.fifos, s.delivered, s.peer_changed)

/-- From `a` to `b` the Endpoint state changed by `apply_core`'s
re-initializations only (`Reinits`), any number of times, and by nothing
between them. -/
inductive EpR (ki : arch.bound.KernelOps K) (ti : arch.cm4.entry.Tables T) (tables : T) :
    Tri → Tri → Prop
  | refl (a : Tri) : EpR ki ti tables a a
  | step {a : Tri} {s s' : ASt} (h : EpR ki ti tables a (ep s))
      (hr : Reinits ki ti tables s s') : EpR ki ti tables a (ep s')

theorem EpR.trans {tables : T} {a b c : Tri} (h1 : EpR ki ti tables a b)
    (h2 : EpR ki ti tables b c) : EpR ki ti tables a c := by
  induction h2 with
  | refl => exact h1
  | step _ hr ih => exact .step ih hr

theorem EpR.of_eq {tables : T} {s s' : ASt} (h : ep s' = ep s) :
    EpR ki ti tables (ep s) (ep s') := by rw [h]; exact .refl _

/-- Closes `EpR (ep s) (ep s')` after `peel`: back through the calls that
returned a state, one lemma for each. -/
syntax "ep_step" : tactic
macro_rules | `(tactic| ep_step) => `(tactic| exact EpR.refl _)
syntax "ep_close" : tactic
macro_rules
  | `(tactic| ep_close) => `(tactic| ((try dsimp only [ep]); (repeat (first | ep_step | dsimp only [ep])); done))

/-! ## The functions that return the state and are not Endpoint operations -/

theorem charge_point_ep {tables : T} {hw : A} {s s' : ASt} {el : U32}
    (h : arch.cm4.entry.charge_point ai hw s = ok (el, s')) : EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.charge_point at h
  peel h
  all_goals exact .refl _
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (charge_point_ep (by assumption)))

theorem irq_loop_ep {tables : T} {hw hw' : A} {s s' : ASt} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) : EpR ki ti tables (ep s) (ep s') := by
  refine EpR.of_eq ?_
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => ep x.2.1 = ep s) (fun r => ep r.2 = ep s) ?_ ?_ (hw, s, i) (hw', s')
    rfl h
  · rintro ⟨h1, st, c⟩ ⟨h2, st', c'⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    all_goals exact hi
  · rintro ⟨h1, st, c⟩ ⟨y, z⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.irq_entry_core_loop.body at hb
    peel hb
    all_goals exact hi
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (irq_loop_ep (by assumption)))

theorem dv_loop1_ep {tables : T} {s s' : ASt} {n : U16} {slot slot' i : Usize}
    (h : arch.cm4.entry.dispatch_vector_core_loop1 s n slot i = ok (s', slot')) :
    EpR ki ti tables (ep s) (ep s') := by
  refine EpR.of_eq ?_
  unfold arch.cm4.entry.dispatch_vector_core_loop1 at h
  refine loop_inv _ (fun x => ep x.1 = ep s) (fun r => ep r.1 = ep s) ?_ ?_ (s, slot, i)
    (s', slot') rfl h
  · rintro ⟨st, a, c⟩ ⟨st', a', c'⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    all_goals exact hi
  · rintro ⟨st, a, c⟩ ⟨y, z⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop1.body at hb
    peel hb
    all_goals exact hi
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (dv_loop1_ep (by assumption)))

theorem dv_loop2_ep {tables : T} {s s' : ASt} {n : U16} {slot slot' i : Usize}
    (h : arch.cm4.entry.dispatch_vector_core_loop2 s n slot i = ok (s', slot')) :
    EpR ki ti tables (ep s) (ep s') := by
  refine EpR.of_eq ?_
  unfold arch.cm4.entry.dispatch_vector_core_loop2 at h
  refine loop_inv _ (fun x => ep x.1 = ep s) (fun r => ep r.1 = ep s) ?_ ?_ (s, slot, i)
    (s', slot') rfl h
  · rintro ⟨st, a, c⟩ ⟨st', a', c'⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop2.body at hb
    peel hb
    all_goals exact hi
  · rintro ⟨st, a, c⟩ ⟨y, z⟩ hi hb
    dsimp only at hb hi ⊢
    unfold arch.cm4.entry.dispatch_vector_core_loop2.body at hb
    peel hb
    all_goals exact hi
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (dv_loop2_ep (by assumption)))

theorem apply_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') :=
  .step (.refl _) (apply_core_reinits h)
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (apply_core_ep (by assumption)))

/-! ## The entry cores that are not an Endpoint operation -/

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_ep {ofj : U8} {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {r : _}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (stack_violation_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
theorem dispatch_job_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {n : U16} {t : U8} {psp control er : U32} {r : _}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (dispatch_job_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
theorem dispatch_vector_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {n : U16} {t : U8} {psp control er : U32} {r : _}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  by_cases hwd : arch.cm4.entry.WINDOW_DEFER = true <;>
    simp only [hwd, ↓reduceIte, Bool.false_eq_true] at h <;> peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (dispatch_vector_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
theorem timer_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {r : _}
    (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (timer_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
theorem intake_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {n : U16} {task partition : U8} {psp er : U32} {r : _}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp er = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (intake_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
theorem unbound_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {n : U16} {r : _}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (unbound_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
/-- **An interrupt entry changes the Endpoint state by `apply_core`'s
re-initializations only.** -/
theorem irq_entry_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {ipsr psp control er : U32} {r : _}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.irq_entry_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (irq_entry_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
/-- **The start**, the same. -/
theorem start_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {r : _}
    (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.start_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (start_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
/-- **A fault entry**, the same. -/
theorem fault_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {kind : U8} {ink : Bool} {r : _}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind ink = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (fault_core_ep (by assumption)))

set_option maxHeartbeats 8000000 in
/-- **An unwind**, the same. -/
theorem epilogue_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt} {n : U32} {r : _}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (r, k', hw', s')) :
    EpR ki ti tables (ep s) (ep s') := by
  unfold arch.cm4.entry.epilogue_core at h
  peel h
  all_goals first
    | ep_close
macro_rules
  | `(tactic| ep_step) => `(tactic| refine EpR.trans ?_ (epilogue_core_ep (by assumption)))

/-! ## An SVC -/

/-- One Endpoint operation of an SVC: a send, a receive, or a report. -/
inductive EpOp (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) : ASt → ASt → Prop
  | send {k k' : K} {hw hw' : A} {s s' : ASt} {a p l : U32} {r : _}
      (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s a p l = ok (r, k', hw', s')) :
      EpOp ki ai ti tables s s'
  | recv {k k' : K} {hw hw' : A} {s s' : ASt} {a p l : U32} {r : _}
      (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s a p l = ok (r, k', hw', s')) :
      EpOp ki ai ti tables s s'
  | report {k k' : K} {s s' : ASt} {arg : U32}
      (h : arch.cm4.entry.violation_core ki ti k tables s arg = ok (k', s')) : EpOp ki ai ti tables s s'

/-- What an SVC does to the Endpoint state: re-initializations only, or
one Endpoint operation first. -/
def SvcEp (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (s s' : ASt) : Prop :=
  EpR ki ti tables (ep s) (ep s') ∨
  ∃ s1, EpOp ki ai ti tables s s1 ∧ EpR ki ti tables (ep s1) (ep s')

set_option maxHeartbeats 16000000 in
theorem svc_service_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt}
    {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number = ok (r, k', hw', s', frame')) :
    SvcEp ki ai ti tables s s' ∧
    (number ≠ arch.cm4.entry.SVC_SEND → number ≠ arch.cm4.entry.SVC_RECV → number ≠ arch.cm4.entry.SVC_VIOLATION →
      EpR ki ti tables (ep s) (ep s')) := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | (refine ⟨Or.inl ?_, fun _ _ _ => ?_⟩ <;> ep_close)
    | (refine ⟨Or.inr ⟨_, .send (by assumption), ?_⟩, fun a _ _ => absurd (by assumption) a⟩; ep_close)
    | (refine ⟨Or.inr ⟨_, .recv (by assumption), ?_⟩, fun _ a _ => absurd (by assumption) a⟩; ep_close)
    | (refine ⟨Or.inr ⟨_, .report (by assumption), ?_⟩, fun _ _ a => absurd (by assumption) a⟩; ep_close)

set_option maxHeartbeats 16000000 in
/-- **An SVC changes the Endpoint state by one send, receive or report at
most, and otherwise by `apply_core`'s re-initializations only**; an SVC
that is none of the three, by the re-initializations only. -/
theorem svc_core_ep {k k' : K} {hw hw' : A} {tables : T} {s s' : ASt}
    {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number = ok (r, k', hw', s', frame')) :
    SvcEp ki ai ti tables s s' ∧
    (number ≠ arch.cm4.entry.SVC_SEND → number ≠ arch.cm4.entry.SVC_RECV → number ≠ arch.cm4.entry.SVC_VIOLATION →
      EpR ki ti tables (ep s) (ep s')) := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | (refine ⟨Or.inl ?_, fun _ _ _ => ?_⟩ <;> ep_close)
    | exact svc_service_core_ep (by assumption)

/-! ## What the frame gives -/

theorem ep_peer {s t : ASt} (h : ep s = ep t) (i : Nat) : peerAt s i = peerAt t i := by
  have := congrArg (fun x : Tri => x.2.2) h
  unfold peerAt
  dsimp only at this
  rw [this]

theorem ep_chan {s t : ASt} (h : ep s = ep t) (i : Nat) :
    fifoAt s i = fifoAt t i ∧ delivAt s i = delivAt t i := by
  have h1 := congrArg (fun x : Tri => x.1) h
  have h2 := congrArg (fun x : Tri => x.2.1) h
  unfold fifoAt delivAt
  dsimp only at h1 h2
  rw [h1, h2]
  exact ⟨rfl, rfl⟩

theorem EpR.keeps_aux {tables : T} {a b : Tri} (h : EpR ki ti tables a b) :
    ∀ s s' : ASt, ep s = a → ep s' = b →
      (∀ i, peerAt s i = true → peerAt s' i = true) ∧
      (∀ i, ChanKept s' s i ∨ ChanEmpty s' i) := by
  induction h with
  | refl =>
    intro s s' h1 h2
    have e : ep s' = ep s := h2.trans h1.symm
    exact ⟨fun i hi => by rw [ep_peer e i]; exact hi, fun i => Or.inl (ep_chan e i)⟩
  | @step s1 s2 _ hr ih =>
    intro s s' h1 h2
    obtain ⟨i1, i2⟩ := ih s s1 h1 rfl
    obtain ⟨_, k2, k3⟩ := hr.keeps
    refine ⟨fun i hi => by rw [ep_peer h2 i]; exact k2 i (i1 i hi), fun i => ?_⟩
    obtain ⟨c1, c2⟩ := ep_chan h2 i
    rcases k3 i with ⟨a1, a2⟩ | ⟨a1, a2⟩
    · rcases i2 i with ⟨b1, b2⟩ | ⟨b1, b2⟩
      · exact Or.inl ⟨c1.trans (a1.trans b1), c2.trans (a2.trans b2)⟩
      · exact Or.inr ⟨c1.trans (a1.trans b1), c2.trans (a2.trans b2)⟩
    · exact Or.inr ⟨c1.trans a1, c2.trans a2⟩

/-- **Through entries that are not an Endpoint operation no flag is
cleared, and every channel is as it was or empty.** -/
theorem EpR.keeps {tables : T} {s s' : ASt} (h : EpR ki ti tables (ep s) (ep s')) :
    (∀ i, peerAt s i = true → peerAt s' i = true) ∧
    (∀ i, ChanKept s' s i ∨ ChanEmpty s' i) :=
  h.keeps_aux s s' rfl rfl

/-- **A re-initialization is not undone by the entries after it that are
not an Endpoint operation**: the Endpoint's channels are still empty and
its peers still told. -/
theorem EpR.stays {tables : T} {s s' : ASt} (h : EpR ki ti tables (ep s) (ep s')) {cfg : ECfg}
    {e p : Nat} (hc : EndpointCleared s e) (ht : PeersTold s cfg e p) :
    EndpointCleared s' e ∧ PeersTold s' cfg e p := by
  obtain ⟨k2, k3⟩ := h.keeps
  refine ⟨fun i a b => ?_, fun q q1 q2 q3 => k2 _ (ht q q1 q2 q3)⟩
  rcases k3 i with ⟨c, d⟩ | h
  · obtain ⟨x, y⟩ := hc i a b
    exact ⟨c.trans x, d.trans y⟩
  · exact h

end P18.Ep
