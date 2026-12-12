import Sched.NvicSelect
import Sched.ArmThreadExt
open Aeneas Aeneas.Std Result

set_option linter.deprecated false

/-!
# The interrupt controller with its set of active exceptions (2026-12-03)

`Sched/NvicSelect.lean`'s machine (`MStepS`) takes of a nested entry an
existential set of active group priorities that holds the waiting stub's
(`hact`), and assumes that the exception entry set no enable bit of a
dispatch vector (`hne`). `Sched/ArmThreadExt.lean`'s return checks take
the count of active exceptions as an input (`Arm.RetIn`). This file gives
the controller a state that carries the set, with the entry and the
return's deactivation transcribed from the manual, and derives all three:

- `Ctl`: the pending bits, the enable bits and the set of active
  exception numbers. `Ctl.take` (DDI 0403E.b B1.5.6, `ExceptionTaken`:
  the exception becomes active and its pending bit is cleared; no enable
  bit is written) and `Ctl.ret` (B1.5.8, `DeActivate`).
- `take_en`, `take_pend`, `ret_take`: the entry writes no enable bit and
  no pending bit but the taken exception's; a return undoes the entry's
  activation.
- `exec_take_thread`: taken from Thread mode (nothing active), the
  execution priority during the handler is `Nv.execPrio` of the one group
  priority; `take_selected_ne`: an exception the controller selects while
  another is active is not that one.
- `retIn`: the inputs of the return's checks read from the set
  (`active`: membership; `nested`: the set's size). `retIn_single`: after
  an entry from Thread mode the returning exception is active and the
  only one, which is what `Arm.thread_return_checked`,
  `Stub.thread_roundtrip_checked` and `Stub.first_frame_checked` ask;
  `retIn_nested`: after a nested entry the count is 2, so a return to
  Thread mode from it raises INVPC (`nested_thread_return_invpc`, the
  fault of 5.8a) and the nested return to Handler mode has the returning
  exception active (`retIn_nested_active`).
- `TakeCtl`: the hardware after an exception entry reads as the
  controller's `take` of what it read before, with arrivals (a peripheral
  may set a pending bit meanwhile). `takectl_takehw`, `takectl_en`: it
  gives `TakeHw` and `hne`.
- `MStepC`, `ExecC`: `MStepS` with a nested entry stated by `TakeCtl` and
  by the selection against the execution priority with exactly the stub's
  exception active. `execc_execs`; `property18_window_controller`.

Still the model's: that the hardware's exception entry is `Ctl.take` on
these bits (a transcription by hand, G6), and the entries from Thread mode
keep `TakeHw` as before (`plain`, `wtake`). Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

/-- The controller's state: pending bits, enable bits, and the exception
numbers that are active. -/
structure Ctl where
  pend : Nat → Bool
  en : Nat → Bool
  active : Finset Nat

/-- B1.5.6 `ExceptionTaken`: exception `n` becomes active and its pending
bit is cleared. No enable bit is written. -/
def Ctl.take (c : Ctl) (n : Nat) : Ctl :=
  { c with pend := Function.update c.pend n false, active := insert n c.active }

/-- B1.5.8 `DeActivate`: the returning exception is no longer active. -/
def Ctl.ret (c : Ctl) (n : Nat) : Ctl := { c with active := c.active.erase n }

/-- HW-02 on the set: the execution priority with the active exceptions'
group priorities. -/
def Ctl.exec (group : Nat → Nat) (c : Ctl) (basepri : Nat) (primask : Bool) : Nat :=
  Nv.execPrio (c.active.image group) basepri primask

/-- The inputs of the return's integrity checks for a return from
exception `n`, read from the set. -/
def Ctl.retIn (c : Ctl) (n : Nat) (nonbase : Bool) : Arm.RetIn :=
  ⟨decide (n ∈ c.active), c.active.card, nonbase⟩

theorem take_en (c : Ctl) (n : Nat) : (c.take n).en = c.en := rfl

theorem take_pend (c : Ctl) (n m : Nat) (h : m ≠ n) : (c.take n).pend m = c.pend m := by
  simp [Ctl.take, h]

theorem take_pend_self (c : Ctl) (n : Nat) : (c.take n).pend n = false := by
  simp [Ctl.take]

theorem take_active (c : Ctl) (n : Nat) : n ∈ (c.take n).active := by
  simp [Ctl.take]

theorem take_active_mono (c : Ctl) (n m : Nat) (h : m ∈ c.active) : m ∈ (c.take n).active := by
  simp [Ctl.take, h]

/-- **A return undoes the entry's activation** when the exception was not
active before (an active exception is not taken again:
`take_selected_ne`). -/
theorem ret_take (c : Ctl) (n : Nat) (h : n ∉ c.active) : ((c.take n).ret n).active = c.active := by
  simp [Ctl.take, Ctl.ret, Finset.erase_insert h]

theorem ret_en (c : Ctl) (n : Nat) : (c.ret n).en = c.en := rfl
theorem ret_pend (c : Ctl) (n : Nat) : (c.ret n).pend = c.pend := rfl

/-- **Taken from Thread mode, the execution priority during the handler
is that of the one active exception.** -/
theorem exec_take_thread (group : Nat → Nat) (c : Ctl) (n : Nat) (h : c.active = ∅)
    (basepri : Nat) (primask : Bool) :
    (c.take n).exec group basepri primask = Nv.execPrio {group n} basepri primask := by
  simp [Ctl.exec, Ctl.take, h]

/-- With nothing active the execution priority is Thread mode's. -/
theorem exec_thread (group : Nat → Nat) (c : Ctl) (h : c.active = ∅) (basepri : Nat)
    (primask : Bool) : c.exec group basepri primask = Nv.execPrio ∅ basepri primask := by
  simp [Ctl.exec, h]

/-- **An exception the controller selects is not an active one**: its
group priority is strictly more urgent than the execution priority, which
is at most every active exception's. -/
theorem take_selected_ne (group : Nat → Nat) (c : Ctl) (pending : Nat → Prop) (basepri : Nat)
    (primask : Bool) (v : Nat)
    (hsel : Nv.nvicSelects pending group (c.exec group basepri primask) v) : v ∉ c.active := by
  intro hv
  have h1 : c.exec group basepri primask ≤ group v :=
    execPrio_le_active (Finset.mem_image_of_mem group hv) basepri primask
  have h2 : group v < c.exec group basepri primask := hsel.2.1
  omega

/-! ## The return's checks read the set -/

/-- **After an entry from Thread mode the returning exception is active
and the only one.** -/
theorem retIn_single (c : Ctl) (n : Nat) (nb : Bool) (h : c.active = ∅) :
    ((c.take n).retIn n nb).active = true ∧ ((c.take n).retIn n nb).nested = 1 := by
  simp [Ctl.retIn, Ctl.take, h]

/-- **After a nested entry two exceptions are active.** -/
theorem retIn_nested (c : Ctl) (n v : Nat) (nb : Bool) (h : c.active = ∅) (hv : v ≠ n) :
    (((c.take n).take v).retIn v nb).active = true ∧
    (((c.take n).take v).retIn v nb).nested = 2 := by
  simp [Ctl.retIn, Ctl.take, h, Finset.card_insert_of_notMem, hv]

/-- The nested return to Handler mode is from an active exception, and
after it the stub's exception alone is active. -/
theorem retIn_nested_active (c : Ctl) (n v : Nat) (nb : Bool) (h : c.active = ∅) (hv : v ≠ n) :
    (((c.take n).take v).retIn v nb).active = true ∧
    (((c.take n).take v).ret v).active = {n} := by
  refine ⟨(retIn_nested c n v nb h hv).1, ?_⟩
  rw [ret_take _ _ (by simp [Ctl.take, h, hv])]
  simp [Ctl.take, h]

/-- **The round trip of a Job passes the checks with the set's own
count**: `Arm.thread_return_checked` for the exception taken from Thread
mode. -/
theorem single_thread_return_checked (c : Ctl) (n : Nat) (nb : Bool) (h : c.active = ∅)
    {stk : Bool} {a d : Arm.St}
    (hpc : a.pc.toNat % 16 = 9 ∨ a.pc.toNat % 16 = 13) (hr : Arm.excReturnThread stk a = some d)
    (hip : d.ipsr.toNat % 512 = 0) :
    Arm.excReturnChecked ((c.take n).retIn n nb) stk a = .to d :=
  Arm.thread_return_checked hpc hr (retIn_single c n nb h).1 (retIn_single c n nb h).2 hip

/-- **A return to Thread mode from a nested entry raises INVPC** (the
UsageFault of 5.8a, with CCR.NONBASETHRDENA clear): two exceptions are
active. -/
theorem nested_thread_return_invpc (c : Ctl) (n v : Nat) (h : c.active = ∅) (hv : v ≠ n)
    (stk : Bool) (a : Arm.St) (hpc : a.pc.toNat % 16 = 9 ∨ a.pc.toNat % 16 = 13) :
    Arm.excReturnChecked (((c.take n).take v).retIn v false) stk a = .invpc :=
  Arm.thread_return_nested_invpc _ stk a hpc
    (by rw [(retIn_nested c n v false h hv).2]; decide) rfl

/-! ## The hardware's exception entry as the controller's -/

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

/-- The exception entry of `n` on the hardware (HW-05): BASEPRI is as it
was, and the pending and enable bits read after it are the controller's
`take` of those read before, but for pending bits a peripheral set
meanwhile. -/
def TakeCtl (hv : A → HV) (pv : A → PV) (n : Nat) (hw hw1 : A) : Prop :=
  (hv hw1).basepri = (hv hw).basepri ∧
  ∃ c : Ctl, c.pend = (pv hw).pend ∧ c.en = (pv hw).en ∧
    (pv hw1).en = (c.take n).en ∧
    ∀ m, (c.take n).pend m = true → (pv hw1).pend m = true

/-- **The controller's entry gives `TakeHw`.** -/
theorem takectl_takehw {D : Nat → Prop} {n : Nat} {hw hw1 : A} (h : TakeCtl hv pv n hw hw1) :
    TakeHw hv pv D n hw hw1 := by
  obtain ⟨hb, c, hp, he, he1, hp1⟩ := h
  refine ⟨hb, fun m _ => ⟨fun hmn hm => ?_, fun hm => ?_⟩⟩
  · apply hp1
    rw [take_pend c n m hmn, hp]
    exact hm
  · rw [he1, take_en, he]
    exact hm

/-- **The controller's entry sets no enable bit.** -/
theorem takectl_en {n : Nat} {hw hw1 : A} (h : TakeCtl hv pv n hw hw1) :
    (pv hw1).en = (pv hw).en := by
  obtain ⟨_, c, _, he, he1, _⟩ := h
  rw [he1, take_en, he]

/-- One step of the machine with the window, as `MStepS`
(`Sched/NvicSelect.lean`), with a nested entry stated on the controller:
the hardware's exception entry is `TakeCtl`, and the exception taken is
the one the controller selects against the execution priority with the
stub's exception `n` the only active one (it was taken from Thread mode,
where none is). -/
inductive MStepC (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) :
    MSL NT NR NP NL NS NE A → MSL NT NR NP NL NS NE A → Prop
  | plain (σ σ' : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (h : MStep ki ai ti tables hv pv group σ σ') :
      MStepC ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨σ', none, a'⟩
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hdv : DV ti tables n) (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1) :
      MStepC ki ai ti tables hv pv group ⟨σ, none, a⟩ ⟨{ σ with hw := hw1 }, some n, a'⟩
  | wnest (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A)
      (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeCtl hv pv (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0)
      (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (c : Ctl) (hc : c.active = ∅) (primask : Bool)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group
        ((c.take n).exec group (hv σ.hw).basepri primask) (vecOf ipsr).val) :
      MStepC ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, some n, st'⟩
  | wcore (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core ki ai ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a')) :
      MStepC ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', hw', safe⟩, none, a'⟩
  -- 2026-12-03: the entry's observation of the time base (`observe_core`),
  -- taken by the shell of an entry inside the window before its core.
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (hs : σ.safe = false) (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core ki ai σ.b σ.hw = ok b') :
      MStepC ki ai ti tables hv pv group ⟨σ, some n, a⟩ ⟨⟨b', σ.hw, false⟩, some n, a⟩

/-- The states an execution of that machine reaches from `σ1`. -/
inductive ExecC (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Prop
  | first (a : arch.cm4.plan.ArchState) : ExecC ki ai ti tables hv pv group σ1 ⟨σ1, none, a⟩
  | step (τ τ' : MSL NT NR NP NL NS NE A) (h : ExecC ki ai ti tables hv pv group σ1 τ)
      (hs : MStepC ki ai ti tables hv pv group τ τ') : ExecC ki ai ti tables hv pv group σ1 τ'

/-- **Every execution with nested entries taken by the controller with
its active set is one of `Sched/NvicSelect.lean`'s machine.** -/
theorem execc_execs {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
    (h : ExecC ki ai ti tables hv pv group σ1 τ) : ExecS ki ai ti tables hv pv group σ1 τ := by
  induction h with
  | first a => exact .first a
  | step τ τ' _ hs ih =>
    cases hs with
    | plain σ σ' a a' hm => exact .step _ _ ih (.plain σ σ' a a' hm)
    | wtake σ a a' hsf n hn0 hsel hdv hw1 ht =>
      exact .step _ _ ih (.wtake σ a a' hsf n hn0 hsel hdv hw1 ht)
    | wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw' ht hm0 her he c hc primask
        hsel =>
      rw [exec_take_thread group c n hc] at hsel
      exact .step _ _ ih (.wnest σ n a hsf hw1 st2 ipsr psp control er plan safe b' hw'
        (takectl_takehw ht) hm0 her he (fun m _ hm => by rw [takectl_en ht] at hm; exact hm)
        {group n} primask (Finset.mem_singleton_self _) hsel)
    | wobs σ n a hsf b' he => exact .step _ _ ih (.wobs σ n a hsf b' he)
    | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      exact .step _ _ ih (.wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip
        her he)

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution of the machine with the
window, the deferred entries charged, nested entries taken by the
controller with its set of active exceptions.** `property18_window_selected`
for `MStepC`: of a nested entry nothing is assumed about the enable bits
or the active exceptions beyond the controller's transcribed entry. -/
theorem property18_window_controller [HSpec ai hv] [PSpec ai pv] {I : KSt NT NR NP NL NS NE → Prop}
    (hb : IsBoundT ki) {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
    (tasks : alloc.vec.Vec TaskIn) (sites : alloc.vec.Vec Site) (p : rsk_analyzer.terms.Params)
    (any_fpu : Bool) (windows : alloc.vec.Vec Window)
    (ds : alloc.vec.Vec rsk_analyzer.terms.Derived) (vs : alloc.vec.Vec Verdict)
    (tss : alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf)) (quiet : alloc.vec.Vec Bool)
    (L : Nat → Nat → Nat)
    (hall : rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows
      = ok (some (ds, vs, tss, quiet)))
    (hlen : tasks.val.length = NT.val) (hNT : NT.val ≤ 256)
    (hsok : ∀ s ∈ sites.val, s.task.val < tasks.val.length)
    (hwl : windows.val.length = tasks.val.length)
    (hprio : ∀ k t, tasks.val[k]? = some t →
      0 < t.priority.val ∧ prio σ1.b.cfg k = t.priority.val)
    (hbud : ∀ t ∈ tasks.val, 0 < t.budget.val)
    (hDT : ∀ w ∈ windows.val, w.deadline.val ≤ w.period.val)
    (hKd : p.dispatch.val ≤ p.l_kernel.val)
    (hL : ∀ i ti k r, tasks.val[i]? = some ti → k < NT.val → prio σ1.b.cfg k < prio σ1.b.cfg i →
      prio σ1.b.cfg i ≤ ceil σ1.b.cfg r →
      L k r = 0 ∨
      ∃ (j : Nat) (s : Site) (l : TaskIn), sites.val[j]? = some s
        ∧ tasks.val[s.task.val]? = some l
        ∧ l.priority.val < ti.priority.val ∧ ti.priority.val ≤ s.ceiling.val
        ∧ L k r ≤ candidateOf ti l s p)
    (i : Nat) (v : Verdict) (hvd : vs.val[i]? = some v) (hsched : v.schedulable = true)
    (hl : Nv.LevelsOk σ1.b.cfg) (hvec : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (F : FollowsHw I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L))
    (FD : FollowsDefer I (fun _ _ => True) σ1.b.cfg (runParams NT.val tasks.val sites.val p windows.val L)
      (hkSrc NT.val))
    (hI : I (KSt.boot σ1.b.kernel))
    (h : ExecC ki ai ti tables hv pv group σ1 τ) :
    ∃ x : KSt NT NR NP NL NS NE, x.k = τ.σ.b.kernel ∧ I x ∧
      (0 < x.pend i + x.run i → ∃ a, x.jl i = some a ∧ x.now < a + v.r.val) :=
  property18_window_selected hb tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt h1 hi1 F FD hI (execc_execs h)

end P18
