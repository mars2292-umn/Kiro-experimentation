import Tab.Qemu.WitnessBoot
import Tab.Qemu.WitnessChecked
import Sched.JobRuns
import Sched.EntryCallsAll
open Aeneas Aeneas.Std Result ControlFlow

/-! # Property 18 on a whole case (2026-12-16)

The seventeen per-execution theorems of Property 18
(`Sched/EntryCalls.lean`, `Sched/EntryCallsAll.lean`) have many premises.
Each was witnessed on its own; that all of them hold together was not
shown. Here it is: every one of the seventeen is applied, with no premise
left, to one system and one execution.

- The system is the QEMU demo: the generated tables, the linked Kernel,
  the register model's hardware.
- `BootRun`: the execution. `boot_core` returned `true`
  (`Tab/Qemu/WitnessBoot.lean`), `start_core` returned, and from there a
  whole Job of Task 0 ran: its Release, its dispatch, a lock, the unlock,
  its end (`Sched/JobExec.lean`). `witness_BootRun`: there is one, from
  every state of the hardware and of the Kernel's static.
- The analysis is the compiled Analyzer's answer for that system
  (`witness_analysis`): Task 0 is schedulable with a response bound of
  249,220 ticks.
- `Met`: what each theorem concludes, at each of the four states where the
  Job is pending or in progress (after the Release, the dispatch, the lock
  and the unlock): there is a state of the run with that Kernel state in
  which Task 0 has work, and the time since its Release is below the bound.
- `timing_exec` … `timing_reg`: the seventeen, each named for the theorem
  its proof applies.
- `timing_reached`: the same of a state the model's run reaches, which the
  theorems' own conclusion does not say. `witness_timing`: its closed
  form.

What it is not. One configuration and one Job. The model's clock reads 0
at every entry and each Kernel section is taken to cost 0, so the bound is
met with room no hardware has; the timing data are the repository's
placeholders. The platform's boot checks are answered by the model, and
the entries after the start are called on one fixed architecture state
(`Tab/Qemu/WitnessJob.lean`). It shows that the theorems' premises can all
hold together on the compiled functions, not that a board meets them.
Handwritten; no `sorry`. -/

namespace rsk_system
open P18
open rsk_analyzer.terms (Verdict)

/-- The group priorities the hardware holds at the boot's return. -/
noncomputable abbrev groupQ (hw0 : HWJ) : Nat → Nat := groupOf (hv2P (lv := id)) hw0

/-- The execution, from the boot. -/
structure BootRun (tb : TbJ) (k : KW) (hwr : HWJ) (b0 : BW) (hw0 : HWJ)
    (s0 : _root_.rsk_kernel.arch.cm4.plan.ArchState) (σ μ : Nat → MSJ) : Prop where
  cfg : ∃ g, CONFIG = ok g ∧ (σ 0).b.cfg = toK g
  boot : ∃ g v sr, CONFIG = ok g ∧
    _root_.rsk_kernel.arch.cm4.entry.boot_core kiJ aiJ tiT (coldW g k v) hwr tb sr
      = ok (true, b0, hw0, s0)
  start : ∃ s1, _root_.rsk_kernel.arch.cm4.entry.start_core kiJ aiJ tiT b0 hw0 tb s0
    = ok (false, (σ 0).b, (σ 0).hw, s1)
  first : Start tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (σ 0).b.cfg 0#u8 (σ 0)
  jobm : JobM kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupQ hw0) (σ 0).b.cfg
    0#u8 0#u8 25#u32 36#u32 stJ frJ
  whole : Whole kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupQ hw0) (σ 0).b.cfg
    0#u8 (vecOf 36#u32) stJ σ μ

theorem tot_start' (tb : TbJ) (b : BW) (hw : HWJ) (st) (h : BX b) :
    ∃ safe b' hw' st', _root_.rsk_kernel.arch.cm4.entry.start_core kiJ aiJ tiT b hw tb st
      = ok (safe, b', hw', st') ∧ BX b' := by
  have := bound_kopst_nh (ki := kiJ) isb (nohist _ _ _ _ _ _)
  have := tabtJ
  have : GhostT := ghostT
  obtain ⟨⟨safe, b', hw', st'⟩, h1, h2⟩ := spec_returns
    (start_core_t (ki := kiJ) (ai := aiJ) (ti := tiT) b hw tb st h)
  exact ⟨safe, b', hw', st', h1, h2⟩

/-- At the boot's return the timer's vector has the Kernel level. -/
theorem group_timer {tb : TbJ} {k b0 : BW} {hwr hw0 : HWJ} {sr s0}
    (h : _root_.rsk_kernel.arch.cm4.entry.boot_core kiJ aiJ tiT k hwr tb sr = ok (true, b0, hw0, s0)) :
    groupQ hw0 25 = 0 := by
  obtain ⟨irqs, hi, hv⟩ := boot_core_vectors (h2 := hv2P (lv := id)) h rfl
  have hi' : tiT.irq_count tb = ok 32#u16 := by
    show ok Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT = _
    unfold Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT; rfl
  cases ok_inj (hi'.symm.trans hi)
  have hb : tiT.binding tb 25#u16 = ok _root_.rsk_kernel.arch.cm4.entry.Binding.Kernel := by
    show Sys.Insts.Rsk_kernelArchSystemTables.binding 25#u16 = _
    unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
    rw [timer_vector_eq]; simp
  obtain ⟨i, hi0, _⟩ := spec_returns (encode_level_total 0#u8 (by decide))
  have h2 := (hv 25#u16 (by decide) (by decide) _ hb i hi0).1
  have h3 := encode_level_ok hi0
  unfold groupQ groupOf
  show ((hv2P hw0).prio 25).getD 256 = 0
  have h2 : (hv2P hw0).prio 25 = some i.val := h2
  rw [h2]
  show i.val = 0
  rw [h3]; decide

/-- **The execution exists**, from every Kernel state in its static and
every state of the hardware the Reset leaves. -/
theorem witness_BootRun (tb : TbJ) (k : KW) (hwr : HWJ) :
    ∃ b0 hw0 s0 σ μ, BootRun tb k hwr b0 hw0 s0 σ μ := by
  obtain ⟨g, _, hg, _⟩ := bound_config_init
  obtain ⟨b0, hw0, s0, hboot, hx, hcf, hinit⟩ := witness_boot tb hg k (default) hwr default
  have hc := cfgj hg
  have hT := facts tb
  have nt : NT.val = (7#usize : Usize).val := by rw [nt_eq]
  have hl := hcf ▸ hc.lev
  have hvec := vectors_ok_of_boot (h2 := hv2P (lv := id)) (vector := vectorOf) isb (by decide) hboot hl
    (tabJ tb) hT.irq hT.range (by rw [← nt]; exact hT.dvt) (by rw [← nt]; exact hT.asc)
  have J : JobM kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupQ hw0) (toK g)
      0#u8 0#u8 25#u32 36#u32 stJ frJ :=
    { jobm tb hc with
      vec := hcf ▸ hvec
      tg := by rw [show vecOf 25#u32 = 25#u16 by decide]; exact group_timer hboot }
  obtain ⟨safe, b1, hw1, s1, hstart, hx1⟩ := tot_start' tb b0 hw0 s0 hx
  obtain ⟨tc, htc, hkd, hof, _⟩ := hc.task
  have S := start_start (hv := hvP (lv := id)) (pv := pvP (lv := id)) (t0 := 0#u8) (cfg := toK g) isb
    (by decide) (tabJ tb) hc.rel htc hkd hof (by decide) hcf hinit hstart hx1
    (boot_core_en (pv := pvP (lv := id)) hboot hT.irq hT.range)
  have hs : safe = false := S.safe
  subst hs
  have hc1 : b1.cfg = toK g := S.hc
  obtain ⟨σ, μ, e, W⟩ := whole_exists J jobpQ S
  refine ⟨b0, hw0, s0, σ, μ, ⟨g, hg, by rw [e]; exact hc1⟩, ⟨g, _, _, hg, hboot⟩,
    ⟨s1, by rw [e]; exact hstart⟩, ?_, ?_, ?_⟩
  · rw [e]; show Start _ _ _ _ _ b1.cfg _ _; rw [hc1]; exact S
  · rw [e]; show JobM _ _ _ _ _ _ _ _ b1.cfg _ _ _ _ _ _; rw [hc1]; exact J
  · rw [e]; show Whole _ _ _ _ _ _ _ _ b1.cfg _ _ _ _ _; rw [hc1]; exact W


section
variable {tb : TbJ} {k : KW} {hwr : HWJ} {b0 : BW} {hw0 : HWJ}
  {s0 : _root_.rsk_kernel.arch.cm4.plan.ArchState} {σ μ : Nat → MSJ} {i : Nat}

/-- What the theorems conclude of Task 0 at a state: some state of the run
with that Kernel state, and in the invariant of its phase, has work of
Task 0 left, less than 249,220 ticks after its Release. -/
def Met (I : KSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize → Prop) (kk : KW) : Prop :=
  ∃ x : KSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize, x.k = kk ∧ I x ∧
    0 < x.pend 0 + x.run 0 ∧ ∃ a, x.jl 0 = some a ∧ x.now < a + 249820

theorem met (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) {v : Verdict}
    (hr : v.r.val = 249820) {ph : JPh} (hp : ph = phE i)
    (h : ∃ x : KSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize, x.k = (σ i).b.kernel ∧
      JI 0#u8 ph x ∧ (0 < x.pend 0 + x.run 0 → ∃ a, x.jl 0 = some a ∧ x.now < a + v.r.val)) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  subst hp
  obtain ⟨x, hk, hi, hb⟩ := h
  have hpos := whole_live R.whole (by decide) h1 h4 hk hi
  rw [hr] at hb
  exact ⟨x, hk, hi, hpos, hb hpos⟩

theorem phP_two (i : Nat) : phP (2 * i) = phE i := by unfold phP; congr 1; omega

namespace BootRun

theorem prio (R : BootRun tb k hwr b0 hw0 s0 σ μ) (j : Nat) (t : rsk_analyzer.terms.TaskIn)
    (h : tasksQ.val[j]? = some t) :
    0 < t.priority.val ∧ P18.prio (σ 0).b.cfg j = t.priority.val := by
  obtain ⟨g, hg, hc⟩ := R.cfg
  rw [hc]; exact hprioQ hg j t h

theorem lock (R : BootRun tb k hwr b0 hw0 s0 σ μ) (i : Nat) (ti : rsk_analyzer.terms.TaskIn) (k r : Nat)
    (hi : tasksQ.val[i]? = some ti) (hk : k < (7#usize : Usize).val)
    (hlt : P18.prio (σ 0).b.cfg k < P18.prio (σ 0).b.cfg i)
    (hle : P18.prio (σ 0).b.cfg i ≤ ceil (σ 0).b.cfg r) :
    lockQ k r = 0 ∨ ∃ (j : Nat) (s : rsk_analyzer.terms.Site) (l : rsk_analyzer.terms.TaskIn),
      sitesQ.val[j]? = some s ∧ tasksQ.val[s.task.val]? = some l ∧ l.priority.val < ti.priority.val
      ∧ ti.priority.val ≤ s.ceiling.val ∧ lockQ k r ≤ rsk_analyzer.candidateOf ti l s paramsQ := by
  obtain ⟨g, hg, hc⟩ := R.cfg
  rw [hc] at hlt hle; exact hLQ hg i ti k r hi hk hlt hle

/-- The eight structures, for the parameters the Analyzer's inputs give. -/
theorem eight (_ : BootRun tb k hwr b0 hw0 s0 σ μ) (ph : JPh) :
    Eight (NL := 6#usize) (NS := 23#usize) (NE := 32#usize) (JI 0#u8 ph)
      (JG (σ 0).b.cfg 0#u8 ph) (σ 0).b.cfg runQ (hkSrc (7#usize : Usize).val) :=
  eight_job (by decide) jobpQ ph _

theorem facts (_ : BootRun tb k hwr b0 hw0 s0 σ μ) : TablesFacts tiT tb vectorOf (7#usize : Usize).val
    Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT := by
  have h := rsk_system.facts tb
  rwa [nt_eq] at h

theorem zero (R : BootRun tb k hwr b0 hw0 s0 σ μ) : σ 0 = ⟨(σ 0).b, (σ 0).hw, false⟩ := by
  rw [← R.first.safe]

/-- The machine's execution up to phase `i`. -/
theorem runp (R : BootRun tb k hwr b0 hw0 s0 σ μ) (hi : i ≤ 5) :
    RunG (MStep kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) (groupQ hw0))
      (OkP (σ 0).b.cfg 0#u8 phP) ⟨(σ 0).b, (σ 0).hw, false⟩ (2 * i) (σ i) := by
  rw [← R.zero]; exact whole_execp_at R.whole i hi

/-- That of a machine with the window. -/
theorem runw (R : BootRun tb k hwr b0 hw0 s0 σ μ) {step : MSLJ → MSLJ → Prop}
    (M : WinM kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) (groupQ hw0) step) (hi : i ≤ 5) :
    ∃ a, RunG step (OkL tiT tb (σ 0).b.cfg 0#u8) ⟨⟨(σ 0).b, (σ 0).hw, false⟩, none, stJ⟩ (winN i)
      ⟨σ i, none, a⟩ := by
  rw [← R.zero]
  exact whole_win_at M ⟨_, 0#u8, rfl, R.jobm.db⟩ R.jobm.dn R.jobm.db R.whole hi

end BootRun

/-! ## The seventeen theorems applied -/

/-- `property18_exec_c`. -/
theorem timing_exec (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  exact met R h1 h4 hr rfl (property18_exec_c isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs
    R.first.new (fun n => (R.eight _).all) (ji_boot R.first.new)
    (whole_exec_at R.whole i (by omega)))

/-- `property18_pending_c`. -/
theorem timing_pending (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  exact met R h1 h4 hr (phP_two i) (property18_pending_c isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.first.new R.first.inv (fun n => (R.eight _).hw) (ji_boot R.first.new)
    (whole_execp_at R.whole i (by omega)))

/-- `property18_from_start_c`. -/
theorem timing_from_start (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  exact met R h1 h4 hr (phP_two i) (property18_from_start_c isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab (boot_core_sched_new (linked_isbound _) (linked_isboundboot _) hboot) hst (boot_core_en hboot R.facts.irq R.facts.range) (fun n => (R.eight _).hw) (ji_boot R.first.new)
    (R.runp (by omega)))

/-- `property18_window_c`. -/
theorem timing_window (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨a, hrun⟩ := R.runw winm_l (i := i) (by omega)
  rw [← R.zero] at hrun
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt R.first.new R.first.inv (fun n => (R.eight _).hw) (fun n => (R.eight _).late) (ji_boot R.first.new)
    hrun)

/-- `property18_window_charged_c`. -/
theorem timing_window_charged (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨a, hrun⟩ := R.runw winm_d (i := i) (by omega)
  rw [← R.zero] at hrun
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_charged_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt R.first.new R.first.inv (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_window_selected_c`. -/
theorem timing_window_selected (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨a, hrun⟩ := R.runw winm_s (i := i) (by omega)
  rw [← R.zero] at hrun
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_selected_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt R.first.new R.first.inv (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_window_controller_c`. -/
theorem timing_window_controller (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨a, hrun⟩ := R.runw winm_c (i := i) (by omega)
  rw [← R.zero] at hrun
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_controller_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt R.first.new R.first.inv (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_window_from_start_c`. -/
theorem timing_window_from_start (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_l (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_from_start_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt (boot_core_sched_new (linked_isbound _) (linked_isboundboot _) hboot) hst (boot_core_en hboot R.facts.irq R.facts.range) (fun n => (R.eight _).hw) (fun n => (R.eight _).late) (ji_boot R.first.new)
    hrun)

/-- `property18_from_boot_c`. -/
theorem timing_from_boot (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  exact met R h1 h4 hr (phP_two i) (property18_from_boot_c isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab (linked_isbound _) (linked_isboundboot _) hboot hst (boot_core_en hboot R.facts.irq R.facts.range) (fun n => (R.eight _).hw) (ji_boot R.first.new)
    (R.runp (by omega)))

/-- `property18_window_from_boot_c`. -/
theorem timing_window_from_boot (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_l (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_from_boot_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt (linked_isbound _) (linked_isboundboot _) hboot hst (boot_core_en hboot R.facts.irq R.facts.range) (fun n => (R.eight _).hw) (fun n => (R.eight _).late) (ji_boot R.first.new)
    hrun)

/-- `property18_from_reset_c`. -/
theorem timing_from_reset (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  exact met R h1 h4 hr (phP_two i) (property18_from_reset_c isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab (linked_isbound _) (linked_isboundboot _) hboot hst R.facts.irq R.facts.range (fun n => (R.eight _).hw) (ji_boot R.first.new)
    (R.runp (by omega)))

/-- `property18_window_from_reset_c`. -/
theorem timing_window_from_reset (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_l (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_from_reset_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt (linked_isbound _) (linked_isboundboot _) hboot hst R.facts.irq R.facts.range (fun n => (R.eight _).hw) (fun n => (R.eight _).late) (ji_boot R.first.new)
    hrun)

/-- `property18_charged_from_reset_c`. -/
theorem timing_charged_from_reset (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_d (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_charged_from_reset_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt (linked_isbound _) (linked_isboundboot _) hboot hst R.facts.irq R.facts.range (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_selected_from_reset_c`. -/
theorem timing_selected_from_reset (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_s (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_selected_from_reset_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.tab R.jobm.bt (linked_isbound _) (linked_isboundboot _) hboot hst R.facts.irq R.facts.range R.facts.dvt R.facts.asc (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_of_tables_c`. -/
theorem timing_of_tables (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_s (i := i) (by omega)
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_of_tables_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.facts (linked_isbound _) (linked_isboundboot _) hboot hst (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_checked_from_reset_c`. -/
theorem timing_checked_from_reset (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨s1, hst⟩ := R.start
  obtain ⟨g, w, sr, hg, hboot⟩ := R.boot
  obtain ⟨a, hrun⟩ := R.runw winm_c (i := i) (by omega)
  obtain ⟨g', hg', hc⟩ := R.cfg
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_checked_from_reset_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ image_lenQ image_okQ
    (by rw [hc]; exact image_bytesQ hg') image_prioQ hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.facts (linked_isbound _) (linked_isboundboot _) hboot hst (fun n => (R.eight _).hw) (fun n => (R.eight _).defer) (ji_boot R.first.new)
    hrun)

/-- `property18_window_reg_c`. -/
theorem timing_reg (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (JI 0#u8 (phE i)) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨a, hrun⟩ := R.runw winm_l (i := i) (by omega)
  rw [← R.zero] at hrun
  exact met R h1 h4 hr (phL_winN (by omega)) (property18_window_reg_c
    (I := fun n => JI 0#u8 (phL n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phL n)) isb tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ
    hall hlenQ (by decide) hsokQ hwlQ R.prio hbudQ hDTQ hKdQ R.lock 0 v hv hs
    R.jobm.lev R.jobm.vec R.jobm.tab R.jobm.bt R.first.new R.first.inv (fun n => (R.eight _).hw) (fun n => (R.eight _).late) (ji_boot R.first.new)
    hrun)

/-- **The state is one the run reaches.** The seventeen theorems conclude
of some state with the Kernel state, and do not say that the run reaches
it. It does: the same for a state `KReach` holds of, from the run the
machine's execution follows (`execp_kreach_c`) and Property 18 of that run
(`property18_kernel`). -/
theorem timing_reached (R : BootRun tb k hwr b0 hw0 s0 σ μ) (h1 : 1 ≤ i) (h4 : i ≤ 4) :
    Met (fun x => KReach (σ 0).b.cfg runQ x ∧ JI 0#u8 (phE i) x) (σ i).b.kernel := by
  obtain ⟨ds, vs, tss, quiet, hall, hb⟩ := witness_analysis
  obtain ⟨v, hv, hr, hs⟩ := verdict0 hb
  obtain ⟨_, _, x, hx, hk, hi, _⟩ := execp_kreach_c (ai := aiJ)
    (I := fun n => JI 0#u8 (phP n)) (G := fun n => JG (σ 0).b.cfg 0#u8 (phP n)) isb (by decide) R.jobm.lev R.jobm.vec R.jobm.tab
    R.first.new R.first.inv (fun n => (R.eight _).hw) (ji_boot R.first.new)
    (whole_execp_at R.whole i (by omega))
  have hi : JI 0#u8 (phP (2 * i)) x := hi
  rw [phP_two] at hi
  have hpos := whole_live R.whole (by decide) h1 h4 hk hi
  have hm := property18_kernel tasksQ sitesQ paramsQ true windowsQ ds vs tss quiet lockQ hall hlenQ
    (by decide) hsokQ hwlQ R.prio hbudQ hDTQ R.lock 0 v hv hs hx hpos
  rw [hr] at hm
  exact ⟨x, hk, ⟨hx, hi⟩, hpos, hm⟩

end

/-- **The closed form**: the boot succeeds, the Job runs, and at each of
the four states where it is pending or in progress its time since the
Release is below the Analyzer's bound, in a state the run reaches. -/
theorem witness_timing : ∃ (tb : TbJ) (k : KW) (hwr hw0 : HWJ) (b0 : BW) (s0 : _) (σ μ : Nat → MSJ),
    BootRun tb k hwr b0 hw0 s0 σ μ ∧
    ∀ i, 1 ≤ i → i ≤ 4 →
      Met (fun x => KReach (σ 0).b.cfg runQ x ∧ JI 0#u8 (phE i) x) (σ i).b.kernel := by
  obtain ⟨b0, hw0, s0, σ, μ, R⟩ := witness_BootRun default default (hwJ default default)
  exact ⟨_, _, _, hw0, b0, s0, σ, μ, R, fun i h1 h4 => timing_reached R h1 h4⟩

end rsk_system
