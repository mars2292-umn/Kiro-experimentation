import Sched.Withdrawn
import Sched.ContainSlots
import Sched.StartedKept
import Sched.EntryCalls
open Aeneas Aeneas.Std Result

/-! # Every Kernel function but `dispatch` leaves a held Budget event alone (2026-12-16)

The entry that makes a dispatch pending takes the executing Job's Budget
event out of service and leaves it in its slot (`Sched/Withdrawn.lean`).
Here, on the Kernel's functions as Aeneas extracts them, what the functions
called after that do to the slot.

- `BudApart`, `validate_budapart`: in a configuration `Config::validate`
  accepts, no Task's deadline or release slot and neither of the Kernel's
  two slots is a Task's Budget slot, and two Tasks have different ones.
- `KB`: an armed Budget slot has the Budget kind and names its Task. With
  `BO` (`Sched/Slots.lean`) it says which slots can hold a Budget event.
- `Wt cfg d S v`: `KB`, and either fewer than `d` Jobs are in progress, or
  they are the `d` Jobs of the stack `S` and the Budget slot of the one on
  top is `v`.
- `*_wt`: each Kernel function but `dispatch`, `settle` and `budget_event`
  keeps `Wt`. `serve_slot_wt`: so does serving any slot that is due, when
  `v` is not armed (a held event is not served). Ending the Job on top
  leaves fewer Jobs (`end_top_wt`, `job_return_wt`).
- `*_kb`: the functions that write a Budget slot keep `KB`.

`Sched/HeldEvent.lean` has `settle`, the sequences of calls and the
entries. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## Small facts

Also in `Sched/Housekeeping.lean`, which cannot be imported beside
`Sched/EntryCalls.lean` (both reach a definition named `MS`). -/

theorem hs_tasks_some {cfg : logic.Config NT NR NP} (j : Nat) (hj : j < NT.val) :
    ∃ tc, cfg.tasks.val[j]? = some tc := by
  have hl : j < cfg.tasks.val.length := by
    have := cfg.tasks.property
    omega
  exact ⟨_, List.getElem?_eq_getElem hl⟩

theorem hs_u8_sub_ok {a b c : U8} (h : a - b = ok c) : b.val ≤ a.val ∧ c.val = a.val - b.val := by
  have := UScalar.sub_equiv a b
  simp_all

theorem hs_start_loop_cfg {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg cfg' : logic.Config NT NR NP} {t : Usize}
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) : cfg' = cfg := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun _ => True) (fun r => r.2 = cfg) ?_ ?_ (k, t) (k', cfg') trivial h
  · intro _ _ _ _; trivial
  · rintro ⟨st, c⟩ ⟨y, z⟩ _ hb
    dsimp only at hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    rfl

theorem hs_observe {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') :
    k'.slots = k.slots ∧ k'.sched = k.sched := by
  unfold logic.kernel.Kernel.observe at h
  split at h <;> (have h := ok_inj h; subst h; exact ⟨rfl, rfl⟩)

/-! ## The slots that are no Task's Budget slot -/

/-- Slot index `j` is no Task's Budget slot. -/
def NB (cfg : logic.Config NT NR NP) (j : Nat) : Prop := ∀ t, t < NT.val → j ≠ bslot cfg t

/-- The deadline and release slots of the Tasks, and the Kernel's two
slots, are no Task's Budget slot. -/
structure BudApart (cfg : logic.Config NT NR NP) : Prop where
  d : ∀ t, t < NT.val → NB cfg (dslot cfg t)
  r : ∀ t, t < NT.val → NB cfg (rslot cfg t)
  own : ∀ t u, t < NT.val → u < NT.val → bslot cfg t = bslot cfg u → t = u
  two : ∀ j, cfg.slot_count.val - 2 ≤ j → NB cfg j
  sc : 2 ≤ cfg.slot_count.val

/-- **`Config::validate` gives it.** -/
theorem validate_budapart {cfg : logic.Config NT NR NP}
    (h : logic.Config.validate cfg = ok true) : BudApart cfg := by
  have ha := validate_apart h
  have hw := validate_ok h
  have hlt : ∀ t, t < NT.val → bslot cfg t < cfg.slot_count.val - 2 := fun t ht => by
    obtain ⟨tc, htc⟩ := hs_tasks_some (cfg := cfg) t ht
    exact (hw.slots t tc htc).2.1
  refine ⟨fun t ht u hu => ?_, fun t ht u hu => ?_, fun t u ht hu e => ?_, fun j hj u hu => ?_,
    hw.sc⟩
  · by_cases e : t = u
    · subst e; exact (ha.own t ht).1
    · exact (ha.apart t u ht hu e).2.2.1
  · by_cases hr : rslot cfg t = 255
    · have := hlt u hu
      have := cfg.slot_count.hBounds
      simp only [UScalarTy.U8_numBits_eq] at this
      omega
    · by_cases e : t = u
      · subst e; exact ((ha.own t ht).2 (norel_no_slot h t ht hr)).2.2
      · exact ((ha.apart t u ht hu e).2.2.2 hr).2.1
  · by_contra hne
    exact (ha.apart t u ht hu hne).2.1 e
  · have := hlt u hu
    omega

section idx
variable {cfg : logic.Config NT NR NP}

theorem nb_d (ha : BudApart cfg) {j : Usize} {i : U8}
    (hi : cfg.slot_deadline.index_usize j = ok i) :
    NB cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := dslot_idx hi
  rw [e]; exact ha.d _ hb

theorem nb_r (ha : BudApart cfg) {j : Usize} {i : U8}
    (hi : cfg.slot_release.index_usize j = ok i) :
    NB cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := rslot_idx hi
  rw [e]; exact ha.r _ hb

end idx

/-! ## A Budget slot that is armed holds its Task's Budget event -/

/-- An armed Budget slot has the Budget kind and names the Task it belongs
to. -/
def KB (cfg : logic.Config NT NR NP) (sl : logic.time.Slots NS) : Prop :=
  ∀ t, t < NT.val → (slotAt sl (bslot cfg t)).armed = true →
    (slotAt sl (bslot cfg t)).kind = logic.time.SLOT_BUDGET ∧
    (slotAt sl (bslot cfg t)).task.val = t

/-- No slot is armed. -/
def NoArm (sl : logic.time.Slots NS) : Prop := ∀ i, (slotAt sl i).armed = false

section kb
variable {cfg : logic.Config NT NR NP} {sl sl' : logic.time.Slots NS}

theorem kb_disarm {j : Usize} (h : logic.time.Slots.disarm sl j = ok sl') (hb : KB cfg sl) :
    KB cfg sl' := by
  intro t ht ha
  rw [(disarm_at h _).2] at ha ⊢
  split at ha
  · simp at ha
  · rename_i hne; rw [ite_eq_right hne]; exact hb t ht ha

theorem kb_hold {j : Usize} (h : logic.time.Slots.hold sl j = ok sl') (hb : KB cfg sl) :
    KB cfg sl' := by
  intro t ht ha
  rw [(hold_at h _).2] at ha ⊢
  split at ha
  · simp at ha
  · rename_i hne; rw [ite_eq_right hne]; exact hb t ht ha

theorem kb_arm {j : Usize} {a : U64} {kind task : U8}
    (h : logic.time.Slots.arm sl j a kind task = ok sl') (hn : NB cfg j.val) (hb : KB cfg sl) :
    KB cfg sl' := by
  intro t ht
  rw [(arm_at h _).2, ite_eq_right (fun e => hn t ht e.symm)]
  exact hb t ht

theorem kb_arm_budget {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {t : U8}
    (ha : BudApart cfg) (h : logic.kernel.Kernel.arm_budget k cfg t = ok k')
    (hb : KB cfg k.slots) : KB cfg k'.slots := by
  unfold logic.kernel.Kernel.arm_budget at h
  peel h
  all_goals
    dsimp only
    intro u hu
    have hidx := slot_budget_idx (cfg := cfg) (by assumption)
    rw [(arm_at (by assumption) _).2]
    split
    · rename_i e
      intro _
      refine ⟨rfl, ?_⟩
      have htl : t.val < NT.val := by
        have := (index_ok (by assumption : cfg.slot_budget.index_usize (UScalar.cast .Usize t) = ok _)).1
        rwa [U8.cast_Usize_val_eq] at this
      exact (ha.own u t.val hu htl (e.trans hidx.symm)).symm
    · exact hb u hu

theorem kb_restore {b t : U8} {s : logic.time.Slot} (ha : BudApart cfg)
    (h : logic.time.Slots.restore sl (UScalar.cast .Usize b) = ok sl')
    (hsb : cfg.slot_budget.index_usize (UScalar.cast .Usize t) = ok b)
    (hs : sl.slots.index_usize (UScalar.cast .Usize b) = ok s)
    (hk : s.kind = logic.time.SLOT_BUDGET) (hst : s.task = t) (hb : KB cfg sl) : KB cfg sl' := by
  intro u hu
  rw [(restore_at h _).2]
  split
  · rename_i e
    have hs2 : slotAt sl (UScalar.cast .Usize b : Usize).val = s := (index_ok hs).2.symm
    rw [hs2]
    intro _
    refine ⟨hk, ?_⟩
    have htl : t.val < NT.val := by
      have := (index_ok hsb).1
      rwa [U8.cast_Usize_val_eq] at this
    dsimp only
    rw [hst]
    exact (ha.own u t.val hu htl (e.trans (slot_budget_idx hsb).symm)).symm
  · exact hb u hu

end kb

/-- One step of the chain for `KB cfg sl'` after `peel`. -/
syntax "kb_step" : tactic
macro_rules | `(tactic| kb_step) => `(tactic| assumption)
macro_rules | `(tactic| kb_step) => `(tactic| refine kb_disarm (by assumption) ?_)
macro_rules | `(tactic| kb_step) => `(tactic| refine kb_hold (by assumption) ?_)
macro_rules
  | `(tactic| kb_step) =>
    `(tactic| refine kb_arm (by assumption) (nb_d (by assumption) (by assumption)) ?_)
macro_rules
  | `(tactic| kb_step) =>
    `(tactic| refine kb_arm (by assumption) (nb_r (by assumption) (by assumption)) ?_)
macro_rules | `(tactic| kb_step) => `(tactic| rw [push_event_slots (by assumption)])
macro_rules
  | `(tactic| kb_step) => `(tactic| refine kb_arm_budget (by assumption) (by assumption) ?_)

syntax "kb_close" : tactic
macro_rules | `(tactic| kb_close) => `(tactic| (repeat (first | kb_step | dsimp only)))

section kbf
variable {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}

theorem end_mit_window_kb {t : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.end_mit_window at h
  peel h
  all_goals kb_close

macro_rules
  | `(tactic| kb_step) => `(tactic| refine end_mit_window_kb (by assumption) (by assumption) ?_)

theorem end_top_release_kb
    (h : logic.kernel.Kernel.end_top_release k cfg = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.end_top_release at h
  peel h
  all_goals kb_close

macro_rules
  | `(tactic| kb_step) => `(tactic| refine end_top_release_kb (by assumption) ?_)

theorem end_top_kb (ha : BudApart cfg)
    (h : logic.kernel.Kernel.end_top k cfg = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.end_top at h
  peel h
  all_goals kb_close

set_option maxHeartbeats 8000000 in
theorem job_return_kb {ec : U32} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.job_return at h
  peel h
  all_goals kb_close

set_option maxHeartbeats 8000000 in
theorem dispatch_kb {t : U8} {pc : U32} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.dispatch at h
  peel h
  all_goals kb_close

theorem settle_kb {r : Option U8 × Bool} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.settle at h
  peel h
  all_goals first
    | exact kb_restore (by assumption) (by assumption) (by assumption) (by assumption)
        (by assumption) (by assumption) (by assumption)
    | (kb_close; done)

/-- `Kernel::start`'s loop arms release slots only. -/
theorem start_loop_kb {cfg' : logic.Config NT NR NP} {t : Usize} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => KB cfg x.1.slots) (fun r => KB cfg r.1.slots) ?_ ?_ (k, t) (k', cfg')
    hb h
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
    dsimp only at hbd hi ⊢
    unfold logic.kernel.Kernel.start_loop.body at hbd
    peel hbd
    all_goals kb_close
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
    dsimp only at hbd hi ⊢
    unfold logic.kernel.Kernel.start_loop.body at hbd
    peel hbd
    exact hi

theorem start_kb (ha : BudApart cfg)
    (h : logic.kernel.Kernel.start k cfg = ok k') (hb : KB cfg k.slots) : KB cfg k'.slots := by
  unfold logic.kernel.Kernel.start at h
  simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
  obtain ⟨⟨k1, cfg1⟩, hl, h⟩ := h
  have hc : cfg1 = cfg := hs_start_loop_cfg hl
  subst hc
  have h1 := start_loop_kb ha hl hb
  obtain ⟨i, hi, e, he, sl1, harme, i1, hi1, hk, hhk, p, _, at_, _, s1, harm, h⟩ := h
  have h := ok_inj h
  subst h
  have he := ok_inj he
  have hhk := ok_inj hhk
  subst he hhk
  dsimp only at hi hi1
  have a1 := (hs_u8_sub_ok hi).2
  have a2 := (hs_u8_sub_ok hi1).2
  have v1 : (1#u8).val = 1 := rfl
  have v2 : (2#u8).val = 2 := rfl
  have hsc := ha.sc
  refine kb_arm harm (ha.two _ ?_) (kb_arm harme (ha.two _ ?_) h1) <;>
    (rw [U8.cast_Usize_val_eq]; omega)

end kbf


/-! ## The held event through the calls -/

/-- What every Kernel function but the dispatch keeps: the Budget slots
hold Budget events (`KB`), and either the stack has fewer than `d` Jobs, or
it is the stack `S` of `d` Jobs and the Budget slot of the Task on top of
it is `v`. -/
def Wt (cfg : logic.Config NT NR NP) (d : Nat) (S : Nat → Nat) (v : logic.time.Slot)
    (sc : logic.sched.Sched NT NR NL) (sl : logic.time.Slots NS) : Prop :=
  KB cfg sl ∧ (sc.depth.val < d ∨
    (sc.depth.val = d ∧ (∀ p, stk sc p = S p) ∧ S (d - 1) < NT.val ∧
      slotAt sl (bslot cfg (S (d - 1))) = v))

@[reducible] def WtX (cfg : logic.Config NT NR NP) (d : Nat) (S : Nat → Nat)
    (v : logic.time.Slot) (sc : logic.sched.Sched NT NR NL) (sl : logic.time.Slots NS)
    (sc' : logic.sched.Sched NT NR NL) (sl' : logic.time.Slots NS) : Prop :=
  Wt cfg d S v sc sl → Wt cfg d S v sc' sl'

@[reducible] def WtK (cfg : logic.Config NT NR NP) (d : Nat) (S : Nat → Nat)
    (v : logic.time.Slot) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  WtX cfg d S v k.sched k.slots k'.sched k'.slots

section wt
variable {cfg : logic.Config NT NR NP} {d : Nat} {S : Nat → Nat} {v : logic.time.Slot}
  {sc scm sc' : logic.sched.Sched NT NR NL} {sl slm sl' : logic.time.Slots NS}

theorem wt_trans (g1 : WtX cfg d S v sc sl scm slm) (g2 : WtX cfg d S v scm slm sc' sl') :
    WtX cfg d S v sc sl sc' sl' := fun h => g2 (g1 h)

theorem wt_disarm {j : Usize} (h : logic.time.Slots.disarm slm j = ok sl') (hn : NB cfg j.val)
    (g : WtX cfg d S v sc sl sc' slm) : WtX cfg d S v sc sl sc' sl' := by
  intro h0
  obtain ⟨hb, hc⟩ := g h0
  refine ⟨kb_disarm h hb, hc.imp id ?_⟩
  rintro ⟨h1, h2, h3, h4⟩
  refine ⟨h1, h2, h3, ?_⟩
  rw [(disarm_at h _).2, ite_eq_right (fun e => hn _ h3 e.symm)]
  exact h4

theorem wt_arm {j : Usize} {a : U64} {kind task : U8}
    (h : logic.time.Slots.arm slm j a kind task = ok sl') (hn : NB cfg j.val)
    (g : WtX cfg d S v sc sl sc' slm) : WtX cfg d S v sc sl sc' sl' := by
  intro h0
  obtain ⟨hb, hc⟩ := g h0
  refine ⟨kb_arm h hn hb, hc.imp id ?_⟩
  rintro ⟨h1, h2, h3, h4⟩
  refine ⟨h1, h2, h3, ?_⟩
  rw [(arm_at h _).2, ite_eq_right (fun e => hn _ h3 e.symm)]
  exact h4

theorem wt_sched (hs : StkKept scm sc') (g : WtX cfg d S v sc sl scm sl') :
    WtX cfg d S v sc sl sc' sl' := by
  intro h0
  obtain ⟨hb, hc⟩ := g h0
  refine ⟨hb, ?_⟩
  rw [hs.2]
  refine hc.imp id ?_
  rintro ⟨h1, h2, h3, h4⟩
  exact ⟨h1, fun p => (hs.1 p).trans (h2 p), h3, h4⟩

/-- Fewer Jobs than `d` stay fewer, whatever the slots. -/
theorem Wt.less (hb : KB cfg sl) (hd : sc.depth.val < d) : Wt cfg d S v sc sl :=
  ⟨hb, Or.inl hd⟩

end wt

syntax "wt_step" : tactic
macro_rules | `(tactic| wt_step) => `(tactic| with_reducible exact fun h => h)
macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_disarm (by assumption) (by assumption) ?_)
macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_arm (by assumption) (by assumption) ?_)
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_disarm (by assumption) (nb_d (by assumption) (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_arm (by assumption) (nb_d (by assumption) (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_disarm (by assumption) (nb_r (by assumption) (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_arm (by assumption) (nb_r (by assumption) (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_sched (stk_make_pending (by assumption)) ?_)
macro_rules | `(tactic| wt_step) => `(tactic| refine wt_sched (stk_defer (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_sched (stk_clear_release (by assumption)) ?_)
macro_rules | `(tactic| wt_step) => `(tactic| refine wt_sched (stk_kill (by assumption)) ?_)
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_sched (enter_safe_state_loop_stk _ _ _ _ rfl (by assumption)) ?_)

/-- Closes `WtK cfg d S v k k'` after `peel`. -/
syntax "wt_close" : tactic
macro_rules
  | `(tactic| wt_close) =>
    `(tactic| (show WtX _ _ _ _ _ _ _ _; repeat (first | wt_step | dsimp only)))

section wtf
variable {cfg : logic.Config NT NR NP} {d : Nat} {S : Nat → Nat} {v : logic.time.Slot}
  {k k' : logic.kernel.Kernel NT NR NP NL NS NE}

theorem push_event_wt {kind task partition : U8} {prs : U64} {detail : U32}
    (h : logic.kernel.Kernel.push_event k cfg kind task partition prs detail = ok k') :
    WtK cfg d S v k k' := by
  show Wt _ _ _ _ _ _ → Wt _ _ _ _ _ _
  rw [push_event_slots h, push_event_sched h]
  exact fun h => h

macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_trans ?_ (push_event_wt (by assumption)))

theorem end_mit_window_wt {t : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.end_mit_window at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (end_mit_window_wt (by assumption) (by assumption)))

theorem kill_at_wt {i : Usize}
    (h : logic.kernel.Kernel.kill_at k cfg i = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.kill_at at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_trans ?_ (kill_at_wt (by assumption)))

theorem enter_safe_state_wt
    (h : logic.kernel.Kernel.enter_safe_state k cfg = ok k') : WtK cfg d S v k k' := by
  have h := enter_safe_state_old h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (enter_safe_state_wt (by assumption)))

/-- Ending the Job on top leaves fewer Jobs than there were. -/
theorem end_top_wt (ha : BudApart cfg)
    (h : logic.kernel.Kernel.end_top k cfg = ok k') : WtK cfg d S v k k' := by
  rintro ⟨hb, hc⟩
  have hd := (end_top_skw (inP := fun _ => True) h trivial).1
  refine Wt.less (end_top_kb ha h hb) ?_
  rcases hc with hc | ⟨hc, _⟩ <;> omega

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (end_top_wt (by assumption) (by assumption)))

theorem kill_partition_jobs_wt {partition : U8}
    (h : logic.kernel.Kernel.kill_partition_jobs k cfg partition = ok k') :
    WtK cfg d S v k k' := by
  obtain ⟨h1, h2, h3, _⟩ := kill_partition_jobs_qs (inP := fun _ => False) h
  have e : ∀ j, slotAt k'.slots j = slotAt k.slots j := fun j => h3 j (by
    rintro ⟨_, _, hf, _⟩; exact hf)
  rintro ⟨hb, hc⟩
  refine ⟨fun t ht => ?_, ?_⟩
  · rw [e]; exact hb t ht
  · rw [h1, e]
    refine hc.imp id ?_
    rintro ⟨c1, c2, c3, c4⟩
    exact ⟨c1, fun p => (h2 p).trans (c2 p), c3, c4⟩

macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_trans ?_ (kill_partition_jobs_wt (by assumption)))

set_option maxHeartbeats 8000000 in
theorem clear_loop_wt {partition : U8} (ha : BudApart cfg) {t : Usize}
    (h : logic.kernel.Kernel.clear_partition_releases_loop k cfg partition t = ok k') :
    WtK cfg d S v k k' := by
  intro h0
  unfold logic.kernel.Kernel.clear_partition_releases_loop at h
  refine loop_inv _ (fun x => Wt cfg d S v x.1.sched x.1.slots)
    (fun r => Wt cfg d S v r.sched r.slots) ?_ ?_ (k, t) k' h0 h
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
    dsimp only at hbd hi ⊢
    refine (?_ : WtX cfg d S v st.sched st.slots y.sched y.slots) hi
    unfold logic.kernel.Kernel.clear_partition_releases_loop.body at hbd
    peel hbd
    all_goals wt_close
  · rintro ⟨st, c⟩ y hi hbd
    dsimp only at hbd hi ⊢
    unfold logic.kernel.Kernel.clear_partition_releases_loop.body at hbd
    peel hbd
    exact hi

theorem clear_partition_releases_wt {partition : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.clear_partition_releases k cfg partition = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.clear_partition_releases at h
  peel h
  rename_i k1 hk1 a hx
  refine wt_trans (clear_loop_wt ha hk1) ?_
  wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (clear_partition_releases_wt (by assumption) (by assumption)))

theorem end_partition_jobs_wt {partition : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.end_partition_jobs k cfg partition = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.end_partition_jobs at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (end_partition_jobs_wt (by assumption) (by assumption)))

theorem stop_partition_wt {partition cause : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.stop_partition k cfg partition cause = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.stop_partition at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (stop_partition_wt (by assumption) (by assumption)))

theorem restart_partition_wt {partition cause : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.restart_partition k cfg partition cause = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.restart_partition at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (restart_partition_wt (by assumption) (by assumption)))

set_option maxHeartbeats 16000000 in
theorem apply_response_wt {partition response cause t : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.apply_response k cfg partition response cause t = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.apply_response at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (apply_response_wt (by assumption) (by assumption)))

theorem deadline_miss_wt {t : U8} {i : Usize} (ha : BudApart cfg) (hn : NB cfg i.val)
    (h : logic.kernel.Kernel.deadline_miss k cfg t i = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.deadline_miss at h
  peel h
  all_goals wt_close

theorem mit_violation_wt {t partition offender : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.mit_violation k cfg t partition offender = ok k') :
    WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.mit_violation at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (mit_violation_wt (by assumption) (by assumption)))

theorem fault_wt {kind : U8} {kn : Bool} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.fault at h
  peel h
  all_goals wt_close

theorem fault_of_wt {kind t : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.fault_of at h
  peel h
  all_goals wt_close

theorem record_event_wt {kind t : U8}
    (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.record_event at h
  peel h
  all_goals wt_close

theorem observe_wt {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') : WtK cfg d S v k k' := by
  obtain ⟨e1, e2⟩ := hs_observe h
  show Wt _ _ _ _ _ _ → Wt _ _ _ _ _ _
  rw [e1, e2]
  exact fun h => h

macro_rules
  | `(tactic| wt_step) => `(tactic| refine wt_trans ?_ (observe_wt (by assumption)))

set_option maxHeartbeats 16000000 in
theorem deferred_release_wt {t : U8} {i : Usize} (ha : BudApart cfg) (hn : NB cfg i.val)
    (h : logic.kernel.Kernel.deferred_release k cfg t i = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.deferred_release at h
  peel h
  all_goals wt_close

set_option maxHeartbeats 16000000 in
theorem periodic_release_wt {t : U8} {i : Usize} (ha : BudApart cfg) (hn : NB cfg i.val)
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.periodic_release at h
  peel h
  all_goals wt_close

set_option maxHeartbeats 16000000 in
theorem intake_release_wt {t sp off : U8} {now : U64} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.intake_release at h
  peel h
  all_goals wt_close

macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_ (deadline_miss_wt (by assumption) (by assumption) (by assumption)))
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_
      (deferred_release_wt (by assumption) (by assumption) (by assumption)))
macro_rules
  | `(tactic| wt_step) =>
    `(tactic| refine wt_trans ?_
      (periodic_release_wt (by assumption) (by assumption) (by assumption)))

/-- With fewer Jobs than `d`, `arm_budget` leaves them fewer. -/
theorem arm_budget_less {t : U8} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') (hb : KB cfg k.slots)
    (hd : k.sched.depth.val < d) : Wt cfg d S v k'.sched k'.slots :=
  Wt.less (kb_arm_budget ha h hb) (by rw [arm_budget_sched h]; exact hd)

set_option maxHeartbeats 16000000 in
/-- A Budget event is served with fewer than `d` Jobs in progress, and
leaves them fewer. -/
theorem budget_event_less {t : U8} {i : Usize} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.budget_event k cfg t i = ok k') (hb : KB cfg k.slots)
    (hd : k.sched.depth.val < d) : Wt cfg d S v k'.sched k'.slots := by
  unfold logic.kernel.Kernel.budget_event at h
  peel h
  all_goals
    have h0 : Wt cfg d S v k.sched _ := Wt.less (kb_disarm (by assumption) hb) hd
    first
      | exact h0
      | exact arm_budget_less ha h h0.1 hd
      | (refine (?_ : WtX cfg d S v k.sched _ _ _) h0
         wt_close
         done)

set_option maxHeartbeats 16000000 in
/-- **A slot that is armed and is served is not the held one.** Served
slots other than Budget slots are no Task's Budget slot (`KB`), and an
armed slot of the Budget kind is the Budget slot of the Job on top (`BO`),
which is not armed while its event is held. -/
theorem serve_slot_wt {i : Usize} (ha : BudApart cfg) (hv : v.armed = false)
    (hbo : BO cfg k.sched k.slots) (hdue : SlotDue k i)
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : WtK cfg d S v k k' := by
  intro h0
  by_cases hk : (slotAt k.slots i.val).kind = logic.time.SLOT_BUDGET
  · obtain ⟨_, hix, hti⟩ := hbo i.val hdue.1 hdue.2.1 hk
    have hless : k.sched.depth.val < d := by
      rcases h0.2 with hc | ⟨c1, c2, c3, c4⟩
      · exact hc
      · exfalso
        rw [c1, c2] at hix
        rw [hix] at hti
        have : slotAt k.slots i.val = v := by rw [← c4]; exact congrArg _ hti.symm
        have harm : (slotAt k.slots i.val).armed = true := hdue.2.1
        rw [this, hv] at harm
        cases harm
    unfold logic.kernel.Kernel.serve_slot at h
    simp only [bind_eq_ok] at h
    obtain ⟨slot, hslot, h⟩ := h
    have hkind : slot.kind = logic.time.SLOT_BUDGET := by rw [(index_ok hslot).2]; exact hk
    peel h
    all_goals first
      | exact budget_event_less ha h h0.1 hless
      | exact Wt.less (kb_disarm (by assumption) h0.1) hless
      | (exfalso
         simp_all [logic.time.SLOT_BUDGET, logic.time.SLOT_RELEASE,
          logic.time.SLOT_DEFER, logic.time.SLOT_DEADLINE, logic.time.SLOT_END,
          logic.time.SLOT_HOUSEKEEPING]
         done)
  · have hn : NB cfg i.val := by
      intro t ht e
      have := h0.1 t ht (by rw [← e]; exact hdue.2.1)
      rw [← e] at this
      exact hk this.1
    refine (?_ : WtK cfg d S v k k') h0
    unfold logic.kernel.Kernel.serve_slot at h
    simp only [bind_eq_ok] at h
    obtain ⟨slot, hslot, h⟩ := h
    have hkind : slot.kind ≠ logic.time.SLOT_BUDGET := by rw [(index_ok hslot).2]; exact hk
    peel h
    all_goals first
      | (exfalso; exact hkind (by assumption))
      | (wt_close; done)

set_option maxHeartbeats 8000000 in
theorem job_return_wt {ec : U32} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : WtK cfg d S v k k' := by
  rintro ⟨hb, hc⟩
  refine Wt.less (job_return_kb ha h hb) ?_
  obtain ⟨_, hf⟩ := job_return_eff h
  obtain ⟨hd1, _, _, _, _, _, hdep, _⟩ := finish_top_views hf
  rcases hc with hc | ⟨hc, _⟩ <;> omega

theorem svc_lock_wt {r : U8} {x : Bool}
    (h : logic.kernel.Kernel.svc_lock k cfg r = ok (x, k')) : WtK cfg d S v k k' := by
  show WtX _ _ _ _ _ _ _ _
  rw [svc_lock_slots h]
  exact wt_sched ⟨(svc_lock_ss h).2, (svc_lock_ss h).1⟩ (fun h => h)

theorem svc_unlock_wt {r : U8} {x : Bool}
    (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (x, k')) : WtK cfg d S v k k' := by
  show WtX _ _ _ _ _ _ _ _
  rw [svc_unlock_slots h]
  exact wt_sched ⟨(svc_unlock_ss h).2, (svc_unlock_ss h).1⟩ (fun h => h)

theorem start_loop_wt {cfg' : logic.Config NT NR NP} {t : Usize} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) : WtK cfg d S v k k' := by
  intro h0
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => Wt cfg d S v x.1.sched x.1.slots)
    (fun r => Wt cfg d S v r.1.sched r.1.slots) ?_ ?_ (k, t) (k', cfg') h0 h
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
    dsimp only at hbd hi ⊢
    refine (?_ : WtX cfg d S v st.sched st.slots y.sched y.slots) hi
    unfold logic.kernel.Kernel.start_loop.body at hbd
    peel hbd
    all_goals wt_close
  · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
    dsimp only at hbd hi ⊢
    unfold logic.kernel.Kernel.start_loop.body at hbd
    peel hbd
    exact hi

theorem start_wt (ha : BudApart cfg)
    (h : logic.kernel.Kernel.start k cfg = ok k') : WtK cfg d S v k k' := by
  unfold logic.kernel.Kernel.start at h
  simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
  obtain ⟨⟨k1, cfg1⟩, hl, h⟩ := h
  have hc : cfg1 = cfg := hs_start_loop_cfg hl
  subst hc
  obtain ⟨i, hi, e, he, sl1, harme, i1, hi1, hk, hhk, p, _, at_, _, s1, harm, h⟩ := h
  have h := ok_inj h
  subst h
  have he := ok_inj he
  have hhk := ok_inj hhk
  subst he hhk
  dsimp only at hi hi1
  have a1 := (hs_u8_sub_ok hi).2
  have a2 := (hs_u8_sub_ok hi1).2
  have v1 : (1#u8).val = 1 := rfl
  have v2 : (2#u8).val = 2 := rfl
  have hsc := ha.sc
  refine wt_arm harm (ha.two _ ?_) (wt_arm harme (ha.two _ ?_) (start_loop_wt ha hl)) <;>
    (rw [U8.cast_Usize_val_eq]; omega)

/-- `Kernel::start` arms no Budget slot, so `BO` is kept. -/
theorem start_box (h : logic.kernel.Kernel.start k cfg = ok k') : BOK cfg k k' := by
  have hloop : ∀ {k1 : logic.kernel.Kernel NT NR NP NL NS NE} {cfg1 : logic.Config NT NR NP}
      {t : Usize}, logic.kernel.Kernel.start_loop k cfg t = ok (k1, cfg1) → BOK cfg k k1 := by
    intro k1 cfg1 t hl h0
    unfold logic.kernel.Kernel.start_loop at hl
    refine loop_inv _ (fun x => BO cfg x.1.sched x.1.slots)
      (fun r => BO cfg r.1.sched r.1.slots) ?_ ?_ (k, t) (k1, cfg1) h0 hl
    · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
      dsimp only at hbd hi ⊢
      refine (?_ : BOX cfg st.sched st.slots y.sched y.slots) hi
      unfold logic.kernel.Kernel.start_loop.body at hbd
      peel hbd
      all_goals bo_close
    · rintro ⟨st, c⟩ ⟨y, z⟩ hi hbd
      dsimp only at hbd hi ⊢
      unfold logic.kernel.Kernel.start_loop.body at hbd
      peel hbd
      exact hi
  unfold logic.kernel.Kernel.start at h
  peel h
  all_goals
    refine box_trans (hloop (by assumption)) ?_
    bo_close

/-- `deadline_miss` disarms the slot it is given, whichever it is. -/
theorem deadline_miss_kb {t : U8} {i : Usize} (ha : BudApart cfg)
    (h : logic.kernel.Kernel.deadline_miss k cfg t i = ok k') (hb : KB cfg k.slots) :
    KB cfg k'.slots := by
  unfold logic.kernel.Kernel.deadline_miss at h
  peel h
  all_goals
    have h0 : Wt cfg (k.sched.depth.val + 1) (fun _ => 0) default k.sched _ :=
      Wt.less (kb_disarm (by assumption) hb) (Nat.lt_succ_self _)
    refine ((?_ : WtX cfg (k.sched.depth.val + 1) (fun _ => 0) default k.sched _
      k'.sched k'.slots) h0).1
    wt_close

end wtf

end P18
