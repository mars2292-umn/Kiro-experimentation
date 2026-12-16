import Tab.Qemu.WitnessJob
import Sched.WindowFault
open Aeneas Aeneas.Std Result

/-! # A nested entry in a stub's window, on this configuration (2026-12-16)

`witness_window`: on the QEMU demo's tables, with the linked Kernel and the
register model's hardware, the vector of Task 0 taken in the window of any
stub is a run of that window (`WinRun`, `Sched/WindowStub.lean`): the
entry's core returns, not in the safe state, and the vector is on the
record of deferred vectors. So the step `window` of `StubReach` is not an
empty one. The call is on one fixed architecture state (`stJ`).
`witness_Resumes`: the preempted stub resumes. Handwritten; no `sorry`. -/

namespace rsk_system
open P18 Stub

theorem witness_window (tb : TbJ) : ∃ g k, CONFIG = ok g ∧ k.cfg = toK g ∧
    ∀ (s hx h : M) (n : Int) (hw : HWJ), ∃ st' s',
      WinRun kiJ aiJ tiT kvB okB tb k stJ s k st' s' ∧ Resumes s s' ∧ Dfd st' 36 := by
  obtain ⟨g, k, hg, hbx, _⟩ := bound_config_init
  refine ⟨g, boundW g k, hg, rfl, fun s hx h n hw => ?_⟩
  obtain ⟨plan, safe, b', hw', st', hc, _⟩ :=
    tot_irq tb (boundW g k) hw 36#u32 0#u32 0#u32 4294967281#u32 hbx
  have v36 : vecOf 36#u32 = 36#u16 := by decide
  obtain ⟨m, t, hm, hb⟩ := dvJ tb (u := 0) (by decide)
  have hmv : m = vecOf 36#u32 := by rw [v36]; scalar_tac
  rw [hmv] at hb
  have h0 : stJ.deferred.val[0]! = 0#u16 := by decide
  obtain ⟨rfl, rfl⟩ := nested_dispatch_deferred hb handler_lr_bit8 h0 hc
  have hn := irq_entry_core_nested (pv := pvP (lv := id)) (D := DV tiT tb)
    (dv_intake (tabJ tb)) (fun n ⟨m, t, e, hb⟩ => ⟨t, by
      have : m = n := by scalar_tac
      rw [← this]; exact hb⟩) handler_lr_bit8 hc
  have hr := WinRun.irq (ki := kiJ) (ai := aiJ) (ti := tiT) (kv := kvB) (okK := okB)
    (.done (tables := tb) (boundW g k) stJ s) n 32 hx h (by decide) (.done _ _ _) hc
  refine ⟨_, _, hr, winrun_resumes hr, ?_⟩
  rcases hn with ⟨_, _, _, _, _, hf, ha⟩ | ⟨_, _, _, hown⟩
  · exact absurd (fault_apply_safe isb hf ha) (by decide)
  · have := hown t hb (by decide) rfl
    rwa [v36] at this

end rsk_system

namespace P18
open Stub

/-- A stub preempted by one nested entry, and what that entry's return gives
back. -/
theorem witness_Resumes (s hx h : M) (n g p c x p3 : Int) (hg : 32 ≤ g) :
    Resumes s (nestRet (exc_enter_handler s n g hx) h g s.ipsr p c x p3) :=
  nest_resumes s hx h _ n g p c x p3 hg (Resumes.refl _)

end P18
