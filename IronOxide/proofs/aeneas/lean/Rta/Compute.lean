import Lean
import Aeneas
open Aeneas Aeneas.Std Result ControlFlow

/-! # Evaluating a translated function in the Lean kernel (2026-12-16)

A function that Aeneas translates cannot be run by the Lean kernel: its
result type is coinductive, its loops are fixpoints, and the width of a
`usize` is a constant the kernel does not know. So a statement of one
concrete case, "on these inputs the function returns this", has no proof
by computation, and unrolling by `simp` is too slow for a long run.

Here is what makes such a proof possible. The command `mirror f` defines
`Copy.f`, the definition of `f` with

- `Result` read as `Option` (an error or a run that does not end is `none`);
- a loop stopped after 64 rounds (`loopO`);
- each arithmetic result checked and computed to a numeral at once
  (`mkO`, `force`), and each pushed vector to its cells (`forceL`);
- each function that has a copy read as its copy;

and proves `Agrees.f`: what the copy returns, `f` returns (`Le`). The
kernel can compute the copy (`decide +kernel`, which adds no axiom). The
command is not trusted: the copy is an ordinary definition, and `Agrees.f`
an ordinary theorem about it and the compiled function, checked by the
kernel.

`none` says nothing about `f`: the copy gives up where a `usize` passes 32
bits or a loop 64 rounds. No `sorry`. -/

namespace Compute

/-- What the copy `a` returns, the compiled function `b` returns. -/
def Le {α : Type u} (a : Option α) (b : Result α) : Prop := ∀ r, a = some r → b = ok r

theorem Le.ok {α : Type u} (x : α) : Le (some x) (ok x) := by
  intro r h; cases h; rfl

theorem Le.lift {α : Type u} (x : α) : Le (some x) (Std.lift x) := Le.ok x

theorem Le.bind {α : Type u} {β : Type v} {a : Option α} {b : Result α} {f : α → Option β}
    {g : α → Result β} (h : Le a b) (hf : ∀ x, Le (f x) (g x)) :
    Le (Option.bind a f) (Std.bind b g) := by
  intro r hr
  cases a with
  | none => cases hr
  | some x => rw [h x rfl, Std.bind_ok]; exact hf x r hr

theorem Le.ite {α : Type u} {c : Prop} [Decidable c] {a a' : Option α} {b b' : Result α}
    (h : Le a b) (h' : Le a' b') : Le (if c then a else a') (if c then b else b') := by
  split
  · exact h
  · exact h'

theorem Le.pair {α : Type u} {β : Type v} {γ : Type w} {f : α → β → Option γ}
    {g : α → β → Result γ} (h : ∀ x y, Le (f x y) (g x y)) (p : α × β) :
    Le (uncurry f p) (uncurry g p) := by
  obtain ⟨x, y⟩ := p
  intro r hr
  rw [uncurry_apply_pair] at hr ⊢
  exact h x y r hr

/-- `loop`, for at most `n` rounds. -/
def iter {α : Type u} {β : Type v} (body : α → Option (ControlFlow α β)) : Nat → α → Option β
  | 0, _ => none
  | n + 1, x => (body x).bind fun c =>
    match c with
    | .cont y => iter body n y
    | .done y => some y

/-- `loop` in the copies: at most 64 rounds. -/
def loopO {α : Type u} {β : Type v} (body : α → Option (ControlFlow α β)) (x : α) : Option β :=
  iter body 64 x

theorem Le.iter {α : Type u} {β : Type v} {f : α → Option (ControlFlow α β)}
    {g : α → Result (ControlFlow α β)} (h : ∀ x, Le (f x) (g x)) :
    ∀ n x, Le (iter f n x) (loop g x)
  | 0, _ => fun _ hr => by cases hr
  | n + 1, x => by
    rw [loop]
    refine Le.bind (h x) fun c => ?_
    cases c with
    | cont y => exact Le.iter h n y
    | done y => exact Le.ok _

theorem Le.loop {α : Type u} {β : Type v} {f : α → Option (ControlFlow α β)}
    {g : α → Result (ControlFlow α β)} {x : α} (h : ∀ x, Le (f x) (g x)) :
    Le (loopO f x) (Std.loop g x) := Le.iter h 64 x

/-! ## The primitives -/

/-- The bound the copies check a result against: for a `usize`, whose width
is a constant the kernel cannot read, 32 bits. -/
def cap : UScalarTy → Nat
  | .Usize => 2 ^ 32
  | .U8 => 2 ^ 8
  | .U16 => 2 ^ 16
  | .U32 => 2 ^ 32
  | .U64 => 2 ^ 64
  | .U128 => 2 ^ 128

theorem cap_le (ty : UScalarTy) : cap ty ≤ 2 ^ ty.numBits := by
  cases ty <;> first | exact le_refl _ | exact Nat.pow_le_pow_right (by decide) System.Platform.le_numBits

/-- `k n`, where the kernel computes `n` to a numeral before it goes on: the
recursor needs to know the number. Without this the terms of a computation
grow until it fails. -/
def force {α : Type u} (n : Nat) (k : Nat → α) : α :=
  Nat.rec (motive := fun _ => α) (k 0) (fun m _ => k (m + 1)) n

theorem force_eq {α : Type u} (n : Nat) (k : Nat → α) : force n k = k n := by
  cases n <;> rfl

def mkO (ty : UScalarTy) (x : Nat) : Option (UScalar ty) :=
  force x fun x =>
    if h : x < cap ty then some (UScalar.ofNatCore x (lt_of_lt_of_le h (cap_le ty))) else none

theorem Le.mk (ty : UScalarTy) (x : Nat) (e : Error) :
    Le (mkO ty x) (Result.ofOption (UScalar.tryMkOpt ty x) e) := by
  intro r h
  unfold mkO at h
  rw [force_eq] at h
  split at h
  · rename_i hl
    cases h
    unfold UScalar.tryMkOpt
    rw [dite_eq_left (by have := cap_le ty; simp; omega)]
    rfl
  · cases h

@[instance_reducible] def addI {ty : UScalarTy} : HAdd (UScalar ty) (UScalar ty) (Option (UScalar ty)) :=
  ⟨fun a b => mkO ty (a.val + b.val)⟩
@[instance_reducible] def mulI {ty : UScalarTy} : HMul (UScalar ty) (UScalar ty) (Option (UScalar ty)) :=
  ⟨fun a b => mkO ty (a.val * b.val)⟩
@[instance_reducible] def subI {ty : UScalarTy} : HSub (UScalar ty) (UScalar ty) (Option (UScalar ty)) :=
  ⟨fun a b => if a.val < b.val then none else mkO ty (a.val - b.val)⟩
@[instance_reducible] def divI {ty : UScalarTy} : HDiv (UScalar ty) (UScalar ty) (Option (UScalar ty)) :=
  ⟨fun a b => if b.val = 0 then none else mkO ty (a.val / b.val)⟩

@[instance_reducible] def modI {ty : UScalarTy} : HMod (UScalar ty) (UScalar ty) (Option (UScalar ty)) :=
  ⟨fun a b => if b.val = 0 then none else mkO ty (a.val % b.val)⟩

theorem Le.add {ty : UScalarTy} (a b : UScalar ty) : Le (@HAdd.hAdd _ _ _ addI a b) (a + b) :=
  Le.mk ty _ _
theorem Le.mul {ty : UScalarTy} (a b : UScalar ty) : Le (@HMul.hMul _ _ _ mulI a b) (a * b) :=
  Le.mk ty _ _

theorem mkO_val {ty : UScalarTy} {x : Nat} {r : UScalar ty} (h : mkO ty x = some r) : r.val = x := by
  unfold mkO at h
  rw [force_eq] at h
  split at h
  · cases h; rfl
  · cases h

theorem Le.sub {ty : UScalarTy} (a b : UScalar ty) : Le (@HSub.hSub _ _ _ subI a b) (a - b) := by
  intro r h
  have h : (if a.val < b.val then none else mkO ty (a.val - b.val)) = some r := h
  show UScalar.sub a b = _
  unfold UScalar.sub
  split at h
  · cases h
  · rename_i hn
    rw [ite_eq_right hn]
    have hv := mkO_val h
    congr 1
    apply UScalar.eq_of_val_eq
    rw [hv]
    show (BitVec.ofNat _ (a.val - b.val)).toNat = _
    rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt (by have := a.hBounds; omega)]

theorem Le.div {ty : UScalarTy} (a b : UScalar ty) : Le (@HDiv.hDiv _ _ _ divI a b) (a / b) := by
  intro r h
  have h : (if b.val = 0 then none else mkO ty (a.val / b.val)) = some r := h
  show UScalar.div a b = _
  unfold UScalar.div
  split at h
  · cases h
  · rename_i hn
    rw [ite_eq_left (by
      simp only [bne_iff_ne, ne_eq]
      intro e; apply hn; show b.bv.toNat = 0; rw [e]; simp)]
    have hv := mkO_val h
    congr 1
    apply UScalar.eq_of_val_eq
    rw [hv]
    show (BitVec.udiv a.bv b.bv).toNat = _
    exact BitVec.toNat_udiv

theorem Le.mod {ty : UScalarTy} (a b : UScalar ty) : Le (@HMod.hMod _ _ _ modI a b) (a % b) := by
  intro r h
  have h : (if b.val = 0 then none else mkO ty (a.val % b.val)) = some r := h
  show UScalar.rem a b = _
  unfold UScalar.rem
  split at h
  · cases h
  · rename_i hn
    rw [ite_eq_left (by simpa using hn)]
    have hv := mkO_val h
    congr 1
    apply UScalar.eq_of_val_eq
    rw [hv]
    show (BitVec.umod a.bv b.bv).toNat = _
    exact BitVec.toNat_umod

/-- A cast. To a `usize` the value must pass the bound; to another type the
value is cut, as the compiled cast cuts it. -/
def castO {src : UScalarTy} (tgt : UScalarTy) (x : UScalar src) : Option (UScalar tgt) :=
  match tgt with
  | .Usize => mkO .Usize x.val
  | .U8 => mkO .U8 (x.val % 2 ^ 8)
  | .U16 => mkO .U16 (x.val % 2 ^ 16)
  | .U32 => mkO .U32 (x.val % 2 ^ 32)
  | .U64 => mkO .U64 (x.val % 2 ^ 64)
  | .U128 => mkO .U128 (x.val % 2 ^ 128)

theorem cast_toNat {src tgt : UScalarTy} (x : UScalar src) :
    (UScalar.cast tgt x).val = x.val % 2 ^ tgt.numBits := by
  unfold UScalar.cast
  show (BitVec.setWidth _ x.bv).toNat = _
  exact BitVec.toNat_setWidth _ _

theorem Le.cast {src : UScalarTy} (tgt : UScalarTy) (x : UScalar src) :
    Le (castO tgt x) (Std.lift (UScalar.cast tgt x)) := by
  intro r h
  show Result.ok (UScalar.cast tgt x) = Result.ok r
  congr 1
  apply UScalar.eq_of_val_eq
  rw [cast_toNat]
  unfold castO at h
  split at h
  · have hv := mkO_val h
    have hb := r.hBounds
    rw [hv] at hb ⊢
    exact Nat.mod_eq_of_lt hb
  all_goals exact (mkO_val h).symm

def aidxO {α : Type u} {n : Usize} (v : Array α n) (i : Usize) : Option α := v.val[i.val]?

theorem Le.aidx {α : Type u} {n : Usize} (v : Array α n) (i : Usize) :
    Le (aidxO v i) (Array.index_usize v i) := by
  intro r h
  unfold Array.index_usize
  have h' : v[i]? = some r := h
  rw [h']

def sidxO {α : Type u} (v : Slice α) (i : Usize) : Option α := v.val[i.val]?

theorem Le.sidx {α : Type u} (v : Slice α) (i : Usize) :
    Le (sidxO v i) (Slice.index_usize v i) := by
  intro r h
  unfold Slice.index_usize
  have h' : v[i]? = some r := h
  rw [h']

@[instance_reducible] def shlI {ty : UScalarTy} {tys : IScalarTy} :
    HShiftLeft (UScalar ty) (IScalar tys) (Option (UScalar ty)) :=
  ⟨fun x s => if s.val ≥ 0 then
      if s.toNat < ty.numBits then mkO ty (x.bv.shiftLeft s.toNat).toNat else none
    else none⟩

theorem Le.shl {ty : UScalarTy} {tys : IScalarTy} (x : UScalar ty) (s : IScalar tys) :
    Le (@HShiftLeft.hShiftLeft _ _ _ shlI x s) (x <<< s) := by
  intro r h
  have h : (if s.val ≥ 0 then
      if s.toNat < ty.numBits then mkO ty (x.bv.shiftLeft s.toNat).toNat else none
    else none) = some r := h
  show UScalar.shiftLeft_IScalar x s = _
  unfold UScalar.shiftLeft_IScalar UScalar.shiftLeft
  split at h
  · split at h
    · have hv := mkO_val h
      rw [ite_eq_left (by assumption), ite_eq_left (by assumption)]
      congr 1
      exact UScalar.eq_of_val_eq hv.symm
    · cases h
  · cases h

def idxO {α : Type u} (v : alloc.vec.Vec α) (i : Usize) : Option α := v.val[i.val]?

theorem Le.idx {α : Type u} (v : alloc.vec.Vec α) (i : Usize) :
    Le (idxO v i) (alloc.vec.Vec.index (core.slice.index.SliceIndexUsizeSlice α) v i) := by
  intro r h
  rw [alloc.vec.Vec.index_slice_index]
  unfold alloc.vec.Vec.index_usize
  have h' : v[i.val]? = some r := h
  rw [h']

/-- `k l`, where the kernel computes the cells of `l` before it goes on. -/
def forceL {α : Type u} {β : Type v} (l : List α) : (List α → β) → β :=
  List.rec (motive := fun _ => (List α → β) → β) (fun k => k []) (fun a _ ih k => ih fun l => k (a :: l)) l

theorem forceL_eq {α : Type u} {β : Type v} (l : List α) : ∀ k : List α → β, forceL l k = k l := by
  induction l with
  | nil => intro k; rfl
  | cons a l ih => intro k; exact ih fun l => k (a :: l)

theorem push_fits {α : Type u} {l : List α} (h : l.length ≤ 4294967295) : l.length ≤ Usize.max := by
  scalar_tac

def pushO {α : Type u} (v : alloc.vec.Vec α) (x : α) : Option (alloc.vec.Vec α) :=
  forceL (List.concat v.val x) fun l =>
    if h : l.length ≤ 4294967295 then some (.from l (push_fits h)) else none

theorem Le.push {α : Type u} (v : alloc.vec.Vec α) (x : α) :
    Le (pushO v x) (alloc.vec.Vec.push v x) := by
  intro r h
  unfold pushO at h
  rw [forceL_eq] at h
  split at h
  · rename_i hl
    cases h
    unfold alloc.vec.Vec.push
    dsimp only
    rw [dite_eq_left (by simp at hl ⊢; left; scalar_tac)]
  · cases h

/-! ## The command -/

open Lean Meta Elab Command Tactic in
def copyName (n : Name) : Name := `Copy ++ n

open Lean Meta Elab Command Tactic in
def agreeName (n : Name) : Name := `Agrees ++ n

open Lean Meta Elab Command Tactic in
/-- The text of a copy. -/
partial def copyExpr (env : Environment) (e : Expr) : Expr :=
  let prim : NameMap Name := .ofList [
    (``Result, ``Option), (``Result.ok, ``Option.some), (``Std.bind, ``Option.bind),
    (``Std.lift, ``Option.some), (``Std.loop, ``loopO), (``alloc.vec.Vec.push, ``pushO),
    (``Array.index_usize, ``aidxO), (``Slice.index_usize, ``sidxO),
    (``instHShiftLeftUScalarIScalarResult, ``shlI),
    (``instHAddUScalarResult, ``addI), (``instHMulUScalarResult, ``mulI),
    (``instHSubUScalarResult, ``subI), (``instHDivUScalarResult, ``divI),
    (``instHModUScalarResult, ``modI)] _
  e.replace fun
    | .const n us => match prim.find? n with
      | some m => some (.const m us)
      | none => if env.contains (copyName n) then some (.const (copyName n) us) else none
    | e@(.app ..) =>
      if e.isAppOfArity ``Std.lift 2 && e.appArg!.isAppOfArity ``UScalar.cast 3 then
        let a := e.appArg!.getAppArgs
        some (mkApp3 (.const ``castO []) a[0]! a[1]! (copyExpr env a[2]!))
      else
      if e.isAppOfArity ``alloc.vec.Vec.index 6 then
        let a := e.getAppArgs
        some (mkApp3 (.const ``idxO [0]) a[0]! (copyExpr env a[4]!) (copyExpr env a[5]!))
      else none
    | _ => none

open Lean Meta Elab Command Tactic in
/-- Closes `Le (Copy.f ..) (f ..)` by `Agrees.f`. -/
elab "le_call" : tactic => withMainContext do
  let g ← getMainGoal
  let t ← instantiateMVars (← g.getType)
  unless t.isAppOfArity ``Le 3 do throwError "not an agreement"
  let some c := t.getAppArgs[1]!.getAppFn.constName? | throwError "no call"
  let th := agreeName (c.replacePrefix `Copy .anonymous)
  unless (← getEnv).contains th do throwError "no theorem {th}"
  replaceMainGoal (← withReducible <| g.apply (← mkConstWithFreshMVarLevels th))

/-- One step of a proof of `Le`: the two sides have the same shape. -/
macro "le_step" : tactic => `(tactic| first
  | with_reducible first
    | exact Le.ok _ | exact Le.cast _ _ | exact Le.lift _ | exact Le.add _ _ | exact Le.sub _ _ | exact Le.mul _ _
    | exact Le.div _ _ | exact Le.mod _ _ | exact Le.idx _ _ | exact Le.aidx _ _
    | exact Le.sidx _ _ | exact Le.shl _ _
    | exact Le.push _ _
  | le_call
  | with_reducible refine Le.ite ?_ ?_
  | with_reducible refine Le.loop fun _ => ?_
  | with_reducible refine Le.pair (fun _ _ => ?_) _
  | with_reducible refine Le.bind ?_ fun _ => ?_
  | dsimp only
  | split)

open Lean Meta Elab Command Tactic in
/-- `mirror f g ..`: the copies `Copy.f`, `Copy.g`, .., and the theorems
`Agrees.f`, `Agrees.g`, .. -/
elab "mirror " ids:ident+ : command => do
  for i in ids do
    let n ← liftCoreM <| realizeGlobalConstNoOverload i
    let env ← getEnv
    let some (.defnInfo d) := env.find? n | throwErrorAt i "no definition {n}"
    let c := copyName n
    liftCoreM <| addDecl <| .defnDecl { d with
      «name» := c, type := copyExpr env d.type, value := copyExpr env d.value,
      hints := .regular 0, all := [c] }
    liftTermElabM do
      let us := d.levelParams.map Level.param
      let ty ← forallTelescope d.type fun xs _ => do
        mkForallFVars xs (← mkAppM ``Le #[mkAppN (.const c us) xs, mkAppN (.const n us) xs])
      let stx ← `(tactic| (intros; delta $(mkIdent c) $(mkIdent (`_root_ ++ n)); repeat' le_step))
      let pf ← mkFreshExprMVar ty
      let gs ← Term.withDeclName (agreeName n) <| Tactic.run pf.mvarId! (evalTactic stx)
      unless gs.isEmpty do
        throwErrorAt i "the copy of {n} does not agree, or calls what has no copy:{goalsToMessageData gs}"
      addDecl <| .thmDecl {
        «name» := agreeName n, levelParams := d.levelParams, type := ty,
        value := ← instantiateMVars pf }

end Compute
