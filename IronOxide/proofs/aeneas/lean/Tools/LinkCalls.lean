import Tools.LinkFlow
open Aeneas Aeneas.Std Result

/-! # Calls: what a callee's certificate gives its caller (2026-12-02)

`Tools/LinkFlow.lean` bounds SP along a path inside one body; a call ends
such a path, and that a call returns with SP as it was has been taken as
given (AAPCS). This file derives the part of it a certificate can give,
by induction over the nesting of calls.

- `CPath`: a path of a body in which a call instruction may be passed:
  the state after it is one the callee's run relation `R` relates to the
  state before it, and control goes on along the call's passage to the
  next address (a passage of the certificate: `flow_spec` asks the next
  address of a call that returns to land with the height kept).
- `cpath_height`, `cpath_within_frame`: where every run of `R` returns
  with SP not lower, the bounds of `path_height` and `path_within_frame`
  hold of a path with calls.
- `Prog`: a certificate per function and, for each instruction that
  leaves its body by a return or a tail call, the bytes that instruction
  itself pops. `Balanced`: at each such instruction the height is at most
  what it pops.
- `RunN`: a run of a function from its first instruction to the state
  after its exit, with calls nested to a depth.
- `run_returns`: **when every function's certificate is balanced, a run
  of a function ends with SP not lower than it began**, by induction on
  the depth; nothing is assumed of a callee but its own certificate.
- `body_within_frame`: so SP at an instruction of a body, after any
  number of calls returned, is within the body's frame of where the body
  began.
- `Inside`, `inside_chain`: **and SP anywhere inside nested calls is
  within the sum of the frames of the bodies on the call chain**: the
  composition the Link_Checker's stack bound makes along a path of the
  call graph.

What this is not. `Balanced` is not checked by the Link_Checker. A
survey of the built images (`flow::tests::survey_exits`, by hand,
2026-12-02) found it true of every exit of a compiled function that is
under no `it`, and false of every return under an `it` (the certificate
gives a conditional increment of SP no weight, so the height at
`it; add sp; pop {.., pc}` is the height before the increment) and of
the naked interrupt stub. So for those functions that a call returns
with SP as it was stays taken as given. The steps are those of
`SpStepC`; that the machine's `bl` leaves SP and that a return leads to
the address after the call are not shown here. Since 2026-12-22
`Tools/LinkCallRun.lean` makes the same induction on runs of the machine
(`mret_returns`), with the `bl` and the exits executed by the semantics;
that the return leads to the address after the call stays supposed there.
Handwritten; no `sorry`. -/

namespace rsk_link

open LinkThumb

/-- A path of a body with calls: as `Path`, and a call instruction (one
of weight zero) passed with the states before and after it related by
`R`. -/
inductive CPath (C : Cert) (top : Nat) (R : Arm.St → Arm.St → Prop) :
    Nat → Arm.St → Nat → Arm.St → Prop
  | nil (i : Nat) (s : Arm.St) : CPath C top R i s i s
  | cons {i j k : Nat} {s t u : Arm.St} :
      SpStepC (C.eff i) (C.cond i) s t → C.eff i ≠ .spDynamic → C.eff i ≠ .spUnread →
      (∀ n, C.eff i = .spUp n → s.sp.toNat + n ≤ top) → top < 4294967296 →
      C.edge i j → CPath C top R j t k u → CPath C top R i s k u
  | call {i j k : Nat} {s t u : Arm.St} :
      wt (C.eff i) (C.cond i) = 0 → R s t →
      C.edge i j → CPath C top R j t k u → CPath C top R i s k u

/-- A path without calls is a path with calls. -/
theorem Path.cpath {C : Cert} {top : Nat} {R : Arm.St → Arm.St → Prop} {i k : Nat}
    {s u : Arm.St} (h : Path C top i s k u) : CPath C top R i s k u := by
  induction h with
  | nil i s => exact .nil i s
  | cons hs hd hu hup ht he _ ih => exact .cons hs hd hu hup ht he ih

/-- **Along a path with calls SP falls by no more than the difference of
the heights**, where a call returns with SP not lower. -/
theorem cpath_height {C : Cert} {top : Nat} {R : Arm.St → Arm.St → Prop}
    (hR : ∀ s t, R s t → s.sp.toNat ≤ t.sp.toNat) {i k : Nat} {s u : Arm.St}
    (h : CPath C top R i s k u) : (s.sp.toNat : Int) - u.sp.toNat ≤ C.d k - C.d i := by
  induction h with
  | nil i s => simp
  | cons hs hd hu hup ht he _ ih =>
    have a := step_wt hs hd hu hup ht
    have b := C.passes _ _ he
    omega
  | call hw hr he _ ih =>
    have a := hR _ _ hr
    have b := C.passes _ _ he
    omega

/-- **From the first instruction, SP at an instruction after any number
of returned calls is within the frame.** -/
theorem cpath_within_frame {C : Cert} {top : Nat} {R : Arm.St → Arm.St → Prop}
    (hR : ∀ s t, R s t → s.sp.toNat ≤ t.sp.toNat) {k : Nat} {s u : Arm.St}
    (h : CPath C top R 0 s k u) : (s.sp.toNat : Int) ≤ u.sp.toNat + C.frame := by
  have a := cpath_height hR h
  have b := C.within k
  have c := C.first
  have d : (0 : Int) ≤ dn (C.eff k) := Int.natCast_nonneg _
  omega

/-- The functions of a binary: a certificate each, and for an
instruction that leaves its body by a return or a tail call the bytes
that instruction itself pops. -/
structure Prog (ι : Type) where
  cert : ι → Cert
  pops : ι → Nat → Option Nat

/-- At each exit the height is at most what the exit pops. -/
def Balanced {ι : Type} (P : Prog ι) (f : ι) : Prop :=
  ∀ k n, P.pops f k = some n → (P.cert f).d k ≤ (n : Int)

/-- A run of function `f` from its first instruction in state `s` to the
state `t` after its exit, with calls nested to a depth below `m`: a path
of its body whose calls are such runs, to an exit `k`, and the exit's
step, which raises SP by what it pops. -/
def RunN {ι : Type} (P : Prog ι) (top : Nat) : Nat → ι → Arm.St → Arm.St → Prop
  | 0, _, _, _ => False
  | m + 1, f, s, t =>
    ∃ k n u, CPath (P.cert f) top (fun a b => ∃ g, RunN P top m g a b) 0 s k u ∧
      P.pops f k = some n ∧ u.sp.toNat + n ≤ t.sp.toNat

/-- **A run of a function ends with SP not lower than it began**, when
every function's certificate is balanced. -/
theorem run_returns {ι : Type} {P : Prog ι} {top : Nat} (hb : ∀ f, Balanced P f) :
    ∀ m f s t, RunN P top m f s t → s.sp.toNat ≤ t.sp.toNat := by
  intro m
  induction m with
  | zero => intro f s t h; exact h.elim
  | succ m ih =>
    intro f s t h
    obtain ⟨k, n, u, hp, hk, hx⟩ := h
    have a := cpath_height (fun a b ⟨g, hg⟩ => ih g a b hg) hp
    have b := hb f k n hk
    have c := (P.cert f).first
    omega

/-- A run of some function, at any depth. -/
def Ran {ι : Type} (P : Prog ι) (top : Nat) (a b : Arm.St) : Prop := ∃ m g, RunN P top m g a b

theorem ran_returns {ι : Type} {P : Prog ι} {top : Nat} (hb : ∀ f, Balanced P f)
    (a b : Arm.St) (h : Ran P top a b) : a.sp.toNat ≤ b.sp.toNat := by
  obtain ⟨m, g, h⟩ := h
  exact run_returns hb m g a b h

/-- **SP at an instruction of a body, after any number of calls that
returned, is within the body's frame of where the body began.** -/
theorem body_within_frame {ι : Type} {P : Prog ι} {top : Nat} (hb : ∀ f, Balanced P f)
    {f : ι} {k : Nat} {s u : Arm.St} (h : CPath (P.cert f) top (Ran P top) 0 s k u) :
    (s.sp.toNat : Int) ≤ u.sp.toNat + (P.cert f).frame :=
  cpath_within_frame (ran_returns hb) h

/-- A state inside nested calls: reached in the body of `f`, or in a
callee entered from a call instruction of `f` with SP as it was at the
call, and so on along `chain`, the functions whose bodies are active. -/
inductive Inside {ι : Type} (P : Prog ι) (top : Nat) : ι → Arm.St → Arm.St → List ι → Prop
  | here (f : ι) (s u : Arm.St) (k : Nat) :
      CPath (P.cert f) top (Ran P top) 0 s k u → Inside P top f s u [f]
  | down (f g : ι) (s a a' u : Arm.St) (k : Nat) (chain : List ι) :
      CPath (P.cert f) top (Ran P top) 0 s k a → a'.sp = a.sp →
      Inside P top g a' u chain → Inside P top f s u (f :: chain)

/-- **SP anywhere inside nested calls is within the sum of the frames of
the bodies on the call chain** of where the outermost body began. -/
theorem inside_chain {ι : Type} {P : Prog ι} {top : Nat} (hb : ∀ f, Balanced P f)
    {f : ι} {s u : Arm.St} {chain : List ι} (h : Inside P top f s u chain) :
    (s.sp.toNat : Int) ≤ u.sp.toNat + (chain.map (fun g => (P.cert g).frame)).sum := by
  induction h with
  | here f s u k hp =>
    have := body_within_frame hb hp
    simpa using this
  | down f g s a a' u k chain hp hsp _ ih =>
    have h1 := body_within_frame hb hp
    rw [hsp] at ih
    simp only [List.map_cons, List.sum_cons]
    omega

end rsk_link
