import Tab.Qemu.Image
import Tab.Qemu.WitnessMore
import Sched.PrioImage
open Aeneas Aeneas.Std Result

/-! # The analysed Priorities are `CONFIG`'s: `qemu` (2026-12-15)

`Sched/PrioImage.lean` at the constants of one generated configuration:
for a binary whose `RSK_CONFIG_IMAGE` begins with the bytes of the
constant, the Analyzer's answer `true` gives that its Tasks are as many as
the configuration's and have its Priorities. No premise on a JSON reader is
left. Handwritten; no `sorry`. -/

namespace rsk_system

/-- The statement at any constant, so that nothing unfolds the bytes. -/
theorem prio_of_agree_at {n : Usize} {c : Array U8 n} {a b d : Usize} {bytes : Slice U8}
    {r : Result (rsk_logic.logic.Config a b d)} (ha : a.val ≤ 256)
    (hi : ∃ g, r = ok g ∧ P18.kImage (toK g) = c.val.map (·.bv))
    (hb : c.val <+: bytes.val)
    (hl : ∀ g, r = ok g → P18.Nv.LevelsOk (toK g))
    (tasks : alloc.vec.Vec rsk_analyzer.terms.TaskIn)
    (hag : rsk_analyzer.image_v.priorities_agree tasks bytes = ok true) :
    ∃ g, r = ok g ∧ tasks.val.length = a.val ∧
      ∀ k ti, tasks.val[k]? = some ti →
        0 < ti.priority.val ∧ P18.prio (toK g) k = ti.priority.val := by
  obtain ⟨g, hg, hi⟩ := hi
  exact ⟨g, hg, P18.hprio_of_agree ha (P18.image_of_const hi hb) (hl g hg) tasks hag⟩

/-- **For a `qemu` binary the Analyzer accepted, the analysis has the
Tasks and the Priorities of `CONFIG`.** -/
theorem prio_of_agree {bytes : Slice U8} (tasks : alloc.vec.Vec rsk_analyzer.terms.TaskIn)
    (hb : RSK_CONFIG_IMAGE.val <+: bytes.val)
    (hag : rsk_analyzer.image_v.priorities_agree tasks bytes = ok true) :
    ∃ g, CONFIG = ok g ∧ tasks.val.length = 7 ∧
      ∀ k ti, tasks.val[k]? = some ti →
        0 < ti.priority.val ∧ P18.prio (toK g) k = ti.priority.val :=
  prio_of_agree_at (by decide) config_image hb (fun g hg => by
    obtain ⟨g', h, hl⟩ := witness_LevelsOk
    rw [hg] at h
    cases P18.ok_inj h
    exact hl) tasks hag

end rsk_system
