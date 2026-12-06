# IronOxide component by component

Written 2026-12-06 from the tree at commit `6f9cfafb`.

This page lists the parts of the system. For each part it says what it is, what it does, and what happens to data there: what comes in, what the part keeps, and what leaves it. It does not say what is proved of each part (`docs/components_and_proofs.md` does) and it does not draw the flows (`docs/diagrams_build_time.md` and `docs/diagrams_runtime.md` do).

Four terms are used throughout. A **Task** is declared once. A **Job** is one execution of a Task. A **Release** makes a Job ready to run. A **Partition** is a group of Tasks with its own memory and its own fault policy.

The parts fall into five groups:

1. What runs on the Target (sections 1 to 9).
2. What turns a declaration into a binary and checks that binary (sections 10 to 17).
3. What measures the binary and decides schedulability (sections 18 to 20).
4. What proves the code (section 21).
5. What runs all of it and keeps the results (sections 22 and 23).

Section 24 covers the two Applications in the repository.

---

## On the Target

### 1. Reset path and vector table (`crates/rsk-entry`)

**What it is.** The first code that runs after a reset, and the table that tells the processor which handler serves each exception.

**What it does.** It masks interrupts, zeroes each region's data, runs the boot checks and, only if every check passes, configures the processor and starts the Kernel. If a check fails the system stays in the safe state with nothing enabled.

**Data.**

| | |
|---|---|
| In | The linked binary's tables: the configuration, the memory layout, their checksums. The processor's identification and configuration registers. |
| Kept | Nothing of its own. It writes zero over every Partition's RAM and the Kernel's RAM before use. |
| Out | A configured processor (interrupt priorities, the memory protection unit on, the floating-point settings, the watchdog) and a Kernel state at instant 0. On a failed check: a record of which check failed. |

### 2. Kernel logic (`crates/rsk-logic`)

**What it is.** The part of the Kernel that decides. It is plain Rust with no hardware access: the scheduler, the time base's bookkeeping, the Budget accounts, the sporadic intake rules, the Endpoint index state, the event log and the Health_Monitor's decisions.

**What it does.** Given an event (a timer tick, an interrupt, a supervisor call, a fault) it updates the Kernel's state and answers what must happen next: which Task to dispatch, which timer instant to arm, which response to apply.

**Data.**

| | |
|---|---|
| In | The constant configuration (Tasks, Priorities, Ceilings, Budgets, periods, deadlines, minimum inter-arrival times, fault responses). The current instant and the cycles since the last charge point, both handed in by Kernel_Arch. The arguments of a supervisor call, already checked. |
| Kept | One state structure in Kernel RAM: per Task, whether a Release is pending, deferred or in progress; the stack of preempted Jobs; the lock stack and the system ceiling; each Job's Budget account; the timer slots (next Release, deadline, Budget event, unmask instant); each Endpoint's read and write positions; the event log; the safe-state flag. |
| Out | Decisions only: the Task to start, the mask level, the next compare instant, the actions of a response. It writes no register and no Partition memory. |

### 3. Kernel_Arch (`crates/rsk-kernel`)

**What it is.** The part of the Kernel that touches the Cortex-M4F. It has three layers: the assembly stubs that the processor enters, the entry cores (Rust, one per kind of entry), and the hardware layer (register drivers and single instructions).

**What it does.** A stub saves the interrupted context and calls its entry core. The core reads the time, calls the Kernel logic, and applies the answer to the hardware: it loads a Partition's memory view, sets the interrupt mask level, pends a Task's dispatch vector, arms the timer. The stub then returns to the Job that should run.

**Data.**

| | |
|---|---|
| In | The exception frame the processor stacked (the Job's registers and return address). The supervisor-call number, read from the Job's code at an address checked to be in flash. The timer's counter and the cycle counter. |
| Kept | Per preemption level, a record of the Job that was interrupted: its stack pointer, its Partition, the return word. The saved registers themselves sit on the Kernel's main stack. The last charge point (a cycle-counter reading). The extended 64-bit instant. |
| Out | Register writes: the memory protection unit's regions, the mask level, interrupt pending and enable bits, the timer compare. A reply word written into the caller's exception frame. A first frame written on a Partition's stack when a Job starts. |

### 4. Health_Monitor (in `rsk-logic` and `rsk-kernel`)

**What it is.** The Kernel's handling of everything that goes wrong: an illegal access, a Budget overrun, a missed deadline, a sporadic source that fires too fast, misuse of the API, a panic in a Task.

**What it does.** It records the event first, looks up the response the Partition declared for that kind of event, and applies it. The responses are a closed set: record only, record and continue, end the Job, stop the Partition, restart the Partition, safe state.

**Data.**

| | |
|---|---|
| In | The event's kind, Task, Partition and instant. |
| Kept | The event in the Kernel's log. The log has a fixed size and lies in Kernel RAM. |
| Out | Changes to the offending Partition only, unless the response is the safe state: its Jobs ended, the Resources they held released, its pending Releases dropped. On a stop or restart its EasyDMA transfers are stopped and its Endpoints re-initialized, and on a restart its RAM is zeroed. Other Partitions' Jobs, accounts and timer slots are left as they were. |

### 5. Partition API (`crates/rsk`)

**What it is.** The library a Task body is written against. It is the only way Task code reaches the Kernel.

**What it does.** Each operation packs a request word and issues a supervisor call: lock and unlock a Resource, read the current instant, raise a Release_Signal, send to or receive from an Endpoint, lend a buffer for an EasyDMA transfer, write an EasyDMA register, end the Job. It reads the Kernel's reply and turns it into a typed result.

**Data.**

| | |
|---|---|
| In | Typed handles generated for the Partition (its Resources, signals, Endpoint roles, EasyDMA channels). The Task's own values. |
| Kept | Nothing in the Kernel. In the Partition's RAM: the cells behind shared Resources, the per-Task state cells, a role's protocol state. |
| Out | A request word and up to three arguments in registers. For a message, the address of a buffer in the Partition's own RAM; the Kernel copies from or to it. |

### 6. Partitions and Tasks (the Application's crates)

**What they are.** The Application's code. Each Partition is its own crate; each Task is one function in it.

**What they do.** Whatever the Application is for. A Job runs unprivileged, from its entry to its return, and can be preempted by a Job of higher Priority.

**Data.**

| | |
|---|---|
| In | The Partition's own RAM and the peripherals it owns. Messages received from Endpoints. The current instant. |
| Kept | Static data in the Partition's RAM. Declared values that are not zero are zero at run time, so the zero state must be the empty state. |
| Out | Writes to its own RAM and peripherals. Messages sent. Anything else faults: another Partition's memory, the Kernel's memory, a Kernel peripheral, or an address below its own stack. |

### 7. Resources and Critical_Sections

**What they are.** A Resource is data shared by Tasks of one Partition. A Critical_Section is the stretch of a Job between locking and unlocking it.

**What they do.** Locking raises the system ceiling to the Resource's Ceiling, so no Task that could touch the Resource starts. Unlocking restores the ceiling that was there before.

**Data.**

| | |
|---|---|
| In | The lock request names the Resource. |
| Kept | The data stays in the Partition's RAM. The Kernel keeps only the lock stack and the ceiling. |
| Out | Nothing leaves the Partition. If the Health_Monitor ends a Job inside a Critical_Section, the Kernel releases the lock and logs one event with the number of Resources released; the data is left as the Job left it. |

### 8. Endpoints and Protocols

**What they are.** An Endpoint is a bounded, one-way queue of fixed-size messages between two Tasks, which may be in different Partitions. A Protocol states the order of sends and receives each role must follow.

**What they do.** A send copies the message out of the sender's buffer into the Endpoint's storage. A receive copies the oldest message into the receiver's buffer. A send can also release the receiving Task.

**Data.**

| | |
|---|---|
| In | The sender's bytes, from a buffer the Kernel has checked lies in the sender's Partition. |
| Kept | The message, in storage inside Kernel RAM that no Partition can write. Each Endpoint's positions and count. |
| Out | The same bytes, copied into a buffer the Kernel has checked lies in the receiver's Partition. When either Partition is stopped or restarted, its channels are emptied and the peer is told. |

### 9. EasyDMA services

**What they are.** The Kernel's control over peripherals that read or write memory on their own (on the nRF52840: SPIM, UARTE and the like).

**What they do.** A Task cannot program a transfer's pointer or length itself: those registers are read-only to it. It asks the Kernel, which checks the buffer and programs them.

**Data.**

| | |
|---|---|
| In | A channel of the caller's Partition, a buffer address and a length. |
| Kept | Which buffer each channel holds. The Task cannot reach the buffer's bytes while a transfer holds it. |
| Out | The pointer and count registers of the caller's own peripheral, written by the Kernel. Any other register write the Task asks for is refused unless it is a register of its own peripheral that is not a pointer, count or list register. |

---

## From a declaration to a checked binary

### 10. App_Declaration (`rsk::app!`, `crates/rsk-macros`)

**What it is.** The one place an engineer states the system's structure: Partitions, Tasks with their kinds and timing, Resources, Endpoints, signals, peripherals, fault responses, the Target.

**What it does.** Nothing by itself. It is the Generator's input.

**Data.** It is source text in the declaration crate. Everything downstream is derived from it and nothing in it is repeated by hand elsewhere.

### 11. Generator (`crates/rsk-gen`)

**What it is.** A host tool run at build time.

**What it does.** It validates the declaration, derives every value that must not be maintained by hand (Ceilings, the priority map, lock-stack capacity, timer slots, dispatch vectors, region sizes), lays out memory, and writes one directory of files per configuration. It refuses a declaration outside its stated conditions and writes nothing for it.

**Data.**

| | |
|---|---|
| In | The App_Declaration. The Target table (memory sizes, interrupt lines, peripherals). |
| Kept | Nothing between runs. |
| Out | `partition_NAME.rs`: the typed handles each Partition may use. `system_manifest.rs`: the Kernel's constant tables with a checksum. `link.x` and `memory.x`: where every section goes. `task_model.json`: every declared and derived value, marked which is which. `summary.txt`: the configuration for review. |

### 12. Task_Model (`crates/rsk-model`)

**What it is.** A versioned JSON document, with published schemas for it and for the other documents the tools exchange (WCET_Records, Kernel_Timing_Parameters, the analysis report, the Build_Manifest).

**What it does.** It carries the configuration from the Generator to every tool that does not read Rust: the Config_Checker, the Link_Checker, the Analyzer, the rig.

**Data.** Written once per configuration by the Generator and read by the tools. No tool changes it. The Config_Checker recomputes the derived values from the declared ones and does not take the Generator's word for them.

### 13. Compiler and linker

**What they are.** The pinned Rust toolchain and its linker, driven by the generated linker script.

**What they do.** They compile the Kernel, the Partition API, the system crate and each Partition crate, and place each Partition's code and data in that Partition's regions.

**Data.** Source in, one ELF binary out. A section that does not fit its region is a link error and there is no binary. These tools are trusted; the checkers below read their output.

### 14. Profile_Lint (`crates/rsk-lint`)

**What it is.** A source-level check of Application and Kernel code against the profile's rules.

**What it does.** It refuses what the profile excludes: heap allocation, unbounded loops, function pointers and the like.

**Data.** Rust source in; a list of violations out. It changes nothing.

### 15. Link_Checker (`crates/rsk-link`, with `crates/rsk-elf`)

**What it is.** A host tool that reads the linked binary's machine code.

**What it does.** It decodes every function, builds the call graph, and bounds the stack each Task and the Kernel can use. It also scans for what must not be there: recursion, unresolved calls, a privileged mask instruction outside the stubs, a `Reset` that does not mask interrupts first. A function it cannot bound fails the build.

**Data.**

| | |
|---|---|
| In | The ELF binary. The Task_Model (stack sizes, which Task belongs to which Partition). |
| Kept | Nothing between runs. |
| Out | A stack-bounds file (worst case per Task and per region, and the Kernel's main-stack bound) and a list of violations. |

### 16. Config_Checker (`crates/rsk-confcheck`)

**What it is.** A second host tool that reads the binary, independent of the Generator.

**What it does.** It recomputes the derived values from the declared ones in the Task_Model and compares them with the tables it finds in the binary: the configuration image, the memory layout, the vector table, the zero table, the peripheral windows, where Endpoint storage lies. Any difference fails the build.

**Data.**

| | |
|---|---|
| In | The ELF binary, the Task_Model, the Link_Checker's stack bounds. |
| Kept | Nothing between runs. |
| Out | The number of values checked and each one that does not match. |

### 17. Protocol_Checker (`crates/rsk-protocol`)

**What it is.** A host tool for the Protocols declared over Endpoints.

**What it does.** It checks that a declared Protocol cannot reach a state where every role waits, projects it onto each role, and produces the per-role operations the Partition API exposes.

**Data.** The Protocol's text in; a verdict, per-channel bounds and the role types out.

---

## Timing

### 18. HIL rig (`crates/rsk-hil`, `crates/rsk-wcet`, `crates/rsk-wcet-agent`, `apps/hil-stimulus`)

**What it is.** Three nRF52840 boards, a logic analyzer and the host software that drives them. One board runs the binary under test; one generates stimulus.

**What it does.** It flashes an instrumented build, runs a scenario for a set time, and reads back what the Kernel recorded about itself: how long each kind of Kernel entry took, the lag from a nominal Release instant to the Release, each Job's execution time from the Budget accounting, response times, stack use, branch coverage. It also runs tests that compare the chip with the hardware model rule by rule, and the boot-check and isolation suites.

**Data.**

| | |
|---|---|
| In | A HIL build of the binary (the flight code plus a trace ring and trace pins; the instrumentation's cost is inside the measurements). A scenario. |
| Kept | On the Target, during a run: a statistics record and a trace ring in Kernel RAM. On the host: the built binaries under `target/`, overwritten by the next build. |
| Out | Under `docs/hil/`: Kernel_Timing_Parameters and WCET_Records as JSON, each carrying the hash of the binary it was measured on, the clock, the scenario and the observed maximum with the margin applied; and one report per run. The binaries themselves are not kept. |

### 19. Analyzer (`crates/rsk-analyzer`)

**What it is.** The schedulability analysis: a host tool.

**What it does.** For each Task it computes a worst-case response time from the Task's execution time, the blocking by one lower Critical_Section, the Kernel's overhead terms and the interference of higher-Priority Tasks, and compares it with the deadline. It refuses inputs it cannot tie to the binary.

**Data.**

| | |
|---|---|
| In | The Task_Model, the WCET_Records, one or more sets of Kernel_Timing_Parameters (it takes the larger value of each parameter), and the Build_Manifest. A record whose binary hash the manifest does not list is rejected. |
| Kept | Nothing between runs. |
| Out | A report: PASS or FAIL, utilization, the response time and deadline of each Task, the hashes of every input. With placeholder timing the report says so and is not timing evidence. On request, a UPPAAL model of the same Task set for a cross-check. |

### 20. Timing records

**What they are.** The two kinds of JSON the rig writes and the Analyzer reads.

**What happens to them.** A record is valid for one binary only. When the code changes the binary's hash changes, the records no longer match the manifest, and they are not used as timing evidence until the rig has run again on the new binary. Only the latest record of each configuration is in the tree; earlier ones are in the repository's history.

---

## Proofs

### 21. The provers and what each reads

| Tool | Reads | Produces |
|---|---|---|
| Verus | The flight source of the Kernel, the Partition API, and the verified cores of the host tools, with their contracts | Per crate, a count of verified functions or the failing obligation |
| Charon and Aeneas, then Lean | The compiled crates, translated to Lean definitions; hand-written theorems about them under `proofs/aeneas/lean` | A build that succeeds only if every theorem checks |
| Kani | Harnesses on the compiled Kernel code with symbolic inputs, at the demo's sizes | Pass or a counterexample per harness |
| Creusot (the App_Prover) | Task bodies of the Applications, with contracts as attributes | Per member, proved or the failing goal, under two solver pairs |
| Mutation register (`docs/proof_mutations.toml`) | A registered change to a source or Lean file, applied to a copy of the tree | Whether the named proof rejects the change. A change that survives shows a statement that says nothing. |

**Data.** The provers read source and write only logs and verdicts. Nothing they produce is linked into a binary. The registers under `docs/` (assumptions, mutations, witnesses, the trusted base) are written by hand and checked against the sources by `cargo xtask check`.

---

## Running it all

### 22. The verification job (`xtask`)

**What it is.** One command, `cargo xtask verify`, and the smaller commands it is made of.

**What it does.** On one revision it runs the static checks, generates and builds every configuration, runs the three build checks on each binary, the provers, the tests, the QEMU and rig spikes, the Analyzer and the conformance suite. It ends with the number of violations.

**Data.**

| | |
|---|---|
| In | The working tree, the committed rig records, the attached boards. |
| Kept | A build directory of its own under `target/xtask-verify`, emptied at the start of each run unless told otherwise. |
| Out | The Build_Manifest (the hash of every binary and tool) and one Evidence_Item per result in the evidence store. |

### 23. Evidence store and the generated documents

**What it is.** The directory of Evidence_Items the job writes, and two documents made from it.

**What it does.** `docs/traceability_matrix.md` lists every acceptance criterion with its evidence. `docs/requirements_evidence.md` states each requirement in prose with the contracts cited for it; a cited contract is hashed, so a changed contract fails the check until its row has been read again.

**Data.** Each item names its inputs by hash. The store is overwritten by the next job; the two documents are in the tree.

---

## Applications

### 24. The demo and the PACEMAKER experiment

| Part | What it is | What happens to data there |
|---|---|---|
| `apps/p1-demo` | The demonstration Application: three Partitions, seven Tasks, and the variants the rig measures (timing, stress, measure, response, isolation, cycles, coverage) | Sensor-style values pass between Tasks through Resources and Endpoints. The variants differ in load and instrumentation, not in structure. |
| `apps/pacemaker` with `crates/pm-core`, `crates/pm-hw` | A pulse generator built on the Kernel as an experiment: therapy logic, a hardware layer for pacing and sensing, a communication Partition, diagnostics | Sensed events and timer instants come in. The therapy step decides the next Pace and arms a compare. Programmed parameters arrive over a serial link, are validated against the specification's limits, and are refused if outside them. |
| `apps/heart-sim` | A simulated heart on the stimulus board | It produces sense pulses and observes Paces, by scenario. |
| `tools/dcm-stub`, `tools/pm-bridge`, `crates/pm-judge` | The host side of the experiment's link, a bridge board, and the judge of logic-analyzer captures | Commands and programs go out over the link. Captures come back and are judged against the specification's timing. Verdicts are written under `docs/pacemaker/rig/`. |

Each Application is built, checked, measured and analysed by the same tools as any other; nothing above is specific to one of them.
