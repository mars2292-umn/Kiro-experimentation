import Tab.Qemu.WitnessJob
import Rta.Eval
import Sched.Charged
open Aeneas Aeneas.Std Result ControlFlow Compute

/-! # The Analyzer's answer on this configuration, evaluated in Lean (2026-12-16)

Property 18's theorems (`Sched/EntryCalls*.lean`) suppose an accepted
analysis: `analyse_all` on the Task set, the Critical_Section sites, the
Kernel_Timing_Parameters and the windows returned verdicts, and the Task's
says schedulable. No closed theorem said that this happens. Here it does,
for the QEMU demo (`p1-demo`):

- `tasksQ`, `sitesQ`, `windowsQ`, `paramsQ`: what `prepare` hands to the
  analysis for this configuration with the placeholder timing data of the
  Analyzer's report test (`placeholders::make`,
  `crates/rsk-analyzer/tests/report.rs`), written here by hand. Since the
  audit of 2026-12-20 the test `crates/rsk-analyzer/tests/lean_copy.rs`
  renders them, and `boundsQ`, from `prepare`'s result and fails when this
  file holds another text. The Priorities, Partitions, Budgets, kinds,
  periods, deadlines and Ceilings are those of the generated `CONFIG`
  (`tasks_config`, `windows_config`, `ceil_config`); the sites' WCETs, the
  endpoint costs and the timing parameters are not in it.
  Since 2026-12-20 the parameters are the charged ones (`charged_Q`:
  every entry's parameter with Δ_entry and the floating-point pair,
  `Sched/Charged.lean`); the bounds changed with them (Task 0: 249,820
  ticks, 250,000 before).
- `witness_analysis`: **the compiled analysis returns on them, and its
  seven verdicts are these response bounds, all schedulable**. Evaluated by
  the Lean kernel through `analyse_all_eq` (`Rta/Eval.lean`). The bounds
  are those of the report the repository holds
  (`tests/golden/p1-demo.report.json`).
- the side conditions of the theorems on these inputs (`hlenQ` … `hLQ`),
  with `lockQ` as the bounds on the run's Critical_Sections: each site's
  own WCET, which since 2026-12-20 holds the section's lock and unlock
  entries, charged whole (R29.2 as amended; audit H7).

The timing data are placeholders, as the report says of itself: the
bounds are no statement about a board. One configuration. No `sorry`. -/

namespace rsk_system
open P18
open rsk_analyzer (candidateOf siteCount)
open rsk_analyzer.terms (TaskIn Site Window Verdict)

def mkv {α : Type} (l : List α) (h : l.length ≤ 4294967295) : alloc.vec.Vec α := .from l (by scalar_tac)

def tasksQ : alloc.vec.Vec TaskIn := mkv [
  ⟨7#u8, 0#u32, 25000#u64, false, true, false, 1500#u64⟩,
  ⟨6#u8, 0#u32, 7500#u64, false, false, true, 0#u64⟩,
  ⟨5#u8, 0#u32, 212500#u64, false, true, false, 0#u64⟩,
  ⟨2#u8, 1#u32, 150000#u64, true, true, false, 2700#u64⟩,
  ⟨4#u8, 1#u32, 12500#u64, true, false, true, 0#u64⟩,
  ⟨3#u8, 2#u32, 20000#u64, true, true, false, 1500#u64⟩,
  ⟨1#u8, 2#u32, 12500#u64, true, true, false, 0#u64⟩] (by decide)

/-- The Critical_Section sites, Task after Task; a site of Ceiling 255 is
an Endpoint operation. Written out one by one since the audit of
2026-12-20, so that `crates/rsk-analyzer/tests/lean_copy.rs` can compare
the list with the Analyzer's. -/
def sitesL : List Site := [
  ⟨0#usize, 7#u8, 25600#u64, false⟩, ⟨0#usize, 7#u8, 25600#u64, false⟩,
  ⟨0#usize, 255#u8, 300#u64, true⟩, ⟨0#usize, 255#u8, 300#u64, true⟩,
  ⟨0#usize, 255#u8, 300#u64, true⟩, ⟨0#usize, 255#u8, 300#u64, true⟩,
  ⟨0#usize, 255#u8, 300#u64, true⟩, ⟨0#usize, 255#u8, 300#u64, true⟩,
  ⟨0#usize, 255#u8, 300#u64, true⟩, ⟨0#usize, 255#u8, 300#u64, true⟩,
  ⟨2#usize, 7#u8, 213100#u64, false⟩, ⟨2#usize, 7#u8, 213100#u64, false⟩,
  ⟨3#usize, 255#u8, 300#u64, true⟩, ⟨3#usize, 255#u8, 300#u64, true⟩,
  ⟨3#usize, 255#u8, 300#u64, true⟩, ⟨3#usize, 255#u8, 300#u64, true⟩,
  ⟨3#usize, 255#u8, 300#u64, true⟩, ⟨3#usize, 255#u8, 300#u64, true⟩,
  ⟨3#usize, 255#u8, 300#u64, true⟩, ⟨3#usize, 255#u8, 300#u64, true⟩,
  ⟨5#usize, 3#u8, 20600#u64, false⟩, ⟨5#usize, 255#u8, 300#u64, true⟩,
  ⟨5#usize, 255#u8, 300#u64, true⟩, ⟨5#usize, 255#u8, 300#u64, true⟩,
  ⟨5#usize, 255#u8, 300#u64, true⟩, ⟨5#usize, 255#u8, 300#u64, true⟩,
  ⟨5#usize, 255#u8, 300#u64, true⟩, ⟨6#usize, 3#u8, 13100#u64, false⟩]

def sitesQ : alloc.vec.Vec Site := mkv sitesL (by decide)

def windowsQ : alloc.vec.Vec Window := mkv [⟨250000#u64, 250000#u64⟩, ⟨500000#u64, 500000#u64⟩,
  ⟨500000#u64, 500000#u64⟩, ⟨1000000#u64, 1000000#u64⟩, ⟨375000#u64, 375000#u64⟩,
  ⟨625000#u64, 625000#u64⟩, ⟨2500000#u64, 2500000#u64⟩] (by decide)

def paramsQ : rsk_analyzer.terms.Params :=
  ⟨300#u64, 300#u64, 300#u64, 300#u64, 300#u64, 30#u64, 30#u64, 300#u64, 300#u64, 300#u64,
    300#u64, 300#u64, 300#u64, 300#u64, 60#u64, 2000#u64, 500#u64, 5000#u64, 5000#u64, 300#u64,
    300#u64, 2000000#u64⟩

/-- The placeholder Kernel_Timing_Parameters as the records give them
(`placeholders::make` since 2026-12-20): the Rust half of an entry 180
ticks, Δ_entry 60, Δ_fp_save and Δ_fp_restore 30 each. -/
def rawQ : rsk_analyzer.terms.Params :=
  ⟨300#u64, 180#u64, 180#u64, 300#u64, 180#u64, 30#u64, 30#u64, 180#u64, 180#u64, 180#u64,
    300#u64, 300#u64, 180#u64, 300#u64, 60#u64, 1880#u64, 500#u64, 4880#u64, 4880#u64, 180#u64,
    180#u64, 2000000#u64⟩

/-- `paramsQ` is `rawQ` with the whole entry charged (the set has an
FPU-using Task): what the Analyzer analyses with since 2026-12-20. -/
theorem charged_Q : Charged rawQ true paramsQ := by
  constructor <;> decide

/-- The response bounds (in ticks of 40 ns) and the verdicts. -/
def boundsQ : List (Nat × Bool) := [(249820, true), (292160, true), (300880, true),
  (902580, true), (316800, true), (350720, true), (911600, true)]

def verdictsQ (r : Option (alloc.vec.Vec rsk_analyzer.terms.Derived × alloc.vec.Vec Verdict ×
    alloc.vec.Vec (alloc.vec.Vec rsk_analyzer.terms.TermOf) × alloc.vec.Vec Bool)) :
    List (Nat × Bool) :=
  match r with
  | some (_, vs, _, _) => vs.val.map fun v => (v.r.val, v.schedulable)
  | none => []

set_option maxRecDepth 100000 in
theorem copy_analysis :
    (Copy.rsk_analyzer.terms.analyse_all tasksQ sitesQ paramsQ true windowsQ).map verdictsQ
      = some boundsQ := by decide +kernel

/-- **The compiled analysis accepts this configuration**, with these
response bounds. -/
theorem witness_analysis : ∃ ds vs tss quiet,
    rsk_analyzer.terms.analyse_all tasksQ sitesQ paramsQ true windowsQ = ok (some (ds, vs, tss, quiet)) ∧
    vs.val.map (fun v => (v.r.val, v.schedulable)) = boundsQ := by
  have h := copy_analysis
  rw [Option.map_eq_some_iff] at h
  obtain ⟨r, hr, hv⟩ := h
  cases r with
  | none => cases hv
  | some r =>
    obtain ⟨ds, vs, tss, quiet⟩ := r
    exact ⟨ds, vs, tss, quiet, rsk_analyzer.analyse_all_eq hr, hv⟩

/-- The verdict of Task 0: a response bound of 249,820 ticks, its
deadline. -/
theorem verdict0 {vs : alloc.vec.Vec Verdict}
    (h : vs.val.map (fun v => (v.r.val, v.schedulable)) = boundsQ) :
    ∃ v, vs.val[0]? = some v ∧ v.r.val = 249820 ∧ v.schedulable = true := by
  have h0 := congrArg (fun l => l[0]?) h
  simp only [List.getElem?_map, boundsQ, List.getElem?_cons_zero, Option.map_eq_some_iff,
    Prod.mk.injEq] at h0
  exact h0

/-! ## The inputs are this configuration's -/

/-- What `CONFIG` holds that the analysis reads of a Task. -/
theorem tasks_config {g} (hg : CONFIG = ok g) :
    (toK g).tasks.val.map (fun t => (t.priority.val, t.partition.val, t.budget.val,
        t.kind == _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC))
      = tasksQ.val.map fun t => (t.priority.val, t.partition.val, t.budget.val, t.periodic) := by
  unfold CONFIG at hg
  simp only [lift, bind_ok] at hg
  cases ok_inj hg
  simp [toK, toKTask, Array.make, tasksQ, mkv, rsk_logic.logic.KIND_PERIODIC,
    rsk_logic.logic.KIND_SPORADIC, _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC]

theorem windows_config {g} (hg : CONFIG = ok g) :
    (toK g).tasks.val.map (fun t => (t.period.val, t.deadline.val))
      = windowsQ.val.map fun w => (w.period.val, w.deadline.val) := by
  unfold CONFIG at hg
  simp only [lift, bind_ok] at hg
  cases ok_inj hg
  simp [toK, toKTask, Array.make, windowsQ, mkv]

theorem ceil_config {g} (hg : CONFIG = ok g) (r : Nat) :
    ceil (toK g) r = if r < 2 then 7 else if r = 2 then 3 else 0 := by
  unfold CONFIG at hg
  simp only [lift, bind_ok] at hg
  cases ok_inj hg
  match r with
  | 0 => rfl
  | 1 => rfl
  | 2 => rfl
  | r + 3 => simp [ceil, toK, Array.make]

/-! ## The side conditions of the theorems -/

theorem hlenQ : tasksQ.val.length = (7#usize : Usize).val := by decide
theorem hsokQ : ∀ s ∈ sitesQ.val, s.task.val < tasksQ.val.length := by
  simp [sitesQ, sitesL, tasksQ, mkv]
theorem hwlQ : windowsQ.val.length = tasksQ.val.length := by decide
theorem hbudQ : ∀ t ∈ tasksQ.val, 0 < t.budget.val := by simp [tasksQ, mkv]
theorem hDTQ : ∀ w ∈ windowsQ.val, w.deadline.val ≤ w.period.val := by simp [windowsQ, mkv]
theorem hKdQ : paramsQ.dispatch.val ≤ paramsQ.l_kernel.val := by decide

theorem hprioQ {g} (hg : CONFIG = ok g) (k : Nat) (t : TaskIn) (h : tasksQ.val[k]? = some t) :
    0 < t.priority.val ∧ prio (toK g) k = t.priority.val := by
  have hm := congrArg (fun l => l[k]?) (tasks_config hg)
  simp only [List.getElem?_map, h, Option.map_some, Option.map_eq_some_iff, Prod.mk.injEq] at hm
  obtain ⟨a, ha, hp, _⟩ := hm
  refine ⟨?_, by unfold prio; rw [ha]; exact hp⟩
  have : ∀ t ∈ tasksQ.val, 0 < t.priority.val := by simp [tasksQ, mkv]
  exact this t (List.mem_of_getElem? h)

/-- The bounds on the run's Critical_Sections: the WCET of the Task's site
on that Resource. -/
def lockQ (k r : Nat) : Nat :=
  if k = 0 ∧ r < 2 then 25600 else if k = 2 ∧ r < 2 then 213100
  else if k = 5 ∧ r = 2 then 20600 else if k = 6 ∧ r = 2 then 13100 else 0

theorem hLQ {g} (hg : CONFIG = ok g) (i : Nat) (ti : TaskIn) (k r : Nat)
    (hi : tasksQ.val[i]? = some ti) (hk : k < (7#usize : Usize).val)
    (hlt : prio (toK g) k < prio (toK g) i) (hle : prio (toK g) i ≤ ceil (toK g) r) :
    lockQ k r = 0 ∨ ∃ (j : Nat) (s : Site) (l : TaskIn), sitesQ.val[j]? = some s
      ∧ tasksQ.val[s.task.val]? = some l ∧ l.priority.val < ti.priority.val
      ∧ ti.priority.val ≤ s.ceiling.val ∧ lockQ k r ≤ candidateOf ti l s paramsQ := by
  obtain ⟨_, hpi⟩ := hprioQ hg i ti hi
  have hk7 : k < 7 := hk
  rw [hpi] at hlt hle
  rw [ceil_config hg] at hle
  by_cases h2 : k = 2 ∧ r < 2
  · obtain ⟨rfl, hr⟩ := h2
    rw [(hprioQ hg 2 _ rfl).2] at hlt
    rw [ite_eq_left hr] at hle
    exact Or.inr ⟨10, _, _, rfl, rfl, hlt, hle, by simp [lockQ, hr, candidateOf]⟩
  by_cases h0 : k = 0 ∧ r < 2
  · obtain ⟨rfl, hr⟩ := h0
    rw [(hprioQ hg 0 _ rfl).2] at hlt
    rw [ite_eq_left hr] at hle
    have : (7#u8 : U8).val < ti.priority.val := hlt
    exact absurd this (by simpa using hle)
  by_cases h5 : k = 5 ∧ r = 2
  · obtain ⟨rfl, rfl⟩ := h5
    rw [(hprioQ hg 5 _ rfl).2] at hlt
    have : (3#u8 : U8).val < ti.priority.val := hlt
    exact absurd this (by simpa using hle)
  by_cases h6 : k = 6 ∧ r = 2
  · obtain ⟨rfl, rfl⟩ := h6
    rw [(hprioQ hg 6 _ rfl).2] at hlt
    exact Or.inr ⟨27, _, _, rfl, rfl, hlt, by simpa using hle, by
      have e : lockQ 6 2 = 13100 := by decide
      have d : paramsQ.detect.val = 300 ∧ paramsQ.enforce.val = 300 := by decide
      unfold candidateOf
      rw [e, d.1, d.2]
      split
      · show 13100 ≤ 12500 + 300 + 300; omega
      · exact le_refl 13100⟩
  · left; unfold lockQ; rw [ite_eq_right h0, ite_eq_right h2, ite_eq_right h5, ite_eq_right h6]

/-- Task 0 has two lock sites. -/
theorem siteCountQ : 1 ≤ siteCount sitesQ.val (0#u8 : U8).val sitesQ.val.length := by decide

/-- The run's parameters from these inputs. -/
noncomputable abbrev runQ : Params :=
  runParams (7#usize : Usize).val tasksQ.val sitesQ.val paramsQ windowsQ.val lockQ

theorem hbud2Q : ∀ t ∈ tasksQ.val, 1 < t.budget.val := by simp [tasksQ, mkv]

theorem jobpQ : JobP runQ (7#usize : Usize).val (0#u8 : U8).val :=
  jobp_runparams hlenQ hbud2Q

end rsk_system
