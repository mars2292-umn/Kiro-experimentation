import Sched.SvcShell
import Sched.ArchHwSvcCheck
open Aeneas Aeneas.Std Result

/-! # What a supervisor call's Rust half writes in the caller's frame (2026-12-15)

`svc_core` takes the eight words of the caller's exception frame and
returns them. Here, on the extracted code: the words from the third on are
as they were, for every service; the second too but for the reading of the
time base (`SVC_NOW`), whose reply is two words. Then the same of the two
shells around it (`Sched/SvcShell.lean`) as `rsk_svc_rust` composes them
(`svcRust`).

`RustHalf` (`Sched/SvcCall.lean`) says of the Rust half that only the first
word of the frame may differ. For `SVC_NOW` that is false, so
`svc_call_machine` says nothing of that service; `Sched/SvcServe.lean`
covers it. Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {K A T E : Type} {ki : arch.bound.KernelOps K} {ai : arch.cm4.entry.KernelArch A}
  {ti : arch.cm4.entry.Tables T} {ei : arch.cm4.ShellEnv E}

abbrev Words := Array U32 8#usize

/-- The frame `f'` is `f` but for its first word. -/
def Word0 (f f' : Words) : Prop := ∀ j : Nat, 1 ≤ j → f'.val[j]! = f.val[j]!

theorem Word0.refl (f : Words) : Word0 f f := fun _ _ => rfl

theorem word0_set (f : Words) (v : U32) : Word0 f (f.set 0#usize v) := by
  intro j hj
  simp only [Array.set_val_eq]
  simp only [List.getElem!_eq_getElem?_getD]
  rw [List.getElem?_set_ne (by simp; omega)]

theorem word0_update {f f' : Words} {v : U32} (h : Array.update f 0#usize v = ok f') :
    Word0 f f' := by
  have hs := Array.update_spec f 0#usize v (by simp)
  rw [h] at hs
  simp only [WP.spec_ok] at hs
  rw [hs]; exact word0_set f v

theorem word0_index_mut {f : Words} {x : U32} {back : U32 → Words} {v : U32}
    (h : Array.index_mut_usize f 0#usize = ok (x, back)) : Word0 f (back v) := by
  have hs := Array.index_mut_usize_spec f 0#usize (by simp)
  rw [h] at hs
  simp only [WP.spec_ok] at hs
  obtain ⟨_, hb⟩ := hs
  rw [hb]; exact word0_set f v

set_option maxHeartbeats 8000000 in
theorem svc_service_word0 {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {f f' : Words} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_service_core ki ai ti k hw tables s f number
      = ok (x, k', hw', s', f')) : Word0 f f' := by
  unfold arch.cm4.entry.svc_service_core at h
  peel h
  all_goals first
    | exact Word0.refl _
    | exact word0_update (by assumption)
    | exact word0_index_mut (by assumption)

/-- The frame `f'` is `f` but for its first two words. -/
def Word01 (f f' : Words) : Prop := ∀ j : Nat, 2 ≤ j → f'.val[j]! = f.val[j]!

theorem Word0.two {f f' : Words} (h : Word0 f f') : Word01 f f' :=
  fun j hj => h j (by omega)

theorem word1_update {f f' : Words} {v : U32} (h : Array.update f 1#usize v = ok f') :
    Word01 f f' := by
  have hs := Array.update_spec f 1#usize v (by simp)
  rw [h] at hs
  simp only [WP.spec_ok] at hs
  rw [hs]; intro j hj
  simp only [Array.set_val_eq]
  simp only [List.getElem!_eq_getElem?_getD]
  rw [List.getElem?_set_ne (by simp; omega)]

theorem Word01.trans {f g h : Words} (a : Word01 f g) (b : Word01 g h) : Word01 f h :=
  fun j hj => (b j hj).trans (a j hj)

set_option maxHeartbeats 8000000 in
/-- **`svc_core` writes the first word of the frame, and for the reading
of the time base the second.** -/
theorem svc_core_words {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {f f' : Words} {number : U8} {x : U32 × Bool}
    (h : arch.cm4.entry.svc_core ki ai ti k hw tables s f number
      = ok (x, k', hw', s', f')) :
    Word01 f f' ∧ (number ≠ arch.cm4.entry.SVC_NOW → Word0 f f') := by
  unfold arch.cm4.entry.svc_core at h
  peel h
  all_goals first
    | exact ⟨(Word0.refl _).two, fun _ => Word0.refl _⟩
    | (have w := word0_update (by assumption); exact ⟨w.two, fun _ => w⟩)
    | (have w := svc_service_word0 (by assumption); exact ⟨w.two, fun _ => w⟩)
    | exact ⟨(word0_update (by assumption)).two.trans (word1_update (by assumption)),
        fun hn => absurd (by assumption) hn⟩

variable {bi : arch.bound.BudgetNext K} {pr : arch.cm4.entry.PendRead A}

/-- The same of the shell around it. -/
theorem svc_shell_words {k k' : K} {hw hw' : A} {tables : T} {s s' : arch.cm4.plan.ArchState}
    {f f' : Words} {number : U8} {hop : U32} {env : E}
    (h : arch.cm4.svc_shell bi pr ti ei k hw tables s f number env
      = ok (hop, k', hw', s', f')) :
    Word01 f f' ∧ (number ≠ arch.cm4.entry.SVC_NOW → Word0 f f') := by
  unfold arch.cm4.svc_shell at h
  peel h
  all_goals exact svc_core_words (by assumption)

/-- **A stack check that passes changes neither the hardware nor the level
records** (the Kernel's state may hold the entry's reading of the time
base). -/
theorem svc_check_shell_none {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {psp exc_return : U32} {env : E}
    (h : arch.cm4.svc_check_shell bi pr ti ei k hw tables s psp exc_return env
      = ok (none, k', hw', s')) : hw' = hw ∧ s' = s := by
  unfold arch.cm4.svc_check_shell at h
  peel h
  all_goals first
    | exact ⟨rfl, rfl⟩
    | (obtain ⟨_, a, b⟩ := svc_check_core_none (by assumption); exact ⟨a, b⟩)

/-- `rsk_svc_rust` (`crates/rsk-entry/src/lib.rs`) and `arch::svc`
(`crates/rsk-kernel/src/arch/cm4/mod.rs`) over the two translated shells:
the stack check on R0 and R1; a plan it gives is the answer and the frame
is not touched; else the service on the frame, with the number `num`
reads for the frame's return address (`svc_number`: a byte of the
caller's code). Written by hand: both functions fetch statics, which
Aeneas does not translate, and have no other statement in the builds that
fly (`arch::svc` has a probe of the HIL's differential tests under the
feature `hw-dt`). -/
def svcRust (bi : arch.bound.BudgetNext K) (pr : arch.cm4.entry.PendRead A)
    (ti : arch.cm4.entry.Tables T) (ei : arch.cm4.ShellEnv E) (num : U32 → Result U8)
    (k : K) (hw : A) (tables : T) (s : arch.cm4.plan.ArchState) (env : E)
    (psp exc_return : U32) (f : Words) :
    Result (U32 × K × A × arch.cm4.plan.ArchState × Words) := do
  let (p, k1, hw1, s1) ← arch.cm4.svc_check_shell bi pr ti ei k hw tables s psp exc_return env
  match p with
  | some plan => ok (plan, k1, hw1, s1, f)
  | none =>
    let r ← Array.index_usize f 6#usize
    let n ← num r
    arch.cm4.svc_shell bi pr ti ei k1 hw1 tables s1 f n env

/-- **What the Rust half writes in the caller's frame**: the first word;
the second only when the number read is the time base's service. -/
theorem svcRust_words {num : U32 → Result U8} {k k' : K} {hw hw' : A} {tables : T}
    {s s' : arch.cm4.plan.ArchState} {env : E} {psp exc_return hop : U32} {f f' : Words}
    (h : svcRust bi pr ti ei num k hw tables s env psp exc_return f
      = ok (hop, k', hw', s', f')) :
    Word01 f f' ∧ (num f.val[6]! ≠ ok arch.cm4.entry.SVC_NOW → Word0 f f') := by
  unfold svcRust at h
  have hi := Array.index_usize_spec f 6#usize (by simp)
  peel h
  · exact ⟨(Word0.refl _).two, fun _ => Word0.refl _⟩
  · rename_i r hr n hn
    obtain ⟨a, b⟩ := svc_shell_words h
    refine ⟨a, fun hne => b fun e => hne ?_⟩
    rw [hr] at hi
    simp only [WP.spec_ok] at hi
    have e6 : f.val[6]! = r := by rw [hi]; simp
    rw [e6, hn, e]

end P18
