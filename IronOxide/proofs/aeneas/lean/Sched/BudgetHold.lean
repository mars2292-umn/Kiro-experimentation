import Sched.CmpCores
import Sched.NvicStaleRun
import Sched.EntryShells
import Sched.SvcShell
open Aeneas Aeneas.Std Result

/-! # No Budget event of its own ahead of an owed dispatch (2026-12-16)

The runs of `Sched/StaleK.lean` and `Sched/NvicStaleRun.lean` admit one
Budget event of the executing Job ahead of an owed dispatch (`bev`), and
that there is at most one was an assumption. The Kernel now has a last step
of every entry (`entry::hold_core`, `Sched/HoldCore.lean`): while a dispatch
vector waits that the controller takes first, and inside a stub's window,
the time base's compare is not armed for the executing Job's Budget event.
This file draws the consequence for an execution of the machine.

**The joint run with the last step (`JRB`).** The joint run of
`Sched/NvicStaleRun.lean`, constructor by constructor, with

- the last step of each entry as a step of its own (`hold`): after an
  entry's core nothing but the hardware's changes comes before it;
- **no Budget event ahead of an owed vector** (`SegN`: `Seg` without
  `ExtStep.bev`);
- in a timer entry, a Budget event with an entry of its own admitted not
  only where no owed vector can be taken (`GHeld`, as before) but wherever
  it is one (`GOwn`): the state of the entry's start, the event due and no
  other armed slot due at the reading `nw` of the entry;
- the time base (HW-12) in two premises: nothing but the Kernel's actions
  writes the compare (`hcv`), and a timer entry that finds the executing
  Job's Budget event due while a dispatch waits is taken when the counter
  has reached the compare (`hdue`). The second is for that case only,
  because there the last write was a `RearmCompare` or `CancelCompare` of
  the last step, which drop a latched match, or the Budget event is not the
  earliest event.

**Proven.**

- `jrb_jr`: **every `JRB` is a `JR`**, and one without a `bev` step: the
  guard `GHeld` of a Budget event with an entry of its own follows
  (`gtmr_held`): an owed vector that can be taken waits, so the compare is
  off or at or after another armed event, which is due with it.
- `property18B_machine`: Property 18 at every state of such a run. **That
  at most one Budget event is served ahead of an owed dispatch is not
  assumed.**
- `jrb_covered`: what the last step does not lose. Where no stub waits and
  no dispatch vector waits that the controller takes first, so wherever
  Thread mode executes, **the compare is armed for the earliest armed
  event**, the Budget event of the executing Job included.
- `irq_shell_parts`, `epilogue_shell_parts`, `fault_shell_parts`,
  `svc_shell_parts`, `svc_check_shell_parts`: each shell is the
  observation, the core and the last step, as `JRB` takes them.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## Segments without `bev` -/

/-- `Seg` with no transition beside those of the Kernel's functions but the
arrival of a Job and the dispatch a Job sets aside (`ExtStep.sav`). -/
inductive SegN (cfg : logic.Config NT NR NP) (P : Params) (want : Nat → Bool)
    (G : KNSt NT NR NP NL NS NE → Prop) :
    KNSt NT NR NP NL NS NE → KNSt NT NR NP NL NS NE → Prop
  | refl (y : KNSt NT NR NP NL NS NE) : SegN cfg P want G y y
  | k (y : KNSt NT NR NP NL NS NE) (x x' : KSt NT NR NP NL NS NE) (l : Option Nat)
      (owe bud rep : Nat → Bool) (h : SegN cfg P want G y ⟨x, l, owe, bud, rep⟩)
      (hs : KStep cfg P x x')
      (hdp : x'.k.sched.depth.val ≤ x.k.sched.depth.val)
      (hlk : l ≠ none → x'.k.sched.lock_len.val ≤ x.k.sched.lock_len.val)
      (hj : KJob cfg P x x' → G ⟨x, l, owe, bud, rep⟩) :
      SegN cfg P want G y ⟨x', l, oweK owe want x.k.sched x'.k.sched,
        oweK bud want x.k.sched x'.k.sched, oweK rep want x.k.sched x'.k.sched⟩
  | arr (y : KNSt NT NR NP NL NS NE) (x : KSt NT NR NP NL NS NE) (l : Option Nat)
      (owe bud rep : Nat → Bool) (h : SegN cfg P want G y ⟨x, l, owe, bud, rep⟩) (t : Nat)
      (ht : t < NT.val) (hsp : ∀ r, x.jl t = some r → r + P.T t ≤ x.now) :
      SegN cfg P want G y ⟨{ x with
        jl := Function.update x.jl t (some x.now),
        jwait := Function.update x.jwait t true }, l, owe, bud, rep⟩
  | sav (y : KNSt NT NR NP NL NS NE) (x : KSt NT NR NP NL NS NE)
      (owe bud rep : Nat → Bool) (h : SegN cfg P want G y ⟨x, none, owe, bud, rep⟩) (t : Nat)
      (ht : t < NT.val) (hot : owe t = true) (hjob : job x.k.sched t = 1)
      (hrun : P.Kd < x.run t) :
      SegN cfg P want G y ⟨{ x with run := Function.update x.run t (x.run t - P.Kd) }, none,
        owe, bud, Function.update rep t true⟩

/-- A segment without `bev` is a segment, its guard weakened. -/
theorem SegN.seg {cfg : logic.Config NT NR NP} {P : Params} {want : Nat → Bool}
    {G G' : KNSt NT NR NP NL NS NE → Prop} (hG : ∀ z, G z → G' z)
    {y y' : KNSt NT NR NP NL NS NE} (h : SegN cfg P want G y y') : Seg cfg P want G' y y' := by
  induction h with
  | refl => exact .refl _
  | k x x' l owe bud rep _ hs hdp hlk hj ih =>
    exact .k _ x x' l owe bud rep ih hs hdp hlk (fun h => hG _ (hj h))
  | arr x l owe bud rep _ t ht hsp ih =>
    exact .ext _ _ _ ih (.arr x l owe bud rep t ht hsp)
  | sav x owe bud rep _ t ht hot hjob hrun ih =>
    exact .ext _ _ _ ih (.sav x owe bud rep t ht hot hjob hrun)

/-! ## A Budget event with an entry of its own -/

/-- The Budget event of the Job on top of the stack is armed and due at the
reading `nw`. -/
def TopDue (k : logic.kernel.Kernel NT NR NP NL NS NE) (cfg : logic.Config NT NR NP) (nw : Nat) :
    Prop :=
  topBudgetArmed k cfg ∧ (k.slots.slots.val[topSlot k cfg]!).«at».val ≤ nw

/-- **The Budget event has the timer entry of its own**: the run stands at
the state the entry starts from (`b`, with the owed vectors `owe0`) as far
as the scheduler, the owed vectors and the time slots go; the event is due
at the entry's reading `nw`, and no other armed slot is. (Where another
slot is due at that reading the entry serves both, and the Budget event is
`KStep.bserved`.) -/
def GOwn (cfg : logic.Config NT NR NP) (b : arch.bound.Bound NT NR NP NL NS NE)
    (owe0 : Nat → Bool) (nw : Nat) : KNSt NT NR NP NL NS NE → Prop :=
  fun z => z.x.k.sched = b.kernel.sched ∧ z.owe = owe0 ∧ z.x.k.slots = b.kernel.slots ∧
    TopDue z.x.k cfg nw ∧ ∀ j a, OtherAt z.x.k cfg j a → nw < a

/-- What admits a Job's transition inside an interrupt entry that is not a
dispatch stub's: no owed vector can be taken, or the entry is the timer's
and the transition a Budget event with the entry of its own. -/
def GTmr {T : Type} (ti : arch.cm4.entry.Tables T) (tables : T) (cfg : logic.Config NT NR NP)
    (ipsr : U32) (b : arch.bound.Bound NT NR NP NL NS NE) (owe0 : Nat → Bool) (nw : Nat) :
    KNSt NT NR NP NL NS NE → Prop :=
  fun z => GHeld cfg z ∨
    (ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel ∧ GOwn cfg b owe0 nw z)

/-- `irq_entry_shell`'s argument `rearm` of the last step: the entry of a
dispatch vector that dispatched nothing. -/
def Rearms {T : Type} (ti : arch.cm4.entry.Tables T) (tables : T) (ipsr : U32)
    (plan : arch.cm4.entry.DispatchPlan) : Prop :=
  plan.psp = 0#u32 ∧
    ∃ t, ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t)

variable {A T : Type} {ti : arch.cm4.entry.Tables T} {tables : T}
  {hv : A → HV} {pv : A → PV} {cv : A → Option Nat} {vector group : Nat → Nat}

/-- **While the compare is for other events, no Budget event has an entry
of its own.** -/
theorem not_own {cfg : logic.Config NT NR NP} {b : arch.bound.Bound NT NR NP NL NS NE} {hw : A}
    {owe0 : Nat → Bool} {nw : Nat} {z : KNSt NT NR NP NL NS NE} (hc : b.cfg = cfg)
    (ho : OthersOnly cv b hw)
    (hdue : TopDue b.kernel cfg nw → ∃ c, cv hw = some c ∧ c ≤ nw)
    (hz : GOwn cfg b owe0 nw z) : False := by
  obtain ⟨e1, _, e3, ⟨ha, hat⟩, hno⟩ := hz
  subst hc
  have hb : topSlot z.x.k b.cfg = topSlot b.kernel b.cfg := by unfold topSlot; rw [e1]
  have ha' : topBudgetArmed b.kernel b.cfg := by
    unfold topBudgetArmed at ha ⊢; rw [← e1, ← e3]; exact ha
  obtain ⟨c, hcv, hle⟩ := hdue ⟨ha', by rw [← hb, ← e3]; exact hat⟩
  obtain ⟨j, a, hj, hac⟩ := ho ha' c hcv
  have := hno j a (by
    obtain ⟨h1, h2, h3, h4⟩ := hj
    exact ⟨h1, by rw [hb]; exact h2, by rw [e3]; exact h3, by rw [e3]; exact h4⟩)
  omega

/-! ## The joint run with the last step -/

/-- **An execution of the machine with each entry's last step, and the
model's run beside it.** As `JR`; the third index is `some (nested, rearm)`
between an entry's core and its last step. -/
inductive JRB (bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE))
    (pr : arch.cm4.entry.PendRead A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (cv : A → Option Nat) (vector group : Nat → Nat) (P : Params)
    (q0 : Nat) (σ1 : MS NT NR NP NL NS NE A) :
    MSL NT NR NP NL NS NE A → Option (Bool × Bool) → KNSt NT NR NP NL NS NE → Prop
  | first (a : arch.cm4.plan.ArchState) (ha : ∀ v, ¬ Dfd a v) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ1, none, a⟩ none (KNSt.boot σ1.b.kernel)
  | thr (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (hseg : SegN σ1.b.cfg P (wantP pv vector σ.hw) (GThr σ.b.kernel.sched y.owe) y y')
      (hk : y'.x.k = σ.b.kernel) (haa : a' = a) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a'⟩ none y'
  | env (ph : Option (Bool × Bool)) (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ ph y) (hs : σ.safe = false)
      (hw1 : A) (he : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (haa : a' = a)
      (hcv : cv hw1 = cv σ.hw) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, none, a'⟩ ph y
  | svc (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw))
      (state st' : arch.cm4.plan.ArchState) (frame frame' : Array U32 8#usize) (number : U8)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.svc_core bi.KernelOpsInst pr.KernelArchInst ti σ.b σ.hw tables state frame number
        = ok ((r, safe), b', hw', st', frame'))
      (hseg : SegN σ1.b.cfg P (wantP pv vector hw') (GThr σ.b.kernel.sched y.owe) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, false)) y'
  | fault (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (kind : U8) (ink : Bool)
      (r : U32) (safe : Bool) (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.fault_core bi.KernelOpsInst pr.KernelArchInst ti σ.b σ.hw tables state kind ink
        = ok ((r, safe), b', hw', st'))
      (hseg : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, false)) y'
  | epi (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (state st' : arch.cm4.plan.ArchState) (n : U32)
      (plan : U32 × U32 × U32 × U32) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (he : arch.cm4.entry.epilogue_core bi.KernelOpsInst pr.KernelArchInst ti σ.b σ.hw tables state n
        = ok ((plan, safe), b', hw', st'))
      (hseg : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (hsa : state = a) (hsa' : a' = st') :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, false)) y'
  | obs (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst σ.b σ.hw = ok b')
      (hseg : SegN σ1.b.cfg P (wantP pv vector σ.hw) (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) (haa : a' = a) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, none, a'⟩ none y'
  | irq (nw : Nat) (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (hnd : ¬ DV ti tables n)
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (state st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables state ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hsa : state = a) (hsa' : a' = st')
      (hseg : SegN σ1.b.cfg P (wantP pv vector hw') (GTmr ti tables σ1.b.cfg ipsr σ.b y.owe nw) y y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (hdue : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel →
        Waits hv pv vector σ1.b.cfg σ.hw →
        TopDue σ.b.kernel σ1.b.cfg nw → ∃ c, cv σ.hw = some c ∧ c ≤ nw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wtake (σ : MS NT NR NP NL NS NE A) (a a' : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y) (hs : σ.safe = false)
      (n : Nat) (hn0 : n ≠ 0)
      (hsel : Nv.nvicSelects (PE pv σ.hw) group (thrExec hv σ.hw) n)
      (m : U16) (t : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hw1 : A) (ht : TakeHw hv pv (DV ti tables) n σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (haa : a' = a)
      (hseg : SegN σ1.b.cfg P (wantP pv vector σ.hw) (fun _ => False) y y1)
      (hk : y1.x.k = σ.b.kernel) (hks : y1.x.ks = 0)
      (hcv : cv hw1 = cv σ.hw) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a'⟩ none
        ⟨y1.x, some t.val, y1.owe, y1.bud, y1.rep⟩
  | wnest (nw : Nat) (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hseg : SegN σ1.b.cfg P (wantW pv vector hw' st' n) (GTmr ti tables σ1.b.cfg ipsr σ.b y.owe nw) y y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (hdue : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel →
        TopDue σ.b.kernel σ1.b.cfg nw → ∃ c, cv σ.hw = some c ∧ c ≤ nw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩ (some (true, rr)) y'
  | wdefer (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y1 : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (st' : arch.cm4.plan.ArchState) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (ht : TakeHw hv pv (DV ti tables) (vecOf ipsr).val σ.hw hw1)
      (hm0 : (vecOf ipsr).val ≠ 0) (her : (er &&& 8#u32) = 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', st'))
      (hpm : (pv σ.hw).pend (vecOf ipsr).val = true)
      (hpt : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hen : (pv σ.hw).en (vecOf ipsr).val = true)
      (m : U16) (t u : U8) (hmn : m.val = n)
      (hbnd : ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t))
      (hbu : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch u))
      (htk : Nv.nvicTakes (group (vecOf ipsr).val) (group n))
      (hseg : SegN σ1.b.cfg P (wantW pv vector hw' st' n) (GHeld σ1.b.cfg) y y1)
      (hk : y1.x.k = b'.kernel) (hks : y1.x.ks = 0)
      (c : Nat) (hc : c ≤ P.Kd) (hrel : rel y1.x.k.sched u.val = 1)
      (hpd : c < y1.x.pend u.val)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, some n, st'⟩ (some (true, rr))
        ⟨{ y1.x with
            pend := Function.update y1.x.pend u.val (y1.x.pend u.val - c),
            ks := c, kp := NT.val + q0 }, y1.late, y1.owe, y1.bud, y1.rep⟩
  | wobs (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (b' : arch.bound.Bound NT NR NP NL NS NE)
      (he : arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst σ.b σ.hw = ok b')
      (hseg : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (GHeld σ1.b.cfg) y y')
      (hk : y'.x.k = b'.kernel) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', σ.hw, false⟩, some n, a⟩ none y'
  | wenv (ph : Option (Bool × Bool)) (σ : MS NT NR NP NL NS NE A) (n : Nat) (a : arch.cm4.plan.ArchState)
      (y : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ ph y) (hs : σ.safe = false)
      (hw1 : A) (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hne : ∀ m, DV ti tables m → (pv hw1).en m = true → (pv σ.hw).en m = true)
      (hcv : cv hw1 = cv σ.hw) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, some n, a⟩ ph y
  | wcoreD (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (pc : U32) (c : Nat) (k1 : logic.kernel.Kernel NT NR NP NL NS NE) (hc : c ≤ P.Kd)
      (hel : Elig σ1.b.cfg y1.x.k.sched t.val)
      (hdk : logic.kernel.Kernel.dispatch y1.x.k σ1.b.cfg t pc = ok k1)
      (sec : Bool) (hsec : (pv hw').pend n = sec)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        (if sec then
          ⟨{ dispSt P y1.x t c k1 with
              re := Function.update (dispSt P y1.x t c k1).re t.val
                ((dispSt P y1.x t c k1).re t.val - P.Kd) }, none,
            Function.update y1.owe t.val true, y1.bud, y1.rep⟩
         else ⟨dispSt P y1.x t c k1, none, y1.owe, y1.bud, y1.rep⟩) y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wcoreS (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = false)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, Function.update y1.owe t.val false,
          Function.update y1.bud t.val false, Function.update y1.rep t.val false⟩ y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wcoreR (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (hr : rel y1.x.k.sched t.val = 1 ∨ (pv hw').pend n = true)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨y1.x, none, y1.owe, y1.bud, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wcoreP (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val = 1) (hpd : P.Kd < y1.x.pend t.val)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with
            pend := Function.update y1.x.pend t.val (y1.x.pend t.val - P.Kd),
            ks := c, kp := t.val }, none, y1.owe, y1.bud, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wcoreQ (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hbd : y1.bud t.val = true) (hkt : P.Kd ≤ P.Kt)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe,
          Function.update y1.bud t.val false, y1.rep⟩ y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  | wcoreQ2 (σ : MS NT NR NP NL NS NE A) (n : Nat) (a a' : arch.cm4.plan.ArchState)
      (y y1 y' : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, some n, a⟩ none y) (hs : σ.safe = false)
      (hw1 : A) (ipsr psp control er : U32)
      (plan : arch.cm4.entry.DispatchPlan) (safe : Bool)
      (b' : arch.bound.Bound NT NR NP NL NS NE) (hw' : A)
      (hev : EnvHw hv pv (DV ti tables) σ.hw hw1)
      (hip : (vecOf ipsr).val = n) (her : (er &&& 8#u32) ≠ 0#u32)
      (he : arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp control er
        = ok ((plan, safe), b', hw', a'))
      (hpe : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true →
        (pv σ.hw).pend (vector u) = true)
      (hrest : SegN σ1.b.cfg P (wantW pv vector σ.hw a n) (fun _ => False) y y1)
      (hks : y1.x.ks = 0)
      (t : U8) (hbt : ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t))
      (c : Nat) (hc : c ≤ P.Kd)
      (hr : rel y1.x.k.sched t.val ≠ 1) (hp : (pv hw').pend n = true)
      (hrp : y1.rep t.val = true) (hep : P.Kd ≤ P.EP t.val)
      (hpost : SegN σ1.b.cfg P (wantP pv vector hw') (GHeld σ1.b.cfg)
        ⟨{ y1.x with ks := c, kp := t.val }, none, y1.owe, y1.bud,
          Function.update y1.rep t.val false⟩ y')
      (hk : y'.x.k = b'.kernel)
      (hcv : cv hw1 = cv σ.hw)
      (rr : Bool) (hrr : rr = true ↔ Rearms ti tables ipsr plan) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr)) y'
  /-- The last step of an entry. -/
  | hold (nested rearm : Bool) (σ : MS NT NR NP NL NS NE A) (w : Option Nat)
      (a : arch.cm4.plan.ArchState) (y : KNSt NT NR NP NL NS NE)
      (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, w, a⟩ (some (nested, rearm)) y)
      (hs : σ.safe = false) (hw1 : A)
      (he : arch.cm4.entry.hold_core bi pr ti σ.b σ.hw tables nested rearm = ok hw1) :
      JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨{ σ with hw := hw1 }, w, a⟩ none y

/-! ## The guard, derived -/

theorem Waits.back {cfg : logic.Config NT NR NP} {hw hw1 : A}
    (hbp : (hv hw1).basepri = (hv hw).basepri)
    (hfr : ∀ u, u < NT.val → (pv hw1).pend (vector u) = true → (pv hw).pend (vector u) = true)
    (h : Waits hv pv vector cfg hw1) : Waits hv pv vector cfg hw := by
  obtain ⟨u, hu, hp, ht⟩ := h
  refine ⟨u, hu, hfr u hu hp, ?_⟩
  unfold thrExec at ht ⊢
  rw [← hbp]; exact ht

theorem OthersOnly.of_eq {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A}
    (hk : SlK b' b) (hc : cv hw' = cv hw) (h : OthersOnly cv b hw) : OthersOnly cv b' hw' := by
  obtain ⟨e1, e2, e3⟩ := hk
  unfold OthersOnly topBudgetArmed OtherAt topSlot at h ⊢
  rw [e1, e2, e3, hc]
  exact h

theorem SlK.rfl' (b : arch.bound.Bound NT NR NP NL NS NE) : SlK b b := ⟨rfl, rfl, rfl⟩

theorem observe_slots_eq {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') : k'.slots = k.slots := by
  unfold logic.kernel.Kernel.observe at h
  split at h <;> (have h := ok_inj h; subst h; rfl)

/-- The entry's observation of the time base keeps slots and scheduler. -/
theorem observe_core_slk {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
    {ai : arch.cm4.entry.KernelArch A} (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw : A}
    (h : arch.cm4.entry.observe_core ki ai b hw = ok b') : SlK b' b := by
  obtain ⟨_, _, ho⟩ := observe_core_k hb.observe h
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k ho
  exact ⟨observe_slots_eq hk, hc, observe_sched hk⟩

/-- **The guard `Held` of a Job's transition in an interrupt entry.** Where
an owed vector that the controller can take makes the compare one for other
events (`ho`), no Budget event has an entry of its own (`not_own`). -/
theorem gtmr_held {cfg : logic.Config NT NR NP} {b : arch.bound.Bound NT NR NP NL NS NE} {hw : A}
    {owe0 : Nat → Bool} {nw : Nat} {ipsr : U32} (hc : b.cfg = cfg)
    (ho : ∀ u, owe0 u = true → Tk cfg (prio cfg u) b.kernel.sched → OthersOnly cv b hw)
    (hdue : ti.binding tables (vecOf ipsr) = ok arch.cm4.entry.Binding.Kernel →
      ∀ u, owe0 u = true → Tk cfg (prio cfg u) b.kernel.sched →
      TopDue b.kernel cfg nw → ∃ c, cv hw = some c ∧ c ≤ nw)
    (z : KNSt NT NR NP NL NS NE) (hz : GTmr ti tables cfg ipsr b owe0 nw z) : GHeld cfg z := by
  rcases hz with hz | ⟨hbd, hz⟩
  · exact hz
  · intro u hu htk
    have e1 := hz.1
    have e2 := hz.2.1
    rw [e2] at hu
    rw [e1] at htk
    exact not_own hc (ho u hu htk) (hdue hbd u hu htk) hz

/-- What the induction carries of the compare: where no last step is
outstanding, inside a window and where a vector waits, it is for other
events; an outstanding last step is a nested entry's exactly in a window. -/
def C1 (hv : A → HV) (pv : A → PV) (cv : A → Option Nat) (vector : Nat → Nat)
    (τ : MSL NT NR NP NL NS NE A) (ph : Option (Bool × Bool)) : Prop :=
  τ.σ.safe = false →
    (ph = none → (τ.w ≠ none ∨ Waits hv pv vector τ.σ.b.cfg τ.σ.hw) → OthersOnly cv τ.σ.b τ.σ.hw) ∧
    (∀ nr rr, ph = some (nr, rr) → (nr = true ↔ τ.w ≠ none))

theorem C1.cored (τ : MSL NT NR NP NL NS NE A) (nr rr : Bool) (h : nr = true ↔ τ.w ≠ none) :
    C1 hv pv cv vector τ (some (nr, rr)) :=
  fun _ => ⟨fun e => (by cases e), fun nr' rr' e => (by cases e; exact h)⟩

/-- The other half: where no stub waits, a vector waits, or the compare is
armed for the earliest event, or the last step is to arm it. -/
def C2 (ai : arch.cm4.entry.KernelArch A) (hv : A → HV) (pv : A → PV) (cv : A → Option Nat)
    (vector : Nat → Nat) (τ : MSL NT NR NP NL NS NE A) (ph : Option (Bool × Bool)) : Prop :=
  τ.σ.safe = false → τ.w = none →
    Waits hv pv vector τ.σ.b.cfg τ.σ.hw ∨ CoversAll ai cv τ.σ.b τ.σ.hw ∨ ∃ nr, ph = some (nr, true)

/-- Where Thread mode executes, no vector waits. -/
theorem not_waits {σ : MS NT NR NP NL NS NE A} (hvo : Nv.VectorsOk σ.b.cfg vector group)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u)) (hi : Inv ti tables hv pv vector σ)
    (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw)) :
    ¬ Waits hv pv vector σ.b.cfg σ.hw := by
  rintro ⟨u, hu, hp, ht⟩
  exact hq _ ⟨hp, hi.en _ (hdvt u hu)⟩ (by rw [hvo.2 u hu]; exact ht)

/-- An entry's core from Thread mode: it arms the compare for the earliest
event, or leaves the Kernel and the compare, and then the pending bits and
BASEPRI. -/
theorem core_c2 {ai : arch.cm4.entry.KernelArch A} {σ : MS NT NR NP NL NS NE A}
    {a a' : arch.cm4.plan.ArchState} {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A}
    {safe : Bool} {nr rr : Bool} (hs : σ.safe = false)
    (hi : Inv ti tables hv pv vector σ)
    (hi' : safe = false → Inv ti tables hv pv vector ⟨b', hw', safe⟩)
    (hkp : ∀ u, u < NT.val → (pv σ.hw).pend (vector u) = true → (pv hw').pend (vector u) = true)
    (hc : CoversAll ai cv b' hw' ∨ (b' = σ.b ∧ cv hw' = cv σ.hw))
    (h2 : C2 ai hv pv cv vector ⟨σ, none, a⟩ none) :
    C2 ai hv pv cv vector ⟨⟨b', hw', safe⟩, none, a'⟩ (some (nr, rr)) := by
  intro hs' _
  rcases hc with hc | ⟨rfl, hc⟩
  · exact Or.inr (Or.inl hc)
  · rcases h2 hs rfl with ⟨u, hu, hp, ht⟩ | h | ⟨_, e⟩
    · refine Or.inl ⟨u, hu, hkp u hu hp, ?_⟩
      have e1 := hi.a1
      have e2 := (hi' hs').a1
      dsimp only at e1 e2 ht ⊢
      unfold thrExec at ht ⊢
      rw [e2, ← e1]; exact ht
    · exact Or.inr (Or.inl (h.of_slots rfl hc))
    · cases e

section run
variable {bi : arch.bound.BudgetNext (arch.bound.Bound NT NR NP NL NS NE)}
  {pr : arch.cm4.entry.PendRead A}

set_option maxHeartbeats 4000000 in
/-- The induction: every joint run with the last step is a joint run
(`JR`), with `C1`, and with `C2` where the compare of the first state
covers every event. -/
theorem jrb_all [HSpec pr.KernelArchInst hv] [PSpec pr.KernelArchInst pv]
    [CSpec pr.KernelArchInst cv] [PRead pr pv] (hbi : IsHoldT bi) (hNT : NT.val ≤ 256)
    {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {ph : Option (Bool × Bool)}
    {y : KNSt NT NR NP NL NS NE}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 τ ph y) :
    JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y ∧
      C1 hv pv cv vector τ ph ∧
      (CoversAll pr.KernelArchInst cv σ1.b σ1.hw →
        C2 pr.KernelArchInst hv pv cv vector τ ph) := by
  have J : ∀ {τ : MSL NT NR NP NL NS NE A} {y : KNSt NT NR NP NL NS NE},
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y →
      JInv ti tables hv pv vector P q0 σ1 τ y :=
    fun h => jr_sim hbi.ops hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 h
  -- outside a window, an owed vector the controller can take waits
  have owed : ∀ {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState}
      {y : KNSt NT NR NP NL NS NE},
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y →
      σ.safe = false → ∀ u, y.owe u = true → Tk σ1.b.cfg (prio σ1.b.cfg u) σ.b.kernel.sched →
      Waits hv pv vector σ1.b.cfg σ.hw := by
    intro σ a y hj hs u hu htk
    obtain ⟨hcf, hy, hkk, hnone, _⟩ := J hj
    obtain ⟨_, hinv⟩ := hnone rfl
    obtain ⟨hi, hex⟩ := hinv hs
    obtain ⟨w, ho, _, _⟩ := KXR.wf hNT hq0 hy
    have hws : y.x.st.s = σ.b.kernel.sched := by show y.x.k.sched = _; rw [hkk]
    have hun := (ho u hu).1
    refine ⟨u, hun, ((hex u hun).mp hu).1, ?_⟩
    rw [thrExec_dispatch w hws hcf hl hi]
    exact (tk_iff_takes w hl hun).mp (by rw [hws]; exact htk)
  have wn : ∀ {σ : MS NT NR NP NL NS NE A} {n : Nat} {a : arch.cm4.plan.ArchState},
      (true = true ↔ (⟨σ, some n, a⟩ : MSL NT NR NP NL NS NE A).w ≠ none) := by
    intro σ n a; simp
  have w0 : ∀ {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState},
      (false = true ↔ (⟨σ, none, a⟩ : MSL NT NR NP NL NS NE A).w ≠ none) := by
    intro σ a; simp
  have idG : ∀ {G : KNSt NT NR NP NL NS NE → Prop} (z : KNSt NT NR NP NL NS NE), G z → G z :=
    fun _ h => h
  have win : ∀ {σ : MS NT NR NP NL NS NE A} {n : Nat} {a : arch.cm4.plan.ArchState}
      {ph : Option (Bool × Bool)}, (CoversAll pr.KernelArchInst cv σ1.b σ1.hw →
        C2 pr.KernelArchInst hv pv cv vector ⟨σ, some n, a⟩ ph) := by
    intro σ n a ph _ _ e; cases e
  -- the core of a window's stub
  have wc : ∀ {σ : MS NT NR NP NL NS NE A} {hw1 : A} {a a' : arch.cm4.plan.ArchState}
      {ipsr psp control er : U32} {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
      {b' : arch.bound.Bound NT NR NP NL NS NE} {hw' : A} {t : U8} {rr : Bool},
      (er &&& 8#u32) ≠ 0#u32 →
      arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti σ.b hw1 tables a ipsr psp
        control er = ok ((plan, safe), b', hw', a') →
      ti.binding tables (vecOf ipsr) = ok (arch.cm4.entry.Binding.Dispatch t) →
      (rr = true ↔ Rearms ti tables ipsr plan) →
      (CoversAll pr.KernelArchInst cv σ1.b σ1.hw →
        C2 pr.KernelArchInst hv pv cv vector ⟨⟨b', hw', safe⟩, none, a'⟩ (some (false, rr))) := by
    intro σ hw1 a a' ipsr psp control er plan safe b' hw' t rr her he hb hrr _ _ _
    by_cases hp : plan.psp = 0#u32
    · exact Or.inr (Or.inr ⟨false, by rw [hrr.mpr ⟨hp, t, hb⟩]⟩)
    · exact Or.inr (Or.inl ((irq_dispatch_cmp (cv := cv) her he hp hb).elim
        (fun h => h.covers hbi.ops) (fun h => h.all hbi.ops)))
  -- what `core_c2` takes of the joint runs before and after a core
  have inv : ∀ {σ : MS NT NR NP NL NS NE A} {a : arch.cm4.plan.ArchState}
      {y : KNSt NT NR NP NL NS NE},
      JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 ⟨σ, none, a⟩ y →
      σ.safe = false → Inv ti tables hv pv vector σ :=
    fun hj hs => (((J hj).2.2.2.1 rfl).2 hs).1
  induction h with
  | first a ha =>
    refine ⟨.first a ha, fun _ => ⟨fun _ _ hta => ?_, fun _ _ e => by cases e⟩, fun hc1 _ _ => Or.inr (Or.inl hc1)⟩
    have h0 := h1
    unfold logic.sched.Sched.new at h0
    have hd : σ1.b.kernel.sched.depth.val = 0 := by rw [← ok_inj h0]; rfl
    exact absurd hta.1 (by dsimp only; omega)
  | thr σ a a' y y' _ hs hq hseg hk haa ih =>
    exact ⟨.thr σ a a' y y' ih.1 hs hq (hseg.seg idG) hk haa, ih.2⟩
  | env ph σ a a' y _ hs hw1 he hfr haa hcv ih =>
    refine ⟨.env σ a a' y ih.1 hs hw1 he hfr haa, fun _ => ⟨fun e hw => ?_, (ih.2.1 hs).2⟩,
      fun hc1 _ _ => ?_⟩
    · exact ((ih.2.1 hs).1 e (hw.imp id (Waits.back he.1 hfr))).of_eq (SlK.rfl' _) hcv
    · rcases ih.2.2 hc1 hs rfl with h | h | h
      · exact Or.inl (Waits.back he.1.symm (fun u hu hp => (he.2 _ (hdvt u hu)).1 hp) h)
      · exact Or.inr (Or.inl (h.of_slots rfl hcv))
      · exact Or.inr (Or.inr h)
  | svc σ a a' y y' _ hs hq state st' frame frame' number r safe b' hw' he hseg hk hsa hsa' ih =>
    have hj := JR.svc σ a a' y y' ih.1 hs hq state st' frame frame' number r safe b' hw' he
      (hseg.seg idG) hk hsa hsa'
    have hi := inv ih.1 hs
    have hcf : σ.b.cfg = σ1.b.cfg := (J ih.1).1
    refine ⟨hj, C1.cored _ _ _ w0, fun hc1 => ?_⟩
    have hnw := not_waits (by rw [hcf]; exact hvo) hdvt hi hq
    rcases svc_core_cmp (cv := cv) he with h | ⟨⟨_, _, h⟩, hc⟩
    · exact core_c2 hs hi (inv hj) (fun u hu hp => ((svc_core_pends (D := DV ti tables)
        (pv := pv) (dv_intake htab) he).1 _ (hdvt u hu)).1 hp) (h.linked hbi.ops) (ih.2.2 hc1)
    · rcases ih.2.2 hc1 hs rfl with h' | h' | ⟨_, e⟩
      · exact absurd h' hnw
      · exact fun _ _ => Or.inr (Or.inl (h'.of_slots (svc_lock_slk hbi.ops h) hc))
      · cases e
  | fault σ a a' y y' _ hs state st' kind ink r safe b' hw' he hseg hk hsa hsa' ih =>
    exact ⟨.fault σ a a' y y' ih.1 hs state st' kind ink r safe b' hw' he (hseg.seg idG) hk
      hsa hsa', C1.cored _ _ _ w0,
      fun _ _ _ => Or.inr (Or.inl ((fault_core_lc (cv := cv) he).covers hbi.ops))⟩
  | epi σ a a' y y' _ hs state st' n plan safe b' hw' he hseg hk hsa hsa' ih =>
    have hj := JR.epi σ a a' y y' ih.1 hs state st' n plan safe b' hw' he (hseg.seg idG) hk hsa hsa'
    exact ⟨hj, C1.cored _ _ _ w0, fun hc1 => core_c2 hs (inv ih.1 hs) (inv hj)
      (fun u hu hp => ((epilogue_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab) he).1 _
        (hdvt u hu)).1 hp) ((epilogue_core_cmp (cv := cv) he).linked hbi.ops) (ih.2.2 hc1)⟩
  | obs σ a a' y y' _ hs b' he hseg hk haa ih =>
    have hsk := observe_core_slk hbi.ops he
    refine ⟨.obs σ a a' y y' ih.1 hs b' he (hseg.seg idG) hk haa,
      fun _ => ⟨fun e hw => ?_, fun _ _ e => (by cases e)⟩, fun hc1 _ _ => ?_⟩
    · refine ((ih.2.1 hs).1 e (hw.imp id (fun h => ?_))).of_eq hsk rfl
      dsimp only at h ⊢
      rw [← hsk.2.1]; exact h
    · rcases ih.2.2 hc1 hs rfl with h | h | ⟨_, e⟩
      · refine Or.inl ?_
        dsimp only at h ⊢
        rw [hsk.2.1]; exact h
      · exact Or.inr (Or.inl (h.of_slots hsk.1 rfl))
      · cases e
  | irq nw σ a a' y y' _ hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan safe b' hw'
      hip her he hpt hsa hsa' hseg hk hcv hdue rr hrr ih =>
    have hcf : σ.b.cfg = σ1.b.cfg := (J ih.1).1
    have hG := gtmr_held (ti := ti) (tables := tables) (cv := cv) (hw := σ.hw) (ipsr := ipsr) hcf
      (fun u hu htk => (ih.2.1 hs).1 rfl (Or.inr (by
        dsimp only; rw [hcf]; exact owed ih.1 hs u hu htk)))
      (fun hbd u hu htk => hdue hbd (owed ih.1 hs u hu htk))
    have hj := JR.irq σ a a' y y' ih.1 hs n hn0 hsel hnd hw1 ht state st' ipsr psp control er plan
      safe b' hw' hip her he hpt hsa hsa' (hseg.seg hG) hk
    refine ⟨hj, C1.cored _ _ _ w0, fun hc1 => core_c2 hs (inv ih.1 hs) (inv hj)
      (fun u hu hp => ((irq_entry_core_pends (D := DV ti tables) (pv := pv) (dv_intake htab)
        (fun m hm => dv_bound m hm) her he).1 _ (hdvt u hu)).1
          ((ht.2 _ (hdvt u hu)).1 (fun e => hnd (e ▸ hdvt u hu)) hp)) ?_ (ih.2.2 hc1)⟩
    have := (irq_thread_cmp (cv := cv) her he
      (Or.inr (fun t e => hnd ⟨_, t, hip, e⟩))).linked hbi.ops
    rwa [hcv] at this
  | wtake σ a a' y y1 _ hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa hseg hk hks hcv ih =>
    have hcf : σ.b.cfg = σ1.b.cfg := (J ih.1).1
    refine ⟨.wtake σ a a' y y1 ih.1 hs n hn0 hsel m t hmn hbnd hw1 ht hfr haa (hseg.seg idG) hk hks,
      fun _ => ⟨fun _ _ => ?_, fun _ _ e => (by cases e)⟩, win⟩
    refine ((ih.2.1 hs).1 rfl (Or.inr ?_)).of_eq (SlK.rfl' _) hcv
    have htn := hbt m t hbnd
    have hvt : vector t.val = n := (htab.bind_vec m t hbnd).trans hmn
    refine ⟨t.val, htn, by dsimp only; rw [hvt]; exact hsel.1.1, ?_⟩
    dsimp only
    rw [hcf, ← hvo.2 t.val htn, hvt]
    exact hsel.2.1
  | wnest nw σ n a y y' _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hseg hk hcv hdue rr hrr ih =>
    have hcf : σ.b.cfg = σ1.b.cfg := (J ih.1).1
    refine ⟨.wnest σ n a y y' ih.1 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he
      hpm hpt hne (hseg.seg ?_) hk, C1.cored _ _ _ wn, win⟩
    exact gtmr_held (cv := cv) (hw := σ.hw) hcf
      (fun u hu htk => (ih.2.1 hs).1 rfl (Or.inl (by simp))) (fun hbd _ _ _ => hdue hbd)
  | wdefer σ n a y y1 _ hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he hpm hpt
      hne hen m t u hmn hbnd hbu htk hseg hk hks c hc hrel hpd hcv rr hrr ih =>
    exact ⟨.wdefer σ n a y y1 ih.1 hs hw1 st' ipsr psp control er plan safe b' hw' ht hm0 her he
      hpm hpt hne hen m t u hmn hbnd hbu htk (hseg.seg idG) hk hks c hc hrel hpd,
      C1.cored _ _ _ wn, win⟩
  | wobs σ n a y y' _ hs b' he hseg hk ih =>
    have hsk := observe_core_slk hbi.ops he
    exact ⟨.wobs σ n a y y' ih.1 hs b' he (hseg.seg idG) hk,
      fun _ => ⟨fun e _ => ((ih.2.1 hs).1 e (Or.inl (by simp))).of_eq hsk rfl,
        fun _ _ e => (by cases e)⟩, win⟩
  | wenv ph σ n a y _ hs hw1 hev hfr hne hcv ih =>
    exact ⟨.wenv σ n a y ih.1 hs hw1 hev hfr hne,
      fun _ => ⟨fun e _ => ((ih.2.1 hs).1 e (Or.inl (by simp))).of_eq (SlK.rfl' _) hcv,
        (ih.2.1 hs).2⟩, win⟩
  | wcoreD σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' pc c k1 hc0 hel hdk sec hsec hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreD σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) hks t hbt' pc c k1 hc0 hel hdk sec hsec (hpost.seg idG) hk,
      C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | wcoreS σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreS σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) hks t hbt' c hc0 hr hp (hpost.seg idG) hk, C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | wcoreR σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest t hbt' hr hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreR σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) t hbt' hr (hpost.seg idG) hk, C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | wcoreP σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hpd hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreP σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) hks t hbt' c hc0 hr hpd (hpost.seg idG) hk, C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | wcoreQ σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hbd hkt hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreQ σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) hks t hbt' c hc0 hr hp hbd hkt (hpost.seg idG) hk, C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | wcoreQ2 σ n a a' y y1 y' _ hs hw1 ipsr psp control er plan safe b' hw' hev hip her he hpe
      hrest hks t hbt' c hc0 hr hp hrp hep hpost hk hcv rr hrr ih =>
    exact ⟨.wcoreQ2 σ n a a' y y1 y' ih.1 hs hw1 ipsr psp control er plan safe b' hw' hev hip her he
      hpe (hrest.seg idG) hks t hbt' c hc0 hr hp hrp hep (hpost.seg idG) hk, C1.cored _ _ _ w0,
      wc her he hbt' hrr⟩
  | hold nested rearm σ w a y _ hs hw1 he ih =>
    have hJ := J ih.1
    have hcf : σ.b.cfg = σ1.b.cfg := hJ.1
    have ha1 : (hv σ.hw).basepri = bpB σ.b := by
      cases hw : w with
      | none => subst hw; exact ((hJ.2.2.2.1 rfl).2 hs).1.a1
      | some n =>
        subst hw
        obtain ⟨_, _, _, _, _, hW, _⟩ := hJ.2.2.2.2 n rfl
        exact (hW hs).1.a1
    obtain ⟨k1, k2, k3, k4⟩ := hold_core_spec (hv := hv) (pv := pv) (cv := cv) hbi rfl hNT htab hln
      (by rw [hcf]; exact hl) ha1 he
    have hev : EnvHw hv pv (DV ti tables) σ.hw hw1 :=
      ⟨by rw [k1], fun v _ => ⟨fun h => by rw [k2]; exact h, fun h => by rw [k2]; exact h⟩⟩
    refine ⟨?_, fun _ => ⟨fun _ hw => k3 ?_, fun _ _ e => (by cases e)⟩, fun hc1 _ hw => ?_⟩
    · cases w with
      | none => exact .env σ a a y ih.1 hs hw1 hev (fun u _ h => by rw [← k2]; exact h) rfl
      | some n =>
        exact .wenv σ n a y ih.1 hs hw1 hev (fun u _ h => by rw [← k2]; exact h)
          (fun m _ h => by rw [← k2]; exact h)
    · rcases hw with hw | hw
      · exact Or.inl (((ih.2.1 hs).2 nested rearm rfl).mpr hw)
      · exact Or.inr (hw.back (by rw [k1]) (fun u _ h => by rw [← k2]; exact h))
    · dsimp only at hw
      subst hw
      have hn : nested = false := by
        have := (ih.2.1 hs).2 nested rearm rfl
        cases nested with
        | false => rfl
        | true => exact absurd rfl (this.mp rfl)
      by_cases hwt : Waits hv pv vector σ.b.cfg σ.hw
      · exact Or.inl (hwt.back (by rw [k1]) (fun u _ h => by rw [k2]; exact h))
      · have h4 := k4 hn hwt
        cases rearm with
        | true => exact Or.inr (Or.inl h4)
        | false =>
          have e : hw1 = σ.hw := h4
          rcases ih.2.2 hc1 hs rfl with h | h | ⟨_, e'⟩
          · exact absurd h hwt
          · exact Or.inr (Or.inl (h.of_slots rfl (by rw [e])))
          · cases e'

/-- **Every joint run with the last step is a joint run** (`JR`), and
wherever a vector waits that the controller takes first, and inside a
window, the compare is for events other than the executing Job's Budget
event. -/
theorem jrb_jr [HSpec pr.KernelArchInst hv] [PSpec pr.KernelArchInst pv]
    [CSpec pr.KernelArchInst cv] [PRead pr pv] (hbi : IsHoldT bi) (hNT : NT.val ≤ 256)
    {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A} {ph : Option (Bool × Bool)}
    {y : KNSt NT NR NP NL NS NE}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 τ ph y) :
    JR bi.KernelOpsInst pr.KernelArchInst ti tables hv pv vector group P q0 σ1 τ y ∧
      C1 hv pv cv vector τ ph :=
  have h := jrb_all hbi hNT hq0 hl hvo htab hln hbt hdvt hEP h1 hi1 hpd1 h
  ⟨h.1, h.2.1⟩

/-- **The last step holds back no event that Thread mode could run into.**
At every state of a joint run where no last step is outstanding, no stub
waits and no dispatch vector waits that the controller takes first
(`hq`: the condition under which Thread mode executes), the compare is
armed for the earliest armed event of the Kernel's state, the executing
Job's Budget event included, if the start left it so (`hc1`). -/
theorem jrb_covered [HSpec pr.KernelArchInst hv] [PSpec pr.KernelArchInst pv]
    [CSpec pr.KernelArchInst cv] [PRead pr pv] (hbi : IsHoldT bi) (hNT : NT.val ≤ 256)
    {P : Params} {q0 : Nat} (hq0 : q0 < P.NQ)
    {σ1 : MS NT NR NP NL NS NE A} {σ : MS NT NR NP NL NS NE A}
    {a : arch.cm4.plan.ArchState}
    {y : KNSt NT NR NP NL NS NE}
    (hl : Nv.LevelsOk σ1.b.cfg) (hvo : Nv.VectorsOk σ1.b.cfg vector group)
    (htab : TabOk ti tables vector NT.val)
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (hEP : ∀ k, P.Kd ≤ P.EP k)
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (hc1 : CoversAll pr.KernelArchInst cv σ1.b σ1.hw)
    (h : JRB bi pr ti tables hv pv cv vector group P q0 σ1 ⟨σ, none, a⟩ none y)
    (hs : σ.safe = false)
    (hq : ∀ m, PE pv σ.hw m → ¬ Nv.nvicTakes (group m) (thrExec hv σ.hw)) :
    CoversAll pr.KernelArchInst cv σ.b σ.hw := by
  have h := jrb_all hbi hNT hq0 hl hvo htab hln hbt hdvt hEP h1 hi1 hpd1 h
  have hJ := jr_sim hbi.ops hNT hq0 hl hvo htab hbt hdvt hEP h1 hi1 hpd1 h.1
  have hi := ((hJ.2.2.2.1 rfl).2 hs).1
  have hcf : σ.b.cfg = σ1.b.cfg := hJ.1
  rcases h.2.2 hc1 hs rfl with h' | h' | ⟨_, e⟩
  · exact absurd h' (not_waits (by dsimp only; rw [hcf]; exact hvo) hdvt hi hq)
  · exact h'
  · cases e

/-! ## Property 18 -/

open rsk_analyzer (candidateOf) in
open rsk_analyzer.terms (TaskIn Site Window Verdict) in
/-- **Property 18 at every state of an execution in which each entry has
its last step.** The statement of `property18N_machine` for the joint runs
`JRB`, which have no Budget event ahead of an owed dispatch: that there is
at most one is not assumed. -/
theorem property18B_machine [HSpec pr.KernelArchInst hv] [PSpec pr.KernelArchInst pv]
    [CSpec pr.KernelArchInst cv] [PRead pr pv] (hbi : IsHoldT bi)
    {σ1 : MS NT NR NP NL NS NE A} {τ : MSL NT NR NP NL NS NE A}
    {ph : Option (Bool × Bool)} {y : KNSt NT NR NP NL NS NE}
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
    (hln : ∀ u, u < NT.val → Line (vector u))
    (hbt : ∀ (m : U16) (t : U8),
      ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val)
    (hdvt : ∀ u, u < NT.val → DV ti tables (vector u))
    (h1 : logic.sched.Sched.new NL σ1.b.cfg = ok σ1.b.kernel.sched)
    (hi1 : Inv ti tables hv pv vector σ1)
    (hpd1 : ∀ u, u < NT.val → (pv σ1.hw).pend (vector u) = true →
      rel σ1.b.kernel.sched u = 1)
    (h : JRB bi pr ti tables hv pv cv vector group
      (runParams3 NT.val tasks.val sites.val p windows.val L) (hkSrc NT.val) σ1 τ ph y) :
    y.x.k = τ.σ.b.kernel ∧
      (0 < y.x.pend i + y.x.run i → ∃ a, y.x.jl i = some a ∧ y.x.now < a + v.r.val) := by
  have hq0 : hkSrc NT.val < (runParams3 NT.val tasks.val sites.val p windows.val L).NQ := by
    show NT.val + (NT.val + (NT.val + NT.val)) < NT.val + (NT.val + (NT.val + (NT.val + 1)))
    omega
  have hj := (jrb_jr hbi hNT hq0 hl hvec htab hln hbt hdvt
    (rp2_EP_ge NT.val tasks.val sites.val p windows.val L) h1 hi1 hpd1 h).1
  exact property18N_machine hbi.ops tasks sites p any_fpu windows ds vs tss quiet L hall hlen hNT
    hsok hwl hprio hbud hDT hKd hL i v hvd hsched hl hvec htab hbt hdvt h1 hi1 hpd1 hj


end run

/-! ## The shells -/

section shells
variable {K E : Type} {bi : arch.bound.BudgetNext K} {pr : arch.cm4.entry.PendRead A}
  {ei : arch.cm4.ShellEnv E}

/-- What a shell's last step leaves of the hardware: nothing where the
core asked for the safe state, else what `hold_core` does. -/
def Last (bi : arch.bound.BudgetNext K) (pr : arch.cm4.entry.PendRead A)
    (ti : arch.cm4.entry.Tables T) (tables : T) (k : K) (hw1 hw' : A) (safe nested rearm : Bool) :
    Prop :=
  (safe = true ∧ hw' = hw1) ∨
    (safe = false ∧ arch.cm4.entry.hold_core bi pr ti k hw1 tables nested rearm = ok hw')

/-- **`irq_entry_shell` is the observation, the core and the last step**,
`nested` being that the entry was taken from Handler mode and `rearm`
that it is a dispatch vector's that dispatched nothing (`Rearms`). -/
theorem irq_shell_parts {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {ipsr psp control er : U32} {env : E} {plan : arch.cm4.entry.DispatchPlan}
    (h : arch.cm4.irq_entry_shell bi pr ti ei k hw tables s ipsr psp control er env
      = ok (plan, k', hw', s')) :
    ∃ k1 safe hw1 rr, arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst k hw = ok k1 ∧
      arch.cm4.entry.irq_entry_core bi.KernelOpsInst pr.KernelArchInst ti k1 hw tables s ipsr psp
        control er = ok ((plan, safe), k', hw1, s') ∧
      (safe = false → (rr = true ↔ Rearms ti tables ipsr plan)) ∧
      Last bi pr ti tables k' hw1 hw' safe (decide ((er &&& 8#u32) = 0#u32)) rr := by
  unfold arch.cm4.irq_entry_shell at h
  peel h
  all_goals first
    | exact ⟨_, _, _, false, by assumption, by assumption, fun e => absurd e (by simp_all),
        Or.inl ⟨by assumption, rfl⟩⟩
    | refine ⟨_, _, _, _, by assumption, by assumption, fun _ => ?_,
        Or.inr ⟨by simp_all, by assumption⟩⟩
  all_goals first
    | exact ⟨fun _ => ⟨by assumption, _, by assumption⟩, fun _ => rfl⟩
    | exact ⟨fun e => (by cases e), fun e => absurd e.1 (by assumption)⟩
    | (refine ⟨fun e => (by cases e), fun e => ?_⟩
       obtain ⟨_, t, ht⟩ := e
       unfold vecOf at ht
       simp_all)

theorem svc_shell_parts {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {frame frame' : Array U32 8#usize} {number : U8} {env : E} {hop : U32}
    (h : arch.cm4.svc_shell bi pr ti ei k hw tables s frame number env
      = ok (hop, k', hw', s', frame')) :
    ∃ k1 safe hw1, arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst k hw = ok k1 ∧
      arch.cm4.entry.svc_core bi.KernelOpsInst pr.KernelArchInst ti k1 hw tables s frame number
        = ok ((hop, safe), k', hw1, s', frame') ∧
      Last bi pr ti tables k' hw1 hw' safe false false := by
  unfold arch.cm4.svc_shell at h
  peel h
  all_goals first
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨by assumption, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨rfl, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inr ⟨by simp_all, by assumption⟩⟩

theorem epilogue_shell_parts {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {n : U32} {env : E} {r : U32 × U32 × U32 × U32}
    (h : arch.cm4.epilogue_shell bi pr ti ei k hw tables s n env = ok (r, k', hw', s')) :
    ∃ k1 safe hw1, arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst k hw = ok k1 ∧
      arch.cm4.entry.epilogue_core bi.KernelOpsInst pr.KernelArchInst ti k1 hw tables s n
        = ok ((r, safe), k', hw1, s') ∧
      Last bi pr ti tables k' hw1 hw' safe false false := by
  unfold arch.cm4.epilogue_shell at h
  peel h
  all_goals first
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨by assumption, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨rfl, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inr ⟨by simp_all, by assumption⟩⟩

theorem fault_shell_parts {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {kind : U8} {ink : Bool} {env : E} {hop : U32}
    (h : arch.cm4.fault_shell bi pr ti ei k hw tables s kind ink env = ok (hop, k', hw', s')) :
    ∃ k1 safe hw1, arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst k hw = ok k1 ∧
      arch.cm4.entry.fault_core bi.KernelOpsInst pr.KernelArchInst ti k1 hw tables s kind ink
        = ok ((hop, safe), k', hw1, s') ∧
      Last bi pr ti tables k' hw1 hw' safe false false := by
  unfold arch.cm4.fault_shell at h
  peel h
  all_goals first
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨by assumption, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inl ⟨rfl, rfl⟩⟩
    | exact ⟨_, _, _, by assumption, by assumption, Or.inr ⟨by simp_all, by assumption⟩⟩

/-- `svc_check_shell`: it changes nothing, or it is the observation, the
check's core and, where that ended a Job, the last step. -/
theorem svc_check_shell_parts {k k' : K} {hw hw' : A} {s s' : arch.cm4.plan.ArchState}
    {psp er : U32} {env : E} {o : Option U32}
    (h : arch.cm4.svc_check_shell bi pr ti ei k hw tables s psp er env = ok (o, k', hw', s')) :
    (o = none ∧ k' = k ∧ hw' = hw ∧ s' = s) ∨
    ∃ k1 r hw1, arch.cm4.entry.observe_core bi.KernelOpsInst pr.KernelArchInst k hw = ok k1 ∧
      arch.cm4.entry.svc_check_core bi.KernelOpsInst pr.KernelArchInst ti k1 hw tables s psp er
        = ok (r, k', hw1, s') ∧
      ((r = none ∧ o = none ∧ hw' = hw1) ∨ ∃ hop safe, r = some (hop, safe) ∧ o = some hop ∧
        Last bi pr ti tables k' hw1 hw' safe false false) := by
  unfold arch.cm4.svc_check_shell at h
  peel h
  all_goals first
    | exact Or.inl ⟨rfl, rfl, rfl, rfl⟩
    | exact Or.inr ⟨_, _, _, by assumption, by assumption, Or.inl ⟨rfl, rfl, rfl⟩⟩
    | exact Or.inr ⟨_, _, _, by assumption, by assumption,
        Or.inr ⟨_, _, rfl, rfl, Or.inl ⟨by assumption, rfl⟩⟩⟩
    | exact Or.inr ⟨_, _, _, by assumption, by assumption,
        Or.inr ⟨_, _, rfl, rfl, Or.inl ⟨rfl, rfl⟩⟩⟩
    | exact Or.inr ⟨_, _, _, by assumption, by assumption,
        Or.inr ⟨_, _, rfl, rfl, Or.inr ⟨by simp_all, by assumption⟩⟩⟩

end shells

end P18
