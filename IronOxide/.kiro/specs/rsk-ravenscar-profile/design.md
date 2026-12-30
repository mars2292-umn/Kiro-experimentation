# Design Document

**rsk: a Ravenscar-Style Concurrency Profile for Rust**

Status: Draft 0.1 (design phase). Implements requirements.md Draft 0.2. Requirement references (Rn.m, PR-nn, ASM-nn, ORQ-nn, RN-nn, PAR-nn) point into requirements.md; design decisions are numbered DD-nn.

## Overview

rsk keeps RTIC's central idea: the Cortex-M interrupt controller is the scheduler, and the Stack Resource Policy (SRP) is implemented by priority masking. It changes three things that RTIC leaves to the user, because the requirements demand DO-178C-style robust partitioning and analyzable timing:

1. **Every Task body runs unprivileged.** The Kernel enters each Job through its own interrupt vector, as RTIC does, but then drops to unprivileged Thread mode with that vector still active. The NVIC therefore still enforces the SRP start condition in hardware, while the MPU confines each Partition to its own memory and peripherals (DD-01).
2. **The Kernel sits above every Ceiling.** One NVIC priority level is reserved for the Kernel: SVC, faults, the time-base timer, and peripheral-interrupt intake. Budget enforcement, MIT enforcement, and fault handling therefore work whatever the System_Ceiling (R18.2), and Kernel code never preempts itself, which keeps the verified Kernel sequential (DD-02).
3. **Everything that varies is generated and checked twice.** A proc-macro Generator turns one App_Declaration into Generated_Config, a JSON Task_Model, and a linker script. An independently written Config_Checker recomputes every derived value from the Task_Model and compares it with the linked binary (R26), so the Generator does not need TQL-1/TQL-2 qualification.

### Design decisions

| ID | Decision | Resolves | Main requirements |
|---|---|---|---|
| DD-01 | Hardware SRP dispatch with unprivileged Thread-mode Jobs: each Task has a dispatch vector (after each transition the Kernel pends the vector of the Job that the verified selection chooses, and NVIC arbitration takes exactly that vector, as the Hardware_Model proves for Property 1); its Kernel stub returns to unprivileged Thread mode, which deactivates the vector, and the Kernel holds BASEPRI at the executing Job's level or the System_Ceiling, whichever is higher; locks are SVC calls that raise BASEPRI; Job end unwinds the stub's level record. *Revised 2026-10-08 by the P1 spike: the original "vector still active (NONBASETHRDENA)" form is impossible, see "Running Jobs unprivileged".* | ORQ-01, ORQ-28 | R7, R8, R16, R20 |
| DD-02 | One Kernel-reserved NVIC level (the most urgent). SVC, MemManage, BusFault, UsageFault, the time-base TIMER, and peripheral intake run there; Tasks use the remaining 7 levels. Kernel code is non-reentrant. | R18.2 decision, ORQ-23 | PR-33, R7.4, R18, R19, R22.2 |
| DD-03 | Equal-priority order is the NVIC's fixed exception-number order, assigned by the Generator in declaration order; no FIFO emulation. | ORQ-17 | R4.3, R4.6, R7.3 |
| DD-04 | Eager floating-point stacking (FPCCR.ASPEN = 1, LSPEN = 0); FPDSCR supplies the per-Job FP control settings. | ORQ-16 | R11 |
| DD-05 | Kernel time base on a TIMER peripheral clocked from HFCLK at 16 MHz, extended to 64 bits in software; timed events live in a static slot table, one slot per declared event. | ASM-16, ASM-19 | R9, R13 |
| DD-06 | Peripheral interrupts are Kernel intake handlers that timestamp, apply MIT enforcement, mask the source for the rest of the MIT window, and pend the Task's dispatch vector. | ORQ-23 | R10, R19 |
| DD-07 | One MPU layout per Partition: shared code, Partition code, Partition RAM (stack at the bottom, so overflow faults), and up to five peripheral windows; the Kernel uses the privileged background map. The layout also names the Kernel's peripheral intervals (the PPB and the Kernel-owned peripherals), which no Partition interval may overlap (R16.2). | ORQ-02 | R16, R20.4, R37 |
| DD-08 | EasyDMA-capable peripherals are mapped read-only to their Partition; writes go through a Kernel service that validates DMA pointer and length registers (`rsk::DmaBuf::lend`) and, since 2026-11-06, a second service for every other register of the peripheral (`rsk::dma_write`: tasks, events, shortcuts, ENABLE, configuration, pin selection), which refuses the pointer, count, and list-mode registers of every channel of the window and, since 2026-12-29, a pin selection that connects a pin the Partition does not declare (R17.8, implementation note 13); EasyDMA list mode is forbidden; PPI is Kernel-owned and configured at Init. *Realized 2026-11-13 (audit findings 1, 3, 10): until then the Kernel's layout did not carry the read-only flag and the owner's view mapped the window read-write; the boot clear of the PPI channels wrote CHENSET; and only the SPIM class's registers are described, the Generator rejecting RADIO, UARTE, SAADC and PWM.* | ORQ-03 | R17 |
| DD-09 | Endpoint buffers are Kernel-owned and operated inside SVC at the Kernel level, so their effective Ceiling is the Kernel level; payloads are copied. | ORQ-11 (partly) | R39, R40, R42 |
| DD-10 | Closed response sets: END_JOB, RESTART_PARTITION, STOP_PARTITION, SAFE_STATE, RECORD_ONLY (deadline misses only), RECORD_AND_CONTINUE (Overruns of highest-criticality Partitions only). | — | R14.5, R15.1, R18.5 |
| DD-05a | The Kernel starts the nRF52840 crystal oscillator at boot and waits on EVENTS_HFCLKSTARTED before the R12.1 clock check (2026-10-29: HFCLKSTAT.STATE alone reads running on the RC oscillator). HIL builds, and only they, write APPROTECT.DISABLE at boot (feature `debug-port`) and print nothing during the run (`quiet`): the Flight_Build leaves the access port protected. The nRF time-base driver pends its interrupt for a compare instant that has already passed (the compare is absolute). Every Job wrapper the Generator emits is `#[inline(never)]`, so it stays in its Partition's archive and section (a copy in the Kernel's text is an instruction access violation under the MPU), and each Partition module carries `rsk_target::{TICK_HZ, CPU_HZ, ms}` so that bodies state durations in time. | — | R12.1, R16.3, ORQ-30 |
| DD-11 | One crate per Partition; a generated linker script places each Partition crate's sections; Applications contain no link-level attributes; the Kernel's `rsk-entry` crate binds vectors. The Link_Checker checks the template since 2026-10-26: only the Kernel crates, `rsk`, the system crate, and the Partition crates have executable symbols (the binary crate has none of its own), and every vector table entry resolves into the Kernel realm. | — | PR-20, R6.3, R24.2 |
| DD-12 | Precise BusFaults: ACTLR.DISDEFWBUF = 1 for Kernel accesses and Strongly-ordered MPU attributes for Partition peripheral windows. | ORQ-27 | R14.3 |
| DD-13 | App_Prover: Creusot; Analyzer core and Kernel proved in Verus; Kani for the Kernel_Unsafe_Module and cross-checks. | ORQ-10 | R44–R46, R32.1 |

The rest of this document follows the deliverables of the request: architecture and data flow, module boundaries, key types, the ceiling-protocol state machine, the verification plan and trust-base analysis, and the comparison with Ravenscar and RTIC. Each section names the requirements it implements. Assumptions and open questions stay in requirements.md; the dispositions are in "Open Research Question Dispositions".

## Architecture

### Build-time data flow

One App_Declaration feeds every artefact. Each artefact that reaches the Analyzer is first checked against the linked binary (R24, R25, R26, R28.8).

```mermaid
flowchart LR
    AD["App_Declaration<br/>(#[rsk::app])"] --> GEN["Generator<br/>(rsk-macros, rsk-gen)"]
    GEN --> API["Context, Resource, Signal,<br/>Endpoint types"]
    GEN --> GC["Generated_Config<br/>(const tables)"]
    GEN --> TM["Task_Model JSON"]
    GEN --> LS["Linker script + MPU layout"]
    PC["Partition crates<br/>(Task bodies)"] --> RC["rustc P1-P4 /<br/>Ferrocene P5"]
    API --> RC
    GC --> RC
    LS --> RC
    PL["Profile_Lint"] -.-> PC
    RC --> ELF["ELF + Build_Manifest"]
    ELF --> LK["Link_Checker"]
    ELF --> CC["Config_Checker<br/>(independent)"]
    TM --> CC
    LK -- "stack bounds" --> CC
    ELF --> WH["WCET_Harness on HIL_Rig"]
    WH --> WR["WCET_Records"]
    TM --> AN["Analyzer + UPPAAL_Exporter"]
    WR --> AN
    PF["Verus, Kani, Creusot"] -.-> PC
    AN --> EV[("Evidence_Items")]
    CC --> EV
    LK --> EV
    PF --> EV
```

### Runtime structure

```mermaid
flowchart TB
    subgraph L0["NVIC level 0: Kernel (privileged, Handler mode, non-reentrant)"]
        SVC["SVC services: lock, unlock, raise, send,<br/>receive, DMA write, Job end"]
        FLT["MemManage, BusFault, UsageFault"]
        TMR["Time-base TIMER: releases, Budgets,<br/>deadlines, MIT deferral, watchdog feed"]
        INT["Peripheral intake: timestamp,<br/>MIT check, mask source"]
        HM["Health_Monitor"]
    end
    subgraph LT["NVIC levels 1-7: one dispatch vector per Task"]
        STUB["Dispatch stub (privileged, PRIMASK held):<br/>Budget switch, register save, MPU and CPACR switch"]
    end
    subgraph TH["Thread mode"]
        JOB["Jobs: unprivileged, own Partition's MPU view and stack"]
        IDLE["Idle activity: Kernel only, privileged, WFI"]
    end
    INT -- "pend vector" --> STUB
    TMR -- "pend vector" --> STUB
    SVC -- "pend vector" --> STUB
    STUB -- "exception return; vector stays active" --> JOB
    JOB -- "SVC" --> SVC
    JOB -. "fault" .-> FLT
    FLT --> HM
    TMR --> HM
```

### Priority and privilege model (DD-01, DD-02)

The nRF52840 implements 3 NVIC priority bits (PAR-06, ASM-03). The Kernel sets PRIGROUP so that all three bits are preemption bits and uses this map:

| NVIC level | Encoding | Used by |
|---|---|---|
| 0 | 0x00 | Kernel: SVC, MemManage, BusFault, UsageFault, time-base TIMER, peripheral intake, Kernel-owned interrupts |
| 1–7 | (8 − p) << 5 | Dispatch vector of each Task of Priority p (p = 7 is the most urgent) |
| base | — | Idle activity (Thread mode, no active exception) |

Ceiling c maps to BASEPRI = (8 − c) << 5, and the idle level maps to BASEPRI = 0. Even a Ceiling of 7 masks only Task vectors, never the Kernel, which is how R18.2 holds. The Hardware_Model proves it: no BASEPRI value and no active Task-level exception masks a Kernel-level exception (`lemma_kernel_level_never_masked`), so the NVIC takes one in every reachable state (`lemma_kernel_level_taken_in_every_state`) and ahead of every Task vector (`lemma_kernel_level_wins_arbitration`); a Job cannot set PRIMASK or FAULTMASK, because CPS and MSR are privileged-only (`lemma_job_cannot_set_mask`). These are the Kernel-reserved levels of PR-33, so an Application has at most 7 distinct Task Priorities (R22.2).

Each Task owns one dispatch vector: an EGU/SWI line or an unused peripheral interrupt line, whose NVIC priority the Kernel programs at boot with the map above. After every Kernel transition, the Kernel writes BASEPRI = encode(max(Priority of the executing Job, System_Ceiling)) and pends, through NVIC ISPR, the vector of the Job that the verified `Kernel::select` chooses: the eligible pending Release of highest Priority, the lowest Task identifier among equals. The NVIC takes a pending vector only if its group priority is strictly more urgent than the execution priority, which in Thread mode, with no exception active, is BASEPRI alone; among several takeable vectors it takes the most urgent, and among equals the lowest exception number. The Hardware_Model proves that the NVIC's choice is exactly the logic's: it takes a pending Task's vector exactly when the Task is eligible (`lemma_dispatch_takes_iff_eligible`, R7.1), takes the selected Job's vector and no other whatever else is pending (`lemma_dispatch_selects_srp_choice`, R7.2, R7.3), and takes none when no Job is eligible (`lemma_dispatch_idle_when_none_eligible`). So dispatch stays in hardware as in RTIC [RN-03, RN-07]. Those lemmas assume four facts about Kernel_Arch, which hold by inspection of `arch::cm4` rather than by proof: the BASEPRI rule above, PRIMASK clear in Thread mode, vector priorities from the map above, and no stale pending bit (a vector pended for a Release that was then suppressed; the dispatch stub rejects such an entry and the NVIC arbitrates again). Each Task has at most one pending Release because the Kernel keeps one Release state per Task (PR-12, R9.7). The Generator rejects an Application that needs more dispatch vectors than the Target has free interrupt lines, and assigns the vectors in Task (declaration) order from a strictly ascending list, so equal-priority vectors are taken in declaration order (DD-03).

**Running Jobs unprivileged.** On Armv7-M, Handler mode is always privileged [RN-30], so a Job must execute in Thread mode. The original DD-01 text assumed that, with CCR.NONBASETHRDENA = 1, the dispatch stub could return to Thread mode *with its own vector still active*, so that the NVIC alone would enforce SRP during the Job. **The P1 spike (task 3.1, 2026-10-08, QEMU mps2-an386 Cortex-M4) showed this is not what the architecture does**: `ExceptionReturn` always deactivates the returning exception (Armv7-M ARM B1.5.8, `DeActivate(ReturningExceptionNumber)`); NONBASETHRDENA only permits a return to Thread mode while *other* exceptions remain active. With the original stubs every Job ran at the base level, lower-priority dispatch vectors preempted Jobs holding Resources, and a second defect hid the first: the `cbnz r0, rsk_hop` cross-section branch of the SVC stub has no relocation and the assembler silently emitted a `nop`, so the two-step return never executed (recorded as ORQ-32).

DD-01 as revised keeps the hardware dispatch (per-Task vectors at the Task's level, pended by the Kernel and taken by NVIC arbitration) and enforces the *executing* Job's level in software: the Kernel keeps BASEPRI = encode(max(Priority of the executing Job, System_Ceiling)), set at every dispatch, lock, unlock and Job end. The Kernel level (priority 0) is never masked (`hw_model::lemma_kernel_level_taken_in_every_state`; `uj_010_basepri_never_masks_kernel_level` for the encoded values). No exception is active while a Job executes, so NONBASETHRDENA stays 0 and the Armv8-M concern of ORQ-19 is moot. Job end no longer needs a fake Handler-mode frame: the SVC (or timer, intake, fault) handler that ends the Job pops its own pushes and enters `rsk_unwind`, which restores the preempted context from the level record (PSP, CONTROL, EXC_RETURN, MPU view, BASEPRI), pops the R3-R11/LR record that the dispatch stub left on the MSP, and performs the handler's own exception return with the preempted context's EXC_RETURN; a killed resumed Job is ended in the same loop one level further down. The Partition stack floor is updated from the preempted Job's live PSP at every dispatch (the spike also found the floor being taken from the Job's *initial* frame, which let a same-Partition Job overwrite the preempted Job's stack). The spike's dispatch tests, MPU view switching between two Partitions, SVC lock/unlock with a Ceiling that blocks a higher-Priority Release, eager FP stacking and the operating-duration end pass on QEMU (`cargo xtask qemu`, `apps/p1-demo`); the HIL register-pattern and privilege-fault cases remain for task 3.3/7.x on hardware. The Hardware_Model states both halves of the exception-return rule (HW-07).

```mermaid
sequenceDiagram
    participant A as Job A (Priority a, Thread)
    participant N as NVIC
    participant S as Stub B (level b, Handler)
    participant B as Job B (Priority b > a, Thread)
    participant K as Kernel (level 0, SVC)
    N->>S: take vector B (b above BASEPRI = max(a, System_Ceiling))
    Note over A,N: hardware stacks A's frame (extended if A's FP context is active) on A's PSP
    S->>S: PRIMASK on; charge A's elapsed cycles; save A's PSP, CONTROL, EXC_RETURN in the level-b record; push A's R3-R11, LR (and S16-S31) on the MSP
    S->>S: A's live PSP becomes its Partition's stack floor; load B's Partition MPU regions; BASEPRI = max(b, System_Ceiling); arm the next compare
    S->>B: write B's initial frame below the floor of B's Partition stack; CONTROL.nPRIV = 1; exception return to Thread mode (vector B deactivated)
    B->>K: SVC lock(r) / unlock(r): BASEPRI raised to the Ceiling, then back to max(level, Ceiling)
    B->>K: SVC job-end (the Task body returned into the trampoline)
    K->>K: job_return; pop the SVC stub's pushes; rsk_unwind(level b)
    K->>K: PRIMASK on; restore A's MPU view, BASEPRI = max(a, Ceiling), floor; pop A's R3-R11, LR (and S16-S31) from the MSP; PSP = A's PSP; CONTROL = A's
    K->>A: the SVC's exception return with A's saved EXC_RETURN (A's frame unstacked from A's PSP)
```

If the Health_Monitor killed A while B was in progress, `rsk_unwind` ends A as well (its level record is next on the MSP) and continues to the context A preempted; a response that ends the executing Job from the timer, intake or fault handler enters `rsk_unwind` the same way.

Exception entry does not stack CONTROL or R4–R11. The Kernel therefore keeps CONTROL, PSP and EXC_RETURN in a per-level record, a static array of 7 entries, since at most one Job per level is in progress, and leaves R3–R11/LR (and S16–S31) of the preempted context on the MSP, where the LIFO order of Jobs (Property 2) makes the record of the Job being ended always the MSP top once the ending handler has popped its own pushes. It restores them before each return to the preempted context. This keeps the preempted Job intact when the Health_Monitor ends Job B part-way through a function (R8.9, R14). It also stops a misbehaving Job from corrupting the registers of the Job it preempted. Stub work runs with PRIMASK held, so Kernel state is never touched concurrently. That work is bounded by L_kernel and is part of Δ_dispatch and Δ_complete. Tail-chaining and late arrival need no special handling: each stub reads the actual EXC_RETURN and PSP it was entered with.

**Locks.** Unprivileged code cannot write BASEPRI, so `lock` and `unlock` are SVC calls. The SVC handler checks the Resource identifier against the calling Task's declared Resources in Generated_Config. It then writes BASEPRI with BASEPRI_MAX semantics, so the value only rises, and pushes the previous value on the Job's lock stack. The stack's depth is at most the number of the Task's Resources (R8.10). Each lock costs an SVC round trip, against RTIC's inline BASEPRI write. Δ_lock_in and Δ_lock_out are measured in P3. Both calls end with the entry's common last steps (`apply_core`): the selection is settled again, so that the executing Job's Budget event is armed whenever the call leaves no Task admitted (R18.2). Until 2026-12-29 the lock wrote BASEPRI only; a lock served right behind the entry that had admitted a higher Task (an interrupt taken between the `svc` instruction and its handler) then masked that Task again with the Job's Budget event disarmed for its dispatch (the audit of 2026-12-22, H4). The lock's entry therefore runs the steps the unlock's runs, and Δ_lock_in is to be measured again. A privileged fast path for the highest Criticality_Level (ORQ-01 option c) is a later optimization.

### Interrupt intake and MIT enforcement (DD-06)

Every peripheral interrupt line bound to a Task runs at level 0 as a Kernel intake handler; the Task itself runs on its dispatch vector. On each event, the intake handler:

1. reads the time base and records the event instant; the lag from the hardware event is Δ_stamp;
2. masks the line in the NVIC;
3. if R10.1 accepts the event, pends the Task's dispatch vector and starts the MIT window;
4. re-enables the line at the later of one MIT after the event and the end of the Job (`Timing::mask_until`, since 2026-11-05; before, the window was measured from the previous accepted Release, which left a discarded event's source unmasked).

Every outcome masks the line for one MIT from the event: an accepted event, a deferred one, a discarded one (R10.2 under the discard policy, R10.3 while a Release is pending or deferred), and the refusal of R9.9 below. The discard case matters when a Job runs past its deadline under a continue response and the next event of its source finds the previous Release still pending: with the line left unmasked, a level-triggered source re-entered the Kernel at once, each entry a discard with its MIT_Violation, until the Job ended, which broke R19.1 in that window; the mask holds the line for one MIT as for every other outcome. Where the Job ends before the MIT has elapsed, the Task's deadline slot (free until its next Release) carries the unmask event for `mask_until`; where a Release is pending at the Job's end the mask lasts until that Job ends and its own window elapses.

An event the Kernel refuses because its Job could not complete within the operating duration (R9.9) leaves the line masked for good: no Job will ever clear the peripheral's event, and an unmasked level-triggered source would re-enter the Kernel at once, every time, until the operating end (the GPIOTE storm the HIL_Rig found on 2026-11-01, Verification_Plan 11.2). Only a Partition restart unmasks such a source, and the next event masks it again.

While the line is masked, further events stay latched in the peripheral and are delivered when the line is re-enabled. These sources therefore have the "coalesced and deferred" behaviour of R19.4, and the Generator rejects the discard policy for them. Each source costs at most one intake per MIT, which gives R19.1's ⌈t / MIT⌉ · Δ_irq bound: proven over the ghost history on 2026-11-05 (Property 9: `Kernel::inv` links every effective intake to the mask, `history::lemma_intake_count_bound` counts them; Verification_Plan 9.5). The Task's own code clears the peripheral event, which is why re-enabling waits for the Job to end. Release_Signal and Endpoint sources have no hardware line. Their MIT checks run in the SVC that raises or sends, and they support both deferral and discard (R10.2).

### Memory and MPU layout (DD-07, DD-11)

| Region | Contents | Unprivileged access |
|---|---|---|
| Kernel flash, Generated_Config | Vector table, Kernel code, constant configuration (R24.6) | none (background map, privileged only) |
| Shared code | `core`, `rsk` API, Endpoint typestate code; no writable statics (Link_Checker) | read and execute, all Partitions |
| Partition code (one per Partition) | The Partition crate's `.text` and `.rodata` | read and execute, own Partition |
| Partition RAM (one per Partition) | Stack at the lowest address, then `.data`, `.bss`, Resources, DMA buffers, Init_Arena | read and write, execute never, own Partition |
| Peripheral windows (up to 5) | 4 KB blocks of owned peripherals, grouped with subregions | Strongly-ordered; read-only for EasyDMA-capable peripherals (DD-08) |
| Kernel RAM, Endpoint storage | Kernel state, MSP stack, Endpoint buffers | none |
| Kernel peripheral intervals (not regions of any view) | The Private Peripheral Bus (NVIC, SCB, MPU, SysTick, DWT; PR-22) and the Kernel-owned peripherals of the Target (the time base, CLOCK, WDT, PPI on the nRF52840; PR-29) | none: the layout keeps every Partition interval apart from them, the boot validation checks it, and the proof states it for every view (R16.2, since 2026-11-05) |

With PRIVDEFENA = 1, the Kernel runs on the background map, so the eight MPU regions all serve the running Partition. Each Partition stack sits at the bottom of its RAM region, so an overflow leaves the region and faults before it modifies anything else (R16.5). This needs no guard region. Partition RAM regions are power-of-two sized and aligned. The Generator places them largest first and trims waste with subregion disables. It rejects layouts that do not fit (R20.4). Arranging all of this at link time is the reason for one crate per Partition (DD-11). The generated linker script places each Partition crate's input sections by archive name. Application crates can then keep `#![forbid(unsafe_code)]`, which the `unsafe_code` lint enforces by also rejecting `no_mangle`, `export_name`, and `link_section` (the attributes Rust 2024 marks unsafe, [Edition Guide](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-attributes.html)). The vector table and reset entry live in the Kernel-owned `rsk-entry` crate. That crate reaches the project's system crate through a path dependency (or a Cargo `[patch]` entry) that the Build_System sets up in the vendored source tree (R58.1). The Application therefore never defines a link-level symbol. This arrangement is validated in the P1 build spike (see Requirements Impact).

**Fallback (exercised).** The spike's outcome was the partial fallback described above rather than ORQ-01 option (b) (PendSV switch and software SRP): dispatch and selection stay in the NVIC, only the executing Job's level moved to BASEPRI. As anticipated, the change touched Kernel_Arch alone: the verified Kernel logic emits the same abstract actions ("pend vector", "set ceiling", "load Partition view") and its proofs were unchanged (208 items verified before and after).

## Components and Interfaces

### Module boundaries

| Crate | Kind | Contents | `unsafe` | Primary evidence |
|---|---|---|---|---|
| `rsk-logic` | `no_std` lib | The proof core, every item inside `verus!`: `logic` (portable state machine, with the ghost history of scheduling transitions `logic::history` that `Kernel` carries for the run-level theorems of tasks 4.12 to 4.14) and `hw_model` (Hardware_Model specs). Its own Verus crate since 2026-10-22, so its SMT queries never see Kernel_Arch declarations (proof stability); re-exported by `rsk-kernel` as `logic` and `hw_model` | forbidden | Verus, Kani cross-checks |
| `rsk-kernel` | `no_std` lib | Kernel_Arch: `arch::bound` (the bound Kernel `Bound` and `KernelOps`, the configuration CRC, and the priority encodings, inside `verus!` with specifications tied to the logic and the Hardware_Model), `arch::cm4::plan` (frame placement, the timer compare rule, the level lookup, the level records, inside `verus!`), `arch::cm4::entry` (every entry point as a verified core over `KernelOps`, `KernelArch` with its ghost hardware model, and `Tables`; `Cm4Hw` with four trusted functions), `arch::cm4` (shells and the `System` trait, outside `verus!`) and its `unsafe_module` (Kernel_Unsafe_Module: assembly, register access, SVC entry and exit, dispatch stubs) | `unsafe_module` only | Verus (bound, plan, entry), Kani (unsafe_module), HIL differential tests |
| `rsk-entry` | `no_std` lib | Vector table, reset entry, `HardFault`; references the project's system crate | all (part of the Kernel_Unsafe_Module) | Review against a fixed template, Link_Checker |
| `rsk` | `no_std` lib | Application API: Context types, `Mutex`, `Signal`, `now()`, Endpoint glue; safe wrappers over Kernel SVC stubs | forbidden | Kani (glue), Creusot contracts for App proofs |
| `rsk-macros` | proc-macro | `rsk::app!` front end; delegates to `rsk-gen` | forbidden | trybuild compile-fail suite |
| `rsk-gen` | host lib + CLI | Generator core: validation, Ceilings, capacities, MPU layout, linker script, Task_Model printer | forbidden | proptest; outputs re-checked by the Config_Checker |
| `rsk-model` | host lib | Task_Model, WCET_Record, and timing schemas (serde types plus JSON Schema files) | forbidden | Round-trip tests (R25.5, R33.2) |
| `rsk-protocol` | host lib | Protocol_Checker: projection, k-multiparty compatibility, bound k | forbidden | proptest (Property 20, against the global type's own semantics) |
| `rsk-lint` | host CLI (`syn`-based source lint) + `clippy.toml` | Profile_Lint | forbidden | UI tests (`tests/ui`, one fixture per lint) |
| `rsk-link` | host CLI | Link_Checker: symbols, call graph, stack bounds, instruction-class scans, dependency and allocator checks | forbidden | Fixture binaries |
| `rsk-confcheck` | host CLI | Config_Checker; depends only on a JSON parser and an ELF reader, not on `rsk-model` or `rsk-gen` (R26.1) | forbidden | Mutation suite (R26.7) |
| `rsk-analyzer` | host CLI | RTA (core in `verus!`), UPPAAL_Exporter, reports | forbidden | Verus (core), proptest, simulator, literature task sets |
| `rsk-wcet` | host CLI + target agent | WCET_Harness on probe-rs | forbidden | HIL runs |
| `rsk-hil` | host scripts | HIL_Rig orchestration, fault injection, Hardware_Model differential tests | n/a | Test reports |

```mermaid
flowchart BT
    P["Partition crates<br/>(Task bodies, Resources)"] --> D["Declaration crate<br/>(rsk::app!)"]
    P --> T["Shared payload-type crate"]
    D --> T
    P --> API["rsk"]
    D --> API
    API --> K["rsk-kernel"]
    S["System crate<br/>(Generated_Config, task table)"] --> P
    S --> D
    E["rsk-entry"] --> S
    E --> K
    B["Binary crate<br/>(no symbols of its own)"] --> E
    D -.-> M["rsk-macros"]
    M --> G["rsk-gen"]
    G --> R["rsk-protocol"]
```

### App_Declaration and generation pipeline (Component C)

The App_Declaration is written once, in a declaration crate, with the `rsk::app!` macro. Its syntax follows RTIC's attribute style [RN-06], and its content follows Hubris' whole-system manifest: every Partition, Task, Resource, Release_Signal, Endpoint, peripheral, and memory budget is declared up front [RN-09].

```rust
rsk::app! {
    target = nrf52840, profile = Ravenscar, operating_duration = 10.h(), safe_state = app_types::safe_outputs;

    partition nav (level = A, code = 64.KiB(), ram = 16.KiB(), stack = 4.KiB(),
                   fault = RESTART_PARTITION, overrun = RECORD_AND_CONTINUE,
                   deadline_miss = RECORD_ONLY, mit_threshold = 10) {
        peripherals = [SPIM0, GPIOTE];
        resource state: nav::State = nav::State::new()
            invariant |s: nav::State| s.mode@ <= 3;   // Resource invariant (R46.4), Pearlite over the value, for the App_Prover
        state control.cycles: u32 = 0;   // per-Task state (PR-25): a `PerTask` field of control's Context
        task control (periodic, period = 10.ms(), offset = 0.ms(), deadline = 10.ms(),
                      budget = 120.us(), priority = 5, fpu, resources = [state],
                      endpoints = [telemetry.nav]);
        task imu (sporadic, binds = GPIOTE, mit = 1.ms(), mit_policy = defer,
                  deadline = 1.ms(), budget = 40.us(), priority = 6, resources = [state]);
    }
    partition log (level = C, /* ... */) { /* ... */ }

    endpoint telemetry: protocol app_types::Telemetry { nav => nav.control, log => log.sink }, capacity = 4;
}
```

One declaration produces three expansions and one CLI run:

| Step | Runs in | Produces |
|---|---|---|
| `rsk::app!` in the declaration crate | proc-macro | Validation (R21, R22); exported `macro_rules!` manifests for each Partition and for the system crate; shared Release_Signal and Endpoint role types |
| `app_decl::rsk_partition_nav!()` in each Partition crate | `macro_rules!` | Resource cells, Context types, Task signature checks; the statics land in the Partition crate's archive, so the linker script can place them |
| `app_decl::rsk_system!()` in the system crate | `macro_rules!` | `pub static CONFIG: rsk::Config`: task table with entry functions, vectors, Ceilings, capacities, Budget and MIT tables, MPU views, Health_Monitor policy, checksum (R24.1) |
| `rsk-gen` CLI, run by the Build_System on the same declaration source | host | Task_Model JSON (R25), linker script, MPU layout report, configuration summary (R24.3) |

The proc-macro writes no files, so builds stay hermetic and reproducible (R59). The CLI and the macro share the `rsk-gen` library. Any divergence between the two shows up when the Config_Checker compares the Task_Model with the binary (R26.2).

### Kernel logic and Kernel_Arch (Component B)

The Kernel is a sequential state machine driven by five entry points: dispatch stub entry and exit, SVC, timer event, peripheral intake, and fault. All of them run at level 0 or with PRIMASK held. Verus proves each transition against the invariant and the Hardware_Model (R44). The entry points also state their behaviour: dispatch, Job end, lock, unlock, and selection carry the scheduler's postconditions together with Budget attribution and the Budget and deadline events; a fault states the safe state for the Kernel and the effect of each closed response on the faulting Partition (R14.5). Every response but SAFE_STATE is also proven to leave every other Partition unchanged (R14.9). Because the System_Ceiling is global, "unchanged" is defined per Partition: every other Partition's Releases, Jobs, Budget accounts, timing state, timed events, and held lock entries stay as they were, the System_Ceiling does not rise, and it still covers every Ceiling another Partition imposes (`others_unchanged`, `lemma_others_ceilings_in_force`); it may fall when the affected Partition releases a Resource. Intake states the MIT outcome of every event (accepted, deferred, or discarded with an MIT_Violation, Property 8). What the entry points do not yet state is listed in `logic/kernel.rs` (the Releases a timer event makes, the interrupt-source bound). The logic emits abstract actions, and Kernel_Arch applies them to the hardware.

```rust
verus! {
pub struct Priority(pub u8);   // 1..=7, 7 most urgent
pub struct Ceiling(pub u8);    // 0 = idle level, 1..=7
pub struct Instant(pub u64);   // time-base ticks, 16 MHz, never wraps in practice (DD-05)
pub struct TaskId(pub u8);
pub struct PartitionId(pub u8);
pub struct ResourceId(pub u16);

pub enum JobPhase { Idle, Deferred(Instant), Pending, InProgress { level: u8 } }

pub enum Action {
    Pend(TaskId), SetCeiling(Ceiling), LoadView(PartitionId), ArmCompare(Instant),
    MaskIrq(u8), UnmaskIrq(u8), StopDma(PartitionId), EndJob(TaskId), SafeState,
}

pub struct KernelState<const NT: usize, const NP: usize, const NS: usize, const NL: usize> {
    pub jobs: [JobPhase; NT],
    pub level_owner: [Option<TaskId>; 8],   // Job in progress at each NVIC level
    pub ceiling: Ceiling,                     // mirror of BASEPRI
    pub locks: LockStack<NL>,                 // (ResourceId, previous Ceiling), LIFO (R8.6)
    pub slots: [Option<Instant>; NS],         // timed-event slot table (R9.4)
    pub mit: [MitState; NT],
    pub budget: [BudgetState; NT],
    pub partitions: [PartitionState; NP],
    pub log: EventLog,
}

impl<const NT: usize, const NP: usize, const NS: usize, const NL: usize> KernelState<NT, NP, NS, NL> {
    pub open spec fn inv(&self, cfg: &Config) -> bool { /* SRP, lock-stack, slot, and MIT invariants */ }

    pub fn lock(&mut self, cfg: &Config, t: TaskId, r: ResourceId) -> (out: Result<Action, Fault>)
        requires old(self).inv(cfg), old(self).running(t)
        ensures self.inv(cfg),
                out.is_ok() ==> self.ceiling == max(old(self).ceiling, cfg.ceiling(r)),
                out.is_err() ==> !cfg.may_access(t, r);
    // unlock, job_end, timer_event, intake, raise, send, receive, fault: same pattern
}
}

pub trait KernelArch {
    fn now(&self) -> Instant;        // spec: monotone, matches the Hardware_Model time base
    fn cycles(&self) -> u32;         // DWT CYCCNT
    fn apply(&mut self, a: Action);  // spec: the Hardware_Model step that `a` denotes
}
```

`arch::cm4` implements `KernelArch`. Everything that touches registers is inside `unsafe_module`, as functions with trusted specifications listed in the Trust_Base_Register (R44.5). These are the dispatch stubs, the SVC entry, the exception-return paths, MPU loads, and BASEPRI writes. Each `unsafe` block, `unsafe fn`, and `unsafe impl` carries a justification identifier. The identifier links to a Kani harness or a Verus proof or lemma where one is feasible, and otherwise to a recorded review that states why none is (R6.4, R45.1). Before every exception return, the Kernel executes a DSB, the workaround for Cortex-M4 erratum 838869 on stores overlapping exception return. The workaround's applicability to r0p1 is confirmed in the Hardware_Model errata review (ASM-01, R11.6).

### Application API (`rsk`)

```rust
pub trait Mutex {
    type T;
    fn lock<R>(&mut self, f: impl FnOnce(&mut Self::T) -> R) -> R;   // shape reused from RTIC
}

// Generated per Task: one proxy per declared Resource, and nothing else (R8.7).
pub mod task_control {
    pub struct Context<'a> {
        pub state: rsk::Shared<'a, crate::State, rsk::Tok<Control>>,
        pub telemetry: rsk::RoleSlot<'a, app_types::telemetry::Nav>,
    }
}

pub fn control(mut cx: task_control::Context<'_>) {   // synchronous: no async (PR-09)
    cx.state.lock(|s| s.update());                     // `&mut State` cannot escape the closure (R8.6)
}
```

- **Re-entry is a type error (R8.10).** `lock` takes `&mut self`, and the Context holds one proxy per Resource, so nested locking of the same Resource does not borrow-check.
- **Implemented (task 5.6, 2026-10-23).** `rsk::Mutex` with `impl Mutex for Shared`; `rsk::Signal::raise` (SVC 7, `raise_core`: the raise is a Release_Source event of the bound Sporadic_Task at the current instant, attributed to the raising Partition, R10.5/R10.7; a signal of another Partition or an unbound one is API misuse); the generated Context holds one `Signal` per Release_Signal the Task `raises`; the Job wrapper binds the body's result with `let () =`, so an `async` body is a type error (PR-09). The `xtask/fixtures/api-misuse` workspace is the compile-fail evidence: re-entry (E0499), an escaping `&mut T` (lifetime error), an undeclared Resource (E0609), an `async` body (E0308); `cargo check` of each member runs in the workspace tests. `Tok<Control>` and `RoleSlot` of the sketch above are not implemented (Endpoints are P4).
- **Data-race freedom.** `ResourceCell<T>` is `Sync` only through an `unsafe impl` in the Kernel_Unsafe_Module. Its justification identifier cites the mutual-exclusion proof of R8.3 (R6.4, R45.1).
- **No waiting inside a Critical_Section (PR-08).** The closure receives `&mut T` only. Endpoint and Signal operations never wait (R40.4), and returning from the closure cannot end the Job.
- **Time (PR-24, PR-26).** `rsk::now()` returns the monotonic time base. The API has no timer, delay, or wall-clock operation.

### Endpoint_Library and Protocol_Checker (Component F)

Protocols are global types written in the App_Declaration (`protocol NAME { .. }`, task 21.1: inside the declaration rather than in the payload crate, since the proc-macro sees only its own tokens), in a Scribble-like syntax [RN-22]: `Label(Type): from -> to;` sequencing, `choice at Role { .. } or { .. }` with every branch starting with a message from the chooser to one same receiver under distinct labels, `rec Name { .. }` with a guarded `continue Name;`, and `end;`. The Protocol_Checker (`rsk-protocol`) checks the structure, projects the global type onto every role with the standard full merge, and explores every interleaving of the projections over asynchronous channels bounded by the declared capacity, which yields the bound k of every directed channel (R41.1) and checks deadlock, orphan, and unspecified-reception freedom within it. It accepts the Protocol only if the structure and the merge succeed and the bound is within the declared capacity. The Generator then emits a typestate API per role (task 21.3):

```rust
pub struct Nav<S>(PhantomData<S>);                       // zero-sized; the state is the type
impl Nav<S0> { pub fn send_fix(self, m: Fix) -> Result<Nav<S1>, (Nav<S0>, SendError)>; }
impl Nav<S1> { pub fn try_recv_ack(self) -> Result<(Ack, Nav<S0>), Nav<S1>>; }  // Err: buffer empty
pub enum NavState { S0(Nav<S0>), S1(Nav<S1>) }           // kept in the Task's RoleSlot between Jobs (R38.7)
```

A Job takes its role state out of its `RoleSlot`, which is static per-Task state (PR-25). It advances through the typed states and stores the result back before returning. Within a Job, every illegal operation is a type error (R38.4). Across Jobs, the enum keeps the state exact. If a Job returns with its slot empty, or drops a role value outside an end state, the generated Job wrapper reports a protocol violation to the Health_Monitor (R41.2). That is the run-time half of the affine-types gap noted in ORQ-11.

Sends and receives are SVC services that copy the payload into or out of Kernel-owned buffers at level 0 (DD-09, R42.2). Payload sizes are bounded by the declaration, so each operation has a WCET_Record. Cross-partition payload types must implement the `rsk::Plain` trait. The trait is derivable only for types that contain no references, pointers, or interior mutability and for which every bit pattern is valid (R42.1). It follows the zerocopy `FromBytes` pattern.

- **Implemented (task 21.2, 2026-11-07): the Kernel-owned buffers, before the Protocol_Checker.** The pre-Protocol declaration form is `endpoint NAME: TYPE { ROLE => PARTITION.TASK, ROLE => PARTITION.TASK } capacity = N, payload = BYTES;` (two roles, one directed channel each way of `capacity` messages, `payload` a multiple of 4 that bounds `size_of::<TYPE>()`, asserted at compile time in each Partition; `k` is recorded as the capacity until task 21.1 computes R41.1's bound), and a sporadic Task names the arrival as its Release_Source with `endpoint = NAME` (R40.3). The Generator emits the `ENDPOINTS` table (`EndpointCfg`: capacity, payload, the two Tasks and Partitions, the arrival-release flags, the storage offset), one `EndpointStorage` static of the system crate in the Kernel's RAM sized to every channel, the `RSK_ENDPOINT_IMAGE` and its checksum for the Config_Checker (which recomputes the table from the Task_Model's `endpoints`), and a `Context` field `rsk::Endpoint<TYPE, WORDS>` per role. The Kernel executes `send` (SVC 8) and `recv` (SVC 9) at its level with PRIMASK held: the executing Job must be the role's Task, the length the payload, and the word-aligned buffer inside the Partition's RAM interval (`message_permitted`, stack included), else the request is API misuse and the Partition's fault response applies; a send takes the next slot of the role's outgoing channel (`logic::endpoint::Fifo`, Verus: the view a FIFO of slots, push appends, pop removes the oldest, the count never above the capacity), copies the words in (`Action::Copy`, the copy glue under Kani), and, when the arrival is the receiving Task's Release_Source, raises the Release attributed to the sending Partition through `intake` (R10.7; MIT enforcement may discard the event, never the message, R10.8); a full channel returns `SendError::Full` with `EV_ENDPOINT_FULL` recorded against the sender (R40.5); a receive pops the oldest slot of the other role's channel and copies it out, or reports emptiness (R40.4). Atomicity gives R40.6: no Job end can interrupt an operation, since both run inside the SVC. A restarted or stopped Partition's roles are re-initialized with it (R14.10): the channels its roles receive on are emptied, what it sent stays with the receivers. The `rsk::Plain` bound (`unsafe trait`, the primitives and arrays of them; the derive is task 21.4) is what lets the receiver read the copied bytes as a value (R42.1, R42.2). The QEMU demo carries `telemetry: u32` from `control` (level A) to `log` (level C), four each way, drained each `log` Job (`telemetry_rx`, `telemetry_last`, `telemetry_full` in the safe-state report). Not yet: the Protocol and typestate API (21.1, 21.3), the peer-state errors (21.4), the Analyzer's blocking terms and the WCET_Records of the operations (21.5; the entry record counts them as `send` and `recv` entries), and a receive-role Release_Source on the demo.

- **Implemented (task 21.1, 2026-11-07): the Protocol_Checker, and where it deviates from k-multiparty compatibility (R38.6, R61).** `rsk-protocol` is a dependency-free host library of the Generator: `check_protocol(text, roles, capacity)` parses, checks well-formedness (R38.5, each rejection naming the interaction: a message to oneself, an unguarded or unbound `continue`, a choice with one branch or a branch not opened by the chooser, branches informing different roles first or sharing a label, a role of the Endpoint absent from every interaction), projects onto every role (R38.3; the full merge for the roles a choice does not inform first, rejecting with the role and the choice named when the branches cannot be told apart), and explores the product of the local types over asynchronous channels of the declared capacity, from which it takes the largest occupancy of every directed channel as its bound k and in which it detects deadlock, orphan messages, and unspecified receptions. **The deviation:** k-multiparty compatibility (Lange and Yoshida) is an existential bound, a k under which some k-bounded execution fires every send, which proves safety for unbounded channels; the Kernel's channels are finite and a full one is a reported fault (R40.5), so the checker computes the universal bound, the largest occupancy any interleaving reaches with every send enabled whenever its local type allows it. A stream without a reply (`rec X { M: a -> b; continue X }`) is 1-MC and unbounded here, rejected against any capacity (R41.1); a request-response loop is k = 1 each way. No comparison with Rumpsteak is made or planned (2026-12-11, the user's decision): Rumpsteak is purely a research prototype, so it is no reference to hold the Protocol_Checker against. Property 20's evidence is the agreement, over generated Protocols, of the global type's synchronous traces with those of the product of its projections, plus the tightness of k and the independence of the projection from the roles' order (`crates/rsk-protocol/tests/property20.rs`, 300 cases). The Generator (R22.7) rejects an Endpoint whose Protocol the checker rejects, records in the Task_Model the Protocol, k, every channel's bound, and every role's projection (`endpoints[].protocol`, `channels`, `projections`), and emits for a Protocol-governed role a raw word channel (`rsk::Endpoint<[u32; W], W>`) until task 21.3 generates the typestate API over the projection. The QEMU demo declares `PingPong` (a request-response loop with a stop branch) on the Endpoint `pingpong` between `control` and `log` with capacity 1, which the checker bounds at k = 1 each way. The plain form of task 21.2 (`endpoint NAME: TYPE { .. }`) stays for Endpoints without a Protocol, with k recorded as the capacity and no Protocol guarantee.

- **Implemented (task 21.3, 2026-11-07): the typestate role APIs and RoleSlots.** For every role of a Protocol-governed Endpoint the Generator emits, in the Partition's glue, a module `rsk_roles::<endpoint>_<role>` from the role's projection: one marker type per state (`S0`, `S1`, .., the initial state `S0`), a role value type `<Role><S>` (a `consumed` flag and a `PhantomData`) whose inherent methods in each state are exactly the projection's actions there, so that any other operation is a missing method and a type error (R38.4): `send_<label>(self, payload) -> Result<Role<S'>, (Role<S>, SendError)>` for an internal choice, `try_recv(self) -> Result<Recv<S>, Role<S>>` for an external one with an enum of the labels each carrying its payload and the state after it, and `finish(self) -> State` at an end. Messages are words on the Kernel's channel of task 21.2: word 0 the label's index in the Protocol, the payload's words after it (`rsk::words`), the declared payload being 4 bytes more than the largest message, asserted at compile time per label. The state between Jobs (R38.7) is the role's `State` enum, one variant per state plus `Empty`, in a per-Task `RoleSlot` cell the Generator emits (PR-25); a Job takes it (`take`, leaving `Empty`), advances it, and stores it (`store`); the enum is `#[repr(u8)]` with `S0` as 0 and the value's only field `false`, so that the zeroed image of a Partition restart is the initial state (R14.10). R41.2 at run time: `Drop` of a role value whose state is neither an end nor a recursion target reports a Protocol violation unless the value was consumed by an operation; a received label the state does not expect reports one and leaves the state; the generated Job wrapper reports one when the Job returns with its slot `Empty`. The report is a new SVC (`SVC_VIOLATION`, 10) that records `EV_PROTOCOL_VIOLATION` against the executing Task with no response; since 2026-11-09 the report names the Endpoint and role and the Kernel re-initializes the Endpoint (every role back to its initial state through the peer-state error), so that a dropped or unstored role state does not leave a role blocked for ever (the independent review's finding 14(f), Verification_Plan 5.15). The compile-time half of R41.2 (a session value dropped mid-Protocol as a type error) is not available in Rust's affine types, as ORQ-11 noted; the run-time detection is the implemented half. Evidence: the `api-misuse` fixture gains a Protocol and two members that must not compile (an operation the state lacks, E0599; a role value used after its operation consumed it, E0382; trybuild is not vendored, the fixture's `cargo check` is the mechanism), and the QEMU demo plays `PingPong` between `control` and `log` with one injected violation (the last `control` Job drops its state in S1 instead of storing it), counted by the safe state. The role modules were outside the App_Prover's translation at this revision; task 21.4 brought them in (below).

- **Implemented (task 21.4, 2026-11-07): the cross-Partition rules.** `#[derive(rsk::Plain)]` (rsk-macros) implements `Plain` for a `#[repr(C)]` or `#[repr(transparent)]` struct of `Plain` fields and refuses everything else naming R42.1, with a where-clause and a per-field bound assertion so that the deriving crate's compiler rejects a reference, pointer, `bool`, or enum field (the `api-misuse` fixture's `plain_fields` and `plain_enum` members); the emitted `unsafe impl` is the one `unsafe` outside the Kernel_Unsafe_Module, admitted by the PR-20 scan under the crate policy `unsafe-derive` against the register's UJ-060. Receiver-side validation (R42.4): `ROLE => PART.TASK validate = PATH` (plain) or `validate = { LABEL = PATH, .. }` (Protocol), required by the Generator for every role receiving from a Partition of lower Criticality_Level and bound through `rsk::Validate<T>` (the Context field's third parameter, a generated `rsk_validate` implementor; the role API's `try_recv` calls the label's function); the function is Application code proven with the bodies; a rejected message is consumed, `recv` returns `Err(RecvError::Rejected)` (`NotReceived::Rejected` in the role API), and the library reports it through `SVC_VIOLATION` with the role's identity, which the Kernel checks against the executing Task and records as `EV_MESSAGE_REJECTED` against the sending Task, applying the sending Partition's fault response (`Kernel::fault_of`, Verus; END_JOB with no executing Job of that Partition escalates to the restart). The Kernel takes the report only from a role that validates the sending role's messages and after a delivery since the Endpoint's last re-initialization; any other report is API misuse of the reporting Task, with one exception since 2026-12-28: a report that finds no delivery latched and the reporting role's peer-state flag set is void (nothing is recorded, no response is applied). The Endpoint was then re-initialized while the role held a message it had not yet judged (a Partition with a role of the Endpoint was stopped or restarted, or a role reported a Protocol violation), and the role's next operation reports the change. Before, such a report was API misuse, so that a Partition that failed while a role of a higher one validated got that Partition its own fault response (R14.9; the audit of 2026-12-22, H6). The message rejected in that case is not recorded as a fault of the sending Partition: the event that re-initialized the Endpoint is what the Health_Monitor holds of that session (R42.4 says so since 2026-12-29, on the user's decision). Peer-state errors (R42.3): a Partition's stop or restart empties both channels of each of its Endpoints and marks the other Partition's role (`ArchState::peer_changed`, set on the DMA-stop path common to both responses); the marked role's next operation returns `ENDPOINT_PEER` once: `SendError::PeerChanged`, `RecvError::PeerChanged`, or in the role API `NotSent::PeerChanged(role)` and `NotReceived::PeerChanged(role)` carrying the role back in its initial state, so that both sides start over. The role modules compile under the App_Prover since this task (trusted word glue in `rsk::words`, loop invariants, a `const fn` initial state; only the `Drop` report outside), so the bodies' Protocol steps are proven (part0: 25 files). The QEMU configuration injects one invalid reply from `log` (feature `qemu-inject`): `control` rejects it, `part1` is stopped (its fault response, STOP_PARTITION since this task), and `control` sees the peer-state error once on each Endpoint; the response configuration declares the Endpoints and the rig requires the same after `part1`'s restart at 800 ms (the HIL Partition-restart case).
- **Implemented (task 21.5, 2026-11-07): the Analyzer's Endpoint terms and chains.** Δ_send and Δ_recv are Kernel_Timing_Parameters (the schema, the rig's entry-parameter table from entry kinds 16 and 17); each Endpoint role of a Task is two Critical_Section sites at the Kernel level in every blocking term (`terms::Site::endpoint`: the WCET in every case, no lock cost, R40.6) and its declared operations per Job (`ops = N` on the role, default 1) × max(Δ_send, Δ_recv) in O_i (R40.2). `chain NAME { PART.TASK -> PART.TASK [-> ..] } deadline = T;` declares an interaction chain (R41.4): the Generator checks each hop is an Endpoint's two roles and a later Sporadic_Task is released by it under `defer`; the Analyzer's bound is Δ_stamp (an interrupt-started chain) + the first WCRT + per later Task its period (periodic: sampling) or MIT (`defer`) + its WCRT, PASS within the deadline with every Task schedulable, UNBOUNDED otherwise; reported in JSON and text. Evidence: unit tests, a PBT against the SRP simulator's Job traces, the golden report; the measured parameters come with the next campaign (the plain measurement configuration declares the Endpoints). **Amended 2026-12-21 (R41.4):** the period or the MIT before a hop's receiving Task is taken ceil(k / r) times, k the messages that can wait in the hop's channel (the Protocol's bound, or the capacity of the plain form) and r the receiving role's operations per Job (`front_v::hop_waits`); a role with no operation per Job leaves the chain unbounded. **Amended 2026-12-29 (R41.4; the audit of 2026-12-22, H9):** that rule holds for a Periodic_Task, which is released whatever waits. A Sporadic_Task is released by a send only (a Job that leaves a message in the channel is not released again for it), so its MIT is taken once and only where one Job takes every message that can wait (k at most r); with k above r the chain is UNBOUNDED (`front_v::gap`, `Gap::LeftOver`). The rule of 2026-12-21 took the MIT ceil(k / r) times and so gave a bound where there is none.
- **Implemented (task 21.6, 2026-11-08): the communication deadlock-freedom proof (R41.3), in Verus.** `rsk-protocol::progress` models an Endpoint's roles as the automata of their projections over FIFO channels per ordered pair, states R41.3's waiting set (a non-empty set of roles each awaiting a message, all its operations receives and none enabled, whose awaited senders are in the set), and proves `theorem_r41_3`: no run of a product with a certificate reaches such a configuration, nor a channel over the capacity. The certificate is the untrusted explorer's visited set, checked by the verified `certify` (closed under every enabled operation, rooted at the initial configuration, each configuration decided by the greatest fixed point `has_deadlock`); `check_protocol` rejects a Protocol the check refuses, so every accepted Protocol carries the proof for its own interleavings, and the Generator's summary records the certified count (the demo's `PingPong`: 6 configurations). The check is the partial deadlock of R41.3, stronger than the explorer's own "no role can move". The assumptions are listed in the Verification_Plan (5.15): the roles follow their projections (the typestate API and the App_Prover; violations are reported, R41.2), the Kernel channel is the model's FIFO (Property 11), sends never wait (R40.5), a Job never suspends (PR-08, PR-09), Resources never wait (Property 6), re-initialization returns both roles to the initial configuration (R42.3), and two closed the same day by design: a rejected message (R42.4) re-initializes its Endpoint in the Kernel (`endpoint_reinit_one`: both channels emptied, both roles returned to the initial state through the peer-state error, whatever the sending Partition's fault response), and a Task may play roles of several Protocol-governed Endpoints under a declared gating (`ROLE => PART.TASK after = ENDPOINT`: the role's operations may wait for the Task's receives on that Endpoint) that the Generator checks acyclic and ranks, with `rsk-protocol::compose::theorem_system_r41_3` composing the per-Endpoint certificates into progress for the whole system (no stuck set of Tasks); the send and receive cores' channel steps (`channel_push`, `channel_pop`) carry the model's FIFO postconditions. The body half of the gating is an App_Prover obligation (`rsk::Gate`, opened only by the gating Endpoint's receive outcome, required open by every operation of a role declared `after`); `rsk-protocol::theory` proves the general theorem for two roles over the syntax (`theorem_two_role_progress`, with `accept_two_role` run by the checker and the bridge `theorem_two_role_automaton` into the composition); the multiparty merge case stays open. What remains assumed is that the bodies follow their projections (Verification_Plan 5.15). The crate opts into the verification job's Verus step (42 items); two proof mutations guard the certificate's root and the set's non-emptiness.
- **Implemented (task 21.7, 2026-11-08): multiparty Endpoints.** A Protocol-governed Endpoint binds two to four roles (`MAX_ROLES`); the Kernel holds one channel per ordered pair of roles (`from * MAX_ROLES + to` within the Endpoint's slots of `ArchState::fifos`; storage dense in the role count), the SVC argument names the operating role and its peer, a message's arrival releases the addressed role when it is that role's Release_Source, a rejection names the sending role so that its Partition takes the fault, and a Partition's stop or restart re-initializes every role of each of its Endpoints. The generated role modules address each operation to the projection's peer (`Endpoint::send_to`, `recv_from`; the two-role `send`/`recv` remain for the plain form, which stays two-role). The Endpoint image carries the role count and `MAX_ROLES` slots per array. R42.4 validates each received label against the level of the role that sends it. The Protocol_Checker was multiparty already (projection with the full merge, the exploration over every pair's channel); `rsk-protocol::theory` states the `n`-role acceptance conditions over the syntax (`acceptn`: `wfn` and projectability with `merge`) and the `n`-role semantics; the multiparty progress theorem is proven since 2026-11-09 (`rsk-protocol::multiparty::theorem_multiparty_progress`, Verus: a runtime global type with messages in transit, a coinductive relation between each role's local type and it, and induction on the depth of an awaiting member's pending node; Verification_Plan 5.15), so an Endpoint of three or four roles is covered by the theorem over the acceptance conditions of the syntax, with the verified acceptance (`acceptn_exec`) and flattening (`flatten_n`, `theorem_multiparty_automaton`) run by `check_protocol` for three or more roles since the same day, so that only the parser is plain Rust between the source text and the system theorem (section 13). R38.5 refuses an unused recursion (`rec X` never continued), the one form on which the theory's recursion rule and the checker's would differ. The same evening: the role modules are rendered from the verified state tables and transitions the checker returns (`Checked::tables`, `Checked::trans`, `Checked::labels`; A-P1), the parser's token grammar is verified (`rsk-protocol::parse_v`, the lexer plain Rust), both progress theorems gain the no-unexpected-reception companion, and the Kernel's send and receive cores speak of each channel's label sequence (the hardware model's `store`, `copy_in`/`copy_out`; A-P2's message half).

### Analyzer, Profile_Lint, Link_Checker, Config_Checker, WCET_Harness

- **Analyzer (Component D).** Implements R29 directly with `u64` cycle arithmetic. The fixed-point loop and its termination argument live inside `verus!` (R32.1). The UPPAAL_Exporter emits one task automaton per Task, a fixed-priority SRP scheduler automaton with Ceilings, release generators with jitter, and Kernel-overhead locations. It follows published UPPAAL schedulability frameworks [RN-24], and the query is `A[] not deadline_miss`.
- **Profile_Lint.** Stable Clippy configuration (`disallowed-methods`, `disallowed-types`, `disallowed-macros`) covers the deny-lists of PR-10, PR-11, and PR-22 (PR-35 is the Build_System's lock-file check). The structural rules are a source lint, `rsk-lint`, over the vendored `syn` parser (task 11.1, 2026-10-23): async in Task bodies (PR-09), loops without a Loop_Bound_Annotation or a constant-derivable count, and `verus!` loops without `decreases` (PR-16), explicit `core::` paths against the Core_Subset and its scopes (PR-21), `static mut` and interior-mutable statics outside the Kernel (PR-05), direct recursion (PR-17), `dyn` and function-pointer types in Partition code (PR-18), and every attribute, flag, or `[lints]` table that lowers a Profile_Lint lint (R3.4). A loop without an end (an empty `loop {}`, or the idle loop around `wait_for_interrupt` or `safe_state_idle`) is admitted without a bound where nothing is to return: in the Kernel's code wherever it stands, and in Application and generated code only in a function whose return type is `!`, a system crate's safe state. A function of an Application that is to return holds no such loop, whatever an annotation says of it, and names no function of the Application that returns `!`; the names are collected over every Application and generated file of the run and matched without types (2026-12-29; until then an empty loop was admitted anywhere in a Task body, against R35.1). The design first named Dylint for these; Dylint needs a nightly compiler and is not vendored (R58.1), and a source lint over the parsed syntax reaches the same rules without type information, which the rules do not need (method calls resolved by type are the Link_Checker's, R57.3). The Profile_Lint is a verification aid listed in the Trust_Base_Register (TQL-5); every rule with an LK category is backed by a binary-level check.
- **Loop bounds (R35).** Attributes on expressions are unstable, so bounds are stated per function on labelled loops: `#[rsk::bounds('scan = 16, 'retry = 3)] fn f() { 'scan: for .. {} }`. In instrumented builds, the attribute inserts iteration counters (R35.4). In every build, it exports the bounds with their source locations (R35.3).
- **Link_Checker.** Reads the ELF with the `object` crate. It decodes the Thumb-2 instructions that affect SP or control flow to build the call graph and per-function stack effects (PR-17, PR-18, R37). It scans instruction classes (PR-22, PR-31) and checks the Kernel crates' symbols against the template. Its call-graph results are differential-tested against `cargo-call-stack` on nightly builds.
- **Config_Checker.** A separate implementation (R26.1). It reads the Task_Model JSON and the ELF, recomputes the values of R26.2, and compares them with the `CONFIG` bytes extracted from the binary (R26.4).
- **WCET_Harness (Component E).** Budget accounting already measures every Job's execution cycles in Flight_Builds. The Kernel keeps a per-Task maximum, which the harness reads over probe-rs, so Task-entry measurement needs no extra instrumentation (R34.7). Measurement builds add CYCCNT reads around lock closures, Endpoint operations, and Kernel operations, with the read cost calibrated on the Target (R34.3). A second nRF52840-DK generates interrupt stimuli for MIT and storm scenarios (R19.3, R34.5). Until the harness exists, the HIL_Rig's release-timing and stress runs (tasks 7.3, 7.5) emit the Kernel_Timing_Parameter records they can measure from the Kernel's own release-timing record, J_rel and Δ_irq (task 19.3): `rsk-kernel-timing/1` records with the measured runs, maximum and margin (R33.1, R34.6), bound to the HIL build that produced them, which the Build_Manifest lists among its `hil_binaries` so that the Analyzer can tell a fresh record from a stale one (R33.4); the rig fails a run whose observed maximum exceeds the exported bound of `hil-rig.toml` (R13.4). The same record is the target agent of task 19.1: the Budget accounting's largest Job execution per Task and, at the lock and unlock SVCs, the largest Critical_Section execution per (Task, Resource), less the DWT read cost calibrated at instant 0 (R34.3), which the rig writes as `rsk-wcet/1` records per Task entry and Critical_Section site and compares against the trace pins for the highest-Priority Task. The HIL build's trace freeze takes the run's expected event kinds, an expected Task, and the Partitions whose events freeze whatever their kind (a restart names no Task), and freezes too at a Job completing above its Budget under a response that ends overrunning Jobs.

## Data Models

### Generated_Config

```rust
pub struct Config {
    pub profile: ProfileId,                       // Profile version and variant (R6.7)
    pub tasks: &'static [TaskCfg],
    pub resources: &'static [ResourceCfg],        // Ceiling, owner Partition, accessor set
    pub signals: &'static [SignalCfg],
    pub endpoints: &'static [EndpointCfg],        // capacity, payload size, roles, Ceiling = Kernel level
    pub partitions: &'static [PartitionCfg],      // level, MPU view (8 RBAR/RASR pairs), stack top, responses
    pub slots: &'static [SlotCfg],                // timed events by the R9.4 rule
    pub irq: &'static [IrqCfg],                   // line, intake or Kernel-owned, bound Task
    pub dma: &'static [DmaCfg],                   // pointer and length register offsets, permitted buffers, the Partition's pins (DD-08, R17.8)
    pub expected_target: TargetCfg,               // values checked at boot (R12.1)
    pub fp: FpCfg,                                // FPDSCR settings (R11.8)
    pub safe_state: SafeStateCfg,
    pub operating_duration: u64,                  // ticks (R9.9)
    pub checksum: u32,                            // CRC-32 over the tables above (R12.3)
}

pub struct TaskCfg {
    pub entry: fn(),                 // Job wrapper generated in the Partition crate
    pub vector: u8, pub priority: u8, pub partition: u8,
    pub kind: Kind,                  // Periodic { offset, period } | Sporadic { mit, policy, source }
    pub deadline: u64, pub budget_cycles: u32, pub fpu: bool,
    pub resources: &'static [u16],   // declared accessors (R8.7, checked again in SVC lock)
}
```

`CONFIG` is constant data in Kernel flash. Nothing writes it after link time (R24.6).

### Task_Model (excerpt)

```json
{
  "schema": "rsk-task-model/1",
  "profile": {"version": "0.2", "variant": "Ravenscar"},
  "generator": "0.1.0", "kernel": "0.1.0", "target": "nrf52840", "core_revision": "r0p1",
  "clock": {"cpu_hz": 64000000, "tick_hz": 16000000},
  "config_checksum": "0x5c1f3a90",
  "kernel_levels": [0],
  "partitions": [{"id": "nav", "level": "A", "fault": "RESTART_PARTITION", "overrun": "RECORD_AND_CONTINUE",
                  "deadline_miss": "RECORD_ONLY", "mit_threshold": 10,
                  "regions": {"code": 65536, "ram": 16384, "stack": 4096}}],
  "tasks": [{"id": "nav.control", "core": 0, "partition": "nav", "priority": 5, "vector": 21,
             "kind": "periodic", "offset_ticks": 0, "period_ticks": 160000, "deadline_ticks": 160000,
             "budget_cycles": 7680, "fpu": true, "resources": ["nav.state"],
             "cs_sites": ["nav.control#cs0"], "endpoint_roles": ["telemetry.nav"]}],
  "resources": [{"id": "nav.state", "core": 0, "partition": "nav", "ceiling": 6, "derived": ["ceiling"]}],
  "endpoints": [{"id": "telemetry", "cores": [0, 0], "capacity": 4, "k": 2, "ceiling": "kernel",
                 "payload_bytes": 32}],
  "slots": {"count": 9, "derived": true}
}
```

Every derived value carries `"derived"` markers (R23.5). Times are integers with their units in the field name (R25.4). Keys are emitted in canonical order.

### WCET_Record (excerpt)

```json
{"schema": "rsk-wcet/1", "item": "nav.control#cs0", "wcet_cycles": 912, "method": "measured",
 "tool": "rsk-wcet 0.1.0", "binary_hash": "sha256:…", "target": "nrf52840/r0p1",
 "clock_hz": 64000000, "icache": "off",
 "measured": {"runs": 10000, "max_observed": 760, "margin": 0.2, "coverage_branch": 0.97,
              "scenarios": ["dma-max", "fp-active", "preempt-max"]}}
```

### Kernel_Timing_Parameters added by this design (R13.6)

| Symbol | Bound on |
|---|---|
| Δ_svc | SVC entry plus exit with no service work; part of every SVC-based operation |
| Δ_dma_write | One Kernel-mediated register write to an EasyDMA-capable peripheral, including validation (DD-08) |
| Δ_view | Loading one Partition's MPU view (8 regions); included in Δ_dispatch and Δ_complete, and exported separately for review |
| Δ_entry | The cycles a Kernel entry charges the Job it interrupts: from the exception entry to the handler's first charge point and from its last charge point to the exception return (the stubs' pushes and pops; in a HIL build the trace instrumentation too). Measured by the cycle-attribution test (Verification_Plan 11.11, 2026-11-04) as the preempted Task's excess per interrupting entry; the Analyzer charges it per Job instance (R29.4) |

### Health_Monitor event log entry

`{ seq: u32, instant: u64, kind: EventKind, task: Option<TaskId>, partition: Option<PartitionId>, prs: PrSet, detail: u32 }`, where `prs` is a bit set of PR identifiers (R14.6). The log is a fixed-capacity ring with a saturating overflow counter (R14.7), kept in Kernel RAM. The HIL_Rig reads it over probe-rs.

## Ceiling-Protocol State Machine

The Kernel_Proofs establish this state machine for each Job (R44.1). System_Ceiling equals BASEPRI and is mirrored in `KernelState.ceiling`.

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Deferred: sporadic event less than one MIT after the last due instant (deferral policy)
    Deferred --> Pending: deferral slot fires
    Idle --> Pending: Release becomes due
    Pending --> Running: eligible (priority above System_Ceiling and above every Job in progress)
    Running --> Preempted: an eligible Job of higher Priority starts
    Preempted --> Running: preempting Job ends; LIFO resume
    Running --> InCS: lock(r), System_Ceiling = max(System_Ceiling, Ceiling(r))
    InCS --> InCS: nested lock(r2) or matching unlock (LIFO)
    InCS --> Running: outermost unlock; System_Ceiling restored
    InCS --> PreemptedInCS: Job with priority above System_Ceiling starts
    PreemptedInCS --> InCS: preempting Job ends
    Running --> Idle: Task body returns (job-end SVC)
    Running --> Idle: Health_Monitor ends Job (END_JOB, restart, stop)
    InCS --> Idle: Health_Monitor ends Job; locks released; System_Ceiling = max over remaining holders (R8.9)
    Pending --> Pending: further due Release discarded, MIT_Violation (R9.8, R10.3)
```

Transitions not shown are impossible by construction. A Job never waits in `InCS` (PR-08). No Job starts while its Priority is at or below the System_Ceiling (R7.1). An `unlock` that does not match the top of the lock stack cannot be expressed, because the API is closure-scoped (R8.6). The invariant `inv` that the proofs carry includes:

1. The Jobs in progress, ordered by start, have strictly increasing Priority, and each one's Priority exceeded the System_Ceiling when it started.
2. `ceiling` equals the maximum of the Ceilings in the lock stack, or the idle level when the stack is empty.
3. No Resource appears twice in the lock stack, so mutual exclusion holds (R8.3). Every lock entry finds its Resource free.
4. Each Task has at most one Job that is pending, deferred, or in progress (PR-12).
5. Every armed slot instant is at or after the instant at which it was armed, and every nominal release instant equals O + k·T (R9.3).

Bounded blocking (R8.4) and deadlock freedom (R8.5) follow from invariants 1–3, as in the SRP proof [RN-03]. The Kernel_Proofs prove this for the Kernel model rather than citing it.

## Correctness Properties

Each property names the evidence that establishes it. "Proof" means Verus, which covers every reachable state, or Kani, which covers every input within its stated bounds. "PBT" means a proptest property-based test, which is testing evidence (R43.4).

### Property 1: SRP start condition
*For any* reachable Kernel state, a released Job starts only when its Priority is strictly greater than the System_Ceiling and than the Priority of every Job in progress. When one or more Jobs are eligible, the highest-priority one starts, with ties broken by the order of DD-03.
**Validates: Requirements 7.1, 7.2, 7.3, 20.3** · Evidence: Verus over the Hardware_Model; host Loom model (R47.2); HIL dispatch-order test

### Property 2: LIFO resumption and context preservation
*For any* Job that ends, either the eligible Job selected by Property 1 starts or the most recently preempted Job resumes. The resumed Job gets back its registers (R4–R11 and S0–S31 where FP is active), CONTROL, PSP, MPU view, and System_Ceiling exactly as they were at preemption.
**Validates: Requirements 7.5, 11.1** · Evidence: Verus (logic and per-level record); Kani on the stub save and restore paths; HIL register-pattern test

### Property 3: Ceiling raise, restore, and LIFO nesting
*For any* sequence of lock and unlock calls that a Task body can express, the System_Ceiling after each lock equals the maximum of its previous value and Ceiling(r), and after each unlock equals its value before the matching lock.
**Validates: Requirements 8.1, 8.2, 8.6** · Evidence: Verus; trybuild cases showing that non-LIFO or escaping uses do not compile

### Property 4: Mutual exclusion without waiting
*For any* reachable state, no Resource is held by two Jobs, and every lock entry finds its Resource free.
**Validates: Requirements 8.3, 8.5** · Evidence: Verus

### Property 5: Single-section blocking bound
*For any* Job, the time it spends released but not eligible only because of the System_Ceiling is at most one interval per Release, no longer than one Critical_Section (with its nested sections) of one lower-priority Job on a Resource whose Ceiling is at least the Job's Priority.
**Validates: Requirements 8.4, 29.2** · Evidence: Verus over the Kernel model; PBT against the SRP simulator (R32.5)

### Property 6: Forced end releases Resources
*For any* Health_Monitor action that ends a Job holding Resources, every lock that Job held is released. The System_Ceiling becomes the maximum Ceiling over the remaining holders, and each released Resource is reported.
**Validates: Requirements 8.9, 14.5** · Evidence: Verus; HIL fault injection (R14.11)

### Property 7: Drift-free periodic release
*For any* Periodic_Task and every k up to the declared operating duration, the nominal instant of Job k equals O + k·T, computed without overflow, whatever happens to earlier Jobs.
**Validates: Requirements 9.1, 9.3, 9.5, 44.8** · Evidence: Verus; HIL release-timing run (R9.10)

### Property 8: One pending Release and MIT spacing
*For any* event sequence, each Task has at most one pending or deferred Release. No two accepted Releases of a Sporadic_Task become due less than one MIT apart. Each event discarded under R9.8 or R10.3 leaves the existing Release unchanged and records one MIT_Violation against the source's Partition.
**Validates: Requirements 9.7, 9.8, 10.1, 10.2, 10.3, 10.7** · Evidence: Verus; Kani cross-check harness on `intake` and `raise`. One pending or deferred Release per Task holds by representation (one release state per Task). The state parts are proven: the Kernel invariant fixes a deferred Release's due instant at one MIT after the previous accepted one; `intake` states each outcome of R10.1 to R10.3, `periodic_release` R9.8, and every entry point keeps the previous accepted due instant of a Sporadic_Task or moves it at least one MIT later. A discarded event leaves the existing Release unchanged and adds one MIT_Violation to the source Partition's count only while the count stays within the threshold; past it the Partition's fault response applies (R10.4), which can end the Release. The statement over a whole event sequence follows by induction from the per-entry-point facts, without a trace model. The Kani cross-check harness on `intake` (`intake_outcomes_match_r10`, 2026-10-22) runs three events under both MIT policies against R10.1 to R10.3 and R10.7; `raise` is not implemented.

### Property 9: Interrupt-source time bound
*For any* event rate on an interrupt source, the Kernel time spent on that source in any interval of length t is at most ⌈t / MIT⌉ · Δ_irq.
**Validates: Requirements 19.1, 19.2** · Evidence: Verus over the intake masking logic; HIL storm test (R19.3)

### Property 10: Overrun detection whatever the ceiling
*For any* Job whose consumed cycles exceed its Budget, the Overrun is reported within Δ_detect, counted while the Job is the executing Job (a Job preempted at its Budget instant is reported within Δ_detect of its resumption, R18.2), even while the System_Ceiling is at its maximum. Time spent in other Jobs and in Kernel work for other Tasks is never charged to the Job.
**Validates: Requirements 18.1, 18.2, 44.3** · Evidence: Verus over the Budget logic and the level map of DD-02; HIL fault injection (R18.8)

### Property 11: Timed-event slots and Endpoint buffers refine their models
*For any* operation sequence, the slot table behaves as a map from slot to armed instant, with `next()` returning the minimum. Each Endpoint buffer behaves as a FIFO of capacity N: nothing is lost, duplicated, or reordered.
**Validates: Requirements 9.4, 39.4, 44.2** · Evidence: Verus

### Property 12: Partition views are disjoint
*For any* layout that the Generator accepts, the MPU view of each Partition grants no access to memory or peripherals owned by another Partition or by the Kernel. Every region satisfies the Armv7-M size and alignment rules, and each stack region's overflow lands outside every granted region.
**Validates: Requirements 16.5, 16.6, 20.4, 44.4** · Evidence: Verus on the view-computation function, and over the Hardware_Model on the MPU's own region decision for any layout that passes the boot validation (`lemma_hw_partition_isolation`, `lemma_hw_write_isolation`); the Kernel-owned peripherals and the PPB are not intervals of the layout, so that part rests on the Generator (PR-29) and the Config_Checker; Config_Checker on every Flight_Build; HIL access matrix (R16.8)

### Property 13: Generator determinism and order independence
*For any* App_Declaration and any permutation of its item order, the Generator computes the same Ceilings, capacities, and MPU layout, and emits byte-identical Generated_Config and Task_Model on repeated runs.
**Validates: Requirements 23.2, 23.6, 24.4, 59.1** · Evidence: PBT over generated declarations

### Property 14: Conversions never make the analysis optimistic
*For any* declared time value, the converted Budget is at least the declared value, and the converted period, MIT, and deadline are at most the declared values. The Kernel and the Analyzer use the same converted values.
**Validates: Requirements 21.2, 29.8** · Evidence: PBT

### Property 15: Model round trips
*For any* valid Task_Model, WCET_Record set, or UPPAAL export, printing and then parsing gives back an equal value. This holds for the Analyzer's parser and separately for the Config_Checker's own parser.
**Validates: Requirements 25.5, 31.8, 33.2** · Evidence: PBT

### Property 16: RTA computes the least fixed point
*For any* Task_Model and timing inputs, the Analyzer terminates. It returns the least fixed point of the R29.1 recurrence, a not-schedulable verdict once the iterate exceeds D_i, or an overflow error. The terms of the recurrence are the requirement's: B_i, O_i, E_j, and L_j as R29.2 to R29.4 state them from the Task_Model's Priorities, Ceilings, Budgets, Overrun_Responses, and Critical_Section WCETs, the ticks rounded as R29.8 states, the term list every Task of hep(i) by its Jobs and every lower-Priority Sporadic_Task by the intake of its Release_Source (R19.2), and an overflow of any term reported rather than saturated (since 2026-11-06, `rsk-analyzer::terms`).
**Validates: Requirements 19.2, 29.1, 29.2, 29.3, 29.4, 29.6, 29.7, 29.8, 32.1** · Evidence: Verus

### Property 17: RTA monotonicity and locality
*For any* Task_Model, increasing a Budget, WCET, blocking term, jitter, or Kernel_Timing_Parameter, or decreasing a period or MIT, never decreases a WCRT. Changing a lower-priority Task that shares no relevant Resource changes Task i's WCRT by at most its Kernel overhead terms.
**Validates: Requirements 32.2, 32.3** · Evidence: PBT

### Property 18: RTA is sound against execution
*For any* generated Task_Model reported PASS, no simulated SRP execution exceeds a computed WCRT. This includes simulated Overruns by Tasks of stop-on-overrun Partitions.
**Validates: Requirements 18.7, 29.5, 32.5** · Evidence: PBT with the discrete-event simulator; UPPAAL corpus (R32.6); Lean (proven 2026-11-15, Verification_Plan 7.3, `property18_kernel`: for every Task `analyse_all` reports schedulable, every Job executes its last unit within the reported R_i in every run of the Kernel's own functions as Aeneas extracts them (`Kernel::dispatch` of the Task `Sched::select` returns, `job_return`, `svc_lock`, `svc_unlock`, `periodic_release`, `deferred_release`, `deadline_miss`, `intake_release`, `apply_response`, and `budget_event` where another timer entry serves it), with each Kernel section at the transition where the Kernel executes it; four kinds of transition are still modelled by hand and the run's conditions are listed there. The finding of 2026-11-15, that the Kernel took a Budget event's own timer entry ahead of a pending dispatch, which the run excluded and `B_i` did not cover in every case, is closed by a Kernel change of the same day: the entry that pends a dispatch disarms the executing Job's Budget event and cancels a compare pended for it (`Kernel::settle`, `entry::apply_core`; Verus invariant `dispatch_guard` at the end of every entry; the run's condition is now derived from the extracted `settle`). No Analyzer term changed)

### Property 19: The Config_Checker detects every altered value
*For any* value class of R26.2 and any single alteration of that value in the binary or the Task_Model, the Config_Checker reports the altered item.
**Validates: Requirements 26.2, 26.3, 26.7** · Evidence: PBT-style mutation suite

### Property 20: Protocol projection and buffer bound
*For any* global Protocol that the Protocol_Checker accepts, the generated typestate API permits exactly the actions of each projection. Under every interleaving that the Protocols allow, no directed channel holds more than k messages.
**Validates: Requirements 38.3, 38.4, 41.1** · Evidence: PBT against a reference projection and the global type's own semantics

### Property 21: Kernel absence of runtime errors
*For any* Kernel entry with inputs that satisfy its precondition, Kernel code does not overflow, index out of bounds, or panic. Every `unsafe` operation in the Kernel_Unsafe_Module respects its documented precondition.
**Validates: Requirements 44.1, 45.1, 45.2** · Evidence: Verus (logic); Kani (unsafe_module, HAL glue)

## Error Handling

Errors are caught at the earliest stage that can see them. Every diagnostic or event names the PR identifiers or requirements concerned (R3).

| Stage | Detector | Examples | Outcome |
|---|---|---|---|
| Compile time | Type system, Generator, Profile_Lint | Lock on an undeclared Resource, re-entry, async Task body, eighth Task Priority, unbounded loop, relative delay | Build fails, with a span and PR identifier (R3.1, R3.2) |
| Link time | Link_Checker | Recursion, unresolved indirect call, allocator symbol, floating-point instruction in FPU-free code, stack region too small | Build fails (R3.3, R37.2) |
| Configuration | Config_Checker | Ceiling, capacity, or MPU view in the binary differs from the recomputed value | Build fails (R26.3) |
| Boot | Kernel (R12) | Core revision, MPU region count, priority bits, cache, clocks, FPU, or checksum mismatch | System safe state; identifier of the failed check retained for the HIL_Rig (R12.2) |
| Run time | Kernel and Health_Monitor | Faults, panics, Overruns, deadline misses, MIT_Violations, protocol violations, rejected DMA requests | Declared response (below); event logged (R14.6) |
| Analysis | Analyzer | Missing or stale WCET_Record, Budget below WCET, multi-core model, overflow | FAIL, rejected input, or internal error, each with its own exit status (R30.4) |

### Closed response sets (DD-10, R14.5)

| Response | Effect on the Partition | Usable as | Constraint |
|---|---|---|---|
| END_JOB | Ends the current Job (R8.9); the Task's next Release follows the normal schedule (for a Sporadic_Task the MIT window ends as at a Job's return, DD-06 step 4; since 2026-11-13, audit finding 7: until then an interrupt source stayed masked). The response is for the offending Task: the executing Job of a fault or an Overrun, and for an MIT_Violation past the threshold the Task whose periodic Release or interrupt source it was, or the executing sender of a signal raise or an Endpoint send (since the same date, audit finding 11: until then the released Task was taken, which is not the executing one on those two paths, and the response fell through to RESTART_PARTITION). If the Job held a Resource, the response escalates to RESTART_PARTITION, so no Job ever observes a half-updated Resource (R18.4). | fault, Overrun | none |
| RESTART_PARTITION | Ends every Job of the Partition and stops its EasyDMA transfers (R17.6). Disables its peripherals' interrupts, re-initializes its RAM image (every Partition static is zero-initialized by construction and lives in the Partition's `.bss` range of the linker's table, which `Action::ReinitPartition` zeroes; task 7.5 found the request acknowledged and nothing done, so that a restarted Partition kept its state and its `pulse` source never restarted), and resets its Endpoint roles, whose peers see a peer-state error (R42.3). Re-runs the Partition Init (not built: the demo's Partitions initialize in their first Jobs). Releases resume at each Task's next nominal instant. MIT history is kept (R14.5). | fault, Overrun, deadline miss | Bound recorded in Generated_Config (R14.10) |
| STOP_PARTITION | Like RESTART_PARTITION up to the re-initialization, its Endpoint roles reset and their peers told (R42.3); then suppresses every Release of the Partition until reset. | fault, Overrun, deadline miss | none |
| SAFE_STATE | Applies the declared system safe state and stops all Releases. | fault, Overrun, deadline miss | Always used for Kernel faults (R14.4) |
| RECORD_ONLY | Logs the event; the Job continues. | deadline miss only | none |
| RECORD_AND_CONTINUE | Logs the Overrun once per Job and lets the Job complete (its Budget compare is re-armed with no remainder at every resume; the record is not repeated, task 7.5). | Overrun only | Only for Partitions at the highest Criticality_Level (R18.5, R18.6) |

**Fault attribution (R14.3).** A MemManage fault, a UsageFault, or a precise BusFault raised while a Job runs is attributed to that Job's Partition. DD-12 makes BusFaults precise: ACTLR.DISDEFWBUF = 1 covers Kernel accesses, which use the default memory map, and peripheral windows use the Strongly-ordered memory type. Arm documents that DISDEFWBUF makes every BusFault precise at a performance cost ([Arm Developer](https://developer.arm.com/docs/dui0553/a/cortex-m4-peripherals/system-control-block/auxiliary-control-register)). The following are attributed to the Kernel and lead to the system safe state:

- any fault taken at level 0 or with PRIMASK held;
- any fault during exception entry or return from a Kernel stub;
- any HardFault.

A stacking fault while entering an exception from a Job is an overflow of that Partition's stack, and is attributed to the Partition (R11.5, R16.5). Where the entry that could not stack is a fault's own, the Job has raised two faults at once and the processor enters one handler and leaves the other fault pending; an entry that ends a Job therefore discards every fault left pending and the fault status with it, so that the Job's second fault is not taken on the context that runs next (R14.3, R16.4; since 2026-12-28 for all three faults, before that for a stacking fault whose status was still set). An SVC entry whose frame's return address does not follow an SVC instruction is the late-arriving SVC of a Job that the Kernel exception served first killed and unwound (the pending SVC tail-chains onto the resumed context); it is ignored, not a fault (`SVC_STALE`; found by the fault-injection suite, task 7.5, as a panic that ended a run).

**Watchdog.** The nRF52840 WDT is Kernel-owned: `boot_core` starts it (reload: four housekeeping periods in 32.768 kHz ticks, `watchdog_reload`) before the time base (which the start's shell, `start_shell`, starts as its last step before `start_core` enables Releases, since 2026-12-30; until then `boot_core` started it right after the watchdog, and the rest of the boot lay between instant 0 and the enabling, audit of 2026-12-22, M6), and every run of the time-base handler feeds it as its last action, so the handler runs at least once per housekeeping period or the Target resets. The boot sequence reads RESETREAS, logs a watchdog reset (`EV_WATCHDOG_RESET`), clears the reason, and enters the system safe state (boot-check bit 7, ORQ-31). A declaration-level override ("run again after a watchdog reset") is not offered; the design's "unless the declaration says otherwise" is dropped in favour of the safe state always.

**The safe state's loop (2026-11-13, the audit's contested finding B).** The safe state is entered from a Kernel-level handler on every run-time path, and stays there. Its loop feeds the watchdog and then busy-waits a fixed interval by the cycle counter, bounded by a poll count (`hw::safe_state_wait`; 2^21 cycles, far inside the half-second reload). It does not sleep: no configurable exception outranks the Kernel level, so a `wfi` there is never woken, and with the loop as first built the watchdog reset the Target half a second after every run-time safe state.

**Init.** Each Partition's Init runs unprivileged under that Partition's MPU view, one Partition after another, before instant 0 (PR-34). Init has its own Budget. An Init fault applies the Partition's fault response. For that response, RESTART_PARTITION means at most the declared number of Init retries, and STOP_PARTITION afterwards.

## Testing Strategy

This section is the design of the Verification_Plan (Component G); the plan itself, with the current status of each property, is `docs/verification_plan.md`. Proofs are preferred wherever a tool applies, and tests are labelled as evidence, not guarantees (R43.4).

### What the type system gives, and what it does not

Safe Rust plus `Send`/`Sync` gives data-race freedom for code outside the Kernel_Unsafe_Module, provided the `unsafe` code is sound and the compiler is correct (ASM-14). In rsk, the type system also enforces the following:

- Resource access only by declared Tasks (R8.7);
- closure-scoped LIFO locking with no escaping references (R8.6);
- no re-entry (R8.10);
- synchronous Task bodies (PR-09);
- Endpoint protocol states within a Job (R38.4).

It does not give deadlock freedom, bounded blocking, timing, schedulability, panic freedom, stack bounds, freedom from leaks, or protocol completion across Jobs (R43.3). Each of those is assigned below.

### Property allocation (R43)

| Guarantee | Established by | Kind | Phase |
|---|---|---|---|
| SRP start, LIFO, ceiling discipline, mutual exclusion, bounded blocking, deadlock freedom (Properties 1–6) | Verus over the Hardware_Model; Kani cross-checks | Proof | P1 |
| Release timing, MIT, Budget detection, interrupt bound (Properties 7–10) | Verus; HIL timing and fault-injection runs | Proof + test | P1, P3 |
| Kernel queues and Endpoint buffers (Property 11) | Verus | Proof | P1, P4 |
| Spatial isolation (Property 12, R16, R17) | Verus (view computation and the Hardware_Model MPU decision); Config_Checker; HIL access matrix | Proof + check + test | P1, P2 |
| Absence of runtime errors and UB in the Kernel (Property 21) | Verus (logic); Kani (Kernel_Unsafe_Module) | Proof (Kani within bounds) | P1 |
| Configuration consistency (Properties 13, 19) | Config_Checker; PBT | Check + test | P2 |
| Schedulability (Properties 16–18) | Analyzer (core proved); simulator PBT; UPPAAL cross-check | Proof + test | P2 |
| WCET | WCET_Harness (P3), Static_WCET_Analyzer (P5) | Measurement, later static bound | P3, P5 |
| Stack bounds | Link_Checker; MPU overflow detection as a backstop | Static analysis | P2 |
| Protocol compliance and progress (Property 20, R41.3) | Type system; Protocol_Checker; the R41.3 proof mechanized in Verus (`rsk-protocol::progress`, task 21.6: a certificate over the explorer's visited set, checked per Protocol) | Proof + test | P4 |
| Application absence of runtime errors (R46) | Creusot | Proof | P2 onward |
| Host-side concurrency | Loom, Shuttle | Test | P2 |

### Kernel proofs (Verus, R44)

- **Scope.** The `logic` module and the `hw_model` specs are written in `verus!`. The only `external_body` functions are the register-access functions of `unsafe_module`, each listed in the Trust_Base_Register with its specification (R44.5, R50.2).
- **Hardware_Model scope (R49.1).** It covers exception entry and return in Thread and Handler modes, including NONBASETHRDENA returns, tail-chaining, and late arrival. It covers NVIC arbitration by group priority and exception number, BASEPRI and BASEPRI_MAX, and PRIMASK. It also covers privilege, MPU matching with subregions and the background region, eager FP stacking, the TIMER compare semantics including the near-counter case (ASM-19), and DWT CYCCNT.
- **Panic freedom under abort (ORQ-07).** Verified code proves every arithmetic operation and index in range. Kernel code calls no panicking `core` function; the Link_Checker confirms that no panic path is reachable from Kernel entry points. `assume_specification` entries for `core` items are listed and limited to the Core_Subset.
- **Toolchain.** Proofs run with the Verus release's pinned rustc and Z3 (R44.6). The experimental Lean 4 back end is followed as a route to independent proof checking (ORQ-06) [RN-15].

### Kani harnesses (R45)

- One harness per justification identifier of an `unsafe` block or `unsafe fn` for which a harness is feasible, covering pointer validity, alignment, and bounds. Every other identifier, including those of `unsafe impl`s, links to a Verus proof or lemma or a harness where one is feasible, and otherwise to a recorded review that states why (R6.4, R45.1).
- Harnesses that call an `unsafe fn` live in `unsafe_module` under `#[cfg(kani)]`, the only place where R6.3 permits `unsafe` code. No Flight_Build compiles them, so neither the R6.4 annotation rule nor the PAR-01 line count applies to them.
- One cross-check harness per Kernel operation. It runs the executable function on bounded nondeterministic states and asserts the Verus postcondition (R45.3).
- Stubs replace each assembly sequence and MMIO access. Each stub mirrors a Hardware_Model step, and each is validated by an HIL differential test (R45.4).
- Bounds cover the Profile_Conformance_Suite Application's sizes. The proposed bounds are tasks ≤ 16, Resources ≤ 16, slots ≤ 48, and lock depth ≤ 8, to be confirmed in P1. Residual risk beyond those sizes is recorded (R45.8).
- Kani, its stubs, and its verification-job step are set up before the first Kernel_Unsafe_Module code exists. Each change that adds a justification identifier also adds the linked harness, proof, lemma, or review, so the R6.4 gate passes after every change.

### Application prover: Creusot (R46, ORQ-10)

**How a Partition reaches the prover (task 17.1, 2026-10-23).** Creusot rejects `static` items, and every Partition crate holds the cells the Generator emits (Resources, per-Task state). Two decisions make the Task bodies provable without changing what the Flight_Build runs:

- The Generator emits the cells (`rsk_resources`, `rsk_state`) and the Job wrappers (`rsk_jobs`) under `#[cfg(not(creusot))]`; the Context types stay. Under the App_Prover's compiler, which sets `cfg(creusot)`, a Task body takes its Context by value and never sees a static.
- The `rsk` API carries contracts behind the `creusot` feature, with `trusted` bodies, over two logical models (`rsk::spec`). A `PerTask<T>` is viewed as its current value (`View<ViewTy = T>`): `get` returns it, `set` replaces it, and `with` runs the closure once on exactly that value and leaves exactly the closure's final value, so a body can state what a Job does to its state. A `Shared<T>` is viewed as the Resource's invariant, a predicate on `T` (`View<ViewTy = Mapping<T, bool>>`): `lock` requires the closure to accept every value satisfying the predicate and, from such a value, to leave one satisfying it (the R46.4 obligation at every Critical_Section exit), and guarantees that the value it ran on and the value it left both satisfy it; no stronger model is sound, because other Tasks change a Resource between Critical_Sections. `Signal::raise`, `now`, `spin`, `dma_request`, `dma_write`, `debug`, and `mmio` are trusted without a value specification. The Kernel's guarantees enter the proof as these contracts (TBR-08), the same shape as the Verus trust boundary at `Cm4Hw`.
- The Resource invariant is declared with the Resource, `resource in_cs: u32 = 0 invariant |v: u32| v@ <= 1;` (Pearlite over the value; absent, `true`). The Generator emits for each Partition, under `cfg(creusot)` only, a module `rsk_spec` with one open logic function per Resource (`in_cs_inv`), a program function asserting the invariant of the initial value (`in_cs_init_ok`, the "after initialization" half of R46.4), and one precondition per Task (`control_pre(&cx)`: each Resource of its Context is viewed as its declared invariant), which the Task body states with `#[cfg_attr(creusot, rsk::creusot_std::macros::requires(rsk_spec::control_pre(&cx)))]`. Because an unspecified closure has the postcondition `true`, a Critical_Section whose effect matters to the invariant carries its own `ensures` on the closure (a `let` under `cfg(creusot)`, with the plain closure under `cfg(not(creusot))`). Functional properties are stated in the body as `snapshot!` and `proof_assert!` ghost statements under `cfg(creusot)`. A Resource of the Partition's own type (`resource stats: crate::Stats = crate::Stats::new() invariant |s: crate::Stats| s.ok@ <= s.total@;` in the demo) works the same way; its constructor carries the postcondition the initial-value check needs, and it must not derive `PartialEq` (Creusot would want a `DeepModel`). The Build_Manifest records the App_Prover's versions and pinned commit under `toolchain.creusot`, and the job refuses an installation other than the pinned one (R46.2).

The proof workspace `proofs/creusot` (excluded from the Flight_Build workspace, its own lock file over the same vendored sources) compiles each Partition crate's real source file under Creusot with `rsk`'s `creusot` feature; `cargo creusot -- --offline` there is the job's App_Prover step (`proof-app-creusot`). Per-Task state exists for the same reason (PR-25, PR-05): the demo's counters were interior-mutable statics in Partition code, which PR-05 forbids, and are now declared `state task.name: T = init;`, emitted by the Generator and reached through a `PerTask` Context field; the Profile_Lint flags a hand-written `ResourceCell` static in Application code.

What the first proofs required of the bodies, and keep requiring of any Partition: counters saturate rather than overflow, casts are made lossless before `as`, byte-string literals (`b"A"`) give way to byte arrays, array slices are unsizing coercions rather than `Index<RangeFull>`, and every loop carries a `cfg_attr(creusot, ...invariant(count <= bound))` and, since 2026-11-06, a `variant(bound - count)` whose `bound` is the loop's Loop_Bound_Annotation, which the Profile_Lint checks against the annotation (R35.2). Floating-point bodies are `trusted` until Creusot's float support matures (RN-10). Since 2026-11-06 the proof workspace carries one member per HIL configuration (the declaration variant and the Partition features the rig builds), proven one at a time by name, so the feature-gated bodies of the injections, probes, and access matrix are proven as the rig runs them; the constructs the prover cannot express are listed with their substitute evidence in the Verification_Plan's R46.5 record (section 7).

Creusot is the recommended App_Prover:

- It is actively maintained (v0.13.0, July 2026), and it handles the constructs Task bodies actually use: mutable borrows through prophecies, loops with invariants, closures (the `lock` API), and traits [RN-20].
- Its Why3 back end supports several SMT solvers. That makes cross-solver confirmation possible, which helps a DO-333 soundness argument.

Prusti was set aside because its latest release dates from February 2024 and pins a 2023 nightly [RN-19]. Aeneas has the strongest foundations (Lean or HOL4), but it covers a safe subset with limited loop and closure support [RN-21]. Aeneas remains an option for small pure computations, such as control laws, that need a Lean-level proof: evaluated on one fixed-point PI step on 2026-10-26 (task 17.3; Verification_Plan 7.1), translated and proven in Lean, with the findings there. The `rsk` API ships Creusot contracts for `lock`, `raise`, `send`, and `receive`. Resource invariants are declared with the Resource in the App_Declaration and proven at initialization and at every Critical_Section exit (R46.4), as described above.

### Interleaving tests (R47)

The Kernel `logic` module is compiled for the host and driven by a Loom model (`crates/rsk-loom`, task 17.2, 2026-10-24). In that model the asynchronous sources are threads (the time base delivering compare matches, a Release_Source delivering intakes) beside Thread mode running the executing Job's program, each Kernel entry atomic as on the Target (A2, A10); after every entry the model pends the selected Task's vector and takes it under the Hardware_Model's rule (HW-05 under `basepri_for`), as `apply_core` and the NVIC do. Every explored execution is checked against the Verus postconditions restated in Rust (R47.2; Verification_Plan 6.4). Loom runs exhaustively over two sources at a time and under a preemption bound over three; Shuttle covers the larger configuration whose Loom space exceeds the time limit. Results count as testing evidence only [RN-37].

### Profile_Conformance_Suite and HIL_Rig

- **Rejected programs (R3.6).** One case per active restriction and category in `docs/conformance_suite.toml` (task 14.1, 2026-10-23): App_Declaration mutations run through the Generator for MC, `cargo check` compile-fail crates for TS (trybuild is not vendored, R58.1), Profile_Lint fixtures for LN, Build_System fixtures and byte-level mutations of the demo Flight_Build for LK. A case the suite cannot provide names its reason; most are TS rules enforced by the absence of an API.
- **Accepted programs (R3.7).** One accepted Application per Profile_Variant. It uses every construct: three Partitions at levels A, B, and C, periodic and sporadic Tasks of every source kind, an FPU-using Task, an EasyDMA peripheral, and a cross-partition Endpoint. As of 2026-10-23 the P1 demo stands in for Ravenscar: three Partitions at levels A, B, and C, every Release_Source kind, a Resource, a peripheral window, the FPU-using `filter` Task, and the EasyDMA `sampler` Task on the QEMU stand-in channel (the mps2-an386 has no DMA engine, so GPIO0's registers stand for a channel in the Target table); the Endpoint and the Init_Arena remain (GAP-13). Jorvik is declared not implemented.
- **RT fault injection (R3.11).** Application features of the demo's Partition 0 (`fi-pr12`, `fi-pr19`, `fi-pr22`, `fi-pr29`), never enabled in a Flight_Build, make one Task violate one restriction; the suite builds each and runs it on QEMU, and the Health_Monitor's event log must carry the restriction's identifier (R3.9: `Kernel::fault_prs`). The Kernel itself is unchanged: the static checks are bypassed at the Application, not in the Kernel.
- **HIL_Rig.** Two nRF52840-DK boards, one under test and one generating stimuli, a logic analyzer, and a host running probe-rs and sigrok-cli (built 2026-11-01, task 7.1: `hil-rig.toml` names the boards by probe serial and the analyzer's channels; `rsk-hil` is the orchestration; the stimulus board runs an rsk Application, `apps/hil-stimulus`, bound by the entry crate's `app-hil-stimulus` feature, so that no bench firmware has unsafe code outside the Kernel; the rig self-test is the job's step `hil-rig`; Verification_Plan 11.2 has the wiring and the findings; the HIL build's `trace-ram` feature keeps the Kernel's entry-point trace, its release-timing record of R9.10, and a mirror of every Health_Monitor event in no-init RAM, cleared at instant 0 so that they survive the reboot on probe detach, with the trace frozen at the first event outside the run's expected set, and `trace-pins` puts the executing Task's index and a Kernel-active flag on the target's spare analyzer lines, Verification_Plan 11.3). The rig runs:
  - the release-timing run (R9.10) and the boot-check suite (R12.6);
  - the MPU access matrix (R16.8) and the DMA cases (R17.7);
  - Overrun and storm fault injection (R18.8, R19.3): the stress configuration (`cargo xtask hil --stress [--short]`, task 7.5, Verification_Plan 11.4);
  - the response suite (R14.11): the response configuration, the job's step `hil-response` (task 7.5, Verification_Plan 11.4);
  - Hardware_Model differential tests (R49.3);
  - WCET measurement (R34).

### WCET and structural coverage

- **P3 measurement (R34).**
  - The margin m starts at 0.2.
  - The proposed branch-coverage thresholds are 100 % of feasible branches for Kernel operations and Critical_Sections, and 95 % for Task entries. Each uncovered branch is justified in the Verification_Plan.
  - Loops are driven to their annotated bounds (R34.9).
  - Measured and static records are cross-checked (R33.5).
- **P5 static WCET (R36, ORQ-12).** Candidate tools are evaluated on Thumb-2 binaries with the cache disabled. They must accept exported loop bounds and indirect-call targets and support tool qualification (ORQ-12).
- **Coverage (R53, ORQ-05).** P3 compares GNATcoverage's Rust MC/DC support with any restored rustc MC/DC instrumentation [RN-40]. Coverage is measured at object level on the Target if neither tool reaches the Kernel's `no_std` code.

### Tool qualification proposal (R51)

| Tool | Proposed classification | TQL at A / B | Note |
|---|---|---|---|
| Qualified_Toolchain | Criterion 1 | TQL-1 / TQL-2 | Ferrocene supports DO-178C up to DAL C; the gap is ORQ-04 |
| Generator | No qualification: its output is verified by the Config_Checker and review | — | Uncovered outputs are listed (R51.3) |
| Verus ghost-erasure macro | Criterion 1 unless the erased source is shown equal to the verified code (R55.3) | TQL-1 / TQL-2 | ORQ-08 |
| Config_Checker | Criterion 2: it removes the need to qualify the Generator | TQL-4 | Independence from the Generator (R51.7) |
| Verus, Kani, Creusot | Criterion 2 where proofs replace tests | TQL-4 | No qualification known (ORQ-06) |
| Analyzer | Criterion 3, or 2 if it replaces timing tests (R51.5) | TQL-5 / TQL-4 | Core proved (R32.1) |
| Link_Checker | Criterion 2 for stack bounds | TQL-4 | — |
| Profile_Lint, UPPAAL, WCET_Harness, coverage tool, HIL automation | Criterion 3 | TQL-5 | Profile_Lint is backed by LK checks |
| Flashing tool | No qualification: read-back hash check (R48.4) | — | — |

## Trust-Base Analysis

This section is the design of the Trust_Base_Register (R48). Entries are ordered by how much of the argument rests on them. The register itself is `docs/trust_base_register.toml` (v1, task 8.2): entries TBR-01 to TBR-24 with the R48.2 fields, the `[[crate]]` entries of the Flight_Build graph (R58.2), and a mapping of every R48.1 item to its entries, all checked by `cargo xtask check`. The last three rows below were added for v1.

| Trusted component | Trusted for | Reduced by | Residual risk | Links |
|---|---|---|---|---|
| Compiler front end and LLVM (Verus_Toolchain, upstream rustc, Ferrocene) | Translating verified source into the Flight_Build faithfully | Ferrocene qualification (P5); HIL tests on the Flight_Build; source-to-object traceability (R53.2); archived ghost-erased source (R55.3) | DAL A/B compiler assurance beyond Ferrocene's DAL C support; verified and flight rustc versions differ | ASM-09, ORQ-04, ORQ-08 |
| Hardware_Model, including NONBASETHRDENA returns | Agreement between the model and the silicon on every behaviour the proofs use | Citations (R49.2); one HIL differential test per rule (R49.3); a P1 spike before the Kernel depends on it | Behaviours that tests cannot exercise exhaustively (for example rare late-arrival timings) | ASM-08, ORQ-09 |
| Silicon errata (Cortex-M4 r0p1, nRF52840 anomalies) | Workarounds are complete | Errata review recorded in the Hardware_Model (R49.4); DSB before exception return; eager FP stacking | Unpublished errata | ASM-01, ORQ-16 |
| Verus, Z3, `vstd`, `external_body` and `assume_specification` items | Soundness of the Kernel and Analyzer proofs | Kani cross-check harnesses (R45.3); pinned versions; assumption gating (R50.2); a short `external_body` list | SMT or Verus soundness bugs; ghost-erasure flags [RN-12] | ASM-15, ORQ-06, ORQ-07 |
| Kernel_Unsafe_Module specifications | Each register-access function does what its trusted specification says | Kani with stubs; HIL differential tests | Specification error shared by the proof and the stub | R44.5, R45.4 |
| Review-only `unsafe` justifications | Each Kernel_Unsafe_Module item for which no proof, lemma, or harness is feasible behaves as its recorded review states | Review records that state why no machine check is feasible; HIL tests and Link_Checker checks where they apply | Reviewer error | R6.4, R45.1 |
| Kani, CBMC | Bounded checks of unsafe code | Justified bounds (R45.8) | Behaviour beyond the bounds; sequential checking only | ASM-15 |
| Creusot, Why3, SMT solvers | Application proofs | Discharge by two solvers where feasible | Soundness of the Why3 translation | ORQ-10 |
| `core` (Core_Subset) | Correct library behaviour | Ferrocene's certified subset (IEC 61508, ISO 26262); allow-list lint and link check (R57) | Not a DO-178C certification | ORQ-24 |
| Linker and generated linker script | Section placement matches the MPU layout | Config_Checker compares the memory map with the MPU views (R16.7) | Low | R26 |
| Generator | Correct Generated_Config | Config_Checker recomputation and mutation suite (R26.7) | Outputs the Config_Checker does not cover (listed per R51.3) | R26, R51.3 |
| Analyzer, Config_Checker, Link_Checker, WCET_Harness, Profile_Lint, Protocol_Checker | Correct verification verdicts | Analyzer core proved; PBT; independence of the Config_Checker; LK backing for lints; differential runs | Tool defects in unproved parts | R32, R51 |
| HAL and PAC crates in Partitions | Correct peripheral drivers | MPU confines their effects to the owning Partition; EasyDMA writes are Kernel-mediated (DD-08); TBR entry per crate (R58.2) | Faults within the owning Partition | ORQ-21 |
| Measurement-based WCET | Upper bounds on execution time | Margin, coverage thresholds, loop-bound drive, static cross-check (P5) | Not a guaranteed bound before P5 | ASM-11, ORQ-13 |
| Clock sources and time base | Fixed CPU-to-tick ratio and bounded drift | Boot clock checks (R12.1) | Crystal tolerance relative to physical time | ASM-05, ASM-16, ASM-18 |
| EasyDMA bus contention | Bounded interference with CPU memory accesses | Measurement under maximum DMA traffic (R34.5) | No formal bound | ASM-07 |
| UPPAAL | Cross-check verdicts | Used as a cross-check only; inconclusive results reported as such (R31.9) | Licence for certification use | ASM-13, ORQ-22 |
| HIL_Rig, probe-rs, flashing tool | Evidence describes the binary that was tested | Read-back hash check (R48.4) | Rig wiring and stimulus errors | R48.4 |
| Build_System | Reproducible builds and correct verdict aggregation | Rebuild comparison (R59.3); archived logs | Pipeline scripting errors | R50, R59 |
| Single-core execution | Every Kernel proof | Explicit precondition in the proofs (R27.4) | None in v1 | NG-01 |
| Static_WCET_Analyzer (P5, not selected) | Safe execution-time bounds as the cross-check of measured WCETs | Selection criteria of ORQ-12; cross-check against measurements (R36) | No static bound before P5 | ASM-11, ORQ-12, ORQ-13 |
| QEMU mps2-an386 | That Flight_Build paths execute as designed before hardware exists, never Target behaviour | Pass only on semihosting exit 0 with `RSK-OK`; every claim also names its HIL test | QEMU differs from the Target in timer, priority bits, cycle counter, EasyDMA, and errata | ASM-08, ORQ-09 |
| `Cm4Hw`, the trusted hardware surface of Kernel_Arch (`apply`, `now`, `cycles`, `boot_checks`, `boot_info`), the shells and rsk-entry, and the facts of Verification_Plan section 4 that remain by inspection | That each `Action` is performed by exactly the register-access function its ghost `HwModel` step names; that rsk-entry boots before starting | Since 2026-10-22 every entry point is a verified core (`arch::cm4::entry`): BASEPRI, the pended vector, the loaded view, CONTROL, and the boot programming are proven at the model (A1, A3 to A6, A9, A11); the seven trusted functions are listed in `docs/proof_assumptions.toml` with their Kani and HIL evidence (corrected 2026-11-13, audit findings 12 and 16: of A3 to A6 the pended vector, the programmed priorities and the loaded view are by inspection and test, not proven at the model, Verification_Plan section 4); reviews UJ-003 to UJ-006 | A trusted function performing a different register access than its action names; inspection error in the stubs | ASM-08, ORQ-01 |

## Comparison: rsk, Ravenscar, and RTIC

| Aspect | rsk (this design) | Ada Ravenscar (RM D.13) | RTIC v2 (Cortex-M) |
|---|---|---|---|
| Task set | Static, declared in one App_Declaration | Static library-level tasks | Static hardware and software tasks |
| Scheduling | NVIC hardware SRP, entered through Kernel stubs | FIFO_Within_Priorities by the run-time | NVIC hardware SRP |
| Task privilege | Unprivileged Thread mode, per-Partition MPU view | Not specified; usually one privileged program | Privileged Handler mode |
| Locking | SRP Ceilings through SVC and BASEPRI_MAX | Immediate ceiling locking (Ceiling_Locking) | SRP Ceilings through inline BASEPRI writes |
| Nested lock on a lower Ceiling | Allowed; System_Ceiling = maximum (Table 4-1 deviation) | Program_Error [RN-42] | Allowed |
| Blocking bound | One Critical_Section, proved | One protected action, by construction | One Critical_Section, by construction |
| Deadlock freedom | Proved in Verus over the Hardware_Model | By construction on one CPU | By construction |
| Data-race freedom | Type system plus a proof of mutual exclusion | Language rules; SPARK flow analysis [RN-02] | Type system |
| Release objects | One waiter per Release_Signal; no entries | One entry, queue length 1 | Software-task message queues |
| Suspension inside a Job | None: one Release_Point, no async (PR-09) | Only at entry calls or delays | `async` software tasks with `.await` |
| Time | Absolute periodic releases; no relative delay | `delay until` only | Monotonic `delay` and `delay_until` |
| Execution-time budgets | Enforced per Job, whatever the ceiling (R18) | Ada.Execution_Time.Timers excluded | None |
| MIT enforcement | Kernel-enforced, with the source masked during the window | Application responsibility | None |
| Spatial partitioning | MPU per Partition; Kernel-mediated EasyDMA | Out of scope (ARINC 653 is separate) | None |
| Fault handling | Closed response sets per Partition | Termination handlers restricted | Panic handler |
| Equal-priority order | Exception-number order (deviation) | FIFO | Exception-number order |
| Schedulability analysis | Built-in Analyzer with SRP blocking and Kernel overheads, plus UPPAAL export | External tools | None built in |
| Proof tooling | Verus (Kernel, Analyzer), Kani, Creusot (Applications) | SPARK supports Ravenscar and Jorvik [RN-02] | None |
| Qualified toolchain | Ferrocene (DO-178C support up to DAL C) [RN-39] | Qualified Ada toolchains available commercially | None |
| Multi-core | Partitioned, later; v1 rejects more than one core | Partitioned advised by the RM [RN-01] | Not in v2 |

## Reuse and Deviation Record

R61 requires this record. Versions are pinned when P1 starts and are recorded in the Build_Manifest.

| Project | Reused | Integration point | Deviation and the requirement that forces it |
|---|---|---|---|
| RTIC v2 | SRP model, NVIC as scheduler, Ceilings computed from declared task–resource sets, the BASEPRI ceiling mapping, the `Mutex` closure API, attribute-style app syntax [RN-03, RN-06, RN-07] | `rsk-kernel` dispatch, `rsk` API, `rsk-macros` syntax | Jobs run unprivileged and locks go through SVC (R16, R20). Generated code contains no `unsafe` (R24.2). Peripheral interrupts are Kernel intake handlers instead of directly bound hardware tasks (R10, R19). No async software tasks (PR-09). No interrupt-free lock at the top Ceiling (R18.2). One Kernel-reserved level (PR-33). |
| Hubris | Whole-system build-time manifest, static task table, start-up validation, per-component MPU regions, supervisor-style health handling [RN-09] | Declaration crate and `rsk-gen`; boot checks (R12); Health_Monitor | No synchronous IPC or blocking `send`, because Jobs run to completion (PR-09). Hardware SRP dispatch instead of a software scheduler (R7.7). Endpoints are bounded asynchronous buffers with session types (R38–R41). |
| Rust type system | `Send`/`Sync`, borrow checking for lock scoping, typestate | `rsk` API, Endpoint typestate | None |
| Verus | Kernel and Analyzer proofs, Hardware_Model specs | `rsk-kernel::logic`, `hw_model`, Analyzer core | Kernel code is limited to Verus-supported features (R44.5) |
| Kani | Bounded checks of unsafe code and Verus cross-checks | `rsk-kernel::arch::cm4::unsafe_module` | Assembly replaced by stubs (R45.4) |
| Creusot | App_Prover | Partition crates | Selected over Prusti and Aeneas (Testing Strategy) |
| Loom, Shuttle | Interleaving tests | Host build of `logic` | Testing evidence only |
| Rumpsteak | Global and local protocol theory, k-multiparty compatibility check, typestate generation [RN-22] | `rsk-protocol`, generated role types | No `std`, no async, no heap. Buffers are static and Kernel-owned (R39). Role state persists between Jobs (R38.7). The bound is the universal occupancy of every interleaving, not k-MC's existential one (task 21.1, Component F): the Kernel's channels are finite. No comparison with Rumpsteak's checker is made: it is purely a research prototype (2026-12-11); the check is against the global type's own semantics. |
| Ferrite | Not reused: depends on tokio [RN-23] | — | — |
| UPPAAL | Timed-automata cross-check [RN-24] | UPPAAL_Exporter | Cross-check only, never sole evidence |
| Ferrocene | Qualified compiler for Flight_Builds (P5) [RN-39] | Build_System | — |
| Clippy, Dylint | Configured deny-lists (Clippy); the custom lints are rsk's own `rsk-lint` over the vendored `syn` parser, not Dylint libraries | `rsk-lint`, `clippy.toml` | Dylint needs nightly and is not vendored (R58.1); replaced by a source lint (task 11.1) |
| Embassy | HAL and driver patterns: owned peripheral singletons, `'static` DMA buffers moved into transfers, typed pins | rsk driver layer for Partitions | Its executor is not used (below) |
| probe-rs | Flashing, memory reads, HIL control | WCET_Harness, HIL_Rig | — |

**Embassy patterns adopted (R61.6).** Owned peripheral singletons become the Partition's declared peripheral set: a peripheral belongs to exactly one Partition (PR-29, R15.6), reached through its MPU window with `rsk::mmio` (R16.2), so ownership is a build-time and hardware fact rather than a moved value. `'static` DMA buffers moved into a transfer become `rsk::DmaBuf::lend` on a buffer the Kernel checks against the Partition's DMA-permitted memory before programming the channel (DD-08, R17): the Kernel, not the type system, guarantees the buffer outlives and bounds the transfer. Typed pins and the driver layer over the PAC are the Phase P2 driver work (section 10 of the Verification_Plan, ORQ-21); no Embassy code is linked.

**Why Embassy's executor is not the scheduling model (R61.6).** An async executor gives a Job many suspension points. That breaks the single-Release_Point model (PR-09) and adds self-suspension, which plain response-time analysis does not cover. Tasks sharing one executor at one priority run cooperatively, so one task can delay another by an unbounded number of polls. That violates single-Critical_Section blocking (R8.4) and the blocking term of R29.2. Verus does not support async functions [RN-10], so Jobs written that way fall outside the Kernel proofs and the App_Prover (R44.5, R46). Embassy's drivers and ownership patterns remain useful, and rsk reuses them.

**Versions reviewed (R61.1).** The table above names what is reused; the versions reviewed are these (2026-10-23, task 8.3). Pinned tools are the Build_Manifest's: Verus 0.2026.10.04.426d8b0 on rustc 1.98.1 with Z3 4.16.0 (`toolchain/decision.toml`), Kani 0.68.0 with CBMC 6.11.0, rustc and Clippy 1.95.0 (`rust-toolchain.toml`), QEMU 9.2.4 for the spike. Reviewed from their published sources without code reuse: RTIC 2.3.1 (2026-08-20, the latest release in the change log, RN-05; the ceiling analysis of RN-06 and the BASEPRI lock of RN-07 as on the master branch at review); Hubris as described by its reference manual (RN-09; Hubris has no versioned releases, so the manual as read in 2026-10 is the reviewed state); Embassy's HAL and driver patterns as described in RN-08's rtic-monotonics and Embassy documentation (no Embassy crate is linked, so no version is pinned); Rumpsteak 0.1.0 (RN-22); Ferrite as `ferrite-session` (RN-23; not reused); UPPAAL's file formats and `verifyta` as documented (RN-24; the version installed for task 16 is recorded with the cross-check item); Ferrocene 26.05.0 as the planned Qualified_Toolchain (RN-39). Creusot is pinned (toolchain/decision.toml `[creusot]`, 2026-10-23: 0.15.0-dev at commit 18f2d371e on nightly-2026-08-03, Why3 1.8.2, why3find 1.3.0, alt-ergo 2.6.4, z3 5.1.0, cvc4 1.8, cvc5 1.4.1) and recorded in the Build_Manifest since 2026-10-24; Loom 0.7.2 and Shuttle 0.9.8 are pinned and vendored since 2026-10-24 (task 17.2; dev-dependencies of `rsk-loom`, host only); Aeneas is pinned since 2026-10-26 (toolchain/decision.toml `[aeneas]`: Aeneas 472b3d5, Charon 40ca4ab6c, Lean v4.35.0; task 17.3); Prusti is evaluated in the Verification_Plan (section 7) and not pinned: that is task 17.1.

**Deviations and Table 4-1 (R61.2).** The rightmost column of the table records each deviation from a reused design with the rsk requirement that forces it. Deviations from Ada RM D.13 are not repeated here: Table 4-1 (Requirement 4; the `[[d13]]` rows of profile/profile.toml and docs/profile.md) classifies every D.13 restriction as Enforced, Not applicable by construction, or Deviation with its rationale, and the Deviation rows (Locking_Policy, Task_Dispatching_Policy, and the others the Profile marks) are the authority.

**RTIC's macro design, ceiling computation, and BASEPRI lock (R61.3).** Three parts, and what rsk keeps of each.

- *Macro design.* RTIC's `#[app]` attribute parses the whole application in one procedural macro and generates the dispatchers, resource proxies, and lock code in place (rtic-macros, RN-06). rsk keeps the single whole-system declaration and the attribute-style task syntax, but splits the work: `rsk::app!` validates the declaration and emits only the manifests that the system and Partition crates expand (`rsk_system!`, `rsk_partition_*!`), while `rsk-gen`, the same parser and derivation as a command, writes the Task_Model, the linker script, and the summary that the Config_Checker compares with the binary (R24.4, R26). The split is forced by R26.1 (an independent check of the generated configuration) and R59 (the proc-macro writes no files). Reused unchanged: the declaration-as-source-of-truth principle and the task attribute grammar's shape (priority, resources, binds).
- *Ceiling computation.* RTIC classifies each resource as owned, co-owned (accessed from one priority), or contended, with Ceiling = the maximum accessor priority, and derives `Send`/`Sync` obligations from where values cross priorities (RN-06). rsk reuses the Ceiling rule unchanged (`rsk-gen` `derive`: Ceiling(r) = max Priority of the declared accessors, R23.1, PR-06; the Config_Checker recomputes it, and the Verus proofs take the Ceiling map as `Config`). rsk does not reuse the owned/co-owned lock elision: every access to a Resource goes through `Mutex::lock` and the SVC (R16, R20), because Jobs run unprivileged and the Kernel's state machine must see every lock to keep the proven blocking bound (R8.4; Property 5). The `Send`/`Sync` derivation is replaced by the `rsk` API's bounds on `Shared<T>` and `ResourceCell<T>` (PR-05, TS; `conf-PR-05-ts`).
- *BASEPRI lock.* RTIC raises BASEPRI with a `BASEPRI_MAX` write to the Ceiling's encoding and restores the previous value on unlock, falling back to a global critical section when the Ceiling is the highest priority (RN-07). rsk reuses the idea that the system Ceiling is realised as a BASEPRI value and the Ceiling-to-NVIC-priority encoding (`basepri_for_ceiling`, `encode_level`, proven against the Hardware_Model, HW-01, HW-03). It does not reuse the implementation: the write happens in the Kernel's SVC handler, not in the Job (R16.10, PR-22); the value is computed from the Kernel's lock stack (`basepri_for(top, ceiling)`), not saved and restored per lock, so a killed Job needs no unwinding of saved values (R14.5, Property 10); and the fallback never arises because one level above every Task Priority is reserved for the Kernel (PR-33, DD-02), so a Ceiling can never equal the highest NVIC priority.

**Hubris (R61.4).** Adopted: the whole-system declaration with no run-time Task creation or destruction (PR-01, PR-02; Hubris's `app.toml` corresponds to `rsk::app!`), unprivileged memory-isolated Tasks with per-component MPU regions (DD-01, DD-07; Hubris's per-task regions correspond to rsk's per-Partition view, one Partition holding several Tasks), and start-up validation of the generated tables (R12.1 to R12.3: `Config::validate` and `Layout::validate`, proven, plus the CONFIG and LAYOUT checksums; Hubris validates its task and region tables at boot). Not adopted: Hubris's synchronous IPC (`send`/`recv`/`reply`), because a blocking send is a second suspension point in a Job (PR-09, R8.4; rsk's Endpoints are bounded asynchronous buffers, R38 to R41, Phase P4); Hubris's software scheduler, because rsk dispatches by the NVIC under SRP (R7.7, DD-01); and Hubris's supervisor task, because rsk's Health_Monitor is in the Kernel with declared, closed response sets per Partition (DD-10, R14.3 to R14.5), so a fault response needs no Task to run and is proven to touch only the faulting Partition (Property 18 of the plan, `response_applied`).

**RTIC soundness history (R61.5).** The change log [RN-05] names four soundness fixes. For each, the defect class and the rsk evidence that would detect it:

| RTIC fix | Defect class | rsk evidence that detects it |
|---|---|---|
| thumbv7 priority inversion (2.1.0): a lock's BASEPRI value computed or restored wrongly let a lower-priority context run inside a critical section | Wrong Ceiling realisation or restore | The Verus proofs over the Hardware_Model: `basepri_for` and `encode_level` (HW-01, HW-03), `lemma_ceiling_restored` across preemptions (Property 3), `lemma_no_other_holder` (Property 2), and the per-step `basepri_matches` postcondition of every Kernel_Arch core (`apply_core`); the HIL register-pattern test for the hardware half (plan section 11) |
| thumbv6 source-mask race (2.1.1): masking individual interrupt sources instead of BASEPRI left a window between reading and writing the mask | Non-atomic masking of a source | No instance: rsk's Target has BASEPRI (Armv7-M), and the only per-source masking is the Kernel's MIT masking of an intake vector (DD-06), performed in the Kernel with PRIMASK held and proven to keep the source disabled for the window (`intake`, `SLOT_UNMASK`, Property 8); the QEMU spike exercises the mask and unmask path (`pulse`) |
| `Send` assertion for init-provided local resources (2.3.0): a value created in `init` and moved to a task at another priority lacked a `Send` bound | Data moved across priorities without `Send` | The `rsk` API: a Resource's payload type must be `Send` (`unsafe impl<T: Send> Sync for ResourceCell<T>`), Contexts are generated per Task and carry only declared Resources (`conf-PR-05-ts`: an undeclared Resource is E0609), and the Profile_Lint rejects `static mut` and interior-mutable statics outside the Kernel (`conf-PR-05-ln`) |
| spawn race (unreleased): spawning a software task from two contexts could corrupt the ready queue | Unsynchronised queue update | No instance: rsk has no software tasks and no spawn; a Release_Signal raise is an SVC that the Kernel serialises (`raise_core`, R10.5), the Release state is one pending bit per Task (R9.7, PR-12: `fi-PR-12` shows the second raise counted as an MIT_Violation), and the queue structures are proven refinements (`Slots`, `Log`, Property 9) |

The defect classes RTIC did not have to fix but rsk guards against for the same reason: a miscomputed Ceiling (the Config_Checker recomputes every Ceiling from the Task_Model, `ceiling-lowered` mutation) and access to a Resource from the wrong context (the generated Context types, PR-06; `EV_API_MISUSE` at run time).

## Open Research Question Dispositions

The requirements say each ORQ is resolved or deferred, with a rationale, in the Design_Document or the Verification_Plan. This table records which.

| ORQ | Disposition | Where or why |
|---|---|---|
| ORQ-01 | Resolved by the P1 spike (2026-10-08): unprivileged Jobs dispatched by the NVIC, the executing Job's level enforced by BASEPRI (DD-01 revised); option (b) was not needed | Architecture; P1 spike |
| ORQ-02 | Resolved: one view per Partition within eight regions; layout largest-first with subregions (DD-07) | Memory and MPU layout |
| ORQ-03 | Resolved for v1: Kernel-mediated EasyDMA register writes, list mode forbidden, PPI Kernel-owned (DD-08); MWU not relied on | Components; R17 |
| ORQ-04 | Deferred: compiler assurance for DAL A/B is outside a research prototype | Gap_Register (R54) |
| ORQ-05 | Deferred to P3: evaluate GNATcoverage and restored rustc MC/DC | Testing Strategy |
| ORQ-06 | Deferred: no DO-330 qualification exists; track the Verus Lean back end | Testing Strategy |
| ORQ-07 | Partly resolved: panic freedom proved by range proofs plus a link-level no-panic check | Kernel proofs |
| ORQ-08 | Partly resolved: dual build and archived erased source; translation validation stays open | Trust-Base Analysis |
| ORQ-09 | Resolved scope: the list in Kernel proofs; one differential test per rule | Testing Strategy |
| ORQ-10 | Resolved: Creusot | Testing Strategy |
| ORQ-11 | Partly resolved: typestate within Jobs, enum slots between Jobs, run-time drop detection; k-MC for the buffer bound | Components |
| ORQ-12 | Deferred to P5: candidate tools must accept exported loop bounds and indirect-call targets | Testing Strategy |
| ORQ-13 | Partly resolved: margin 0.2, coverage thresholds, loop drive; adequacy remains open until static cross-check in P5 | Testing Strategy |
| ORQ-14 | Resolved: priority bands with per-Job Budget enforcement; no time windows in v1 | R18, DD-02 |
| ORQ-15 | Deferred: mixed-criticality mode changes are post-v1 | NG-09 |
| ORQ-16 | Resolved: eager FP stacking (DD-04); lazy-stacking errata avoided | Architecture |
| ORQ-17 | Resolved: exception-number order; the Table 4-1 row stays a Deviation (R4.6) | DD-03 |
| ORQ-18 | Deferred to the Jorvik variant (P5) | R5 |
| ORQ-19 | Deferred to P5; includes confirming NONBASETHRDENA on Armv8-M | Architecture fallback |
| ORQ-20 | Deferred to P5 | R56.4 |
| ORQ-21 | Resolved: Partitions use rsk drivers over the PAC; third-party `unsafe` allowed in Partitions with TBR entries, confined by the MPU; EasyDMA through the Kernel | Trust-Base Analysis |
| ORQ-22 | Partly resolved: corpus limits, inconclusive verdicts (R31.9); the exporter, the corpus of 50 models, and the disposition record exist (task 16, Verification_Plan 8.7); fidelity remains open until a verifier runs the corpus | Testing Strategy |
| ORQ-23 | Resolved: the source is masked during the MIT window; events coalesce in the peripheral and are deferred; discard is not offered for interrupts | DD-06 |
| ORQ-24 | Partly resolved: the Core_Subset is derived (task 2.2) from Ferrocene's public statements of its certified subset; the per-item list is customer-only (ASM-17), so the mapping is confirmed in P5; Gap_Register GAP-07 | R57 |
| ORQ-25 | Resolved: the idle activity is Kernel-only (WFI); no Application idle code | Runtime structure |
| ORQ-26 | Deferred to P3: v1 counts cumulatively as R10.4 states; windowed counting is evaluated with HIL data | R10.4 |
| ORQ-27 | Resolved: precise BusFaults (DD-12) | Error Handling |
| ORQ-28 | Resolved by DD-01: every access class of every Partition is hardware-enforced; static checks are defence in depth | Architecture |
| ORQ-29 | Deferred to the Jorvik variant (P5) | R5 |
| ORQ-30 | Resolved: Flight_Builds log DHCSR.C_DEBUGEN at boot (event `EV_DEBUGGER`, implemented 2026-10-23, task 5.2) but still run; deployed configurations enable nRF52840 access-port protection | Error Handling |
| ORQ-31 | Resolved: Kernel-owned WDT started at boot before the time base and fed at the end of every time-base handler run (at least once per housekeeping period; timeout four periods); a watchdog reset is logged and leads to the system safe state (implemented 2026-10-23, task 5.3) | Error Handling |
| ORQ-32 | Resolved 2026-10-08 (found by the P1 spike): a `cbz`/`cbnz` whose target is a symbol in another section has no ELF relocation and LLVM's assembler emits a `nop` without a diagnostic. Rule for the Kernel_Unsafe_Module: branches between naked stubs use `b`/`b.w` only (Thumb `JUMP24`); the Link_Checker (instruction-class scans, task 12.3, built 2026-10-23) disassembles every naked stub and rejects `cbz`/`cbnz` with a non-local target and any `nop` (the assembler's silent replacement). | Kernel_Unsafe_Module |

## Requirements Impact

The design needs six small requirement wording changes. All six are applied to requirements.md; the fifth was decided during task 1.2 and the sixth on 2026-10-22:

1. **Endpoint Ceiling.** Endpoint operations execute inside the Kernel at level 0 (DD-09), so R40.1 records the Kernel-reserved level as an Endpoint buffer's Ceiling, and the glossary entry for Ceiling says so.
2. **Kernel crates.** The Kernel consists of `rsk-logic` (the proof core, split out of `rsk-kernel` on 2026-10-22 so the logic and Kernel_Arch proofs are separate Verus crates), `rsk-kernel`, and `rsk-entry` (DD-11). R6.1, PR-20, and the Kernel_Unsafe_Module glossary entry now allow the Kernel_Unsafe_Module to include the entry crate, whose only content is the vector table and reset entry.
3. **New timing parameters.** Δ_svc, Δ_dma_write, and Δ_view are defined here under R13.6; Δ_entry followed on 2026-11-04 from the cycle-attribution test. No requirement text changes.
4. **Interrupt MIT policy.** Interrupt sources offer deferral only (DD-06). R19.4 already lets the Generator reject behaviours the design does not provide. No requirement text changes.
5. **Unsafe justification links.** PR-20, R6.4, R45.1, and the Kernel_Unsafe_Module glossary entry now agree: each justification identifier links to a proof, lemma, or harness where one is feasible, and otherwise to a recorded review that states why. R6.4 also names `unsafe fn` and covers only code that a Flight_Build compiles. The glossary entry lets Kani harnesses that call an `unsafe fn` live in the Kernel_Unsafe_Module under `cfg(kani)`.
6. **Intake masking and the MPU view switch (2026-10-23, task 5.4).** DD-06's "mask the source for the rest of the MIT window" needs an event when the Job ends inside the window: the Kernel arms an unmask event (`SLOT_UNMASK`, on the Task's deadline slot, free until its next Release) at `last_due + MIT`; a Partition restart keeps a masked source's unmask event (R14.5 keeps the MIT state); a stopped Partition's sources stay disabled; when a source is unmasked its pending state is cleared first, since the events of the window are dropped (R19.1), and a still-asserted level pends again at once. Separately, `mpu_load` now disables each region before rebasing it: rebasing an enabled region applies its old attributes at the new base for one instant, and a Partition window region (execute-never) rebased to base 0 covered the Kernel's code while it executed; the first Partition window of the demo found this on QEMU as an escalated IACCVIOL inside `mpu_load`.
7. **EasyDMA mediation (2026-10-23, task 5.5).** DD-08 is implemented: `rsk::dma_request(channel, buf)` (SVC 6) reaches `dma_request_core`, which programs the channel's pointer and count registers only for the executing Job's own Partition and a buffer in that Partition's DMA-permitted memory (`PartitionLayout::dma_permitted`: RAM above the stack region, enabled subregions only), and otherwise refuses before any write with the Partition's fault response (R17.2). Generated_Config carries the channel table from the Target table's per-class register offsets (RADIO, UARTE, SPIM, SAADC, PWM); list-mode registers and every PPI channel are cleared at boot; a stop or restart triggers the Partition's stop tasks (R17.6). Declaring PPI routes is not offered; PPI stays unused. **The register-write service (2026-11-06, task 19.2).** Until the EasyDMA traffic scenario of R17.4 a Partition could program a transfer's pointer and count and nothing else, since its view maps the peripheral read-only and no service wrote the other registers: no Partition could start a transfer. `rsk::dma_write(channel, offset, value)` (SVC 6 with bit 31 of r0 set) reaches `dma_write_core`, which writes the word at `offset` of the channel's 4 KiB window for the executing Job's own Partition when the register is none of the pointer, count, or list-mode registers of any channel of that window (those stay `dma_request`'s, after the buffer check; list mode stays off), and otherwise refuses before any write with the Partition's fault response (R17.2). Δ_dma_write covers both services (one SVC entry kind). The Hardware_Model gains `Action::DmaWrite`, the Kani harness its rule, the Verus contract of the core the same frame conditions as the request's. **The stop sequence (R17.6, the same day):** the traffic scenario's END_START shortcut restarted a transfer after the Kernel's stop task (the stop raises END, the shortcut starts the next), so `dma_stop_partition` clears each peripheral's SHORTS register (`DmaCfg::shorts`, from the Target table's per-class offset) before its stop tasks, `Action::DmaShortsOff`. **A Kernel_Arch defect of the same day (DD-01, Verification_Plan 5.8a):** a dispatch vector taken inside another dispatch stub's return window (the one instruction between its PRIMASK clear and its exception return, reachable only after a Kernel-level entry preempted that window and pended a higher vector) dispatched its Job and returned to Thread mode with the preempted exception active, which NONBASETHRDENA clear refuses with INVPC; `irq_entry_core` now re-pends such a vector and returns unchanged, so that every return to Thread mode is from the base level, as DD-01 as revised states. **Two HIL-only additions of the same day:** the Δ_stamp probe (HIL builds route GPIOTE's IN[0] event through PPI channel 15 to TIMER0's CAPTURE[3], and the intake handler records the lag from the latched edge to its timestamp, Table 13-1's Δ_stamp, measured at 3,112 cycles), and the `nrf52840_coverage` Target of the Target table (the nRF52840 with the Kernel's flash and RAM regions enlarged to 256 KiB and 64 KiB, for the Kernel coverage build of task 19.5; the model name stays `nrf52840`).
8. **Kernel floating-point data moves (2026-10-22).** The DD-01 spike found that LLVM emits `vldr`, `vstr`, and `vmov` for 64-bit data moves in Kernel code (ORQ-16). R6.6 (requirements.md Draft 0.3) and PR-31 (Profile 0.4) now allow floating-point data-movement instructions in Kernel code and forbid arithmetic, comparison, and conversion instructions and FPSCR writes; with eager stacking (DD-04) the moves alter no Job's context (Verification_Plan 5.7). The Link_Checker instruction scan (task 12.3) enforces the amended rule; GAP-17 is closed. **The register clears (2026-12-10, R16.11).** The floating-point instructions the Kernel_Unsafe_Module executes under the policy of DD-04 (R11.2) are: `vpush {s16-s31}` and `vpop {s16-s31}`, conditional on the preempted context having a floating-point context, in `rsk_irq_entry` and `rsk_unwind`; and, since this date, sixteen `vmov dN, rT, rT` and one `vmsr fpscr, rT` from a register holding zero, in the dispatch path of `rsk_irq_entry` (every dispatch) and in `rsk_unwind` (when the resumed context has no floating-point context). The clears zero S0 to S31 and FPSCR; with R4 to R11 zeroed beside them a Job starts with no register holding another Job's value. Executed in a handler they set CONTROL.FPCA, which the `msr control` that follows writes again and the exception return with a basic frame clears. R6.6 and PR-31 (Profile 0.7) allow the one FPSCR write in each of the two stubs; the Link_Checker reports any other.
9. **Deadline events before Releases (2026-11-02, task 7.5, KD-R9.6).** A Task's timed events share one deadline slot, which each Release re-arms for its own deadline. The timer served the due slots in slot order, release slot before deadline slot, so a Release due at the instant of the running Job's deadline (deadline = period) replaced the Job's miss before it was served; the HIL response suite found the Job's own miss missing. `timer_event` now serves the due deadline events of an instant first, then the rest in slot order, and `intake` serves an overdue deadline of the Task before the event is taken in. One slot suffices because the Config_Checker bounds every deadline by the period or MIT: the running Job's deadline is never later than its Task's next Release.
10. **The TIMER near-counter distance measured (2026-11-02, task 3.3, ASM-19).** The Hardware_Model's HW-12 took 2 ticks as the distance below which a compare is not guaranteed; the differential test on the nRF52840-DK found compares 0 to 7 ticks ahead of the counter captured before the write never fire (the capture-to-write path is about 7 ticks at 16 MHz) and 8 or more always do. `MIN_COMPARE_DISTANCE` is 16; the Kernel arms no compare closer, and the nRF driver's check after the write (pend the time-base interrupt when the counter has passed the instant) remains the safeguard that carried every run before the measurement (Verification_Plan 11.8).
11. **The dispatch stub's return window closed with FAULTMASK (2026-11-07, Verification_Plan 5.8a).** An exception return restores neither PRIMASK nor BASEPRI, so the stub cleared PRIMASK one instruction before its return, and a dispatch vector of a higher level pended by an intake inside that instruction dispatched its Job with the stub's exception still active, which the processor refused (UFSR.INVPC, three times under the timing configuration). Re-pending the vector from the nested entry is a livelock (it is taken again before the stub returns; shown by the widened-window witness build `defer-probe`). The stub now sets FAULTMASK (`cpsid f`) before the PRIMASK clear: the exception return clears FAULTMASK (ARMv7-M B1.4.3), so the return window admits nothing and the pending vector is taken from Thread mode. The fence is in `rsk_irq_entry`'s two returns and `rsk_unwind`'s. The stub's entry instruction is the other window, which no mask can precede (the exception entry completes with PRIMASK clear, and `cpsid i` is the first instruction): a dispatch vector taken there, with a lower dispatch stub active and not yet started, disables itself in the NVIC and records its number (`ArchState::deferred`); the preempted stub's own entry, the next one taken from Thread mode, re-enables and re-pends it under PRIMASK, and the NVIC takes it after that stub's return. A Kernel-level entry that ends a Job while a stub sits at its entry owes the unwind to that stub (`ArchState::pending_unwind`), whose pushes must precede the pop of the ended level's record; the stub unwinds it and re-pends its own vector. The design's statement that no Job executes with an exception active now holds by the fence and the deferral, not by the absence of the interleaving.
12. **Fixed PPI channels (2026-11-22; PACEMAKER experiment, Requirement 33).** DD-08 keeps the PPI Kernel-owned and until now no channel was ever enabled. An Application may now declare channels: `ppi NAME (event = PERIPHERAL[OFFSET], task = PERIPHERAL[OFFSET], fork = PERIPHERAL[OFFSET]);` at the top level of `rsk::app!`, the channel number being the position. The Generator checks that each register is a word at an event offset (0x100 to 0x1FC) or a task offset (0x000 to 0x0FC) of a peripheral of the Target table, that there are no more channels than the Target has (20 on the `nrf52840`, none on QEMU), and that one Partition owns every peripheral a channel names; a Kernel-owned or unowned peripheral is refused. The conditions on numbers are also decided by the proven acceptance check (`accept_v::accept`). The channel table is emitted as `RSK_PPI` and its bytes follow the tables' in the configuration image, so the configuration checksum covers both; a configuration without channels is emitted byte for byte as before. In the Kernel, `boot_core` is unchanged: it disables every channel, reads the enable register back as zero, and compares the checksum of the tables alone (`TABLES_CHECKSUM` when there are channels). After it has passed, and before any Task is released, the boot shell calls `arch::cm4::ppi::ppi_boot`, which continues the tables' CRC-32 over the channel table in memory and, only if the result is the recorded configuration checksum and the table has at most 20 rows, writes each channel's event, task and fork end-point registers and then the enable bits of exactly those channels; otherwise it writes nothing and the boot fails with the checksum bit into the safe state. `ppi_boot` takes the register file it writes (`drivers::Regs`) and its contract is proven against `write_step`; the table and the checksum reach it as two constants of the `System` trait with defaults, which is why no generated file of an existing Application changed and why the Lean translation of the boot core and of `SystemTables` is untouched. The Config_Checker recomputes the table from the Task_Model, with the ownership rule, and compares it with the image's tail and with `RSK_PPI`. Not done: the HIL build's timestamp probe takes channel 15 after boot and nothing refuses an Application's sixteenth channel in such a build; the isolation matrix has no row for the PPI's window (its Kernel-peripheral row is CLOCK's); the Hardware_Model has no rule for the PPI's registers.
13. **Pin ownership (2026-12-29; audit of 2026-12-22, H7; R15.8, R17.8).** The register-write service of DD-08 wrote any value to a pin-selection register of the caller's own channel, so the owner of an SPIM could connect one of its outputs to any pin of the Target, a pin of another Partition included. A Partition now declares its pins, `pins = [P0_28, P0_29];` in its body in `rsk::app!`, by the names of the Target table (`Target::pins`, in the order of the pin-selection values: the value of `P<port>_<pin>` is port · 32 + pin; the two nRF52840 Targets have 48 pins, QEMU none). The Generator refuses a pin the Target does not have, a pin listed twice by one Partition, and a pin declared by two Partitions, each by name (`validate.rs`, and the proven acceptance predicate `own_v::owned` through `pins_accept`); it puts the owning Partition's pins into every EasyDMA channel record as two words (`DmaCfg::pins`, bit `v % 32` of word `v / 32` for the value `v`), which its read-back derives a second time from the declared names, and exports the list in the Task_Model, where the Config_Checker checks the two rules against its own pin table. In the Kernel, `dma_write_core` accepts a write to one of the four pin-selection registers of the window (offsets 0x508 to 0x514: PSEL.SCK, PSEL.MOSI, PSEL.MISO, PSEL.CSN; constants of Kernel_Arch like ENABLE's, for the SPIM class, the only class mediated) only when the value has bit 31 set (the signal disconnected) or is below 64 and names a pin of the record (`dma_pin_ok`); every other value is refused before any register is written, as a spatial violation of the calling Partition (`EV_DMA_REJECTED`, its fault response). The other registers are served as before. **What this does not do.** The Kernel mediates the EasyDMA peripherals only. A Partition whose view maps the GPIO block (`P0`, one 4 KiB window for both ports) or the GPIOTE read-write sets the direction and the level of every pin directly; in the demo part1 and in the pacemaker `therapy` hold both, and each configures the direction of the other Partition's SPIM pins, because nothing else can. Pin ownership therefore bounds what the holder of an EasyDMA peripheral can reach, not what the holder of the GPIO block can; the Generator's summary lists, for each Partition that declares pins, the other Partitions with such a window. A mediated GPIO (direction and output writes through a service, checked against the same list) would close it and is not built.
