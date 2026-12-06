import Sched.ArchCores
open Aeneas Aeneas.Std Result

/-! # The value of a charge point (2026-12-05)

The audit's low finding 22. `charge_point` takes one reading of the cycle
counter. What it returns is that reading less the charge point before, in
the counter's 32 bits, and the reading is the charge point after.

- `charge_point_value`: the statement, over the reading `cycles` returned.
- `charge_point_twice`: two calls in a row. The second returns its reading
  less the first's reading, so the two charged stretches meet at one
  reading and share no cycle.

Not stated here: that the entry cores hand each returned value to the
Budget account of the context that was executing, and that fewer than
2^32 cycles pass between two charge points.

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {A : Type} {ai : arch.cm4.entry.KernelArch A}

theorem charge_point_value {hw : A} {s s' : arch.cm4.plan.ArchState} {x : U32}
    (h : arch.cm4.entry.charge_point ai hw s = ok (x, s')) :
    ∃ c : U32, ai.cycles hw = ok c ∧ x = core.num.U32.wrapping_sub c s.last_switch
      ∧ x.bv = c.bv - s.last_switch.bv ∧ s'.last_switch = c := by
  unfold arch.cm4.entry.charge_point at h
  peel h
  rename_i c hc
  exact ⟨c, hc, rfl, by simp [core.num.U32.wrapping_sub], rfl⟩

theorem charge_point_twice {hw hw' : A} {s s1 s2 : arch.cm4.plan.ArchState} {x y : U32}
    (h1 : arch.cm4.entry.charge_point ai hw s = ok (x, s1))
    (h2 : arch.cm4.entry.charge_point ai hw' s1 = ok (y, s2)) :
    ∃ c d : U32, ai.cycles hw = ok c ∧ ai.cycles hw' = ok d
      ∧ x.bv = c.bv - s.last_switch.bv ∧ y.bv = d.bv - c.bv ∧ s2.last_switch = d := by
  obtain ⟨c, hc, _, hx, hs1⟩ := charge_point_value h1
  obtain ⟨d, hd, _, hy, hs2⟩ := charge_point_value h2
  exact ⟨c, d, hc, hd, hx, by rw [hy, hs1], hs2⟩

end P18
