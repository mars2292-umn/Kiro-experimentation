import Hw.Total
import Hw.TimeBaseProofs
open Aeneas Aeneas.Std Result

/-! # The time base's drivers return, with no class assumed (2026-12-02)

`Hw/Total.lean` proves that every register driver returns over a register
file whose accesses return (`RegsT`) and, for the three drivers of the
time base that extend a reading, over an extension that returns
(`ExtendT`). `Hw/TimeBaseProofs.lean` proves that the extension the Kernel
has (`ArchState::extend`, here `archExtend`) returns for every state and
reading (`extend_total`). The two were not joined: `ExtendT` stayed a
class with no instance. Here:

- `archExtend_t`: `ExtendT` holds of `archExtend`.
- `model_regst_tb`: `RegsT` holds of the register model (as
  `Sched/HwTotal.lean` has it; that file imports the Kernel's
  translation, which cannot be imported beside `Hw/TimeBase.lean`).
- `timer0_now_total`, `timer0_arm_total`, `timer0_rearm_total`: **the time
  base's read, arm and re-arm return for every register file, every state
  of the extension and every instant, with no hypothesis.**

Still trusted: the three volatile accesses on the hardware (`Mmio`), and
that the Rust `Clock`'s `extend` is this function on the Kernel's one
`ArchState`. Handwritten; no `sorry`. -/

namespace Hw
open rsk_kernel rsk_kernel.arch.cm4 rsk_kernel.arch.cm4.drivers

/-- The extension the Kernel has returns: `ExtendT` of `archExtend`. -/
instance archExtend_t : ExtendT archExtend where
  extend := fun e low => by
    obtain ⟨t, s', h⟩ := extend_total e low
    show plan.ArchState.extend e low ⦃ _ => True ⦄
    rw [h]
    simp only [WP.spec_ok]

/-- The register model's reads and writes return. -/
instance model_regst_tb : RegsT model where
  read := fun r a => by simp only [model, WP.spec_ok]
  write := fun r a v => by simp only [model, WP.spec_ok]
  write_u8 := fun r a v => by simp only [model, WP.spec_ok]

/-- **The time base's read returns.** -/
theorem timer0_now_total (r : RegFile) (e : plan.ArchState) :
    timer0.now model archExtend r e ⦃ _ => True ⦄ := timer0_now_t r e

/-- **Arming the timer returns.** -/
theorem timer0_arm_total (r : RegFile) (e : plan.ArchState) («at» : U64) :
    timer0.arm model archExtend r e «at» ⦃ _ => True ⦄ := timer0_arm_t r e «at»

/-- **Re-arming the timer returns.** -/
theorem timer0_rearm_total (r : RegFile) (e : plan.ArchState) («at» : U64) :
    timer0.rearm model archExtend r e «at» ⦃ _ => True ⦄ := timer0_rearm_t r e «at»

end Hw
