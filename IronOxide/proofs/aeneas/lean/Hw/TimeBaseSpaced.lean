import Hw.TimeBaseProofs
open Aeneas Aeneas.Std Result

/-! # The time base: the spacing premise from the Kernel's clock (2026-12-01)

`extends_true` (`Hw/TimeBaseProofs.lean`) asks of each reading that it is
taken less than one counter period after the true instant of the reading
before it. The Kernel does not know that instant; what it keeps is its own
clock, and a housekeeping slot armed within 2,000,000 ticks of it
(`Sched/Housekeeping.lean`). Its clock is never ahead of the largest value
the extension has returned (`Sched/ClockReadings.lean`, `coreret_now`).
Here the premise is restated in those terms and the induction redone:

- `SpacedFrom lat prev hi rs ats`: each reading is taken at a true instant
  not before the one before it, and at most `2,000,000 + lat` ticks after
  `hi`: the largest value the extension has returned so far (or the value
  the state stood for at the start).
- `spaced_reads`: with `lat` at most 4,290,000,000 ticks, such a sequence
  meets `ReadsFrom`: each value returned is the true instant, so `hi`
  never exceeds the true instant of the last reading, and the next
  reading is less than a period after it.
- `extends_true_spaced`: **over such a sequence every value the extension
  returns is the true instant of its reading.**

What `extends_true` took as given and this does not: that the Kernel's
reading is not after the true instant of the last reading. What stays
assumed: `lat`, the latency from the instant the housekeeping slot is
armed for to any reading taken before the slot is served and armed again
(timing and hardware), and that time does not go back. Handwritten; no
`sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4

/-- The readings `rs` are taken at the true instants `ats`: each not
before the one before it (the first not before `prev`), inside the 64-bit
time base, its low 32 bits read, and at most `2,000,000 + lat` ticks after
the largest value returned so far, `hi` at the start. -/
def SpacedFrom (lat : Nat) : Nat → Nat → List (U32 × U64) → List Nat → Prop
  | _, _, [], [] => True
  | prev, hi, (low, t) :: rs, a :: ats =>
    prev ≤ a ∧ a ≤ hi + 2000000 + lat ∧ a < 0x1_0000_0000_0000_0000 ∧
    low.val = a % counterPeriod ∧ SpacedFrom lat a (max hi t.val) rs ats
  | _, _, _, _ => False

/-- Such a sequence meets the premise of the wrap extension. -/
theorem spaced_reads {lat : Nat} (hl : lat ≤ 4290000000) {s s' : plan.ArchState}
    {rs : List (U32 × U64)} (h : Extends s rs s') :
    ∀ hi ats, hi ≤ stime s → SpacedFrom lat (stime s) hi rs ats → ReadsFrom (stime s) rs ats := by
  induction h with
  | nil s => intro hi ats _ hr; cases ats <;> simp_all [SpacedFrom, ReadsFrom]
  | cons he _ ih =>
    intro hi ats hhi hr
    cases ats with
    | nil => simp [SpacedFrom] at hr
    | cons a ats =>
      obtain ⟨h1, h2, h3, h4, hrest⟩ := hr
      have hc : counterReads (stime _) _ a :=
        ⟨h1, by unfold counterPeriod; omega, h3, h4⟩
      obtain ⟨ht, hs1⟩ := (extend_spec he).2 a hc
      refine ⟨hc, ?_⟩
      rw [← hs1] at hrest ⊢
      exact ih _ ats (by rw [hs1, ht]; omega) hrest

/-- **The time base equals the true count of ticks across every wrap,
with the spacing taken from the Kernel's clock**: from a state that
stands for an instant not before `hi`, if each reading is taken at most
`2,000,000 + lat` ticks after the largest value returned so far, with
`lat` at most 4,290,000,000 ticks, every value the extension returns is
the true instant of its reading. -/
theorem extends_true_spaced {lat : Nat} (hl : lat ≤ 4290000000) {s s' : plan.ArchState}
    {rs : List (U32 × U64)} (h : Extends s rs s') {hi : Nat} {ats : List Nat}
    (hhi : hi ≤ stime s) (hr : SpacedFrom lat (stime s) hi rs ats) :
    List.map (fun r => r.2.val) rs = ats :=
  extends_true h ats (spaced_reads hl h hi ats hhi hr)

end Hw
