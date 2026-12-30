# Components: what is proved of each, and how

Written 2026-12-04 from the tree as it stood after the day's last batch of Kernel changes.

This is a list of the project's components. For each it says what is proved, from memory safety and arithmetic up to the high-level properties, and then how that is done in the literal sense: which tool, on what text, by what kind of statement. It does not list single theorems and it does not repeat every assumption; `docs/proofs_and_assumptions.md` has the assumptions row by row and `docs/proof_coverage.md` has the history.

**Where the figures come from.** Counts marked "run today" were produced by a run on 2026-12-04: Verus on `rsk-logic` (353 verified), `rsk-kernel` (489), `rsk` (78) and `rsk-gen` (327); the Lean build of every library (3,779 jobs, no error); the App_Prover on `pm-core` (197 files, under both solver pairs) and on one demo Partition (51 files, one pair); 915 entries in the mutation register. Every other figure is quoted from the document named beside it and was not re-run for this one. The verification job, Kani and the rig campaign were not run on this tree.

## 1. The ways a thing is proved here

Each later row names one or more of these by its letter.

**A. A Verus contract on a function of the flight source.** The function carries `requires` and `ensures`; Verus proves the body meets them for every input, and that no arithmetic leaves its type, no index is out of range and nothing panics. The executable code is the same text with the ghost parts erased. For example, the function that places a new Job's stack frame:

```rust
pub fn plan_frame(floor: u32, bottom: u32, top: u32) -> (frame: Option<u32>)
    ensures
        frame.is_some() ==> frame.unwrap() % 8 == 0,
        frame.is_some() ==> bottom <= frame.unwrap(),
        frame.is_some() ==> frame.unwrap() + FRAME_BYTES <= floor,
        frame.is_none() ==> floor > top || floor < FRAME_BYTES || ((floor - FRAME_BYTES) / 8) * 8 < bottom,
```

**B. A Verus invariant carried by every function.** One predicate (`Kernel::inv`) is a precondition and a postcondition of every Kernel function, so a clause added to it is proved of every state between calls. For example, the clause added today:

```rust
// in Kernel::inv_unrecorded
&&& (self.safe_state ==> self.no_release())
```

A statement that cannot be a clause of `inv` (it is false for a few lines inside some function) is carried beside it by name, as `deadline_slots_owned` is.

**C. A Verus model with lemmas.** A specification-only structure stands for something that is not Rust: the hardware (`hw_model.rs`: the NVIC, BASEPRI, the MPU's decision, the exception frame), the assembly stubs (`stub_model.rs`), the ghost history of a run (`history.rs`). Proof functions state facts of the model (`lemma_dispatch_takes_iff`, `lemma_ceiling_restored`), and exec functions are tied to it by contracts that say which model step a call is.

**D. A trusted Verus specification.** A function whose body Verus does not read (`#[verifier::external_body]`) with a contract that is assumed: one volatile register access, one instruction, a supervisor call seen from the Partition. Each is registered in `docs/proof_assumptions.toml`, and `cargo xtask check` fails on one that is not.

```rust
#[verifier::external_body]
fn cell_with_own<T, R, F: FnOnce(&mut T) -> R>(cell: &ResourceCell<T>, f: F) -> (r: R)
    requires forall|v: &mut T| #[trigger] f.requires((v,)),
    ensures exists|v: &mut T| #[trigger] f.ensures((v,), r),
```

**E. A Lean theorem on the extracted code.** Charon and Aeneas translate the compiled crate (ghost code erased) into Lean definitions (`Sched/Kernel.lean`, `Tools/*.lean`, `Tab/*`). Hand-written theorems are about those definitions, so they are about the code as compiled from MIR, not about the Verus text. For example, proved today:

```lean
theorem periodic_release_made
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k')
    (hkind : ∀ tc, cfg.tasks.index_usize (UScalar.cast .Usize t) = ok tc → tc.kind = logic.KIND_PERIODIC)
    … (hrel : rel k.sched t.val = 0) (hsafe : k.safe_state = false) :
    logic.sched.Sched.make_pending k.sched cfg t = ok k'.sched
```

Totality ("the function returns for every input", which is no overflow, no bad index and no panic on the compiled code) is a theorem of this kind too (`Sched/CoreTotal.lean`, `Sched/TotalTime.lean`).

**F. A Lean model with a run.** A transition system written by hand in Lean whose steps carry results of the extracted functions (`KStep`: a release, a dispatch, a lock, each with the Kernel function's equation as a premise), and theorems by induction over its runs (Property 18). What links a run to an execution of the machine is stated as a hypothesis or proved separately (`Follows`, `Along`).

**G. A Lean class of assumptions.** What a proof takes of something outside the translation is a structure of statements (`HSpec`: the hardware trait's contract; `LSpec`: three instructions set what they say), and the theorems are for any instance. Where an instance can be built from proven parts it is (`archM`, the register model).

**H. A Lean machine semantics.** A transcription of the Armv7-M instructions the stubs use, with a decoder (`Sched/Arm.lean`, `Sched/ArmExc.lean`), and theorems that the stubs' machine code, read as halfwords from a linked binary, runs to the state the stub model gives.

**I. A Creusot contract (the App_Prover).** Attributes on Application code, proved by Why3's solvers; every member is proved under two solver pairs. For example, on the pacing step's accounting, added today:

```rust
#[cfg_attr(creusot, creusot_std::macros::ensures((match c {
    Chamber::A => (*st).chamber@[0].unconfirmed || (*st).chamber@[1].unconfirmed,
    Chamber::V => (*st).chamber@[1].unconfirmed }) ==> ^st == *st))]
fn account(p: &Params, st: &mut State, c: Chamber, instant: Micros)
```

A contract marked `trusted` is assumed (the `rsk` calls whose bodies end in a supervisor call).

**J. A Kani harness.** A function under `#[kani::proof]` that the bounded model checker runs on the compiled code with symbolic inputs: bit-precise, for the sizes of one configuration. It is a second check of things Verus proves for every size, and the first check of bit encodings.

```rust
#[kani::proof]
fn uj_007_frame_layout() {
    let entry: u32 = kani::any();
    let tramp: u32 = kani::any();
    …
```

**K. A verified checker run on every build.** The property is of one binary or one configuration, so a function proved correct (A, often E as well) decides it at build time and the build fails on "no": the Generator's `accept` and `own_accept`, the Config_Checker's image checks, the Link_Checker's `flow_ok`, the Protocol_Checker's `certify`.

**L. A compile-time rule.** The Rust type checker or a constant assertion refuses the program: a Critical_Section entered twice is `E0499`; a `Plain` message type with padding fails a `const` assertion. Each rule has a crate in `xtask/fixtures/api-misuse` that must not compile.

**M. A mutant.** Not a proof: a registered change to the source or to a Lean file that the named proof must reject (`docs/proof_mutations.toml`, 915 entries; `cargo xtask mutations`). It shows a statement is not vacuous.

## 2. The Kernel's logic (`crates/rsk-logic`)

| Component | What is proved | How |
|---|---|---|
| Every function of the crate | No overflow, no index out of range, no panic; the invariant kept | A and B on the source (353 verified, run today). E on the compiled code: each function returns (`Sched/Total*.lean`). J: 17 harnesses at the demo's sizes |
| Scheduler (`sched.rs`) | The Task dispatched is the one `select` returns and is eligible; a preempted Job resumes last in, first out; mutual exclusion and the ceiling protocol; at most one lower Critical_Section blocks a Release | A: postconditions of `select`, `start`, `lock`, `unlock`, `finish_top`. E: the same on the extracted functions (`Sched/Select.lean`, `Sched/Blocking.lean`) |
| Scheduler over a run | The System_Ceiling is restored by the unlock that matches a lock; no deadlock | C: lemmas over the ghost history. F: `Sched/Restore.lean`, `Sched/RestoreK.lean` over the run of the Kernel's functions |
| Time base (`time.rs`) | A Periodic_Task is released at offset plus k periods with no drift; a timer entry serves only armed, due slots, and reaches every slot | A: `timer_event`'s postcondition names, for every Periodic_Task due at the entry, that its Release was served (`periodic_release_served`). E: `Sched/Timer.lean`, `Sched/TimerAll.lean` |
| Sporadic intake | A Release is accepted only with none held and one MIT since the last; an interrupt source is masked for one MIT; the count of effective intakes is bounded | A and B (`intakes_linked` is a clause of `inv`); C: `lemma_intake_count_bound`. F: `Sched/Intakes.lean`, `Sched/MaskFrame.lean` |
| Budget accounting (`budget.rs`) | Time is charged only to the executing Job; an Overrun is detected and reported once per Job; an armed Budget slot is the top Job's | A: `timer_event`'s clause on every account; B: `budget_slots_owned`. E: `Sched/Overrun.lean`, `Sched/Slots.lean` |
| Deadline events | An armed deadline slot belongs to a Task with a Release pending or a Job in progress | B beside `inv` (`deadline_slots_owned`). E: `Sched/Deadline.lean` |
| The safe state | No Release is pending or deferred in it; a deadline or Budget event served in it takes no effect; an entry that starts in it changes nothing | B: the clause shown in section 1, since today. A: clauses of `serve_slot` and `timer_event`. M: two mutants, killed today |
| Health_Monitor (`apply_response`, `fault`) | The event is recorded first; a response other than the safe state changes only its own Partition's Tasks; other Partitions' Jobs, flags, accounts and timer slots are as they were | A: `response_applied`, `violation_applied`. E: `Sched/Contain*.lean`, on the compiled functions and for every state a run reaches |
| Slots, Endpoint index state, event log | Each refines its abstract model (a map, a sequence) | A: a `view()` and postconditions against it |
| Boot validation (`Config::validate`, `Layout::validate`) | A configuration it accepts is well formed | A: `ok ==> self.wf()`. E: `Sched/Boot.lean` (`CfgW` from the compiled validation) |
| Handlers of last resort | From any Kernel state, with nothing assumed of the log's indices, they return in the safe state | E: `Sched/LastResort.lean`. J: one harness |

## 3. Memory, the MPU and buffers

| Component | What is proved | How |
|---|---|---|
| Memory layout and MPU views (`mpu.rs`) | Partition views share nothing writable; no view grants Kernel memory or a Kernel peripheral; a read-only window is not writable; no address below a Partition's stack is writable, so a stack overflow faults | A: lemmas from `PartitionLayout::wf` (`lemma_below_stack_faults`). C: the MPU's decision is the hardware model's. J: the RBAR and RASR words encode the view, bit for bit |
| Buffer checks (`dma_permitted`, `message_permitted`) | Each answers exactly its definition; an EasyDMA request is granted only for the owner's permitted buffer | A: `ok == spec_…`. J: `dma_permitted_matches_recomputation` |
| Kernel RAM and the Endpoint storage | A Job that writes only what its view grants leaves Kernel RAM as it was, so a stored message is the one a later receive copies out | C: `lemma_kernel_ram_kept_between_entries`. K: the Config_Checker's `storage_in_kernel_ram_ok` on each binary. E: the join of that check to the Kernel's premise (`Sched/StorageJoin.lean`) |
| Stack use | No function's frame, and no chain of calls, exceeds the stack it runs on | K: the Link_Checker reads the binary. See section 8 |

## 4. Kernel_Arch (`crates/rsk-kernel`)

| Component | What is proved | How |
|---|---|---|
| Entry cores (`arch/cm4/entry.rs`): supervisor call, interrupt, time base, unwind, fault, start, boot | No overflow, no bad index, no panic; the per-level records agree with the Kernel's preemption stack; BASEPRI is the value the Kernel's state calls for; the one vector pended is the selected Task's; the view loaded is the dispatched Job's Partition's | A: each core's `ensures` (489 verified, run today), over the hardware trait whose contract is C. E: every core returns and keeps the invariant (`Sched/CoreTotal.lean`); the hardware clauses again over G (`Sched/ArchHw*.lean`). J: `arch_records_match_the_stack_over_kernel_entries` |
| Entry cores, stack exhaustion | A dispatch into a Partition whose stack has no room is that Partition's fault, not the Kernel's | A: `stack_violation_core`. A host test runs the real cores through the case (`arch/cm4/chain_test.rs`) |
| EasyDMA services | A register write goes only to a register of the caller's own peripheral that is not a pointer, count or list register, and ENABLE takes 0 or the SPIM mode; a request programs only a permitted buffer | A: `dma_write_core`, `dma_request_core`. M: four mutants on the write service, killed today |
| Endpoint services | An accepted argument names a real Endpoint, role and permitted buffer; an accepted send appends, an accepted receive takes the oldest and delivers the whole message; a refused send or receive leaves every channel as it was; a stop or restart empties the Partition's channels and flags the peers | A: `endpoint_send_core`, `endpoint_recv_core`. E: `Sched/Endpoint*.lean` on the compiled cores (not the raw copy, which no translation reaches) |
| Supervisor-call interface (`svc_abi.rs`) | The number of a call is read only from an address checked to be in flash; each service does what one shared specification says | A: `svc_served` is proved of the Kernel's handler, and the Partition API is proved against the same predicate (section 9) |
| Register drivers (`drivers.rs`) | What each driver writes to a register file (NVIC lines and priorities, boot configuration, the timer compare), and that it returns | A against a register-file model. E: `Hw/Model.lean`, `Hw/Total.lean` on the compiled drivers. J: the address table and `apply` for every action |
| The hardware trait's implementation | The `match` from an action to a driver is the model's step; no core changes a line's priority or clears a Kernel vector's enable bit after boot | E: `Sched/ApplyHw.lean`, `Sched/VecPrio.lean`, `Sched/NeverDisabled.lean`, with G for the single instructions (`LSpec`) |
| Volatile accesses and single instructions | Nothing | D: ten trusted functions of `Cm4Hw` and the leaves `read`, `write`, `write_u8`. Each has a differential test on the rig |
| Hardware model (`hw_model.rs`) | The NVIC takes the dispatch vector of exactly the Task R7.1 admits; a Kernel-level exception is never masked by BASEPRI; a Job cannot set PRIMASK; what the MPU grants | C: lemmas of the model. That the chip is the model is assumed; the rig's differential tests compare them rule by rule |
| Assembly stubs | A resumed Job gets back R4 to R11, S16 to S31, its stack pointer, PSP and CONTROL; no exception of configurable priority is taken between two instructions of a stub; the Kernel is not re-entered from a Kernel section | C in Verus (the stub model). H in Lean: the halfwords of a linked binary decode to the stub's instructions and every path reaches the model's state (`Sched/StubCode.lean`, `StubRefine.lean`, `StubPaths.lean`, `NoReentry.lean`). `cargo xtask stubs <binary>` compares a binary with the file. The semantics is also run against two emulators by a test |
| Shells and the reset path (`arch/cm4/mod.rs`, `rsk-entry`) | Each shell hands its core the stub's arguments; instant 0 only after a boot that passed; PRIMASK is held from the reset's first action to the start's clear | A on the shells. E: `reset_bracket` on the extracted shells. K: the Link_Checker checks in each binary that `Reset` masks interrupts before anything else |
| Checksums | The Kernel's and the Config_Checker's functions compute CRC-32 of a stated image, every field once and in order | A against a definition restated in each crate. E: both against one Lean definition (`Tools/CrcSpec.lean`, `Sched/CrcImage.lean`) |
| Time base wrap | The 64-bit instant is the true count of ticks across every wrap of the 32-bit counter, given readings less than one period apart | A: `ArchState::extend`. E: `Hw/TimeBaseProofs.lean`, `Hw/TimeBaseSpaced.lean` |

## 5. Timing: the Analyzer and Property 18

| Component | What is proved | How |
|---|---|---|
| Analyzer core (`rsk-analyzer`: `rta.rs`, `terms.rs`) | The response time reported is the least fixed point of the recurrence; the blocking, overhead and interference terms are as specified; the verdict follows | A. E on the compiled functions (`Rta/*.lean`) |
| Analyzer front end (`front_v.rs`, `copy_v.rs`) | Which inputs are refused; that names are resolved as stated; the order of the steps; the results the report states | A. The JSON readers and the report's text are not proved |
| Property 18 | A Task the Analyzer reports schedulable with bound R has every Job finished within R | F, in layers: over an abstract run (`Sched/Link.lean`); over the Kernel's extracted functions (`property18_kernel_checked`, with the compiled input check's answer in place of the input hypotheses); over entries; over a machine with the interrupt controller's pending bits, from the reset (`property18_from_reset`). Lean only |
| What Property 18 supposes | — | Hypotheses, not proofs: each arrival is served within its jitter, a Job needs no more than its Budget, each Kernel section is within its measured bound, and the run follows the execution (`Follows`, or `Along` for one execution). `Sched/FollowsFinding.lean` proves that `Follows` as first stated holds of no all-sporadic configuration, which is why `Along` exists. Two witnesses of `Along` are proved: one entry that observes the time base, and a Release followed by a dispatch at the level of the Kernel's functions (`Sched/WitnessRelease.lean`). Since 2026-12-11 `Follows` takes the relation of the transitions asked of the run, the machine-level theorems have a form for one execution with a relation per step, and the structures have a witness whose relation holds the observations of the time base (`Sched/FollowsWitness.lean`). Since 2026-12-15 the theorems also have a form that asks for the calls an entry made (`Sched/EntryCalls.lean`), and it has an instance in which a Job runs: released, dispatched, a lock, the unlock and the end, on the linked Kernel and the QEMU configuration, at clock 0 (`Tab/Qemu/WitnessJob.lean`). Since 2026-12-16 all seventeen per-execution forms of Property 18 are applied to that Job with no premise left, from a boot proven to succeed and with the Analyzer's verdicts evaluated in Lean (`Tab/Qemu/WitnessTiming.lean`); the clock is still 0 and the timing data are placeholders |
| Every time bound | Nothing | Measured on the rig (`docs/rig_tests.md`). No static execution-time analysis |

## 6. Generated tables (`apps/*/gen`, Lean `Tab/`)

| Component | What is proved | How |
|---|---|---|
| The table accessors of each of the 14 configurations | Each returns for every argument; a dispatch binding names a Task of the configuration and one of the board's lines; the vector a Task is given is bound to that Task; the configuration image the Config_Checker reads is the image of the `CONFIG` the Kernel runs from | E per configuration (`Tab/<Configuration>/Proofs.lean`, `Image.lean`, the last by evaluation in Lean's kernel). L: the generated crate asserts at compile time that the image is the encoding of `CONFIG` |

## 7. The Generator (`crates/rsk-gen`)

| Component | What is proved | How |
|---|---|---|
| Arithmetic (`derive_v.rs`) | Priority bytes, Ceilings, region sizes, time scaling in the stated direction, the timer-slot plan, lock-stack capacity; no truncation | A (327 verified, run today). E (`Tools/Gen*.lean`) |
| Acceptance (`accept_v.rs`, `own_v.rs`) | Nothing is emitted for a configuration outside the stated conditions: `accept` answers true exactly when the numeric conditions hold, `own_accept` exactly when `owned` (names, peripheral ownership, interrupt lines, Resources, Endpoint ranges, gating order with no cycle, chains, the receive-first rule) | K: A on both; E on `accept`. M |
| Derivation (`derives_v.rs`) | What was derived is what was declared, field by field | K: a proved comparison run on every generation, true only when `derives` holds. One-sided: that it never refuses a correct derivation is shown by runs |
| Memory plan (`plan_v.rs`) | Regions are disjoint, aligned, inside the Target's memory; nothing writable below a stack | K: `plan_check` exactly when `plan_ok` |
| Parsing, the validation pass's diagnostics, the emitted text | Nothing | Tests; the Config_Checker reads the result back |

## 8. The checkers that read a binary

| Component | What is proved | How |
|---|---|---|
| Config_Checker (`rsk-confcheck`) | Each image decoder returns for every input and accepts exactly the encoding of what it returns; an image check answers true only when the bytes are the image of the expected value; the storage is placed as required; the vector table, the zero table and the peripheral windows are as the Task_Model says | K: A (`image_v.rs`, `tables_v.rs`, `derive_v.rs`); E for the decoders and the core (`Tools/Cc*.lean`). M: 23 configuration mutants besides the proof mutants |
| Link_Checker (`rsk-link`): the decoder | For every instruction the Lean semantics has, the compiled decoder reads its effect on the stack pointer and on control as the semantics executes it | E against H (`Tools/LinkThumb*.lean`). An instruction of a class that can write SP in a form no case reads leaves its function without a bound, which fails the build |
| Link_Checker: stack bounds | When the compiled check answers true, a path of a function's body certificate never has SP more than the frame below where it started, with each instruction's effect as the static decoder reads it; a run of the machine is such a path as long as its instructions are among the forms the Lean Arm semantics has, up to a return (since 2026-12-21 every form the demo image uses but floating-point arithmetic: since 2026-12-22, when the single-precision data moves got a form, two instructions of one Application function; a call, a call through a register, `svc` and `bkpt` are steps that suppose the return with SP as it was, and a table branch, outside an IT block or as the last instruction of one, is a step that supposes it lands on an entry of its table; since 2026-12-22 the landing is proven from the memory holding the body's bytes and the index selecting an entry (`table_lands`), and a run whose calls are the callee's own machine run ends with SP not lower and stays within the frame, for balanced bodies, with the return address supposed intact (`mret_returns`, `mbody_within_frame`, `minside_chain`; until 2026-12-30 these three covered no call that returns: `bl` leaves the return address odd and the statement asked the callee to end at the even one; a function now has returned at the address its exit loaded with bit 0 clear, and `Tools/WitnessCall.lean` is a closed run of a caller's `bl`, the callee's `bx lr` and the caller's own return with the three applied, audit of 2026-12-22, M7); see the assumptions document); chains of the calls the bodies make are within the recorded usage up to their first panic edge | K: A (`flow_v::flow_ok`, `bound_v.rs`, `cert::check`, `join_v::join_check`) and E on the compiled check (`flow_ok_sound`, `path_within_frame`, `mrun_within_frame`, `table_lands`, `mret_returns`, `check_walk_within_usage`) |
| Link_Checker: other rules | Indirect-call candidates, stray targets, unnamed vectors, Kernel RAM in use, no privileged mask instruction outside the stubs, `Reset` masks first | K: A for the verified parts (`targets_v.rs`); the rest ordinary code with tests |
| ELF reader (`rsk-elf`) | Every read of the file is in bounds; a symbol found has the name asked for; the bytes at an address are the file's | A (`reader_v.rs`). E (`Tools/Elf*.lean`) |
| Profile lint (`rsk-lint`) | Nothing proved of its completeness | A conformance suite |

## 9. Protocols and the Partition API

| Component | What is proved | How |
|---|---|---|
| Protocol_Checker (`rsk-protocol`) | A multiparty Protocol it accepts has no reachable deadlocked configuration; projection and the role operations are the specification's | K: A on the checker and its certificate; E on the compiled checker (`Proto/*.lean`). The lexer is A only |
| Partition API (`crates/rsk`) | Each operation issues the supervisor call of its service with the request word from which the Kernel reads back the same Endpoint, role, channel; the reply is read as the Kernel's codes mean; `Shared::lock` runs the closure once between lock and unlock; an EasyDMA buffer's bytes are reachable only when no transfer holds it | A against `svc_abi` (78 verified, run today). D: that a supervisor call of a Job is one run of the Kernel's handler (ten trusted call specifications); the composition of stub, exception model and handler is proved in Lean up to the Rust half |
| `RoleSlot`, `PerTask` | The closure runs once on the cell; `take` leaves `empty`, `store` writes the state, `check` writes nothing | A through D (`cell_with_own`). What the cell holds between two calls is a trusted App_Prover model (I, `trusted`) |
| API rules | A Resource cannot be entered twice; a reference cannot escape its Critical_Section; an undeclared Resource is not reachable; a role's operation its state does not allow does not exist; a role value cannot be used twice; a `Plain` type has a defined layout, no padding, no reference or `bool` field | L: a fixture workspace of 21 crates (`xtask/fixtures/api-misuse`); `xtask/tests/fixtures.rs` checks that the ones that break a rule fail to compile with the named error and that the rule-abiding ones compile |

## 10. Applications

| Component | What is proved | How |
|---|---|---|
| The demo's and the rig configurations' Partition code (`apps/p1-demo`) | Declared contracts and invariants; loop bounds by variants; no overflow | I: 26 members in `proofs/creusot`, each proved under two solver pairs by the verification job. The `rsk` calls are `trusted` |
| PACEMAKER `pm-core` | P1: no ventricular Pace within the upper-rate interval. P2: a Pace is pending within the escape interval, across changes of State and commands. The instructions the step returns are of the Pace the returned state has pending. A frame returned by the decoder had its CRC. Only a Pace a compare can have delivered is accounted | I (197 files, both pairs, run today). Two suppositions are stated and not discharged for every Mode (`url_floor`, the order of events) |
| PACEMAKER, "an unconfirmed Chamber has a report to come" | Kept by every Job of the Therapy_Partition, from `Timing::new()` (`reports_inv`) | I, across three crates: `step` is handed the hardware layer's flags and states that a Chamber is unconfirmed after only where it was or its flag is set; the trait `Hw` has a logical flag with a contract on every method, which `Driver` refines; `event` and the Jobs carry the invariant. Also a randomized test of `step` against a model of the driver, which found findings B52 and B53 before the proof |
| PACEMAKER, "pacing goes on": every Pace the step could account has a report to come | Kept by every Job of the Therapy_Partition, from `Timing::new()` (`paces_inv`, 2026-12-11) | I, across two crates: `step` states that a Pace to come before an event is to come after it or armed by the instruction, that an atrial Pace is pending only with a ventricular one in a Mode that paces the ventricle (`pair_inv`), and that the sets a state holds name no Mode pacing both Chambers with the triggered response (`sets_single`; true of every Mode a set can name); `event` and the Jobs carry the invariant, with the state before `control`'s first Job and below the trip level stated. The driver is the model `pm_hw::Hw`. The randomized test checks the same |
| PACEMAKER `pm-hw`, the Therapy_Partition, `comms`, `diag` | P8 as the declared invariant of the Resource `timing`, kept by every Critical_Section; an arming always leaves a report to come | I: six members (`pm-hw`, three builds of the Therapy_Partition, `comms`, `diag`). The registers' behaviour is assumed |
| `ControlLaw` | One pure control law, as an evaluation of the Aeneas route | E |

## 11. What no proof covers

| Item | What stands in |
|---|---|
| The compiler, assembler and linker; the provers' soundness; the Aeneas translation | Assumed. Reduced where a checker reads the binary (stubs, stack use, layout, images) and where two provers prove the same function |
| That the chip is the hardware model | One differential test per rule on the rig |
| Every Kernel overhead, execution time and jitter | Measurement on the rig |
| The model's side of a run: arrivals, the execution a Job needs, that the run follows the machine | Hypotheses of Property 18 |
| JSON readers, report texts, `main` functions, the Generator's parsing and emission | Tests, read-back |
| Test tooling (`rsk-hil`, `rsk-loom`, `rsk-model`, `rsk-wcet-agent`, `rsk-digest`, `xtask`) | Their own tests; none runs in the product |
