# The arguments for memory and time partitioning, and for the other top-level claims

Written 2026-12-21. This document states the two partitioning claims IronOxide makes, the chain of proofs under each, and what each chain takes as given. Sections 6 to 14 do the same for nine further claims: no run-time failure in the Kernel, correct scheduling, fault containment and the safe state, configuration integrity, communication between Partitions, the assembly and hardware interface, stack use, a proved Application, and that the proofs are not vacuous. It adds no proof. Every statement it cites is in `docs/components_and_proofs.md` (what is proved, and how), `docs/proofs_and_assumptions.md` (what each proof assumes) or `docs/requirements_evidence.md` (the contracts by name); the open findings are in `docs/audit_2026-12-20.md`.

## 1. What can be said

**Memory partitioning.** *Proved, for every configuration the build accepts, over a model of the processor's memory protection:* code of one Partition cannot write the memory of another Partition or of the Kernel, cannot reach a peripheral it does not own, cannot execute code that is not its own or shared, and cannot make a peripheral or the Kernel do any of these on its behalf. *Stated apart, because it is not memory:* the pins. Since 2026-12-29 a Partition declares its pins, and the Kernel connects an EasyDMA peripheral's signal only to a pin its Partition declares (proved; audit of 2026-12-22, H7). A Partition that is given the GPIO block or the GPIOTE in a window of its own sets the direction and the level of every pin of the chip without the Kernel, the pins other Partitions declare included: the nRF52840 has one window for both ports. That is not proved away and not mediated; section 4 has the row.

**Time partitioning.** *Proved:* the Kernel bounds the processor time any Task and any interrupt source can take from the others (a Budget per Job, one Release per period or minimum inter-arrival time, one intake per minimum inter-arrival time), and confines a fault's response to the Partition that caused it. *Proved from those, in Lean:* a Task the Analyzer reports schedulable with response time R finishes every Job within R, whatever the other Partitions do. *Not proved:* the durations the Analyzer is given. Kernel overheads, execution times and jitter are measured on the rig.

So the defensible sentence is:

> Memory partitioning is proved down to a stated model of the hardware. Time partitioning is proved as enforcement and as the soundness of the analysis; the time bounds the analysis starts from are measured, not derived.

"We have proved time partitioning" without the second half would claim more than the proofs hold. Section 5 lists what would have to change to drop the qualification.

### Terms

A **Partition** is a group of Tasks with its own code, RAM and peripherals, declared with a criticality level. Its code runs unprivileged. A **Job** is one execution of a Task. The **Kernel** is everything that runs privileged. A **Budget** is the processor time one Job may use. **MIT** is a sporadic Task's minimum inter-arrival time. The **Analyzer** is the build-time tool that computes each Task's worst-case response time.

## 2. Memory partitioning

The claim is requirements R16 (spatial isolation), R17 (EasyDMA isolation) and R42 (messages between Partitions). The argument has seven steps; each names what is proved and by which prover.

| | Step | Proved | By |
|---|---|---|---|
| M1 | The memory plan is disjoint | The Generator emits nothing unless regions are disjoint, aligned, inside the Target's memory, with nothing writable below a stack (`plan_check` exactly when `plan_ok`). The Kernel's boot validation accepts a layout only if it is well formed: each Partition's code, RAM and peripheral windows are disjoint from every other Partition's and from the Kernel's flash, RAM and peripheral intervals | Verus (`rsk-gen/plan_v.rs`; `Layout::validate` implies `wf`). Lean on the compiled validation (`Sched/LayoutIso.lean`, `validate_layoutok`) |
| M2 | The binary holds that plan | The layout, the configuration and the tables in the linked binary are the images of the values recomputed from the declaration by a second tool that shares no code with the Generator; the boot's checksum is the CRC-32 of the bytes that tool accepted | Verus and Lean on the Config_Checker's decoders and checks; Lean on the Kernel's checksum (`Sched/CrcImage.lean`, `CrcJoin.lean`) |
| M3 | A Partition's view grants only its own | For a well-formed layout and Partition p: every address unprivileged code may access is in p's code, p's RAM, p's windows or the shared code; a write only in p's RAM or windows; a fetch only in p's code or the shared code; nothing of the Kernel or of another Partition; no address two Partitions can both reach is writable by either; no address below p's stack is writable, so an overflow faults | Verus (`lemma_hw_partition_isolation`, `lemma_hw_write_isolation`, `lemma_view_no_kernel_window`, `lemma_below_stack_faults`). Lean for a booted layout (`Sched/IsolationBoot.lean`). Kani: the region register words encode the view, bit for bit |
| M4 | The view in force is the running Job's | Every dispatch and every resumption loads the view of the dispatched Job's Partition; the MPU is enabled from boot; after the load every region register pair decodes to the view's region | Verus on every entry core (`theorem_arch_run`). Lean on the compiled cores and the register model (`Sched/ArchHw*.lean`, `Sched/MpuHw.lean`, `mpu_load_holds`) |
| M5 | A Job cannot leave unprivileged execution or change the view | A Job cannot set the interrupt masks; the Kernel is entered only through its vectors; the stubs give a resumed Job back its own registers, stack pointer and CONTROL, and no exception of configurable priority is taken inside a stub; a Job starts or resumes with no register holding another Partition's value (R16.11) | Verus on the hardware model and the stub model. Lean on the stubs' machine code taken from a linked binary (`Sched/StubPaths.lean`, `NoReentry.lean`, `StartClean.lean`) |
| M6 | The Kernel does not write for a Partition what the Partition could not | A supervisor call's arguments are checked before use: an EasyDMA request is granted only for a buffer in the caller's own RAM above its stack, on the caller's own channel; a register write goes only to a non-pointer register of the caller's own peripheral; a pin-selection register takes only a value that disconnects the signal or names a pin the caller's Partition declares (since 2026-12-29); a message is copied only from and to a buffer the caller may use, into storage proven to lie in Kernel RAM and apart from every permitted buffer | Verus (`dma_request_core`, `dma_write_core`, `endpoint_send_core`, `endpoint_recv_core`). Lean (`dma_request_core_iff`, `Sched/Endpoint*.lean`, `Sched/StorageJoin.lean`; `dma_pin_ok_iff` and `dma_write_core_undeclared`, `Sched/PinOwned.lean`) |
| M7 | A fault stays where it happened | A memory fault, a stack overflow or a stack exhaustion at dispatch is the faulting Partition's: the response changes only that Partition's Tasks, and other Partitions' Jobs, flags, accounts and timer slots are as they were. A Partition's transfers are stopped before its memory is re-initialized | Verus (`response_applied`, `violation_applied`, `stack_violation_core`). Lean for every state a run reaches (`Sched/Contain*.lean`) |

**How the steps compose.** M1 and M2 give a well-formed layout in the binary that boots. M3 says what a view over such a layout grants. M4 and M5 say the view in force while a Partition's code runs is its own and that the code cannot change it. So the only writes reaching another Partition's or the Kernel's memory would be the Kernel's own or a peripheral's, which M6 excludes. M7 covers the case where a Partition tries anyway.

**Tested as well.** The rig's isolation run has a Task in each Partition attempt every forbidden access and every forbidden EasyDMA request; the record of 2026-11-29 is a pass (`docs/rig_tests.md`). That record is of an earlier binary.

### What the memory argument takes as given

1. **The chip is the hardware model** (G4): the MPU decides as the model says, a masked line raises no interrupt, an EasyDMA peripheral touches only the bytes its pointer and count registers name (HW-15). One differential test per rule on the rig stands in.
2. **The toolchain** (G1 to G3): the compiler and linker, the provers, the Aeneas translation. Reduced where a checker reads the binary (stubs, layout, images, stack use).
3. **The instruction semantics written by hand** (G6), for the stub proofs.
4. **Single volatile accesses and single instructions**: six trusted functions of the hardware layer and three leaves.
5. **The Kernel's own stack.** That the Kernel does not overflow its main stack rests on the Link_Checker's bound read from the binary. The bound is proved for paths of each body's certificate with each instruction's effect as the static decoder reads it. That a run of the machine is such a path is proved only for the instruction forms the Lean semantics has (audit M5, closed 2026-12-21: of the demo image's 23,197 instructions only two floating-point arithmetic instructions of one Application function have no form, since 2026-12-22; the theorem supposes of a call and a supervisor call that they return with SP as it was, and of a table branch that it lands on an entry of its table; since 2026-12-22 a second theorem proves a call's SP from the callee's own machine run for balanced bodies, supposing the return address intact, and the landing is proven from the memory holding the body's bytes and the index selecting an entry). A Partition's stack does not depend on this: M3 makes its overflow a fault.
6. **Two joins made by reading**: that the state an entry is given is the one the previous entry returned (one line per shell), and that the address the Config_Checker takes from the symbol table is the storage's.

None of these is a gap in the argument's logic; they are its floor. Item 5 is the one further proof could move.

## 3. Time partitioning

The claim is requirements R18 (Budget enforcement and temporal isolation), R19 (interrupt-source isolation), R9 and R10 (release rules), R14 (fault containment) and R29 with Property 18 (the analysis is sound). The argument has two halves: the Kernel limits what each Task and source can take (T1 to T6), and from those limits the analysed response time holds (T7, T8).

| | Step | Proved | By |
|---|---|---|---|
| T1 | A Task is released no more often than declared | A periodic Task is released at its offset plus a whole number of periods, with no drift. A sporadic Release is accepted only with none held and one MIT since the last | Verus (`timer_event`, `intakes_linked`). Lean (`Sched/Timer.lean`, `TimerAll.lean`, `Intakes.lean`) |
| T2 | An interrupt source gets one intake per MIT | Every outcome of an intake masks the source for one MIT; the number of intakes in any window is at most one per MIT plus one | Verus (`lemma_intake_count_bound`). Lean (`Sched/MaskFrame.lean`) |
| T3 | Time is charged to the Job that used it | The cycles between switch points are charged to the executing Job and to no other; over a run the charged stretches share no cycle and cover the time | Verus (`timer_event`'s clause on every account). Lean (`Sched/ChargeRun.lean`, `ChargeMarks.lean`) |
| T4 | An overrun is caught and answered | An armed Budget slot is the top Job's; an Overrun is detected, reported once per Job and answered with the response its Partition declared | Verus (`budget_event`, `settle`, `budget_slots_owned`). Lean (`Sched/Overrun.lean`, `Slots.lean`, `BudgetHold.lean`) |
| T5 | A Partition cannot hold the processor against the Kernel or a higher Priority | The Task dispatched is the one the scheduling rule selects; at most one lower Critical_Section blocks a Release; no deadlock; a Job cannot mask interrupts; a Kernel-level exception is never masked by a Job's level; the Kernel's vectors are never disabled or re-prioritized after boot | Verus (`select`, `lock`, `unlock`; hardware-model lemmas). Lean (`Sched/Blocking.lean`, `RestoreK.lean`, `NeverDisabled.lean`, `VecPrio.lean`) |
| T6 | A response touches only the offender | Ending a Job, restarting or stopping a Partition leaves other Partitions' Jobs, Budget accounts and timer slots as they were | Verus and Lean, as M7 |
| T7 | The Analyzer computes what it says | The response time reported is the least fixed point of the recurrence, with the blocking, overhead and interference terms as specified; it refuses inputs it cannot use, including a binary whose Priorities differ from the Task list it analysed | Verus. Lean on the compiled functions (`Rta/*.lean`, `Sched/PrioImage.lean`) |
| T8 | The reported bound holds of the Kernel (Property 18) | A Task reported schedulable with response time R has every Job finished within R: over an abstract run, over the Kernel's extracted functions, over entries, and over a machine with the interrupt controller's pending bits from reset | Lean only (`Sched/Link.lean`, `KRun.lean`, `Entries.lean`, `NvicPending.lean`, and the per-execution forms `property18_*_c`) |

**How the steps compose.** T1 and T2 bound how often anything can demand the processor. T3 and T4 bound how long each demand can last: a Job that runs past its Budget is caught at the Budget, not at its deadline. T5 bounds how long a lower Priority can delay a higher one outside those demands. T6 keeps the answer to a violation from spreading. Together they make the interference a Task suffers a function of declared numbers only, not of how other Partitions behave. T7 and T8 turn that into the statement R18.7 asks for: a Partition that keeps to its Budgets meets its analysed response times whatever lower-criticality Partitions do.

**Tested as well.** The rig's stress run has lower-criticality Tasks overrun on purpose while a stimulus fires a sporadic source faster than its MIT; the records of 2026-12-04 (short and hour-long) are passes, with the protected Partition's Jobs inside their analysed response times and the storm cut to one intake per MIT window. Those records are of an earlier binary.

### What the time argument takes as given

Beyond items 1 to 4 of the memory list:

1. **Every duration is measured** (G7). The Kernel's overheads, the execution times and the jitter the Analyzer is given are the largest values seen on the rig, exported with a margin. There is no static execution-time analysis. A Budget is enforced, so a Task's own execution is bounded by proof; what is measured is everything around it: the entries' costs, Critical_Section lengths, the release jitter.
2. **Property 18's hypotheses about the run.** Each arrival is served within its jitter; each Kernel section is within its measured bound; the run follows the execution. The last is stated per execution, because the first general form was proven to hold of no configuration in which a Job can lock (`Sched/FollowsFinding.lean`). It has one closed instance: one Job on the QEMU demo configuration, at clock 0, with placeholder timing data. That instance shows the premises can hold together. It does not show that a board meets them.
3. **One accepted assumption on a count**: at most one stub entry over an owed unwind per Release (accepted 2026-12-15). If it fails, a waiting Task's response is longer than reported by one dispatch overhead per further entry.
4. **Two entry kinds the analysis charges nothing for**: a deferred entry of a stale pending bit, and a stale supervisor call. Both are known to take time on hardware (`docs/proofs_and_assumptions.md`, section 5, last row).
5. **Hardware statements at the machine level**: only the Kernel pends a dispatch vector or writes the timer compare; the controller's entry is the transcription used.
6. **The entry that answers a Job's fault takes no time in the Lean run** (stated here since 2026-12-30; audit of 2026-12-22, M5). The run's transitions for a fault (`faulted`, `faulted_of`, `Sched/KRun.lean`) have no Kernel section, though the entry is one of the Kernel's longest. The Analyzer charges it (the detection and enforcement terms of a Job's execution), so no verdict leaves it out; what is missing is the proof of the bound over a run in which it takes time.
7. **A supervisor call served behind another entry is outside the run** (stated here since 2026-12-30; audit of 2026-12-22, M3). On the board an interrupt can be taken between a Job's `svc` instruction and its handler, and the call is then served on the state that entry left; the rig has shown it (Verification_Plan 11.4), and finding K-40 was a defect in that order. The machine takes a supervisor call only when no exception it would take first is pending, and the runs let a Job lock, unlock, call an Endpoint operation or end only when no Task is eligible. Property 18 therefore says nothing of a call served so. Proven of that order: the Kernel's contracts for the call in Verus, which hold of any state (the Budget event's arming after a lock or unlock among them), and since 2026-12-30 the machine's pending-bit invariant (`svc_inv_any`, `Sched/NvicPending.lean`).

## 4. Open findings that touch the claims

From `docs/audit_2026-12-20.md`. The chain backlog was closed on 2026-12-21; the others are open.

| Finding | Touches | Effect |
|---|---|---|
| Lock entries per Job (M9) | Time, T7 and T8 | Closed 2026-12-22: the Lean run takes the time of a Job's lock and unlock entries from its execution and counts none, so a Job that locks a Resource more than once is covered as long as its execution with those entries is within its Budget, which the Budget enforces. The analysis still charges one lock and unlock pair per Resource a Task uses, now a surplus |
| Chain backlog (M9, closed 2026-12-21; corrected 2026-12-29) | Time, T7 | Where a channel holds more than one message and the receiver takes fewer per Job than can wait, the end-to-end bound of a chain was short by the backlog. The Analyzer takes a periodic receiver's period ceil(k / r) times (R41.4 amended; `front_v::hop_waits`, Verus). For a Sporadic receiver the closing of 2026-12-21 took the MIT that many times, which is no bound: only a send releases it, so a message left over waits for the next send. Since 2026-12-29 such a chain is UNBOUNDED, and the MIT is taken once where k is at most r (R41.4 amended again; the audit of 2026-12-22, H9; `front_v::gap`). It supposes that a Job of the receiving role takes its r messages when they wait, which nothing checks. No chain in the tree changed its bound |
| Two free entry kinds (item 4 above) | Time, T8 | The reported bound omits their cost |
| Machine-level stack bound (M5) | Memory, item 5 | Closed 2026-12-21: every instruction form of the Kernel's functions in the demo image is in the semantics; calls, supervisor calls and table branches are steps whose return or landing is supposed; floating-point arithmetic (two instructions of one Application function, since the data moves got a form on 2026-12-22) has no form; the Link_Checker's R6.6 scan refuses it in Kernel code |
| Pins had no owner (audit of 2026-12-22, H7) | Memory, M6 | Closed 2026-12-29 for the EasyDMA peripherals: a Partition declares its pins (each a pin of the Target and of one Partition, refused otherwise by the Generator and, on the Task_Model, by the Config_Checker), every channel record carries its Partition's pins, and the register-write service refuses a pin selection that connects any other pin before it writes (Verus on `dma_write_core` and on the supervisor call's contract; Lean on the compiled function; a host test; one case on QEMU). **Left, and stated:** the holder of the GPIO block or of the GPIOTE writes every pin's direction and level through its own window. In the demo part1 holds both, in the pacemaker `therapy` (level A) does; in each the other Partition's SPIM pins are configured by that holder. The Generator's summary lists such holders for each Partition that declares pins. The offsets of the pin-selection registers are Kernel constants for the SPIM class, from the product specification; the effect of a selection on a pin was never observed on a board |
| Rig records are of earlier binaries | Both | The Kernel and the Partition API changed on 2026-12-21 (M7). No rig run has been made since, and no full verification job has run on the present tree |

## 5. What would let the qualification on time be dropped

In order of weight:

1. **Static execution-time bounds** for the Kernel's entries and Critical_Sections (R36, deferred by decision). Without it "time partitioning is proved" always carries "given measured overheads".
2. **Terms for the two free entry kinds**, with their counts proved as the deferred dispatch's were.
3. **The lock count**: done 2026-12-22, the run charges lock and unlock entries to the Job's execution (`Sched/Run.lean`). What is left of it is the join of that execution with the Kernel's Budget accounting, which is an input of the run and not derived in Lean.
4. **Property 18 for a real execution**: the per-execution form instantiated beyond one Job at clock 0, or a general form of `Follows` that a configuration with locks satisfies.
5. **A fresh rig campaign and verification job** on the present binaries, so that the test evidence and the proof run are of what would ship.

Items 2 to 5 are work on this project's tools. Item 1 is a different kind of tool.

## 6. The Kernel never fails at run time

> Proved: no function of the Kernel overflows, indexes out of range or panics, and every Kernel entry returns with the Kernel's invariant kept.

| | Step | Proved | By |
|---|---|---|---|
| F1 | The logic has no run-time error | Every function of `rsk-logic` is free of overflow, out-of-range indexing and panic, and keeps the invariant `inv` | Verus on the source. Kani at the demo's sizes as a second check of the compiled code |
| F2 | The entry code has none either | Each entry core (supervisor call, interrupt, time base, unwind, fault, start, boot) is free of the same errors and keeps the architecture invariant | Verus on `arch/cm4/entry.rs`, over the hardware trait |
| F3 | Every function returns | Each function of the logic returns for every argument that meets its precondition; every entry core returns and keeps the invariant | Lean on the compiled code (`Sched/Total*.lean`, `Sched/CoreTotal.lean`) |
| F4 | What the cores call returns | The hardware actions return for every action on the register model; the generated table accessors return for every argument in each of the 14 configurations; the time base's read, arm and re-arm return | Lean (`Sched/HwTotal.lean`, `Tab/<Configuration>/Proofs.lean`, `Hw/ExtendTotal.lean`, `Hw/Total.lean`) |
| F5 | The first state is a good one | A boot that passes leaves the scheduler in `Sched::new`'s state, with the invariant, every dispatch vector enabled and the configuration well formed | Verus (`Config::validate` implies `wf`). Lean (`Sched/Boot.lean`, `BootStart.lean`, `BootEnabled.lean`) |
| F6 | If it fails anyway, it fails safe | A panic in Kernel code and a fault taken in the Kernel go to the handlers of last resort, which return in the safe state from any Kernel state | Lean (`Sched/LastResort.lean`, `LastResortShell.lean`). Kani |

**How the steps compose.** F5 gives the invariant at the first entry. F1 and F2 say each entry, started with the invariant, runs without a run-time error and ends with it. F3 and F4 say it ends. By induction over entries the Kernel never reaches a state its code does not handle. F6 is the answer if any assumption below is false.

**Tested as well.** The workspace tests run the real entry cores on the host; the rig's self-test and its hour-long timing and stress runs are recorded as passes (records of earlier binaries, `docs/rig_tests.md`).

### What this argument takes as given

1. The toolchain, the provers and the translation (G1 to G3). Two provers on the same functions reduce G3.
2. The trusted functions: six of the hardware layer and three volatile-access leaves, assumed to return (`LeavesT`, `RestT`).
3. That each entry is handed the state the previous entry returned: one unverified line per shell.
4. That the Kernel's main stack does not overflow: section 12.

### Open findings that touch it

From the audit's low items, each closed on 2026-12-22: `svc #255` was neither served nor faulted (it is now faulted as any unknown number); the panic handler treated a panic during boot as a Job's; `fault_prs` named the wrong rule for some faults. None was a run-time error of the kind this claim excludes; each was a wrong answer in a corner case.

## 7. Scheduling is correct

> Proved: the Job that executes is always the one the fixed-priority rule with the ceiling protocol selects; Resources are mutually exclusive; a Release is blocked by at most one lower Critical_Section; the Kernel cannot deadlock.

| | Step | Proved | By |
|---|---|---|---|
| S1 | The selection rule | `select` returns the eligible Task of highest Priority above the System_Ceiling; a Job starts only when it is that Task | Verus (`select`, `start`). Lean (`Sched/Select.lean`) |
| S2 | Preemption is a stack | A preempted Job resumes last in, first out; the per-level records of the entry code agree with the Kernel's preemption stack | Verus (`finish_top`; the entry cores' `ensures`). Kani (`arch_records_match_the_stack_over_kernel_entries`) |
| S3 | Mutual exclusion and the ceiling | A Resource is held by at most one Job; a lock raises the System_Ceiling to the Resource's Ceiling and the matching unlock restores it | Verus (`lock`, `unlock`). Lean over a run of the Kernel's functions (`Sched/Restore.lean`, `RestoreK.lean`, `kceiling_restored`) |
| S4 | Blocking is bounded | At most one Critical_Section of a lower Priority blocks a Release | Verus. Lean (`Sched/Blocking.lean`) |
| S5 | No deadlock | No reachable state of the Kernel's run has every Task waiting on a Resource; the Priorities' positivity comes from the boot's validation | Verus lemmas over the ghost history. Lean (`kreach_deadlock_free_validated`) |
| S6 | The hardware runs the selection | The one vector pended is the selected Task's; BASEPRI is the value the Kernel's state calls for; the interrupt controller takes the dispatch vector of exactly the Task the rule admits; ceilings and priority bytes are computed by the Generator, not written by hand | Verus (entry cores; hardware-model lemmas; `derive_v.rs`). Lean (`Sched/ArchHw*.lean`, `Sched/NvicPending.lean`, `Tools/Gen*.lean`) |
| S7 | Releases arrive as declared | Periodic Releases at offset plus k periods with no drift; sporadic Releases under the MIT rule; an armed deadline slot belongs to a Task with a Release pending or a Job in progress | As T1 of section 3; Lean (`Sched/Deadline.lean`) |

**How the steps compose.** S1 to S5 are the Kernel's logic: which Task should run, at every state. S6 carries that decision to the processor: the Task the hardware runs next is the one the logic selected. S7 supplies the Releases the rule works on. Together they are the stack resource policy on one core, which is what the Analyzer's recurrence (section 3, T7) assumes of the scheduler.

**Tested as well.** The rig's release-timing run checked every periodic Release at its nominal instant and every stimulus pulse answered (records of 2026-12-04, earlier binaries). The UPPAAL corpus and the Loom and Shuttle models are labelled testing evidence, not proof.

### What this argument takes as given

1. One core, and no entry of the Kernel while it runs (G5); largely proved (`Sched/NoReentry.lean`).
2. The interrupt controller behaves as the model's (G4): priority order, pending and enable bits.
3. The API rules a Partition's code must keep (no Resource entered twice, no reference escaping its Critical_Section) are enforced by Rust's types; that the rule-breaking fixtures fail to compile is tested, not proved.

### Open findings that touch it

The dispatch path with the vector disabled while a dispatch waits is not proved unreachable (audit, room for more proofs). The audit's low item on `housekeeping` reading the first Task's parameter is listed, not re-examined here.

## 8. Faults are contained and the system fails safe

> Proved: every fault, panic and violation is recorded and answered with the response its Partition declared, which changes only that Partition; a fault of the Kernel itself ends in the safe state, from any Kernel state.

| | Step | Proved | By |
|---|---|---|---|
| H1 | Every violation reaches the Health_Monitor | A memory fault, a Budget overrun, an MIT violation, a missed deadline, a stack violation at dispatch and a refused request are each reported; the event is recorded before the response is applied | Verus (`fault`, `apply_response`, `budget_event`, `stack_violation_core`) |
| H2 | Whose fault it is | The fault stub calls the Rust half with the Kernel's-fault flag set exactly when the fault was taken from Handler mode or with PRIMASK set | Lean on the stub's machine code (`Sched/FaultCall.lean`, `fault_flag_machine`) |
| H3 | The response is the declared one and stays in its Partition | Ending a Job, restarting or stopping a Partition changes only that Partition's Tasks; other Partitions' Jobs, flags, Budget accounts and timer slots are as they were | Verus (`response_applied`, `violation_applied`). Lean for every state a run reaches and for any state between entries (`Sched/ContainRun.lean`, `OnStackInv.lean`) |
| H4 | A stopped or restarted Partition leaves nothing behind | Its EasyDMA transfers are stopped before its memory is re-initialized; its channels are emptied and its peers are told; its memory is zeroed by the same verified loop the reset uses | Verus (`dma_stop_partition`, `reinit`, the Endpoint cores). Lean (`Sched/EndpointFrame.lean`) |
| H5 | The safe state is reachable from anywhere | The handlers of last resort return in the safe state from every Kernel state, assuming nothing of the log's indices; a panic in Kernel code is the same path with the panic's kind | Lean (`Sched/LastResort.lean`, `LastShell.lean`, `LastResortShell.lean`). Kani |
| H6 | The safe state is quiet | In it no Release is pending or deferred; a deadline or Budget event served in it has no effect; an entry that starts in it changes nothing | Verus (a clause of `inv`; `serve_slot`, `timer_event`). Two mutants |
| H7 | Boot refuses a bad image | Instant 0 is reached only after a boot whose checks passed: configuration and layout checksums, validation, the platform checks | Verus on the shells. Lean (`reset_bracket`, `Sched/Boot.lean`) |

**How the steps compose.** H1 and H2 classify every abnormal event as a Partition's or the Kernel's. For a Partition's, H3 and H4 bound the damage to that Partition, which is the fault-containment half of both partitioning claims. For the Kernel's, H5 and H6 give one outcome: the safe state, in which nothing further happens. H7 covers the case where the fault is in the image itself.

**Tested as well.** The rig's response run injects each fault at a fixed instant under each declared response and checks the events in order and the untouched Partition unchanged (record of 2026-11-29, a pass, earlier binary). The boot-checks run corrupts the image and expects the refusal.

### What this argument takes as given

1. The hardware raises the fault (G4): the MPU for memory, the exception model for stacking faults.
2. `IsLast`: the trait's `kernel_fault` is the three-line body that reaches the last-resort handler through the system crate's static; the Lean translation covers the last of the three lines only.
3. What the safe state does to the outputs is the Application's and the board's; the Kernel's claim is that nothing is dispatched.
4. The lockup reset after a main-stack overflow is not shown on the rig.

### Open findings that touch it

Audit low items: the panic handler treated a boot panic as a Job's, and a spurious overlap was reported for a Job killed and not unwound (both closed 2026-12-22); `DmaHeld` has no `Drop`, against its documentation (open).

The audit of 2026-12-22 found two ways in which one Partition's fault reached another, both outside what H3 states (H3 is of one response applied to one Partition; neither case is a response that changed another Partition): a Job that faulted with no room on its stack left its second fault pending, and the context that ran next was charged with it (that audit's H3); and a rejection report made after the Endpoint was re-initialized under the reporting role was API misuse of that role's Partition (its H6). Both were closed on 2026-12-28, the first with a statement on the compiled code (`Sched/EndedJobFaults.lean`), the second in the report's contract (`spec_rejection_void`).

## 9. What boots is what was declared

> Proved: the configuration, layout and tables in a binary that passes the build and boots are the values derived from the declaration, and nothing is emitted for a declaration outside the stated conditions.

| | Step | Proved | By |
|---|---|---|---|
| C1 | A bad declaration is refused | `accept` answers true exactly when the numeric conditions hold; `own_accept` exactly when the ownership conditions hold (names, peripheral ownership, interrupt lines, Resources, Endpoint ranges, gating order with no cycle); nothing is emitted otherwise | Verus (`accept_v.rs`, `own_v.rs`). Lean for `accept` (`Tools/GenAcceptProofs.lean`) |
| C2 | Derived values are computed, and correctly | Priority bytes, Ceilings, region sizes, time scaling, the timer-slot plan, lock-stack capacity, with no truncation; the memory plan is disjoint | Verus (`derive_v.rs`, `plan_v.rs`). Lean (`Tools/GenProofs.lean`) |
| C3 | What was derived is what was declared | A proved comparison runs on every generation and passes only when each derived field is the declared one | Verus (`derives_v.rs`); one-sided |
| C4 | The emitted bytes are the derived values | The Generator's encoders return the stated image of the derived configuration, every value fits its field, and the three checksums are the CRC-32 of those images | Verus (`encode_v.rs`, `work_v.rs`) |
| C5 | An independent tool agrees, on the binary | The Config_Checker, sharing no code with the Generator, recomputes the tables from the declaration and accepts the binary only when the bytes in it are the image of what it expects; each decoder accepts exactly the encoding of what it returns; the vector table, zero table, storage placement and peripheral windows are checked too | Verus (`image_v.rs`, `tables_v.rs`). Lean (`Tools/Cc*.lean`). The ELF reader's reads are proved in bounds (`rsk-elf`, `Tools/Elf*.lean`) |
| C6 | The Kernel runs from that image | The generated crate asserts at compile time that the image constant is the encoding of `CONFIG`; for each of the 14 configurations Lean evaluates the same equality; the boot's checksum is the CRC-32 of the image the Config_Checker accepted | Compile-time assertion. Lean (`Tab/<Configuration>/Image.lean`, `Sched/CrcImage.lean`, `CrcJoin.lean`) |
| C7 | The analysis is of that binary | The Analyzer compares the Task list it analysed with the image in the binary and refuses a binary whose Priorities differ | Verus (`image_v::priorities_agree`). Lean (`Sched/PrioImage.lean`) |

**How the steps compose.** C1 to C4 are the Generator: only acceptable declarations, derived correctly, encoded as stated. C5 does not trust any of that: it reads the linked binary and compares. C6 ties the bytes the checker read to the configuration the Kernel boots with, and C7 ties the timing verdict to the same binary. A defect in the Generator's unproved parts (parsing, emission) would have to produce a binary that the independent checker still accepts.

**Tested as well.** The Config_Checker is run on every built binary by the verification job; 23 configuration mutants, each a changed value in an image, must be refused. `cargo xtask check` compares each Lean table translation's image with its generated crate.

### What this argument takes as given

1. The Task_Model is read by a third-party JSON parser in both tools; the two tools' statements of an image are two texts (read, and compared on each binary).
2. The compiler lays out the statics as written (G1): that the tables in memory are the ones the image was written from is checked only by the boot's checksum, and a CRC is no injection.
3. The Target's table of peripherals and memory is the hardware's.
4. The Generator's parsing, diagnostics and emitted text are tested, not proved; `derived_ok` is proved in one direction only.

### Open findings that touch it

Audit low items: the ELF one-image check ignores physical addresses; a symbol lookup takes the first entry; `rsk_logic` code that is not inlined is not placed in the Kernel's text section (not checked in an ELF); context, role and validator names can collide. Room for more proofs: the read-back of `memory.x`, the Target table.

## 10. Communication between Partitions is correct and cannot deadlock

> Proved: a Protocol the build accepts has no reachable deadlocked configuration; a message is delivered whole, in order, to the role the Protocol names; and code that performs an operation its role's state does not allow does not compile.

| | Step | Proved | By |
|---|---|---|---|
| P1 | An accepted Protocol makes progress | The Protocol_Checker accepts a multiparty Protocol only with a certificate that every reachable configuration can take a step or has ended; projection onto each role and the role operations are the specification's | Verus on the checker and its certificate. Lean on the compiled checker (`Proto/Progress.lean`, `Certify.lean`, `RoleOps.lean`, `accept_multiparty_progress`) |
| P2 | The Kernel's channels are FIFOs of whole messages | An accepted send appends; an accepted receive takes the oldest and delivers the whole message; a refused operation leaves every channel as it was; the copy loop is proved for every length | Verus (`endpoint_send_core`, `endpoint_recv_core`). Lean (`Sched/Endpoint*.lean`) |
| P3 | A stored message is not altered | The storage lies in Kernel RAM, apart from every buffer a Partition or a transfer may use, so the bytes a receive copies out are those the send copied in | Verus (`lemma_kernel_ram_kept_between_entries`). Lean (`Sched/StorageJoin.lean`) |
| P4 | The API sends what the Kernel reads | Each operation of the Partition API issues the supervisor call of its service with the request word from which the Kernel reads back the same Endpoint, role and channel; the reply is read as the Kernel's codes mean | Verus on `rsk` against the specification the Kernel's handler is proved of (`svc_abi.rs`, `svc_served`) |
| P5 | A role follows its Protocol by construction | The generated typestate API has no operation a role's state does not allow; a role value cannot be used twice; a message type has a defined layout with no padding, reference or `bool` | Rust's types; fixture crates that must fail to compile (`xtask/fixtures/api-misuse`) |
| P6 | Sends and receives never wait | Endpoint buffers are Kernel-owned Resources under the ceiling protocol; a full buffer is an error reported to the Health_Monitor, not a wait; a message can release a sporadic Task only under its MIT | Verus (the Endpoint cores; `intake`) |
| P7 | A lost peer is seen | A stop or restart empties the Partition's channels and flags the peers; the flag stays until the peer's next operation; a receiver validates a message from a lower-criticality Partition | Verus. Lean (`Sched/EndpointFrame.lean`) |

**How the steps compose.** P1 is about the Protocol as written. P5 makes each Task body follow its role's projection. P2 to P4 make the Kernel's channels behave as the queues P1's model assumes. P6 keeps communication inside the scheduling and timing arguments: no operation blocks. P7 covers the one event P1's model does not have, a peer that stops.

**Tested as well.** The workspace tests, the Loom and Shuttle models and a randomized search (`crates/rsk-protocol/tests/r41_3_search.rs`).

### What this argument takes as given

1. A Task body's progress is the Application's: P1 says the Protocol is never stuck, not that a body eventually performs its next operation. Four liveness and tool assumptions are stated in the verification plan.
2. The ten trusted call specifications of the Partition API: a supervisor call of a Job is one run of the Kernel's handler. The stub and the exception model are composed in Lean; the compiled Rust half is the compiler's.
3. The lexer of the Protocol text is proved in Verus only.
4. The Endpoint table is not under the boot's checksum (`EndpointSame`).

### Open findings that touch it

Audit M9, closed 2026-12-21: a chain's bound counts the messages that can wait ahead on a hop (section 4), supposing a Job of the receiving role takes its declared operations' worth when they wait. Audit low items: a role above 1 is mis-addressed by the plain send and receive; the checker's reported configuration count is the untrusted explorer's.

## 11. The assembly and the hardware interface do what the model says

> Proved: the machine code of the Kernel's assembly stubs, taken from a linked binary, reaches the state the proofs' model says on every path, and the register drivers write what they state. The Rust between them rests on the compiler.

| | Step | Proved | By |
|---|---|---|---|
| A1 | The binary's stubs are the stubs | The halfwords of a linked binary decode to the stubs' instructions; `cargo xtask stubs <binary>` compares a binary with the file | Lean (`Sched/StubCode.lean`) and a build check |
| A2 | Every path reaches the model's state | Each path of each stub simulates the stub model: a resumed Job gets back R4 to R11, S16 to S31, its stack pointer, PSP and CONTROL; a Job starts or resumes with clean registers | Lean (`Sched/StubRefine.lean`, `StubPaths.lean`, `StartClean.lean`). The same model in Verus, compared line by line by `cargo xtask check` |
| A3 | No interference inside a stub | No exception of configurable priority is taken between two instructions of a stub; the Kernel is not re-entered from a Kernel section; PRIMASK is held from the reset's first action to the start's clear | Lean (`Sched/NoReentry.lean`, `reset_bracket`). A Link_Checker rule on each binary |
| A4 | Exception entry and return | An exception taken from a Job and the return to it give the Job its context back, over basic and extended frames; tail-chaining and late arrival; the first frame the Kernel builds is one the return accepts | Lean (`Sched/ArmThread.lean`, `ArmThreadExt.lean`, `ArmCtl.lean`) |
| A5 | A supervisor call is served | From the `svc` to the resumed Job: the stub calls the Rust half with the Job's request words; the shell writes only the reply; the Job resumes after its `svc` with the reply and the rest of its context | Lean (`Sched/SvcCall.lean`, `SvcServe.lean`, `svc_call_served`), given a callee that keeps the calling convention |
| A6 | The drivers | Each register driver writes what it states to the register file and returns; the `match` from an action to a driver is the model's step; the timer compare and the MPU hold what was last armed and loaded | Verus on `drivers.rs`. Lean on the compiled drivers (`Hw/Model.lean`, `Hw/Total.lean`, `Sched/ApplyHw.lean`, `OneFile.lean`). Kani: the address table |
| A7 | The semantics used is checked | The hand-written Armv7-M semantics is run against two emulators by a differential test, per instruction form | `proofs/aeneas/diff` (Unicorn, QEMU) |

**How the steps compose.** A1 puts the proof on the bytes that ship. A2 and A3 say those bytes do what the Verus proofs of the entry cores assumed of the stubs. A4 and A5 connect a Job's instruction to the Kernel's handler and back. A6 does the same for the Kernel's writes to the hardware. What is left between them is compiled Rust.

**Tested as well.** One differential test per hardware-model rule on the rig; the differential test of the semantics (for the forms added on 2026-12-21, against Unicorn only).

### What this argument takes as given

1. The instruction semantics is the processor's (G6): no reference model, only the emulator comparison.
2. Compiled Rust keeps the calling convention and computes what the source says (G1); the Rust halves of the entries are not proved at machine level.
3. Single instructions and volatile accesses: `msr BASEPRI`, `cpsid i`, `cpsie i`, and the three access leaves.
4. Memory-mapped registers behave as a register file (HW-05). CFSR, which clears on a write of 1, is modelled as storage (audit low item).
5. Not modelled: derived exceptions, lazy floating-point preservation, the return to a handler over an extended frame.

### Open findings that touch it

Audit low items: `nvic_is_pending`'s Verus meaning is empty; the FPU-access contract claims what a no-op does not do; MSR and CPS with should-be-zero bits set are not recognised by the Link_Checker's scan.

## 12. Stack use is bounded

> Proved for paths of each function's certificate as the static decoder reads the instructions: no frame and no chain of calls exceeds the stack it runs on. That a run of the machine is such a path is proved for part of compiled code only. This is the weakest of the Kernel arguments.

| | Step | Proved | By |
|---|---|---|---|
| K1 | The decoder reads SP correctly | For every instruction the Lean semantics has, the compiled decoder reads its effect on the stack pointer and on control as the semantics executes it; an instruction of a class that can write SP in a form no case reads leaves its function without a bound, which fails the build | Lean (`Tools/LinkThumbSpec.lean`, `d16_agrees`, `d32_agrees`) |
| K2 | A body stays within its frame | When the compiled check answers true, a path of the body's certificate never has SP more than the frame below where it started | Verus (`flow_v::flow_ok`). Lean (`flow_ok_sound`, `path_within_frame`) |
| K3 | A run is such a path | For runs of the instruction forms the semantics has, up to a return; of a call and a supervisor call it supposes the return with SP as it was, of a table branch that it lands on an entry of its table. With calls that are the callee's own machine run: SP within the frame for balanced bodies, the return address supposed intact (since 2026-12-30 a function has returned at the address its exit loaded with bit 0 clear, the manual's rule; until then the statement asked for the odd address and covered no call that returns, audit of 2026-12-22, M7; a closed run of two functions is `Tools/WitnessCall.lean`); the landing from the memory holding the body's bytes and the index selecting an entry | Lean (`Tools/LinkItRun.lean`, `mrun_within_frame`; `Tools/LinkCallRun.lean`, `mbody_within_frame`; `Tools/LinkTableRun.lean`, `table_lands`) |
| K4 | Calls add up | Every direct target and every followed indirect candidate of a bounded body is a call or panic edge of its node; chains of calls are within the recorded usage; SP inside nested calls is within the sum of the frames on the chain, when every certificate is balanced at its exits | Verus (`join_v::join_check`, `bound_v.rs`). Lean (`Tools/LinkCalls.lean`, `check_walk_within_usage`) |
| K5 | The bound fits the region | The Config_Checker compares the Kernel main-stack bound and each Partition's with the layout's regions; the main stack's bytes in use lie in Kernel RAM in every state the stubs reach from boot | Verus (Config_Checker). Lean (`Sched/WorldTop.lean`, `WorldRoom.lean`) |
| K6 | A Partition's overflow is a fault regardless | No address below a Partition's stack is writable in its view | Section 2, M3 |

**How the steps compose.** K1 to K4 bound each stack's depth from the binary; K5 compares the bound with the space. K6 means the claim matters for memory partitioning only for the Kernel's main stack: a Partition that exceeds its bound faults.

**Tested as well.** Stack painting on the rig: the bytes used were within the bound in every configuration run (records of 2026-11-16 to 2026-12-05, earlier binaries).

### What this argument takes as given

1. For an instruction the Lean semantics has no form for, that its change of SP is what the decoder reads. Of the demo image's 23,197 instructions, six (floating-point, in one Application function) are of no form of the semantics since 2026-12-21.
2. `Balanced` is not checked by the tool. A survey found it false of returns under an `it` and in the naked interrupt stub; for functions with a conditional return it rests on the calling convention.
3. A call returns with SP as it was; a function on the panic path does not return; the bytes after a table branch are its table.
4. Which bodies have an indirect call, and that its candidates are every value it can take (PR-18).
5. The list of 32-bit instructions that can write SP is from the manual's tables and tested instructions.

### Open findings that touch it

Audit M5 is closed; what it leaves is named in the audit document (floating-point arithmetic has no form; of a call's return the address and the balance of exits are supposed, of a supervisor call's the whole; of a table branch's landing the memory's bytes and the index's range). Audit low items: any `F85D Fxxx` is decoded as a return, so one form of indirect branch is unread; the stack-bounds file is not tied to the binary; `vpush` and `vpop` are not classed as floating-point.

## 13. An Application can be proved on top of the Kernel

> Proved for the PACEMAKER Application's therapy logic: no ventricular Pace within the upper-rate interval; a Pace is always pending within the escape interval, across changes of State and commands; pacing goes on. Proved of the source, on the Partition API's trusted contracts, with two stated suppositions.

| | Step | Proved | By |
|---|---|---|---|
| X1 | P1, the upper rate | No ventricular Pace is issued within the upper-rate interval of the last ventricular event, with a stated exception for triggered Modes | Creusot on `pm-core` (`step`, `p1_inv`) |
| X2 | P2, the escape interval | A Pace is pending within the escape interval, across events, changes of State and commands | Creusot on `pm-core` |
| X3 | The instructions match the state | The instructions the step returns are of the Pace the returned state has pending; only a Pace a compare can have delivered is accounted | Creusot |
| X4 | Pacing goes on | Every Pace the step could account has a report to come in the driver's state; an unconfirmed Chamber has a report to come; both kept by every Job of the Therapy_Partition from its first state | Creusot across `pm-core`, `pm-hw` and the Therapy_Partition (`paces_inv`, `reports_inv`) |
| X5 | Commands are validated | An admitted parameter set satisfies `av_fits`, and `url_floor` in the Modes that track; a frame the decoder returns had its CRC | Creusot (`validate`, the frame decoder) |
| X6 | The shared state is consistent | The invariant of the Resource `timing` is kept by every Critical_Section of every Partition that uses it | Creusot on six members |
| X7 | The Kernel gives it its time and memory | Sections 2 and 3, for the pacemaker's configuration | As there; the analysis verdicts for its measured configuration are the rig's |

**How the steps compose.** X1 to X3 are properties of one pure step function. X4 and X6 carry them through the hardware layer and the Jobs that call the step, so they hold of the Partition's state over time, not only of one call. X5 keeps the suppositions true of what a programmer can send. X7 is what makes a property of the Partition's code a property of the device: other Partitions cannot change its state or take its time.

**Tested as well.** The rig stages E1 to E5 (pacing over the parameter table, dual-Chamber Modes, the link, injected faults, rate adaptation, magnet and battery states; `docs/rig_tests.md`, section 3), and a randomized test of the step against a model of the driver.

### What this argument takes as given

1. The Partition API's contracts are `trusted` in Creusot; that each follows from the Verus statement is by reading.
2. `url_floor` in Modes that do not track; that a tick or atrial event that puts a change in force is not before the last ventricular event.
3. The hardware layer's registers behave as its model (`pm_hw::Hw`).
4. The proofs are of the source under a third compiler front end (G1).
5. Triggered Modes (AAT, VVT) have part of P2 only.

### Open findings that touch it

Audit M9, built 2026-12-21: a Sense that brings in a change is answered by the triggered response of the Mode in force from it, and the clause of `step` that states P1 at such a Sense now has P1's exception for triggered Paces (it had none); no rig run of the changed binaries was made. Audit low items: the URL is not validated in non-tracking Modes but limits smoothing; DDD to AAI makes one A-A interval LRL + AV. `docs/pacemaker/proofs.md` lists the properties that are not proven.

## 14. The proofs are not vacuous

> Shown, not proved: the statements the other sections cite can fail, their hypotheses can hold, and the important ones are established twice.

| | Step | Shown | By |
|---|---|---|---|
| V1 | A wrong program is rejected | 1,128 registered mutations, each a change to a source or Lean file that a named proof must reject; the register is checked current by the static checks | `docs/proof_mutations.toml`, `cargo xtask mutations` (count from `cargo xtask check`, 2026-12-21) |
| V2 | Hypotheses can hold | Every hypothesis structure of the Lean proofs has a closed witness: 98 entries, 98 with a witness | `docs/proof_witnesses.toml`, `cargo xtask witnesses` (run 2026-12-21) |
| V3 | No hidden assumption | No `sorry`, no new axiom, `native_decide` or `bv_decide` in the Lean library; the trust scan is a static check; trusted functions and Kani stubs are registered with a reason | `cargo xtask check`; `docs/kani_stubs.toml`; the assumptions register |
| V4 | Two provers, one function | The Kernel's logic and entry cores are proved in Verus from the source and in Lean from the compiled crate's translation; Kani checks the compiled code at bounded sizes | Sections 6 to 8 |
| V5 | The premises of the timing theorem hold together | All seventeen per-execution forms of Property 18 are applied to one Job on the QEMU configuration with no premise left | Lean (`Tab/Qemu/WitnessTiming.lean`) |
| V6 | Findings are kept | Statements found false or vacuous are recorded with their corrections: `Follows` as first stated, `TabOk`, the audit's H5 | `docs/bugs_found.md`, `docs/audit_2026-12-20.md`, `Sched/FollowsFinding.lean` |

**How the steps compose.** V1 answers "would the proof notice a defect". V2 and V5 answer "does the theorem say anything". V3 answers "what was assumed without saying". V4 reduces the chance that one prover or one translation is wrong in the same place. V6 is the record that these checks have found things.

### What this argument takes as given

1. A mutant shows one changed line is caught, not that every defect is. The mutants are chosen by hand.
2. A witness shows a hypothesis is satisfiable, not that the product satisfies it. V5's instance is one Job at clock 0 with placeholder timing data.
3. Models restated in Lean are the Verus ones by reading (G8), reduced where one statement serves both sides and by the line-by-line stub comparison.

### Open findings that touch it

Audit low items: no witness for two of the joint-run relations with a Job; the hand copies of the QEMU demo's tasks, sites, parameters and tables used by the witnesses are correct today and tied to nothing. No full verification job has run on the present tree, so the mutation run as a whole is not of the present sources; the register's currency is.
