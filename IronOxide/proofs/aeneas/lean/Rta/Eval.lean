import Rta.Rta
import Rta.Compute
open Aeneas Aeneas.Std Result ControlFlow Compute

/-! # The Analyzer's analysis as the Lean kernel can compute it (2026-12-16)

`Rta/Whole.lean` proves what `terms::analyse_all` returns in every case
(`analyse_all_spec`). Here is the other half that a concrete case needs:
`analyse_all_eq`, **what the copy of the analysis computes
(`Rta/Compute.lean`), the compiled analysis returns**, for every Task set,
sites, parameters and windows. With it "the Analyzer accepts this Task set"
is proven by computation (`Tab/Qemu/WitnessAnalysis.lean`).

Every copy is made and proven by `mirror`, except that of
`interference_exec`, which calls itself: it is written here (`copyStep`,
at most 64 terms) and proven by induction (`Agrees.rsk_analyzer.rta.interference_exec`).
No `sorry`. -/

namespace rsk_analyzer

mirror rta.ceil_div_exec

/-- One level of `interference_exec`, which calls itself: `rec` is the call. -/
noncomputable def copyStep (rec : alloc.vec.Vec rta.Term → Usize → U64 → Option (Option U64))
    (terms : alloc.vec.Vec rta.Term) («from» : Usize) (w : U64) : Option (Option U64) :=
  if «from» = alloc.vec.Vec.len terms then some (some 0#u64)
  else (idxO terms «from»).bind fun t =>
    (@HSub.hSub _ _ _ subI core.num.U64.MAX t.jitter).bind fun i1 =>
    if w > i1 then some none
    else (@HAdd.hAdd _ _ _ addI w t.jitter).bind fun i2 =>
      (Copy.rsk_analyzer.rta.ceil_div_exec i2 t.period).bind fun o =>
      match o with
      | none => some none
      | some j =>
        (some (UScalar.cast .U128 j)).bind fun i3 =>
        (some (UScalar.cast .U128 t.bound)).bind fun i4 =>
        (@HMul.hMul _ _ _ mulI i3 i4).bind fun product =>
        (some (UScalar.cast .U128 core.num.U64.MAX)).bind fun i5 =>
        if product > i5 then some none
        else (some (UScalar.cast .U64 product)).bind fun product1 =>
          (@HAdd.hAdd _ _ _ addI «from» 1#usize).bind fun i6 =>
          (rec terms i6 w).bind fun o1 =>
          match o1 with
          | none => some none
          | some r => (@HSub.hSub _ _ _ subI core.num.U64.MAX r).bind fun i7 =>
            if product1 > i7 then some none
            else (@HAdd.hAdd _ _ _ addI product1 r).bind fun i8 => some (some i8)

noncomputable def copyInterf (n : Nat) : alloc.vec.Vec rta.Term → Usize → U64 → Option (Option U64) :=
  Nat.rec (fun _ _ _ => none) (fun _ rec => copyStep rec) n

end rsk_analyzer

/-- The copy of `interference_exec`: at most 64 calls. -/
noncomputable def Copy.rsk_analyzer.rta.interference_exec := rsk_analyzer.copyInterf 64

theorem rsk_analyzer.copyInterf_le (n : Nat) : ∀ terms «from» w,
    Le (copyInterf n terms «from» w) (rta.interference_exec terms «from» w) := by
  induction n with
  | zero => intro _ _ _ r h; cases h
  | succ n ih =>
    intro terms i w
    rw [rta.interference_exec]
    show Le (copyStep (copyInterf n) terms i w) _
    unfold copyStep
    repeat' first | exact ih _ _ _ | le_step

theorem Agrees.rsk_analyzer.rta.interference_exec (terms : alloc.vec.Vec rsk_analyzer.rta.Term)
    («from» : Usize) (w : U64) :
    Le (Copy.rsk_analyzer.rta.interference_exec terms «from» w)
      (rsk_analyzer.rta.interference_exec terms «from» w) :=
  _root_.rsk_analyzer.copyInterf_le 64 terms «from» w

namespace rsk_analyzer

set_option maxHeartbeats 4000000 in
mirror rta.fixpoint_loop.body rta.fixpoint_loop rta.fixpoint terms.add terms.mul
  terms.site_stats_loop.body terms.site_stats_loop terms.site_stats terms.overrun_extra_of
  terms.overhead terms.interference_bound terms.blocking_loop.body terms.blocking_loop
  terms.blocking terms.lower_of_loop.body terms.lower_of_loop terms.lower_of
  terms.derive_all_loop.body terms.derive_all_loop terms.derive_all terms.terms_for_loop.body
  terms.terms_for_loop terms.terms_for terms.response_of_loop.body terms.response_of_loop
  terms.response_of terms.lower_event_count terms.analyse_pass_loop0.body
  terms.analyse_pass_loop0 terms.analyse_pass_loop1.body terms.analyse_pass_loop1
  terms.analyse_pass terms.analyse_all_loop0.body terms.analyse_all_loop0
  terms.analyse_all_loop1_loop0.body terms.analyse_all_loop1_loop0
  terms.analyse_all_loop1_loop1.body terms.analyse_all_loop1_loop1 terms.analyse_all_loop1.body
  terms.analyse_all_loop1 terms.analyse_all

/-- **What the copy of the analysis computes, the analysis returns.** -/
theorem analyse_all_eq {tasks : alloc.vec.Vec terms.TaskIn} {sites : alloc.vec.Vec terms.Site}
    {p : terms.Params} {any_fpu : Bool} {windows : alloc.vec.Vec terms.Window} {r}
    (h : Copy.rsk_analyzer.terms.analyse_all tasks sites p any_fpu windows = some r) :
    terms.analyse_all tasks sites p any_fpu windows = ok r :=
  Agrees.rsk_analyzer.terms.analyse_all _ _ _ _ _ r h

end rsk_analyzer
