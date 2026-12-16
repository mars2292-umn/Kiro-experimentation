-- The definitions Aeneas gives for the last step of every Kernel entry
-- (`crate::arch::cm4::entry::hold_core`, `crates/rsk-kernel/src/arch/cm4/
-- entry.rs`, 2026-12-16) that `Sched/Kernel.lean` does not have: the slots'
-- minimum without one of them, the two traits `BudgetNext` (with its
-- implementation for the linked Kernel) and `PendRead`, the scan for a
-- waiting dispatch vector and the core. The run's other definitions are
-- those of `Sched/Kernel.lean`, the same text but for the line numbers of
-- the `Source:` comments (compared by a script when the file was made; the
-- command is in proofs/aeneas/README.md). Not written by hand.
module
public import Sched.Kernel
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false

namespace rsk_kernel

/-- [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<NS>}::next_except]: loop body 0:
    Source: 'crates/rsk-logic/src/logic/time.rs', lines 175:8-192:9
    Name pattern: [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except]
    Visibility: public -/
@[rust_loop_body, rust_fun
  "rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except"]
def rsk_logic.logic.time.Slots.next_except_loop.body
  {NS : Std.Usize} (self : rsk_logic.logic.time.Slots NS) (x : Std.Usize)
  (best : Option Std.Usize) («have» : Bool) (best_at : Std.U64)
  (i : Std.Usize) :
  Result (ControlFlow ((Option Std.Usize) × Bool × Std.U64 × Std.Usize)
    (Option Std.Usize))
  := do
  if i < NS
  then
    let s ← Array.index_usize self.slots i
    let (best1, have1, best_at1) ←
      if i != x
      then
        if s.armed
        then
          if «have»
          then
            if s.at < best_at
            then ok (some i, true, s.at)
            else ok (best, «have», best_at)
          else ok (some i, true, s.at)
        else ok (best, «have», best_at)
      else ok (best, «have», best_at)
    let i1 ← i + 1#usize
    ok (cont (best1, have1, best_at1, i1))
  else ok (done best)

/-- [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<NS>}::next_except]: loop 0:
    Source: 'crates/rsk-logic/src/logic/time.rs', lines 175:8-192:9
    Name pattern: [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except]
    Visibility: public -/
@[rust_loop, rust_fun
  "rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except"]
def rsk_logic.logic.time.Slots.next_except_loop
  {NS : Std.Usize} (self : rsk_logic.logic.time.Slots NS) (x : Std.Usize)
  (best : Option Std.Usize) («have» : Bool) (best_at : Std.U64)
  (i : Std.Usize) :
  Result (Option Std.Usize)
  := do
  loop
    (fun (best1, have1, best_at1, i1) =>
      rsk_logic.logic.time.Slots.next_except_loop.body self x best1 have1
      best_at1 i1)
    (best, «have», best_at, i)

/-- [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<NS>}::next_except]:
    Source: 'crates/rsk-logic/src/logic/time.rs', lines 164:4-164:60
    Name pattern: [rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except]
    Visibility: public -/
@[reducible, rust_fun
  "rsk_logic::logic::time::{rsk_logic::logic::time::Slots<@NS>}::next_except"]
def rsk_logic.logic.time.Slots.next_except
  {NS : Std.Usize} (self : rsk_logic.logic.time.Slots NS) (x : Std.Usize) :
  Result (Option Std.Usize)
  := do
  rsk_logic.logic.time.Slots.next_except_loop self x none false 0#u64 0#usize

/-- Trait declaration: [rsk_kernel::arch::bound::BudgetNext]
    Source: 'crates/rsk-kernel/src/arch/bound.rs', lines 1306:0-1324:1
    Visibility: public -/
structure arch.bound.BudgetNext (Self : Type _) where
  KernelOpsInst : arch.bound.KernelOps Self
  budget_next : Self → Result (Option (Std.U64 × (Option Std.U64)))

/-- [rsk_kernel::arch::bound::{impl rsk_kernel::arch::bound::BudgetNext for rsk_kernel::arch::bound::Bound<NT, NR, NP, NL, NS, NE>}::budget_next]:
    Source: 'crates/rsk-kernel/src/arch/bound.rs', lines 1347:4-1367:5
    Visibility: public -/
def arch.bound.Bound.Insts.Rsk_kernelArchBoundBudgetNext.budget_next
  {NT : Std.Usize} {NR : Std.Usize} {NP : Std.Usize} {NL : Std.Usize} {NS :
  Std.Usize} {NE : Std.Usize} (self : arch.bound.Bound NT NR NP NL NS NE) :
  Result (Option (Std.U64 × (Option Std.U64)))
  := do
  if self.kernel.sched.depth = 0#usize
  then ok none
  else
    let i ← self.kernel.sched.depth - 1#usize
    let t ← Array.index_usize self.kernel.sched.stack i
    let i1 ← lift (UScalar.cast .Usize t)
    let i2 ← Array.index_usize self.cfg.slot_budget i1
    let b ← lift (UScalar.cast .Usize i2)
    let s ← Array.index_usize self.kernel.slots.slots b
    if s.armed
    then
      let o ← rsk_logic.logic.time.Slots.next_except self.kernel.slots b
      match o with
      | none => ok (some (s.at, none))
      | some j =>
        let s1 ← Array.index_usize self.kernel.slots.slots j
        ok (some (s.at, some s1.at))
    else ok none

/-- Trait declaration: [rsk_kernel::arch::cm4::entry::PendRead]
    Source: 'crates/rsk-kernel/src/arch/cm4/entry.rs', lines 470:0-480:1
    Visibility: public -/
structure arch.cm4.entry.PendRead (Self : Type _) where
  KernelArchInst : arch.cm4.entry.KernelArch Self
  pending : Self → Std.U16 → Result Bool

/-- [rsk_kernel::arch::cm4::entry::dispatch_waiting]: loop body 0:
    Source: 'crates/rsk-kernel/src/arch/cm4/entry.rs', lines 1103:4-1114:5 -/
@[rust_loop_body]
def arch.cm4.entry.dispatch_waiting_loop.body
  {K : Type _} {A : Type _} {T : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (PendReadInst : arch.cm4.entry.PendRead A)
  (TablesInst : arch.cm4.entry.Tables T) (k : K) (hw : A) (tables : T)
  (masked : Std.U8) (n : Std.Usize) (waiting : Bool) (t : Std.Usize) :
  Result (ControlFlow (Bool × Std.Usize) Bool)
  := do
  if t < n
  then
    let waiting1 ←
      if waiting
      then ok waiting
      else
        do
        let i ← lift (UScalar.cast .U8 t)
        let i1 ← TablesInst.dispatch_vector tables i
        let b ← PendReadInst.pending hw i1
        if b
        then
          let i2 ← lift (UScalar.cast .U8 t)
          let ji ← boundKernelOpsInst.job_info k i2
          if ji.priority >= 1#u8
          then
            if masked = 0#u8
            then ok true
            else
              let i3 ← arch.bound.encode_level ji.priority
              if i3 < masked
              then ok true
              else ok waiting
          else ok waiting
        else ok waiting
    let t1 ← t + 1#usize
    ok (cont (waiting1, t1))
  else ok (done waiting)

/-- [rsk_kernel::arch::cm4::entry::dispatch_waiting]: loop 0:
    Source: 'crates/rsk-kernel/src/arch/cm4/entry.rs', lines 1103:4-1114:5 -/
@[rust_loop]
def arch.cm4.entry.dispatch_waiting_loop
  {K : Type _} {A : Type _} {T : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (PendReadInst : arch.cm4.entry.PendRead A)
  (TablesInst : arch.cm4.entry.Tables T) (k : K) (hw : A) (tables : T)
  (masked : Std.U8) (n : Std.Usize) (waiting : Bool) (t : Std.Usize) :
  Result Bool
  := do
  loop
    (fun (waiting1, t1) => arch.cm4.entry.dispatch_waiting_loop.body
      boundKernelOpsInst PendReadInst TablesInst k hw tables masked n waiting1
      t1)
    (waiting, t)

/-- [rsk_kernel::arch::cm4::entry::dispatch_waiting]:
    Source: 'crates/rsk-kernel/src/arch/cm4/entry.rs', lines 1096:0-1116:1 -/
def arch.cm4.entry.dispatch_waiting
  {K : Type _} {A : Type _} {T : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (PendReadInst : arch.cm4.entry.PendRead A)
  (TablesInst : arch.cm4.entry.Tables T) (k : K) (hw : A) (tables : T) :
  Result Bool
  := do
  let masked ← boundKernelOpsInst.basepri_now k
  let n ← boundKernelOpsInst.task_count k
  arch.cm4.entry.dispatch_waiting_loop boundKernelOpsInst PendReadInst
    TablesInst k hw tables masked n false 0#usize

/-- [rsk_kernel::arch::cm4::entry::hold_core]:
    Source: 'crates/rsk-kernel/src/arch/cm4/entry.rs', lines 1142:0-1160:1
    Visibility: public -/
def arch.cm4.entry.hold_core
  {K : Type _} {A : Type _} {T : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (PendReadInst : arch.cm4.entry.PendRead A)
  (TablesInst : arch.cm4.entry.Tables T) (k : K) (hw : A) (tables : T)
  (nested : Bool) (rearm : Bool) :
  Result A
  := do
  if nested
  then
    let o ← boundBudgetNextInst.budget_next k
    match o with
    | none => ok hw
    | some p =>
      let (_, o1) := p
      match o1 with
      | none =>
        PendReadInst.KernelArchInst.apply hw
          arch.cm4.entry.Action.CancelCompare
      | some «at» =>
        arch.cm4.entry.rearm_compare PendReadInst.KernelArchInst hw «at»
  else
    let b ←
      arch.cm4.entry.dispatch_waiting boundBudgetNextInst.KernelOpsInst
        PendReadInst TablesInst k hw tables
    if b
    then
      let o ← boundBudgetNextInst.budget_next k
      match o with
      | none => ok hw
      | some p =>
        let (_, o1) := p
        match o1 with
        | none =>
          PendReadInst.KernelArchInst.apply hw
            arch.cm4.entry.Action.CancelCompare
        | some «at» =>
          arch.cm4.entry.rearm_compare PendReadInst.KernelArchInst hw «at»
    else
      if rearm
      then
        let o ← boundBudgetNextInst.KernelOpsInst.next_compare k
        match o with
        | none => ok hw
        | some «at» =>
          arch.cm4.entry.rearm_compare PendReadInst.KernelArchInst hw «at»
      else ok hw

end rsk_kernel
