import Sched.ChargeHand
open Aeneas Aeneas.Std Result

/-! # The charged stretches of a run (2026-12-06)

The audit's low finding 22, the run-level half. Over a run the Kernel
takes readings of the cycle counter at two kinds of place: a charge point
(`charge_point`: the count since the reading before is charged, and the
reading becomes the start of the next stretch) and a restart (`start_core`
and the unwind's `epilogue_core`: the reading becomes the start of the
next stretch and nothing is charged; the cycles before it were the
Kernel's own). A run's readings, in order, are its marks.

- `charges`: what the marks charge, computed as the Kernel computes it, in
  the counter's 32 bits from the reading before.
- `stretches`: the stretches of true time the charges stand for: from the
  mark before to each charging mark.
- `charges_exact`: when no two consecutive marks are 2^32 cycles or more
  apart, each charge is the length of its stretch.
- `stretches_apart`: the stretches lie in order and share no cycle: each
  ends no later than the next begins.
- `stretches_fill`: the stretches and the restarts' gaps together are the
  whole of the run's time, so no cycle before a charging mark and after
  the mark before it is left out.
- `charge_point_exact`: the Kernel's function is one step of `charges`:
  with the charge point before at true count `tl` and a reading at `tc`
  less than 2^32 later, `charge_point` returns `tc - tl` and leaves `tc`.

Assumed, as hypotheses: the marks are the true counts of the readings
(`Spaced`: in order, less than 2^32 apart). That fewer than 2^32 cycles
pass between two marks holds while a timer entry runs within 66.8 s of the
housekeeping period (Verus, `lemma_housekeeping_within_the_cycle_counter`);
that it does is the rig's evidence. That the marks of a run of the Kernel
are exactly its charge points and restarts is `Sched/ChargeMarks.lean`
(2026-12-15). Verus states
of each entry core whether it keeps `last_switch` (a frame clause of every
core but the three that call `charge_point`, `start_core` and
`epilogue_core`); `Sched/ChargeHand.lean` states what the three hand on.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

/-- A reading of the cycle counter in a run: the true count of cycles
since reset at which it was taken, and whether the place charges the count
since the reading before (a charge point) or only restarts the stretch. -/
structure Mark where
  time : Nat
  charge : Bool

/-- The counter's reading at true count `t`: its low 32 bits. -/
def reading (t : Nat) : BitVec 32 := BitVec.ofNat 32 t

/-- What the marks charge, from the reading at `last`: at a charging mark,
the reading less the reading before, in 32 bits. -/
def charges : Nat → List Mark → List Nat
  | _, [] => []
  | last, m :: ms =>
    (if m.charge then [(reading m.time - reading last).toNat] else []) ++ charges m.time ms

/-- The stretches of true time the charges stand for. -/
def stretches : Nat → List Mark → List (Nat × Nat)
  | _, [] => []
  | last, m :: ms => (if m.charge then [(last, m.time)] else []) ++ stretches m.time ms

/-- The gaps before the marks that only restart: the Kernel's own time. -/
def gaps : Nat → List Mark → List (Nat × Nat)
  | _, [] => []
  | last, m :: ms => (if m.charge then [] else [(last, m.time)]) ++ gaps m.time ms

/-- The marks are in order from `last` and less than 2^32 cycles apart. -/
def Spaced : Nat → List Mark → Prop
  | _, [] => True
  | last, m :: ms => last ≤ m.time ∧ m.time - last < 2 ^ 32 ∧ Spaced m.time ms

/-- The last mark's count (`last` when there is none). -/
def endOf : Nat → List Mark → Nat
  | last, [] => last
  | _, m :: ms => endOf m.time ms

theorem reading_sub {a b : Nat} (hab : a ≤ b) (hlt : b - a < 2 ^ 32) :
    (reading b - reading a).toNat = b - a := by
  unfold reading
  rw [BitVec.toNat_sub, BitVec.toNat_ofNat, BitVec.toNat_ofNat]
  omega

/-- **Each charge is the length of its stretch.** -/
theorem charges_exact : ∀ (ms : List Mark) (last : Nat), Spaced last ms →
    charges last ms = (stretches last ms).map (fun p => p.2 - p.1)
  | [], _, _ => rfl
  | m :: ms, last, h => by
    obtain ⟨h1, h2, h3⟩ := h
    have ih := charges_exact ms m.time h3
    unfold charges stretches
    by_cases hc : m.charge
    · simp [hc, ih, reading_sub h1 h2]
    · simp [hc, ih]

theorem stretches_within : ∀ (ms : List Mark) (last : Nat), Spaced last ms →
    ∀ p ∈ stretches last ms, last ≤ p.1 ∧ p.1 ≤ p.2
  | [], _, _ => by simp [stretches]
  | m :: ms, last, h => by
    obtain ⟨h1, _, h3⟩ := h
    have ih := stretches_within ms m.time h3
    intro p hp
    unfold stretches at hp
    rcases List.mem_append.mp hp with hp | hp
    · by_cases hc : m.charge
      · simp [hc] at hp
        subst hp
        exact ⟨Nat.le_refl _, h1⟩
      · simp [hc] at hp
    · have := ih p hp
      omega

/-- **The stretches share no cycle:** they lie in order, each ending no
later than the next begins. -/
theorem stretches_apart : ∀ (ms : List Mark) (last : Nat), Spaced last ms →
    (stretches last ms).Pairwise (fun p q => p.2 ≤ q.1)
  | [], _, _ => by simp [stretches]
  | m :: ms, last, h => by
    obtain ⟨_, _, h3⟩ := h
    have ih := stretches_apart ms m.time h3
    have hw := stretches_within ms m.time h3
    unfold stretches
    by_cases hc : m.charge
    · simp only [hc, ite_true, List.singleton_append, List.pairwise_cons]
      exact ⟨fun q hq => (hw q hq).1, ih⟩
    · simpa [hc] using ih

/-- **Nothing is left out:** the stretches' lengths and the restarts' gaps
add up to the run's time from the first reading to the last. -/
theorem stretches_fill : ∀ (ms : List Mark) (last : Nat), Spaced last ms →
    ((stretches last ms).map (fun p => p.2 - p.1)).sum
      + ((gaps last ms).map (fun p => p.2 - p.1)).sum = endOf last ms - last
      ∧ last ≤ endOf last ms
  | [], _, _ => by simp [stretches, gaps, endOf]
  | m :: ms, last, h => by
    obtain ⟨h1, _, h3⟩ := h
    obtain ⟨ih, ih2⟩ := stretches_fill ms m.time h3
    unfold stretches gaps endOf
    by_cases hc : m.charge
    · simp [hc]
      omega
    · simp [hc]
      omega

/-- **A run whose every mark charges** (no restart between): the charges
add up to the whole time from the first reading to the last. -/
theorem charges_cover (ms : List Mark) (last : Nat) (h : Spaced last ms)
    (hall : ∀ m ∈ ms, m.charge = true) : (charges last ms).sum = endOf last ms - last := by
  have hg : ∀ (ms : List Mark) (last : Nat), (∀ m ∈ ms, m.charge = true) → gaps last ms = [] := by
    intro ms
    induction ms with
    | nil => intro _ _; rfl
    | cons m ms ih =>
      intro last hm
      unfold gaps
      simp [hm m (List.mem_cons_self), ih m.time (fun x hx => hm x (List.mem_cons_of_mem _ hx))]
  have := (stretches_fill ms last h).1
  rw [hg ms last hall] at this
  rw [charges_exact ms last h]
  simpa using this

variable {A : Type} {ai : arch.cm4.entry.KernelArch A}

/-- **`charge_point` is one step of `charges`.** With the charge point
before at true count `tl` and the counter read at true count `tc`, no
earlier and less than 2^32 cycles later, the function returns `tc - tl`
and leaves the reading of `tc` as the next stretch's start. -/
theorem charge_point_exact {hw : A} {s s' : arch.cm4.plan.ArchState} {x c : U32} {tl tc : Nat}
    (h : arch.cm4.entry.charge_point ai hw s = ok (x, s'))
    (hl : s.last_switch.bv = reading tl) (hc : ai.cycles hw = ok c) (hcr : c.bv = reading tc)
    (hle : tl ≤ tc) (hlt : tc - tl < 2 ^ 32) :
    x.val = tc - tl ∧ s'.last_switch.bv = reading tc
      ∧ charges tl [⟨tc, true⟩] = [x.val] := by
  obtain ⟨c', hc', _, hx, hs⟩ := charge_point_value h
  rw [hc] at hc'
  obtain rfl : c = c' := by simpa using hc'
  have hv : x.val = tc - tl := by
    have : x.bv.toNat = tc - tl := by rw [hx, hcr, hl]; exact reading_sub hle hlt
    simpa using this
  refine ⟨hv, by rw [hs, hcr], ?_⟩
  simp [charges, reading_sub hle hlt, hv]

end P18
