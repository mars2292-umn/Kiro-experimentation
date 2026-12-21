import Sched.Trace
import Sched.ContainSlots
import Sched.Arrive
import Sched.Intakes
import Sched.StartedKept
open Aeneas Aeneas.Std Result

/-! # The housekeeping slot is always armed within one period (2026-12-01)

The wrap extension of the time base (`Hw/TimeBaseProofs.lean`) takes as
given that two consecutive readings of the counter are less than one
counter period apart. The Kernel's part of that is proven here, on the
Kernel's functions as Aeneas extracts them: from the start on, the
housekeeping slot of the timer table is armed, with the housekeeping kind,
for an instant no later than the Kernel's reading plus the housekeeping
period (2,000,000 ticks). So the Kernel always has a timed event due
within one housekeeping period of its last reading of the time base.

- `HK`: the statement, of a Kernel state.
- `SK (NH cfg)`: a function leaves the housekeeping slot as it was. Proven
  of every Kernel function an entry reaches that writes the slot table,
  from the ranges `Config::validate` checks (`CfgW`: every slot of a Task
  is below the Kernel's two).
- `start_hk`: `Kernel::start` establishes `HK`.
- `serve_slot_hk`: serving a slot keeps it; serving the housekeeping slot
  arms it again one period after the reading, or at the end of the
  operating duration when that is sooner.
- `*_hk` for `timer_event`, `intake`, `dispatch`, `job_return`, `settle`,
  `svc_lock`, `svc_unlock`, `fault`, `fault_of`, `record_event`, the two
  acknowledgements and the boot's two records.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- The index of the housekeeping slot: the last of the configuration's
slots (`Config::slot_of_housekeeping`). -/
def hkIdx (cfg : logic.Config NT NR NP) : Nat := cfg.slot_count.val - 1

/-- A slot index that is not the housekeeping slot's. -/
def NH (cfg : logic.Config NT NR NP) (j : Nat) : Prop := j ≠ hkIdx cfg

/-- **The housekeeping slot is armed, with its kind, for an instant within
one housekeeping period of the Kernel's reading.** -/
def HK (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  (slotAt k.slots (hkIdx cfg)).armed = true ∧
  (slotAt k.slots (hkIdx cfg)).kind = logic.time.SLOT_HOUSEKEEPING ∧
  (slotAt k.slots (hkIdx cfg)).at.val ≤ k.now.val + 2000000

/-- With the housekeeping slot as it was and the reading not earlier, `HK`
is kept. -/
theorem HK.keep {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : HK cfg k) (hs : SK (NH cfg) k.slots k'.slots) (hn : k.now.val ≤ k'.now.val) :
    HK cfg k' := by
  have e := hs (hkIdx cfg) (fun hc => hc rfl)
  unfold HK
  rw [e]
  exact ⟨h.1, h.2.1, by have := h.2.2; omega⟩

/-! ## The slots of the Tasks are not the housekeeping slot -/

section idx
variable {cfg : logic.Config NT NR NP}

theorem tasks_some (j : Nat) (hj : j < NT.val) : ∃ tc, cfg.tasks.val[j]? = some tc := by
  have hl : j < cfg.tasks.val.length := by
    have := cfg.tasks.property
    omega
  exact ⟨_, List.getElem?_eq_getElem hl⟩

theorem nh_dslot (hw : CfgW cfg) (u : Nat) (hu : u < NT.val) : NH cfg (dslot cfg u) := by
  obtain ⟨tc, htc⟩ := tasks_some (cfg := cfg) u hu
  have := (hw.slots u tc htc).1
  have := hw.sc
  unfold NH hkIdx dslot
  omega

theorem nh_bslot (hw : CfgW cfg) (u : Nat) (hu : u < NT.val) : NH cfg (bslot cfg u) := by
  obtain ⟨tc, htc⟩ := tasks_some (cfg := cfg) u hu
  have := (hw.slots u tc htc).2.1
  have := hw.sc
  unfold NH hkIdx bslot
  omega

theorem nh_rslot (hw : CfgW cfg) (u : Nat) (hn : needsRel cfg u) : NH cfg (rslot cfg u) := by
  obtain ⟨tc, htc, hk⟩ := hn
  have := (hw.slots u tc htc).2.2 hk
  have := hw.sc
  unfold NH hkIdx rslot
  omega

/-- A slot a Task owns is not the housekeeping slot. -/
theorem nh_own (hw : CfgW cfg) {v j : Nat} (hv : v < NT.val) (ho : Own cfg v j) : NH cfg j := by
  rcases ho with e | e | ⟨hn, e⟩
  · rw [e]; exact nh_dslot hw v hv
  · rw [e]; exact nh_bslot hw v hv
  · rw [e]; exact nh_rslot hw v hn

/-- The Budget slot read for the Task at index `j`. -/
theorem nh_b (hw : CfgW cfg) {j : Usize} {i : U8}
    (hi : cfg.slot_budget.index_usize j = ok i) : NH cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := index_ok hi
  have := nh_bslot hw j.val hb
  unfold bslot at this
  rw [U8.cast_Usize_val_eq, e]
  exact this

/-- The deadline slot read for the Task at index `j`. -/
theorem nh_d (hw : CfgW cfg) {j : Usize} {i : U8}
    (hi : cfg.slot_deadline.index_usize j = ok i) :
    NH cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := index_ok hi
  have := nh_dslot hw j.val hb
  unfold dslot at this
  rw [U8.cast_Usize_val_eq, e]
  exact this

/-- The release slot read for a deferring Task at index `j`. -/
theorem nh_r_defer (hw : CfgW cfg) {j : Usize} {i : U8} {tc : logic.TaskCfg}
    (hi : cfg.slot_release.index_usize j = ok i) (htc : cfg.tasks.index_usize j = ok tc)
    (hk : tc.mit_policy = logic.MIT_DEFER) :
    NH cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := index_ok hi
  have := nh_rslot hw j.val ⟨tc, (index_ok' htc).2, Or.inr hk⟩
  unfold rslot at this
  rw [U8.cast_Usize_val_eq, e]
  exact this

/-- The release slot read for a Periodic_Task at index `j`. -/
theorem nh_r_periodic (hw : CfgW cfg) {j : Usize} {i : U8} {tc : logic.TaskCfg}
    (hi : cfg.slot_release.index_usize j = ok i) (htc : cfg.tasks.index_usize j = ok tc)
    (hk : tc.kind = logic.KIND_PERIODIC) :
    NH cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := index_ok hi
  have := nh_rslot hw j.val ⟨tc, (index_ok' htc).2, Or.inl hk⟩
  unfold rslot at this
  rw [U8.cast_Usize_val_eq, e]
  exact this

end idx

/-! ## The chain through the calls of a function -/

/-- One step of the chain for `SK (NH cfg) sl sl'` after `peel`. -/
syntax "hs_step" : tactic
macro_rules | `(tactic| hs_step) => `(tactic| exact SK.refl _ _)
macro_rules
  | `(tactic| hs_step) => `(tactic| refine SK.trans ?_ (push_event_skw (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.disarm (by assumption) (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.arm (by assumption) (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.disarm (by assumption) (nh_b (by assumption) (by assumption))))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.hold (by assumption) (nh_b (by assumption) (by assumption))))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.restore (by assumption) (nh_b (by assumption) (by assumption))))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.disarm (by assumption) (nh_d (by assumption) (by assumption))))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.arm (by assumption) (nh_d (by assumption) (by assumption))))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.arm (by assumption)
      (nh_r_defer (by assumption) (by assumption) (by assumption) (by assumption))))

/-- Closes `SK (NH cfg) sl sl'` after `peel`. -/
syntax "hs_close" : tactic
macro_rules
  | `(tactic| hs_close) =>
    `(tactic| ((try dsimp only); repeat (first | hs_step | dsimp only)))

/-! ## The functions a response is made of -/

theorem arm_budget_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.arm_budget k cfg t = ok k') : SK (NH cfg) k.slots k'.slots :=
  SK.mono (fun _ hj => by rw [hj.2]; exact nh_bslot hw _ hj.1) (arm_budget_skw h).1

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (arm_budget_hs (by assumption) (by assumption)))

/-- A response leaves the housekeeping slot. -/
theorem sr_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}
    (hw : CfgW cfg) (h : SR cfg (fun _ => True) k k') : SK (NH cfg) k.slots k'.slots := by
  have hwp : ∀ j, WP cfg (fun _ => True) j → NH cfg j := by
    rintro j ⟨v, hv, _, ho⟩
    exact nh_own hw hv ho
  rcases h.2 with ⟨_, hs⟩ | ⟨_, hs⟩
  · exact SK.mono hwp hs
  · refine SK.mono ?_ hs
    rintro j (hj | ⟨_, hr, e⟩)
    · exact hwp j hj
    · rw [e]; exact nh_bslot hw _ hr

theorem apply_response_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {partition response cause t : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.apply_response k cfg partition response cause t = ok k') :
    SK (NH cfg) k.slots k'.slots :=
  sr_hs hw (apply_response_sr (inP := fun _ => True) (fun _ _ => trivial) trivial h).1

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (apply_response_hs (by assumption) (by assumption)))

theorem enter_safe_state_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.enter_safe_state k cfg = ok k') : SK (NH cfg) k.slots k'.slots :=
  sr_hs hw (SR.of_qs (enter_safe_state_qs (inP := fun _ => True) h))

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (enter_safe_state_hs (by assumption) (by assumption)))

theorem end_mit_window_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.end_mit_window k cfg t = ok k') : SK (NH cfg) k.slots k'.slots := by
  have hwp : ∀ j, WP cfg (fun _ => True) j → NH cfg j := by
    rintro j ⟨v, hv, _, ho⟩
    exact nh_own hw hv ho
  exact SK.mono hwp (end_mit_window_skw (inP := fun _ => True) h trivial).1

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (end_mit_window_hs (by assumption) (by assumption)))

theorem mit_violation_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t partition offender : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.mit_violation k cfg t partition offender = ok k') :
    SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.mit_violation at h
  peel h
  all_goals hs_close

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (mit_violation_hs (by assumption) (by assumption)))

/-! ## The release slots -/

/-- No Task's release-slot entry is the housekeeping slot: a Task that
needs a release slot has one below the Kernel's two, and the entry of a
Task that needs none is `NO_SLOT`. -/
def RelOk (cfg : logic.Config NT NR NP) : Prop := ∀ u, u < NT.val → NH cfg (rslot cfg u)

theorem validate_relok {cfg : logic.Config NT NR NP}
    (h : logic.Config.validate cfg = ok true) : RelOk cfg := by
  intro u hu
  by_cases hr : rslot cfg u = 255
  · have := cfg.slot_count.hBounds
    simp only [UScalarTy.U8_numBits_eq] at this
    have := (validate_ok h).sc
    unfold NH hkIdx
    omega
  · exact nh_rslot (validate_ok h) u (norel_no_slot h u hu hr)

/-- The release slot read for the Task at index `j`. -/
theorem nh_r {cfg : logic.Config NT NR NP} (hr : RelOk cfg) {j : Usize} {i : U8}
    (hi : cfg.slot_release.index_usize j = ok i) :
    NH cfg (UScalar.cast .Usize i : Usize).val := by
  obtain ⟨hb, e⟩ := index_ok hi
  have := hr j.val hb
  unfold rslot at this
  rw [U8.cast_Usize_val_eq, e]
  exact this

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (SK.arm (by assumption) (nh_r (by assumption) (by assumption))))

/-! ## The Kernel functions an entry reaches -/

theorem observe_slots {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') : k'.slots = k.slots := by
  unfold logic.kernel.Kernel.observe at h
  split at h <;> (have h := ok_inj h; subst h; rfl)

theorem observe_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64}
    (h : logic.kernel.Kernel.observe k cfg now = ok k') : SK (NH cfg) k.slots k'.slots :=
  SK.of_eq (observe_slots h)

macro_rules
  | `(tactic| hs_step) => `(tactic| refine SK.trans ?_ (observe_hs (by assumption)))

set_option maxHeartbeats 8000000 in
theorem dispatch_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {pc : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.dispatch at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem job_return_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {ec : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.job_return at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem settle_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : Option U8 × Bool} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.settle at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem budget_event_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize} (hw : CfgW cfg) (hne : NH cfg i.val)
    (h : logic.kernel.Kernel.budget_event k cfg t i = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.budget_event at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem deadline_miss_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize} (hw : CfgW cfg) (hne : NH cfg i.val)
    (h : logic.kernel.Kernel.deadline_miss k cfg t i = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.deadline_miss at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem deferred_release_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize} (hw : CfgW cfg) (hne : NH cfg i.val)
    (h : logic.kernel.Kernel.deferred_release k cfg t i = ok k') :
    SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.deferred_release at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 16000000 in
theorem periodic_release_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize} (hw : CfgW cfg) (hne : NH cfg i.val)
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') :
    SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.periodic_release at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 16000000 in
theorem intake_release_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t sp off : U8} {now : U64} (hw : CfgW cfg) (hr : RelOk cfg)
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k') :
    SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.intake_release at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem fault_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind : U8} {kn : Bool} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.fault at h
  peel h
  all_goals hs_close

set_option maxHeartbeats 8000000 in
theorem fault_of_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {kind t : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.fault_of at h
  peel h
  all_goals hs_close

macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (budget_event_hs (by assumption) (by assumption) (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_ (deadline_miss_hs (by assumption) (by assumption) (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_
      (deferred_release_hs (by assumption) (by assumption) (by assumption)))
macro_rules
  | `(tactic| hs_step) =>
    `(tactic| refine SK.trans ?_
      (periodic_release_hs (by assumption) (by assumption) (by assumption)))

set_option maxHeartbeats 16000000 in
/-- Serving a slot other than the housekeeping slot leaves the housekeeping
slot. -/
theorem serve_slot_hs {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {i : Usize} (hw : CfgW cfg) (hne : NH cfg i.val)
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : SK (NH cfg) k.slots k'.slots := by
  unfold logic.kernel.Kernel.serve_slot at h
  peel h
  all_goals hs_close

/-! ## `HK` through the Kernel's functions -/

theorem HK.keep_tk {cfg : logic.Config NT NR NP} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : HK cfg k) (hs : SK (NH cfg) k.slots k'.slots) (ht : k'.now = k.now) : HK cfg k' :=
  h.keep hs (by rw [ht])

/-- The housekeeping period is at most 2,000,000 ticks. -/
theorem hk_period_le {p : U64} (h : logic.kernel.HOUSEKEEPING_PERIOD = ok p) :
    p.val ≤ 2000000 := by
  obtain ⟨r, hr, hp⟩ := spec_returns hk_period_total
  rw [h] at hr
  have e := ok_inj hr
  subst e
  exact hp

/-- **Serving a slot keeps `HK`.** A slot other than the housekeeping slot
leaves it; the housekeeping slot, whose kind `HK` gives, is armed again for
the reading plus one period, or for the end of the operating duration when
that is sooner. -/
theorem serve_slot_hk {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {i : Usize} (hw : CfgW cfg) (hk : HK cfg k)
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : HK cfg k' := by
  by_cases hi : i.val = hkIdx cfg
  · unfold logic.kernel.Kernel.serve_slot at h
    simp only [bind_eq_ok] at h
    obtain ⟨slot, hslot, h⟩ := h
    have hsl : slot = slotAt k.slots i.val := (index_ok hslot).2
    have hkind : slot.kind = logic.time.SLOT_HOUSEKEEPING := by rw [hsl, hi]; exact hk.2.1
    have hne : ¬ slot.kind = logic.time.SLOT_END := by
      rw [hkind]; simp [logic.time.SLOT_HOUSEKEEPING, logic.time.SLOT_END]
    rw [if_neg hne, if_pos hkind] at h
    simp only [bind_eq_ok] at h
    obtain ⟨p, hp, i2, hadd, next, hnext, s, harm, h⟩ := h
    have h := ok_inj h
    subst h
    have hpl := hk_period_le hp
    have ha := u64_add_ok hadd
    have hnx : next.val ≤ k.now.val + 2000000 := by
      split at hnext
      · rename_i hgt
        have e := ok_inj hnext
        subst e
        have : cfg.operating_duration.val < i2.val := by scalar_tac
        omega
      · have e := u64_add_ok hnext
        omega
    have hat := (arm_at harm (hkIdx cfg)).2
    rw [if_pos hi.symm] at hat
    unfold HK
    dsimp only
    rw [hat]
    exact ⟨rfl, rfl, hnx⟩
  · exact hk.keep_tk (serve_slot_hs hw hi h) (serve_slot_now h)

theorem served_chain_hk {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (hw : CfgW cfg)
    (h : ServedChain cfg k k') (hk : HK cfg k) : HK cfg k' := by
  induction h with
  | done => exact hk
  | serve k k1 k' i _ hs _ ih => exact ih (serve_slot_hk hw hk hs)

/-- **A timer entry keeps `HK`.** -/
theorem timer_event_hk {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64} {rc : U32} (hw : CfgW cfg) (hk : HK cfg k)
    (h : logic.kernel.Kernel.timer_event k cfg now rc = ok k') : HK cfg k' := by
  unfold logic.kernel.Kernel.timer_event at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨k0, hobs, h⟩ := h
  have h0 : HK cfg k0 := hk.keep (observe_hs hobs) (observe_now_le hobs)
  split at h
  · have h := ok_inj h; subst h; exact h0
  · simp only [bind_eq_ok] at h
    obtain ⟨b, hb, r, hl0, hl1⟩ := h
    have hc : HK cfg { k0 with budget := b } := h0
    exact served_chain_hk hw (timer_loops_served hl0 hl1) hc

/-- **An intake keeps `HK`.** The deadline slot it may serve is the Task's
own, read from the configuration. -/
theorem intake_hk {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t sp off : U8} {now : U64} (hw : CfgW cfg) (hr : RelOk cfg)
    (hk : HK cfg k) (h : logic.kernel.Kernel.intake k cfg t sp now off = ok k') : HK cfg k' := by
  unfold logic.kernel.Kernel.intake at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨k1, hobs, i1, hi1, s, _, k2, hk2, h⟩ := h
  have h1 : HK cfg k1 := hk.keep (observe_hs hobs) (observe_now_le hobs)
  have h2 : HK cfg k2 := by
    have hd : ∀ {x}, logic.kernel.Kernel.deadline_miss k1 cfg t (UScalar.cast .Usize i1) = ok x →
        HK cfg x := fun hx =>
      h1.keep_tk (deadline_miss_hs hw (nh_d hw hi1) hx) (deadline_miss_tk hx).1
    split at hk2
    · split at hk2
      · split at hk2
        · exact hd hk2
        · have e := ok_inj hk2; subst e; exact h1
      · have e := ok_inj hk2; subst e; exact h1
    · have e := ok_inj hk2; subst e; exact h1
  exact h2.keep (intake_release_hs hw hr h) (intake_release_now h)

theorem u8_sub_ok {a b c : U8} (h : a - b = ok c) : b.val ≤ a.val ∧ c.val = a.val - b.val := by
  have := UScalar.sub_equiv a b
  simp_all

/-- The start's loop returns the configuration it was given. -/
theorem start_loop_cfg {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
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

/-- **`Kernel::start` establishes `HK`**: its last write arms the
housekeeping slot for one period, or for the end of the operating duration
when that is sooner. -/
theorem start_hk {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} (hsc : 2 ≤ cfg.slot_count.val)
    (h : logic.kernel.Kernel.start k cfg = ok k') : HK cfg k' := by
  unfold logic.kernel.Kernel.start at h
  simp only [bind_eq_ok, Aeneas.Std.uncurry] at h
  obtain ⟨⟨k1, cfg1⟩, hl, h⟩ := h
  have hc : cfg1 = cfg := start_loop_cfg hl
  subst hc
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨i, hi, e, _, sl0, _, i1, hi1, hkU, hhk, p, hp, at_, hat, s1, harm, h⟩ := h
  have h := ok_inj h
  subst h
  have ehk := ok_inj hhk
  subst ehk
  have hpl := hk_period_le hp
  have hidx : (UScalar.cast .Usize i1 : Usize).val = hkIdx cfg1 := by
    have := (u8_sub_ok hi1).2
    rw [U8.cast_Usize_val_eq, this]
    rfl
  have hav : at_.val ≤ 2000000 := by
    split at hat
    · have e := ok_inj hat; subst e; exact hpl
    · rename_i hlt
      have e := ok_inj hat; subst e
      have : ¬ p.val < cfg1.operating_duration.val := by scalar_tac
      omega
  have hslot := (arm_at harm (hkIdx cfg1)).2
  rw [if_pos hidx.symm] at hslot
  unfold HK
  dsimp only
  rw [hslot]
  exact ⟨rfl, rfl, by dsimp only; omega⟩

/-! ## `HK` and the started flag together -/

/-- From `k` to `k'` the started flag is as it was and `HK` is kept. -/
def Kp (cfg : logic.Config NT NR NP) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  k'.started = k.started ∧ (HK cfg k → HK cfg k')

theorem Kp.refl (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE) :
    Kp cfg k k := ⟨rfl, id⟩

theorem Kp.trans {cfg : logic.Config NT NR NP} {a b c : logic.kernel.Kernel NT NR NP NL NS NE}
    (h1 : Kp cfg a b) (h2 : Kp cfg b c) : Kp cfg a c :=
  ⟨h2.1.trans h1.1, fun h => h2.2 (h1.2 h)⟩

section kp
variable {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}

theorem dispatch_kp {t : U8} {pc : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.dispatch k cfg t pc = ok k') : Kp cfg k k' :=
  ⟨dispatch_sk h, fun hk => hk.keep_tk (dispatch_hs hw h) (dispatch_tk h).1⟩

theorem job_return_kp {ec : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.job_return k cfg ec = ok k') : Kp cfg k k' :=
  ⟨job_return_sk h, fun hk => hk.keep_tk (job_return_hs hw h) (job_return_tk h).1⟩

theorem settle_kp {r : Option U8 × Bool} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k')) : Kp cfg k k' :=
  ⟨settle_sk h, fun hk => hk.keep_tk (settle_hs hw h) (settle_tk h).1⟩

theorem svc_lock_kp {r : U8} {v : Bool}
    (h : logic.kernel.Kernel.svc_lock k cfg r = ok (v, k')) : Kp cfg k k' :=
  ⟨svc_lock_sk h, fun hk => hk.keep_tk (SK.of_eq (svc_lock_slots h)) (svc_lock_tk h).1⟩

theorem svc_unlock_kp {r : U8} {v : Bool}
    (h : logic.kernel.Kernel.svc_unlock k cfg r = ok (v, k')) : Kp cfg k k' :=
  ⟨svc_unlock_sk h, fun hk => hk.keep_tk (SK.of_eq (svc_unlock_slots h)) (svc_unlock_tk h).1⟩

theorem intake_kp {t sp off : U8} {now : U64} (hw : CfgW cfg) (hr : RelOk cfg)
    (h : logic.kernel.Kernel.intake k cfg t sp now off = ok k') : Kp cfg k k' :=
  ⟨intake_sk h, fun hk => intake_hk hw hr hk h⟩

theorem timer_event_kp {now : U64} {rc : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.timer_event k cfg now rc = ok k') : Kp cfg k k' := by
  refine ⟨?_, fun hk => timer_event_hk hw hk h⟩
  unfold logic.kernel.Kernel.timer_event at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨k0, hobs, h⟩ := h
  have h0 := observe_sk hobs
  split at h
  · have h := ok_inj h; subst h; exact h0
  · simp only [bind_eq_ok] at h
    obtain ⟨b, hb, r, hl0, hl1⟩ := h
    have := served_chain_sk (timer_loops_served hl0 hl1)
    exact this.trans h0

theorem fault_kp {kind : U8} {kn : Bool} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.fault k cfg kind kn = ok k') : Kp cfg k k' :=
  ⟨fault_sk h, fun hk => hk.keep_tk (fault_hs hw h) (fault_tk h).1⟩

theorem fault_of_kp {kind t : U8} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.fault_of k cfg kind t = ok k') : Kp cfg k k' :=
  ⟨fault_of_sk h, fun hk => hk.keep_tk (fault_of_hs hw h) (fault_of_tk h).1⟩

theorem record_event_kp {kind t : U8}
    (h : logic.kernel.Kernel.record_event k cfg kind t = ok k') : Kp cfg k k' := by
  refine ⟨record_event_sk h, fun hk => hk.keep_tk ?_ (record_event_tk h).1⟩
  unfold logic.kernel.Kernel.record_event at h
  peel h
  exact SK.of_eq (push_event_slots h)

theorem ack_reinit_kp {p : U8}
    (h : logic.kernel.Kernel.ack_reinit k cfg p = ok k') : Kp cfg k k' := by
  obtain ⟨a, rfl⟩ := ack_reinit_upd h
  exact Kp.refl _ _

theorem ack_stop_dma_kp {p : U8}
    (h : logic.kernel.Kernel.ack_stop_dma k cfg p = ok k') : Kp cfg k k' := by
  obtain ⟨a, rfl⟩ := ack_stop_dma_upd h
  exact Kp.refl _ _

theorem push_event_kp {kind task partition : U8} {prs : U64} {detail : U32}
    (h : logic.kernel.Kernel.push_event k cfg kind task partition prs detail = ok k') :
    Kp cfg k k' :=
  ⟨push_event_sk h, fun hk => hk.keep_tk (SK.of_eq (push_event_slots h)) (push_event_tk h).1⟩

theorem enter_safe_state_kp (hw : CfgW cfg)
    (h : logic.kernel.Kernel.enter_safe_state k cfg = ok k') : Kp cfg k k' :=
  ⟨enter_safe_state_sk h,
    fun hk => hk.keep_tk (enter_safe_state_hs hw h) (enter_safe_state_tk h).1⟩

theorem boot_check_failed_kp {f : U32} (hw : CfgW cfg)
    (h : logic.kernel.Kernel.boot_check_failed k cfg f = ok k') : Kp cfg k k' := by
  unfold logic.kernel.Kernel.boot_check_failed at h
  simp only [bind_eq_ok] at h
  obtain ⟨k1, h1, h⟩ := h
  exact (push_event_kp h1).trans (enter_safe_state_kp hw h)

theorem boot_info_kp {x y : Bool}
    (h : logic.kernel.Kernel.boot_info k cfg x y = ok k') : Kp cfg k k' := by
  unfold logic.kernel.Kernel.boot_info at h
  simp only [bind_eq_ok] at h
  obtain ⟨k1, h1, h⟩ := h
  have a : Kp cfg k k1 := by
    split at h1
    · exact push_event_kp h1
    · have e := ok_inj h1; subst e; exact Kp.refl _ _
  refine a.trans ?_
  split at h
  · exact push_event_kp h
  · have e := ok_inj h; subst e; exact Kp.refl _ _

end kp

/-! ## The methods of the linked Kernel -/

/-- The linked Kernel has the configuration `cfg0`, and once started its
Kernel state has `HK`. -/
def HI (cfg0 : logic.Config NT NR NP) (b : arch.bound.Bound NT NR NP NL NS NE) : Prop :=
  b.cfg = cfg0 ∧ (b.kernel.started = true → HK cfg0 b.kernel)

section bound
variable {cfg0 : logic.Config NT NR NP} {b b' : arch.bound.Bound NT NR NP NL NS NE}

theorem HI.same (hi : HI cfg0 b) (hc : b'.cfg = b.cfg) (hk : b'.kernel = b.kernel) :
    HI cfg0 b' := by
  unfold HI at *
  rw [hc, hk]
  exact hi

theorem HI.kp (hi : HI cfg0 b) (hc : b'.cfg = b.cfg) (hk : Kp b.cfg b.kernel b'.kernel) :
    HI cfg0 b' := by
  obtain ⟨e, h2⟩ := hi
  subst e
  exact ⟨hc, fun hs => hk.2 (h2 (by rw [← hk.1]; exact hs))⟩

theorem bstart_hi (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start b = ok b') : HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start at h
  split at h
  · have h := ok_inj h; subst h; exact hi
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    obtain ⟨e, _⟩ := hi
    subst e
    exact ⟨rfl, fun _ => start_hk hw.sc hk⟩

theorem bdispatch_hi {t : U8} {pc : U32} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch b t pc = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch at h
  simp only [bind_eq_ok] at h
  obtain ⟨k, hk, ⟨r, k1⟩, hs, h⟩ := h
  have h := ok_inj h; subst h
  have hd : Kp b.cfg b.kernel k := by
    split at hk
    · simp only [bind_eq_ok] at hk
      obtain ⟨e, _, hk⟩ := hk
      split at hk
      · exact dispatch_kp hwb hk
      · have hk := ok_inj hk; subst hk; exact Kp.refl _ _
    · have hk := ok_inj hk; subst hk; exact Kp.refl _ _
  exact hi.kp rfl (hd.trans (settle_kp hwb hs))

theorem bjob_return_hi {ec : U32} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return b ec = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return at h
  split at h
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact hi.kp rfl (job_return_kp hwb hk)
  · have h := ok_inj h; subst h; exact hi

theorem bsvc_lock_hi {r : U8} {v : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock b r = ok (v, b')) :
    HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock at h
  split at h
  · have h := ok_inj h; cases h; exact hi
  · simp only [bind_eq_ok, lift, bind_ok] at h
    split at h
    · have h := ok_inj h; cases h; exact hi
    · simp only [bind_eq_ok] at h
      obtain ⟨⟨v1, k⟩, hk, h⟩ := h
      have h := ok_inj h; cases h
      exact hi.kp rfl (svc_lock_kp hk)

theorem bsvc_unlock_hi {r : U8} {v : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock b r = ok (v, b')) :
    HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock at h
  split at h
  · have h := ok_inj h; cases h; exact hi
  · simp only [bind_eq_ok] at h
    obtain ⟨⟨v1, k⟩, hk, h⟩ := h
    have h := ok_inj h; cases h
    exact hi.kp rfl (svc_unlock_kp hk)

theorem bsettle_hi {p : Option U8 × Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle b = ok (p, b')) :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle at h
  simp only [bind_eq_ok] at h
  obtain ⟨⟨p1, k⟩, hk, h⟩ := h
  have h := ok_inj h; cases h
  exact hi.kp rfl (settle_kp hwb hk)

theorem bintake_hi {t sp off : U8} {now : U64} (hw : CfgW cfg0) (hr : RelOk cfg0)
    (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.intake b t sp now off = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  have hrb : RelOk b.cfg := by rw [hi.1]; exact hr
  obtain ⟨hc, e | ⟨_, off1, _, hk⟩⟩ := bound_intake h
  · exact hi.same hc e
  · exact hi.kp hc (intake_kp hwb hrb hk)

theorem btimer_event_hi {now : U64} {rc : U32} (hw : CfgW cfg0) (hr : RelOk cfg0)
    (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event b now rc = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event at h
  simp only [bind_eq_ok] at h
  obtain ⟨now1, _, k, hk, h⟩ := h
  have h := ok_inj h; subst h
  exact hi.kp rfl (timer_event_kp hwb hk)

theorem bfault_hi {kind : U8} {kn : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault b kind kn = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  obtain ⟨hk, hc⟩ := bound_fault h
  exact hi.kp hc (fault_kp hwb hk)

theorem bfault_of_hi {kind t : U8} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of b kind t = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  split at h
  · simp only [bind_eq_ok] at h
    obtain ⟨k, hk, h⟩ := h
    have h := ok_inj h; subst h
    exact hi.kp rfl (fault_of_kp hwb hk)
  · have h := ok_inj h; subst h; exact hi

theorem brecord_event_hi {kind t : U8} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.record_event b kind t = ok b') :
    HI cfg0 b' := by
  obtain ⟨hc, e | hk⟩ := bound_record_event h
  · exact hi.same hc e
  · exact hi.kp hc (record_event_kp hk)

theorem btake_reinit_hi {p : U8} {v : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit b p = ok (v, b')) :
    HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  split at h
  · have h := ok_inj h; cases h; exact hi
  · simp only [bind_eq_ok] at h
    obtain ⟨v1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨k, hk, h⟩ := h
      have h := ok_inj h; cases h
      exact hi.kp rfl (ack_reinit_kp hk)
    · have h := ok_inj h; cases h; exact hi

theorem btake_stop_dma_hi {p : U8} {v : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0)
    (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma b p = ok (v, b')) :
    HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  split at h
  · have h := ok_inj h; cases h; exact hi
  · simp only [bind_eq_ok] at h
    obtain ⟨v1, _, h⟩ := h
    split at h
    · simp only [bind_eq_ok] at h
      obtain ⟨k, hk, h⟩ := h
      have h := ok_inj h; cases h
      exact hi.kp rfl (ack_stop_dma_kp hk)
    · have h := ok_inj h; cases h; exact hi

theorem bboot_failed_hi {f : U32} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_failed b f = ok b') :
    HI cfg0 b' := by
  have hwb : CfgW b.cfg := by rw [hi.1]; exact hw
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_failed at h
  simp only [bind_eq_ok] at h
  obtain ⟨k, hk, h⟩ := h
  have h := ok_inj h; subst h
  exact hi.kp rfl (boot_check_failed_kp hwb hk)

theorem bboot_info_hi {x y : Bool} (hw : CfgW cfg0) (hr : RelOk cfg0) (hi : HI cfg0 b)
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info b x y = ok b') :
    HI cfg0 b' := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info at h
  simp only [bind_eq_ok] at h
  obtain ⟨k, hk, h⟩ := h
  have h := ok_inj h; subst h
  exact hi.kp rfl (boot_info_kp hk)

end bound

/-! ## The entry cores -/

/-- `BX`, with `HI`. -/
def BXH (cfg0 : logic.Config NT NR NP) (b : arch.bound.Bound NT NR NP NL NS NE) : Prop :=
  BX b ∧ HI cfg0 b

variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}

/-- The entry's observation of the time base (2026-12-03) keeps `HI`: the
slots are as they were and the reading is not earlier. -/
theorem bobserve_hi {cfg0 : logic.Config NT NR NP} {b b' : arch.bound.Bound NT NR NP NL NS NE}
    {now : U64}
    (h : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe b now = ok b')
    (hi : HI cfg0 b) : HI cfg0 b' := by
  obtain ⟨hc, _, _, n1, _, _, hk⟩ := bobserve_k h
  obtain ⟨e, h2⟩ := hi
  refine ⟨hc.trans e, fun hs => ?_⟩
  have hst : b.kernel.started = true := by
    rw [observe_sk hk] at hs; exact hs
  rw [← e]
  exact (e ▸ h2 hst).keep (observe_hs hk) (observe_now_le hk)

/-- The assumption class of the entry cores, for the Kernel that is linked,
with `HI` in the invariant. -/
theorem bound_kopst_hk (hb : IsBoundT ki) {cfg0 : logic.Config NT NR NP} (hW : CfgW cfg0)
    (hR : RelOk cfg0) : KOpsT ki (BXH cfg0) NT.val NP.val where
  depth := fun k hk => KOpsT.depth (self := bound_kopst hb) k hk.1
  top := fun k hk => KOpsT.top (self := bound_kopst hb) k hk.1
  job_info := fun k t hk => KOpsT.job_info (self := bound_kopst hb) k t hk.1
  stack_at := fun k i hk => KOpsT.stack_at (self := bound_kopst hb) k i hk.1
  is_killed := fun k t hk => KOpsT.is_killed (self := bound_kopst hb) k t hk.1
  eligible := fun k t hk => KOpsT.eligible (self := bound_kopst hb) k t hk.1
  basepri_now := fun k hk => KOpsT.basepri_now (self := bound_kopst hb) k hk.1
  next_compare := fun k hk => KOpsT.next_compare (self := bound_kopst hb) k hk.1
  source_masked := fun k t hk => KOpsT.source_masked (self := bound_kopst hb) k t hk.1
  partition_stopped := fun k p hk => KOpsT.partition_stopped (self := bound_kopst hb) k p hk.1
  partition_view := fun k p hk => KOpsT.partition_view (self := bound_kopst hb) k p hk.1
  dma_permitted := fun k p a c hk => KOpsT.dma_permitted (self := bound_kopst hb) k p a c hk.1
  in_ro_window := fun k p a hk => KOpsT.in_ro_window (self := bound_kopst hb) k p a hk.1
  message_permitted := fun k p a c hk => KOpsT.message_permitted (self := bound_kopst hb) k p a c hk.1
  safe_state := fun k hk => KOpsT.safe_state (self := bound_kopst hb) k hk.1
  task_count := fun k hk => KOpsT.task_count (self := bound_kopst hb) k hk.1
  partition_count := fun k hk => KOpsT.partition_count (self := bound_kopst hb) k hk.1
  config_checksum := fun k hk => KOpsT.config_checksum (self := bound_kopst hb) k hk.1
  layout_checksum := fun k hk => KOpsT.layout_checksum (self := bound_kopst hb) k hk.1
  start := fun k hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.start (self := bound_kopst hb) k hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.start k = ok r := by
      rw [← hb.start]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bstart_hi hW hR hk.2 e⟩
  dispatch := fun k t pc hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.dispatch (self := bound_kopst hb) k t pc hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.dispatch k t pc = ok r := by
      rw [← hb.dispatch]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bdispatch_hi hW hR hk.2 e⟩
  job_return := fun k e hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.job_return (self := bound_kopst hb) k e hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.job_return k e = ok r := by
      rw [← hb.job_return]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bjob_return_hi hW hR hk.2 e⟩
  svc_lock := fun k x hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.svc_lock (self := bound_kopst hb) k x hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_lock k x = ok r := by
      rw [← hb.svc_lock]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bsvc_lock_hi hW hR hk.2 (v := r.1) e⟩
  svc_unlock := fun k x hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.svc_unlock (self := bound_kopst hb) k x hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.svc_unlock k x = ok r := by
      rw [← hb.svc_unlock]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bsvc_unlock_hi hW hR hk.2 (v := r.1) e⟩
  intake := fun k t p now o hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.intake (self := bound_kopst hb) k t p now o hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.intake k t p now o = ok r := by
      rw [← hb.intake]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bintake_hi hW hR hk.2 e⟩
  timer_event := fun k now rc hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.timer_event (self := bound_kopst hb) k now rc hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.timer_event k now rc = ok r := by
      rw [← hb.timer_event]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, btimer_event_hi hW hR hk.2 e⟩
  observe := fun k now hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.observe (self := bound_kopst hb) k now hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.observe k now = ok r := by
      rw [← hb.observe]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bobserve_hi e hk.2⟩
  fault := fun k kind kn hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.fault (self := bound_kopst hb) k kind kn hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault k kind kn = ok r := by
      rw [← hb.fault]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bfault_hi hW hR hk.2 e⟩
  fault_of := fun k kind t hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.fault_of (self := bound_kopst hb) k kind t hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.fault_of k kind t = ok r := by
      rw [← hb.fault_of]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bfault_of_hi hW hR hk.2 e⟩
  record_event := fun k kind t hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.record_event (self := bound_kopst hb) k kind t hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.record_event k kind t = ok r := by
      rw [← hb.record_event]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, brecord_event_hi hW hR hk.2 e⟩
  take_reinit := fun k p hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.take_reinit (self := bound_kopst hb) k p hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_reinit k p = ok r := by
      rw [← hb.take_reinit]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, btake_reinit_hi hW hR hk.2 (v := r.1) e⟩
  take_stop_dma := fun k p hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.take_stop_dma (self := bound_kopst hb) k p hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.take_stop_dma k p = ok r := by
      rw [← hb.take_stop_dma]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, btake_stop_dma_hi hW hR hk.2 (v := r.1) e⟩
  boot_failed := fun k f hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.boot_failed (self := bound_kopst hb) k f hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_failed k f = ok r := by
      rw [← hb.boot_failed]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bboot_failed_hi hW hR hk.2 e⟩
  boot_info := fun k x y hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.boot_info (self := bound_kopst hb) k x y hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.boot_info k x y = ok r := by
      rw [← hb.boot_info]; exact hr
    exact (WP.spec_ok _).mpr ⟨hp, bboot_info_hi hW hR hk.2 e⟩
  settle := fun k hk => by
    obtain ⟨r, hr, hp⟩ := spec_returns (KOpsT.settle (self := bound_kopst hb) k hk.1)
    rw [hr]
    have e : arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelOps.settle k = ok r := by
      rw [← hb.settle]; exact hr
    exact (WP.spec_ok _).mpr ⟨⟨hp.1, bsettle_hi hW hR hk.2 (p := r.1) e⟩, hp.2⟩
  validate := fun k => KOpsT.validate (self := bound_kopst hb) k


variable {A T : Type} {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T}

theorem svc_core_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {frame frame' : Array U32 8#usize} {number : U8}
    {r : _} (hk : BX b) (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (h : arch.cm4.entry.svc_core ki ai ti b hw tables state frame number
      = ok (r, b', hw', st', frame')) : BX b' ∧ HI b.cfg b' := by
  have := bound_kopst_hk hb hW hR
  have s := svc_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state frame number
    ⟨hk, hi⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem irq_entry_core_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {ipsr psp control er : U32}
    {r : _} (hk : BX b) (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (hcp : state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : arch.cm4.entry.irq_entry_core ki ai ti b hw tables state ipsr psp control er
      = ok (r, b', hw', st')) : BX b' ∧ HI b.cfg b' := by
  have := bound_kopst_hk hb hW hR
  have s := irq_entry_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state ipsr psp control er
    ⟨hk, hi⟩ hcp
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem start_core_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {r : _} (hk : BX b) (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (h : arch.cm4.entry.start_core ki ai ti b hw tables state = ok (r, b', hw', st')) :
    BX b' ∧ HI b.cfg b' := by
  have := bound_kopst_hk hb hW hR
  have s := start_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state ⟨hk, hi⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem fault_core_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {kind : U8} {ink : Bool}
    {r : _} (hk : BX b) (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (h : arch.cm4.entry.fault_core ki ai ti b hw tables state kind ink = ok (r, b', hw', st')) :
    BX b' ∧ HI b.cfg b' := by
  have := bound_kopst_hk hb hW hR
  have s := fault_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state kind ink
    ⟨hk, hi⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'

theorem epilogue_core_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} {hw hw' : A} {tables : T}
    {state st' : arch.cm4.plan.ArchState} {n : U32}
    {r : _} (hk : BX b) (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (h : arch.cm4.entry.epilogue_core ki ai ti b hw tables state n = ok (r, b', hw', st')) :
    BX b' ∧ HI b.cfg b' := by
  have := bound_kopst_hk hb hW hR
  have s := epilogue_core_t (ki := ki) (ai := ai) (ti := ti) b hw tables state n ⟨hk, hi⟩
  rw [h] at s
  have s' := (WP.spec_ok _).mp s
  exact s'


/-- **Every entry core of the linked Kernel keeps the housekeeping slot
armed within one period.** Whichever of the five cores returned `b'` when
called on `b`: the configuration is the one it found, and if `b`'s Kernel,
once started, has `HK`, then so has `b'`'s. A Kernel not yet started has
it vacuously, and the start entry's `Kernel::start` establishes it. -/
theorem coreret_hk [HwT ai] [TabT ti NT.val NP.val] (hb : IsBoundT ki)
    {b b' : arch.bound.Bound NT NR NP NL NS NE} (hk : BX b)
    (hW : CfgW b.cfg) (hR : RelOk b.cfg) (hi : HI b.cfg b)
    (hcp : ∀ (hw hw' : A) (tables : T) (state st' : arch.cm4.plan.ArchState)
      (ipsr psp control er : U32) r,
      arch.cm4.entry.irq_entry_core ki ai ti b hw tables state ipsr psp control er
        = ok (r, b', hw', st') →
      state.current_partition = 255#u8 ∨ state.current_partition.val < NP.val)
    (h : CoreRet ki ai ti b b') : BX b' ∧ HI b.cfg b' := by
  rcases h with ⟨_, _, _, _, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, _, _, _, h⟩ |
    ⟨_, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, _, h⟩ | ⟨_, _, _, _, _, _, _, h⟩ | ⟨_, h⟩
  · exact svc_core_hk (ai := ai) (ti := ti) hb hk hW hR hi h
  · exact irq_entry_core_hk (ai := ai) (ti := ti) hb hk hW hR hi (hcp _ _ _ _ _ _ _ _ _ _ h) h
  · exact start_core_hk (ai := ai) (ti := ti) hb hk hW hR hi h
  · exact fault_core_hk (ai := ai) (ti := ti) hb hk hW hR hi h
  · exact epilogue_core_hk (ai := ai) (ti := ti) hb hk hW hR hi h
  · obtain ⟨t, _, ho⟩ := observe_core_k hb.observe h
    obtain ⟨r, hr, hp⟩ := spec_returns (bobserve_x b t hk)
    rw [ho] at hr
    cases ok_inj hr
    exact ⟨hp, bobserve_hi ho hi⟩

/-- **The spacing of two readings, from `HK`.** After an entry that left
`HK`, if the true instant `prev` of the last reading is not before the
Kernel's reading, and the next reading is taken at `at_`, no later than
`latency` ticks after the instant the housekeeping slot is armed for, with
`latency` at most 4,290,000,000 ticks, then `at_` is less than one counter
period (2^32 ticks) after `prev`: the second conjunct of
`Hw.counterReads`, the premise of the wrap extension
(`Hw/TimeBaseProofs.lean`, `extend_spec`). -/
theorem hk_reading_spaced {cfg : logic.Config NT NR NP}
    {k : logic.kernel.Kernel NT NR NP NL NS NE} (hk : HK cfg k) {prev at_ latency : Nat}
    (hkn : k.now.val ≤ prev)
    (hlat : at_ ≤ (slotAt k.slots (hkIdx cfg)).at.val + latency)
    (hl : latency ≤ 4290000000) : at_ < prev + 0x1_0000_0000 := by
  have := hk.2.2
  omega

end P18
