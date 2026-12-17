import Tab.Qemu.WitnessJob
import Sched.HeldEvent
open Aeneas Aeneas.Std Result ControlFlow

/-! # A pended dispatch on the QEMU demo's configuration (2026-12-16)

`Sched/HeldEvent.lean` assumes of the states `k` and `k1` that the
configuration is one `Config::validate` accepts, that `k` is reached by the
Kernel's calls from a state with no slot armed, and that `settle` made a
dispatch pending in `k` and left `k1` (`Pended`). Here such states are
built on the generated configuration: `Kernel::init`, `Kernel::start`, the
timer event at time 0 (the Release of Task 0, the Task of the highest
Priority), the dispatch of Task 1, `settle`.

- `witness_BudApart`, `witness_Pended`: the two hypothesis structures of
  that file (`docs/proof_witnesses.toml`).

What it is not: the calls are ones `Pended` admits, not those of entry
cores in this order (an entry dispatches the Task `select` returned, which
is Task 0 here). The case on the board's entries, a Release that preempts
and is withdrawn, is run by `crates/rsk-loom/tests/budget_event_reading.rs`.
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize} {cfg : logic.Config NT NR NP}

/-- `Kernel::start` leaves the Kernel started, and `Kernel::timer_event`
keeps the flag. -/
theorem started_after {k0 ks kt : logic.kernel.Kernel NT NR NP NL NS NE} {now : U64} {rc : U32}
    (hst : logic.kernel.Kernel.start k0 cfg = ok ks)
    (hte : logic.kernel.Kernel.timer_event ks cfg now rc = ok kt) : kt.started = true := by
  have h1 : ks.started = true := by
    unfold logic.kernel.Kernel.start at hst
    simp only [bind_eq_ok, Aeneas.Std.uncurry] at hst
    obtain ⟨_, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, hst⟩ := hst
    cases ok_inj hst
    rfl
  rw [← h1]
  unfold logic.kernel.Kernel.timer_event at hte
  simp only [bind_eq_ok] at hte
  obtain ⟨k1, hobs, h⟩ := hte
  have h0 := observe_sk hobs
  split at h
  · have h := ok_inj h; subst h; exact h0
  · simp only [bind_eq_ok] at h
    obtain ⟨b, hb, r, hl0, hl1⟩ := h
    exact (served_chain_sk (timer_loops_served hl0 hl1)).trans h0

/-- The calls of `witness_Pended`, for any configuration whose Task `t0`
is periodic with offset 0 and has the highest Priority, and any other Task
`t`. -/
theorem pended_exists (hv : logic.Config.validate cfg = ok true)
    (hs : cfg.slot_count.val = NS.val) (hr : Rel0 cfg) {t0 t : U8} (hh : Highest cfg t0.val)
    {tc : logic.TaskCfg} (htc : cfg.tasks.val[t0.val]? = some tc)
    (hk : tc.kind = logic.KIND_PERIODIC) (hof : tc.offset.val = 0)
    (ht : t.val < NT.val) (hne : t.val ≠ t0.val)
    {kold k0 : logic.kernel.Kernel NT NR NP NL NS NE}
    (hinit : logic.kernel.Kernel.init kold cfg = ok k0) (hkt : KT k0) :
    ∃ k k1 : logic.kernel.Kernel NT NR NP NL NS NE, Pended cfg k k1 := by
  have hw := validate_ok hv
  have hNT : NT.val ≤ 256 := by have := hw.nt.2; omega
  have hct := cfgw_ct hw hs
  have hsc : 2 ≤ cfg.slot_count.val ∧ cfg.slot_count.val ≤ NS.val := ⟨hw.sc, by omega⟩
  have hlt := hh.lt
  obtain ⟨ks, hst, kts⟩ := spec_returns (start_kt k0 cfg hkt hct hsc)
  have hrl := start_rl hr htc hk hof hlt hinit hst
  obtain ⟨kt, hte, ktt⟩ := spec_returns (timer_event_kt ks cfg 0#u64 0#u32 kts hct (by simp))
  obtain ⟨p1, hid, hr0⟩ := timer_rel (now := 0#u64) hr hlt ⟨tc, htc, hk⟩ (by simp) hrl hte
  obtain ⟨kd, hdi, ktd⟩ := spec_returns
    (dispatch_kt kt cfg t 0#u32 ktt hct ht (by rw [hid.dep]; omega))
  obtain ⟨⟨r, k1⟩, hse, _⟩ := spec_returns (settle_kt kd cfg ktd hct)
  obtain ⟨_, _, vr, vj, vs, vd, vl⟩ := start_views (dispatch_eff hdi)
  have hd : kd.sched.depth.val = 1 := by rw [vd, hid.dep]
  have htop : stk kd.sched (kd.sched.depth.val - 1) = t.val := by
    rw [hd, vs, ite_eq_left (by rw [hid.dep])]
  have htop0 : stk kd.sched 0 = t.val := by have := htop; rwa [hd] at this
  have hel : Elig cfg kd.sched t0.val := elig_views.mpr
    ⟨hlt, by rw [vr, ite_eq_right (fun e => hne e.symm)]; exact hr0,
      by rw [vj, ite_eq_right (fun e => hne e.symm)]; exact hid.job _ hlt,
      by rw [vl.2.2.2, hid.ceil]; exact hh.pos,
      Or.inr (by rw [htop]; exact hh.top t.val ht hne)⟩
  obtain ⟨o, ho⟩ := select_returns kd.sched cfg (by omega)
    (fun p hp => by rw [show p = 0 by omega, htop0]; exact ht) hNT
  cases o with
  | none =>
    exfalso
    refine select_none hNT ho (fun u hu hju => ?_) _ hel
    rw [vj] at hju
    split at hju
    · rename_i e; exact ⟨by omega, by rw [htop, e]⟩
    · exact absurd (hid.job u hu) hju
  | some u =>
    have hr2 := settle_pending ho (by omega) htop (dispatch_armed hdi) hse
    obtain ⟨sel, b⟩ := r
    dsimp only at hr2
    subst hr2
    refine ⟨kd, k1, hv, ⟨k0, init_noarm hinit, ?_⟩, sel, hse⟩
    refine .step _ ks _ (.start _ _ (init_started hinit) hst) trivial ?_
    refine (p1.mono (fun _ _ h => h.sel.any) (fun _ _ _ => trivial)).trans ?_
    exact .one (.dispatch _ _ t 0#u32 (started_after hst hte) trivial hdi) trivial

end P18

namespace rsk_system
open P18

/-- **`BudApart` of this configuration.** -/
theorem witness_BudApart : ∃ g, CONFIG = ok g ∧ P18.BudApart (toK g) := by
  obtain ⟨g, hg, hv⟩ := validate_config
  exact ⟨g, hg, P18.validate_budapart hv⟩

/-- **`Pended` of this configuration.** -/
theorem witness_Pended : ∃ g, ∃ k k1 : KW, CONFIG = ok g ∧ P18.Pended (toK g) k k1 := by
  obtain ⟨g, k0, hg, hinit, hkt⟩ := init_config
  obtain ⟨g1, h1, hv⟩ := validate_config
  obtain ⟨g2, h2, _, hs⟩ := config_slots
  cases ok_inj (h1.symm.trans hg)
  cases ok_inj (h2.symm.trans hg)
  have hj := cfgj hg
  obtain ⟨tc, htc, hk, hof, _⟩ := hj.task
  obtain ⟨k, k1, h⟩ := pended_exists (t0 := 0#u8) (t := 1#u8) hv hs hj.rel hj.high htc hk hof
    (by decide) (by decide) hinit hkt
  exact ⟨g, k, k1, hg, h⟩

end rsk_system
