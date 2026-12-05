import Sched.Model
open Aeneas Aeneas.Std Result ControlFlow

/-! # `enter_safe_state`'s loop, over the scheduler state (2026-12-04, night)

Since 2026-12-04 `Kernel::enter_safe_state` clears the Releases before it
sets the mark, and the translation's loop takes the whole Kernel where it
took the scheduler state. The loop changes the scheduler state alone. This
file says so once: `safe_loop` is the loop over the scheduler state (the
text of the translation before that date), when the translated loop returns it
is that loop's result with the Kernel's other fields kept
(`enter_safe_state_loop_ok`), and when `enter_safe_state` returns so does
the function over `safe_loop` with the same result (`enter_safe_state_old`),
which is the form the proofs about it read. Handwritten; no `sorry`. -/

namespace rsk_kernel

/-- The loop's body over the scheduler state. -/
def rsk_logic.logic.kernel.Kernel.safe_loop.body
  {NT : Std.Usize} {NR : Std.Usize} {NP : Std.Usize} {NL : Std.Usize}
  (cfg : rsk_logic.logic.Config NT NR NP)
  (s : rsk_logic.logic.sched.Sched NT NR NL) (t : Std.Usize) :
  Result (ControlFlow ((rsk_logic.logic.sched.Sched NT NR NL) × Std.Usize)
    (rsk_logic.logic.sched.Sched NT NR NL))
  := do
  if t < NT
  then
    let i ← lift (UScalar.cast .U8 t)
    let s1 ← rsk_logic.logic.sched.Sched.clear_release s cfg i
    let t1 ← t + 1#usize
    ok (cont (s1, t1))
  else ok (done s)

/-- The loop over the scheduler state. -/
def rsk_logic.logic.kernel.Kernel.safe_loop
  {NT : Std.Usize} {NR : Std.Usize} {NP : Std.Usize} {NL : Std.Usize}
  (s : rsk_logic.logic.sched.Sched NT NR NL)
  (cfg : rsk_logic.logic.Config NT NR NP) (t : Std.Usize) :
  Result (rsk_logic.logic.sched.Sched NT NR NL)
  := do
  loop
    (fun (s1, t1) => rsk_logic.logic.kernel.Kernel.safe_loop.body cfg s1 t1)
    (s, t)

end rsk_kernel

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

/-- When the translated loop returns, the loop over the scheduler state
returns, and the Kernel returned is the one given with that scheduler
state. -/
theorem enter_safe_state_loop_ok
    {NT NR NP NL NS NE : Std.Usize} {cfg : logic.Config NT NR NP} :
    ∀ (n : Nat) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (t : Std.Usize),
      NT.val - t.val = n →
      logic.kernel.Kernel.enter_safe_state_loop k cfg t = ok k' →
      ∃ s, logic.kernel.Kernel.safe_loop k.sched cfg t = ok s ∧ k' = { k with sched := s } := by
  intro n
  induction n with
  | zero =>
    intro k k' t hn h
    unfold logic.kernel.Kernel.enter_safe_state_loop loop at h
    simp only [logic.kernel.Kernel.enter_safe_state_loop.body] at h
    have hlt : ¬ t < NT := by scalar_tac
    simp only [hlt, ite_false, bind_ok] at h
    have h : k = k' := by simpa using h
    subst h
    refine ⟨k.sched, ?_, rfl⟩
    unfold logic.kernel.Kernel.safe_loop
    rw [loop]
    simp only [logic.kernel.Kernel.safe_loop.body, hlt, ite_false, bind_ok]
  | succ n ih =>
    intro k k' t hn h
    unfold logic.kernel.Kernel.enter_safe_state_loop loop at h
    simp only [logic.kernel.Kernel.enter_safe_state_loop.body] at h
    have hlt : t < NT := by scalar_tac
    simp only [hlt, ite_true, lift, bind_ok, bind_eq_ok] at h
    obtain ⟨cf, ⟨s1, hs1, t1, ht1, hcf⟩, hloop⟩ := h
    have hcf : ControlFlow.cont ({ k with sched := s1 }, t1) = cf := by simpa using hcf
    subst hcf
    have ht1v : t1.val = t.val + 1 := by
      have := UScalar.add_equiv t 1#usize
      simp_all
    have hrec : logic.kernel.Kernel.enter_safe_state_loop { k with sched := s1 } cfg t1 = ok k' := by
      unfold logic.kernel.Kernel.enter_safe_state_loop
      simp only [logic.kernel.Kernel.enter_safe_state_loop.body, lift, bind_ok]
      exact hloop
    obtain ⟨s, hs, he⟩ := ih _ k' t1 (by omega) hrec
    refine ⟨s, ?_, he⟩
    unfold logic.kernel.Kernel.safe_loop at hs ⊢
    rw [loop]
    simp only [logic.kernel.Kernel.safe_loop.body, hlt, ite_true, lift, bind_ok, hs1, ht1]
    simp only [logic.kernel.Kernel.safe_loop.body, lift, bind_ok] at hs
    exact hs

/-- **`enter_safe_state` over the scheduler state's loop**: when the
translated function returns, so does the form the translation had before
2026-12-04, with the same result. The proofs about `enter_safe_state` read
this form. -/
theorem enter_safe_state_old
    {NT NR NP NL NS NE : Std.Usize} {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.enter_safe_state k cfg = ok k') :
    (do
      let self1 ←
        if k.safe_state
        then ok k
        else
          logic.kernel.Kernel.push_event k cfg
            logic.log.EV_SAFE_STATE 255#u8 255#u8 0#u64 0#u32
      let s ← logic.kernel.Kernel.safe_loop self1.sched cfg 0#usize
      ok ({ self1 with sched := s, safe_state := true } :
        logic.kernel.Kernel NT NR NP NL NS NE)) = ok k' := by
  unfold logic.kernel.Kernel.enter_safe_state at h
  simp only [bind_eq_ok] at h
  obtain ⟨self1, h1, self2, h2, h3⟩ := h
  obtain ⟨s, hs, rfl⟩ := enter_safe_state_loop_ok _ self1 self2 0#usize rfl h2
  simp only [h1, bind_ok, hs]
  exact h3

end P18
