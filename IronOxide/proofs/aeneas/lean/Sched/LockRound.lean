import Sched.FollowsFinding
open Aeneas Aeneas.Std Result

/-! # A granted lock and its unlock are a round the Kernel repeats (2026-12-11)

`Sched/FollowsFinding.lean` shows that no invariant has the structure
`FollowsNone` at a state from whose Kernel state a lock is granted and its
unlock *returns that Kernel state*. That last hypothesis, and the second
round of `follows_hw_unsat`, were supposed. This file derives them from
the extracted `Sched::lock`, `Sched::unlock`, `Kernel::svc_lock` and
`Kernel::svc_unlock`, for any configuration:

- `lock_stale`: `Sched::lock` does not read the lock stack at or above its
  length.
- `lock_again`: after a granted lock and its granted unlock, from a
  scheduler state whose System_Ceiling is that of its lock stack, the
  same lock is granted again with the same result.
- `svc_lock_granted`, `svc_unlock_granted`: a granted call changes the
  scheduler state only. `svc_lock_again`: the two Kernel states after the
  first lock and after the first unlock are a round.
- `follows_none_unsat_round`: the finding with one granted lock and one
  granted unlock. `follows_hw_unsat_round`: from the boot state, with one
  round; the System_Ceiling fact is `Wf.ceil_is` of the run, the fact on
  held Releases is that of the boot state.

What is still supposed, in `follows_hw_unsat_round`: that the Kernel
starts, dispatches a Task, grants it a lock and grants the unlock, with
`Sched::select` returning no Task where the Job runs. These are results
of the Kernel's functions on a configuration; none is evaluated on a
generated configuration here. No `sorry`.

Since 2026-12-11 (evening) the `Follows*` structures take a relation `G`
of the transitions asked of the run (`Sched/EntryRun.lean`). The
statements of this file are of the structures with every transition in
`G` (`fun _ _ => True`), which is what they were when this was written;
with a smaller relation the structures have witnesses
(`Sched/FollowsWitness.lean`). -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

theorem index_set_ne {α} {n : Usize} (v : Array α n) (i e : Usize) (x : α) (h : e.val ≠ i.val) :
    (v.set i x).index_usize e = v.index_usize e := by
  unfold Array.index_usize
  simp only [Array.getElem?_Usize_eq, Array.set_val_eq]
  rw [List.getElem?_set_ne (by omega)]

theorem lock_body_set (a : Array U8 NL) (i : Usize) (r x : U8) (e : Usize) (re : Bool) :
    logic.sched.Sched.lock_loop.body (a.set i x) i r e re
      = logic.sched.Sched.lock_loop.body a i r e re := by
  unfold logic.sched.Sched.lock_loop.body
  split
  · rename_i h
    rw [index_set_ne a i e x (by scalar_tac)]
  · rfl

theorem lock_loop_set (a : Array U8 NL) (i : Usize) (r x : U8) (e : Usize) (re : Bool) :
    logic.sched.Sched.lock_loop (a.set i x) i r e re = logic.sched.Sched.lock_loop a i r e re := by
  unfold logic.sched.Sched.lock_loop
  congr 1
  funext p
  exact lock_body_set a i r x p.1 p.2

theorem set_set {α} {n : Usize} (v : Array α n) (i : Usize) (x y : α) :
    (v.set i x).set i y = v.set i y := by
  have h : ((v.set i x).set i y).val = (v.set i y).val := by
    simp only [Array.set_val_eq, List.set_set]
  exact (Aeneas.Std.Array.eq_iff _ _).mpr h

theorem index_mut_set {α} {n : Usize} (v : Array α n) (i : Usize) (x : α) (hi : i.val < n.val) :
    (v.set i x).index_mut_usize i = ok (x, v.set i) := by
  have e : (v.set i x).set i = v.set i := funext fun y => set_set v i x y
  have h0 : (v.set i x).index_mut_usize i = ok (x, (v.set i x).set i) := by
    unfold Array.index_mut_usize Array.index_usize
    simp only [Array.getElem?_Usize_eq, Array.set_val_eq]
    have hl := v.property
    rw [List.getElem?_set_self (by omega)]
    simp
  rw [h0, e]

theorem isceil_unique {cfg : logic.Config NT NR NP} {s s' : logic.sched.Sched NT NR NL}
    {n c c' : Nat} (hl : ∀ p, p < n → lres s' p = lres s p)
    (h : IsCeil cfg s n c) (h' : IsCeil cfg s' n c') : c = c' := by
  obtain ⟨a1, a2⟩ := h
  obtain ⟨b1, b2⟩ := h'
  have le1 : c ≤ c' := by
    rcases a2 with e | ⟨p, hp, e⟩
    · omega
    · have := b1 p hp
      rw [hl p hp] at this
      omega
  have le2 : c' ≤ c := by
    rcases b2 with e | ⟨p, hp, e⟩
    · omega
    · have := a1 p hp
      rw [hl p hp] at e
      omega
  omega

/-- `Sched::lock` does not read the lock stack at or above its length: with
the entry at the length already holding what the lock writes there, it
grants the same and returns the same scheduler state. -/
theorem lock_stale {cfg : logic.Config NT NR NP} {s0 sa : logic.sched.Sched NT NR NL} {r : U8}
    (h : logic.sched.Sched.lock s0 cfg r = ok (true, sa)) :
    ∃ d, s0.depth - 1#usize = ok d ∧ logic.sched.Sched.lock
      { s0 with lock_res := s0.lock_res.set s0.lock_len r,
                lock_depth := s0.lock_depth.set s0.lock_len d } cfg r = ok (true, sa) := by
  simp only [logic.sched.Sched.lock, lift, bind_ok, bind_eq_ok] at h ⊢
  obtain ⟨d, hd, t, ht, a, ha, b, hb, h⟩ := h
  refine ⟨d, hd, d, hd, t, ht, a, ha, b, hb, ?_⟩
  rw [lock_loop_set]
  cases b
  · simp at h
  · simp only [ite_true, bind_eq_ok] at h ⊢
    obtain ⟨re, hr, h⟩ := h
    refine ⟨re, hr, ?_⟩
    cases re
    · simp only [Bool.false_eq_true, ite_false] at h ⊢
      by_cases hn : s0.lock_len ≥ NL
      · simp [hn] at h
      · simp only [hn, ite_false, bind_eq_ok] at h ⊢
        have hlt : s0.lock_len.val < NL.val := by scalar_tac
        obtain ⟨rc, hrc, ⟨x1, b1⟩, h1, h⟩ := h
        erw [bind_eq_ok] at h
        obtain ⟨⟨x2, b2⟩, h2, h⟩ := h
        obtain ⟨-, rfl⟩ := index_mut_ok h1
        obtain ⟨-, rfl⟩ := index_mut_ok h2
        refine ⟨rc, hrc, _, index_mut_set _ _ _ hlt, ?_⟩
        erw [bind_eq_ok]
        refine ⟨_, index_mut_set _ _ _ hlt, ?_⟩
        exact h
    · simp at h

/-- **A granted lock and its unlock leave a state from which the same lock
is granted again, with the same result.** From a scheduler state whose
System_Ceiling is that of its lock stack: the unlock restores the length
and the ceiling, and leaves the popped entry in the arrays; the second
lock writes the same entry. From the extracted `Sched::lock` and
`Sched::unlock`, for any configuration. -/
theorem lock_again {cfg : logic.Config NT NR NP} {s0 sa sb : logic.sched.Sched NT NR NL} {r : U8}
    (hc : IsCeil cfg s0 s0.lock_len.val s0.ceiling.val)
    (hl : logic.sched.Sched.lock s0 cfg r = ok (true, sa))
    (hu : logic.sched.Sched.unlock sa cfg r = ok (true, sb)) :
    logic.sched.Sched.lock sb cfg r = ok (true, sa) ∧
    sb.release = s0.release ∧ sb.job = s0.job ∧ sb.stack = s0.stack ∧ sb.depth = s0.depth ∧
    sb.ceiling = s0.ceiling ∧ sb.lock_len = s0.lock_len := by
  obtain ⟨d, hd, hst⟩ := lock_stale hl
  obtain ⟨_, _, hlt, hn1, hlr, _, _⟩ := lock_views hl
  obtain ⟨_, _, _, _, n, c, hn, hcn, rfl⟩ := unlock_ok hu
  obtain ⟨_, _, n1, d1, c1, _, hd1, _, rfl⟩ := lock_ok hl
  dsimp only at hn hcn hn1 ⊢
  have en : n = s0.lock_len := UScalar.eq_of_val_eq (by omega)
  subst en
  have ed : d1 = d := by
    have := (usize_sub_ok hd).2
    have h1 : (1#usize).val = 1 := rfl
    rw [h1] at this
    exact UScalar.eq_of_val_eq (by omega)
  subst ed
  have ec : c = s0.ceiling := by
    apply UScalar.eq_of_val_eq
    refine (isceil_unique (fun p hp => ?_) hc hcn).symm
    have := hlr p
    have hne : ¬ p = s0.lock_len.val := by omega
    simp only [hne, ↓reduceIte] at this
    exact this
  subst ec
  exact ⟨hst, rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- A granted `svc_lock` is `Sched::lock` on the scheduler state and
changes nothing else, and conversely. -/
theorem svc_lock_granted {cfg : logic.Config NT NR NP}
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8} :
    logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1) ↔
    ∃ s, logic.sched.Sched.lock k.sched cfg r = ok (true, s) ∧ k1 = { k with sched := s } := by
  constructor
  · intro hl
    have he := svc_lock_eff hl
    simp only [logic.kernel.Kernel.svc_lock, bind_eq_ok] at hl
    obtain ⟨⟨b, s⟩, hs, h⟩ := hl
    cases (Prod.mk.inj (ok_inj (hs.symm.trans he))).1
    simp at h
    exact ⟨s, hs, h.symm⟩
  · rintro ⟨s, hs, rfl⟩
    simp [logic.kernel.Kernel.svc_lock, hs]

/-- The same for `svc_unlock`. -/
theorem svc_unlock_granted {cfg : logic.Config NT NR NP}
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8} :
    logic.kernel.Kernel.svc_unlock k cfg r = ok (true, k1) ↔
    ∃ s, logic.sched.Sched.unlock k.sched cfg r = ok (true, s) ∧ k1 = { k with sched := s } := by
  constructor
  · intro hl
    have he := svc_unlock_eff hl
    simp only [logic.kernel.Kernel.svc_unlock, bind_eq_ok] at hl
    obtain ⟨⟨b, s⟩, hs, h⟩ := hl
    cases (Prod.mk.inj (ok_inj (hs.symm.trans he))).1
    simp at h
    exact ⟨s, hs, h.symm⟩
  · rintro ⟨s, hs, rfl⟩
    simp [logic.kernel.Kernel.svc_unlock, hs]

/-- **The Kernel's calls.** After a granted `svc_lock` and its granted
`svc_unlock`, the same `svc_lock` is granted again and returns the Kernel
state the first returned, and the `svc_unlock` of that state returns the
state between: the two Kernel states are a round the Kernel repeats. -/
theorem svc_lock_again {cfg : logic.Config NT NR NP}
    {k k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8}
    (hc : IsCeil cfg k.sched k.sched.lock_len.val k.sched.ceiling.val)
    (hl : logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1))
    (hu : logic.kernel.Kernel.svc_unlock k1 cfg r = ok (true, k2)) :
    logic.kernel.Kernel.svc_lock k2 cfg r = ok (true, k1) ∧
    k2.sched.release = k.sched.release ∧ k2.sched.job = k.sched.job ∧
    k2.sched.stack = k.sched.stack ∧ k2.sched.depth = k.sched.depth ∧
    k2.sched.ceiling = k.sched.ceiling ∧ k2.timing = k.timing := by
  obtain ⟨sa, hl', rfl⟩ := svc_lock_granted.mp hl
  obtain ⟨sb, hu', rfl⟩ := svc_unlock_granted.mp hu
  obtain ⟨h2, e1, e2, e3, e4, e5, _⟩ := lock_again hc hl' hu'
  exact ⟨svc_lock_granted.mpr ⟨sa, h2, rfl⟩, e1, e2, e3, e4, e5, rfl⟩

/-! ## The finding without the repeated round as a hypothesis -/

/-- **No invariant with `FollowsNone` holds of a state from whose Kernel
state a lock is granted and its unlock is granted.** `follows_none_unsat`
without its hypothesis that the unlock returns the Kernel state before the
lock: the Kernel state after the unlock is one the same lock and unlock
return to (`svc_lock_again`). The scheduler state's System_Ceiling is that
of its lock stack (`hceil`; every state of the run has it, `Wf.ceil_is`). -/
theorem follows_none_unsat_round {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : AllSporadic cfg) (F : FollowsNone I (fun _ _ => True) cfg P)
    {k k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8}
    (hheld : ∀ u, u < NT.val → HeldOk cfg k u)
    (hceil : IsCeil cfg k.sched k.sched.lock_len.val k.sched.ceiling.val)
    (hsel : logic.sched.Sched.select k.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1))
    (hsel1 : logic.sched.Sched.select k1.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock k1 cfg r = ok (true, k2))
    (x : KSt NT NR NP NL NS NE) (hI : I x) (hk : x.k = k) : False := by
  subst hk
  obtain ⟨y1, p1, e1, I1⟩ := F.lock x r true k1 hI trivial hsel hlock
  obtain ⟨hy1, _, _⟩ := ksteps_fall (P := P) hcfg p1 hheld
  obtain ⟨y2, p2, e2, I2⟩ := F.unlock y1 r true k2 I1 trivial (by rw [e1]; exact hsel1)
    (by rw [e1]; exact hunlock)
  obtain ⟨hy2, _, _⟩ := ksteps_fall (P := P) hcfg p2 hy1
  obtain ⟨h2, r1, r2, r3, r4, r5, _⟩ := svc_lock_again hceil hlock hunlock
  have hsel2 : logic.sched.Sched.select k2.sched cfg = ok none :=
    select_raised r1 r2 r3 r4 (by rw [r5]) hsel
  exact follows_none_unsat hcfg F (fun u hu => by have := hy2 u hu; rw [e2] at this; exact this)
    hsel2 h2 hsel1 hunlock y2 I2 e2

/-- **From the start of an execution, with one round.** With `FollowsHw`
and an invariant that holds of the boot state of the run: if the Kernel
starts, dispatches a Task, grants it a lock and grants the unlock (each a
result of the Kernel's own function, `Sched::select` returning no Task
where the Job runs), there is a contradiction. `follows_hw_unsat` without
its second round and without its hypothesis on held Releases: both are
derived, the second round from the extracted `Sched::lock` and
`Sched::unlock`, the other from the boot state. -/
theorem follows_hw_unsat_round {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) (hcfg : AllSporadic cfg) (F : FollowsHw I (fun _ _ => True) cfg P)
    {k0 ka kb kc kd : logic.kernel.Kernel NT NR NP NL NS NE} {t r : U8} {pc : U32}
    (h0 : logic.sched.Sched.new NL cfg = ok k0.sched)
    (hI : I (KSt.boot k0))
    (hns : k0.started = false)
    (hstart : logic.kernel.Kernel.start k0 cfg = ok ka)
    (hst : ka.started = true)
    (hsela : logic.sched.Sched.select ka.sched cfg = ok (some t))
    (hdisp : logic.kernel.Kernel.dispatch ka cfg t pc = ok kb)
    (hselb : logic.sched.Sched.select kb.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock kb cfg r = ok (true, kc))
    (hselc : logic.sched.Sched.select kc.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock kc cfg r = ok (true, kd)) : False := by
  have hb : KReach cfg P (KSt.boot k0) := KReach.boot k0 h0
  have hh0 : ∀ u, u < NT.val → HeldOk cfg (KSt.boot k0).k u := fun u hu h2 => by
    have := (new_views h0).1 u hu
    simp only [KSt.boot] at h2
    omega
  obtain ⟨xa, sa, ea, Ia⟩ := F.start (KSt.boot k0) ka hI trivial hns hstart
  obtain ⟨ha, _, _⟩ := ksteps_fall (P := P) hcfg sa hh0
  obtain ⟨xb, sb, eb, Ib⟩ := F.dispatch xa t pc kb Ia trivial (by rw [ea]; exact hst)
    (by rw [ea]; exact hsela) (by rw [ea]; exact hdisp)
  obtain ⟨hhb, _, _⟩ := ksteps_fall (P := P) hcfg sb ha
  have w := reach_wf (ksim hNT (sb.reach (sa.reach hb)))
  have hceil := w.ceil_is
  dsimp only [KSt.st] at hceil
  rw [eb] at hceil
  exact follows_none_unsat_round hcfg F.toFollowsNone
    (fun u hu => by have := hhb u hu; rw [eb] at this; exact this)
    hceil hselb hlock hselc hunlock xb Ib eb

end P18
