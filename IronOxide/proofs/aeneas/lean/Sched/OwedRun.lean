import Sched.OwedCount
open Aeneas Aeneas.Std Result

/-!
# The count of stub entries over an owed unwind (2026-12-15)

R29.3 charges one Δ_dispatch with each Δ_hm for the entry of a dispatch
stub that a Health_Monitor response owes an unwind, "one such entry for
each stub window in which a response ended the executing Job". Here the
count is made on the pending-bit machine with the entry window.

- `OExec`: an execution of that machine (`MStepL`, `Sched/NvicLate.lean`)
  with three counts: the entries inside a window that ended a Job, the
  stub entries over an owed unwind, the dispatches.
- `oexec_ledger`, with `owed_le_responses`: the stub entries over an owed
  unwind are at most the entries inside a window that ended a Job. No Job
  executes while a stub waits, so a response ended it; several Jobs ended
  in one window cost one entry.
- `owed_le_jobs`: while no Job is dispatched they are also at most the
  Jobs in progress at the start, each having taken one Job off the stack.
- `jr_oexec`: every joint run of `Sched/NvicStaleRun.lean` (`JR`) is such
  an execution.

What this does not say: that at most one such entry falls on one Release.
It is not so bounded: a second needs a second response in the next
window, which nothing here excludes. A stub whose own core finds a stack
violation also ends a Job and pends its vector again; that entry owes
nothing to a later one (`pending_unwind` is not used) and is not counted.
The count per Release, joined to the run's, is in `Sched/OwedJoin.lean`.
Handwritten; no `sorry`.
-/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}
variable {tables : T} {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat}

theorem IsBoundT.isBound (hb : IsBoundT ki) : IsBound ki where
  start := hb.start
  job_info := hb.job_info
  depth := hb.depth
  dispatch := hb.dispatch
  job_return := hb.job_return
  svc_lock := hb.svc_lock
  svc_unlock := hb.svc_unlock
  settle := hb.settle
  intake := hb.intake
  timer_event := hb.timer_event
  fault := hb.fault
  take_reinit := hb.take_reinit
  take_stop_dma := hb.take_stop_dma
  record_event := hb.record_event
  fault_of := hb.fault_of
  top := hb.top
  boot_failed := hb.boot_failed
  boot_info := hb.boot_info

/-- Jobs in progress at a machine state. -/
def MSL.dep (τ : MSL NT NR NP NL NS NE A) : Nat := τ.σ.b.kernel.sched.depth.val

/-- 1 where the record owes an unwind. -/
def owes (a : arch.cm4.plan.ArchState) : Nat := if a.pending_unwind = 0#u32 then 0 else 1

/-- 1 for an entry inside a window that ended a Job: no Job executes while
a stub waits, so a Health_Monitor response ended it. -/
def endedIn (τ τ' : MSL NT NR NP NL NS NE A) : Nat :=
  if τ.w ≠ none ∧ τ'.w ≠ none ∧ τ'.dep < τ.dep then 1 else 0

/-- 1 for the core of a stub over an owed unwind. -/
def owedAt (τ τ' : MSL NT NR NP NL NS NE A) : Nat :=
  if τ.w ≠ none ∧ τ'.w = none ∧ τ.ast.pending_unwind ≠ 0#u32 then 1 else 0

/-- 1 for a step that put a Job on the stack. -/
def dispAt (τ τ' : MSL NT NR NP NL NS NE A) : Nat := if τ.dep < τ'.dep then 1 else 0

/-- **An execution of the machine with the entry window, with three
counts**: `r`, the entries inside a window that ended a Job; `o`, the stub
entries over an owed unwind; `d`, the dispatches. `hrec`: outside a window
no step makes an unwind owed (the record is free in `MStepL`; on the joint
run `JR`, which passes the record from core to core, this is proven:
`jr_oexec`). -/
inductive OExec (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (τ0 : MSL NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Nat → Nat → Nat → Prop
  | first : OExec ki ai ti tables hv pv group τ0 τ0 0 0 0
  | step (τ τ' : MSL NT NR NP NL NS NE A) (r o d : Nat)
      (h : OExec ki ai ti tables hv pv group τ0 τ r o d)
      (hs : MStepL ki ai ti tables hv pv group τ τ')
      (hrec : τ.w = none → owes τ'.ast ≤ owes τ.ast) :
      OExec ki ai ti tables hv pv group τ0 τ' (r + endedIn τ τ') (o + owedAt τ τ')
        (d + dispAt τ τ')

theorem owes_le (a : arch.cm4.plan.ArchState) : owes a ≤ 1 := by
  unfold owes; split <;> omega

theorem owes_eq {a a' : arch.cm4.plan.ArchState} (h : a'.pending_unwind = a.pending_unwind) :
    owes a' = owes a := by unfold owes; rw [h]

theorem dispAt_ge {τ τ' : MSL NT NR NP NL NS NE A} (h : τ'.dep ≤ τ.dep + 1) :
    τ'.dep ≤ τ.dep + dispAt τ τ' := by
  unfold dispAt
  by_cases e : τ.dep < τ'.dep
  · rw [if_pos e]; exact h
  · rw [if_neg e]; omega

theorem owedAt_out {τ τ' : MSL NT NR NP NL NS NE A} (h : τ.w = none) : owedAt τ τ' = 0 := by
  unfold owedAt; rw [if_neg (fun e => e.1 h)]

theorem owedAt_in {τ τ' : MSL NT NR NP NL NS NE A} (h : τ'.w ≠ none) : owedAt τ τ' = 0 := by
  unfold owedAt; rw [if_neg (fun e => h e.2.1)]

theorem owedAt_core {τ τ' : MSL NT NR NP NL NS NE A} (h : τ.w ≠ none) (h' : τ'.w = none) :
    owedAt τ τ' = owes τ.ast := by
  unfold owedAt owes
  by_cases e : τ.ast.pending_unwind = 0#u32
  · rw [if_neg (fun c => c.2.2 e), if_pos e]
  · rw [if_pos ⟨h, h', e⟩, if_neg e]

theorem endedIn_lt {τ τ' : MSL NT NR NP NL NS NE A} (h : τ.w ≠ none) (h' : τ'.w ≠ none)
    (hd : τ'.dep < τ.dep) : endedIn τ τ' = 1 := by
  unfold endedIn; rw [if_pos ⟨h, h', hd⟩]

theorem owes_zero {a : arch.cm4.plan.ArchState} (h : a.pending_unwind = 0#u32) : owes a = 0 := by
  unfold owes; rw [if_pos h]

/-- A step of the machine outside a window puts at most one Job on the
stack. -/
theorem mstep_dep (hb : IsBoundT ki) {σ σ' : MS NT NR NP NL NS NE A}
    (h : MStep ki ai ti tables hv pv group σ σ') (hok : okB σ.b) :
    okB σ'.b ∧ (kvB σ'.b).depth ≤ (kvB σ.b).depth + 1 := by
  have := bound_kspec hb.isBound
  have kr : ∀ {b' : arch.bound.Bound NT NR NP NL NS NE}, KR kvB okB b' σ.b →
      okB b' ∧ (kvB b').depth ≤ (kvB σ.b).depth + 1 := fun h => by
    obtain ⟨h1, h2⟩ := h hok
    have := h2.1
    exact ⟨h1, by omega⟩
  cases h with
  | env hw1 hs he => exact ⟨hok, Nat.le_succ _⟩
  | irq hs n hn0 hsel hw1 ht state st' ipsr psp control er plan safe b' hw' hip her he =>
    obtain ⟨h1, h2, _⟩ := irq_depth (kv := kvB) hok he
    exact ⟨h1, h2⟩
  | svc hs hq state st' frame frame' number r safe b' hw' he => exact kr (svc_core_kr he)
  | fault hs state st' kind ink r safe b' hw' he => exact kr (fault_core_kr he)
  | epi hs state st' n plan safe b' hw' he => exact kr (en_kr (by decide) (epilogue_core_sh ki ai ti he))
  | obs hs b' he =>
    obtain ⟨now, _, ho⟩ := observe_core_k hb.observe he
    refine ⟨bobserve_okb ho hok, ?_⟩
    obtain ⟨_, _, _, n1, _, _, hk⟩ := bobserve_k ho
    show b'.kernel.sched.depth.val ≤ _
    rw [observe_sched hk]
    exact Nat.le_succ _

/-- **The ledger of the owed unwinds.** Along an execution, the stub
entries over an owed unwind, with the one still owed, are at most the
entries inside a window that ended a Job (and the one owed at the first
state); and together with the Jobs in progress at most those in progress
at the first state and the dispatches since. -/
theorem oexec_ledger (hb : IsBoundT ki) {τ0 τ : MSL NT NR NP NL NS NE A} {r o d : Nat}
    (hok : okB τ0.σ.b) (hw0 : τ0.w = none)
    (h : OExec ki ai ti tables hv pv group τ0 τ r o d) :
    okB τ.σ.b ∧ (∀ n, τ.w = some n → DV ti tables n) ∧
    o + owes τ.ast ≤ r + owes τ0.ast ∧
    o + owes τ.ast + τ.dep ≤ τ0.dep + d + owes τ0.ast := by
  have := bound_kspec hb.isBound
  induction h with
  | first =>
    refine ⟨hok, ?_, by omega, by omega⟩
    intro n hn
    rw [hw0] at hn; cases hn
  | step τ τ' r o d _ hs hrec ih =>
    obtain ⟨ho, hdv, h1, h2⟩ := ih
    -- enough: the step's balance of the owed unwinds, and the depth's
    suffices hq : okB τ'.σ.b ∧ (∀ n, τ'.w = some n → DV ti tables n) ∧
        owedAt τ τ' + owes τ'.ast ≤ owes τ.ast + endedIn τ τ' ∧
        owedAt τ τ' + owes τ'.ast + τ'.dep ≤ owes τ.ast + τ.dep + dispAt τ τ' by
      obtain ⟨q1, q2, q3, q4⟩ := hq
      exact ⟨q1, q2, by omega, by omega⟩
    cases hs with
    | plain σ σ' a a' hm =>
      obtain ⟨ho', hd⟩ := mstep_dep hb hm ho
      have hr := hrec rfl
      have h3 := dispAt_ge (τ := ⟨σ, none, a⟩) (τ' := ⟨σ', none, a'⟩) hd
      rw [owedAt_out rfl]
      exact ⟨ho', (fun n hn => by cases hn), by omega, by omega⟩
    | wtake σ a a' hsf n hn0 hsel hdv' hw1 ht =>
      have hr := hrec rfl
      rw [owedAt_out rfl]
      refine ⟨ho, (fun n' hn => by cases hn; exact hdv'), by omega, ?_⟩
      show 0 + owes a' + σ.b.kernel.sched.depth.val ≤ owes a + σ.b.kernel.sched.depth.val + _
      dsimp only at hr
      omega
    | wnest σ n a hsf hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he =>
      obtain ⟨ho', _, hd⟩ := irq_depth (kv := kvB) ho he
      have hd := hd her
      have hd' : (⟨⟨b', hw', safe⟩, some n, st'⟩ : MSL NT NR NP NL NS NE A).dep
          ≤ (⟨σ, some n, a⟩ : MSL NT NR NP NL NS NE A).dep := hd
      rw [owedAt_in (by simp)]
      refine ⟨ho', hdv, ?_⟩
      rcases irq_nested_owes (kv := kvB) (okK := okB) her he with e | ⟨e, hlt⟩
      · have := owes_eq e
        dsimp only
        constructor <;> omega
      · have h4 := owes_le st'
        have h5 := owes_zero e
        have hlt' : (⟨⟨b', hw', safe⟩, some n, st'⟩ : MSL NT NR NP NL NS NE A).dep
          < (⟨σ, some n, a⟩ : MSL NT NR NP NL NS NE A).dep := hlt
        rw [endedIn_lt (by simp) (by simp) hlt']
        dsimp only
        constructor <;> omega
    | wcore σ n a a' hsf hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
      obtain ⟨m, t, hmn, hbnd⟩ := hdv n rfl
      have hmv : vecOf ipsr = m := by scalar_tac
      have hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) := by
        rw [hmv]; exact hbnd
      obtain ⟨ho', hd, _⟩ := irq_depth (kv := kvB) ho he
      have h3 := dispAt_ge (τ := ⟨σ, some n, a⟩) (τ' := ⟨⟨b', hw', safe⟩, none, a'⟩) hd
      rw [owedAt_core (by simp) rfl]
      refine ⟨ho', (fun n' hn => by cases hn), ?_⟩
      by_cases hpu : a.pending_unwind = 0#u32
      · have e1 := owes_zero (irq_thread_none her hpu he)
        dsimp only
        constructor <;> omega
      · have e1 := owes_zero (irq_thread_owed her hpu hbt he).2.1
        dsimp only
        constructor <;> omega
    | wobs σ n a hsf b' he =>
      obtain ⟨now, _, hob⟩ := observe_core_k hb.observe he
      obtain ⟨_, _, _, n1, _, _, hk⟩ := bobserve_k hob
      have hds : b'.kernel.sched = σ.b.kernel.sched := observe_sched hk
      have hd : (⟨⟨b', σ.hw, false⟩, some n, a⟩ : MSL NT NR NP NL NS NE A).dep
          = (⟨σ, some n, a⟩ : MSL NT NR NP NL NS NE A).dep := by unfold MSL.dep; rw [hds]
      rw [owedAt_in (by simp)]
      refine ⟨bobserve_okb hob ho, hdv, ?_⟩
      dsimp only
      constructor <;> omega
    | wenv σ n a hsf hw1 hev =>
      have hd : (⟨{ σ with hw := hw1 }, some n, a⟩ : MSL NT NR NP NL NS NE A).dep
          = (⟨σ, some n, a⟩ : MSL NT NR NP NL NS NE A).dep := rfl
      rw [owedAt_in (by simp)]
      refine ⟨ho, hdv, ?_⟩
      dsimp only
      constructor <;> omega

/-- **The joint run counted**: every execution beside which the stale
stub's run goes (`JR`) is a counted execution, from its first state with a
record in which no vector is deferred. -/
theorem jr_oexec {P : Params} {q0 : Nat} {σ1 : MS NT NR NP NL NS NE A}
    {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE}
    (h : JR ki ai ti tables hv pv vector group P q0 σ1 τ y) :
    ∃ (a0 : arch.cm4.plan.ArchState) (r o d : Nat), (∀ v, ¬ Dfd a0 v) ∧
      OExec ki ai ti tables hv pv group ⟨σ1, none, a0⟩ τ r o d := by
  have fr : ∀ {s s' : arch.cm4.plan.ArchState}, Frame s' s → owes s' ≤ owes s :=
    fun h => Nat.le_of_eq (owes_eq h.2.2)
  have nn : ∀ {s s' : arch.cm4.plan.ArchState},
      (s.pending_unwind = 0#u32 → s'.pending_unwind = 0#u32) → owes s' ≤ owes s := by
    intro s s' h
    by_cases e : s.pending_unwind = 0#u32
    · rw [owes_zero (h e)]; exact Nat.zero_le _
    · have := owes_le s'
      unfold owes at this ⊢
      rw [if_neg e]; exact this
  induction h with
  | first a ha => exact ⟨a, 0, 0, 0, ha, .first⟩
  | thr σ a a' y y' _ hs hq hseg hk haa ih => subst haa; exact ih
  | env σ a a' y _ hs hw1 he hfr haa ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.plain _ _ _ _ (.env σ hw1 hs he)) (fun _ => Nat.le_refl _)⟩
  | svc σ a a' y y' _ hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa hsa'
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.plain _ _ _ _ (.svc σ hs hq _ _ _ _ _ _ _ _ _ he)) (fun _ => fr (svc_core_frame he))⟩
  | fault σ a a' y y' _ hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa hsa'
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.plain _ _ _ _ (.fault σ hs _ _ _ _ _ _ _ _ he)) (fun _ => fr (fault_core_frame he))⟩
  | epi σ a a' y y' _ hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    subst hsa hsa'
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.plain _ _ _ _ (.epi σ hs _ _ _ _ _ _ _ he)) (fun _ => nn (fun e => epilogue_core_none e he))⟩
  | obs σ a a' y y' _ hs b' he hseg hk haa ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.plain _ _ _ _ (.obs σ hs b' he)) (fun _ => Nat.le_refl _)⟩
  | irq σ a a' y y' _ hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw' hip
      her he hpt hsa hsa' hseg hk ih =>
    subst hsa hsa'
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.plain _ _ _ _ (.irq σ hs n hn0 hsel hw1 ht _ _ _ _ _ _ _ _ _ _ hip her he))
      (fun _ => nn (fun e => irq_thread_none her e he))⟩
  | wtake σ a a' y y1 _ hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks ih =>
    subst haa
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.wtake σ _ _ hs n hn0 hsel ⟨m, t, hmn, hbnd⟩ hw1 ht) (fun _ => Nat.le_refl _)⟩
  | wnest σ n a y y' _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt hne
      hseg hk ih =>
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.wnest σ n a hs hw1 _ _ _ _ _ _ _ _ _ ht hm0 her he) (fun e => by cases e)⟩
  | wdefer σ n a y y1 _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he =>
    rename_i ih
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.wnest σ n a hs hw1 _ _ _ _ _ _ _ _ _ ht hm0 her he) (fun e => by cases e)⟩
  | wobs σ n a y y' _ hs b' he hseg hk ih =>
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wobs σ n a hs b' he) (fun e => by cases e)⟩
  | wenv σ n a y _ hs hw1 hev hfr hne ih =>
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx (.wenv σ n a hs hw1 hev) (fun e => by cases e)⟩
  | wcoreD σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
  | wcoreS σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
  | wcoreR σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
  | wcoreP σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
  | wcoreQ σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
  | wcoreQ2 σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he =>
    rename_i ih
    obtain ⟨a0, r, o, d, ha, hx⟩ := ih
    exact ⟨a0, _, _, _, ha, .step _ _ _ _ _ hx
      (.wcore σ n _ _ hs hw1 _ _ _ _ _ _ _ _ hev hip her he) (fun e => by cases e)⟩

/-- **Each stub entry over an owed unwind has its response**: along a joint
run that starts with nothing owed there are at most as many of them as
entries inside a window whose response ended a Job. -/
theorem owed_le_responses (hb : IsBoundT ki) {τ0 τ : MSL NT NR NP NL NS NE A} {r o d : Nat}
    (hok : okB τ0.σ.b) (hw0 : τ0.w = none) (h0 : τ0.ast.pending_unwind = 0#u32)
    (h : OExec ki ai ti tables hv pv group τ0 τ r o d) : o ≤ r := by
  obtain ⟨_, _, h1, _⟩ := oexec_ledger hb hok hw0 h
  rw [owes_zero h0] at h1
  omega

/-- **The bound by the Jobs in progress**: while no Job is dispatched, the
stub entries over an owed unwind are at most the Jobs in progress at the
start: each took one. -/
theorem owed_le_jobs (hb : IsBoundT ki) {τ0 τ : MSL NT NR NP NL NS NE A} {r o : Nat}
    (hok : okB τ0.σ.b) (hw0 : τ0.w = none) (h0 : τ0.ast.pending_unwind = 0#u32)
    (h : OExec ki ai ti tables hv pv group τ0 τ r o 0) : o + τ.dep ≤ τ0.dep := by
  obtain ⟨_, _, _, h2⟩ := oexec_ledger hb hok hw0 h
  rw [owes_zero h0] at h2
  omega

end P18
