# Aeneas evaluation (task 17.3, R46.1)

One pure control law (`controllaw/`: a fixed-point PI step with anti-windup
and output saturation) translated to Lean by Aeneas and proven there, to
evaluate Aeneas as a Lean-level alternative to the App_Prover (Creusot) for
small computations. The evaluation is recorded in the Verification_Plan,
section 7; the pins in `toolchain/decision.toml` `[aeneas]`.

Layout:

- `controllaw/`: the Rust crate (no dependencies, `#![no_std]`,
  `#![forbid(unsafe_code)]`), excluded from the workspace; its own tests run
  with `cargo test` in the directory.
- `lean/`: the Lean project. `ControlLaw/Controllaw.lean` is the Aeneas
  translation (generated, committed as a reviewable artifact);
  `ControlLaw/Proofs.lean` holds the handwritten proofs. `lake build` checks
  them; the verification job runs it where `lake` is installed.

Regenerating the translation (needs the pinned Charon and Aeneas built in
the sibling checkout `../../../aeneas`, see its README):

```sh
cd proofs/aeneas/controllaw
../../../../aeneas/charon/bin/charon cargo --preset=aeneas      # writes controllaw.llbc
../../../../aeneas/bin/aeneas -backend lean -dest ../lean/ControlLaw controllaw.llbc
```

The `.llbc` file is not committed (`.gitignore`); the Lean translation is.

## The Analyzer on the code as compiled (Verification_Plan 7.2)

`lean/Rta/Rta.lean` is the Aeneas translation of the Analyzer's numeric
chain, taken from `crates/rsk-analyzer` itself as rustc compiles it without
Verus (the `verus!` macro erases the ghost code): `terms::analyse_all` and
everything it calls (`terms::derive_all`, `terms::terms_for`,
`rta::fixpoint`, `terms::response_of`). The handwritten proofs:

- `lean/Rta/Proofs.lean`: the fixed point (`fixpoint_spec`);
- `lean/Rta/Chain.lean`: the terms of a Task's recurrence and the verdict
  for one Task end to end (`terms_for_spec`, `response_of_spec`);
- `lean/Rta/Derive.lean`: the term derivation (`derive_all_spec`).
- `lean/Rta/Whole.lean`: the whole numeric analysis, from the Task set to
  every Task's verdict (`analyse_all_spec`).

`lake build` in `lean/` checks them with the control law's.

Regenerating the translation:

```sh
cd crates/rsk-analyzer
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::terms::analyse_all,crate::terms::check_inputs,crate::terms::endpoint_sites,crate::terms::endpoint_cost_add,crate::terms::check_params' \
    --dest-file /tmp/rta.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest ../../proofs/aeneas/lean/Rta /tmp/rta.llbc
```

`--lib` keeps Charon to the library target. Charon builds the crate's
dependencies with its pinned nightly, `vstd` and the Verus macros among
them; set `CARGO_TARGET_DIR` to keep that build out of the workspace's
target directory. A local variable of the Rust source named like a module
(`terms`, `rta`) shadows the module in the generated Lean and breaks it:
`response_of` names its terms `own_terms` for that reason.

## Property 18 over the Kernel's own functions (Verification_Plan 7.3)

`lean/Sched/Kernel.lean` is the Aeneas translation of the Kernel's entry
points as `rsk-kernel` gives them to Kernel_Arch (`KernelOps` for `Bound`,
`crates/rsk-kernel/src/arch/bound.rs`: `init`, `start`, `eligible`,
`select`, `dispatch`, `job_return`, `svc_lock`, `svc_unlock`, `intake`,
`timer_event`) and of everything in `rsk_logic::logic` they call: the
scheduler state functions and `select` (`logic/sched.rs`), the Kernel's
transitions (`logic/kernel.rs`: `dispatch`, `job_return`, `svc_lock`,
`svc_unlock`, `intake_release`, `periodic_release`, `deferred_release`,
`deadline_miss`, `budget_event`, `apply_response`, ...), `Timing`, `Slots`,
`Budget` and `Log`. One translation, from the Verus-erased build.

The handwritten files:

- `lean/Sched/Model.lean`, `lean/Sched/Locks.lean`: what each extracted
  `Sched` function returns (`make_pending_ok`, `defer_ok`,
  `clear_release_ok`, `kill_ok`, `start_ok`, `lock_ok`, `unlock_ok`,
  `finish_top_ok`) and what the eligibility test returns (`eligible_ok`);
- `lean/Sched/Views.lean`: the scheduler state as functions over the
  naturals;
- `lean/Sched/Run.lean`: the specification-level run (`Step`, `Reach`):
  the scheduler state's transitions, each Kernel section at its
  transition, and the structure of the scheduler state in a run, the
  Stack Resource Policy included (`Wf.step`);
- `lean/Sched/Window.lean`: the busy-window argument over the naturals;
- `lean/Sched/Stage.lean`: the bound over the run (`stage4`);
- `lean/Sched/Link.lean`: the run's parameters from the Analyzer's inputs
  (`runParams`) and the bound with the response time `analyse_all` reports
  (`property18`);
- `lean/Sched/Entry.lean`, `lean/Sched/Calls.lean`, `lean/Sched/Select.lean`:
  what the Kernel's own functions do to the scheduler state whenever they
  return (`dispatch_eff`, `job_return_eff`, `svc_lock_eff`,
  `svc_unlock_eff`, `periodic_release_eff`, `deferred_release_eff`,
  `deadline_miss_eff`, `intake_release_eff`, `budget_event_eff`,
  `apply_response_r`, `select_some`, `select_none`), and two facts on the
  code alone (`intake_decision_accept`, `budget_event_reported`);
- `lean/Sched/KRun.lean`: the run over the Kernel's functions (`KStep`,
  `KReach`), the proof that each such run is a specification-level run
  (`ksim`), and `property18_kernel`;
- `lean/Sched/Arrive.lean`: the timed run. A Periodic_Task's Job arrives at
  the Task's nominal instant in the Kernel's state, once per instant, with no
  spacing condition; `treach_kreach` derives the spacing `KRun.lean` asks,
  and `property18_timed` is Property 18 over it. Every transition keeps
  each nominal instant or moves it by a period, from the code
  (`kstep_nomrel`; `serve_slot_nomrel` for a served slot of any kind).
- `lean/Sched/SpFrame.lean`, `lean/Sched/SpIntake.lean`,
  `lean/Sched/Sporadic.lean`: the run with sporadic arrivals. `SpFrame`
  shows that every Kernel function of the run but `intake_release` and
  `deferred_release` leaves `Timing`'s `has_last`, `last_due` and
  `deferred_until` (generated from the `TimeKept` proofs of `Time.lean`
  with the fields exchanged); `SpIntake` says what those two do to them
  together with the scheduler state; `Sporadic` defines the run in which a
  Sporadic_Task's Job arrives with the transition that accepts its event, at
  the instant the Kernel records, or at the instant a deferred event was
  deferred to, with no spacing condition, proves that each such run is a
  run of `KRun.lean` (`sreach_kreach`), and states `property18_sporadic`.
  Every transition changes the sporadic timing fields only as `SpRel`
  allows, from the code (`kstep_sprel`, `serve_slot_sprel`).
- `lean/Sched/Time.lean`: the time base on the code. The Kernel's reading
  `now` is written by `observe` alone and never goes back; the responses and
  slot handlers leave it and the nominal instants (`TimeKept`); a timer entry
  serves its slots under one reading (`timer_event_reading`); a
  Periodic_Task's nominal instant moves by exactly its period and the release
  slot is armed for it (`advance_periodic_cases`, `periodic_release_nominal`).
  Not joined to the run's instants (Verification_Plan 7.3).
- `lean/Sched/Timer.lean`: the timer entry on the code. `serve_slot` gives a
  slot the handler of its kind for the slot's own Task (`serve_slot_cases`),
  a returning `timer_event` is a chain of served slots each armed and due
  when served (`timer_event_served`), and a served slot of each kind is the
  run's transition of that kind (`KStep.served_*`). The slot of the end of
  the operating duration is the run's `opend` transition (`served_end`), and
  a Budget event as an entry of its own is read from `budget_event`: kept
  scheduler state without an Overrun or under a recording response
  (`served_bevent`, `served_bevent_recorded`), `Sched::finish_top` under the
  response that ends the Job (`served_overrun`), and `finish_top` followed
  by a response under one that stops or restarts the Partition
  (`served_overrun_partition`). Since 2026-11-17 the run's three Budget
  transitions carry `budget_event`'s own Kernel state. The time base is not
  covered.

`lean/Sched/Slots.lean` proves the Kernel's Verus invariant
`budget_slots_owned` a second time, on the extracted functions: an armed
Budget slot is the executing Job's in every state the run reaches
(`kreachb_bo`), from which the premises of the run's Budget transitions
about the slot follow (`budget_slot_top`, `KStep.served_bevent_reach`).

`lean/Sched/Deadline.lean` proves an invariant Verus did not state until
2026-11-25 (`Kernel::deadline_slots_owned`):
outside the safe state, an armed deadline slot belongs to a Task with a
Release pending or a Job in progress (`kreachs_di`), so the Job of a
served deadline slot is not complete (`deadline_slot_incomplete`,
`KStep.served_deadline_reach`).

`lean/Sched/Restore.lean` (2026-11-25) has two statements Verus proves
over its ghost history: the System_Ceiling is restored by the unlock that
matches a lock across whatever other Jobs did in between
(`ceiling_restored`, over the run of `Sched/Run.lean`), and deadlock
freedom (`deadlock_free`, `kreach_deadlock_free`).

`lean/Sched/MaskFrame.lean` and `lean/Sched/Intakes.lean` (2026-11-25)
have Property 9 (R19.1): a source's mask is lifted only once its MIT
window has passed (`KM`, one theorem per function of the run), every
outcome of an intake masks the source (`intake_release_chain`), and two
effective intakes of a source are at least one MIT apart, with the count
bound (`irun_spaced`, `irun_count`). `MaskFrame.lean` is generated from
`SpFrame.lean` with the relation in place of the equalities, then kept by
hand.

`lean/Sched/Contain.lean` (2026-11-25) has the Health_Monitor's
containment: a fault's event first (`fault_first`), what a response is
(`apply_response_cases`), that its steps are of its Partition's Tasks and
leave the others alone (`apply_response_contained`, `csteps_cont`), the
Partition ended after a stop or a restart (`end_partition_jobs_ended`),
and the flags (`FL`, generated from `SpFrame.lean` like `MaskFrame.lean`).
`lean/Sched/Nvic.lean` restates the Hardware_Model's interrupt controller
and proves its statements against the extracted scheduler state.
`lean/Sched/ArchHw.lean` proves what the entry cores write to the hardware
(PRIMASK, the watchdog, BASEPRI after `apply_core` and the cores that end
in it) over the contract of the `KernelArch` trait as a class (`HSpec`).

Added 2026-11-26: `lean/Sched/ContainMore.lean` (a response does not raise
the System_Ceiling and leaves the other Partitions' Budget accounts),
`lean/Sched/HwMore.lean` (the rest of the Hardware_Model restated: the
MPU's decision and Partition isolation, the masks, the frame, the compare
distance, the EasyDMA footprint), `lean/Sched/ArchHwA1.lean` and
`lean/Sched/ArchHwA1Svc.lean` (BASEPRI after the dispatch of a Job and the
unwind, and kept by a dispatch vector and a supervisor call), and
`lean/Sched/ArchHwBoot.lean` (the vector lines `boot_vectors` sets, the
start's frame, the floating-point access; over `HSpec2`). BASEPRI over an
interrupt entry is not proven in Lean.

`lean/Sched/Arm.lean`, `lean/Sched/StubCode.lean`, `lean/Sched/StubRefine.lean`
and `lean/Sched/StubPaths.lean` (2026-11-26) prove the assembly stubs'
machine code: a semantics and a decoder of the Armv7-M instructions the
stubs use, the stubs' halfwords with what each decodes to, the simulation
of each instruction form of the stub model (`lean/Sched/StubModel.lean`) by
the machine, and each path of each stub. To refresh `StubCode.lean` after
a change of `unsafe_module/stubs.rs`: disassemble a linked Flight_Build
with `llvm-objdump -d --disassemble-symbols=<stub>`, put the halfwords in
the stub's definition (`c1`, `c2` for a `bl`, `u1`, `u2` for a `b.w` out of
the stub), restate the decode theorems, and run `cargo xtask stubs <binary>`,
which compares the binary's halfwords with the file.

`lean/Sched/ArmSp.lean` (2026-11-30) has what `Arm.spWr` does (bits 1 and 0
of SP ignore writes), the rule the comparison of `proofs/aeneas/diff` added.
`lean/Sched/ArmExc.lean` and `lean/Sched/StubExc.lean` have the exception
entry and return on the same machine and the stub model's statements of
them; `lean/Sched/StubMask.lean` the execution priority and the masks, and
each path theorem says that a mask is set (or both are unchanged) at every
state of its run.

`lean/Sched/Plan.lean` (2026-11-26) proves the contracts of `plan.rs` on
the extracted functions (`frame_in_stack`, `plan_frame`, `compare_target`,
`top_active`) and that the Endpoint storage keeps every word between two
entries.

Since 2026-11-17 no transition of the run is modelled by hand: each one
that changes the Kernel's state carries the extracted function's result.
`lean/Sched/Endpoint.lean` reads the Endpoint entry cores and `Bound`'s
`intake` (`bound_intake`, `kernel_intake_cases`, `KStep.bound_intake_run`).
The plan lists every condition of the run (7.3, "What remains").

Regenerating the translation:

```sh
cd crates/rsk-kernel
I='{impl crate::arch::bound::KernelOps for _}'
L='{impl crate::arch::bound::KernelLast for _}'
E='crate::arch::cm4::entry'
T='{impl crate::arch::cm4::entry::Tables for _}'
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$L::last_resort,$I::init,$I::start,$I::eligible,$I::select,$I::dispatch,$I::job_return,$I::svc_lock,$I::svc_unlock,$I::intake,$I::timer_event,$I::fault,$I::fault_of,$I::record_event,$I::observe,$I::settle,$I::job_info,$I::depth,$I::message_permitted,$I::partition_stopped,$I::take_reinit,$I::take_stop_dma,$I::next_compare,$I::basepri_now,$I::top,$I::boot_failed,$I::boot_info,$I::validate,$I::safe_state,$I::task_count,$I::partition_count,$I::source_masked,$I::started,$I::stack_at,$I::is_killed,$I::partition_view,$I::dma_permitted,$I::in_ro_window,$I::config_checksum,$I::layout_checksum,$E::endpoint_send_core,$E::endpoint_recv_core,$E::svc_core,$E::timer_core,$E::irq_entry_core,$E::epilogue_core,$E::fault_core,$E::start_core,$E::boot_core,$E::apply_core,$E::observe_core,$T::binding,$T::dispatch_vector,$T::intake_vector,$T::stack_top,$T::stack_bottom,$T::task_entry_address,$T::irq_count,$T::config_checksum,$T::layout_checksum,$T::timer_vector,$T::priority_bits,$T::boot_expect,$T::fp_flush_to_zero,$T::tick_hz,$T::dma_count,$T::dma,$T::endpoint_count,$T::endpoint,$T::endpoint_storage,$T::signal_count,$T::signal" \
    --include 'rsk_logic::logic::kernel' --include 'rsk_logic::logic::sched' \
    --include 'rsk_logic::logic::time' --include 'rsk_logic::logic::budget' \
    --include 'rsk_logic::logic::log' --include 'rsk_logic::logic::mpu' \
    --include 'rsk_logic::logic::_' --include 'rsk_logic::hw_model::MIN_COMPARE_DISTANCE' \
    --include 'vstd::seq::Seq' --include 'verus_builtin::Ghost' --include 'verus_builtin::_::assume_new' --include 'verus_builtin::Tracked' \
    --dest-file /tmp/kernel.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest ../../proofs/aeneas/lean/Sched /tmp/kernel.llbc
```

Since 2026-11-17 the start set also names the entry cores of
`arch/cm4/entry.rs` (the Endpoint operations, the SVC, timer, interrupt,
unwind, fault, start and boot cores, and through them the dispatch,
intake, EasyDMA and channel functions) and the rest of `KernelOps` they
call: 315 functions on 2026-11-17, none without a body (363 definitions on
2026-11-20, `Layout::validate` the one function among them without a body). The cores are generic over
`KernelOps`, `KernelArch` and `Tables`, which Aeneas translates as
structures of functions. A `Ghost(..)` value built in executable code is
a closure in the build without Verus, which Aeneas rejects in the function
that holds it; the cores build every ghost value through a function of
`arch/cm4/ghostv.rs`, and those seven were kept opaque until 2026-11-20
(declared `axiom` in the output, like `no_history`; see "No opaque function"
below). `lean/Sched/Endpoint.lean` is the first
proof over the entry cores: what `endpoint_send_core` and
`endpoint_recv_core` do to the Kernel (at most one interface call:
`fault`, `record_event` or `intake`), and that an Endpoint operation is
the run's `svc_h` transition, followed by `faulted` for an API misuse.
`lean/Sched/EndpointReinit.lean` (2026-11-29) is the Endpoint state's
side: the re-initialization on a Partition's stop or restart and after a
report, and the peer-state report of the two cores, each beside the Verus
`ensures` it mirrors (the table in its header). The message copy is not in
the translation.

The name of the `.llbc` file gives the Lean file's name (`Kernel.lean`).
The `--include` options make Charon translate the bodies of the
dependency's items and the erased ghost types (without them Aeneas
declares axioms); an inherent method is named `crate::module::_::name`, a
trait method `{impl Trait for _}::name`, and a `--start-from` must name an
item of the crate being compiled (Charon panics on a dependency's). Until
2026-11-20 Aeneas reported errors for `Layout::validate` and its helpers
(returns from inside a loop) and the function was an `axiom` of the output.
Since that date its five functions (`validate`, `validate_kernel_windows`,
`check_apart`, `validate_partition`, `validate_pair` in
`crates/rsk-logic/src/logic/mpu.rs`) run their loops to a verdict, with the
contracts unchanged, and are translated; `lean/Sched/LayoutTotal.lean`
proves that `Layout::validate` returns for every layout and that a layout
it accepts is well formed (`LWf`, after `Layout::wf`); `lean/Sched/LayoutIso.lean`
derives the isolation theorems' hypothesis `LayoutOk` from it. One more thing Aeneas needs of such code: an interval
read through `self` inside a loop whose branches join (`self.shared_code`
in `validate_kernel_windows`) is copied to a local before the loop ("Could
not match the contexts" otherwise). The start set names seven more methods
of `KernelOps` since then (`stack_at`, `is_killed`, `partition_view`,
`dma_permitted`, `in_ro_window`, `config_checksum`, `layout_checksum`), so
that every method the entry cores call has a body.
Since 2026-11-20 `Config::validate`, `validate_partitions` and
`validate_slots` are translated: their loops run to a verdict and the
functions return after them (`lean/Sched/Boot.lean` derives the
configuration's bounds from `Config::validate` returning `true`). Two
things Aeneas needs of such code: no `return` inside a loop, and no
`let x = a == B || c == D;` (the term it emits is typed as a proposition
by Lean; write `if a == B || c == D { true } else { false }`). The start
set also names `top`, `boot_failed`, `boot_info`, `validate` and five
read-only methods of `KernelOps` since that date.
`no_history` (the empty ghost history of `Kernel::new`) was kept opaque
until 2026-11-20: its body constructs a `Ghost` value, which the erased
build turns into a closure that Aeneas does not translate. It was the one
`axiom` of the file at the time;
`property18_kernel` does not depend on it (`#print axioms`).

What Aeneas needs of the source, found on this code: no `Ghost(..)`
expression in a function to translate (ghost state is assigned in `proof`
blocks); no `Option` carried across loop iterations (`Sched::select`
carries an index); an `if` whose branches are a literal and a comparison
gets the type of a proposition (each branch a literal).

### The enables after the boot, and the run that charges a deferred entry (2026-12-03)

Handwritten, with no translation of their own:

- `lean/Sched/BootEnabled.lean`: a boot that passes returns with every
  dispatch vector enabled (`boot_core_en`), and the two from-boot theorems
  without their premise on the enable bits (`property18_from_reset`,
  `property18_window_from_reset`).
- `lean/Sched/Defer.lean`: the run of `Sched/Late.lean` with a deferred
  dispatch vector's entry as a transition that takes up to one dispatch
  (`DStep.defer`), and the bound of `stage4L` over it (`stage4D`), proven
  on a virtual state so that `level_step` and `full_step` apply unchanged.
- `lean/Sched/DeferLink.lean`: that bound for the response time
  `analyse_all` reports (`property18D`); the Analyzer's `spec_od` and
  `spec_oe` are what pays the entries.
- `lean/Sched/DeferK.lean`: the same over the Kernel's functions
  (`property18D_kernel`).
- `lean/Sched/NvicDefer.lean`, `lean/Sched/DeferBoot.lean`: the same on the
  machine with the window (`property18_window_charged`) and from a boot
  that passed (`property18_charged_from_reset`). `execd_kdreach` and the
  machine `MStepD` are generated from `Sched/NvicLate.lean`'s text by a
  script (the `wnest` case is written by hand): after a change to
  `execl_klreach` or `MStepL` the copy needs the same change.

`Sched/DeferLink.lean`'s `coreD` and `property18D` are generated from
`coreL` and `property18L` of `Sched/LateLink.lean` the same way.

Also of 2026-12-03, handwritten: `lean/Sched/NvicSelect.lean` (a nested
entry as the controller's selection; `MStepS` and the last statement are
generated from `Sched/NvicDefer.lean`'s text), `lean/Sched/LevelsVectors.lean`
(`LevelsOk` from `Config::validate`, `VectorsOk` from the boot) and
`lean/Sched/ResetAll.lean` (the from-reset statement with those premises
derived, and the bundle `TablesFacts`; generated from
`Sched/DeferBoot.lean`'s text).

Later on 2026-12-03, handwritten but for the two noted: `lean/Sched/VecPrio.lean`
(no entry core writes a line's priority; its `_prk` family is generated
from the text of `Sched/HwKeep.lean`: after a change there, apply the same
change here), `lean/Sched/NvicCtl.lean` (the controller with its set of
active exceptions; `property18_window_controller`'s statement is generated
from `Sched/NvicSelect.lean`'s text), `lean/Sched/PrioJoin.lean` (equal
configuration images give equal Priorities; `hprio` from the
Config_Checker's answer), `lean/Sched/ApplyReinit.lean` (`apply_core`
re-initializes the Endpoints of every marked Partition) and
`lean/Sched/ResetChecked.lean` (the from-reset statement over these;
generated from `Sched/ResetAll.lean`'s text).

Of 2026-12-03: `lean/Sched/TimerAll.lean` (the timer entry's sweep),
`lean/Sched/ArmCtl.lean` (the processor with its controller as one state),
`lean/Sched/LateWindowM.lean` (one window per Release on the machine) and
`lean/Sched/SvcCall.lean` (a Job's supervisor call: the stub's machine code
with the exception model), all handwritten. `Tab/<Configuration>/Image.lean`
(`RSK_CONFIG_IMAGE` is the image of `CONFIG`) is generated from one
template, like `Proofs.lean` and `Join.lean`; its table translation has
the constant `RSK_CONFIG_IMAGE` in the start set since that day. The proof
is `decide +kernel` after the slot count's cast is rewritten to its
literal (the Lean kernel does not unfold `UScalar.cast`); the literal is
the configuration's `NS`.

Of 2026-12-03, handwritten: `lean/Sched/FaultCall.lean` and
`lean/Sched/IrqCall.lean` (the fault stubs and the interrupt stub's
return-as-entered, composed as `SvcCall.lean`), `lean/Sched/DeferTotal.lean`
(the chargeable deferrals over a stretch's windows) and
`lean/Sched/OnStackInv.lean` (every Job in progress is on the stack, kept
by each function of `Sched/Trace.lean`'s vocabulary and so by every entry
core). After a change to a stub (`cargo xtask stubs`), the three
composition files follow `Sched/StubPaths.lean`'s offsets.

Of 2026-12-06, handwritten (the audit's low findings 22, 107 and 108):
`lean/Sched/OnStackRun.lean` (the on-stack fact at every state of a run of
entries, `arun_onstack`, and a stopped or restarted Partition's Jobs ended),
`lean/Sched/NvicActive.lean` (the machine of `Sched/NvicLate.lean` with the
set of active exceptions as state; `execa_active`: it is the one vector
being served) and `lean/Sched/ChargeHand.lean` (the timer core, a dispatch
and the SVC core of a Job's end hand the charge point's count to the
Kernel).

## The multiparty progress theorem on the checker as compiled (Verification_Plan 5.20)

`lean/Proto/Proto.lean` is the Aeneas translation of `rsk-protocol`'s
`multiparty::accept_multiparty` and everything it calls (`acceptn_exec`,
`wfn_exec`, `projn_exec`, `merge_exec`, `close_rec_exec`, ...), from the
Verus-erased build. No axiom, no `sorry`.

The handwritten files, in import order:

- `lean/Proto/Spec.lean`: the statement. Global and local types, `wfn`,
  the full merge, the projection, `acceptn`, the asynchronous semantics
  (`NStep`, `NReach`) and the waiting set (`NDeadlocked`);
- `Refine`, `Merge`, `Runtime`, `RProj`, `Distinct`, `Binders`,
  `ProjNormal`, `MHead`, `Rel`, `Queue`, `Steps`, `Effects`, `Exists`,
  `Across`, `Node`, `Invariant`: the metatheory, a port of the sections of
  `crates/rsk-protocol/src/multiparty.rs` (refinement, the merge's
  properties, runtime types with messages in transit and their
  projection, the coinductive relation between a role's type and the
  runtime type, its preservation across a send and a receive, the
  invariant of a reachable configuration);
- `lean/Proto/Progress.lean`: `multiparty_progress` and (in
  `Invariant.lean`) `multiparty_reception`, over the syntax;
- `lean/Proto/Exec.lean`: what the extracted functions return
  (`merge_exec_ok`, `projn_exec_ok`, `wfn_exec_ok`, `acceptn_exec_ok`)
  and the two theorems on the checker: `accept_multiparty_progress`,
  `accept_multiparty_reception`.

Regenerating the translation:

```sh
cd crates/rsk-protocol
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::multiparty::accept_multiparty,crate::api::role_ops,crate::progress::certify,crate::theory::proj_exec' \
    --include 'vstd::seq::Seq' --include 'verus_builtin::Ghost' --include 'verus_builtin::Tracked' \
    --include 'vstd::pervasive::_' \
    --dest-file /tmp/proto.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest ../../proofs/aeneas/lean/Proto /tmp/proto.llbc
```

The four start functions are the roots of what `Proto.lean` holds:
`accept_multiparty` (the multiparty checker), `api::role_ops` (the role
tables, `RoleOps.lean`), `progress::certify` (the certificate check,
`Certify.lean`) and `theory::proj_exec` (the two-party projection), none of
which calls another. Until 2026-12-22 this recipe named `accept_multiparty`
alone (audit of 2026-12-20, low): run as written it dropped the other
three and what the two proof files are about, and without the include of
`vstd::pervasive` it left `Vec::set` an axiom. The recipe above was run on
2026-12-22 into a scratch directory: its output is the committed
`Proto.lean` but for the source-line comments of `theory.rs`.

What Aeneas needed of this source: no `Vec::pop` (no model in its library;
`wfn_exec` reads its guard environment and copies it at a recursion), no
`let ... else`, no `match` on a borrowed `Option<&T>` carried past another
call (`merge_ls_exec` takes a copy through `lse_lookup_copy`), and no
short-circuit condition mixing calls and comparisons (`wfn_exec` computes
its three conditions first). The mutually recursive types have no
`induction` tactic in Lean: the structural theorems are written as
mutually recursive functions or by strong induction on a size.

## The register drivers (Verification_Plan, 2026-11-18)

`lean/Hw/Drivers.lean` is the Aeneas translation of
`crates/rsk-kernel/src/arch/cm4/drivers.rs`: the NVIC, TIMER0 and boot
configuration drivers as functions of a register file. `lean/Hw/Model.lean`
(handwritten) gives the register model and proves each driver's effect on
it. `lake build Hw` checks them.

Regenerating the translation:

```sh
cd crates/rsk-kernel
D='crate::arch::cm4::drivers'
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$D::nvic_enable,$D::nvic_disable,$D::nvic_set_pending,$D::nvic_is_pending,$D::nvic_clear_pending,$D::nvic_set_priority,$D::set_prigroup_all_preempt,$D::set_nonbasethrdena,$D::set_disdefwbuf,$D::set_kernel_exception_priorities,$D::svc_clear_pending,$D::stacking_fault_discard,$D::fpu_configure_eager,$D::mpu_enable_background,$D::dwt_enable,$D::timer0::now,$D::timer0::arm,$D::timer0::ack,$D::timer0::cancel,$D::timer0::rearm" \
    --dest-file /tmp/drivers.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/drivers-out /tmp/drivers.llbc
cp /tmp/drivers-out/Drivers.lean ../../proofs/aeneas/lean/Hw/Drivers.lean
```

`lean/Sched/ApplyOn.lean` (2026-11-27) holds the two definitions Aeneas
gives for `apply::apply_on` that no other translation has: the trait
`Leaves` and the function. The run below also prints the types `Action`
and `View` (in `Sched/Kernel.lean`) and the trait `Regs` with the
register drivers (in `Hw/Drivers.lean`), the same text as there; the file
imports both and keeps only the two. `lean/Sched/ApplyHw.lean`
(handwritten) proves the `KernelArch` contract of `apply_on` on the
register model.

```sh
cd crates/rsk-kernel
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::arch::cm4::apply::apply_on' --include 'rsk_logic::logic::mpu' \
    --dest-file /tmp/apply.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/apply-out /tmp/apply.llbc
# Sched/ApplyOn.lean: the header of that file, then `Leaves` and `apply_on` of /tmp/apply-out/Apply.lean
```

`lean/Sched/ResetShell.lean` (2026-11-29) holds the five definitions Aeneas
gives for the reset path's shells that `Sched/Kernel.lean` does not have:
the trait `ShellEnv`, `mirror_events` (empty without the HIL build's
feature), `boot_shell`, `start_shell` and `reset_shell`
(`crates/rsk-kernel/src/arch/cm4/mod.rs`). The run's other 83 definitions
are those of `Sched/Kernel.lean`, the same text but for the line numbers of
the `Source:` comments (compared by a script when the file was made); the
file imports `Sched.Kernel` and keeps only the five.
`lean/Sched/NoReentry.lean` proves over them that the reset path holds
PRIMASK from its first action to the start's clear (`reset_bracket`).

```sh
cd crates/rsk-kernel
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::arch::cm4::reset_shell' \
    --include 'rsk_logic::logic::kernel' --include 'rsk_logic::logic::sched' \
    --include 'rsk_logic::logic::time' --include 'rsk_logic::logic::budget' \
    --include 'rsk_logic::logic::log' --include 'rsk_logic::logic::mpu' \
    --include 'rsk_logic::logic::_' --include 'rsk_logic::hw_model::MIN_COMPARE_DISTANCE' \
    --include 'vstd::seq::Seq' --include 'verus_builtin::Ghost' --include 'verus_builtin::_::assume_new' --include 'verus_builtin::Tracked' \
    --dest-file /tmp/reset.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/reset-out /tmp/reset.llbc
# Sched/ResetShell.lean: the header of that file, then /tmp/reset-out/Reset.lean from `ShellEnv` to the end
```

`lean/Sched/LastShell.lean` (2026-12-01) holds the three definitions Aeneas
gives for the handlers of last resort after their diagnostics that no other
translation has: the trait `LastResort`, `last_resort_shell` and
`panic_shell` (`crates/rsk-kernel/src/arch/cm4/mod.rs`). The run's other two
definitions are the constant `EV_PANIC` of `Sched/Kernel.lean` and the trait
`ShellEnv` of `Sched/ResetShell.lean`, the same text but for the line
numbers of the `Source:` comments (compared by a script when the file was
made); the file imports `Sched.ResetShell` and keeps only the three.
`lean/Sched/LastResortShell.lean` proves over them that the shell is one
`kernel_fault` and then the system safe state.

```sh
cd crates/rsk-kernel
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::arch::cm4::panic_shell' --include 'rsk_logic::logic::log::EV_PANIC' \
    --dest-file /tmp/last.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/last-out /tmp/last.llbc
# Sched/LastShell.lean: the header of that file, then /tmp/last-out/Last.lean from `LastResort` to the end
```

`lean/Sched/SvcShell.lean` (2026-12-15) holds the definitions Aeneas gives
for the supervisor call's two shells that no other translation has
(`pins_enter`, `pins_running`, `svc_check_shell`, `svc_shell`); the run's
others are those of `Sched/Kernel.lean`, `ResetShell.lean` and
`SvcCheck.lean` (compared by a script when the file was made).

```sh
cd crates/rsk-kernel
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::arch::cm4::svc_shell' --start-from 'crate::arch::cm4::svc_check_shell' \
    --include 'rsk_logic::logic::kernel' --include 'rsk_logic::logic::sched' --include 'rsk_logic::logic::time' \
    --include 'rsk_logic::logic::budget' --include 'rsk_logic::logic::log' --include 'rsk_logic::logic::mpu' \
    --include 'rsk_logic::logic::_' --include 'rsk_logic::hw_model::MIN_COMPARE_DISTANCE' \
    --include 'vstd::seq::Seq' --include 'verus_builtin::Ghost' --include 'verus_builtin::_::assume_new' --include 'verus_builtin::Tracked' \
    --dest-file /tmp/svc.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/svc-out /tmp/svc.llbc
# Sched/SvcShell.lean: the header of that file, then the four definitions of /tmp/svc-out/Svc.lean
```

`lean/Sched/HoldCore.lean` and `lean/Sched/EntryShells.lean` (2026-12-16)
hold the last step of every Kernel entry (`entry::hold_core`, with
`Slots::next_except`, `BudgetNext` and `PendRead`) and the three entry
shells that no other file has. Both, and since that date `SvcShell.lean`
too, come from one run: the command for `Sched/Kernel.lean` above with
these added to its `--start-from`, and `C='crate::arch::cm4'`,
`E="$C::entry"`, `B='{impl crate::arch::bound::BudgetNext for _}'`:

```sh
$E::hold_core,$B::budget_next,$C::irq_entry_shell,$C::svc_shell,$C::svc_check_shell,$C::epilogue_shell,$C::fault_shell
```

The run's other definitions are those of `Sched/Kernel.lean`. What is
proven over them: `Sched/HoldSpec.lean` (the last step), `CmpCores.lean`
(the compare when a core returns), `BudgetHold.lean` (Property 18 without
the one-Budget-event assumption), `HoldReg.lean` with `Hw/IsPending.lean`
(the same on the register model).
`Sched/Withdrawn.lean` (2026-12-16): the Budget event of a Job whose
preemption is withdrawn is armed again as it was (`Kernel::settle`).
`Sched/HeldSlot.lean`, `Sched/HeldEvent.lean` (2026-12-16): no Kernel
function but `dispatch` touches that event while it is held, so the same
holds across any entries in between that dispatch no Job.

`lean/Sched/MpuDrivers.lean` (2026-12-15) holds the MPU load and its
encoders (`drivers::mpu`); the run's types and the trait `Regs` are those
of `Sched/Kernel.lean` and `Hw/Drivers.lean`.

```sh
cd crates/rsk-kernel
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::arch::cm4::drivers::mpu::mpu_load' --include 'rsk_logic::logic::mpu' \
    --dest-file /tmp/mpu.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/mpu-out /tmp/mpu.llbc
# Sched/MpuDrivers.lean: the header of that file, then /tmp/mpu-out/Mpu.lean without the types and `Regs`
```

`lean/Sched/PrioImageGen.lean` (2026-12-15) holds the Analyzer's comparison
of its Task list with the binary's configuration image; the run's `TaskIn`
is that of `Rta/Rta.lean`.

```sh
cd crates/rsk-analyzer
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::image_v::priorities_agree' --dest-file /tmp/img.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/img-out /tmp/img.llbc
# Sched/PrioImageGen.lean: the header of that file, then /tmp/img-out/Img.lean without `TaskIn`
```

The handwritten files over these: `Sched/WorldTop.lean`, `WorldRoom.lean`,
`SvcFrameWords.lean`, `SvcServe.lean`, `MpuHw.lean`, `OneFile.lean`,
`BootCfg.lean`, `PrioImage.lean`, `Tab/Qemu/PrioImage.lean` and
`Tab/Qemu/WitnessRoom.lean`. Since 2026-12-16 also `Sched/WindowStub.lean`,
`WindowFault.lean` and `Tab/Qemu/WitnessWindow.lean` (entries nested in a
stub's window) and `Sched/OwedJoin.lean` (the owed unwinds counted on the
machine and in the run, joined). Since 2026-12-17 also
`Sched/OwedFree.lean` (no stub entry of a dropped Release is free).

Property 18 on a whole case (2026-12-16; all handwritten, no new
translation): `Rta/Compute.lean` and `Rta/Eval.lean` (copies of the
Analyzer's functions that the Lean kernel can evaluate, each proven to
agree with the translation), `Sched/BootOk.lean`, `Sched/JobRuns.lean`,
`Tab/Qemu/WitnessAnalysis.lean`, `WitnessBoot.lean`, `WitnessChecked.lean`
and `WitnessTiming.lean`.

`lean/Hw/TimeBase.lean` (2026-11-26) is the Aeneas translation of
`ArchState::extend` (`crates/rsk-kernel/src/arch/cm4/plan.rs`), the wrap
extension of the 32-bit counter, which the Kernel's translation does not
reach. `lean/Hw/TimeBaseProofs.lean` (handwritten) proves its contract,
the induction over a sequence of readings, and that `timer0::now` over the
register model returns the true instant. Charon does not take an inherent
method as a start, so the start is the module, with the constructor (its
ghost fields are closures) and the functions already in
`lean/Sched/Kernel.lean` left out:

```sh
cd crates/rsk-kernel
P='crate::arch::cm4::plan'
../../../aeneas/charon/bin/charon cargo --preset=aeneas --start-from "$P" \
    --include 'verus_builtin::Ghost' --include 'vstd::seq::Seq' \
    --include 'verus_builtin::Tracked' --include 'rsk_logic::logic::endpoint::_' \
    --exclude "$P::_::new" --exclude "$P::top_active" --exclude "$P::frame_in_stack" \
    --exclude "$P::plan_frame" --exclude "$P::compare_target" \
    --dest-file /tmp/extend.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/extend-out /tmp/extend.llbc
cp /tmp/extend-out/Extend.lean ../../proofs/aeneas/lean/Hw/TimeBase.lean
```

## The Generator's arithmetic and the Config_Checker's core (Verification_Plan, 2026-11-18)

`lean/Tools/Gen.lean` and `lean/Tools/Cc.lean` are the Aeneas translations
of `crates/rsk-gen/src/derive_v.rs` and `crates/rsk-confcheck/src/derive_v.rs`;
`lean/Tools/GenProofs.lean` and `lean/Tools/CcProofs.lean` (handwritten)
prove of each function what its Verus contract states. `lake build Tools`
checks them. The two proof files do not import each other: the tools'
specifications are written apart (R26.1).

Regenerating the translations:

```sh
cd crates/rsk-gen
D='crate::derive_v'
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$D::priority_byte,$D::ceiling,$D::slot_plan,$D::scale,$D::scale_nearest,$D::region_log2,$D::nesting_depth,$D::lock_capacity" \
    --dest-file /tmp/gen.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/gen-out /tmp/gen.llbc
cp /tmp/gen-out/Gen.lean ../../proofs/aeneas/lean/Tools/Gen.lean

cd ../rsk-confcheck
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$D::encode_level,$D::ceiling_of,$D::sum_checked,$D::levels_of,$D::size_of,$D::aligned,$D::disjoint,$D::stack_fits" \
    --dest-file /tmp/cc.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/cc-out /tmp/cc.llbc
cp /tmp/cc-out/Cc.lean ../../proofs/aeneas/lean/Tools/Cc.lean
```

`lean/Tools/GenAccept.lean` and `lean/Tools/CcImage.lean` (2026-11-26) are
the translations of the Generator's acceptance check
(`crates/rsk-gen/src/accept_v.rs`) and of the Config_Checker's image
functions (`crates/rsk-confcheck/src/image_v.rs`: the checksum, the three
decoders and image checks, the storage-placement check).
`lean/Tools/GenAcceptProofs.lean` and `lean/Tools/CcImageProofs.lean`
(handwritten) prove what Verus proves of them; `lean/Tools/CrcSpec.lean`
is the one definition of CRC-32 that the Config_Checker's checksum and the
Kernel's (`lean/Sched/Crc.lean`) are proven against;
`lean/Tools/FlagLoop.lean` has two loop rules. What Aeneas needed of these
sources: no `return` inside a loop unless the loop is the last statement
of its function, and no loop nested in another; the loops are functions of
their own or end by a flag. Since 2026-12-02 `Tools/GenAccept.lean` also
holds `image_v::accept_image` (the image `accept` is run on), proven in
`lean/Tools/GenImageProofs.lean`; Aeneas refused its four loops inside the
one function and over the whole `Generated` ("Unreachable"), so each is a
function over the one vector it reads. `Tools/Gen.lean` has `scale_nearest`
since the same date (`scale_nearest_spec` in `Tools/GenProofs.lean`).

Also of 2026-12-02, handwritten and with no translation of their own:
`lean/Tools/LinkCalls.lean` (a path of a body with calls, and what
certificates balanced at their exits give: a call returns with SP not
lower, SP inside nested calls is within the sum of the frames on the call
chain), `lean/Sched/LateWindow.lean` (one window of a lower-Priority stub
per Release, on the run of `Sched/Late.lean`) and `lean/Sched/SvcReply.lean`
(the request words and the reply word of a supervisor call on the
exception model).

```sh
cd crates/rsk-gen
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::accept_v::accept,crate::image_v::accept_image' --dest-file /tmp/acc.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/acc-out /tmp/acc.llbc
cp /tmp/acc-out/Acc.lean ../../proofs/aeneas/lean/Tools/GenAccept.lean

cd ../rsk-confcheck
D='crate::image_v'
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$D::crc32,$D::image_is,$D::layout_image_is,$D::endpoint_image_is,$D::storage_placed_ok,$D::storage_in_kernel_ram_ok" \
    --dest-file /tmp/img.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/img-out /tmp/img.llbc
cp /tmp/img-out/Img.lean ../../proofs/aeneas/lean/Tools/CcImage.lean
```

`lean/Tools/Elf.lean` is the translation of the ELF reader (`rsk-elf`'s
`reader_v`), and `lean/Tools/ElfProofs.lean` and
`lean/Tools/ElfImageProofs.lean` (handwritten) prove what Verus proves of
it. Since 2026-12-04 it includes the one-image check (`placed_in`,
`first_overlap`, `one_image_check`) and `segment_bytes`; `first_overlap`
is a function of its own because a return from an inner loop is a break to
the outer one, which Aeneas does not translate:

```sh
cd crates/rsk-elf
D='crate::reader_v'
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$D::parse,$D::symbols,$D::lookup,$D::read_at,$D::one_image_check,$D::segment_bytes" \
    --dest-file /tmp/elf.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/elf-out /tmp/elf.llbc
cp /tmp/elf-out/Elf.lean ../../proofs/aeneas/lean/Tools/Elf.lean
```

## No opaque function since 2026-11-20

Until 2026-11-20 the translation kept eight functions opaque (`axiom`):
`Kernel::no_history` and the seven helpers of `arch/cm4/ghostv.rs`, each of
which builds a `Ghost` value, a closure in the build without Verus. Each now
has two bodies: the verified one under `cfg(verus_keep_ghost)`, and in every
other build `Ghost::assume_new()`, which constructs the zero-sized marker
with no closure. The extraction command above therefore has no `--opaque`
option and includes `assume_new`'s body; `Sched/Kernel.lean` declares no
`axiom`, and `Sched/GhostTotal.lean` proves the eight return. What this
costs: for these eight functions the compiled text is not the verified
text. Both produce the same zero-sized value.

## The generated tables (`Tab`) and their adapter

Kernel_Arch reads the generated tables through `SysTables`
(`arch/cm4/mod.rs`), which forwards each method of `Tables` to the system
crate. Since 2026-11-20 the system crate's contract is two traits:
`SystemTables` (the constants and the accessors, pure functions of their
argument) and `System: SystemTables` (the Kernel static, the Task entry
functions, the safe state). `SysTables` depends on `SystemTables` alone, so
that it involves no function-pointer type (Aeneas: "Arrow types are not
supported yet") and is part of `Sched/Kernel.lean` (`$T` in the start set
above). `Sched/TablesAdapter.lean` proves that every method of the adapter
returns when the `SystemTables` under it does (`STabT`), and
`Sched/CoreSys.lean` states the entry cores' theorems with that.

`Tab/<Configuration>/Tables.lean` is the translation of `impl SystemTables
for Sys` of one configuration's system crate, one directory for each of the
P1 demo's thirteen configurations and one for the HIL stimulus application:

```sh
cd apps/p1-demo/system          # or apps/hil-stimulus/system
I='{impl rsk_kernel::arch::SystemTables for _}'
../../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from "$I::dma,$I::signal,$I::endpoint,$I::endpoint_storage,$I::binding,$I::dispatch_vector,$I::intake_vector,$I::stack_top,$I::stack_bottom,$I::IRQ_COUNT,crate::RSK_CONFIG_IMAGE" \
    --include 'rsk_kernel::arch::_' --include 'rsk_logic::logic::_' \
    --opaque 'rsk_kernel::arch::cm4::unsafe_module::hw::_::base' \
    --dest-file /tmp/tables.llbc -- --lib <features>
../../../../aeneas/bin/aeneas -backend lean -dest ../../../proofs/aeneas/lean/Tab/<Configuration> /tmp/tables.llbc
```

`<features>` is empty for `Qemu` and `Stimulus`, and `--no-default-features
--features <f>` otherwise, with `<f>` = `qemu-flood` (`QemuFlood`),
`nrf52840`, `timing`, `timing-short`, `response`, `stress`, `stress-short`,
`isolation`, `cycles`, `cycles-fpu`, `plain-measure` (`Measure`),
`coverage-kernel` (`Coverage`).

Since 2026-12-21 `cargo xtask check` compares the `RSK_CONFIG_IMAGE` of
every `Tab/<Configuration>/Tables.lean` with the generated crate of the
declaration the file names (`xtask/src/checks/lean_tables.rs`): a
declaration whose Tasks, Resources, Partitions or times changed needs its
translation regenerated. The Endpoint, DMA, signal and binding tables are
not in that image; after a change to one of them regenerate by hand.

Until 2026-12-02 the Endpoint table `ENDPOINTS` was kept opaque (`--opaque
'crate::ENDPOINTS'`): with its content, Lean took more than 17 minutes and
11 GB to elaborate the QEMU configuration's file. The cost is in the form,
not the data: with the entries written inside the one array literal the
time grows about sixty-fold per entry (one: under a second; three: 28 s).
The Generator now emits one constant per Endpoint (`ENDPOINT_<k>`) and the
table of their names, compiled to the same bytes, and the table is
translated with its content.
`EndpointStorage::base` is a pointer cast of the Kernel_Unsafe_Module and
stays opaque. `Tab/<Configuration>/Proofs.lean` (one template, the table
sizes and the case splits over them differ) proves that every translated
accessor returns for every argument, and since 2026-12-02 that a dispatch
binding names a Task of the configuration (`binding_dispatch_lt`). Since
2026-12-03 the start set has the constant `IRQ_COUNT` (one definition more
in each file) and the proofs have what the walk of `binding` answers
(`binding_post`), the three clauses of `TabOk` for the configuration
(`tabok_bind_vec`, `tabok_vec_bind`, `tabok_intake_bind`) and that a
dispatch is bound only to one of the board's lines
(`binding_dispatch_range`), and that the dispatch vectors ascend in Task
order (`dispatch_vector_ascending`). Until 2026-11-20 `dispatch_vector`, `intake_vector`,
`stack_top` and `stack_bottom` indexed their table with the argument and
failed outside its range; the Generator now emits a test of the argument.

**Since 2026-12-03 (later) a `Tab/<Configuration>/Tables.lean` is the
Aeneas output with one post-processing step**: the translation's own copy
of `rsk_kernel::arch::cm4::entry::Binding` is deleted and
`public import Sched.Kernel` added, so that `binding` returns the Kernel's
type (both copies declared the instance `instDiscriminantBindingIsize` at
the root, and no file could import the two). After regenerating a table
translation, apply the same step (delete the `Binding` block, add the
import). `Tab/<Configuration>/Join.lean` (one template) then proves the
bundle of table premises the Property 18 theorems ask (`TablesFacts`,
`Sched/ResetAll.lean`) of the Kernel's adapter over any `SystemTables`
instance whose `binding`, `dispatch_vector`, `intake_vector` and
`IRQ_COUNT` are the generated ones. The other types of a table
translation are still its own copies, and the paragraph below stands for
the accessors' totality.

Each `Tab` file is a translation of a system crate, in that crate's
namespace with its own copy of the Kernel's types. No theorem identifies
its functions with the fields of the `SystemTables` that
`Sched/TablesAdapter.lean` speaks of: `STabT` states of an abstract
`SystemTables` what `Tab/<Configuration>/Proofs.lean` proves of the
generated functions, and the two meet by name. A single translation holding
both would need the adapter reachable from an item of the system crate.

## The register drivers return (`Hw/Total.lean`)

`Hw/Total.lean` proves that each driver of `arch/cm4/drivers.rs` returns
for every argument, over a register file whose reads and writes return
(`RegsT`) and a time extension that returns (`ExtendT`). The real
`KernelArch` implementation (`Cm4Hw`, `entry.rs`) and the functions between
it and the drivers (`unsafe_module/hw.rs`) are not translated: Aeneas stops
on raw-pointer dereferences, a function pointer and a ghost closure in
them. `HwT` (`Sched/CoreTotal.lean`) therefore remains an assumption, with
this file as the part of it that is Kernel code outside the
Kernel_Unsafe_Module.

Since 2026-12-02 `Hw/ExtendTotal.lean` gives `ExtendT` of the extension the
Kernel has (`archExtend`, from `extend_total` of `Hw/TimeBaseProofs.lean`)
and states the three drivers of the time base on the register model with
no class assumed.

## The Link_Checker (`lean/Tools/Link.lean`)

The certificate checker, the two static decoders and, since 2026-11-27, the nodes, the bounds and the body certificate (`bound_v.rs`, `flow_v.rs`) of `crates/rsk-link`:

```
cd crates/rsk-link
../../../aeneas/charon/bin/charon cargo --preset=aeneas \
    --start-from 'crate::cert::check,crate::thumb::decode16_static,crate::thumb::decode32_static,crate::thumb::resolved,crate::bound_v::frame_of,crate::bound_v::dynamic_of,crate::bound_v::direct_of,crate::bound_v::unread_of,crate::bound_v::msp_value,crate::bound_v::jobs_bound,crate::flow_v::flow_ok' \
    --dest-file /tmp/link.llbc -- --lib
../../../aeneas/bin/aeneas -backend lean -dest /tmp/link-out /tmp/link.llbc   # copy Link.lean to lean/Tools/
```

No axiom in the output (`count_ones` is written out as `ones16` in
`thumb.rs` for that; `rotate_right` as a shift in `thumb_expand_imm`, since
2026-11-27, for the same reason). After a change of `cert.rs` or of the
decoders in `thumb.rs`, of `bound_v.rs` or of `flow_v.rs`: regenerate, then
`lake build Tools` (`Tools/LinkBoundProofs.lean`, `Tools/LinkFlowProofs.lean`
and `Tools/LinkFlowCert.lean` are over the last two). A function that
returns from inside a loop nested in a branch, or pushes in several arms
of a match, is not translated: end the loop by a flag, push in one place. `Tools/LinkThumbProofs.lean` (the 16-bit decoder),
`Tools/LinkThumbUnread.lean` (`thumb_expand_imm`, `sp_unread`) and
`Tools/LinkThumbProofs32.lean` (the 32-bit decoder) follow the extracted
functions line by line: a new test in a decoder is one or two more `step`s
there and one more condition in `D16`, `D32` or `Unread` of
`Tools/LinkThumbDefs.lean`, and every case after it in `decode32_spec`
gains one `if_neg` in its rewriting of `D32`. `rw` does not go under
`decide (Unread a b)` (the instance depends on the term): turn the goal
into an equivalence first (`unread_open`).

