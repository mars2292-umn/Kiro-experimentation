import Sched.WorldMore
open Aeneas Aeneas.Std Result

/-! # What runs inside a stub's entry window (2026-12-16)

Between the exception entry that starts a stub and the stub's first
instruction (`cpsid i`) a more urgent exception may be taken: the window of
section 5.8a. `Sched/WorldMore.lean` proves one such nested entry harmless
to the stub it preempts. Here a window is whole:

- `WinRun`: what may run in a window: any number of interrupt entries, one
  after another, each with a window of its own in which the same may run,
  so to any depth; and observations of the time base. Every nested entry is
  called with the Handler-mode EXC_RETURN value, with any state its call
  returned (`h`) and any answer of the extracted core but the safe state.
- `Resumes`: the preempted stub goes on as it was: R0 to R12, both stack
  pointers, LR, CONTROL, and the main stack's bytes at and above its stack
  pointer, its own exception frame among them.
- `winrun_world`: after a window the Kernel's state and the cores' state
  have the invariant with no unwind planned, and the main stack agrees with
  the level records as before it; and the stub resumes.
- `winrun_psp`: no entry in a window dispatches or plans an unwind.

`StubReach` (`Sched/WorldTop.lean`) has a window as a step. A fault taken
in a window is none: `Sched/WindowFault.lean` proves that its core answers
the safe state. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel Stub

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {kv : K → Arch.KV} {okK : K → Prop}

/-- The machine state `b` gives the stub that was in state `a` back all it
uses. -/
structure Resumes (a b : M) : Prop where
  r : ∀ i, i ≤ 12 → b.r i = a.r i
  sp : b.sp = a.sp
  lr : b.lr = a.lr
  psp : b.psp = a.psp
  control : b.control = a.control
  mem : ∀ x, a.sp ≤ x → b.mem x = a.mem x

theorem Resumes.refl (a : M) : Resumes a a :=
  ⟨fun _ _ => rfl, rfl, rfl, rfl, rfl, fun _ _ => rfl⟩

theorem Resumes.trans {a b c : M} (h : Resumes a b) (h' : Resumes b c) : Resumes a c :=
  ⟨fun i hi => (h'.r i hi).trans (h.r i hi), h'.sp.trans h.sp, h'.lr.trans h.lr,
    h'.psp.trans h.psp, h'.control.trans h.control,
    fun x hx => (h'.mem x (by rw [h.sp]; exact hx)).trans (h.mem x hx)⟩

/-- A nested entry's stub from its first instruction, in state `e`, to the
exception return that resumes the handler with IPSR `ip`; `g` bytes were
stacked at its entry. -/
def nestRet (e h : M) (g ip : Int) (p c x p3 : Int) : M :=
  exc_return_handler (irq_return (irq_restore (irq_called e h p c x p3))) g ip

/-- **The stub a nested entry preempted resumes**, also where the nested
stub began in a state a window of its own gave back (`e`). -/
theorem nest_resumes (s hx h e : M) (n g p c x p3 : Int) (hg : 32 ≤ g)
    (he : Resumes (exc_enter_handler s n g hx) e) :
    Resumes s (nestRet e h g s.ipsr p c x p3) := by
  obtain ⟨u1, u2, u3, u4, u5, u6, _, _, _, _, u11⟩ := irq_restore_spec e h p c x p3
  have esp : e.sp = s.sp - g := he.sp
  have elr : e.lr = 0xFFFFFFF1 := he.lr
  have m : ∀ y, s.sp - g ≤ y → e.mem y = (exc_enter_handler s n g hx).mem y := he.mem
  have m0 : (exc_enter_handler s n g hx).mem (s.sp - g) = s.r 0 := by simp [exc_enter_handler]
  have m1 : (exc_enter_handler s n g hx).mem (s.sp - g + 4) = s.r 1 := by simp [exc_enter_handler]
  have m2 : (exc_enter_handler s n g hx).mem (s.sp - g + 8) = s.r 2 := by simp [exc_enter_handler]
  have m3 : (exc_enter_handler s n g hx).mem (s.sp - g + 12) = s.r 3 := by simp [exc_enter_handler]
  have m4 : (exc_enter_handler s n g hx).mem (s.sp - g + 16) = s.r 12 := by simp [exc_enter_handler]
  have m5 : (exc_enter_handler s n g hx).mem (s.sp - g + 20) = s.lr := by simp [exc_enter_handler]
  have mab : ∀ y, s.sp ≤ y → (exc_enter_handler s n g hx).mem y = s.mem y := by
    intro y hy
    simp only [exc_enter_handler]
    split_ifs <;> first | rfl | omega
  have er : ∀ i, i ≤ 12 → e.r i = (if i ≤ 3 ∨ i = 12 then hx.r i else s.r i) := he.r
  have u5' : (irq_restore (irq_called e h p c x p3)).control = s.control := by
    rw [u5]
    have hb : hasBit (0xFFFFFFF1 : Int) 0x10 = true := by decide
    have hc : e.control = s.control := he.control
    simp [entryControl, elr, hb, hc]
  have hpsp : e.psp = s.psp := he.psp
  rw [esp] at u1 u11
  unfold nestRet
  generalize irq_restore (irq_called e h p c x p3) = u at *
  refine ⟨?_, ?_, ?_, u4.trans hpsp, u5', ?_⟩
  · intro i hi
    show (if i = 0 then u.mem u.sp else if i = 1 then u.mem (u.sp + 4)
      else if i = 2 then u.mem (u.sp + 8) else if i = 3 then u.mem (u.sp + 12)
      else if i = 12 then u.mem (u.sp + 16) else u.r i) = s.r i
    split_ifs with h0 h1 h2 h3 h12
    · subst h0; rw [u1, u11 _ (by omega), m _ (by omega), m0]
    · subst h1; rw [u1, u11 _ (by omega), m _ (by omega), m1]
    · subst h2; rw [u1, u11 _ (by omega), m _ (by omega), m2]
    · subst h3; rw [u1, u11 _ (by omega), m _ (by omega), m3]
    · subst h12; rw [u1, u11 _ (by omega), m _ (by omega), m4]
    · rw [u6 i (by omega) (by omega), er i hi, if_neg (by omega)]
  · show u.sp + g = s.sp
    rw [u1]; omega
  · show u.mem (u.sp + 20) = s.lr
    rw [u1, u11 _ (by omega), m _ (by omega), m5]
  · intro y hy
    show u.mem y = s.mem y
    rw [u11 y (by omega), m y (by omega), mab y hy]

variable (ki ai ti) (kv okK) in
/-- **What runs in the window of a stub in state `s`**: from the Kernel,
the cores' state and the machine state at its entry instruction to those
when it goes on. -/
inductive WinRun (tables : T) : K → arch.cm4.plan.ArchState → M → K → arch.cm4.plan.ArchState →
    M → Prop
  /-- Nothing. -/
  | done (k : K) (st : arch.cm4.plan.ArchState) (s : M) : WinRun tables k st s k st s
  /-- The observation of the time base. -/
  | kernel {k k1 k' : K} {st st1 : arch.cm4.plan.ArchState} {s s1 : M}
      (hr : WinRun tables k st s k1 st1 s1) (hk : KE kv okK k' k1) : WinRun tables k st s k' st1 s1
  /-- One interrupt entry more: the exception entry stacks `g` bytes, the
  nested stub's own window runs (`hin`), then its core and the rest of the
  stub, to the exception return. -/
  | irq {k k1 k2 k' : K} {st st1 st2 st' : arch.cm4.plan.ArchState} {s s1 e : M}
      (hr : WinRun tables k st s k1 st1 s1) (n g : Int) (hx h : M) (hg : 32 ≤ g)
      (hin : WinRun tables k1 st1 (exc_enter_handler s1 n g hx) k2 st2 e)
      {hw hw' : A} {ipsr psp control : U32} {plan : arch.cm4.entry.DispatchPlan}
      (hc : arch.cm4.entry.irq_entry_core ki ai ti k2 hw tables st2 ipsr psp control 4294967281#u32
        = ok ((plan, false), k', hw', st')) :
      WinRun tables k st s k' st' (nestRet e h g s1.ipsr plan.psp.val plan.control.val
        plan.exc_return.val plan.hop.val)

theorem winrun_resumes {tables : T} {k k' : K} {st st' : arch.cm4.plan.ArchState} {s s' : M}
    (h : WinRun ki ai ti kv okK tables k st s k' st' s') : Resumes s s' := by
  induction h with
  | done => exact Resumes.refl _
  | kernel _ _ ih => exact ih
  | irq _ n g hx h hg _ _ ih ihin => exact ih.trans (nest_resumes _ hx h _ n g _ _ _ _ hg ihin)

/-- **An entry in a window plans neither a dispatch nor an unwind**: the
nested stub returns as entered, the one path `WinRun` gives it. -/
theorem winrun_psp [KSpecD ki kv okK] {k k' : K} {hw hw' : A} {tables : T}
    {st st' : arch.cm4.plan.ArchState} {ipsr psp control : U32}
    {plan : arch.cm4.entry.DispatchPlan} (hok : okK k) (hai : AI kv k st 0)
    (hc : arch.cm4.entry.irq_entry_core ki ai ti k hw tables st ipsr psp control 4294967281#u32
      = ok ((plan, false), k', hw', st')) : plan.psp = 0#u32 ∧ plan.hop = 0#u32 := by
  obtain ⟨_, hb8, hhop8⟩ := irq_entry_core_ir hok hai hc
  constructor
  · by_contra hne
    exact hb8 hne handler_lr_bit8
  · by_contra hne
    exact hhop8 rfl hne handler_lr_bit8

/-- **A window keeps the cores' invariant and the main stack's agreement
with the level records**, whatever ran in it, and the stub resumes. -/
theorem winrun_world [KSpecD ki kv okK] {tables : T} {k k' : K}
    {st st' : arch.cm4.plan.ArchState} {s s' : M}
    (h : WinRun ki ai ti kv okK tables k st s k' st' s') :
    ∀ {g0 : Int} {ws : List (Nat × Stub.Frame)} {tp : Bool}, 0 ≤ g0 → okK k → AI kv k st 0 →
      World st.levels s.mem (s.sp + g0) ws tp →
      okK k' ∧ AI kv k' st' 0 ∧ World st'.levels s'.mem (s'.sp + g0) ws tp := by
  induction h with
  | done => exact fun _ hok hai hw => ⟨hok, hai, hw⟩
  | kernel _ hk ih =>
    intro g0 ws tp hg0 hok hai hw
    obtain ⟨hok1, hai1, hw1⟩ := ih hg0 hok hai hw
    obtain ⟨hok', hai'⟩ := kentry0 (ki := ki) hk.kr (fun h => (hk h).2.2) (Frame.refl _) hok1 hai1
    exact ⟨hok', hai', hw1⟩
  | @irq k k1 k2 k' st st1 st2 st' s s1 e hr n g hx h hg hin hwd hwd' ipsr psp control plan hc ih ihin =>
    intro g0 ws tp hg0 hok hai hw
    obtain ⟨hok1, hai1, hw1⟩ := ih hg0 hok hai hw
    have mab : ∀ x, s1.sp ≤ x → (exc_enter_handler s1 n g hx).mem x = s1.mem x := by
      intro x hx'
      simp only [exc_enter_handler]
      split_ifs <;> first | rfl | omega
    have hb : (exc_enter_handler s1 n g hx).sp + (g + g0) = s1.sp + g0 := by
      show s1.sp - g + (g + g0) = _; omega
    obtain ⟨hok2, hai2, hw2⟩ := ihin (g0 := g + g0) (by omega) hok1 hai1
      (by rw [hb]; exact hw1.mem_ext (fun x hx' => mab x (by omega)))
    have hre := winrun_resumes hin
    have hes : e.sp = s1.sp - g := hre.sp
    have hrs := nest_resumes s1 hx h e n g plan.psp.val plan.control.val plan.exc_return.val
      plan.hop.val hg hre
    obtain ⟨p1, p2⟩ := winrun_psp hok2 hai2 hc
    obtain ⟨hok', hai'⟩ := irq_entry_core_keeps hok2 hai2 hc
    obtain ⟨hir, _, _⟩ := irq_entry_core_ir hok2 hai2 hc
    have hv : plan.hop.val = 0 := by rw [p2]; rfl
    rw [hv] at hai'
    refine ⟨hok', hai', ?_⟩
    rw [hrs.sp]
    have hb2 : e.sp + (g + g0) = s1.sp + g0 := by rw [hes]; omega
    rw [hb2] at hw2
    refine (hw2.mem_ext fun x hx' => ?_).levels_eq (hir.1 p1)
    rw [hrs.mem x (by omega), hre.mem x (by show s1.sp - g ≤ x; omega), mab x (by omega)]

end P18
