import Sched.ChargeRun
import Sched.ScriptEpilogue
import Sched.ArchBound
import Sched.EndpointFrame
import Sched.ArchHwSvcCheck
import Sched.BoundAll
import Sched.NvicLate
open Aeneas Aeneas.Std Result

/-! # The marks of a run are its charge points and restarts (2026-12-15)

The audit's low finding 22, the join left open in `Sched/ChargeRun.lean`:
that file does the arithmetic of a list of marks, and took as given that a
run of the Kernel has such a list. Here the list is read from the entry
cores as extracted.

**One entry.** `EMark o (k, x) (k', x')`: an entry found the Kernel state
`k` and the charge point `x` (`ArchState::last_switch`), and left `k'` and
`x'`. It is one of four:

- `keep`: no mark. `last_switch` is as it was, and the Kernel was handed no
  cycles (`Qt`: every call but a dispatch, a timer event and a Job's return,
  save the return of a killed Job, which is handed 0).
- `hand`: one reading `c` of the counter; the Kernel's first call of the
  entry (a dispatch, a Job's return or a timer event) is handed `c - x` in
  32 bits; `last_switch` is `c`; the Kernel is handed no other cycles.
- `drop`: one reading; a dispatch refused before the Kernel started the
  Job. The count is handed to nobody, and the Kernel's next call is a
  HardFault attributed to itself, which is the safe state
  (`drop_safe`, for the linked Kernel).
- `restart`: one reading, and nothing is handed on.

`entry_mark`: **every call of an entry core is one of the four**, and only
the start and the unwind restart. `*_ls` are the frame of `last_switch` for
the cores and the functions below them.

**A run.** `Run ls x y`: the entries `ls`, each given the Kernel state and
the Kernel_Arch state the one before returned. The hardware state is not
carried: between two entries it changes as it likes.

- `run_marks`: a run has a list of marks, at most one for each entry.
- `marks_charges`: with the true count of each reading, the cycles handed
  to the Kernel are `charges` of `Sched/ChargeRun.lean`, and the charge
  point left is the last mark's reading.
- `run_charges_exact`: when no two consecutive marks are 2^32 cycles or
  more apart, each count handed on is the length of its stretch of true
  time, from the mark before to its own.
- `run_job_apart`: the stretches charged to one Job (any selection by the
  Kernel state charged) share no cycle, and none with another Job's.
- `run_covered`: from a mark through entries with no start, no unwind and
  no refused dispatch, the counts add up to the whole time to the last
  mark: nothing a Job executed in it is left out.
- `run_fill`: in any run, what the counts leave out is the time before a
  restart or a refused dispatch.

**Whose the stretch is.** `quiet_stack`: between two marks the Kernel's
preemption stack only loses Jobs from the top, so (`same_job`) the Job on
top where the count is handed on is the one that was on top after the mark
before, unless a Job was killed in between. A killed Job's last stretch is
charged to nobody when its unwind is the next mark; a mark taken between
the kill and the unwind charges the stretch to the Job below.

A mark's reading is one the hardware's `cycles` returned on some hardware
state; that for the three that charge it is the state the core read is
`Sched/ChargeHand.lean`'s.

Assumed, as hypotheses: the true count of each reading (`Timed`: a reading
is the low 32 bits of a true count) and `Spaced` (in order, less than 2^32
apart). That an entry is given the Kernel_Arch state the one before
returned is the shells' (`mod.rs`, which writes `last_switch` nowhere).
The stretches contain the Kernel's own time in the entries that take no
mark (a lock, an intake): it is charged to the Job they interrupt.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

/-! ## The frame of `last_switch` -/

section frame
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- Closes `s'.last_switch = s.last_switch` after `peel`: back through the
calls that returned a state, one lemma for each. -/
syntax "ls_step" : tactic
macro_rules | `(tactic| ls_step) => `(tactic| fail "no call")
macro "ls_reg " l:ident : command =>
  `(macro_rules | `(tactic| ls_step) => `(tactic| refine Eq.trans ($l (by assumption)) ?_))
syntax "ls_close" : tactic
macro_rules
  | `(tactic| ls_close) => `(tactic| ((try dsimp only); (repeat (first
      | with_reducible rfl | assumption | ls_step | dsimp only)); done))

theorem reinits_ls {tables : T} {s s' : arch.cm4.plan.ArchState}
    (h : Ep.Reinits ki ti tables s s') : s'.last_switch = s.last_switch := by
  induction h with
  | refl => rfl
  | step _ _ hr ih =>
    obtain ⟨_, _, h, _⟩ := Ep.endpoint_reinit_spec hr
    exact h.arch_frame.2.2.2.2.2.trans ih

theorem apply_core_ls {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {safe : Bool} (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) :
    s'.last_switch = s.last_switch := reinits_ls (Ep.apply_core_reinits h)
ls_reg apply_core_ls

theorem violation_core_ls {k k' : K} {tables : T} {s s' : arch.cm4.plan.ArchState} {arg : U32}
    (h : arch.cm4.entry.violation_core ki ti k tables s arg = ok (k', s')) :
    s'.last_switch = s.last_switch := by
  rcases Ep.violation_core_state h with rfl | ⟨e, h1⟩
  · rfl
  · exact (Ep.endpoint_reinit_one_spec h1).1.arch_frame.2.2.2.2.2
ls_reg violation_core_ls

theorem channel_push_ls {s s' : arch.cm4.plan.ArchState} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_push s ch cap = ok (o, s')) : s'.last_switch = s.last_switch :=
  (Ep.channel_push_keeps h).2.2.arch_frame.2.2.2.2.2
ls_reg channel_push_ls

theorem channel_pop_ls {s s' : arch.cm4.plan.ArchState} {ch : Usize} {cap : U8} {o : Option U8}
    (h : arch.cm4.entry.channel_pop s ch cap = ok (o, s')) : s'.last_switch = s.last_switch :=
  (Ep.channel_pop_keeps h).2.2.arch_frame.2.2.2.2.2
ls_reg channel_pop_ls

theorem irq_loop_ls {hw hw' : A} {s s' : arch.cm4.plan.ArchState} {i : Usize}
    (h : arch.cm4.entry.irq_entry_core_loop ai hw s i = ok (hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.irq_entry_core_loop at h
  refine loop_inv _ (fun x => x.2.1.last_switch = s.last_switch)
    (fun r => r.2.last_switch = s.last_switch) ?_ ?_ (hw, s, i) (hw', s') rfl h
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
ls_reg irq_loop_ls

theorem dv_loop1_ls {s s' : arch.cm4.plan.ArchState} {n : U16} {slot slot' i : Usize}
    (h : arch.cm4.entry.dispatch_vector_core_loop1 s n slot i = ok (s', slot')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.dispatch_vector_core_loop1 at h
  refine loop_inv _ (fun x => x.1.last_switch = s.last_switch)
    (fun r => r.1.last_switch = s.last_switch) ?_ ?_ (s, slot, i) (s', slot') rfl h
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
ls_reg dv_loop1_ls

theorem dv_loop2_ls {s s' : arch.cm4.plan.ArchState} {n : U16} {slot slot' i : Usize}
    (h : arch.cm4.entry.dispatch_vector_core_loop2 s n slot i = ok (s', slot')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.dispatch_vector_core_loop2 at h
  refine loop_inv _ (fun x => x.1.last_switch = s.last_switch)
    (fun r => r.1.last_switch = s.last_switch) ?_ ?_ (s, slot, i) (s', slot') rfl h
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
ls_reg dv_loop2_ls

set_option maxHeartbeats 8000000 in
theorem endpoint_send_core_ls {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {a p l : U32} {r : _}
    (h : arch.cm4.entry.endpoint_send_core ki ai ti k hw tables s a p l = ok (r, k', hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.endpoint_send_core at h
  peel h
  all_goals ls_close
ls_reg endpoint_send_core_ls

set_option maxHeartbeats 8000000 in
theorem endpoint_recv_core_ls {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {a p l : U32} {r : _}
    (h : arch.cm4.entry.endpoint_recv_core ki ai ti k hw tables s a p l = ok (r, k', hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.endpoint_recv_core at h
  peel h
  all_goals ls_close
ls_reg endpoint_recv_core_ls

set_option maxHeartbeats 8000000 in
theorem stack_violation_core_ls {ofj : U8} {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {r : _}
    (h : arch.cm4.entry.stack_violation_core ki ai ti k hw tables s ofj = ok (r, k', hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.stack_violation_core at h
  peel h
  all_goals ls_close
ls_reg stack_violation_core_ls

set_option maxHeartbeats 8000000 in
theorem intake_core_ls {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {n : U16} {task partition : U8} {psp er : U32} {r : _}
    (h : arch.cm4.entry.intake_core ki ai ti k hw tables s n task partition psp er
      = ok (r, k', hw', s')) : s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.intake_core at h
  peel h
  all_goals ls_close
ls_reg intake_core_ls

set_option maxHeartbeats 8000000 in
theorem unbound_core_ls {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {n : U16} {r : _}
    (h : arch.cm4.entry.unbound_core ki ai ti k hw tables s n = ok (r, k', hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.unbound_core at h
  peel h
  all_goals ls_close
ls_reg unbound_core_ls

set_option maxHeartbeats 8000000 in
theorem fault_core_ls {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {kind : U8} {ink : Bool} {r : _}
    (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind ink = ok (r, k', hw', s')) :
    s'.last_switch = s.last_switch := by
  unfold arch.cm4.entry.fault_core at h
  peel h
  all_goals ls_close

end frame

/-! ## One entry's mark -/

section entry
variable {K A T : Type}

/-- A call of the Kernel that is handed no cycles: every item of an entry's
path (`Wr`) but a dispatch, a timer event and a Job's return, save the
return of a killed Job, which is handed 0. -/
inductive Qt (ki : arch.bound.KernelOps K) : K → K → Prop
  | plain (l : Lbl) (k k' : K) (h : Wr ki l k k')
      (hl : (l != .dispatch && l != .timer && l != .ret) = true) : Qt ki k k'
  | observe (k k' : K) (now : U64) (h : ki.observe k now = ok k') : Qt ki k k'
  | killed (k k' : K) (h : ki.job_return k 0#u32 = ok k') : Qt ki k k'

/-- A finite sequence of them. -/
abbrev Qts (ki : arch.bound.KernelOps K) : K → K → Prop := Relation.ReflTransGen (Qt ki)

/-- A call that charges: the Kernel state `k` is handed `v` cycles. -/
inductive Hand (ki : arch.bound.KernelOps K) (k : K) (v : U32) (k' : K) : Prop
  | dispatch (t : U8) (h : ki.dispatch k t v = ok k')
  | ret (h : ki.job_return k v = ok k')
  | timer (now : U64) (h : ki.timer_event k now v = ok k')

/-- What became of the count at a mark. -/
inductive What (K : Type) where
  | hand (k : K) (v : U32)
  | drop
  | restart

/-- A mark: the reading, and what became of the count. -/
structure Obs (K : Type) where
  at_ : U32
  what : What K

def What.isHand : What K → Bool
  | .hand _ _ => true
  | _ => false
def What.isRestart : What K → Bool
  | .restart => true
  | _ => false

/-- The mark of one entry (see the head of the file). -/
inductive EMark (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A) :
    Option (Obs K) → K × U32 → K × U32 → Prop
  | keep {k k' : K} {x : U32} (q : Qts ki k k') : EMark ki ai none (k, x) (k', x)
  | hand {hw : A} {c v x : U32} {k k1 k' : K} (hc : ai.cycles hw = ok c)
      (hv : v = core.num.U32.wrapping_sub c x) (h : Hand ki k v k1) (q : Qts ki k1 k') :
      EMark ki ai (some ⟨c, .hand k v⟩) (k, x) (k', c)
  | drop {hw : A} {c x : U32} {k k1 k' : K} (hc : ai.cycles hw = ok c)
      (h : ki.fault k logic.log.EV_HARDFAULT true = ok k1) (q : Qts ki k1 k') :
      EMark ki ai (some ⟨c, .drop⟩) (k, x) (k', c)
  | restart {hw : A} {c x : U32} {k k' : K} (hc : ai.cycles hw = ok c) (q : Qts ki k k') :
      EMark ki ai (some ⟨c, .restart⟩) (k, x) (k', c)

variable {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

theorem Sh.toQ {ls : List Lbl} {k k' : K} (h : Sh ki ls k k')
    (hl : ls.all (fun l => l != .dispatch && l != .timer && l != .ret) = true) : Qts ki k k' := by
  induction h with
  | nil k => exact .refl
  | cons l ls k k1 k2 h1 _ ih =>
    simp only [List.all_cons, Bool.and_eq_true] at hl
    exact .head (.plain _ _ _ h1 (by simpa using hl.1)) (ih hl.2)

theorem En.toQ {L : List (List Lbl)} {k k' : K} (h : En ki L k k')
    (hl : L.all (fun ls => ls.all (fun l => l != .dispatch && l != .timer && l != .ret)) = true) :
    Qts ki k k' := by
  obtain ⟨ls, hm, hs⟩ := h
  exact hs.toQ (List.all_eq_true.mp hl _ hm)

theorem q_a {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h : arch.cm4.entry.apply_core ki ai ti k hw tables s = ok (safe, k', hw', s')) : Qts ki k k' :=
  .single (.plain _ _ _ (wr_apply h) rfl)

theorem q_fa {k k1 k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    {kind : U8} {kn : Bool} (h1 : ki.fault k kind kn = ok k1)
    (h : arch.cm4.entry.apply_core ki ai ti k1 hw tables s = ok (safe, k', hw', s')) :
    Qts ki k k' := .head (.plain _ _ _ (.fault _ _ _ _ h1) rfl) (q_a h)

theorem q_ra {k k1 k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState} {safe : Bool}
    (h1 : ki.job_return k 0#u32 = ok k1)
    (h : arch.cm4.entry.apply_core ki ai ti k1 hw tables s = ok (safe, k', hw', s')) :
    Qts ki k k' := .head (.killed _ _ h1) (q_a h)

/-- An entry that keeps `last_switch` and hands on no cycles. -/
theorem em_keep {k k' : K} {x x' : U32} (q : Qts ki k k') (h : x' = x) :
    ∃ o, EMark ki ai o (k, x) (k', x') ∧ o = none := by
  subst h; exact ⟨_, .keep q, rfl⟩

/-- An entry whose charge point's count is handed to the Kernel's next
call. -/
theorem em_hand {hw : A} {s s1 : arch.cm4.plan.ArchState} {k k1 k' : K} {v x' : U32}
    (hc : arch.cm4.entry.charge_point ai hw s = ok (v, s1)) (h : Hand ki k v k1)
    (q : Qts ki k1 k') (hx : x' = s1.last_switch) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', x') ∧ ∃ c, o = some ⟨c, .hand k v⟩ := by
  obtain ⟨c, hr, hv, _, hl⟩ := charge_point_value hc
  rw [hx, hl]
  exact ⟨_, .hand hr hv h q, c, rfl⟩

theorem em_drop {hw : A} {s s1 : arch.cm4.plan.ArchState} {k k1 k' : K} {v x' : U32}
    (hc : arch.cm4.entry.charge_point ai hw s = ok (v, s1))
    (h : ki.fault k logic.log.EV_HARDFAULT true = ok k1)
    (q : Qts ki k1 k') (hx : x' = s1.last_switch) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', x') ∧ ∃ c, o = some ⟨c, .drop⟩ := by
  obtain ⟨c, hr, _, _, hl⟩ := charge_point_value hc
  rw [hx, hl]
  exact ⟨_, .drop hr h q, c, rfl⟩

/-- No restart among the marks. -/
def NoRestart (o : Option (Obs K)) : Prop := ∀ ob, o = some ob → ob.what.isRestart = false

theorem nr_none {o : Option (Obs K)} (h : o = none) : NoRestart o := by
  subst h; intro _ h; cases h
theorem nr_hand {o : Option (Obs K)} {k : K} {v : U32} (h : ∃ c, o = some ⟨c, .hand k v⟩) :
    NoRestart o := by
  obtain ⟨_, rfl⟩ := h; intro _ h; cases h; rfl
theorem nr_drop {o : Option (Obs K)} (h : ∃ c, o = some ⟨c, .drop⟩) : NoRestart o := by
  obtain ⟨_, rfl⟩ := h; intro _ h; cases h; rfl

theorem Exists.em {P Q R : Option (Obs K) → Prop} (h : ∃ o, P o ∧ Q o) (f : ∀ {o}, Q o → R o) :
    ∃ o, P o ∧ R o := by
  obtain ⟨o, h1, h2⟩ := h; exact ⟨o, h1, f h2⟩

set_option maxHeartbeats 8000000 in
/-- **The time base's entry** takes one mark and hands its count to
`timer_event`. -/
theorem timer_core_mark {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {r : _} (h : arch.cm4.entry.timer_core ki ai ti k hw tables s = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧
      ∃ c v, o = some ⟨c, .hand k v⟩ := by
  unfold arch.cm4.entry.timer_core at h
  peel h
  all_goals
    obtain ⟨o, h1, c, h2⟩ := em_hand (by assumption) (.timer _ (by assumption)) (q_a (by assumption))
      (apply_core_ls (by assumption))
    exact ⟨o, h1, c, _, h2⟩

set_option maxHeartbeats 16000000 in
/-- **A dispatch** takes one mark: its count is handed to `dispatch`, or the
dispatch is refused before that and the Kernel takes a HardFault. -/
theorem dispatch_job_core_mark {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32} {r : _}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control er
      = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧ NoRestart o := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals first
    | exact Exists.em (em_drop (by assumption) (by assumption) (q_a (by assumption))
        (by ls_close)) nr_drop
    | exact Exists.em (em_hand (by assumption) (.dispatch _ (by assumption)) .refl
        (by ls_close)) nr_hand
    | exact Exists.em (em_hand (by assumption) (.dispatch _ (by assumption))
        (q_fa (by assumption) (by assumption)) (by ls_close)) nr_hand

/-- The mark of a core called on a state with the entry's charge point. -/
theorem mark_from {k k' : K} {x y x' : U32}
    (h : ∃ o, EMark ki ai o (k, y) (k', x') ∧ NoRestart o) (e : y = x) :
    ∃ o, EMark ki ai o (k, x) (k', x') ∧ NoRestart o := e ▸ h

set_option maxHeartbeats 16000000 in
/-- A dispatch vector. -/
theorem dispatch_vector_core_mark {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control er : U32} {r : _}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control er
      = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧ NoRestart o := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  by_cases hwd : arch.cm4.entry.WINDOW_DEFER = true <;>
    simp only [hwd, ↓reduceIte, Bool.false_eq_true] at h <;> peel h
  all_goals first
    | exact Exists.em (em_keep .refl (by ls_close)) nr_none
    | exact Exists.em (em_keep (q_fa (by assumption) (by assumption)) (by ls_close)) nr_none
    | exact Exists.em (em_keep ((stack_violation_core_sh ki ai ti (by assumption)).toQ rfl)
        (by ls_close)) nr_none
    | exact mark_from (dispatch_job_core_mark (by assumption)) (by ls_close)

set_option maxHeartbeats 32000000 in
/-- **An interrupt entry** takes at most one mark, and never restarts. -/
theorem irq_entry_core_mark {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control er : U32} {r : _}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
      = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧ NoRestart o := by
  unfold arch.cm4.entry.irq_entry_core at h
  peel h
  all_goals try dsimp only
  all_goals first
    | exact Exists.em (em_keep .refl (by ls_close)) nr_none
    | exact mark_from (dispatch_vector_core_mark (by assumption)) (by ls_close)
    | exact mark_from (Exists.em (timer_core_mark (by assumption))
        (fun ⟨c, _, h⟩ => nr_hand ⟨c, h⟩)) (by ls_close)
    | exact Exists.em (em_keep ((intake_core_sh ki ai ti (by assumption)).toQ rfl)
        (by ls_close)) nr_none
    | exact Exists.em (em_keep ((unbound_core_sh ki ai ti (by assumption)).toQ rfl)
        (by ls_close)) nr_none

set_option maxHeartbeats 16000000 in
/-- The services of an SVC: the end of a Job takes one mark and hands its
count to `job_return`; no other takes one. -/
theorem svc_service_core_mark {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s frame number
      = ok (r, k', hw', s', frame')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧ NoRestart o := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | contradiction
    | exact (svc_send_ne_recv (by assumption) (by assumption)).elim
    | exact Exists.em (em_hand (by assumption) (.ret (by assumption)) (q_a (by assumption))
        (by ls_close)) nr_hand
    | (rcases dma_write_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Exists.em (em_keep .refl (by ls_close)) nr_none
        | exact Exists.em (em_keep (.head (.plain _ _ _ hwr rfl) (q_a (by assumption)))
            (by ls_close)) nr_none)
    | (rcases dma_request_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Exists.em (em_keep .refl (by ls_close)) nr_none
        | exact Exists.em (em_keep (.head (.plain _ _ _ hwr rfl) (q_a (by assumption)))
            (by ls_close)) nr_none)
    | (rcases dma_disarm_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Exists.em (em_keep .refl (by ls_close)) nr_none
        | exact Exists.em (em_keep (.head (.plain _ _ _ hwr rfl) (q_a (by assumption)))
            (by ls_close)) nr_none)
    | (rcases endpoint_recv_core_fl ki ai ti (by assumption) with ⟨hb, rfl⟩ | ⟨hb, hwr⟩ <;> first
        | contradiction
        | exact Exists.em (em_keep .refl (by ls_close)) nr_none
        | exact Exists.em (em_keep (.head (.plain _ _ _ hwr rfl) (q_a (by assumption)))
            (by ls_close)) nr_none)
    | exact Exists.em (em_keep (((endpoint_send_core_sh ki ai ti (by assumption)).toQ rfl).trans
        (q_a (by assumption))) (by ls_close)) nr_none
    | exact Exists.em (em_keep (((raise_core_sh ki ai ti (by assumption)).toQ rfl).trans
        (q_a (by assumption))) (by ls_close)) nr_none
    | exact Exists.em (em_keep (((violation_core_sh ki ti (by assumption)).toQ rfl).trans
        (q_a (by assumption))) (by ls_close)) nr_none
    | exact Exists.em (em_keep (q_fa (by assumption) (by assumption)) (by ls_close)) nr_none

set_option maxHeartbeats 16000000 in
/-- **A supervisor call** takes at most one mark, and never restarts. -/
theorem svc_core_mark {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8} {r : _}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
      = ok (r, k', hw', s', frame')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧ NoRestart o := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | exact Exists.em (em_keep .refl (by ls_close)) nr_none
    | exact Exists.em (em_keep (.head (.plain _ _ _ (.lock _ _ _ _ (by assumption)) rfl)
        (q_a (by assumption))) (by ls_close)) nr_none
    | exact Exists.em (em_keep (.head (.plain _ _ _ (.unlock _ _ _ _ (by assumption)) rfl)
        (q_a (by assumption))) (by ls_close)) nr_none
    | exact svc_service_core_mark (by assumption)

set_option maxHeartbeats 8000000 in
/-- **The start** restarts. -/
theorem start_core_mark {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {r : _} (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧
      ∃ c, o = some ⟨c, .restart⟩ := by
  have q := (start_core_sh ki ai ti h).toQ rfl
  have e : ∃ hw1 c, ai.cycles hw1 = ok c ∧ s'.last_switch = c := by
    unfold arch.cm4.entry.start_core at h
    peel h
    all_goals exact ⟨_, _, by assumption, by ls_close⟩
  obtain ⟨_, c, hc, e⟩ := e
  rw [e]
  exact ⟨_, .restart hc q, c, rfl⟩

set_option maxHeartbeats 16000000 in
/-- **An unwind** restarts, or (no unwind owed at the level named) leaves
`last_switch`. A Job it ends is a killed one, and is handed 0. -/
theorem epilogue_core_mark {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {n : U32} {r : _}
    (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (r, k', hw', s')) :
    ∃ o, EMark ki ai o (k, s.last_switch) (k', s'.last_switch) ∧
      (o = none ∨ ∃ c, o = some ⟨c, .restart⟩) := by
  have e : Qts ki k k' ∧ (s'.last_switch = s.last_switch ∨
      ∃ hw1 c, ai.cycles hw1 = ok c ∧ s'.last_switch = c) := by
    unfold arch.cm4.entry.epilogue_core at h
    peel h
    all_goals
      refine ⟨?_, ?_⟩
      · first
          | exact .refl
          | exact q_fa (by assumption) (by assumption)
          | exact q_ra (by assumption) (by assumption)
          | exact (q_ra (by assumption) (by assumption)).trans
              (q_fa (by assumption) (by assumption))
      · first
          | (left; ls_close)
          | (right; exact ⟨_, _, by assumption, by ls_close⟩)
  obtain ⟨q, e | ⟨_, c, hc, e⟩⟩ := e
  · rw [e]; exact ⟨_, .keep q, Or.inl rfl⟩
  · rw [e]; exact ⟨_, .restart hc q, Or.inr ⟨c, rfl⟩⟩

end entry

/-! ## The entries of a run -/

section run
variable {K A T : Type}

/-- The calls a run is made of. -/
inductive Entry where
  | start | svc | irq | fault | unwind | check | observe
  deriving DecidableEq

/-- The two that restart. -/
def Entry.restarts : Entry → Bool
  | .start => true
  | .unwind => true
  | _ => false

/-- The call `e` of an entry core (or of the observation of the time base,
or the stack check, that the shells make before one), given the Kernel
state and the Kernel_Arch state of `x`, returned those of `y`. -/
inductive Call (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) :
    Entry → K × arch.cm4.plan.ArchState → K × arch.cm4.plan.ArchState → Prop
  | start {k k' s s' hw hw' tables r}
      (h : arch.cm4.entry.start_core ki ai ti k hw tables s = ok (r, k', hw', s')) :
      Call ki ai ti .start (k, s) (k', s')
  | svc {k k' s s' hw hw' tables frame frame' number r}
      (h : arch.cm4.entry.svc_core ki ai ti k hw tables s frame number
        = ok (r, k', hw', s', frame')) : Call ki ai ti .svc (k, s) (k', s')
  | irq {k k' s s' hw hw' tables ipsr psp control er r}
      (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control er
        = ok (r, k', hw', s')) : Call ki ai ti .irq (k, s) (k', s')
  | fault {k k' s s' hw hw' tables kind ink r}
      (h : arch.cm4.entry.fault_core ki ai ti k hw tables s kind ink = ok (r, k', hw', s')) :
      Call ki ai ti .fault (k, s) (k', s')
  | unwind {k k' s s' hw hw' tables n r}
      (h : arch.cm4.entry.epilogue_core ki ai ti k hw tables s n = ok (r, k', hw', s')) :
      Call ki ai ti .unwind (k, s) (k', s')
  | check {k k' s s' hw hw' tables psp er r}
      (h : arch.cm4.entry.svc_check_core ki ai ti k hw tables s psp er = ok (r, k', hw', s')) :
      Call ki ai ti .check (k, s) (k', s')
  | observe {k k' s hw} (h : arch.cm4.entry.observe_core ki ai k hw = ok k') :
      Call ki ai ti .observe (k, s) (k', s)

/-- The calls `es` in order, each given what the one before returned. -/
inductive Run (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A)
    (ti : arch.cm4.entry.Tables T) :
    List Entry → K × arch.cm4.plan.ArchState → K × arch.cm4.plan.ArchState → Prop
  | nil (x) : Run ki ai ti [] x x
  | cons {e es x y z} (h : Call ki ai ti e x y) (hs : Run ki ai ti es y z) :
      Run ki ai ti (e :: es) x z

end run

/-! ## The marks of a run -/

section marks
variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T}

/-- The marks of a sequence of entries, in order, from the Kernel state and
the charge point it begins with to those it ends with. -/
inductive Marks (ki : arch.bound.KernelOps K) (ai : arch.cm4.entry.KernelArch A) :
    List (Obs K) → K × U32 → K × U32 → Prop
  | nil (x) : Marks ki ai [] x x
  | cons {o os x y z} (h : EMark ki ai o x y) (hs : Marks ki ai os y z) :
      Marks ki ai (o.toList ++ os) x z

/-- **Every call of an entry core leaves one mark or none, of the four
kinds of `EMark`, and only the start and the unwind restart.** -/
theorem entry_mark {e : Entry} {x y : K × arch.cm4.plan.ArchState} (h : Call ki ai ti e x y) :
    ∃ o, EMark ki ai o (x.1, x.2.last_switch) (y.1, y.2.last_switch) ∧
      (e.restarts = false → NoRestart o) := by
  cases h with
  | start h =>
    obtain ⟨o, h1, _⟩ := start_core_mark h
    exact ⟨o, h1, fun hr => by cases hr⟩
  | unwind h =>
    obtain ⟨o, h1, _⟩ := epilogue_core_mark h
    exact ⟨o, h1, fun hr => by cases hr⟩
  | svc h => obtain ⟨o, h1, h2⟩ := svc_core_mark h; exact ⟨o, h1, fun _ => h2⟩
  | irq h => obtain ⟨o, h1, h2⟩ := irq_entry_core_mark h; exact ⟨o, h1, fun _ => h2⟩
  | fault h =>
    exact Exists.em (em_keep ((fault_core_sh ki ai ti h).toQ rfl) (fault_core_ls h))
      (fun h _ => nr_none h)
  | @check _ _ _ _ _ _ _ _ _ r h =>
    cases r with
    | none =>
      obtain ⟨rfl, _, rfl⟩ := svc_check_core_none h
      exact Exists.em (em_keep .refl rfl) (fun h _ => nr_none h)
    | some r =>
      obtain ⟨_, _, _, _, hv, _⟩ := svc_check_core_some h
      exact Exists.em (em_keep ((stack_violation_core_sh ki ai ti hv).toQ rfl)
        (stack_violation_core_ls hv)) (fun h _ => nr_none h)
  | observe h =>
    unfold arch.cm4.entry.observe_core at h
    obtain ⟨now, _, h⟩ := (bind_eq_ok _ _ _).mp h
    exact Exists.em (em_keep (.single (.observe _ _ _ h)) rfl) (fun h _ => nr_none h)

/-- **A run's marks are its charge points and its restarts.** Every run has
a list of marks, at most one for each entry, that leads from the charge
point it begins with to the one it ends with; a run with no start and no
unwind in it has no restart among them. -/
theorem run_marks {es : List Entry} {x y : K × arch.cm4.plan.ArchState}
    (h : Run ki ai ti es x y) :
    ∃ os, Marks ki ai os (x.1, x.2.last_switch) (y.1, y.2.last_switch) ∧
      os.length ≤ es.length ∧
      ((∀ e ∈ es, e.restarts = false) → ∀ o ∈ os, o.what.isRestart = false) := by
  induction h with
  | nil x => exact ⟨[], .nil _, Nat.le_refl _, fun _ _ h => by cases h⟩
  | @cons e es x y z h _ ih =>
    obtain ⟨os, h1, h2, h3⟩ := ih
    obtain ⟨o, g1, g2⟩ := entry_mark h
    refine ⟨o.toList ++ os, .cons g1 h1, ?_, fun hr ob hm => ?_⟩
    · cases o <;> simp <;> omega
    · rcases List.mem_append.mp hm with hm | hm
      · exact g2 (hr e List.mem_cons_self) ob (by simpa using hm)
      · exact h3 (fun e he => hr e (List.mem_cons_of_mem _ he)) ob hm

/-- The counts handed to the Kernel, each with the Kernel state it was
handed to. -/
def handed (os : List (Obs K)) : List (K × U32) :=
  os.filterMap (fun o => match o.what with | .hand k v => some (k, v) | _ => none)

/-- `ms` gives the true count of each reading, and charges where the count
was handed on. -/
def Timed (os : List (Obs K)) (ms : List Mark) : Prop :=
  List.Forall₂ (fun o m => o.at_.bv = reading m.time ∧ m.charge = o.what.isHand) os ms

/-- The counts handed on, each with its stretch of true time. -/
def owned : Nat → List (Obs K) → List Mark → List ((K × U32) × (Nat × Nat))
  | last, o :: os, m :: ms =>
    (match o.what with | .hand k v => [((k, v), (last, m.time))] | _ => []) ++ owned m.time os ms
  | _, _, _ => []

/-- `owned` is the counts handed on and the stretches, in step. -/
theorem owned_both {os : List (Obs K)} {ms : List Mark} (ht : Timed os ms) :
    ∀ last, (owned last os ms).map Prod.fst = handed os ∧
      (owned last os ms).map Prod.snd = stretches last ms := by
  induction ht with
  | nil => intro last; exact ⟨rfl, rfl⟩
  | @cons o m os ms h _ ih =>
    intro last
    obtain ⟨i1, i2⟩ := ih m.time
    obtain ⟨c, w⟩ := o
    obtain ⟨_, h2⟩ := h
    cases w <;> simp_all [owned, handed, stretches, What.isHand]

/-- One mark's count, and the charge point it leaves. -/
theorem emark_some {ob : Obs K} {k k' : K} {x x' : U32}
    (h : EMark ki ai (some ob) (k, x) (k', x')) :
    x' = ob.at_ ∧ ∀ k1 v, ob.what = .hand k1 v → k1 = k ∧ v.bv = ob.at_.bv - x.bv := by
  cases h with
  | hand hc hv h q =>
    refine ⟨rfl, fun k1 v he => ?_⟩
    cases he
    exact ⟨rfl, by rw [hv]; simp [core.num.U32.wrapping_sub]⟩
  | drop hc h q => exact ⟨rfl, fun _ _ he => by cases he⟩
  | restart hc q => exact ⟨rfl, fun _ _ he => by cases he⟩

theorem marks_aux {os : List (Obs K)} {x y : K × U32} (h : Marks ki ai os x y) :
    ∀ (last : Nat) (ms : List Mark), x.2.bv = reading last → Timed os ms →
      (handed os).map (fun p => p.2.val) = charges last ms ∧ y.2.bv = reading (endOf last ms) := by
  induction h with
  | nil x =>
    intro last ms hx ht
    cases ht
    exact ⟨rfl, hx⟩
  | @cons o os x y z h _ ih =>
    intro last ms hx ht
    obtain ⟨k, x⟩ := x
    obtain ⟨k1, x1⟩ := y
    cases o with
    | none =>
      cases h
      exact ih last ms hx ht
    | some ob =>
      cases ht with
      | @cons _ m _ ms h1 ht =>
        obtain ⟨hr, hc⟩ := h1
        obtain ⟨e1, e2⟩ := emark_some h
        obtain ⟨i1, i2⟩ := ih m.time ms (by rw [← hr]; exact congrArg _ e1) ht
        refine ⟨?_, i2⟩
        obtain ⟨c, w⟩ := ob
        dsimp only at hx hr hc e1 e2
        cases w with
        | hand k2 v =>
          obtain ⟨_, hv⟩ := e2 _ _ rfl
          have hv' : v.val = (reading m.time - reading last).toNat := by
            rw [← hr, ← hx, ← hv]; rfl
          simp only [What.isHand] at hc
          simp only [handed, charges, hc] at i1 ⊢
          simp [hv', i1]
        | drop => simp only [What.isHand] at hc; simpa [handed, charges, hc] using i1
        | restart => simp only [What.isHand] at hc; simpa [handed, charges, hc] using i1

/-- **The cycles a run hands to the Kernel are `charges` of its marks**,
and the charge point it leaves is the last mark's reading. -/
theorem marks_charges {os : List (Obs K)} {k k' : K} {x x' : U32} {last : Nat} {ms : List Mark}
    (h : Marks ki ai os (k, x) (k', x')) (hx : x.bv = reading last) (ht : Timed os ms) :
    (handed os).map (fun p => p.2.val) = charges last ms ∧ x'.bv = reading (endOf last ms) :=
  marks_aux h last ms hx ht

/-- **Each count handed on is the length of its stretch**: the true time
from the mark before to its own. -/
theorem run_charges_exact {os : List (Obs K)} {k k' : K} {x x' : U32} {last : Nat}
    {ms : List Mark} (h : Marks ki ai os (k, x) (k', x')) (hx : x.bv = reading last)
    (ht : Timed os ms) (hs : Spaced last ms) :
    ∀ e ∈ owned last os ms, e.1.2.val = e.2.2 - e.2.1 ∧ e.2.1 ≤ e.2.2 := by
  obtain ⟨o1, o2⟩ := owned_both ht last
  have hc := (marks_charges h hx ht).1
  rw [charges_exact ms last hs, ← o1, ← o2, List.map_map, List.map_map] at hc
  intro e he
  refine ⟨(List.map_inj_left.mp hc) e he, ?_⟩
  exact (stretches_within ms last hs e.2 (by rw [← o2]; exact List.mem_map_of_mem he)).2

/-- **The stretches charged to one Job share no cycle.** `sel` picks the
counts by the Kernel state each was handed to (for a Job: that it is the
one on top); with `sel` everything, the stretches of different Jobs share
none either. -/
theorem run_job_apart {os : List (Obs K)} {last : Nat} {ms : List Mark} (ht : Timed os ms)
    (hs : Spaced last ms) (sel : K → Bool) :
    ((owned last os ms).filter (fun e => sel e.1.1)).Pairwise (fun p q => p.2.2 ≤ q.2.1) := by
  have h := stretches_apart ms last hs
  rw [← (owned_both ht last).2, List.pairwise_map] at h
  exact h.filter _

theorem timed_all_charge {os : List (Obs K)} {ms : List Mark} (ht : Timed os ms)
    (h : ∀ o ∈ os, o.what.isHand = true) : ∀ m ∈ ms, m.charge = true := by
  induction ht with
  | nil => intro _ h; cases h
  | @cons o m os ms h1 _ ih =>
    intro m' hm
    rcases List.mem_cons.mp hm with rfl | hm
    · rw [h1.2]; exact h o List.mem_cons_self
    · exact ih (fun o ho => h o (List.mem_cons_of_mem _ ho)) m' hm

/-- **Nothing a Job executed is left out.** Through entries with no start
and no unwind among them, and no refused dispatch, the counts handed to the
Kernel add up to the whole of the true time from the charge point the run
begins with to its last mark. -/
theorem run_covered {es : List Entry} {x y : K × arch.cm4.plan.ArchState}
    (h : Run ki ai ti es x y) (hr : ∀ e ∈ es, e.restarts = false) :
    ∃ os, Marks ki ai os (x.1, x.2.last_switch) (y.1, y.2.last_switch) ∧
      ((∀ o ∈ os, o.what ≠ .drop) → ∀ (last : Nat) (ms : List Mark),
        x.2.last_switch.bv = reading last → Timed os ms → Spaced last ms →
        ((handed os).map (fun p => p.2.val)).sum = endOf last ms - last ∧
        y.2.last_switch.bv = reading (endOf last ms)) := by
  obtain ⟨os, h1, _, h3⟩ := run_marks h
  refine ⟨os, h1, fun hd last ms hx ht hs => ?_⟩
  obtain ⟨c1, c2⟩ := marks_charges h1 hx ht
  refine ⟨?_, c2⟩
  rw [c1]
  refine charges_cover ms last hs (timed_all_charge ht (fun o ho => ?_))
  have a := h3 hr o ho
  have b := hd o ho
  obtain ⟨c, w⟩ := o
  cases w
  · rfl
  · exact absurd rfl b
  · cases a

/-- **What the counts leave out is the time before a restart or a refused
dispatch** (`gaps`), in any run. -/
theorem run_fill {os : List (Obs K)} {k k' : K} {x x' : U32} {last : Nat} {ms : List Mark}
    (h : Marks ki ai os (k, x) (k', x')) (hx : x.bv = reading last) (ht : Timed os ms)
    (hs : Spaced last ms) :
    ((handed os).map (fun p => p.2.val)).sum + ((gaps last ms).map (fun p => p.2 - p.1)).sum
      = endOf last ms - last := by
  rw [(marks_charges h hx ht).1, charges_exact ms last hs]
  exact (stretches_fill ms last hs).1

/-! ## Whose the stretch is -/

/-- Between two marks the Kernel is handed no cycles. -/
theorem marks_none {os : List (Obs K)} {x y : K × U32} (h : Marks ki ai os x y) (h0 : os = []) :
    Qts ki x.1 y.1 ∧ y.2 = x.2 := by
  induction h with
  | nil x => exact ⟨.refl, rfl⟩
  | @cons o os x y z h _ ih =>
    obtain ⟨h1, h2⟩ := List.append_eq_nil_iff.mp h0
    obtain ⟨i1, i2⟩ := ih h2
    cases o with
    | some ob => cases h1
    | none => cases h with | keep q => exact ⟨q.trans i1, i2⟩

theorem acks_kr {kv : K → Arch.KV} {okK : K → Prop} [KSpec ki kv okK] {k k' : K}
    (h : Acks ki k k') : KR kv okK k' k := by
  induction h with
  | done k => exact KR.refl _ _ _
  | step k k1 k2 k' i j v v1 h1 h2 _ ih =>
    exact ((KSpec.take_stop_dma h1).trans (KSpec.take_reinit h2)).trans ih

/-- **Between two marks the preemption stack only loses Jobs from the
top.** -/
theorem quiet_stack {kv : K → Arch.KV} {okK : K → Prop} [KSpec ki kv okK]
    (ho : ∀ {k now k'}, ki.observe k now = ok k' → KR kv okK k' k) {k k' : K}
    (h : Qts ki k k') : KR kv okK k' k := by
  induction h with
  | refl => exact KR.refl _ _ _
  | tail _ h ih =>
    refine ih.trans ?_
    cases h with
    | observe _ _ _ h => exact ho h
    | killed _ _ h => exact KSpec.job_return h
    | plain l _ _ h hl =>
      cases h with
      | start _ _ h => exact KSpec.start h
      | dispatch _ _ _ _ h => cases hl
      | ret _ _ _ h => cases hl
      | timer _ _ _ _ h => cases hl
      | lock _ _ _ _ h => exact KSpec.svc_lock h
      | unlock _ _ _ _ h => exact KSpec.svc_unlock h
      | intake _ _ _ _ _ _ h => exact KSpec.intake h
      | fault _ _ _ _ h => exact KSpec.fault h
      | fault_of _ _ _ _ h => exact KSpec.fault_of h
      | record _ _ _ _ h => exact KSpec.record_event h
      | apply _ _ h =>
        obtain ⟨r, k1, hs, ha⟩ := h
        exact (KSpec.settle hs).trans (acks_kr ha)

/-- **The Job charged is the Job that executed.** When the stack is as deep
at the charge as it was after the mark before (no Job was killed in
between), the Job on top is the same. -/
theorem same_job {kv : K → Arch.KV} {okK : K → Prop} [KSpec ki kv okK]
    (ho : ∀ {k now k'}, ki.observe k now = ok k' → KR kv okK k' k) {k k' : K} {x x' : U32}
    (h : Marks ki ai [] (k, x) (k', x')) (hk : okK k) (hd : (kv k').depth = (kv k).depth)
    (hp : 0 < (kv k).depth) :
    (kv k').stack ((kv k').depth - 1) = (kv k).stack ((kv k).depth - 1) := by
  have q : Qts ki k k' := (marks_none h rfl).1
  obtain ⟨_, _, hs, _⟩ := quiet_stack ho q hk
  rw [← hd]
  exact hs _ (by omega)

end marks

/-! ## The linked Kernel -/

section linked
variable {NT NR NL NP NS NE : Usize} {A : Type} {ai : arch.cm4.entry.KernelArch A}
  {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}

theorem bobserve_kr {b b' : arch.bound.Bound NT NR NP NL NS NE} {now : U64}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b') :
    KR kvB okB b' b := by
  obtain ⟨hc, _, _, _, _, _, hk⟩ := bobserve_k h
  have hs := observe_sched hk
  have e : kvB b' = kvB b := by unfold kvB; rw [hs, hc]
  intro hb
  refine ⟨?_, ?_⟩
  · unfold okB at hb ⊢; rw [e]; exact hb
  · rw [e]; exact ⟨Nat.le_refl _, fun _ _ => rfl, rfl, rfl⟩

/-- `same_job` for the linked Kernel. -/
theorem same_job_linked (hb : IsBoundT ki) (hb' : IsBound ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {x x' : U32}
    (h : Marks ki ai [] (b, x) (b', x')) (hk : okB b)
    (hd : (kvB b').depth = (kvB b).depth) (hp : 0 < (kvB b).depth) :
    (kvB b').stack ((kvB b').depth - 1) = (kvB b).stack ((kvB b).depth - 1) := by
  have := (bound_kspec hb').toKSpec
  exact same_job (fun h => by rw [hb.observe] at h; exact bobserve_kr h) h hk hd hp

/-- **A dispatch whose count goes nowhere is the safe state**: the Kernel's
next call is a HardFault attributed to itself. -/
theorem drop_safe (hb : IsBoundT ki) {b b1 : arch.bound.Bound NT NR NP NL NS NE}
    (h : ki.fault b logic.log.EV_HARDFAULT true = ok b1) : b1.kernel.safe_state = true := by
  rw [hb.fault] at h
  exact fault_kernel_safe (bound_fault h).1

end linked

end P18
