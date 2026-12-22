import Tab.Qemu.WitnessInv
import Tab.Qemu.WitnessTabT
import Sched.JobExec
import Sched.Witnesses
import Sched.ApplyPend
open Aeneas Aeneas.Std Result ControlFlow

/-! # A `Follows*` witness that does real work (2026-12-15)

`Sched/FollowsWitness.lean` satisfies the eight `Follows*` structures and
the guarded theorems with executions made of observation entries. Here the
execution of a whole Job, on the generated configuration, tables and layout
of the QEMU system, with the linked Kernel (`linked`) and the register
model's hardware whose `apply` is the compiled one (`archP`):

1. `start_core` on the state `Kernel::init` builds;
2. the timer's interrupt entry at time 0: the Release of Task 0 is pending;
3. the interrupt entry of Task 0's dispatch vector: its Job starts;
4. the supervisor call that locks Resource 0: granted;
5. the one that unlocks it;
6. the one that ends the Job.

- `jobm`: this system meets `JobM` (`Sched/JobMachine.lean`).
- `witness_job`: the execution exists (`Start`, `Whole`).
- `witness_job_run`: it is an execution of each machine as the `_c`
  theorems of `Sched/EntryCalls.lean` ask, the eight structures hold of the
  invariant and the relation of each of its phases, and the theorems
  applied: the run reaches a state with the Kernel state the Job's end
  leaves. For every parameters of the model that `JobP` describes, which
  include the Analyzer's (`jobp_runparams`, `Sched/FollowsJob.lean`).
- `jobp_params`: there are such parameters. `witness_follows_job`: the
  closed form of the two above.
- `witness_JobM` … `witness_WinM`: each hypothesis structure of the proof
  (`docs/proof_witnesses.toml`), of that execution.

What it is not. One configuration and one Job. The clock reads 0 at every
entry, and the run takes each Kernel section to cost 0, which the model
allows and the hardware does not do. The architecture state each entry is
called on is a fixed one (`stJ`), as the machines allow, not the one the
entry before it returned. Between the entries the environment clears the
pending bits that are no dispatch vector's. No entry nests inside the
window between the stub's exception entry and its core, and the shells'
observation entries are left out. The execution starts from the state
`Kernel::init` builds; `Tab/Qemu/WitnessTiming.lean` (2026-12-16) takes it
from the boot and applies Property 18 to it. Handwritten; no `sorry`. -/

namespace rsk_system
open P18

/-! ## The hardware: the register model with chosen pending and enable bits -/

/-- The register word whose bit `i` is `f (16 + 32 w + i)`. -/
def wordOf (f : Nat → Bool) (w : Nat) : U32 :=
  ⟨BitVec.ofFnLE (fun i : Fin 32 => f (16 + 32 * w + i.val))⟩

theorem wordOf_bit (f : Nat → Bool) {x : Nat} (hx : Hw.IsLine x) :
    (wordOf f ((x - 16) / 32)).bv.getLsbD ((x - 16) % 32) = f x := by
  have h := hx.1
  have hlt : (x - 16) % 32 < 32 := Nat.mod_lt _ (by decide)
  unfold wordOf
  show (BitVec.ofFnLE (fun i : Fin 32 => f (16 + 32 * ((x - 16) / 32) + i.val))).getLsbD
    ((x - 16) % 32) = f x
  rw [BitVec.getLsbD_eq_getElem hlt, BitVec.getElem_ofFnLE]
  congr 1
  simp only
  omega

abbrev HWJ := MP (id : LV → LV)

/-- The same hardware with the pending and the enable bits `q`: in the
register file (every interrupt line's), and in the models. -/
def setPV (m : HWJ) (q : PV) : HWJ :=
  ⟨⟨{ m.1.reg with pending := wordOf q.pend, enabled := wordOf q.en }, m.1.leaf, m.1.g,
      { m.1.g2 with enabled := q.en }, q⟩,
    ⟨m.2.1.1, m.2.1.2.1, fun x hx => ⟨wordOf_bit _ hx, (m.2.1.2.2 x hx).2⟩⟩,
    fun _ hx => ⟨wordOf_bit _ hx, wordOf_bit _ hx⟩⟩

theorem setPV_pv (m : HWJ) (q : PV) : pvP (setPV m q) = q := rfl
theorem setPV_hv (m : HWJ) (q : PV) : hvP (setPV m q) = hvP m := rfl

/-! ## The configuration -/

/-- `bound_config` (`Tab/Qemu/WitnessBound.lean`) with the equation of
`Kernel::init` for the Kernel state it speaks of. -/
theorem bound_config_init : ∃ g, ∃ k : KW, CONFIG = ok g ∧ P18.BX (boundW g k) ∧
    _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init default (toK g) = ok k := by
  obtain ⟨g, hg, hv⟩ := validate_config
  have hw := P18.validate_ok hv
  obtain ⟨k, hk, _⟩ := spec_returns
    (P18.kernel_new_t (P18.nohist 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize) default (toK g))
  obtain ⟨hkt, hd⟩ := P18.new_ok hw (by constructor <;> scalar_tac) hk
  obtain ⟨g', hg', _, hs⟩ := config_slots
  cases ok_inj (hg'.symm.trans hg)
  have hrc : P18.RC (toK g) := by
    have hr := P18.config_validate_t (toK g)
    rw [hv] at hr
    simp only [WP.spec_ok] at hr
    exact P18.rc_of_rck (hr trivial).1
  have hceil : k.sched.ceiling.val ≤ 8 := by
    rw [(new_views (init_new hk)).2.2.2.1]; omega
  have hbt : P18.BT (boundW g k) :=
    ⟨hkt, P18.cfgw_ct hw hs, by
        have := hw.sc
        show 2 ≤ (toK g).slot_count.val ∧ (toK g).slot_count.val ≤ (23#usize).val
        omega,
      P18.cfgw_okb (b := boundW g k) hw hd⟩
  exact ⟨g, k, hg, ⟨hbt, lok_layout, hrc, hceil, by decide⟩, hk⟩

/-- What the run needs of this configuration: Task 0 is periodic with
offset 0, has the highest Priority, lies in Partition 0 and may use
Resource 0. -/
structure CfgJ (c : _root_.rsk_kernel.rsk_logic.logic.Config 7#usize 3#usize 3#usize) : Prop where
  lev : Nv.LevelsOk c
  rel : Rel0 c
  high : Highest c 0
  task : ∃ tc, c.tasks.val[0]? = some tc ∧
    tc.kind = _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC ∧ tc.offset.val = 0 ∧
    tc.partition = 0#u8
  acc : ∃ a, c.access.val[0]? = some a ∧ a.val[0]! = true
  prio0 : prio c 0 = 7

theorem cfgj {g} (hg : CONFIG = ok g) : CfgJ (toK g) := by
  obtain ⟨g1, h1, hlev⟩ := witness_LevelsOk
  obtain ⟨g2, h2, hap⟩ := witness_SlotsApart
  cases ok_inj (h1.symm.trans hg)
  cases ok_inj (h2.symm.trans hg)
  have hns : UScalar.cast .U8 NS = 23#u8 := by unfold NS; scalar_tac
  unfold CONFIG at hg
  simp only [lift, bind_ok, hns] at hg
  have hg := ok_inj hg
  have hp : ∀ u, u < 7 → prio (toK g) u = [7, 6, 5, 2, 4, 3, 1][u]! := by
    intro u hu
    subst hg
    obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl :
      u = 0 ∨ u = 1 ∨ u = 2 ∨ u = 3 ∨ u = 4 ∨ u = 5 ∨ u = 6 := by omega
    all_goals simp [prio, toK, toKTask, Array.make]
  refine ⟨hlev, ⟨by decide, hap, ?_, ?_, ?_⟩, ⟨by decide, ?_, ?_⟩, ?_, ?_, hp 0 (by omega)⟩
  · subst hg; decide
  · subst hg; decide
  · intro u tc htc hk
    have hu : u < 7 := by
      have := (List.getElem?_eq_some_iff.mp htc).1
      have := (toK g).tasks.property
      scalar_tac
    subst hg
    obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl :
      u = 0 ∨ u = 1 ∨ u = 2 ∨ u = 3 ∨ u = 4 ∨ u = 5 ∨ u = 6 := by omega
    all_goals
      simp [toK, toKTask, Array.make] at htc
      subst htc
      simp [toK, rslot, Array.make]
  · rw [hp 0 (by omega)]; decide
  · intro u hu hne
    have hu7 : u < 7 := by simpa using hu
    rw [hp 0 (by omega), hp u hu7]
    obtain rfl | rfl | rfl | rfl | rfl | rfl :
      u = 1 ∨ u = 2 ∨ u = 3 ∨ u = 4 ∨ u = 5 ∨ u = 6 := by omega
    all_goals decide
  · subst hg
    refine ⟨_, by simp [toK, toKTask, Array.make]; rfl, ?_, ?_, ?_⟩ <;>
      simp [rsk_logic.logic.KIND_PERIODIC, _root_.rsk_kernel.rsk_logic.logic.KIND_PERIODIC]
  · subst hg
    exact ⟨_, by simp [toK, Array.make]; rfl, by simp⟩

/-! ## The machine -/

deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.LevelRecord
deriving instance Inhabited for _root_.rsk_kernel.rsk_logic.logic.endpoint.Fifo
deriving instance Inhabited for _root_.rsk_kernel.arch.cm4.plan.ArchState

abbrev CJ := _root_.rsk_kernel.rsk_logic.logic.Config 7#usize 3#usize 3#usize
abbrev TbJ := _root_.rsk_kernel.arch.cm4.SysTables Unit
abbrev MSJ := P18.MS 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize HWJ
abbrev MSLJ := P18.MSL 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize HWJ

/-- The linked Kernel's interface, for this configuration's sizes. -/
noncomputable abbrev kiJ : KO 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize := linked default

/-- The register model's hardware. -/
noncomputable abbrev aiJ : _root_.rsk_kernel.arch.cm4.entry.KernelArch HWJ := archP leavesLV (restId LV) id

/-- The group priorities: a dispatch vector's encodes its Task's Priority,
every other exception's is the Kernel level. -/
def groupJ (c : CJ) (n : Nat) : Nat :=
  if 36 ≤ n ∧ n < 43 then Nv.encodeLevel (prio c (n - 36)) else 0

/-- The architecture state the entries are called on: in Thread mode with
no Partition current, nothing to unwind, and each Partition's floor the
top of its stack. -/
def stJ : _root_.rsk_kernel.arch.cm4.plan.ArchState :=
  { (default : _root_.rsk_kernel.arch.cm4.plan.ArchState) with
    floor := Array.repeat 16#usize 536907776#u32,
    current_partition := 255#u8, pending_unwind := 0#u32 }

/-- A supervisor call's frame: Resource 0. -/
def frJ : Array U32 8#usize := Array.repeat 8#usize 0#u32

abbrev StepJ (tb : TbJ) (c : CJ) : MSJ → MSJ → Prop :=
  MStep kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) (groupJ c)

theorem isb : IsBoundT kiJ := linked_isboundt _

theorem facts (tb : TbJ) : P18.TablesFacts tiT tb vectorOf NT.val
    Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT :=
  tables_facts witness_IsSysTablesT ⟨rfl, rfl, rfl, rfl⟩ tb

theorem nt7 : NT.val = 7 := by rw [nt_eq]; rfl

theorem tabJ (tb : TbJ) : TabOk tiT tb vectorOf (7#usize : Usize).val := by
  have h := (facts tb).tab
  rwa [nt_eq] at h

theorem tabtJ : TabT tiT (7#usize : Usize).val (3#usize : Usize).val := by
  have h := witness_TabT
  rwa [nt_eq, np_eq] at h

theorem dv_range {tb : TbJ} {n : Nat} (h : DV tiT tb n) : 36 ≤ n ∧ n < 43 := by
  obtain ⟨m, t, hm, hb⟩ := h
  have ht : t.val < 7 := by have := (facts tb).bt m t hb; rwa [nt7] at this
  have := (facts tb).tab.bind_vec m t hb
  rw [vec_eq _ ht] at this
  omega

theorem dvJ (tb : TbJ) {u : Nat} (hu : u < 7) : DV tiT tb (36 + u) := by
  have := tables_dvt witness_IsSysTablesT ⟨rfl, rfl, rfl, rfl⟩ tb u (by rw [nt7]; exact hu)
  rwa [vec_eq u hu] at this

theorem vecsJ (c : CJ) : Nv.VectorsOk c vectorOf (groupJ c) := by
  refine ⟨fun t u htu hu => ?_, fun t ht => ?_⟩
  · have hu7 : u < 7 := by simpa using hu
    rw [vec_eq t (by omega), vec_eq u hu7]; omega
  · have ht7 : t < 7 := by simpa using ht
    rw [vec_eq t ht7]
    unfold groupJ
    rw [ite_eq_left (by omega), show 36 + t - 36 = t by omega]

theorem tot_irq (tb : TbJ) (b : BW) (hw : HWJ) (ipsr psp control er : U32) (h : BX b) :
    ∃ plan safe b' hw' st', _root_.rsk_kernel.arch.cm4.entry.irq_entry_core kiJ aiJ tiT b hw tb stJ
      ipsr psp control er = ok ((plan, safe), b', hw', st') ∧ BX b' := by
  have := bound_kopst_nh (ki := kiJ) isb (nohist _ _ _ _ _ _)
  have := tabtJ
  have : GhostT := ghostT
  obtain ⟨⟨⟨plan, safe⟩, b', hw', st'⟩, h1, h2⟩ := spec_returns
    (irq_entry_core_t (ki := kiJ) (ai := aiJ) (ti := tiT) b hw tb stJ ipsr psp control er h (Or.inl rfl))
  exact ⟨plan, safe, b', hw', st', h1, h2⟩

theorem tot_svc (tb : TbJ) (b : BW) (hw : HWJ) (n : U8) (h : BX b) :
    ∃ r safe b' hw' st' fr', _root_.rsk_kernel.arch.cm4.entry.svc_core kiJ aiJ tiT b hw tb stJ
      frJ n = ok ((r, safe), b', hw', st', fr') ∧ BX b' := by
  have := bound_kopst_nh (ki := kiJ) isb (nohist _ _ _ _ _ _)
  have := tabtJ
  have : GhostT := ghostT
  obtain ⟨⟨⟨r, safe⟩, b', hw', st', fr'⟩, h1, h2⟩ := spec_returns
    (svc_core_t (ki := kiJ) (ai := aiJ) (ti := tiT) b hw tb stJ frJ n h)
  exact ⟨r, safe, b', hw', st', fr', h1, h2⟩

/-! ## This system meets what the execution needs -/

theorem index_repeat {α : Type} {n : Usize} (x : α) {i : Usize} (h : i.val < n.val) :
    (Array.repeat n x).index_usize i = ok x := by
  unfold Array.index_usize
  simp [Array.repeat, h]

theorem plan_ok : _root_.rsk_kernel.arch.cm4.plan.plan_frame 536907776#u32 536903680#u32
    536907776#u32 = ok (some 536907744#u32) := by
  obtain ⟨r, h, e⟩ := spec_returns (show _root_.rsk_kernel.arch.cm4.plan.plan_frame 536907776#u32
      536903680#u32 536907776#u32 ⦃ r => r = some 536907744#u32 ⦄ by
    unfold _root_.rsk_kernel.arch.cm4.plan.plan_frame _root_.rsk_kernel.arch.cm4.plan.FRAME_BYTES
    rw [ite_eq_right (by decide), ite_eq_right (by decide)]
    step as ⟨a, ha⟩
    step as ⟨b, hb⟩
    step as ⟨f, hf⟩
    have hv : f = 536907744#u32 := by
      apply UScalar.eq_of_val_eq
      show f.val = 536907744
      scalar_tac
    subst hv
    rw [ite_eq_right (by decide)]
    simp)
  rw [h, e]

theorem stacks0 (tb : TbJ) : tiT.stack_bottom tb 0#u8 = ok 536903680#u32 ∧
    tiT.stack_top tb 0#u8 = ok 536907776#u32 := by
  obtain ⟨b, hb, b1, _⟩ := spec_returns (stack_bottom_spec 0#u8)
  obtain ⟨t, ht, t1, _⟩ := spec_returns (stack_top_spec 0#u8)
  have h0 : (0#u8 : U8).val < NP.val := by rw [np_eq]; decide
  obtain ⟨pl, h1, e1⟩ := b1 h0
  obtain ⟨pl', h2, e2⟩ := t1 h0
  cases Option.some.inj (h2.symm.trans h1)
  have hb0 : pl.ram.base = 536903680#u32 ∧ pl.stack_size.val = 4096 := by
    unfold LAYOUT at h1
    simp [Array.make] at h1
    subst h1
    exact ⟨rfl, rfl⟩
  refine ⟨?_, ?_⟩
  · show Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom 0#u8 = _
    rw [hb, e1, hb0.1]
  · show Sys.Insts.Rsk_kernelArchSystemTables.stack_top 0#u8 = _
    rw [ht]
    congr 1
    apply UScalar.eq_of_val_eq
    rw [e2, hb0.1, hb0.2]
    rfl

/-- **This system meets `JobM`**: Task 0, Resource 0, the timer's exception
25 and Task 0's dispatch vector 36. -/
theorem jobm (tb : TbJ) {c : CJ} (hc : CfgJ c) :
    JobM kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupJ c) c 0#u8 0#u8 25#u32 36#u32
      stJ frJ := by
  have v25 : vecOf 25#u32 = 25#u16 := by decide
  have v36 : vecOf 36#u32 = 36#u16 := by decide
  obtain ⟨tc, htc, hk, _, hpart⟩ := hc.task
  exact {
    hb := isb
    nt := by decide
    lev := hc.lev
    rel := hc.rel
    high := hc.high
    per := ⟨tc, htc, hk⟩
    nl := by decide
    rn := by decide
    acc := hc.acc
    vec := vecsJ c
    tab := tabJ tb
    bt := fun m t h => by have := (facts tb).bt m t h; rwa [nt7] at this
    hw := fun h q => ⟨setPV h q, setPV_hv h q, setPV_pv h q⟩
    now := fun h n e => by
      have e' : (ok 0#u64 : Result U64) = ok n := e
      rw [← ok_inj e']; rfl
    tb := by
      rw [v25]
      show Sys.Insts.Rsk_kernelArchSystemTables.binding 25#u16 = _
      unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
      rw [timer_vector_eq]
      simp
    tv := by rw [v25]; exact timer_vector_eq
    tn := by rw [v25]; decide
    tg := by rw [v25]; rfl
    db := by
      rw [v36]
      obtain ⟨v, t, hv, hb⟩ := dvJ tb (u := 0) (by decide)
      have hv' : v = 36#u16 := UScalar.eq_of_val_eq (by rw [hv]; rfl)
      subst hv'
      have ht : t.val < 7 := by have := (facts tb).bt _ t hb; rwa [nt7] at this
      have h := (facts tb).tab.bind_vec _ t hb
      rw [vec_eq _ ht] at h
      have ht0 : t = 0#u8 := UScalar.eq_of_val_eq (by
        have : 36 + t.val = 36 := h
        show t.val = 0
        omega)
      rw [hb, ht0]
    dn := by rw [v36]; decide
    unw := rfl
    cp := rfl
    plan := fun b hb => by
      refine ⟨_, 536907776#u32, 536903680#u32, 536907776#u32, 536907744#u32,
        job_info_eq isb (by rw [hb]; exact htc) (by decide), ?_, ?_, ?_, ?_, ?_, plan_ok, by decide⟩
      all_goals dsimp only; rw [hpart]
      · unfold _root_.rsk_kernel.arch.cm4.entry.MAX_FLOORS; scalar_tac
      · decide
      · exact index_repeat _ (by scalar_tac)
      · exact (stacks0 tb).1
      · exact (stacks0 tb).2
    frame := fun w h => by
      have e : frJ.index_usize 0#usize = ok 0#u32 := index_repeat _ (by decide)
      rw [e] at h
      rw [← ok_inj h]
      decide
    tirq := fun b h ipsr psp control er hx => tot_irq tb b h ipsr psp control er hx
    tsvc := fun b h n hx => tot_svc tb b h n hx }

/-! ## The start entry -/

theorem tot_start (tb : TbJ) (b : BW) (hw : HWJ) (h : BX b) :
    ∃ safe b' hw' st', _root_.rsk_kernel.arch.cm4.entry.start_core kiJ aiJ tiT b hw tb stJ
      = ok (safe, b', hw', st') ∧ BX b' := by
  have := bound_kopst_nh (ki := kiJ) isb (nohist _ _ _ _ _ _)
  have := tabtJ
  have : GhostT := ghostT
  obtain ⟨⟨safe, b', hw', st'⟩, h1, h2⟩ := spec_returns
    (start_core_t (ki := kiJ) (ai := aiJ) (ti := tiT) b hw tb stJ h)
  exact ⟨safe, b', hw', st', h1, h2⟩

/-- The hardware at the start entry: no exception pending, every interrupt
line enabled. -/
def hwJ (r : Hw.RegFile) (l : LV) : HWJ := setPV (mpOf r l) ⟨fun _ => false, fun _ => true⟩

/-! ## The witness -/

/-- The execution, from `Kernel::init`'s state through the start entry. -/
structure JobRun (tb : TbJ) (g : _) (k : KW) (hw0 : HWJ) (σ μ : Nat → MSJ) : Prop where
  cfg : CONFIG = ok g
  init : _root_.rsk_kernel.rsk_logic.logic.kernel.Kernel.init default (toK g) = ok k
  boot : ∃ st', _root_.rsk_kernel.arch.cm4.entry.start_core kiJ aiJ tiT (boundW g k) hw0 tb stJ
    = ok ((σ 0).safe, (σ 0).b, (σ 0).hw, st')
  start : Start tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (toK g) 0#u8 (σ 0)
  jobm : JobM kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupJ (toK g)) (toK g)
    0#u8 0#u8 25#u32 36#u32 stJ frJ
  whole : Whole kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupJ (toK g)) (toK g)
    0#u8 (vecOf 36#u32) stJ σ μ

/-- Parameters of the model: two units of work to a Task (one for the lock
of its Job, since 2026-12-22), each released by the event source of its own
number, and every cost and jitter 0. -/
def paramsJ : Params where
  T := fun _ => 1
  C := fun _ => 2
  J := fun _ => 0
  D := fun _ => 1
  S := fun _ => 1
  EP := fun _ => 1
  stop := fun _ => false
  L := fun _ _ => 1
  Kd := 0
  Kc := 0
  Kin := 0
  Kout := 0
  Kt := 0
  Kov := 0
  NQ := 7
  ET := fun _ => 1
  EC := fun _ => 0
  EJ := fun _ => 0
  relOf := fun q => some q
  dlOf := fun _ => none

theorem jobp_params : JobP paramsJ (7#usize : Usize).val (0#u8 : U8).val :=
  ⟨fun _ ht => ⟨ht, rfl, rfl, le_refl _⟩⟩

/-- **The execution of a whole Job exists**, for every register file and
leaf state the hardware starts in. -/
theorem witness_job (tb : TbJ) (r : Hw.RegFile) (l : LV) :
    ∃ g k σ μ, JobRun tb g k (hwJ r l) σ μ := by
  obtain ⟨g, k, hg, hx, hk⟩ := bound_config_init
  have hc := cfgj hg
  have J := jobm tb hc
  obtain ⟨safe, b', hw', st', h, hx'⟩ := tot_start tb (boundW g k) (hwJ r l) hx
  obtain ⟨tc, htc, hkd, hof, _⟩ := hc.task
  have S := start_start (hv := hvP (lv := id)) (pv := pvP (lv := id)) (t0 := 0#u8) (cfg := toK g) isb (by decide) (tabJ tb) hc.rel htc hkd hof
    (by decide) (kold := default) (b := boundW g k) rfl hk h hx' (fun _ _ => rfl)
  obtain ⟨σ, μ, e, W⟩ := whole_exists J jobp_params S
  exact ⟨g, k, σ, μ, hg, hk, ⟨st', by rw [e]; exact h⟩, by rw [e]; exact S, J, W⟩

/-- **What the execution is a witness of.** For every parameters `P` that
`JobP` describes and every event source `q0`: the eight structures hold of
the invariant and the relation of each phase; the execution is one of the
entry cores, of the entry cores with the controller's statement, of the
machine and of the two machines with the window, each step meeting the
condition on its calls; and the run reaches a state with the Kernel state
the Job's end leaves (the theorems of `Sched/EntryCalls.lean`, applied). -/
theorem witness_job_run {tb : TbJ} {g} {k : KW} {hw0 : HWJ} {σ μ : Nat → MSJ}
    (R : JobRun tb g k hw0 σ μ) {P : Params} (hP : JobP P (7#usize : Usize).val (0#u8 : U8).val)
    {q0 : Nat} (hq0 : q0 < P.NQ) :
    (∀ ph, Eight (NL := 6#usize) (NS := 23#usize) (NE := 32#usize) (JI 0#u8 ph) (JG (toK g) 0#u8 ph)
      (toK g) P q0) ∧
    (RunG (CoreRet kiJ aiJ tiT)
        (fun n b b' => StepOkC (CAny (toK g)) (fun n => JI 0#u8 (phE n)) (fun n => JG (toK g) 0#u8 (phE n))
          (toK g) n b.kernel b'.kernel) (σ 0).b 5 (σ 5).b ∧
      RunG (StepN kiJ aiJ tiT tb vectorOf (groupJ (toK g)))
        (fun n b b' => StepOkC (CSel (toK g)) (fun n => JI 0#u8 (phE n)) (fun n => JG (toK g) 0#u8 (phE n))
          (toK g) n b.kernel b'.kernel) (σ 0).b 5 (σ 5).b ∧
      RunG (StepJ tb (toK g)) (OkP (toK g) 0#u8 phP) (σ 0) 10 (σ 5) ∧
      RunG (MStepL kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) (groupJ (toK g)))
        (OkL tiT tb (toK g) 0#u8) ⟨σ 0, none, stJ⟩ 11 ⟨σ 5, none, stJ⟩ ∧
      RunG (MStepD kiJ aiJ tiT tb (hvP (lv := id)) (pvP (lv := id)) (groupJ (toK g)))
        (OkL tiT tb (toK g) 0#u8) ⟨σ 0, none, stJ⟩ 11 ⟨σ 5, none, stJ⟩) ∧
    (∃ x : KSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize,
        KReach (toK g) P x ∧ x.k = (σ 5).b.kernel ∧ JI 0#u8 .idle x) ∧
    Inv tiT tb (hvP (lv := id)) (pvP (lv := id)) vectorOf (σ 5) ∧
    (∃ y : KLSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize,
        KLReach (toK g) P y ∧ y.x.k = (σ 5).b.kernel ∧ JI 0#u8 .idle y.x ∧ y.late = none) ∧
    (∃ y : KDSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize,
        KDReach (toK g) P q0 y ∧ y.x.k = (σ 5).b.kernel ∧ JI 0#u8 .idle y.x ∧ y.late = none) := by
  obtain ⟨_, _, _, S, J, W⟩ := R
  have hd : DV tiT tb (vecOf 36#u32).val := ⟨_, 0#u8, rfl, J.db⟩
  have hp := whole_reach_p J hP S W
  exact ⟨fun ph => eight_job (by decide) hP ph q0,
    ⟨whole_exec W, whole_execn W, whole_execp W, whole_win winm_l hd J.dn J.db W stJ,
      whole_win winm_d hd J.dn J.db W stJ⟩, hp.1, hp.2, whole_reach_l J hP S W,
    whole_reach_d J hP hq0 S W⟩

deriving instance Inhabited for Hw.RegFile
deriving instance Inhabited for LV

/-- **The closed form**: there is such an execution, and such parameters. -/
theorem witness_follows_job : ∃ (tb : TbJ) (g : _) (k : KW) (hw0 : HWJ) (σ μ : Nat → MSJ),
    JobRun tb g k hw0 σ μ ∧ JobP paramsJ (7#usize : Usize).val (0#u8 : U8).val ∧
    ∃ x : KSt 7#usize 3#usize 3#usize 6#usize 23#usize 32#usize,
      KReach (toK g) paramsJ x ∧ x.k = (σ 5).b.kernel := by
  obtain ⟨g, k, σ, μ, R⟩ := witness_job default default default
  obtain ⟨_, _, ⟨x, h1, h2, _⟩, _⟩ := witness_job_run R jobp_params (q0 := 0) (by decide)
  exact ⟨default, g, k, _, σ, μ, R, jobp_params, x, h1, h2⟩

/-! ## The structures of the proof, each witnessed by that execution

`docs/proof_witnesses.toml` asks a closed theorem for every hypothesis
structure. The tables' handle is the only value of its type. -/

/-- The execution from the default register file and leaf state. -/
theorem witness_run : ∃ g k σ μ, JobRun (default : TbJ) g k (hwJ default default) σ μ :=
  witness_job default default default

theorem witness_JobP : JobP paramsJ 7 0 := jobp_params

theorem witness_JobM : ∃ c : CJ, JobM kiJ aiJ tiT (default : TbJ) (hvP (lv := id)) (pvP (lv := id)) vectorOf
    (groupJ c) c 0#u8 0#u8 25#u32 36#u32 stJ frJ := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, R.jobm⟩

theorem witness_Start : ∃ (c : CJ) (σ0 : MSJ),
    Start tiT (default : TbJ) (hvP (lv := id)) (pvP (lv := id)) vectorOf c 0#u8 σ0 := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, R.start⟩

theorem witness_Whole : ∃ (c : CJ) (σ μ : Nat → MSJ), Whole kiJ aiJ tiT (default : TbJ)
    (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupJ c) c 0#u8 (vecOf 36#u32) stJ σ μ := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, _, R.whole⟩

/-- Each phase that has an entry. -/
theorem witness_Leg : ∃ (c : CJ) (σ μ : Nat → MSJ), ∀ i, i < 5 → Leg kiJ aiJ tiT (default : TbJ)
    (hvP (lv := id)) (pvP (lv := id)) vectorOf (groupJ c) c 0#u8 (phE i) (σ i) (μ i) (σ (i + 1)) := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, _, R.whole.leg⟩

theorem witness_LegW : ∃ (c : CJ) (μ σ' : MSJ), LegW kiJ aiJ tiT (default : TbJ)
    (hvP (lv := id)) (pvP (lv := id)) (groupJ c) c 0#u8 (vecOf 36#u32) stJ μ σ' := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, _, R.whole.win⟩

theorem witness_Pre : ∃ (c : CJ) (σ1 : MSJ), Pre tiT (default : TbJ) (hvP (lv := id)) (pvP (lv := id)) vectorOf
    c σ1 ∧ rel σ1.b.kernel.sched 0 = 1 := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, whole_pre R.jobm jobp_params R.start R.whole, R.whole.pend⟩

theorem witness_Highest : ∃ c : CJ, Highest c 0 := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, R.jobm.high⟩

theorem witness_Rel0 : ∃ g, CONFIG = ok g ∧ Rel0 (toK g) := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨g, R.cfg, R.jobm.rel⟩

theorem witness_RL : ∃ (c : CJ) (σ0 : MSJ), RL c 0 0 σ0.b.kernel := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, _, R.start.rl⟩

theorem witness_Idle0 : ∃ σ0 : MSJ, Idle0 σ0.b.kernel := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, R.start.rl.idle⟩

theorem witness_Top1 : ∃ σ2 : MSJ, Top1 0#u8 σ2.b.kernel := by
  obtain ⟨g, _, _, _, R⟩ := witness_run
  exact ⟨_, R.whole.job⟩

/-- The start's loop on the state `Kernel::init` builds, after every Task. -/
theorem witness_SLoop : ∃ (g : _) (k0 k : KW), CONFIG = ok g ∧ SLoop (toK g) k0 7 k := by
  obtain ⟨g, k0, _, _, R⟩ := witness_run
  obtain ⟨_, h⟩ := R.boot
  obtain ⟨k1, h1, _⟩ := start_calls (pv := pvP (lv := id)) isb (tabJ _) (b := boundW g k0) R.init h
  obtain ⟨k, h2⟩ := start_sl R.jobm.rel R.init h1
  exact ⟨g, k0, k, R.cfg, h2⟩

theorem witness_Eight : ∃ c : CJ, ∀ ph, Eight (NL := 6#usize) (NS := 23#usize) (NE := 32#usize)
    (JI 0#u8 ph) (JG c 0#u8 ph) c paramsJ 0 := by
  obtain ⟨g, _, _, _, _⟩ := witness_run
  exact ⟨toK g, fun ph => eight_job (by decide) jobp_params ph 0⟩

theorem witness_WinM : ∃ c : CJ, WinM kiJ aiJ tiT (default : TbJ) (hvP (lv := id)) (pvP (lv := id)) (groupJ c)
    (MStepL kiJ aiJ tiT (default : TbJ) (hvP (lv := id)) (pvP (lv := id)) (groupJ c)) := by
  obtain ⟨g, _, _, _, _⟩ := witness_run
  exact ⟨toK g, winm_l⟩

end rsk_system
