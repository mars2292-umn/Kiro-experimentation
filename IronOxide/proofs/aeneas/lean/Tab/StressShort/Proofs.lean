import Tab.StressShort.Tables
open Aeneas Aeneas.Std Result

/-! # The generated table accessors return: `nrf52840_stress_short` (2026-11-20)

`Tab/StressShort/Tables.lean` is the translation of `impl SystemTables for Sys`
of this configuration's system crate, as rustc compiles it. Every accessor
translated returns for every argument: `dma`, `signal`, `endpoint`,
`dispatch_vector`, `intake_vector`, `stack_top` and `stack_bottom` test
their argument against the table's length, and `binding` walks the Tasks.

Not here: `endpoint_storage`, which reads an address through a pointer cast of the
Kernel_Unsafe_Module. This file is generated from one template for every
configuration (the table sizes and the case splits over them differ). -/

namespace rsk_system

theorem dirq_le (j : Nat) (h : j < DISPATCH_IRQ.val.length) : (DISPATCH_IRQ.val[j]).val ≤ 60000 := by
  have hN : j < 7 := by have := DISPATCH_IRQ.property; scalar_tac
  revert h
  unfold DISPATCH_IRQ
  intro h
  obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl : j = 0 ∨ j = 1 ∨ j = 2 ∨ j = 3 ∨ j = 4 ∨ j = 5 ∨ j = 6 := by
    omega
  all_goals simp [Array.make]

theorem iirq_le (j : Nat) (h : j < INTAKE_IRQ.val.length) :
    INTAKE_IRQ.val[j] = 65535#u16 ∨ (INTAKE_IRQ.val[j]).val ≤ 60000 := by
  have hN : j < 7 := by have := INTAKE_IRQ.property; scalar_tac
  revert h
  unfold INTAKE_IRQ
  intro h
  obtain rfl | rfl | rfl | rfl | rfl | rfl | rfl : j = 0 ∨ j = 1 ∨ j = 2 ∨ j = 3 ∨ j = 4 ∨ j = 5 ∨ j = 6 := by
    omega
  all_goals simp [Array.make]

theorem stack_le (j : Nat) (h : j < LAYOUT.partitions.val.length) :
    (LAYOUT.partitions.val[j]).ram.base.val + (LAYOUT.partitions.val[j]).stack_size.val
      ≤ 4294967295 := by
  have hN : j < 3 := by have := LAYOUT.partitions.property; scalar_tac
  revert h
  unfold LAYOUT
  intro h
  obtain rfl | rfl | rfl : j = 0 ∨ j = 1 ∨ j = 2 := by
    omega
  all_goals simp [Array.make]

theorem nt_eq : NT = 7#usize := by unfold NT; rfl
theorem nd_eq : ND = 2#usize := by unfold ND; rfl
theorem nsig_eq : NSIG = 1#usize := by unfold NSIG; rfl

theorem timer_vector_eq : Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR = ok 24#u16 := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.TIMER_VECTOR
  rfl

theorem config_returns : ∃ c, CONFIG = ok c := by
  unfold CONFIG
  simp only [lift, bind_ok]
  exact ⟨_, rfl⟩

/-- `dma` returns for every index. -/
theorem dma_t (i : Usize) : Sys.Insts.Rsk_kernelArchSystemTables.dma i ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.dma
  simp only [nd_eq]
  split
  · step*
  · step*

/-- `signal` returns for every index. -/
theorem signal_t (i : Usize) : Sys.Insts.Rsk_kernelArchSystemTables.signal i ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.signal
  simp only [nsig_eq]
  split
  · step*
  · step*

theorem np_eq : NP = 3#usize := by unfold NP; rfl

/-- `dispatch_vector` returns for every Task identifier (0 for one that is
not a Task's). -/
theorem dispatch_vector_t (t : U8) : Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector
  simp only [nt_eq]
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    have := dirq_le i1.val (by have := DISPATCH_IRQ.property; scalar_tac)
    rw [← hi2] at this
    step*
  · step*

/-- `intake_vector` returns for every Task identifier. -/
theorem intake_vector_t (t : U8) : Sys.Insts.Rsk_kernelArchSystemTables.intake_vector t ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.intake_vector
  simp only [nt_eq]
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    have h := iirq_le i1.val (by have := INTAKE_IRQ.property; scalar_tac)
    rw [← hi2] at h
    split
    · step*
    · rename_i hne
      step as ⟨i3, hi3⟩
      step as ⟨i4, hi4⟩
      have e : i4 = i2 := by subst hi1; subst hi3; rw [hi4, hi2]
      rcases h with h | h
      · exact absurd h hne
      · rw [e]
        step*
  · step*

/-- `stack_top` returns for every Partition identifier. -/
theorem stack_top_t (p : U8) : Sys.Insts.Rsk_kernelArchSystemTables.stack_top p ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.stack_top
  simp only [np_eq]
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    step as ⟨pl, hpl⟩
    have := stack_le i1.val (by have := LAYOUT.partitions.property; scalar_tac)
    rw [← hpl] at this
    step*
  · step*

/-- `stack_bottom` returns for every Partition identifier. -/
theorem stack_bottom_t (p : U8) : Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom p ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom
  simp only [np_eq]
  step as ⟨i, hi⟩
  split
  · step*
  · step*

theorem nep_eq : NEP = 0#usize := by unfold NEP; rfl

/-- `endpoint` returns for every index. Since 2026-12-02 the table constant
is translated with its content (one constant per Endpoint in the
generated source), and nothing is assumed of it. -/
theorem endpoint_t (i : Usize) : Sys.Insts.Rsk_kernelArchSystemTables.endpoint i ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.endpoint
  simp only [nep_eq]
  split
  · rename_i hlt
    have hlen := ENDPOINTS.property
    step*
  · step*

/-- `binding` returns for every exception number. -/
theorem binding_t (n : U16) : Sys.Insts.Rsk_kernelArchSystemTables.binding n ⦃ _ => True ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
  rw [timer_vector_eq]
  simp only [bind_ok]
  split
  · step*
  · unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop
    apply loop.spec_decr_nat (fun (x : Usize) => 7 - x.val) (fun _ => True)
    · intro t _
      unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop.body
      simp only [nt_eq]
      split
      · rename_i hlt
        step as ⟨i, hi⟩
        have hd := dirq_le t.val (by have := DISPATCH_IRQ.property; scalar_tac)
        rw [← hi] at hd
        step as ⟨i1, hi1⟩
        split
        · step*
        · step as ⟨i2, hi2⟩
          have h2 := iirq_le t.val (by have := INTAKE_IRQ.property; scalar_tac)
          rw [← hi2] at h2
          split
          · rename_i hne
            have h2' : i2.val ≤ 60000 := by
              rcases h2 with h | h
              · exact absurd h (by simpa using hne)
              · exact h
            step as ⟨i3, hi3⟩
            split
            · obtain ⟨c, hc⟩ := config_returns
              step as ⟨i4, hi4⟩
              rw [hc]
              simp only [bind_ok]
              step*
            · step*
          · step*
      · step*
    · trivial

/-- **`binding` names a Task of the configuration** when it answers with a
dispatch (2026-12-02): the Task identifier is below the number of Tasks.
This is `hbt` of `property18_window` (`Sched/NvicLate.lean`) for this
configuration's tables; the two meet by name, as the accessors' totality
does. -/
theorem binding_dispatch_lt (n : U16) : Sys.Insts.Rsk_kernelArchSystemTables.binding n
    ⦃ b => ∀ t, b = rsk_kernel.arch.cm4.entry.Binding.Dispatch t → t.val < NT.val ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
  rw [timer_vector_eq]
  simp only [bind_ok]
  split
  · simp
  · unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop
    apply loop.spec_decr_nat (fun (x : Usize) => 7 - x.val) (fun _ => True)
    · intro t _
      unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop.body
      simp only [nt_eq]
      split
      · rename_i hlt
        step as ⟨i, hi⟩
        have hd := dirq_le t.val (by have := DISPATCH_IRQ.property; scalar_tac)
        rw [← hi] at hd
        step as ⟨i1, hi1⟩
        split
        · step*
        · step as ⟨i2, hi2⟩
          have h2 := iirq_le t.val (by have := INTAKE_IRQ.property; scalar_tac)
          rw [← hi2] at h2
          split
          · rename_i hne
            have h2' : i2.val ≤ 60000 := by
              rcases h2 with h | h
              · exact absurd h (by simpa using hne)
              · exact h
            step as ⟨i3, hi3⟩
            split
            · obtain ⟨c, hc⟩ := config_returns
              step as ⟨i4, hi4⟩
              rw [hc]
              simp only [bind_ok]
              step*
            · step*
          · step*
      · step*
    · trivial

/-- **No vector but the time base's is bound to the Kernel** (2026-12-06):
when `binding` answers `Kernel`, the exception number is the timer
vector's. So the entry of a Kernel-bound vector that is not the time base
(`irq_entry_core`'s branch that returns at once) is not reached with this
configuration's tables, and needs no term of the Analyzer. -/
theorem binding_kernel_timer (n : U16) : Sys.Insts.Rsk_kernelArchSystemTables.binding n
    ⦃ b => b = rsk_kernel.arch.cm4.entry.Binding.Kernel → n.val = 24 ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
  rw [timer_vector_eq]
  simp only [bind_ok]
  split
  · rename_i h
    simp only [WP.spec_ok]
    intro _
    rw [h]; rfl
  · unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop
    apply loop.spec_decr_nat (fun (x : Usize) => 7 - x.val) (fun _ => True)
    · intro t _
      unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop.body
      simp only [nt_eq]
      split
      · rename_i hlt
        step as ⟨i, hi⟩
        have hd := dirq_le t.val (by have := DISPATCH_IRQ.property; scalar_tac)
        rw [← hi] at hd
        step as ⟨i1, hi1⟩
        split
        · step*
        · step as ⟨i2, hi2⟩
          have h2 := iirq_le t.val (by have := INTAKE_IRQ.property; scalar_tac)
          rw [← hi2] at h2
          split
          · rename_i hne
            have h2' : i2.val ≤ 60000 := by
              rcases h2 with h | h
              · exact absurd h (by simpa using hne)
              · exact h
            step as ⟨i3, hi3⟩
            split
            · obtain ⟨c, hc⟩ := config_returns
              step as ⟨i4, hi4⟩
              rw [hc]
              simp only [bind_ok]
              step*
            · step*
          · step*
      · step*
    · trivial

/-! ## `TabOk` of this configuration (2026-12-03)

`TabOk` (`Sched/NvicPending.lean`) is a hypothesis of every machine-level
Property 18 theorem. Its three clauses are proven here of the generated
`binding`, `dispatch_vector` and `intake_vector`, with `dispatch_vector`'s
own answer as the vector of a Task. They meet the hypothesis by name, as
the accessors' totality does. -/

/-- What the walk of `binding` has passed: no Task below `t` has `n` as its
dispatch vector or as its intake vector. -/
def Passed (n : U16) (t : Nat) : Prop :=
  ∀ j, (h : j < DISPATCH_IRQ.val.length) → (h' : j < INTAKE_IRQ.val.length) → j < t →
    16 + (DISPATCH_IRQ.val[j]).val ≠ n.val ∧
      (INTAKE_IRQ.val[j] = 65535#u16 ∨ 16 + (INTAKE_IRQ.val[j]).val ≠ n.val)

/-- What `binding` answers. -/
def BindPost (n : U16) (b : rsk_kernel.arch.cm4.entry.Binding) : Prop :=
  (∀ u, b = rsk_kernel.arch.cm4.entry.Binding.Dispatch u → ∃ (h : u.val < DISPATCH_IRQ.val.length),
      16 + (DISPATCH_IRQ.val[u.val]).val = n.val) ∧
  (∀ j, (h : j < DISPATCH_IRQ.val.length) → 16 + (DISPATCH_IRQ.val[j]).val = n.val →
      Passed n j → ∃ u : U8, u.val = j ∧ b = rsk_kernel.arch.cm4.entry.Binding.Dispatch u)

theorem binding_loop_post (n : U16) :
    Sys.Insts.Rsk_kernelArchSystemTables.binding_loop n 0#usize ⦃ b => BindPost n b ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop
  apply loop.spec_decr_nat (fun (x : Usize) => 7 - x.val) (fun x => Passed n x.val)
  · intro t hinv
    unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop.body
    simp only [nt_eq]
    have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
    have hIl : INTAKE_IRQ.val.length = 7 := by have := INTAKE_IRQ.property; scalar_tac
    split
    · rename_i hlt
      have htl : t.val < 7 := by scalar_tac
      step as ⟨i, hi⟩
      have hd := dirq_le t.val (by omega)
      have hi' : i = DISPATCH_IRQ.val[t.val]'(by omega) := by simp_all
      rw [← hi'] at hd
      step as ⟨i1, hi1⟩
      split
      · rename_i heq
        step as ⟨i2, hi2⟩
        refine ⟨?_, ?_⟩
        · intro u hu
          have hv : u.val = t.val := by
            have : u = i2 := by simpa using hu.symm
            rw [this, hi2]; scalar_tac
          refine ⟨by omega, ?_⟩
          simp only [hv]
          rw [← hi', heq]; scalar_tac
        · intro j hj hjn hp
          have : j = t.val := by
            rcases Nat.lt_trichotomy j t.val with h | h | h
            · exact absurd hjn (hinv j hj (by omega) h).1
            · exact h
            · have := (hp t.val (by omega) (by omega) h).1
              rw [← hi'] at this
              exact absurd (by rw [heq]; scalar_tac) this
          exact ⟨i2, by scalar_tac, rfl⟩
      · rename_i hne
        have hnd : 16 + i.val ≠ n.val := by
          intro h; apply hne; scalar_tac
        step as ⟨i2, hi2⟩
        have h2 := iirq_le t.val (by omega)
        have hi2' : i2 = INTAKE_IRQ.val[t.val]'(by omega) := by simp_all
        rw [← hi2'] at h2
        have hstep : ∀ (t1 : Usize), t1.val = t.val + 1 →
            (i2 = 65535#u16 ∨ 16 + i2.val ≠ n.val) → Passed n t1.val := by
          intro t1 ht1 hi j hj hj' hlt'
          rcases Nat.lt_or_ge j t.val with h | h
          · exact hinv j hj hj' h
          · have : j = t.val := by omega
            subst this
            rw [← hi', ← hi2']
            exact ⟨hnd, hi⟩
        split
        · rename_i hne2
          have h2' : i2.val ≤ 60000 := by
            rcases h2 with h | h
            · exact absurd h (by simpa using hne2)
            · exact h
          step as ⟨i3, hi3⟩
          split
          · obtain ⟨c, hc⟩ := config_returns
            step as ⟨i4, hi4⟩
            rw [hc]
            simp only [bind_ok]
            step as ⟨tc, htc⟩
            rename_i heq3
            refine ⟨by simp, ?_⟩
            intro j hj hjn hp
            exfalso
            rcases Nat.lt_trichotomy j t.val with h | h | h
            · exact (hinv j hj (by omega) h).1 hjn
            · subst h; rw [← hi'] at hjn; exact hnd hjn
            · have := (hp t.val (by omega) (by omega) h).2
              rw [← hi2'] at this
              rcases this with h3 | h3
              · exact absurd h3 (by simpa using hne2)
              · apply h3; rw [heq3]; scalar_tac
          · rename_i hne3
            step as ⟨t1, ht1⟩
            exact ⟨hstep t1 (by scalar_tac) (Or.inr (by intro h; apply hne3; scalar_tac)), by scalar_tac⟩
        · rename_i heq2
          step as ⟨t1, ht1⟩
          exact ⟨hstep t1 (by scalar_tac) (Or.inl (by scalar_tac)), by scalar_tac⟩
    · rename_i hge
      simp only [WP.spec_ok]
      refine ⟨by simp, ?_⟩
      intro j hj hjn hp
      exfalso
      exact (hinv j hj (by omega) (by scalar_tac)).1 hjn
  · show Passed n _
    intro j _ _ h; simp at h

theorem spec_ok_ex {α : Type} {m : Result α} {p : α → Prop} (h : WP.spec m p) :
    ∃ v, m = ok v ∧ p v := by
  cases m <;> simp_all

/-- `binding` answers the Kernel for the timer vector and by the walk for
every other exception number. -/
theorem binding_post (n : U16) : Sys.Insts.Rsk_kernelArchSystemTables.binding n
    ⦃ b => (n.val = 24 → b = rsk_kernel.arch.cm4.entry.Binding.Kernel) ∧ (n.val ≠ 24 → BindPost n b) ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
  rw [timer_vector_eq]
  simp only [bind_ok]
  split
  · rename_i h
    simp only [WP.spec_ok]
    exact ⟨fun _ => trivial, fun h' => absurd (by rw [h]; rfl) h'⟩
  · rename_i h
    apply WP.spec_mono (binding_loop_post n)
    intro b hb
    exact ⟨fun h' => absurd (by scalar_tac) h, fun _ => hb⟩

/-- `dispatch_vector` of a Task is 16 more than its line. -/
theorem dispatch_vector_post (t : U8) : Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t
    ⦃ v => ∀ (h : t.val < DISPATCH_IRQ.val.length), v.val = 16 + (DISPATCH_IRQ.val[t.val]).val ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector
  simp only [nt_eq]
  have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    have hv : i1.val = t.val := by scalar_tac
    have hl : i1.val < 7 := by scalar_tac
    have := dirq_le i1.val (by omega)
    have hi2' : i2 = DISPATCH_IRQ.val[i1.val]'(by omega) := by simp_all
    rw [← hi2'] at this
    step as ⟨v, hv'⟩
    simp only [hv] at hi2'
    rw [← hi2']; scalar_tac
  · rename_i hge
    simp only [WP.spec_ok]
    intro h
    exfalso; scalar_tac

/-- **`TabOk.bind_vec` of this configuration** (2026-12-03): an exception
number `binding` gives to the dispatch of Task `t` is the one
`dispatch_vector` gives for `t`. -/
theorem tabok_bind_vec (n : U16) (t : U8)
    (h : Sys.Insts.Rsk_kernelArchSystemTables.binding n = ok (rsk_kernel.arch.cm4.entry.Binding.Dispatch t)) :
    Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t = ok n := by
  have hb := binding_post n
  rw [h] at hb
  simp only [WP.spec_ok] at hb
  have hn : n.val ≠ 24 := fun e => by have := hb.1 e; simp at this
  obtain ⟨hlt, he⟩ := (hb.2 hn).1 t rfl
  obtain ⟨v, hv, hp⟩ := spec_ok_ex (dispatch_vector_post t)
  rw [hv]
  have : v = n := by have := hp hlt; scalar_tac
  rw [this]

/-- **`TabOk.vec_bind` of this configuration**: the vector `dispatch_vector`
gives for a Task of the configuration is bound to that Task's dispatch. -/
theorem tabok_vec_bind (t : U8) (v : U16) (ht : t.val < NT.val)
    (h : Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t = ok v) :
    Sys.Insts.Rsk_kernelArchSystemTables.binding v = ok (rsk_kernel.arch.cm4.entry.Binding.Dispatch t) := by
  have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
  have ht7 : t.val < 7 := by rw [nt_eq] at ht; scalar_tac
  have hd := dispatch_vector_post t
  rw [h] at hd
  simp only [WP.spec_ok] at hd
  have hv := hd (by omega)
  obtain ⟨b, hbe, hb⟩ := spec_ok_ex (binding_post v)
  rw [hbe]
  have hfacts : v.val ≠ 24 ∧ Passed v t.val := by
    unfold Passed
    revert hv
    unfold DISPATCH_IRQ INTAKE_IRQ
    intro hv
    obtain h | h | h | h | h | h | h : t.val = 0 ∨ t.val = 1 ∨ t.val = 2 ∨ t.val = 3 ∨ t.val = 4 ∨ t.val = 5 ∨ t.val = 6 := by
      omega
    all_goals
      simp only [h] at hv ⊢
      simp [Array.make] at hv
      refine ⟨by omega, ?_⟩
      intro j hj hj' hlt
      have hj7 : j = 0 ∨ j = 1 ∨ j = 2 ∨ j = 3 ∨ j = 4 ∨ j = 5 ∨ j = 6 := by omega
      rcases hj7 with rfl | rfl | rfl | rfl | rfl | rfl | rfl <;>
        first | omega | (simp [Array.make]; omega)
  obtain ⟨u, hu, hbu⟩ := (hb.2 hfacts.1).2 t.val (by omega) hv.symm hfacts.2
  have : u = t := by scalar_tac
  rw [hbu, this]

/-- `intake_vector` answers a vector only for a Task with an intake line,
and it is 16 more than that line. -/
theorem intake_vector_post (t : U8) : Sys.Insts.Rsk_kernelArchSystemTables.intake_vector t
    ⦃ r => ∀ v, r = some v → ∃ (h : t.val < INTAKE_IRQ.val.length),
      INTAKE_IRQ.val[t.val] ≠ 65535#u16 ∧ v.val = 16 + (INTAKE_IRQ.val[t.val]).val ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.intake_vector
  simp only [nt_eq]
  have hIl : INTAKE_IRQ.val.length = 7 := by have := INTAKE_IRQ.property; scalar_tac
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    have hv : i1.val = t.val := by scalar_tac
    have hl : i1.val < 7 := by scalar_tac
    step as ⟨i2, hi2⟩
    have h := iirq_le i1.val (by omega)
    have hi2' : i2 = INTAKE_IRQ.val[i1.val]'(by omega) := by simp_all
    rw [← hi2'] at h
    simp only [hv] at hi2'
    split
    · simp
    · rename_i hne
      step as ⟨i3, hi3⟩
      step as ⟨i4, hi4⟩
      have e : i4 = i2 := by subst hi1; subst hi3; rw [hi4, hi2]
      rcases h with h | h
      · exact absurd h hne
      · rw [e]
        step as ⟨i5, hi5⟩
        intro v hv5
        have hv5' : v = i5 := by simpa using hv5.symm
        refine ⟨by omega, ?_, ?_⟩
        · rw [← hi2']; exact hne
        · rw [← hi2', hv5']; scalar_tac
  · simp

/-- **`TabOk.intake_bind` of this configuration**: a Task's intake vector
is bound to no dispatch. -/
theorem tabok_intake_bind (t : U8) (v : U16)
    (h : Sys.Insts.Rsk_kernelArchSystemTables.intake_vector t = ok (some v)) (u : U8) :
    Sys.Insts.Rsk_kernelArchSystemTables.binding v ≠ ok (rsk_kernel.arch.cm4.entry.Binding.Dispatch u) := by
  intro hbv
  have hb := binding_post v
  rw [hbv] at hb
  simp only [WP.spec_ok] at hb
  have hn : v.val ≠ 24 := fun e => by have := hb.1 e; simp at this
  obtain ⟨hu, hue⟩ := (hb.2 hn).1 u rfl
  have hi := intake_vector_post t
  rw [h] at hi
  simp only [WP.spec_ok] at hi
  obtain ⟨ht, hne, hte⟩ := hi v rfl
  have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
  have hIl : INTAKE_IRQ.val.length = 7 := by have := INTAKE_IRQ.property; scalar_tac
  revert hue hte hne
  unfold DISPATCH_IRQ INTAKE_IRQ
  intro hue hte hne
  obtain hu' | hu' | hu' | hu' | hu' | hu' | hu' : u.val = 0 ∨ u.val = 1 ∨ u.val = 2 ∨ u.val = 3 ∨ u.val = 4 ∨ u.val = 5 ∨ u.val = 6 := by
    omega
  all_goals
    simp only [hu'] at hue
    simp [Array.make] at hue
    obtain ht' | ht' | ht' | ht' | ht' | ht' | ht' : t.val = 0 ∨ t.val = 1 ∨ t.val = 2 ∨ t.val = 3 ∨ t.val = 4 ∨ t.val = 5 ∨ t.val = 6 := by
      omega
    all_goals
      simp only [ht'] at hte hne
      simp [Array.make] at hte hne
      try omega

/-- **A dispatch is bound only to one of the board's lines** (2026-12-03):
an exception number `binding` gives to a dispatch lies from 16 up to 16
more than the board's line count. This is `hrange` of `boot_core_en`
(`Sched/BootEnabled.lean`) for this configuration's tables; the two meet
by name. -/
theorem binding_dispatch_range (n : U16) (t : U8)
    (h : Sys.Insts.Rsk_kernelArchSystemTables.binding n = ok (rsk_kernel.arch.cm4.entry.Binding.Dispatch t)) :
    16 ≤ n.val ∧ n.val < 16 + Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT.val := by
  have hb := binding_post n
  rw [h] at hb
  simp only [WP.spec_ok] at hb
  have hn : n.val ≠ 24 := fun e => by have := hb.1 e; simp at this
  obtain ⟨hu, hue⟩ := (hb.2 hn).1 t rfl
  have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
  revert hue
  unfold DISPATCH_IRQ Sys.Insts.Rsk_kernelArchSystemTables.IRQ_COUNT
  intro hue
  obtain hu' | hu' | hu' | hu' | hu' | hu' | hu' : t.val = 0 ∨ t.val = 1 ∨ t.val = 2 ∨ t.val = 3 ∨ t.val = 4 ∨ t.val = 5 ∨ t.val = 6 := by
    omega
  all_goals
    simp only [hu'] at hue
    simp [Array.make] at hue
    simp
    omega

/-- **The dispatch vectors ascend in Task order** (2026-12-03; DD-03, A12):
`hasc` of `vectors_ok_of_boot` (`Sched/LevelsVectors.lean`) for this
configuration's tables; the two meet by name. -/
theorem dispatch_vector_ascending (t u : U8) (a b : U16) (htu : t.val < u.val)
    (hu : u.val < NT.val)
    (ha : Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector t = ok a)
    (hb : Sys.Insts.Rsk_kernelArchSystemTables.dispatch_vector u = ok b) : a.val < b.val := by
  have hDl : DISPATCH_IRQ.val.length = 7 := by have := DISPATCH_IRQ.property; scalar_tac
  have hu7 : u.val < 7 := by rw [nt_eq] at hu; scalar_tac
  have h1 := dispatch_vector_post t
  rw [ha] at h1
  simp only [WP.spec_ok] at h1
  have h1 := h1 (by omega)
  have h2 := dispatch_vector_post u
  rw [hb] at h2
  simp only [WP.spec_ok] at h2
  have h2 := h2 (by omega)
  revert h1 h2
  unfold DISPATCH_IRQ
  intro h1 h2
  obtain hu' | hu' | hu' | hu' | hu' | hu' | hu' : u.val = 0 ∨ u.val = 1 ∨ u.val = 2 ∨ u.val = 3 ∨ u.val = 4 ∨ u.val = 5 ∨ u.val = 6 := by
    omega
  all_goals
    simp only [hu'] at h2
    simp [Array.make] at h2
    obtain ht' | ht' | ht' | ht' | ht' | ht' | ht' : t.val = 0 ∨ t.val = 1 ∨ t.val = 2 ∨ t.val = 3 ∨ t.val = 4 ∨ t.val = 5 ∨ t.val = 6 := by
      omega
    all_goals
      simp only [ht'] at h1
      simp [Array.make] at h1
      omega
/-! ## The Partition an intake is charged to (R10.7, 2026-12-03) -/

/-- **An intake binding names the Partition of its Task's own entry of
`CONFIG`**: the Partition `irq_entry_core` hands `Kernel::intake` as the
source's (R10.7) is the Partition of the Task the source releases. -/
theorem binding_intake_partition (n : U16) : Sys.Insts.Rsk_kernelArchSystemTables.binding n
    ⦃ b => ∀ t p, b = rsk_kernel.arch.cm4.entry.Binding.Intake t p →
      ∃ c, CONFIG = ok c ∧ ∃ (h : t.val < c.tasks.val.length),
        p = (c.tasks.val[t.val]).partition ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.binding
  rw [timer_vector_eq]
  simp only [bind_ok]
  split
  · simp
  · unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop
    apply loop.spec_decr_nat (fun (x : Usize) => 7 - x.val) (fun _ => True)
    · intro t _
      unfold Sys.Insts.Rsk_kernelArchSystemTables.binding_loop.body
      simp only [nt_eq]
      split
      · rename_i hlt
        have htl : t.val < 7 := by scalar_tac
        step as ⟨i, hi⟩
        have hd := dirq_le t.val (by have := DISPATCH_IRQ.property; scalar_tac)
        rw [← hi] at hd
        step as ⟨i1, hi1⟩
        split
        · step as ⟨i2, hi2⟩
          simp
        · step as ⟨i2, hi2⟩
          have h2 := iirq_le t.val (by have := INTAKE_IRQ.property; scalar_tac)
          rw [← hi2] at h2
          split
          · rename_i hne
            have h2' : i2.val ≤ 60000 := by
              rcases h2 with h | h
              · exact absurd h (by simpa using hne)
              · exact h
            step as ⟨i3, hi3⟩
            split
            · obtain ⟨c, hc⟩ := config_returns
              step as ⟨i4, hi4⟩
              rw [hc]
              simp only [bind_ok]
              step as ⟨tc, htc⟩
              intro u p hup
              have hlen : c.tasks.val.length = 7 := c.tasks.property
              have e := rsk_kernel.arch.cm4.entry.Binding.Intake.inj hup
              have hu : u.val = t.val := by
                rw [← e.1, hi4]; exact UScalar.cast_val_mod_pow_of_inBounds_eq .U8 t (by scalar_tac)
              refine ⟨by rw [hu, hlen]; exact htl, ?_⟩
              rw [← e.2]
              simp only [hu]
              simp_all
            · step*
          · step*
      · simp
    · trivial

/-- `stack_bottom` of a Partition is the base of its RAM interval in the
generated `LAYOUT`, and 0 for an identifier that names none (2026-12-06;
the premise of `P18.StackTab`, `Sched/SvcFrameApart.lean`). -/
theorem stack_bottom_spec (p : U8) : Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom p
    ⦃ b => (p.val < NP.val → ∃ pl, LAYOUT.partitions.val[p.val]? = some pl ∧ b = pl.ram.base) ∧
      (¬ p.val < NP.val → b = 0#u32) ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom
  simp only [np_eq]
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    have hp : p.val < NP.val := by rw [np_eq]; scalar_tac
    have e : p.val = i1.val := by scalar_tac
    step as ⟨pl, hpl⟩
    refine ⟨fun _ => ⟨pl, by rw [hpl, e]; exact List.getElem?_eq_getElem _, rfl⟩, fun h => absurd (by have := hp; rw [np_eq] at this; exact this) h⟩
  · rename_i hge
    simp only [WP.spec_ok]
    exact ⟨fun h => absurd h (by scalar_tac), fun _ => trivial⟩

/-- `stack_top` of a Partition is `stack_size` bytes above the base of its
RAM interval in the generated `LAYOUT`, and 0 for an identifier that names
none. -/
theorem stack_top_spec (p : U8) : Sys.Insts.Rsk_kernelArchSystemTables.stack_top p
    ⦃ t => (p.val < NP.val → ∃ pl, LAYOUT.partitions.val[p.val]? = some pl ∧
        t.val = pl.ram.base.val + pl.stack_size.val) ∧
      (¬ p.val < NP.val → t = 0#u32) ⦄ := by
  unfold Sys.Insts.Rsk_kernelArchSystemTables.stack_top
  simp only [np_eq]
  step as ⟨i, hi⟩
  split
  · rename_i hlt
    step as ⟨i1, hi1⟩
    have hlen : i1.val < LAYOUT.partitions.val.length := by
      have := LAYOUT.partitions.property; scalar_tac
    have hp : p.val < NP.val := by rw [np_eq]; scalar_tac
    have e : p.val = i1.val := by scalar_tac
    step as ⟨pl, hpl⟩
    have := stack_le i1.val hlen
    rw [← hpl] at this
    step as ⟨t, ht⟩
    refine ⟨fun _ => ⟨pl, by rw [hpl, e]; exact List.getElem?_eq_getElem _, ht⟩, fun h => absurd (by have := hp; rw [np_eq] at this; exact this) h⟩
  · rename_i hge
    simp only [WP.spec_ok]
    exact ⟨fun h => absurd h (by scalar_tac), fun _ => trivial⟩

/-- **The stack region the generated accessors give a Partition is the
bottom of its RAM interval**: for ends that can hold a frame (a top of 32
or more) the identifier names a Partition, the lower end is the base of
its RAM interval in `LAYOUT` and the upper end `stack_size` bytes above. -/
theorem stack_region (p : U8) (b t : U32)
    (hb : Sys.Insts.Rsk_kernelArchSystemTables.stack_bottom p = ok b)
    (ht : Sys.Insts.Rsk_kernelArchSystemTables.stack_top p = ok t) (h32 : 32 ≤ t.val) :
    p.val < NP.val ∧ ∃ pl, LAYOUT.partitions.val[p.val]? = some pl ∧
      b.val = pl.ram.base.val ∧ t.val = pl.ram.base.val + pl.stack_size.val := by
  have sb := stack_bottom_spec p
  have st := stack_top_spec p
  rw [hb] at sb
  rw [ht] at st
  simp only [WP.spec_ok] at sb st
  by_cases hp : p.val < NP.val
  · obtain ⟨pl, h1, e1⟩ := sb.1 hp
    obtain ⟨pl', h2, e2⟩ := st.1 hp
    have : pl' = pl := Option.some.inj (h2.symm.trans h1)
    subst this
    exact ⟨hp, pl', h1, by rw [e1], e2⟩
  · have := st.2 hp
    subst this
    simp at h32

end rsk_system
