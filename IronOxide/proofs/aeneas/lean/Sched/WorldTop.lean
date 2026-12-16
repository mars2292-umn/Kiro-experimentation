import Sched.SvcFrameApart
import Sched.WindowStub
open Aeneas Aeneas.Std Result

/-! # The main stack from its top, and what a supervisor call interrupts (2026-12-15)

`svc_stub_world_tab` (`Sched/SvcFrameApart.lean`) shows that the reply a
supervisor call writes into a Job's frame touches nothing of the main
stack. It took two premises that the agreement `World` could not give:

1. the main stack's bytes in use lie inside the Kernel's RAM: `World` says
   where the register records begin and not where they end;
2. a supervisor call taken from Thread mode on the process stack was
   issued while a Job executed: `World` says that a level is active only
   if Thread mode is on the process stack, not the converse.

Both are invariants of the stubs' runs, stated here as `WorldT`, which
adds to `World`:

- `top_eq`: the records reach from the base to one fixed address `top`, the
  main stack pointer of the idle activity (a dispatch over it records the
  frame the exception entry put there as the record's gap);
- `conv`: Thread mode on the process stack has a record below it;
- `old`: the oldest record was pushed over the main stack (the idle
  activity), so the unwind of the last level returns there;
- `size`: a record is at most `R` bytes and its gap at most `G`.

`worldT_boot`, `worldT_dispatch`, `worldT_round` and `WorldT.of_world` (an
entry that pushes and pops nothing) show that every step of the stubs
keeps it. `StubReach` is the states those steps reach from the idle activity
with no level active: Kernel-level handlers, dispatches, the rounds of
`rsk_unwind`, observations, what is nested in a stub's entry window
(5.8a; since 2026-12-16), and Thread mode running in between, which is
taken to leave the main stack's bytes in use as they are (the Jobs by the
MPU's decision, HW-09 and A6; the idle activity executes `wfi` and
nothing else). `stub_reach_inv`: each such state has the cores' invariant and
`WorldT`, with no premise of it.

From it, for a supervisor call in a reachable state:

- `worldT_room`: the bytes in use and the two words the stub pushes lie in
  `top - (n * R + G + 8) .. top`, `n` the number of levels in use;
- `worldT_job`: if it was taken on the process stack, a Job executes
  (`current_partition` is not 255);
- `svc_stub_world_run`: `svc_stub_world_tab` with neither premise. The
  Kernel's check is asked of the two words the stub hands the Rust half
  (R0 and R1 at the call), which are the process stack pointer and the
  EXC_RETURN value of this entry (`svc_stub`).

What is left is two numbers of the binary: the Kernel's RAM holds `top`,
and has `n * R + G + 8` bytes below it. `room_of_bound` gets the second
from the Link_Checker's verified bound (`bound_v::msp_value`).
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic Stub

variable {K A T : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {kv : K → Arch.KV} {okK : K → Prop}

/-- The agreement of the main stack with the level records, from the base
to the top. -/
structure WorldT (R G : Int) (top : Int) (lv : LA) (mem : Int → Int) (base : Int)
    (ws : List (Nat × Stub.Frame)) (tp : Bool) : Prop where
  world : World lv mem base ws tp
  top_eq : base + framesLen (ws.map Prod.snd) = top
  conv : tp = true → ws ≠ []
  old : ∀ x, ws.getLast? = some x → ¬ thr lv x.1
  size : ∀ x ∈ ws, frameSize x.2 ≤ R ∧ x.2.gap ≤ G

variable {R G top : Int}

/-- The records of a world with the same registers name the same EXC_RETURN
values, whatever the level records are now. -/
theorem world_exc {lv lv' : LA} :
    ∀ {ws : List (Nat × Stub.Frame)}, WOk lv ws → WOk lv' ws → ∀ x ∈ ws,
      excOf lv' x.1 = excOf lv x.1 := by
  intro ws
  induction ws with
  | nil => intro _ _ x hx; cases hx
  | cons y ys ih =>
    intro h h' x hx
    rcases List.mem_cons.mp hx with rfl | hx
    · exact h'.1.2.symm.trans h.1.2
    · exact ih h.2.2 h'.2.2 x hx

/-- An entry that pushes and pops nothing keeps it. -/
theorem WorldT.of_world {lv lv' : LA} {m m' : Int → Int} {base : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} (h : WorldT R G top lv m base ws tp)
    (hw : World lv' m' base ws tp) : WorldT R G top lv' m' base ws tp := by
  refine ⟨hw, h.top_eq, h.conv, fun x hx ht => h.old x hx ?_, h.size⟩
  have e := world_exc h.world.ok hw.ok x (List.mem_of_getLast? hx)
  unfold thr at ht ⊢
  rw [← e]; exact ht

/-- The idle activity with no level active, before the first dispatch. -/
theorem worldT_boot {lv : LA} {m : Int → Int} (h : ∀ l, (lvOf lv).act l = false) :
    WorldT R G top lv m top [] false :=
  ⟨⟨trivial, List.Pairwise.nil, fun l => by rw [h l]; simp, trivial, fun h => absurd rfl h⟩,
    by simp [framesLen], fun h => (by cases h), fun x hx => by simp at hx, fun x hx => by cases hx⟩

/-- `hwEntry` with the size of the frame an entry puts on the main stack. -/
def hwEntryT (G : Int) (lr g : Int) (tp : Bool) : Prop := hwEntry lr g tp ∧ g ≤ G

/-- **A dispatch**: one record more, built from the entry's registers,
below the same top. -/
theorem worldT_dispatch {lv lv' : LA} {m m' : Int → Int} {s : M} {g sp' : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} {level : Nat} (hR : 104 ≤ R)
    (h : WorldT R G top lv m (s.sp + g) ws tp) (he : hwEntryT G s.lr g tp)
    (h8 : hasBit s.lr 8 = true) (hsp : sp' = s.sp - frameSize (entryFrame s g))
    (hw : World lv' m' sp' ((level, entryFrame s g) :: ws) true) :
    WorldT R G top lv' m' sp' ((level, entryFrame s g) :: ws) true := by
  refine ⟨hw, ?_, fun _ => by simp, fun x hx => ?_, fun x hx => ?_⟩
  · have := h.top_eq
    simp only [List.map_cons, framesLen]
    rw [hsp]
    show _ + (_ + g + _) = _
    omega
  · cases hws : ws with
    | nil =>
      rw [hws] at hx
      simp only [List.getLast?_singleton, Option.some.injEq] at hx
      subst hx
      have hexc : excOf lv' level = s.lr := hw.ok.1.2.symm
      rintro ⟨_, h4⟩
      rw [hexc] at h4
      exact h.conv ((he.1.2.1 h8).mp h4) hws
    | cons y ys =>
      rw [hws] at hx
      rw [List.getLast?_cons_cons, ← hws] at hx
      have e := world_exc h.world.ok hw.ok.2.2 x (List.mem_of_getLast? hx)
      intro ht
      apply h.old x hx
      unfold thr at ht ⊢
      rw [← e]; exact ht
  · rcases List.mem_cons.mp hx with rfl | hx
    · refine ⟨?_, he.2⟩
      unfold frameSize
      split <;> omega
    · exact h.size x hx

/-- **A round of `rsk_unwind`**: the topmost record less, below the same
top; and when it was the last, Thread mode is back on the main stack. -/
theorem worldT_round {lv lv' : LA} {m m' : Int → Int} {sp sp' : Int} {level : Nat}
    {f : Stub.Frame} {rest : List (Nat × Stub.Frame)} {tp : Bool} {e : Int}
    (h : WorldT R G top lv m sp ((level, f) :: rest) tp) (hsp : sp' = sp + frameSize f)
    (he : f.regs 9 = e)
    (hw : World lv' m' (sp' + f.gap) rest (hasBit e 8 && hasBit e 4)) :
    WorldT R G top lv' m' (sp' + f.gap) rest (hasBit e 8 && hasBit e 4) := by
  have hexc : excOf lv level = e := h.world.ok.1.2.symm.trans he
  refine ⟨hw, ?_, fun ht hr => ?_, fun x hx => ?_, fun x hx => h.size x (List.mem_cons_of_mem _ hx)⟩
  · have := h.top_eq
    simp only [List.map_cons, framesLen] at this
    rw [hsp]; omega
  · subst hr
    apply h.old (level, f) rfl
    simp only [Bool.and_eq_true] at ht
    unfold thr
    rw [hexc]; exact ht
  · cases hr : rest with
    | nil => rw [hr] at hx; simp at hx
    | cons y ys =>
      have hx' : ((level, f) :: rest).getLast? = some x := by
        rw [hr, List.getLast?_cons_cons, ← hr]; exact hx
      have e' := world_exc h.world.ok.2.2 hw.ok x (List.mem_of_getLast? hx)
      intro ht
      apply h.old x hx'
      unfold thr at ht ⊢
      rw [← e']; exact ht

/-! ## What it says at an entry -/

/-- The records' length: `R` each, and the one gap, under the oldest. -/
theorem wok_len {lv : LA} (hG : 0 ≤ G) : ∀ (ws : List (Nat × Stub.Frame)),
    WOk lv ws → (∀ x ∈ ws, frameSize x.2 ≤ R ∧ x.2.gap ≤ G) →
    framesLen (ws.map Prod.snd) ≤ ws.length * R + G := by
  intro ws
  induction ws with
  | nil => intro _ _; simp [framesLen]; exact hG
  | cons x rest ih =>
    intro h hs
    obtain ⟨_, hgap, hrest⟩ := h
    have hx := hs x List.mem_cons_self
    have hi := ih hrest (fun y hy => hs y (List.mem_cons_of_mem _ hy))
    have e : (((x :: rest).length : Nat) : Int) * R = (rest.length : Int) * R + R := by
      simp only [List.length_cons, Nat.cast_add, Nat.cast_one]; ring
    rw [e]
    simp only [List.map_cons, framesLen]
    cases rest with
    | nil => simp [framesLen]; omega
    | cons y ys =>
      have := (hgap (by simp)).1
      omega

/-- As many records as there are levels in use, at most: `Ls` is any list
that holds every level with an active record. -/
theorem WorldT.count {lv : LA} {m : Int → Int} {base : Int} {ws : List (Nat × Stub.Frame)}
    {tp : Bool} (h : WorldT R G top lv m base ws tp) {Ls : List Nat}
    (hL : ∀ l, (lvOf lv).act l = true → l ∈ Ls) : ws.length ≤ Ls.length := by
  have hnd : (ws.map Prod.fst).Nodup := by
    rw [List.Nodup, List.pairwise_map]
    exact h.world.desc.imp (fun hab => by omega)
  have := (List.subperm_of_subset hnd (fun l hl => hL l ((h.world.act l).mpr hl))).length_le
  simpa using this

/-- Every active level is the Priority of a Task. -/
theorem act_prio {k : K} {s : arch.cm4.plan.ArchState} {n : Nat} (hai : AI kv k s n)
    {Ls : List Nat} (hL : ∀ t, (kv k).prio t ≠ 0 → (kv k).prio t ∈ Ls) :
    ∀ l, (lvOf s.levels).act l = true → l ∈ Ls := by
  intro l hl
  obtain ⟨r1, _, _, r4, _⟩ := hai.1.1 l hl
  rw [← r4]
  exact hL _ (by omega)

/-- **The main stack at a supervisor call**: from the two words the stub
pushes to the end of the records, all of it lies in the `n * R + G + 8`
bytes below `top`. -/
theorem worldT_room {lv : LA} {m : Int → Int} {s : M} {g : Int} {ws : List (Nat × Stub.Frame)}
    {tp : Bool} (hR : 0 ≤ R) (hG : 0 ≤ G) (h : WorldT R G top lv m (s.sp + g) ws tp)
    (he : hwEntryT G s.lr g tp) (h8 : hasBit s.lr 8 = true) (h4 : hasBit s.lr 4 = true)
    {Ls : List Nat} (hL : ∀ l, (lvOf lv).act l = true → l ∈ Ls) :
    top - (Ls.length * R + G + 8) ≤ s.sp - 8 ∧
      s.sp + g + framesLen (ws.map Prod.snd) = top := by
  have hlen := wok_len hG ws h.world.ok h.size
  have hc : (ws.length : Int) ≤ Ls.length := by exact_mod_cast h.count hL
  have hm : (ws.length : Int) * R ≤ Ls.length * R := Int.mul_le_mul_of_nonneg_right hc hR
  have hg := he.1.2.2.1 h8 h4
  have ht := h.top_eq
  exact ⟨by omega, ht⟩

/-- **A supervisor call from the process stack was issued while a Job
executed.** -/
theorem worldT_job {k : K} {s : arch.cm4.plan.ArchState} {n : Nat} {m : Int → Int} {base : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} {lr g : Int} (hai : AI kv k s n)
    (h : WorldT R G top s.levels m base ws tp) (he : hwEntryT G lr g tp)
    (h8 : hasBit lr 8 = true) (h4 : hasBit lr 4 = true) : s.current_partition ≠ 255#u8 := by
  have hne := h.conv ((he.1.2.1 h8).mp h4)
  obtain ⟨x, rest, rfl⟩ := List.exists_cons_of_ne_nil hne
  have ha : (lvOf s.levels).act x.1 = true := (h.world.act x.1).mpr (by simp)
  have htop : Arch.IsTop (lvOf s.levels) x.1 := by
    refine ⟨ha, fun j hj => ?_⟩
    cases hj' : (lvOf s.levels).act j with
    | false => rfl
    | true =>
      exfalso
      have hin := (h.world.act j).mp hj'
      simp only [List.map_cons, List.mem_cons] at hin
      rcases hin with e | hin
      · omega
      · obtain ⟨y, hy, e⟩ := List.mem_map.mp hin
        have := (List.pairwise_cons.mp h.world.desc).1 y hy
        omega
  have hcp := hai.1.2.2.2.2 x.1 htop
  obtain ⟨_, _, _, _, _, _, r7, r8, _⟩ := hai.1.1 x.1 ha
  intro e
  apply r8
  rw [r7, ← hcp, e]
  rfl

theorem bit4_u32 {x : U32} (h : hasBit (x.val : Int) 4 = true) : x &&& 4#u32 ≠ 0#u32 := by
  intro e
  rw [hasBit_u32] at h
  have : (x &&& 4#u32).val = 0 := by rw [e]; rfl
  rw [UScalar.val_and] at this
  simp at h
  exact h (by simpa using this)

/-- The two words the stub hands the Rust half. -/
theorem svc_words (s : M) :
    (svc_to_call s).r 0 = (if hasBit s.lr 4 = true then s.psp else s.sp) ∧
    (svc_to_call s).r 1 = s.lr := by
  cases hb4 : hasBit s.lr 4 <;>
    simp [svc_to_call, i_tst_lr, i_mrs_msp_eq, i_mrs_psp_ne, i_mov_r_lr, i_push_r4_lr, setr, hb4]

/-- **The frame of a supervisor call whose check passed lies apart from the
main stack**, in every state with `WorldT`. The check is asked of the two
words the stub hands the Rust half. -/
theorem svc_frame_apart_run {k kc kc' : K} {hc hc' : A} {tables : T}
    {st st' : arch.cm4.plan.ArchState} {n : Nat} {psp exc : U32} {s : M} {g : Int}
    {ws : List (Nat × Stub.Frame)} {tp : Bool} {kb ke : Nat} {Ls : List Nat}
    (hR : 0 ≤ R) (hG : 0 ≤ G) (hai : AI kv k st n)
    (h : WorldT R G top st.levels s.mem (s.sp + g) ws tp) (he : hwEntryT G s.lr g tp)
    (h8 : hasBit s.lr 8 = true) (hsa : StackApart ti tables kb ke)
    (hL : ∀ t, (kv k).prio t ≠ 0 → (kv k).prio t ∈ Ls)
    (hlo : (kb : Int) + (Ls.length * R + G + 8) ≤ top) (hhi : top ≤ ke)
    (hpsp : (psp.val : Int) = (svc_to_call s).r 0) (hexc : (exc.val : Int) = (svc_to_call s).r 1)
    (hchk : arch.cm4.entry.svc_check_core ki ai ti kc hc tables st psp exc
      = ok (none, kc', hc', st')) (h4 : hasBit s.lr 4 = true) :
    s.psp + 32 ≤ s.sp - 8 ∨ s.sp + g + framesLen (ws.map Prod.snd) ≤ s.psp := by
  obtain ⟨w0, w1⟩ := svc_words s
  rw [w0, ite_eq_left h4] at hpsp
  rw [w1] at hexc
  obtain ⟨r1, r2⟩ := worldT_room hR hG h he h8 h4 (act_prio hai hL)
  have hbit : exc &&& 4#u32 ≠ 0#u32 := bit4_u32 (by rw [hexc]; exact h4)
  have := svc_frame_apart_tab hsa hchk hbit (worldT_job hai h he h8 h4)
    (lo := s.sp - 8) (hi := s.sp + g + framesLen (ws.map Prod.snd)) (by omega) (by omega)
  rw [hpsp] at this
  exact this

/-! ## The states the stubs reach -/

theorem dispatch_job_no_hop {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_job_core ki ai ti k hw tables s n t psp control exc_return
      = ok ((plan, safe), k', hw', s')) : plan.hop = 0#u32 := by
  unfold arch.cm4.entry.dispatch_job_core at h
  peel h
  all_goals rfl

theorem dispatch_vector_no_hop {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {n : U16} {t : U8} {psp control exc_return : U32}
    {plan : arch.cm4.entry.DispatchPlan} {safe : Bool}
    (h : arch.cm4.entry.dispatch_vector_core ki ai ti k hw tables s n t psp control exc_return
      = ok ((plan, safe), k', hw', s')) (hp : plan.psp ≠ 0#u32) : plan.hop = 0#u32 := by
  unfold arch.cm4.entry.dispatch_vector_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | exact dispatch_job_no_hop h
    | rfl
    | exact absurd rfl hp

/-- A dispatch plans no unwind. -/
theorem dispatch_no_hop {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {ipsr psp control exc_return : U32}
    {plan : arch.cm4.entry.DispatchPlan}
    (h : arch.cm4.entry.irq_entry_core ki ai ti k hw tables s ipsr psp control exc_return
      = ok ((plan, false), k', hw', s')) (hp : plan.psp ≠ 0#u32) : plan.hop = 0#u32 := by
  unfold arch.cm4.entry.irq_entry_core at h
  simp only [arch.cm4.entry.WINDOW_DEFER, ↓reduceIte] at h
  peel h
  all_goals first
    | rfl
    | exact absurd rfl hp
    | exact dispatch_vector_no_hop (by assumption) hp

variable (ki ai ti) (kv okK) in
/-- The states the stubs' runs reach: the Kernel, the cores' state, the
unwind plan `n` (0 but at the head of `rsk_unwind`), the memory, the main
stack pointer of the thread below (`base`), the frames the entries of the
active levels put on the main stack (`gs`, the topmost level first) and
whether Thread mode is on the process stack. Each step is one run of a
stub whose Rust half answers as the extracted core does, without the safe
state; the answers are the cores' and the machine state a call returned
is any (`h`). -/
inductive StubReach (tables : T) (G top : Int) : K → arch.cm4.plan.ArchState → Nat → (Int → Int) →
    Int → List Int → Bool → Prop
  /-- The idle activity, no level active. -/
  | boot {k st m} (hok : okK k) (hai : AI kv k st 0) (h : ∀ l, (lvOf st.levels).act l = false) :
      StubReach tables G top k st 0 m top [] false
  /-- Thread mode runs; the main stack's bytes in use are as they were. -/
  | thread {k st m m' base gs tp} (h : StubReach tables G top k st 0 m base gs tp)
      (hm : ∀ x, base ≤ x → x < top → m' x = m x) : StubReach tables G top k st 0 m' base gs tp
  /-- A step of the Kernel outside the cores that ends no Job and
  dispatches none (the observation of the time base). -/
  | kernel {k k' st m base gs tp} (h : StubReach tables G top k st 0 m base gs tp)
      (hk : KE kv okK k' k) : StubReach tables G top k' st 0 m base gs tp
  /-- The entry window of a stub in state `s`, with any number of nested
  interrupt entries to any depth (`Sched/WindowStub.lean`, 2026-12-16).
  The stub goes on in `s'`: the step it then makes is one of those below,
  from `s'`. -/
  | window {k k' st st' gs tp} (s s' : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (hg : 0 ≤ g)
      (hw : WinRun ki ai ti kv okK tables k st s k' st' s') :
      StubReach tables G top k' st' 0 s'.mem (s'.sp + g) gs tp
  /-- `rsk_irq_entry`, a dispatch. -/
  | dispatch {k k' st st' gs tp} {hw hw' : A} {ipsr psp control exc : U32}
      {plan : arch.cm4.entry.DispatchPlan} (s h : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (hlr : s.lr = (exc.val : Int))
      (hc : arch.cm4.entry.irq_entry_core ki ai ti k hw tables st ipsr psp control exc
        = ok ((plan, false), k', hw', st')) (hp : plan.psp ≠ 0#u32) :
      StubReach tables G top k' st' plan.hop.val
        (irq_dispatch (irq_clear (irq_called s h plan.psp.val plan.control.val
          plan.exc_return.val plan.hop.val))).mem
        (irq_dispatch (irq_clear (irq_called s h plan.psp.val plan.control.val
          plan.exc_return.val plan.hop.val))).sp (g :: gs) true
  /-- `rsk_irq_entry`, no dispatch. -/
  | irq {k k' st st' gs tp} {hw hw' : A} {ipsr psp control exc : U32}
      {plan : arch.cm4.entry.DispatchPlan} (s h : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (hlr : s.lr = (exc.val : Int))
      (hc : arch.cm4.entry.irq_entry_core ki ai ti k hw tables st ipsr psp control exc
        = ok ((plan, false), k', hw', st')) (hp : plan.psp = 0#u32) :
      StubReach tables G top k' st' plan.hop.val
        (irq_restore (irq_called s h plan.psp.val plan.control.val plan.exc_return.val
          plan.hop.val)).mem (s.sp + g) gs tp
  /-- `rsk_svc_entry`, the call served: the check passed on the two words
  the stub hands the Rust half. -/
  | svc {k k' kc kc' st sc st' gs tp} {hw hw' hc hc' : A} {psp exc hop : U32}
      {frame frame' : Array U32 8#usize} {number : U8} (s h : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (h8 : hasBit s.lr 8 = true)
      (hpsp : (psp.val : Int) = (svc_to_call s).r 0) (hexc : (exc.val : Int) = (svc_to_call s).r 1)
      (hchk : arch.cm4.entry.svc_check_core ki ai ti kc hc tables st psp exc
        = ok (none, kc', hc', sc))
      (hcore : arch.cm4.entry.svc_core ki ai ti k hw tables st frame number
        = ok ((hop, false), k', hw', st', frame')) :
      StubReach tables G top k' st' hop.val
        (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0) hop.val)).mem
        (s.sp + g) gs tp
  /-- `rsk_svc_entry`, the check refused the frame: nothing is written
  through it (`call_ret`). -/
  | svcRefused {k k' st st' gs tp} {hw hw' : A} {psp exc hop : U32} (s h : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (h8 : hasBit s.lr 8 = true)
      (hchk : arch.cm4.entry.svc_check_core ki ai ti k hw tables st psp exc
        = ok (some (hop, false), k', hw', st')) :
      StubReach tables G top k' st' hop.val
        (kentry_after_call (call_ret (svc_to_call s) h hop.val)).mem (s.sp + g) gs tp
  /-- `rsk_busfault_entry`, `rsk_usagefault_entry`. -/
  | fault {k k' st st' gs tp} {hw hw' : A} {hop : U32} {kind : U8} {inK : Bool} (s h : M) (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (h8 : hop.val ≠ 0 → hasBit s.lr 8 = true)
      (hc : arch.cm4.entry.fault_core ki ai ti k hw tables st kind inK
        = ok ((hop, false), k', hw', st')) :
      StubReach tables G top k' st' hop.val
        (kentry_after_call (call_ret (fault_to_call s) h hop.val)).mem (s.sp + g) gs tp
  /-- `rsk_memmanage_entry`. -/
  | memmanage {k k' st st' gs tp} {hw hw' : A} {hop : U32} {kind : U8} {inK : Bool} (s h : M)
      (g : Int)
      (hr : StubReach tables G top k st 0 s.mem (s.sp + g) gs tp) (he : hwEntryT G s.lr g tp)
      (h8 : hop.val ≠ 0 → hasBit s.lr 8 = true)
      (hc : arch.cm4.entry.fault_core ki ai ti k hw tables st kind inK
        = ok ((hop, false), k', hw', st')) :
      StubReach tables G top k' st' hop.val
        (kentry_after_call (call_ret (mm_to_call s) h hop.val)).mem (s.sp + g) gs tp
  /-- A round of `rsk_unwind`: the exception return it leads to, or the
  next round, finds the main stack above the record's gap. -/
  | round {k k' st st' gs tp} {hw hw' : A} {n p c e nx : U32} {hop : Nat} (m h : M) (g : Int)
      (hr : StubReach tables G top k st hop m.mem m.sp (g :: gs) tp) (hhop : hop ≠ 0)
      (hn : (UScalar.cast .U16 (n &&& 511#u32)).val = hop)
      (hc : arch.cm4.entry.epilogue_core ki ai ti k hw tables st n
        = ok ((((p, c, e, nx), false), k', hw', st'))) :
      StubReach tables G top k' st' nx.val (unwind_round m h p.val c.val e.val nx.val).mem
        ((unwind_round m h p.val c.val e.val nx.val).sp + g) gs
        (hasBit (e.val : Int) 8 && hasBit (e.val : Int) 4)

/-- What the binary gives: the stack regions apart from `kb..ke`, every
Priority of the configuration among `Ls`, and the main stack's room. -/
structure MspRoom (ti : arch.cm4.entry.Tables T) (tables : T) (R G top : Int) (kb ke : Nat)
    (nl : Nat) : Prop where
  apart : StackApart ti tables kb ke
  low : (kb : Int) + (nl * R + G + 8) ≤ top
  high : top ≤ ke
  recs : 104 ≤ R
  gap : 0 ≤ G

theorem svc_refused_mem (s h : M) (hop : Int) :
    ∀ x, s.sp ≤ x → (kentry_after_call (call_ret (svc_to_call s) h hop)).mem x = s.mem x := by
  intro x hx
  cases hb : hasBit s.lr 4 <;>
    (simp only [kentry_after_call, i_pop_r4_lr, call_ret, call, setr, svc_to_call, i_push_r4_lr,
      i_mov_r_lr, i_mrs_psp_ne, i_mrs_msp_eq, i_tst_lr, hb]
     simp
     split_ifs <;> first | rfl | omega)

set_option maxHeartbeats 2000000 in
/-- **Every state the stubs reach has the cores' invariant and the main
stack from its base to its top.** -/
theorem stub_reach_inv [KSpecD ki kv okK] {tables : T} {kb ke : Nat} {Ls : List Nat}
    (hroom : MspRoom ti tables R G top kb ke Ls.length)
    (hL : ∀ k, okK k → ∀ t, (kv k).prio t ≠ 0 → (kv k).prio t ∈ Ls)
    {k : K} {st : arch.cm4.plan.ArchState} {n : Nat} {m : Int → Int} {base : Int} {gs : List Int}
    {tp : Bool} (hr : StubReach ki ai ti kv okK tables G top k st n m base gs tp) :
    okK k ∧ AI kv k st n ∧ ∃ ws, WorldT R G top st.levels m base ws tp ∧
      ws.map (fun x => x.2.gap) = gs := by
  have hR0 : 0 ≤ R := by have := hroom.recs; omega
  induction hr with
  | boot hok hai h => exact ⟨hok, hai, [], worldT_boot h, rfl⟩
  | thread _ hm ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    refine ⟨hok, hai, ws, hw.of_world (hw.world.mem_ext_in fun x h1 h2 => hm x h1 ?_), hg⟩
    rw [hw.top_eq] at h2; exact h2
  | kernel _ hk ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai'⟩ := kentry0 (ki := ki) hk.kr (fun h => (hk h).2.2) (Frame.refl _) hok hai
    exact ⟨hok', hai', ws, hw, hg⟩
  | window s s' g _ hg0 hwin ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', hw'⟩ := winrun_world hwin hg0 hok hai hw.world
    rw [(winrun_resumes hwin).sp] at hw' ⊢
    exact ⟨hok', hai', ws, hw.of_world hw', hg⟩
  | dispatch s h g _ he hlr hc hp ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨_, hb8, _⟩ := irq_entry_core_ir hok hai hc
    obtain ⟨hok', hai', hd, _⟩ := irq_stub_world s h hok hai hw.world he.1 hlr hc
    obtain ⟨level, hw'⟩ := hd hp
    obtain ⟨_, _, _, _, _, d6, _⟩ := irq_dispatch_spec s h _ _ _ _ g he.1.1
    exact ⟨hok', hai', _, worldT_dispatch hroom.recs hw he
      (by rw [hlr]; exact hasBit8 (hb8 hp)) d6 hw', by simp [entryFrame, hg]⟩
  | irq s h g _ he hlr hc hp ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', _, hn⟩ := irq_stub_world s h hok hai hw.world he.1 hlr hc
    exact ⟨hok', hai', ws, hw.of_world (hn hp).1, hg⟩
  | svc s h g _ he h8 hpsp hexc hchk hcore ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', w, _⟩ := svc_stub_world s h hok hai hw.world he.1 h8
      (svc_frame_apart_run hR0 hroom.gap hai hw he h8 hroom.apart (hL _ hok) hroom.low hroom.high
        hpsp hexc hchk) hcore
    exact ⟨hok', hai', ws, hw.of_world w, hg⟩
  | svcRefused s h g _ he h8 hchk ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai'⟩ := svc_check_core_keeps hok hai hchk
    obtain ⟨_, _, _, hw1, hsv, _⟩ := svc_check_core_some hchk
    have hg0 := he.1.1
    exact ⟨hok', hai', ws, hw.of_world ((hw.world.mem_ext fun x hx =>
      svc_refused_mem s h _ x (by omega)).levels_eq (stack_violation_core_frame hsv).1), hg⟩
  | fault s h g _ he h8 hc ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', w, _⟩ := fault_stub_world s h hok hai hw.world he.1 hc h8
    exact ⟨hok', hai', ws, hw.of_world w, hg⟩
  | memmanage s h g _ he h8 hc ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', w, _⟩ := mm_stub_world s h hok hai hw.world he.1 hc h8
    exact ⟨hok', hai', ws, hw.of_world w, hg⟩
  | round m h g _ hhop hn hc ih =>
    obtain ⟨hok, hai, ws, hw, hg⟩ := ih
    obtain ⟨hok', hai', level, f, rest, rfl, u1, _, _, _, _, _, _, _, _, _, _, h9, w⟩ :=
      unwind_round_world m h hok hai hhop hn hw.world hc
    simp only [List.map_cons, List.cons.injEq] at hg
    obtain ⟨rfl, hg⟩ := hg
    exact ⟨hok', hai', rest, worldT_round hw u1 h9 w, hg⟩

/-- **A stub after its window**: in a reachable state, whatever was nested
in the window of the stub entered in state `s`, the stub goes on in a state
`s'` with its registers, its stack pointer, its LR and its exception frame,
the state is reachable, and the entry conditions hold of `s'`: each step of
`StubReach` is open to it as if nothing had been nested. -/
theorem stub_reach_window {tables : T} {k k' : K} {st st' : arch.cm4.plan.ArchState}
    {gs : List Int} {tp : Bool} {s s' : M} {g : Int}
    (hr : StubReach ki ai ti kv okK tables G top k st 0 s.mem (s.sp + g) gs tp)
    (he : hwEntryT G s.lr g tp) (hw : WinRun ki ai ti kv okK tables k st s k' st' s') :
    StubReach ki ai ti kv okK tables G top k' st' 0 s'.mem (s'.sp + g) gs tp ∧
      hwEntryT G s'.lr g tp ∧ Resumes s s' := by
  have h := winrun_resumes hw
  exact ⟨.window s s' g hr he.1.1 hw, by rw [h.lr]; exact he, h⟩

/-- **A supervisor call in a reachable state** (`svc_stub_world_tab` with
neither of its two premises): taken from the process stack it was issued
by an executing Job, the frame its reply is written into lies apart from
the main stack's bytes in use, and the agreement and the invariant hold
after the stub. -/
theorem svc_stub_world_run [KSpecD ki kv okK] {tables : T} {kb ke : Nat} {Ls : List Nat}
    (hroom : MspRoom ti tables R G top kb ke Ls.length)
    (hL : ∀ k, okK k → ∀ t, (kv k).prio t ≠ 0 → (kv k).prio t ∈ Ls)
    {k k' kc kc' : K} {st sc st' : arch.cm4.plan.ArchState} {gs : List Int} {tp : Bool}
    {hw hw' hc hc' : A} {psp exc hop : U32} {frame frame' : Array U32 8#usize} {number : U8}
    (s h : M) (g : Int)
    (hr : StubReach ki ai ti kv okK tables G top k st 0 s.mem (s.sp + g) gs tp)
    (he : hwEntryT G s.lr g tp) (h8 : hasBit s.lr 8 = true)
    (hpsp : (psp.val : Int) = (svc_to_call s).r 0) (hexc : (exc.val : Int) = (svc_to_call s).r 1)
    (hchk : arch.cm4.entry.svc_check_core ki ai ti kc hc tables st psp exc
      = ok (none, kc', hc', sc))
    (hcore : arch.cm4.entry.svc_core ki ai ti k hw tables st frame number
      = ok ((hop, false), k', hw', st', frame')) :
    ∃ ws, World st.levels s.mem (s.sp + g) ws tp ∧
      (hasBit s.lr 4 = true → st.current_partition ≠ 255#u8 ∧ (psp.val : Int) = s.psp ∧
        (kb : Int) ≤ s.sp - 8 ∧ s.sp + g + framesLen (ws.map Prod.snd) ≤ (ke : Int) ∧
        (s.psp + 32 ≤ s.sp - 8 ∨ s.sp + g + framesLen (ws.map Prod.snd) ≤ s.psp)) ∧
      okK k' ∧ AI kv k' st' hop.val ∧
      World st'.levels
        (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0) hop.val)).mem
        (s.sp + g) ws tp ∧
      (hop.val ≠ 0 → World st'.levels
        (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0) hop.val)).mem
        (kentry_after_call (call_svc (svc_to_call s) h ((svc_to_call s).r 0) hop.val)).sp ws tp) := by
  have hR0 : 0 ≤ R := by have := hroom.recs; omega
  obtain ⟨hok, hai, ws, hw, _⟩ := stub_reach_inv hroom hL hr
  have hd := fun h4 => svc_frame_apart_run hR0 hroom.gap hai hw he h8 hroom.apart (hL _ hok)
    hroom.low hroom.high hpsp hexc hchk h4
  refine ⟨ws, hw.world, fun h4 => ?_, svc_stub_world s h hok hai hw.world he.1 h8 hd hcore⟩
  obtain ⟨r1, r2⟩ := worldT_room hR0 hroom.gap hw he h8 h4 (act_prio hai (hL _ hok))
  have hlow := hroom.low
  have hhigh := hroom.high
  exact ⟨worldT_job hai hw he h8 h4, by rw [hpsp, (svc_words s).1, ite_eq_left h4], by omega,
    by omega, hd h4⟩

end P18
