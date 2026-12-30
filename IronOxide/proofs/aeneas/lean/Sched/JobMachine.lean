import Sched.JobCalls
import Sched.HwTotal
import Sched.BoundAll
open Aeneas Aeneas.Std Result

/-! # An execution of one whole Job, on the entry cores and the machines (2026-12-15)

From a state the start entry left: the timer's entry at time 0, which
releases every Periodic_Task of offset 0; the dispatch of the Task `t0` of
the highest Priority; a lock of a Resource it may use; the unlock; and the
Job's end. Each is the extracted entry core, run to its return value, and
its calls are in the relation of its phase (`Sched/FollowsJob.lean`).

- `JobM`: what is asked of the configuration, the tables and the hardware.
- `Leg`: one phase on the machine of `Sched/NvicPending.lean`: a step of
  the environment, then the entry. `LegW`: the dispatch as the machines
  with the window take it, the stub's exception entry and then its core.
- `leg_rel`, `leg_disp`, `leg_lock`, `leg_unlock`, `leg_end`: each phase
  exists from the state the one before it left.

The environment's steps clear the pending bit of every exception that is
no dispatch vector's, and set the timer's once: an entry core may pend
other exceptions, and the execution here is one in which none of them is
taken. The architecture state each entry is called on is a fixed one
(`st0`), as the machines allow (they take any); it is not the one the
entry before it returned. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}
variable {A T : Type}

/-- What the execution needs. `it` and `id` are the IPSR values of the
timer's entry and of the dispatch of `t0`, `r` the Resource. -/
structure JobM (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (vector group : Nat → Nat) (cfg : logic.Config NT NR NP)
    (t0 r : U8) (it id : U32) (st0 : arch.cm4.plan.ArchState) (fr : Array U32 8#usize) : Prop where
  hb : IsBoundT ki
  nt : NT.val ≤ 256
  lev : Nv.LevelsOk cfg
  rel : Rel0 cfg
  high : Highest cfg t0.val
  per : IsPer cfg t0.val
  nl : 0 < NL.val
  rn : r.val < NR.val
  acc : ∃ a, cfg.access.val[t0.val]? = some a ∧ a.val[r.val]! = true
  vec : Nv.VectorsOk cfg vector group
  tab : TabOk ti tables vector NT.val
  bt : ∀ (m : U16) (t : U8),
    ti.binding tables m = ok (arch.cm4.entry.Binding.Dispatch t) → t.val < NT.val
  /-- The pending and enable bits can have any value, BASEPRI as it is. -/
  hw : ∀ (h : A) (q : PV), ∃ h', hv h' = hv h ∧ pv h' = q
  /-- The clock reads 0. -/
  now : ∀ (h : A) (n : U64), ai.now h = ok n → n.val = 0
  tb : ti.binding tables (vecOf it) = ok arch.cm4.entry.Binding.Kernel
  tv : ti.timer_vector tables = ok (vecOf it)
  tn : (vecOf it).val ≠ 0
  tg : group (vecOf it).val = 0
  db : ti.binding tables (vecOf id) = ok (arch.cm4.entry.Binding.Dispatch t0)
  dn : (vecOf id).val ≠ 0
  unw : st0.pending_unwind = 0#u32
  cp : st0.current_partition = 255#u8
  /-- The first frame of `t0`'s Partition fits on its stack. -/
  plan : ∀ b : arch.bound.Bound NT NR NP NL NS NE, b.cfg = cfg →
    ∃ (info : arch.bound.JobInfo) (fl bo tp f : U32), ki.job_info b t0 = ok info ∧
      (UScalar.cast .Usize info.partition : Usize) < arch.cm4.entry.MAX_FLOORS ∧
      info.partition ≠ 255#u8 ∧
      st0.floor.index_usize (UScalar.cast .Usize info.partition) = ok fl ∧
      ti.stack_bottom tables info.partition = ok bo ∧ ti.stack_top tables info.partition = ok tp ∧
      arch.cm4.plan.plan_frame fl bo tp = ok (some f) ∧ f ≠ 0#u32
  frame : ∀ w, fr.index_usize 0#usize = ok w → UScalar.cast .U8 w = r
  tirq : ∀ (b : arch.bound.Bound NT NR NP NL NS NE) (h : A) (ipsr psp control er : U32), BX b →
    ∃ plan safe b' h' st', arch.cm4.entry.irq_entry_core ki ai ti b h tables st0 ipsr psp control er
      = ok ((plan, safe), b', h', st') ∧ BX b'
  tsvc : ∀ (b : arch.bound.Bound NT NR NP NL NS NE) (h : A) (n : U8), BX b →
    ∃ v safe b' h' st' fr', arch.cm4.entry.svc_core ki ai ti b h tables st0 fr n
      = ok ((v, safe), b', h', st', fr') ∧ BX b'

/-- One phase on the machine: a step of the environment, then the entry. -/
structure Leg (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (vector group : Nat → Nat) (cfg : logic.Config NT NR NP) (t0 : U8)
    (ph : JPh) (σ μ σ' : MS NT NR NP NL NS NE A) : Prop where
  env : MStep ki ai ti tables hv pv group σ μ
  eb : μ.b = σ.b
  core : MStep ki ai ti tables hv pv group μ σ'
  ret : CoreRet ki ai ti σ.b σ'.b
  ctl : StepN ki ai ti tables vector group σ.b σ'.b
  path : GPath (CHw cfg) (JG cfg t0 ph) σ.b.kernel σ'.b.kernel
  done : JDone ph σ'.b.kernel
  safe : σ'.safe = false
  bx : BX σ'.b
  cfg : σ'.b.cfg = cfg

/-- The dispatch, as the machines with the window take it: the controller
selects the vector `n` of `t0`, the stub's exception entry is taken, and
its core dispatches `t0`, eligible on the state it finds. -/
structure LegW (ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE))
    (ai : arch.cm4.entry.KernelArch A) (ti : arch.cm4.entry.Tables T) (tables : T)
    (hv : A → HV) (pv : A → PV) (group : Nat → Nat) (cfg : logic.Config NT NR NP) (t0 : U8)
    (n : U16) (st0 : arch.cm4.plan.ArchState) (μ σ' : MS NT NR NP NL NS NE A) : Prop where
  ms : μ.safe = false
  ex : ∃ (hw1 : A) (ipsr psp control er : U32) (plan : arch.cm4.entry.DispatchPlan)
    (st' : arch.cm4.plan.ArchState), vecOf ipsr = n ∧
    Nv.nvicSelects (PE pv μ.hw) group (thrExec hv μ.hw) n.val ∧
    TakeHw hv pv (DV ti tables) n.val μ.hw hw1 ∧ (er &&& 8#u32) ≠ 0#u32 ∧
    arch.cm4.entry.irq_entry_core ki ai ti μ.b hw1 tables st0 ipsr psp control er
      = ok ((plan, σ'.safe), σ'.b, σ'.hw, st')
  st : μ.b.kernel.started = true
  el : Elig cfg μ.b.kernel.sched t0.val
  call : ∃ pc k1, logic.kernel.Kernel.dispatch μ.b.kernel cfg t0 pc = ok k1 ∧
    JG cfg t0 .disp μ.b.kernel k1 ∧ GPath (CHw cfg) (JG cfg t0 .disp) k1 σ'.b.kernel

/-- What the execution so far gives at a state of the machine. -/
structure Pre (ti : arch.cm4.entry.Tables T) (tables : T) (hv : A → HV) (pv : A → PV)
    (vector : Nat → Nat) (cfg : logic.Config NT NR NP) (σ : MS NT NR NP NL NS NE A) : Prop where
  hc : σ.b.cfg = cfg
  safe : σ.safe = false
  bx : BX σ.b
  inv : Inv ti tables hv pv vector σ
  wf : ∃ (P : Params) (st : St NT NR NL), Wf cfg P st ∧ st.s = σ.b.kernel.sched

section
variable {ki : arch.bound.KernelOps (arch.bound.Bound NT NR NP NL NS NE)}
  {ai : arch.cm4.entry.KernelArch A} {ti : arch.cm4.entry.Tables T} {tables : T}
  {hv : A → HV} {pv : A → PV} {vector group : Nat → Nat} {cfg : logic.Config NT NR NP}
  {t0 r : U8} {it id : U32} {st0 : arch.cm4.plan.ArchState} {fr : Array U32 8#usize}

theorem JobM.dvr (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr) {n : Nat}
    (h : DV ti tables n) : ∃ u, u < NT.val ∧ n = vector u := by
  obtain ⟨m, t, hm, hb⟩ := h
  exact ⟨t.val, J.bt m t hb, by rw [J.tab.bind_vec m t hb, hm]⟩

theorem encode_pos {p : Nat} (h : p ≤ 7) (h1 : 1 ≤ p) : 0 < Nv.encodeLevel p := by
  unfold Nv.encodeLevel
  rw [ite_eq_right (by omega)]; omega

/-- A step of the environment to chosen pending and enable bits that clear
none of a dispatch vector's. -/
theorem env_step (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hs : σ.safe = false) (q : PV)
    (hq : ∀ n, DV ti tables n → ((pv σ.hw).pend n = true → q.pend n = true) ∧
      ((pv σ.hw).en n = true → q.en n = true)) :
    ∃ h1, hv h1 = hv σ.hw ∧ pv h1 = q ∧
      MStep ki ai ti tables hv pv group σ ⟨σ.b, h1, false⟩ := by
  obtain ⟨h1, e1, e2⟩ := J.hw σ.hw q
  have h : EnvHw hv pv (DV ti tables) σ.hw h1 :=
    ⟨by rw [e1], fun n hn => by rw [e2]; exact hq n hn⟩
  have hm := MStep.env (ki := ki) (ai := ai) (ti := ti) (tables := tables) (group := group) σ h1 hs h
  rw [hs] at hm
  exact ⟨h1, e1, e2, hm⟩

/-- The exception entry of `n`: its pending bit is cleared. -/
theorem take_step (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr) (h : A)
    (n : Nat) : ∃ h1, TakeHw hv pv (DV ti tables) n h h1 := by
  obtain ⟨h1, e1, e2⟩ := J.hw h ⟨fun x => (pv h).pend x && x != n, (pv h).en⟩
  refine ⟨h1, by rw [e1], fun m _ => ⟨fun a b => ?_, fun a => ?_⟩⟩
  · rw [e2]; simp [a, b]
  · rw [e2]; exact a

open Classical in
/-- The pending bits of the dispatch vectors only. -/
noncomputable def dvOnly (ti : arch.cm4.entry.Tables T) (tables : T) (p : PV) : PV :=
  ⟨fun x => p.pend x && decide (DV ti tables x), p.en⟩

open Classical in
/-- The same, and exception `n` pending and enabled. -/
noncomputable def dvAnd (ti : arch.cm4.entry.Tables T) (tables : T) (p : PV) (n : Nat) : PV :=
  ⟨fun x => (p.pend x && decide (DV ti tables x)) || x == n, fun x => p.en x || x == n⟩

/-- **The timer's entry.** -/
theorem leg_rel (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hcf : σ.b.cfg = cfg) (hs : σ.safe = false) (hbx : BX σ.b)
    (hrl : RL cfg t0.val 0 σ.b.kernel) :
    ∃ μ σ', Leg ki ai ti tables hv pv vector group cfg t0 .rel σ μ σ' ∧ Idle0 σ'.b.kernel ∧
      rel σ'.b.kernel.sched t0.val = 1 := by
  obtain ⟨h1, e1, e2, henv⟩ := env_step J hs (dvAnd ti tables (pv σ.hw) (vecOf it).val)
    (fun n hn => ⟨fun h => by simp [dvAnd, h, hn], fun h => by simp [dvAnd, h]⟩)
  obtain ⟨h2, htk⟩ := take_step J h1 (vecOf it).val
  obtain ⟨plan, safe, b', h', st', he, hbx'⟩ := J.tirq σ.b h2 it 0#u32 0#u32 4294967293#u32 hbx
  have her : (4294967293#u32 &&& 8#u32) ≠ 0#u32 := by decide
  obtain ⟨hw0, now, rc, k1, hwa, hwb, s1, s2, hnow, hte, hap⟩ := irq_timer_calls her J.tb J.tv he
  have hcr : CoreRet ki ai ti σ.b b' :=
    Or.inr (Or.inl ⟨h2, h', tables, st0, st', it, 0#u32, 0#u32, 4294967293#u32, _, he⟩)
  obtain ⟨hp, hi, hr, hcf'⟩ := timer_calls J.hb J.rel J.high.lt J.per hcf (J.now _ _ hnow)
    hrl hte (apply_core_applied ki ai ti hap)
  have hsf : safe = false := (apply_core_flag J.hb hap).trans hi.safe
  refine ⟨⟨σ.b, h1, false⟩, ⟨b', h', safe⟩, ⟨henv, rfl, ?_, hcr,
    .irq _ _ h2 h' st0 st' it 0#u32 0#u32 4294967293#u32 _ he
      (fun t _ e => by rw [J.tb] at e; cases ok_inj e), hp, trivial, hsf, hbx', hcf'⟩,
    hi, hr⟩
  refine .irq _ rfl _ J.tn ⟨⟨?_, ?_⟩, ?_, ?_⟩ h2 htk st0 st' it 0#u32 0#u32 4294967293#u32 plan safe
    b' h' rfl her he
  · rw [e2]; simp [dvAnd]
  · rw [e2]; simp [dvAnd]
  · unfold Nv.nvicTakes thrExec
    rw [J.tg, Nv.execPrio_empty]
    split <;> omega
  · rintro m ⟨hm, _⟩ _
    rw [e2] at hm
    simp only [dvAnd, Bool.or_eq_true, Bool.and_eq_true, decide_eq_true_eq, beq_iff_eq] at hm
    rcases hm with ⟨_, hm⟩ | rfl
    · left
      obtain ⟨u, hu, rfl⟩ := J.dvr hm
      rw [J.tg, J.vec.2 u hu]
      exact encode_pos (J.lev.1 u hu).2 (J.lev.1 u hu).1
    · exact Or.inr ⟨rfl, le_refl _⟩

/-- **The dispatch of `t0`.** -/
theorem leg_disp (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hp : Pre ti tables hv pv vector cfg σ) (hi : Idle0 σ.b.kernel)
    (hr : rel σ.b.kernel.sched t0.val = 1) :
    ∃ μ σ', Leg ki ai ti tables hv pv vector group cfg t0 .disp σ μ σ' ∧
      LegW ki ai ti tables hv pv group cfg t0 (vecOf id) st0 μ σ' ∧ Top1 t0 σ'.b.kernel ∧
      σ'.b.kernel.sched.lock_len.val = 0 := by
  have hcf := hp.hc
  have hstd := hp.inv.st
  obtain ⟨hel, hsel⟩ := idle0_select J.nt J.high hi hr
  have hvec : vector t0.val = (vecOf id).val := J.tab.bind_vec _ _ J.db
  have hdv : DV ti tables (vecOf id).val := ⟨_, t0, rfl, J.db⟩
  obtain ⟨v, hv1, hv2, hv3⟩ := hp.inv.sel t0 (by rw [hcf]; exact hsel)
  obtain ⟨h1, e1, e2, henv⟩ := env_step J hp.safe (dvOnly ti tables (pv σ.hw))
    (fun n hn => ⟨fun h => by simp [dvOnly, h, hn], fun h => h⟩)
  obtain ⟨h2, htk⟩ := take_step J h1 (vecOf id).val
  obtain ⟨plan, safe, b', h', st', he, hbx'⟩ := J.tirq σ.b h2 id 0#u32 0#u32 4294967293#u32 hp.bx
  have her : (4294967293#u32 &&& 8#u32) ≠ 0#u32 := by decide
  obtain ⟨info, fl, bo, tp, f, p1, p2, p3, p4, p5, p6, p7, p8⟩ := J.plan σ.b hcf
  obtain ⟨pc, hd, hsf⟩ := irq_dispatch_calls her J.db
    (fun e => J.dn (by rw [e]; rfl)) (bound_eligible J.hb hcf J.high hi.dep hel) J.unw J.cp p1 p2 p3 p4
    p5 p6 p7 p8
    (fun pc k1 d1 d2 h1 h2 h3 => disp_depth J.hb J.nt J.high hcf hstd hi hr h1 h2 h3) he
  have hcr : CoreRet ki ai ti σ.b b' :=
    Or.inr (Or.inl ⟨h2, h', tables, st0, st', id, 0#u32, 0#u32, 4294967293#u32, _, he⟩)
  obtain ⟨⟨k1, l1, l2, l3⟩, hpath, htop, hlen, hcf'⟩ :=
    disp_calls J.hb J.nt J.high hcf hstd hi hr hd
  have hselN : Nv.nvicSelects (PE pv h1) group (thrExec hv h1) (vecOf id).val := by
    obtain ⟨P, st, hwf, hss⟩ := hp.wf
    have hg : group (vecOf id).val = Nv.encodeLevel (prio cfg t0.val) := by
      rw [← hvec]; exact J.vec.2 _ J.high.lt
    refine ⟨⟨?_, ?_⟩, ?_, ?_⟩
    · rw [e2]
      rw [hv1, hvec] at hv3
      simp [dvOnly, hv3, hdv]
    · rw [e2]; exact hp.inv.en _ hdv
    · have e : thrExec hv h1 = Nv.dispatchExec cfg st.s := by
        unfold thrExec
        rw [e1, hp.inv.a1, bpB_dispatchExec hwf hcf hss J.lev, hss]
      rw [hg, e]
      exact (Nv.dispatch_takes_iff_elig hwf J.lev J.high.lt (by rw [hss]; exact hr)).mpr
        (by rw [hss]; exact hel)
    · rintro m ⟨hm, _⟩ _
      rw [e2] at hm
      simp only [dvOnly, Bool.and_eq_true, decide_eq_true_eq] at hm
      obtain ⟨u, hu, rfl⟩ := J.dvr hm.2
      by_cases e : u = t0.val
      · right; subst e; exact ⟨by rw [hvec], by rw [hvec]⟩
      · left
        rw [hg, J.vec.2 u hu]
        obtain ⟨a1, a2⟩ := J.lev.1 u hu
        obtain ⟨b1, b2⟩ := J.lev.1 _ J.high.lt
        exact (Nv.encode_lt b1 b2 a1 a2).mpr (J.high.top u hu e)
  have htaken : Taken σ.b.cfg σ.b.kernel.sched vector group (vecOf id).val := by
    obtain ⟨P, st, hwf, hss⟩ := hp.wf
    refine ⟨PE pv h1, fun t ht => ?_, ?_⟩
    · rw [hcf, hsel] at ht
      cases ok_inj ht
      rw [hvec]; exact hselN.1
    · have e : thrExec hv h1 = Nv.dispatchExec σ.b.cfg σ.b.kernel.sched := by
        unfold thrExec
        rw [e1, hp.inv.a1, bpB_dispatchExec hwf hcf hss J.lev, hcf]
      rw [← e]; exact hselN
  exact ⟨⟨σ.b, h1, false⟩, ⟨b', h', safe⟩, ⟨henv, rfl,
      .irq _ rfl _ J.dn hselN h2 htk st0 st' id 0#u32 0#u32 4294967293#u32 plan safe b' h' rfl her he,
      hcr, .irq _ _ h2 h' st0 st' id 0#u32 0#u32 4294967293#u32 _ he (fun _ _ _ => htaken),
      hpath, htop.dep, hsf, hbx', hcf'⟩,
    ⟨rfl, ⟨h2, id, 0#u32, 0#u32, 4294967293#u32, plan, st', rfl, hselN, htk, her, he⟩, hstd, hel,
      pc, k1, l1, l2, l3⟩, htop, hlen⟩

/-- With the Job of the highest Priority on top no dispatch vector is
taken. -/
theorem quiet_top (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hp : Pre ti tables hv pv vector cfg σ)
    (ht : Top1 t0 σ.b.kernel) {h1 : A} (e1 : hv h1 = hv σ.hw)
    (e2 : pv h1 = dvOnly ti tables (pv σ.hw)) :
    ∀ m, PE pv h1 m → ¬ Nv.nvicTakes (group m) (thrExec hv h1) := by
  rintro m ⟨hm, _⟩ htake
  rw [e2] at hm
  simp only [dvOnly, Bool.and_eq_true, decide_eq_true_eq] at hm
  obtain ⟨u, hu, rfl⟩ := J.dvr hm.2
  obtain ⟨P, st, hwf, hss⟩ := hp.wf
  have e : thrExec hv h1 = Nv.dispatchExec cfg st.s := by
    unfold thrExec
    rw [e1, hp.inv.a1, bpB_dispatchExec hwf hp.hc hss J.lev, hss]
  obtain ⟨a1, a2⟩ := J.lev.1 u hu
  rw [e, J.vec.2 u hu] at htake
  unfold Nv.dispatchExec at htake
  have h := ((Nv.takes_iff_above a1 a2 (Nv.jobLevel_le hwf J.lev) (Nv.ceiling_le hwf J.lev)).mp htake).2
  have hj : Nv.jobLevel cfg st.s = prio cfg t0.val := by
    unfold Nv.jobLevel
    rw [hss, ite_eq_right (by rw [ht.dep]; decide), ht.dep]
    show prio cfg (stk σ.b.kernel.sched 0) = _
    rw [ht.top]
  rw [hj] at h
  by_cases e : u = t0.val
  · subst e; omega
  · have := J.high.top u hu e; omega

/-- **The lock.** -/
theorem leg_lock (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hp : Pre ti tables hv pv vector cfg σ) (ht : Top1 t0 σ.b.kernel)
    (hl : σ.b.kernel.sched.lock_len.val = 0) :
    ∃ μ σ', Leg ki ai ti tables hv pv vector group cfg t0 .lock σ μ σ' ∧ Top1 t0 σ'.b.kernel ∧
      σ'.b.kernel.sched.lock_len.val = 1 ∧ lres σ'.b.kernel.sched 0 = r.val ∧
      ldep σ'.b.kernel.sched 0 = 0 := by
  obtain ⟨h1, e1, e2, henv⟩ := env_step J hp.safe (dvOnly ti tables (pv σ.hw))
    (fun n hn => ⟨fun h => by simp [dvOnly, h, hn], fun h => h⟩)
  obtain ⟨v, safe, b', h', st', fr', he, hbx'⟩ := J.tsvc σ.b h1 arch.cm4.entry.SVC_LOCK hp.bx
  obtain ⟨w, x, k1, hwa, hwb, s1, s2, hw, hs, hap⟩ := svc_lock_calls he
  rw [J.frame w hw] at hs
  obtain ⟨a, ha, har⟩ := J.acc
  obtain ⟨hpath, htop, g1, g2, g3, hcf'⟩ := lock_calls J.hb J.nt J.high hp.hc J.nl J.rn ha har ht hl hs
    (apply_core_applied ki ai ti hap)
  have hsf : safe = false := (apply_core_flag J.hb hap).trans htop.safe
  have hm := MStep.svc (ki := ki) (ai := ai) (ti := ti) (tables := tables) (group := group)
    ⟨σ.b, h1, false⟩ rfl (quiet_top J hp ht e1 e2) st0 st' fr fr' _ v safe b' h' he
  refine ⟨⟨σ.b, h1, false⟩, ⟨b', h', safe⟩, ⟨henv, rfl, hm, ?_,
    .other _ _ (Or.inl ⟨h1, h', tables, st0, st', fr, fr', _, _, he⟩), hpath, g1, hsf, hbx', hcf'⟩,
    htop, g1, g2, g3⟩
  exact (mstep_coreret hm).resolve_left (fun e => by
    have e' : b'.kernel = σ.b.kernel := congrArg _ e
    rw [e', hl] at g1; cases g1)

/-- **The unlock.** -/
theorem leg_unlock (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hp : Pre ti tables hv pv vector cfg σ) (ht : Top1 t0 σ.b.kernel)
    (hl : σ.b.kernel.sched.lock_len.val = 1) (hr : lres σ.b.kernel.sched 0 = r.val)
    (hd : ldep σ.b.kernel.sched 0 = 0) :
    ∃ μ σ', Leg ki ai ti tables hv pv vector group cfg t0 .unlock σ μ σ' ∧ Top1 t0 σ'.b.kernel := by
  obtain ⟨h1, e1, e2, henv⟩ := env_step J hp.safe (dvOnly ti tables (pv σ.hw))
    (fun n hn => ⟨fun h => by simp [dvOnly, h, hn], fun h => h⟩)
  obtain ⟨v, safe, b', h', st', fr', he, hbx'⟩ := J.tsvc σ.b h1 arch.cm4.entry.SVC_UNLOCK hp.bx
  obtain ⟨w, x, k1, hwa, hwb, s1, s2, hw, hs, hap⟩ := svc_unlock_calls he
  rw [J.frame w hw] at hs
  obtain ⟨hpath, htop, g1, hcf'⟩ := unlock_calls J.hb J.nt J.high hp.hc ht hl hr hd hs
    (apply_core_applied ki ai ti hap)
  have hsf : safe = false := (apply_core_flag J.hb hap).trans htop.safe
  have hm := MStep.svc (ki := ki) (ai := ai) (ti := ti) (tables := tables) (group := group)
    ⟨σ.b, h1, false⟩ rfl (quiet_top J hp ht e1 e2) st0 st' fr fr' _ v safe b' h' he
  refine ⟨⟨σ.b, h1, false⟩, ⟨b', h', safe⟩, ⟨henv, rfl, hm, ?_,
    .other _ _ (Or.inl ⟨h1, h', tables, st0, st', fr, fr', _, _, he⟩), hpath, g1, hsf, hbx', hcf'⟩, htop⟩
  exact (mstep_coreret hm).resolve_left (fun e => by
    have e' : b'.kernel = σ.b.kernel := congrArg _ e
    rw [e', hl] at g1; cases g1)

/-- **The Job's end.** -/
theorem leg_end (J : JobM ki ai ti tables hv pv vector group cfg t0 r it id st0 fr)
    {σ : MS NT NR NP NL NS NE A} (hp : Pre ti tables hv pv vector cfg σ)
    (ht : Top1 t0 σ.b.kernel) :
    ∃ μ σ', Leg ki ai ti tables hv pv vector group cfg t0 .fin σ μ σ' := by
  obtain ⟨h1, e1, e2, henv⟩ := env_step J hp.safe (dvOnly ti tables (pv σ.hw))
    (fun n hn => ⟨fun h => by simp [dvOnly, h, hn], fun h => h⟩)
  obtain ⟨v, safe, b', h', st', fr', he, hbx'⟩ := J.tsvc σ.b h1 arch.cm4.entry.SVC_JOB_END hp.bx
  obtain ⟨ec, k1, hwa, hwb, s1, s2, hs, hap⟩ := svc_end_calls he
  obtain ⟨hpath, g1, g2, hcf'⟩ := end_calls J.hb J.nt J.high hp.hc ht hs
    (apply_core_applied ki ai ti hap)
  have hsf : safe = false := (apply_core_flag J.hb hap).trans g2
  have hm := MStep.svc (ki := ki) (ai := ai) (ti := ti) (tables := tables) (group := group)
    ⟨σ.b, h1, false⟩ rfl (quiet_top J hp ht e1 e2) st0 st' fr fr' _ v safe b' h' he
  refine ⟨⟨σ.b, h1, false⟩, ⟨b', h', safe⟩, ⟨henv, rfl, hm, ?_,
    .other _ _ (Or.inl ⟨h1, h', tables, st0, st', fr, fr', _, _, he⟩), hpath, g1, hsf, hbx', hcf'⟩⟩
  exact (mstep_coreret hm).resolve_left (fun e => by
    have e' : b'.kernel = σ.b.kernel := congrArg _ e
    rw [e', ht.dep] at g1; cases g1)

end

end P18
