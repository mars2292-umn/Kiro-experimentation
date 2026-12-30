# Bugs found during development

This document lists the defects found in IronOxide between the first commit (October 2026) and 2026-12-10: in the Kernel, the Hardware_Model and tables, the Partition API, the build-time tools, the proofs and their statements, the verification job and the rig, and the PACEMAKER application. For each it says how the defect was found, what it was, how it was corrected, and what would catch it if it came back.

## How to read it

- **What counts.** A defect is something that was wrong and was then changed: flight code that misbehaved, a tool that accepted what it should refuse (or the reverse), a statement that was false or vacuous, a check that passed or failed for a reason other than the code under test. Changes of a configuration's numbers (a Budget, a deadline, a margin) and analysis FAILs the user accepted as margin are not listed.
- **Entries.** Each entry has an identifier by area (K, HM, API, GEN, CC, LK, AN, PC, LT, PF, VJ, RG, PM), a date, and four parts: *Found by*, *What*, *Corrected*, *Assured now*. Small related defects are grouped under one identifier, so the 132 identifiers cover more than 132 defects.
- **Assured now** names the proof, mutant, test or rig step that fails if the defect returns. Where there is none, or where the check has not been run again since a later change, the entry says so. Names of theorems, tests and mutants are as the sources had them on the entry's date; a later rename is not tracked here.
- **Numbers** (counts, times, percentages) are quoted from the records of the date given, not re-measured for this document.
- **Section 8** lists what was found and is still open.

## Sources

Read in full: `docs/verification_plan.md` (its dated history and sections 5 and 11), `docs/pacemaker/findings.md` (A1 to A13, B1 to B54), the plan's records of the audits of 2026-11-13, 2026-11-29, 2026-12-03 and 2026-12-05 and of the campaigns of 2026-11-18 to 2026-12-06, and the early commit messages. Read by subject line or by search only: the remaining commit messages (326 commits), `.kiro/specs/rsk-ravenscar-profile/` (requirements, design, tasks), `docs/pacemaker/tasks.md`, `docs/proof_mutations.toml`. A defect recorded only in one of those and nowhere in the plan may be missing.

## Summary

| Section | Area | Identifiers |
|---|---|---|
| 1 | The Kernel (flight code) | K-1 to K-41 |
| 2 | Hardware_Model, Target tables, layout | HM-1 to HM-7 |
| 3 | Partition API | API-1 to API-5 |
| 4 | Build-time tools | GEN-1 to 3, CC-1 to 4, LK-1 to 7, AN-1 to 5, PC-1 to 2, LT-1 to 3 |
| 5 | Proofs, models and statements | PF-1 to PF-11 |
| 6 | Verification job, mutation tool, rig | VJ-1 to VJ-9, RG-1 to RG-14 |
| 7 | The PACEMAKER application | PM-1 to PM-21 |
| 8 | Found and still open | 13 items |

How they were found, by the first means that showed each: running on the board and the rig; reading (the audits); a proof that would not go through or a search for a witness; mutation and conformance runs; randomized searches written for one question; the pacemaker application as a second user of rsk. The entries name the means one by one.

## 1. The Kernel (flight code)

### 1.1 Found on QEMU and by the first tools (October 2026)

**K-1. A source masked for its MIT window was never unmasked when its Job ended inside the window (2026-10-23).**
- *Found by:* the demo's first interrupt-bound Sporadic_Task (`pulse`) on QEMU.
- *What:* the unmask was tied to the Job, not to the window's end.
- *Corrected:* a `SLOT_UNMASK` event on the Task's deadline slot (`Kernel::end_mit_window`, `Timing::unmask`); `apply_core` clears a source's pending state before unmasking it.
- *Assured now:* Verus Property 9 (`mask_until`, `lemma_intake_count_bound`); Lean `Sched/Intakes.lean` (the intake bound); the rig's storm runs.

**K-2. `mpu_load` rebased regions while they were enabled (2026-10-23).**
- *Found by:* the same demo: the first Partition with a peripheral window faulted inside the view switch.
- *What:* a region's base was rewritten with the region enabled.
- *Corrected:* each region is disabled first.
- *Assured now:* Kani's MPU encoder harnesses and `apply_every_action_is_total`; the Lean register model (`HSpec`, `Sched/ApplyHw.lean`); the rig's isolation matrix (HW-09).

**K-3. A Job's panic faulted before the panic service, and the ended Job's level was never unwound (2026-10-23).**
- *Found by:* the Profile_Conformance_Suite's fault injection (`fi-PR-19`).
- *What:* two defects. The panic shell is Kernel flash, which a Job cannot execute, so the panic took a MemManage fault. And the SVC's panic branch read the executing Task after the response had ended it, so it planned no unwind.
- *Corrected:* the shared-region handler issues the SVC itself; the branch reads the executing Job before the response.
- *Assured now:* the conformance case; the entry cores' Verus contracts (`svc_served`, `arch_inv`). See K-9 for the same mistake in two other branches.

### 1.2 Found on the board (October and November 2026)

**K-4. The first time-base compare never fired, and the watchdog reset the chip (2026-10-29).**
- *Found by:* the first run on the nRF52840-DK (a "lockup").
- *What:* the nRF timer's compare is absolute; an instant the counter has passed matches only after the 32-bit wrap. The Kernel's minimum compare distance of 2 ticks was shorter than the write takes.
- *Corrected:* the driver pends the time-base interrupt when the instant has passed by the time the compare is written; the model's minimum distance became 16 ticks after the differential test measured it (HM-1).
- *Assured now:* differential test HW-12 on the rig; the drivers' Lean model (`Hw/Model.lean`); Verus Property 7 (the timer contract).

**K-5. The boot did not wait for the crystal oscillator (2026-10-29).**
- *Found by:* boot check bit 10 failing on the board; the safe state reported it.
- *What:* HFCLKSTAT.STATE reads "running" for the RC oscillator too.
- *Corrected:* the boot starts the crystal and waits on EVENTS_HFCLKSTARTED.
- *Assured now:* boot check bit 10; the rig's boot-check suite (one mutation case per bit).

**K-6. An interrupt storm at the end of the Operating_Duration starved every Task (2026-11-01).**
- *Found by:* the rig on its first day: about one run in eight missed `control`'s deadline at 190 ms. The Kernel's RAM trace showed the stimulus vector entering every 27 µs.
- *What:* an intake refused because its Release would lie beyond the Operating_Duration (R9.9) left the source unmasked; a level-triggered source no Job clears pended again at once (R19.1 broken).
- *Corrected:* `Kernel::intake` masks the source on that refusal.
- *Assured now:* `intake`'s Verus specification (`unchanged_but_log_and_mask`); a Kani harness; the Lean intake bound.

**K-7. A Partition restart did not re-initialize the Partition (2026-11-02).**
- *Found by:* the rig's response suite: a restarted Partition's counter never returned to 0.
- *What:* `apply_core` acknowledged the re-initialization request and did nothing (R14.5).
- *Corrected:* `Action::ReinitPartition` zeroes the Partition's range of the linker's zero table.
- *Assured now:* the zeroing loop proven in Verus (`Cm4Hw::reinit`, `fill_words`, 2026-12-06); the Config_Checker's `init_table_check` of each binary; the response suite.

**K-8. The running Job's own deadline miss was lost when a Release of its Task was due at the same instant (KD-R9.6; 2026-11-02).**
- *Found by:* the response suite, confirmed by the hour-long stress run.
- *What:* `timer_event` served due slots in slot order, and a Task's release slot precedes its deadline slot; the held Release's miss was reported one period later instead.
- *Corrected:* the due deadline events of an instant are served before its other events.
- *Assured now:* `timer_event`'s Verus contract; `deadline_missed` and `overdue_deadline_served` (2026-12-03); the response suite.

**K-9. A refused EasyDMA request under END_JOB returned into the ended Job (2026-11-02).**
- *Found by:* the rig's isolation suite: the Kernel entered the safe state at 212 ms.
- *What:* K-3's mistake in the EasyDMA branch (and, by inspection, the raise branch): `svc_core` read the executing Job after the refusal had ended it.
- *Corrected:* both branches read the executing Job before the request.
- *Assured now:* the isolation suite's EasyDMA cases; `svc_served` against `svc_abi` in Verus; `arch_inv`.

**K-10. A killed Job's late supervisor call took the Target to the safe state (2026-11-02), and the first guard let it run twice (audit, 2026-11-13).**
- *Found by:* the short stress run (a Kernel panic at 36.9 s; the trace froze at the event). The second half by the audit of the evaluation branch.
- *What:* an SVC already pended when a timer entry ended its Job was served with no executing Job. The `SVC_STALE` guard then let it run a second time on a context resumed at its own return.
- *Corrected:* the stale-SVC guard; the timer, interrupt and fault shells clear SHCSR.SVCALLPENDED when their entry ended a Job.
- *Assured now:* Kani `svc_clear_pending_clears_only_the_pending_bit`; Lean `Sched/Stale*.lean`; the stress campaigns.

**K-11. The Budget account dropped the running segment at every timed event that was not the Job's own Budget event (2026-11-02).**
- *Found by:* the first WCET measurements: Critical_Sections measured as wrapped negatives.
- *What:* the charge point was taken only at the Job's own Budget event (R18.1).
- *Corrected:* every timed event charges the executing Job.
- *Assured now:* R18.1 as a contract of `timer_event`; `charge_point`'s contract (2026-12-05); Lean `Sched/ChargeHand.lean`, `ChargeRun.lean`, `ChargeMarks.lean`; the rig's cycle-attribution test.

**K-12. An Overrun was inferred as "already reported" from the account, so one was never judged (2026-11-05).**
- *Found by:* one stress run in which `log` completed above its Budget; bisected to one binary (33cb41c), reproduced to the cycle, and traced.
- *What:* when the account passed the Budget in a charge taken at another timed event, `budget_event` took the Overrun as reported; the Job ran on uncounted.
- *Corrected:* `Budget::reported`, set at the report and cleared with the account.
- *Assured now:* `Budget::inv` in the Kernel's invariant; `budget_event`'s contract; mutant `overrun-not-marked-reported`; the stress runs count completions above the Budget.

**K-13. A dispatch vector taken inside another dispatch stub's window returned to Thread mode with that exception active: UsageFault INVPC (2026-11-05 to 07).**
- *Found by:* one UsageFault of `control` in a short timing run; reproduced three times by the campaign of 2026-11-06 once the rig printed the fault record (RETTOBASE clear, the other Partition's dispatch vector active).
- *What:* about once an hour a higher dispatch vector preempted a stub between `cpsie i` and its return, or at its entry instruction.
- *Corrected:* in three steps. The first fix (the vector re-pends itself) was a livelock, shown by a witness build that widens the window (362,283 entries in 0.7 s). The return window is fenced with `cpsid f`. For the entry instruction, found when the records were refreshed, the vector is deferred and the preempted stub owes the unwind.
- *Assured now:* the witness build (`--defer-probe`: 189 occurrences handled in 180 s; with `--defer-nofix` the first fault at 141 ms); the rig step "dispatch deferrals"; Verus `arch_inv`; Lean `Sched/Late*.lean`, `Defer*.lean`, `NvicLate.lean`.

**K-14. A Partition's END_START shortcut survived the Kernel's stop task (2026-11-06).**
- *Found by:* the first coverage run of the stress configuration: after one restart of about ninety a transfer started again within 150 µs of the stop.
- *What:* the stop ends the transfer with an END event, and the shortcut the Partition had set turned it into a START (R17.6).
- *Corrected:* the stop clears the channel's shortcuts before the stop task.
- *Assured now:* the stop order proven in Verus (`stop_seq`, `dma_stop_partition`, 2026-12-04); the Application's probe after every restart on the rig.

### 1.3 Found by the audit of the evaluation branch (2026-11-13)

An audit of the branch `ironoxide-eval-v2` put every finding to two refutation attempts. None had been seen on hardware. Each fix is one commit with a mutant.

**K-15. The boot's clear of the PPI channels wrote CHENSET: all 32 channels enabled.** *Corrected:* the address of CHENCLR; boot check bit 14 reads CHEN back. *Assured now:* a Kani case against the datasheet address typed independently; the boot-check suite; the Lean register model.

**K-16. EasyDMA windows were mapped read-write to their owner, so the Kernel's mediation could be bypassed with `rsk::mmio::write`.** *Corrected:* such a window is mapped without unprivileged write; boot check bit 15. *Assured now:* `Layout::lemma_ro_window_not_writable`; mutants `ro-window-mapped-writable`, `layout-image-window-read-only`; attempt 9 of the isolation matrix.

**K-17. The EasyDMA tables of UARTE, SAADC, PWM and RADIO were wrong for a mediation that writes a byte length as the count.** *Corrected:* those classes have no mediated registers; an Application that owns one is rejected. *Assured now:* four conformance cases `conf-PR-29-mc-dma-*`.

**K-18. Any Endpoint role could report a rejected message against its peer and impose the peer Partition's fault response.** *Corrected:* a report is accepted only from the receiving role, over a validated upward edge, after a delivery. *Assured now:* `rejection_core`'s contract; `fault_of_recorded`; mutant `rejection-accepted-without-delivery`; conformance case `fi-R42-4-forged-rejection`. *Left by it:* the delivery mark is cleared by every re-initialization of the Endpoint, so a true report made behind one was refused as API misuse; that is K-38.

**K-19. A held Release's deadline event was disarmed when the previous Job ended, so the miss of the Job started from it was never logged.** Visible in a committed record (144 release overlaps against 136 logged misses). *Corrected:* the slot is kept while a Release is held. *Assured now:* the contracts of `job_return`, `end_top_release`, `end_mit_window`; mutant `job-return-disarms-held-deadline`. See K-22 for what this fix got wrong.

**K-20. One Kernel entry can end two Jobs; Kernel_Arch unwound one level and returned into the second Job's context. A second Job-ending entry in a stub's entry window overwrote the owed unwind.** *Corrected:* a level record names the Task below it and the epilogue chains; the topmost owed level is kept. *Assured now:* the invariant `arch_matches`/`arch_inv` on every entry core; Kani witness `one_timer_event_ends_two_jobs_…` and `arch_records_match_the_stack_over_kernel_entries`.

**K-21. Four more of the same audit.**
- END_JOB of an interrupt-bound Sporadic_Task left its source masked until the Partition's next restart. *Corrected* in `apply_response`; Kani `end_job_of_a_sporadic_task_ends_its_mit_window`.
- Kernel entries trusted the process stack pointer (a frame written with no upper bound, an SVC served on a frame never stacked, the stacked PC read unchecked). *Corrected:* `frame_in_stack`, `psp_in_stack`, a stack-violation event; three mutants; conformance cases `fi-R16-5-stack-*`; Lean `Sched/SvcFrameApart.lean`.
- An MIT violation on a raise or a send applied END_JOB to the released Task, not the executing sender. *Corrected:* `mit_violation` takes the offending Task; a Kani harness and a mutant.
- The safe state's loop was `watchdog_feed(); wfi` inside a Kernel-level handler: nothing could wake it and the watchdog reset the Target. *Corrected:* a busy wait between feeds; Kani `safe_state_feed_interval_is_inside_the_watchdog_reload`.

### 1.4 Found by proof work (November 2026)

**K-22. A Job that ended in time was reported as a Deadline miss when a deferred Release of its Task was held (2026-11-17).**
- *Found by:* trying to prove in Lean, on the extracted code, that the deadline slot is disarmed at a Job's end.
- *What:* K-19's fix kept the slot for any held Release. A deferred Release arms the slot only later, so until then the slot held the ended Job's deadline.
- *Corrected:* the slot is disarmed unless a Release is pending.
- *Assured now:* the deadline-slot invariant in Lean (`Sched/Deadline.lean`) and in Verus beside `inv`; Lean mutant `lean-code-job-return-keeps-the-deadline-under-a-deferred-release`.

**K-23. A Budget event could be served ahead of a pending dispatch (2026-11-14 and 15).**
- *Found by:* the Lean proof of Property 18: the run's condition "a Job takes its Budget event only when no Task is admitted" did not hold of the Kernel.
- *What:* the timer entry is at the Kernel level, above the pending dispatch.
- *Corrected:* a Kernel change (`Kernel::settle`): the Budget slot is disarmed at the entry that pends a dispatch, and the Overrun is found when the Job resumes.
- *Assured now:* `property18_kernel` in Lean; `Sched/Slots.lean` (the Budget-slot invariant).

**K-24. A frame address of 0 would have been read by the stub as "no dispatch" after the Kernel had started the Job (2026-11-13).**
- *Found by:* proving the assembly stubs against a machine model.
- *Corrected:* `irq_entry_core` refuses a zero frame before the dispatch.
- *Assured now:* mutant `dispatch-frame-zero`; the stub theorems.

**K-25. A send that was not accepted still took a slot (2026-11-16).**
- *Found by:* stating R40.4 as a postcondition, which failed to verify.
- *What:* `endpoint_send_core` counted the slot and then, when the slot's address could not be formed, returned "refused" with nothing copied: a message never sent that the receiver would have taken. Reachable only with an inconsistent table.
- *Corrected:* the channel is put back. The same on the receive side on 2026-12-04 (R39.4).
- *Assured now:* the postconditions of `endpoint_send_core` and `endpoint_recv_core`; `fifos_wf`.

**K-26. CONTROL.FPCA set by the stub's own floating-point push (2026-11-26).**
- *Found by:* the Lean proof of the stubs' machine code against an Armv7-M semantics.
- *What:* with automatic state preservation on, `vpush` at the head of the interrupt stub sets FPCA, which the stub models did not have.
- *Corrected:* in both stub models and the stub; the unused `rsk_timer_entry` stub, which had no Handler-mode guard, was removed.
- *Assured now:* `Sched/StubCode.lean` (every path of the linked stubs simulates the model); `cargo xtask stubs` compares each binary's stubs with the proven halfwords.

### 1.5 Found by the audits of 2026-11-29 and 2026-12-03 and the work after them

All found by reading unless noted.

**K-27. A stacking fault pending behind an entry that ended the Job was charged to the Kernel: safe state (high).** *Found by:* the audit, then measured on the rig with a witness build (`--stack-probe`). *Corrected:* every entry core that ends a Job discards a pending stacking fault. *Assured now:* the clause on six entry cores; the rig after the fix (six stack violations, each a Partition restart, no Kernel fault). *Corrected 2026-12-28:* this record claimed more than there was. The correction covered one case only, a stacking fault pending behind an interrupt's or a supervisor call's entry with its status still set; the clause is a ghost mark that the call sets whatever it writes; and the rig run was of that one case. The rest is K-37.

**K-28. The Budget event was armed from a stale reading of the time base.** *What:* only `intake` and `timer_event` moved the Kernel's reading; a Job dispatched or resumed in another entry had its event early (30 ticks in the host case). *Corrected:* every entry shell observes the time base before its core; the supervisor call's stack check too (2026-12-04); the handlers of last resort since 2026-12-06. *Assured now:* `observe`'s contracts; `push_event` states the logged instant is the reading; the Lean machines' `obs` step; host test `budget_event_reading.rs`.

**K-29. A dispatch whose frame does not fit was not a stack violation.** *What:* only a stack pointer outside the region was reported; a frame that did not fit was written, and in the chain case (another Partition's Job between) it was a Kernel fault into the safe state. *Corrected:* both are the Partition's stack violation. *Assured now:* `floors_at` in Verus; a host test of the chain case (not run on the board).

**K-30. The read of the time base wrote state an entry core held.** *What:* the 64-bit extension's two words were fields of `ArchState`, written through a second mutable reference. *Corrected:* a static of their own. *Assured now:* the extension proven (`Hw/TimeBase.lean`, `ExtendTotal`).

**K-31. The floating-point unit was configured after code that may use it.** *What:* LLVM may emit a VFP move for a 64-bit copy on the boot's earlier paths. *Corrected:* the configuration is the boot's first action; boot check bit 17 reads FPCCR back. *Assured now:* boot-check case 11 on the rig; a Kani harness.

**K-32. An overflow of the Kernel's main stack overwrote the Kernel's own data with no fault.** *What:* the stack was at the top of the Kernel's RAM with the data below it. *Corrected:* the stack is at the bottom of RAM, so an overflow faults; a lockup reset is boot check bit 18. *Assured now:* Link_Checker rule R16.5 and the Config_Checker's check of the initial stack pointer on each binary; boot-check case 12 on the rig (the lockup reset itself not shown: the probe prevents it).

**K-33. Smaller Kernel behaviours closed in the same weeks.**
- A build with more than 15 Partitions failed at the first dispatch into the sixteenth. Now refused by `Bound::validate` and by the Generator.
- A window below a Partition's RAM was refused only when it ended exactly at the RAM base. Now `wf` excludes any; `lemma_below_stack_faults`.
- A Release was made in the safe state by a slot of the entry that entered it, and later slots of that entry were still recorded and answered. Now `safe_state ==> no_release()` is a clause of the Kernel's invariant.
- The EasyDMA write service accepted any ENABLE value, which selects other serial modes. Now only 0 and the SPIM mode (`dma_enable_ok`).
- A transfer could be restarted over a reclaimed buffer. A new service, `SVC_DMA_DISARM`, zeroes the pointer and the count; the order in `reclaim` is proven.
- The supervisor-call number was decoded outside the verified code. Now `svc_abi` (2026-11-29).
- The reset handler's two raw-pointer loops and the restart's range search are verified code since 2026-12-06 (`boot_walk`, `fill_words`, `reinit`).

**K-34. A started Job found another Job's values in its registers (recorded 2026-11-13, corrected 2026-12-10).**
- *Found by:* the proof of the stubs against a machine model (plan 5.17, item 3), which stated what each register holds at a dispatch. Recorded then and not changed: no requirement spoke of registers.
- *What:* a dispatched Job started with R5 to R7, R9 to R11 and S0 to S31 as the preempted Job left them, possibly another Partition's, with an address of the Kernel's main stack in R4 and an EXC_RETURN value in R8; and a Job with no floating-point context resumed with S0 to S31 and FPSCR as the Jobs that had preempted it left them. Code that conforms to the Profile cannot read a register it has not written; a Partition running arbitrary machine code could.
- *Corrected:* requirement R16.11 (added on the user's decision), and R6.6 and PR-31 amended to allow the one write of zero to FPSCR (Profile 0.7). The dispatch path of `rsk_irq_entry` zeroes R4 to R11, S0 to S31 and FPSCR before its exception return; `rsk_unwind` zeroes S0 to S31 and FPSCR when the context it resumes has no floating-point context.
- *Assured now:* Verus, `theorem_irq_stub` and `theorem_unwind` (`regs_cleared`, `fp_cleared`) with four mutants; Lean, the stubs' machine code on the Armv7-M model (`dispatch_starts_clean`, `unwind_resumes_clean`, `Sched/StartClean.lean`) with four mutants; the Link_Checker allows an FPSCR write only once in each of the two stubs (unit test); `cargo xtask stubs` ties a binary's stub words to the Lean code. On QEMU, by hand (`proofs/aeneas/diff/startclean.py`): every register judged was zero at 30 starts and 29 resumptions of the new demo image, and not at any of the 30 starts of the image built before the change. Not measured on the board. The return of a Kernel entry to the Job it interrupted restores nothing of S0 to S15 when that Job has no floating-point context; R16.11 therefore forbids any floating-point instruction in Kernel code outside the two stubs, and the Link_Checker reports one (none in 48 images built before the rule).

**K-35. A Budget event came late after a withdrawn dispatch (2026-12-16).**
- *Found by:* reading `Kernel::settle` while proving the Budget event held back for a waiting dispatch. Reproduced on the host before the correction: 1,012 ticks where 1,000 was due. Not seen on the board.
- *What:* the entry that pends a dispatch disarms the executing Job's Budget event. When a response then dropped that Release before the vector was taken, the event was armed again from the Job's remaining Budget at its last charge. An intake takes no charge, so the cycles run since were not subtracted: the event, and the report of an Overrun, came late by them. The account itself was right, and the next charge counted them.
- *Corrected:* `settle` keeps the disarmed event in its slot (`Slots::hold`) and arms it again as it was (`Slots::restore`).
- *Assured now:* Verus, `settle`'s contract, with three mutants; Lean, `withdrawn_event_restored` (`Sched/Withdrawn.lean`) on the extracted code, with one mutant, and `held_or_put_back`, `withdrawal_restores` and `entries_leave_slot` (`Sched/HeldEvent.lean`), by which no entry in between touches the slot, with three; a host test (`a_withdrawn_dispatch_leaves_the_budget_event_where_it_was_r18_2`, rsk-loom). Not run on the rig.

**K-36. An interrupt source's event after the operating duration left its vector enabled (2026-12-20).**
- *Found by:* reading (the audit of 2026-12-20, H6), then the entry cores run on the host with the demo's configuration. Not seen on a board.
- *What:* `Bound::intake` did nothing for an event later than the operating duration and recorded no mask, where `timer_event` and `observe` read such a time as the end of the duration. The entry then cleared the pending bit and enabled the source's vector again. The source's Task is never released after the duration, so nothing clears the source's event: the vector pends again at once. Intake vectors and the time base are at one level, so the lower exception number is taken first. On the nRF52840 configurations of the demo and of the pacemaker the source (IRQ 6) is below the time base (IRQ 8), and one event of the source after the duration, before the timer entry of its end is taken, could keep that entry from running: no safe state, and by reading no watchdog feed either. On QEMU the time base has the lower number.
- *Corrected:* `Bound::intake` takes an event after the operating duration in at the duration's end, as the other two do. The Kernel logic then makes no Release (its Job could not complete within the duration, R10.1 read with R9.9) and leaves the source masked (DD-06), so the entry leaves the vector disabled. A Release_Signal raise and an Endpoint send that releases go through the same function, so after the duration they too are taken in at its end (by reading; the test covers the interrupt's entry).
- *Assured now:* Verus, `spec_intake_of` restated (the outcome of the Kernel logic's intake at the given instant, or at the duration's end when the instant is later; before, "unchanged" in the second case); Lean, the regenerated translation and `bound_intake` (`Sched/Endpoint.lean`) with the lemmas over it; a host test on the entry cores (`an_intake_after_the_operating_duration_leaves_its_source_masked`, `arch/cm4/chain_test.rs`): at 5,000,000, 5,000,001 and 6,000,000 ticks the vector is left disabled, the source masked, no dispatch pended, and the next timer entry enters the safe state. One mutant (`intake-late-event-at-the-given-instant`). Not run on the rig; the flight binaries change.

**K-37. A Job that faulted with no room on its stack left its second fault pending: the next context was charged, with no Job below the Kernel, and the system entered the safe state (high; 2026-12-28).**
- *Found by:* reading (the audit of 2026-12-22, H3), then two fault-injection builds of the demo on QEMU. Not seen on a board.
- *What:* a Job that faults where its exception frame does not fit raises two faults at once, its own UsageFault or BusFault and the MemManage fault of the entry. The processor enters one handler and leaves the other fault pending in SHCSR. The handler ends the Job, and `stacking_fault_discard` was to drop the other fault. It did not: it cleared the pending MemManage only, and only where it read CFSR's stacking bit set, and the three fault handlers clear CFSR before their core. Nothing cleared a pending UsageFault or BusFault at all. The fault left pending was taken on the context that ran next: a Job of the same Partition, or the Kernel, which is the safe state. One Partition's fault stopped every other (R14.3, R14.9, R16.4). The correction of K-27 had covered the one case in which the status is still set.
- *Corrected:* the driver clears the three pending faults (SHCSR bits 12 to 14) in one write and the whole of CFSR, and asks no status. Its callers are unchanged: `svc_of_ended_job_core`, which every entry core that can end a Job calls last and which first clears a pending supervisor call, and the supervisor call's stack check.
- *Assured now:* on QEMU, the conformance cases `fi-R16-4-usagefault-stack-bottom` and `fi-R16-4-busfault-stack-bottom` (before: the Job's MemManage, a fault of the Kernel, the safe state; after: one fault of `log`, the scripted end). On the host, four tests on the entry cores over a register file with CFSR's write-one-to-clear rule (`a_second_fault_of_an_ended_job_is_discarded_with_no_job_below` and three more in `arch/cm4/chain_test.rs`), both faults in both orders; three fail on the old driver. Verus, the driver's contract; Lean, `stacking_fault_discard_clear` of the compiled driver and `ended_job_no_fault_pending` of the compiled `svc_of_ended_job_core` (`Sched/EndedJobFaults.lean`): after an entry that ended a Job, bits 12 to 15 of SHCSR are clear and CFSR is zero. Kani, `stacking_fault_discard_leaves_no_fault_pending`, on a simulator that until now kept the value written to CFSR and so hid the case. 17 mutants. Not run on the rig: two witness builds exist for it (`--stack-probe usage|bus`); the flight binaries change.

**K-38. A receiver's true report of a rejected message was API misuse when the Endpoint had been re-initialized during its validation: a lower Partition's fault got a higher Partition its fault response (high; 2026-12-28).**
- *Found by:* reading (the audit of 2026-12-22, H6), then a run of the entry cores on the host. Not seen on a board.
- *What:* the Kernel accepts a report of a rejected message only where a delivery is marked (K-18). Every re-initialization of the Endpoint clears the marks: the stop or restart of a Partition that holds a role, a Protocol-violation report, an accepted rejection. A receiver that was preempted while it validated, and whose Endpoint was re-initialized meanwhile, then reported the invalid message it had been given, and the report counted as API misuse: its Partition got its fault response (the demo's part2: a restart) for a correct report, on a fault of another Partition, also one of a lower level (R14.9, R42.4).
- *Corrected:* `rejection_core`: over a validated edge, a report with no delivery marked and the reporting role's peer-state flag set is void. Nothing is recorded, no one is faulted, no state changes; the role's next operation returns the peer-state change. With no delivery and no flag the report is API misuse as before, and so is any report over an edge the role does not validate. In the void case the rejected message is not recorded against the sending Partition: the session it belonged to is over, and the log holds the event that ended it.
- *Assured now:* on the host, three tests on the entry cores (`a_rejection_behind_the_senders_fault_is_void_and_the_receiver_goes_on`, `a_rejection_behind_another_roles_violation_report_is_void`, `a_forged_rejection_is_still_api_misuse_and_a_true_one_still_the_senders_fault`, `arch/cm4/chain_test.rs`); the first two fail without the correction. On QEMU, the conformance case `fi-R42-4-void-rejection` (before: API misuse of `filter` and a restart of part2; after: neither), in which the re-initialization is staged by the receiver's own Protocol-violation report. Verus, the contracts of `rejection_core` and `report_served`. Lean, the regenerated translation and `rejection_core_sh` (`Sched/Script.lean`). Eight mutants. Not run on the rig; the flight binaries change.

**K-39. Pins had no owner: a Partition that owned an SPI peripheral could connect it to another Partition's pins (high; 2026-12-29).**
- *Found by:* reading (the audit of 2026-12-22, H7), then a run of the entry cores on the host. Not seen on a board; the electrical result was never observed.
- *What:* a Partition's view maps its EasyDMA peripheral read-only, and the Kernel writes the peripheral's other registers for it (`dma_write_core`). The service refused the pointer, count and list-mode registers and checked the value of ENABLE; a pin-selection register took any value. The owner of an SPIM could connect its clock or data output to any pin of the chip. In the pacemaker `comms` (level C), with 42 where its code writes 28, would have driven P1.10, the atrial pace pin of `therapy` (level A), and nothing was reported (R16.1, PR-29).
- *Corrected:* pin ownership, on the user's decision; R15.8 and R17.8 are new. A Partition declares its pins (`pins = [..];`). The Generator refuses a pin the Target has not, a pin listed twice and a pin of two Partitions, and puts the Partition's pins into each of its channel records (`DmaCfg::pins`); the Config_Checker checks the two rules on the Task_Model. `dma_write_core` writes a pin-selection register (offsets 0x508 to 0x514) only with a value that disconnects the signal or names a pin of the record (`dma_pin_ok`); anything else is refused before any write, as the Partition's spatial violation.
- *Assured now:* on the host, four tests on the entry cores (`a_pin_selection_of_a_pin_the_partition_does_not_declare_is_refused` and three more in `arch/cm4/chain_test.rs`); two fail without the check. On QEMU, the conformance case `fi-R17-8-undeclared-pin` (before: no violation recorded; after: one, of part2). Verus: the contracts of `dma_write_core` and `dma_pin_ok`, the supervisor call's statement (`svc_served`), and the Generator's `pins_ok` inside `owned`. Lean: `dma_pin_ok_iff` and `dma_write_core_undeclared` of the compiled functions (`Sched/PinOwned.lean`). Generator and Config_Checker unit tests, the read-back of the emitted table. Twelve new mutants, and the three on the acceptance line moved. Not run on the rig; every generated table and the flight binaries change.
- *Left:* a Partition that holds the GPIO block or the GPIOTE in a window of its own drives every pin without the Kernel (the demo's part1, the pacemaker's `therapy`). Stated in the requirements' scope note, the design (implementation note 13) and `docs/partitioning_argument.md`.

**K-40. A lock served right behind the entry that released a higher Task left the Job without a Budget event (high; 2026-12-29).**
- *Found by:* a randomized run of the entry cores on the host (the audit of 2026-12-22, H4). Not seen on a board; the order itself (an interrupt taken between an `svc` instruction and its handler) was seen there for another call.
- *What:* an entry that admits a higher Task disarms the executing Job's Budget event for the dispatch (`settle`). The lock's branch of `svc_core` wrote BASEPRI and did not call `apply_core`, the only service that changed the selection without it. A lock served next that raised the System_Ceiling to the admitted Task's Priority masked the Task again, and the Job went on in its Critical_Section with no Budget event until some other timed event: the audit's run reported the Overrun after 760,064 cycles against a Budget of 12,500 (R18.2; the blocking bound of the analysis).
- *Corrected:* the lock's branch ends with `apply_core`, as the unlock's does. `settle` arms the Budget event again, at the instant it had, when no Task is admitted.
- *Assured now:* on the host, `a_lock_behind_the_release_of_a_higher_task_keeps_the_budget_event` (`arch/cm4/chain_test.rs`), which fails without the correction, and two tests of the neighbouring orders. Verus: `Kernel::settle`'s clause `budget_covered`, carried by `apply_core` and stated by `svc_core` of a lock and an unlock. Two mutants (`svc-lock-leaves-the-budget-event-disarmed`, `settle-arms-no-event-for-a-job-that-goes-on`). Lean: the regenerated translation and the restated call order of a lock (`svc_core_sh`, `svc_lock_calls`). Not run on the rig; the flight binaries change, and Δ_lock_in is to be measured again.

**K-41. The first Releases were late by the rest of the boot (medium; 2026-12-30).**
- *Found by:* reading, the audit of 2026-12-22 (M6), from the rig's table: 17,999 Releases recorded against 18,000 Jobs for each Task. The lateness was computed from the machine code of the pacemaker's reset path, not measured.
- *What:* `boot_core` started the time base, and Releases were enabled by `start_core`, after the rest of the boot, the checksum over the PPI channels and the Partitions' Init. A Release with a nominal instant inside that stretch was made at the enabling, later than J_rel after its instant (about 9,800 cycles against a J_rel of 7,642 to 9,222 on the pacemaker, by the audit's count). Property 18's premise on the jitter did not hold of the first Releases. No deadline was at risk.
- *Corrected:* the start's shell starts the time base as its last step before `start_core`. R9.1's sentence on where instant 0 lies was amended on 2026-12-30 on the user's word (the audit's M53): the start of the time base, immediately before Releases are enabled.
- *Assured now:* Verus: `boot_core` and `boot_shell` leave the time base as they found it, `start_shell` and `reset_shell` return with it running. Mutants `boot-core-starts-the-time-base`, `start-shell-leaves-the-time-base-stopped`. Lean: `reset_bracket` restated with the time base's start inside the reset path's section. The demo and the pacemaker on QEMU pass. Not measured on the rig.

## 2. The Hardware_Model, the Target tables and the layout

**HM-1. The model's minimum compare distance was wrong (HW-12; 2026-11-02).**
- *Found by:* the rig's Hardware_Model differential test: compares written 0 to 7 ticks ahead never fired, 8 and more always did.
- *What:* the model said 2 ticks.
- *Corrected:* 16.
- *Assured now:* the differential test (15 rules, all matching on 2026-12-06).

**HM-2. SPIM's list-mode registers were mis-addressed in the Target table (2026-11-02).**
- *Found by:* inspection while preparing the EasyDMA isolation cases.
- *What:* 0x53C and 0x54C are the read-only AMOUNT registers; LIST is 0x540 and 0x550.
- *Corrected:* in the table.
- *Assured now:* the isolation suite's EasyDMA cases; the Config_Checker's own table of register blocks (2026-11-29); boot check `dma_windows_ok`.

**HM-3. Two register-address guards were too wide (2026-11-06).**
- *Found by:* restructuring the register path for Kani (one leaf that differs between flight and host).
- *What:* `nvic_*` took `n.saturating_sub(16)` as the line, so an exception number beyond the arrays would have reached the SCB; `dma_program` admitted any word of the PPB.
- *Corrected:* `irq_of` refuses; the guard is the channel's own registers.
- *Assured now:* Kani `uj_001_mmio_addresses_valid` and `apply_every_action_is_total`; both defects are registered Kani mutants and are killed.

**HM-4. Job wrappers were placed in Kernel code (2026-10-29).**
- *Found by:* the MPU on the board: an instruction access violation at each release of `echo` and `pulse`. QEMU never faulted.
- *What:* small wrappers were inlined across crates into the system crate's object and linked into `.kernel.text`. The Link_Checker's R16.3 check reports exactly this, but the job had not run it on that binary.
- *Corrected:* the Generator emits `#[inline(never)]` on every Job wrapper.
- *Assured now:* the Link_Checker runs on every flight and rig binary.

**HM-5. The stub model's supervisor call kept the process-stack frame where the service writes the reply (2026-12-06).**
- *Found by:* reading, while composing the stub's machine code with the exception entry (2026-12-03); corrected on the user's approval.
- *What:* `call_svc` in both stub models did not write the reply word of a Job's frame when the frame lay above the main stack pointer.
- *Corrected:* in the Verus and Lean stub models, with a premise that the frame overlaps neither the pushed words nor the records.
- *Assured now:* the premise is proven from the layout in Lean for each of the fourteen configurations (`Sched/SvcFrameApart.lean`, `stack_apart`). Two suppositions remain (section 8).

**HM-6. Three disagreements between the Lean Armv7-M model and two emulators (2026-11-30).**
- *Found by:* a differential test of the model against Unicorn and QEMU (`proofs/aeneas/diff`, run by hand).
- *What:* SP written without its alignment rule, the exception return adding 4 where the manual ORs bit 2, and S0 to S15 at an entry. None in a case a stub executes. Earlier (2026-11-26) the model's decoders accepted encodings the manual gives as UNPREDICTABLE.
- *Corrected:* in the model; the decoders refuse those encodings.
- *Assured now:* every one of QEMU's 15,604 handler states agrees; 243,049 encodings agree with LLVM's disassembler.

**HM-7. The Lean machine's `vmsr` wrote the reserved bits of FPSCR (2026-12-10).**
- *Found by:* the differential test against Unicorn and QEMU, run on the two instruction forms the day they were added to the model.
- *What:* the rule was the manual's pseudocode line, `FPSCR = R[t]`; a Cortex-M4 implements fourteen bits of the register and ignores a write to the others. The model disagreed with both emulators whenever the register written held one of the others (1,103 of 1,763 states on Unicorn, 272 of 400 on QEMU). No statement was wrong by it: the stubs write zero.
- *Corrected:* the rule keeps the implemented bits (`0xF7C0009F`); the simulation lemma is for a register that holds zero.
- *Assured now:* the two forms agree with both emulators on every state of the normal classes (52,178 states on Unicorn, 1,680 on QEMU); two mutants of the test's self-test and one registered proof mutant. Known and not modelled: a floating-point instruction that creates a context loads FPSCR from FPDSCR; the model leaves FPSCR there, and the theorems read it only after the `vmsr`.

## 3. The Partition API (`rsk`) and its macros

**API-1. A Partition static with a non-zero initial value was zero at run time (2026-11-02).**
- *Found by:* a new compile-time check, at once: the isolation configuration declared `0xFFFF_FFFF` as a "not written" mark that was never in memory, so the rig's HW-10 row accepted an unwritten record.
- *What:* Partition data is placed in a no-load section and zeroed.
- *Corrected:* a state's initial value must be all zero bytes with no padding (`all_bytes_zero`).
- *Assured now:* compile-fail member `api_static_nonzero`.

**API-2. `DmaBuf::reclaim` and the lent flag (2026-11-23 to 2026-12-04).**
- *Found by:* the pacemaker on the board (finding B25: an idle, enabled SPIM gives no STOPPED event, so the buffer stayed lent); the audit of 2026-12-03 (the lent flag could be cleared by overwriting or swapping the `DmaBuf`; `DmaChannel::generated` could be called by Task code with another address).
- *Corrected:* a Task no longer holds `&mut DmaBuf` (`DmaCell`, `DmaRef`); the Profile_Lint refuses `generated` in Application code; the Kernel's disarm service (K-33). B25 itself was worked round in the pacemaker, and rsk was not changed for it.
- *Assured now:* `rsk` proven in Verus against `svc_abi`; the stop order in `reclaim` (`stopped_in_order`); two Kani harnesses with a double that applies the register write.

**API-3. A Resource's or a Task's cell was reachable past the lock (audit 2026-12-03, high).**
- *What:* the generated cells were public statics (R8.6).
- *Corrected:* the cells are private to the Job wrappers' module; a read-only `PeekCell` is exported for the safe state.
- *Assured now:* the compiler. (Three pacemaker rig scripts that read the cells by their old names broke silently: RG-9.)

**API-4. `derive(rsk::Plain)` accepted padding, and `RoleSlot` allowed two mutable borrows (audit, closed 2026-12-04).**
- *What:* a `#[repr(C)]` message type's padding bytes crossed the Partition boundary undefined; a closure given to `RoleSlot::check` could store into the slot it was reading.
- *Corrected:* the derive asserts that the size is the sum of the fields and refuses generics; the slot's methods take `&mut self`.
- *Assured now:* compile-fail fixtures `api_plain…` and `api_reentry`; `RoleSlot`'s Verus contracts.

**API-5. Smaller ones (audit lows, 2026-12-05).** `rsk::bounds` accepted a loop bound naming a parameter or a local (now a constant assertion, a compile error); the isolation matrix's address arithmetic could overflow (now wrapping, proven by the App_Prover; at most 255 Partitions required).

## 4. The build-time tools

### 4.1 Generator

**GEN-1. A cyclic wait between two sporadic Tasks passed every Protocol theorem (2026-11-08).**
- *Found by:* an independent review of the deadlock-freedom proof (finding 3): two Tasks each released by the other's message are never released.
- *Corrected:* a Generator rule on message-released Tasks (A-P7, A-P8).
- *Assured now:* `own_v` (the acceptance predicate, proven in Verus); a Generator test.

**GEN-2. The role modules numbered states in reverse branch order (2026-11-08).**
- *Found by:* the verification job's Target build.
- *What:* the flattening built a state's label list tail first.
- *Corrected:* the projection's branch order. Later (2026-11-21) the role operations are read from verified tables (`role_ops`), where a failed search had answered state 0.
- *Assured now:* `theorem_two_role_automaton…`; the role API's App_Prover contracts on labels.

**GEN-3. Wrong accepts closed by the audits (2026-11-29, 2026-12-03, 2026-12-05).**
- A Task that raises another Partition's Release_Signal was accepted and given index 255, which the Kernel refuses at every raise.
- `log_capacity`, an Endpoint's `capacity` and `payload`, and `mit_threshold` were taken modulo 2^32.
- A chain's deadline below a tick became no deadline; beyond the counter's range it was a panic.
- Three name clashes were left to the compiler; `init_arena` of any size was accepted and had no effect.
- A chain's hop against the flow of its Endpoint was accepted; a chain over the later of two Endpoints could not be declared.
- The generated system crate did not compare its configuration image with `CONFIG`.
- *Corrected:* each is a refusal in validation (the last a compile-time comparison); a hop may name its Endpoint.
- *Assured now:* clauses of `own_v` and `derives_v` with mutants (`own-chain-against-the-flow-of-its-endpoint`, `derives-hop-not-the-named-endpoint`, …); one test each.

### 4.2 Config_Checker

**CC-1. The first job step checked no binary (2026-10-23).** It matched a package id against a name and found nothing. *Corrected* the same day. *Assured now:* a step that did not run is `inconclusive`, never a pass (VJ-1).

**CC-2. Crashes and wrong answers on a malformed Task_Model (2026-11-13).**
- *Found by:* proving the recomputation core in Verus.
- *What:* a Priority above 8 underflowed, a `size_log2` of 64 overflowed a shift, a base near the top of the address space overflowed. None reachable from a model the Generator emits.
- *Assured now:* the proof (`rsk-confcheck`, 199 verified on 2026-12-04).

**CC-3. Recomputations that disagreed with the Generator.**
- The lock stack of an Application with no Resource: expected 0, found 1 (2026-11-16; the stimulus Application was refused).
- Three timer slots per Task expected where a discarding Sporadic_Task has no release slot (audit 2026-11-29).
- The Endpoint storage was looked for under the P1 demo's crate name only (pacemaker finding B27).
- *Corrected:* each in the checker.
- *Assured now:* `tables_v::slot_plan` (proven, two mutants); a Generator-to-Config_Checker test with a discarding Task.

**CC-4. Things no tool read (audits).** The Task_Model was not validated against its schema before use; an Endpoint image that could not be read counted as absent; the linker's zero table, the reset handler's copy table, the vector table's order and the windows' placement were unchecked; a missing stack-bounds file was not an error. *Corrected:* each is a check or an error. *Assured now:* `init_table_check`, `check_data_table`, `storage_placed_ok`, `storage_apart_ok`, the schema walk; unit tests.

### 4.3 Link_Checker

**LK-1. Direct recursion was never reported (2026-10-23).** *Found by:* the conformance suite. The call graph dropped self edges. *Assured now:* conformance case for PR-17.

**LK-2. The indirect-call rule rested on coincidence, twice (2026-10-23, 2026-11-18).**
- *Found by:* the demo's seventh Task; later the campaign of 2026-11-18, when the isolation build's fetch probe lost its only candidate.
- *What:* candidates for an indirect call were function addresses found as data words; the only ones were words that happened to equal an address. Function tables in a Partition's code section were not read.
- *Corrected:* Kernel code has no indirect call site; `embedded_words` reads the table sections; `targets_v.rs` (2026-11-29).
- *Assured now:* `targets_v` in Verus; the isolation suite's fetch probe.

**LK-3. The Kernel's stack room was miscounted in rig builds (2026-11-02).**
- *Found by:* the first measurement runs dying within a second (an escalated BusFault): 776 bytes left against a worst case of 3,564.
- *What:* the tool's room did not account for the no-init records in the Kernel's RAM.
- *Corrected:* the room is what the sections leave; since 2026-11-29 the Kernel's RAM is taken from every allocated section.
- *Assured now:* the Link_Checker on every rig build; stack painting on the rig (`cargo xtask hil --stack`).

**LK-4. The decoder misread stack-pointer instructions (2026-11-26 and 27).**
- *Found by:* a Lean comparison of the decoder with the Armv7-M semantics (two defects); the campaign of 2026-11-27 (the third).
- *What:* `vpush`/`vpop` with the D bit set were read as moves; four data-processing patterns did not test bit 15, so a far branch could be read as a stack change; `sub sp, sp, #const` with the constant's top bit set was not read at all, which is how a frame of a kilobyte or more is allocated. The pacemaker's `therapy` bound was reported as 3,224 bytes where it is 15,864.
- *Corrected:* every encoding is read; an instruction that can write SP in a form the decoder does not read fails the build.
- *Assured now:* `Tools/LinkThumb*.lean` (the compiled decoder against the instruction semantics, no encoding excepted); stack sizes raised where the true bound exceeded them.

**LK-5. Jump tables were decoded as instructions, and a write of the PC could go unread (2026-11-27, 2026-12-03).**
- *Found by:* proving the tool's flow certificate; the audit.
- *What:* a `tbb` table's bytes were decoded as code; `mov pc, Rm`, `add pc, Rm` and loads to the PC were not branches, so the walk fell through.
- *Corrected:* the body is walked from the entry with a checked certificate of flow and stack heights; a body with an unread PC write has no certificate.
- *Assured now:* `flow_v::flow_ok` (Verus), `Tools/LinkFlow.lean`, `Tools/LinkPcUnread*.lean`.

**LK-6. Smaller ones.** The main-stack bound did not count a handler preempting a handler (2026-11-26) or the alignment word of a frame stacked at an arbitrary instruction (2026-12-06); `bx Rm` in Kernel code outside the two return stubs was not a violation; the scan of `Reset` before `cpsid i` did not know `mov.w` (campaign 2026-12-04). Each corrected with unit cases.

**LK-7. The main-stack bound had no term for the reset handler under nested handlers (2026-12-15).**
- *Found by:* joining the bound to the Lean model of the main stack (`Sched/WorldRoom.lean`).
- *What:* the idle activity runs inside `Reset`, which never returns, so what the reset path holds lies below every handler for the whole run. The first case of the bound covers it (its worst entry is taken over the reset handler too); the case of nested handlers took the worst handler without it. Several rig builds had only 112 to 272 bytes between the bound and their main stack. The builds that fly had more than 23,000. No overflow was seen: the largest use measured is 1,148 of 4,712 bytes.
- *Corrected:* the nested case counts the reset handler's whole usage, which bounds what it holds at any instant, the start included (`bound_v::msp_nested`, Verus; `msp_value_spec`, Lean). The rig builds got 3 KiB more main stack: the diagnostic trace ring holds 256 entries instead of 512.
- *Assured now:* every rig build was built and passes the check, with at least 1,272 bytes of room. No rig run was made.

### 4.4 Analyzer

**AN-1. No term for the timer work of lower-Priority Tasks (2026-11-14).**
- *Found by:* the Lean work on Property 18, when charging overheads where the Kernel spends them.
- *What:* the timer entry runs above every Task, so a lower Task's timed events take time from a higher one.
- *Corrected:* terms for those events and for housekeeping; on 2026-11-15, their entries' jitter too.
- *Assured now:* `terms.rs` in Verus; `terms_for_spec` and `analyse_all_spec` in Lean on the compiled code; Property 18 in Lean.

**AN-2. Three kinds of Kernel entry cost nothing in the analysis (2026-12-01 to 04).**
- *Found by:* lifting the stale-stub run to the machine level.
- *What:* a deferred dispatch vector's entry, a dispatch vector taken a second time, and a stale supervisor call.
- *Corrected:* a deferral term (2026-12-02), a second Δ_dispatch in O_i (2026-12-04, R29.3 and R29.4 amended), the stale call measured as an entry kind of its own.
- *Assured now:* `spec_od`/`spec_oe` in Verus; the run-level Lean theorems. The machine-level counts are not proven (section 8).

**AN-3. Wrong accepts and wrong inputs (audits).**
- A Task_Model whose Endpoint spans cores was accepted (2026-11-21, found by reading for the requirements evidence).
- The housekeeping period was a constant at 4 cycles per tick, not the Task_Model's clock (2026-11-29).
- A measured record of another configuration's build was taken; of two records for one item the first was taken, not the largest; several timing files carried only the last one's label (2026-12-03).
- A missing record or a WCET above its Budget ended as REJECTED where the requirements say FAIL (2026-12-06).
- *Assured now:* `front_v` and `copy_v` in Verus (`check_inputs`, `ties`, `repeated_records`, `merged_label`, `shortfalls`); one test per rule in `tests/rules.rs`.

**AN-4. The UPPAAL export had never been checked and was wrong (2026-10-26, 2026-11-14, 2026-11-21).**
- *Found by:* an audit of the export; then the first run of UPPAAL itself; then two possible misses examined.
- *What:* a preempted Task was never resumed (first audit). Nothing forced an eligible Task to start, so a deadline miss was reachable in all 50 models, the 11 the Analyzer passes included; the stopwatches were declared for the statistical checker and crashed `verifyta`. Later, a Job at its deadline was judged missed on the wrong bound.
- *Corrected:* export versions 3 and 4.
- *Assured now:* the corpus report (run on demand since 2026-11-21; not rerun since).

**AN-5. A chain with a Sporadic receiver passed with a bound that does not hold (2026-12-29).**
- *Found by:* the audit of 2026-12-22 (H9), two reviewers independently; a run gave PASS at 122.4 ms against 130 ms for a chain whose second message waits 200 ms.
- *What:* since 2026-12-21 (the closing of M9 of the audit before) the Analyzer took a Sporadic receiver's MIT ceil(k / r) times where the channel can hold more messages than a Job takes. That supposes a Release per MIT while messages wait. The Kernel releases such a Task on a send only, so a message left over waits for the next send. The rule stood in R41.4 and in a test. No chain in the tree had the shape.
- *Corrected:* a Sporadic receiver with k above r leaves the chain unbounded (`front_v::gap`, `Gap::LeftOver`); with k at most r its MIT is taken once. R41.4 amended on the user's decision; the test corrected.
- *Assured now:* Verus on `rsk-analyzer`; two mutants (`front-judge-bounds-a-sporadic-receiver-with-messages-left-over`, `front-judge-lets-one-message-be-left-over`); the rule test `r41_4_chain_bounds_follow_the_hops`.

### 4.5 Protocol_Checker

**PC-1. An unbounded stream was accepted with a bound of 1 (2026-11-08).**
- *Found by:* a search of 100,000 generated Protocols once the exploration was verified: 437 were accepted by the checker and refused by the verified side.
- *What:* a recursion in whose body a role takes no part was projected to `end` for that role, also when the body continued an enclosing recursion.
- *Corrected:* `collapse_vacuous`; the theory's projection uses the same rule (a difference between them, found the next day, made a merge undefined).
- *Assured now:* the search and an enumeration of 1,305,724 small Protocols agree; mutants `theory-flatten-any-peer`, `explore-without-deadlock-check`; the progress theorem in Verus and, for multiparty, in Lean on the compiled checker.

**PC-2. Smaller ones.** A dropped role state left a role blocked with no response (a Protocol violation now re-initializes its Endpoint, 2026-11-09). A label written with two payloads was accepted and the Generator took the first (2026-12-03). The six reserved words were accepted as names; channel bounds came from the unverified explorer; a choice's shape was not checked on every Protocol (2026-12-05). Each is now a refusal or a verified function (`channel_bounds`, `choice_shaped_x`).

### 4.6 Profile_Lint and the conformance suite

**LT-1. Code the lint did not read.** The pacemaker's Therapy_Partition until it was marked Flight code (PM-15); code under `not(feature = ..)` (2026-11-29); loops inside a macro's tokens and attributes on trait items, match arms and fields (2026-12-03). *Corrected:* each is read. *Assured now:* lint tests with added expectations; Clippy forbids the three deny-list lints so an in-source `allow` is an error.

**LT-2. The conformance runner accepted a case without its evidence (2026-12-05).** It did not require the restriction's identifier in a tool's output, and a compile-fail case could have no expected text. Two link mutations of the suite once found no symbol to alter (the compiler had folded `timer_core` into its caller) and so tested nothing. *Corrected:* required; `#[inline(never)]`.

**LT-3. A loop without an end passed in a Task body (2026-12-29).** *Found by* the audit of 2026-12-22 (H10). *What:* the lint admitted an empty `loop {}` wherever it stood, and the idle loop around `wait_for_interrupt` or `safe_state_idle` likewise; `if stuck { loop {} }` in a Task gave no finding, against R35.1, which has no such exception. No Application in the tree held one. *Corrected:* in Application and generated code such a loop is admitted only in a function that returns `!` (a system crate's safe state), and a function that is to return names no function of the Application that returns `!`, by name over every file of the run; the same inside `verus!`. The Kernel's code is judged as before. *Assured now:* two fixtures with exact expectations (`loop_never.rs`, `verus_loop_never.rs`), a test over three crates in one run, and the conformance case `conf-PR-16-ln-never`; the two fixture tests fail on the old lint with no finding at all. The match is by name, without types.

## 5. Proofs, models and statements

These are defects of the evidence, not of the flight code: a statement that was false, vacuous, or weaker than the document said. None changed a flight binary unless the entry says so.

**PF-1. Two mutants were "killed" by the solver's resource limit, not by a failed proof (2026-11-13).**
- *Found by:* the audit of the evaluation branch (its contested finding I), reading the kill logs.
- *What:* the mutants `lock-by-other-than-top` and `dispatch-below-ceiling` ended in a resource-limit error. A proof that runs out of resources says nothing about the mutated code.
- *Corrected:* the lemmas were restructured so that both mutants fail a named postcondition.
- *Assured now:* since 2026-12-03 the mutant judge asks for the prover's refusal mark, so a run that ends any other way is not a kill (VJ-5).

**PF-2. The plan stated facts as proven that were held by inspection (2026-11-13).**
- *Found by:* the same audit.
- *What:* the model's pending set, exception priorities and loaded MPU view appeared in no contract; "PRIMASK is held through the entry" was wrong as written; several counts in the plan did not match the tree.
- *Corrected:* `arch_inv`, `boot_vector_ok` and `vectors_applied` were stated and proven, with mutants; the plan's sentences and counts were corrected. The supervisor call runs at the Kernel's level, not under PRIMASK, and the plan says so since 2026-11-22.
- *Assured now:* the Verus proofs of those clauses and their mutants in `docs/proof_mutations.toml`; `cargo xtask reqdoc --check` fails when a cited contract's text changes.

**PF-3. The first verified Protocol acceptance was stricter than the checker it described (2026-11-08).**
- *Found by:* a randomized search written for the purpose (`r41_3_search.rs`), which found `rec X { D(u32): d -> b; rec Y { continue X } }`: accepted by the checker, refused by the specification.
- *What:* the specification of acceptance did not follow a `continue` through a nested `rec`.
- *Corrected:* the specification; the certificate (R41.3) is proven against the corrected one.
- *Assured now:* the search stays as a test; the Verus proof in `rsk-protocol/progress.rs`; since 2026-11-15 the Lean theorem on the extracted checker (`accept_multiparty_progress`).

**PF-4. A Lean precondition that no configuration with a discarding Sporadic_Task satisfied (2026-11-19).**
- *Found by:* instantiating the theorem for a generated configuration.
- *What:* `CfgOk` asked for a release slot below the slot count for every Task. A discarding Sporadic_Task has none (255), so the theorem was vacuous for such configurations.
- *Corrected:* the clause is conditional on the Task having a slot.
- *Assured now:* `CfgOk` is proven per generated configuration (`TabOk`, 2026-12-03), so an unsatisfiable clause fails the build.

**PF-5. "Every table accessor returns" was false of the generated tables (2026-11-20).**
- *Found by:* the Lean proof of totality for the entry cores (Property 21).
- *What:* four accessors index with their argument and so fail out of range; the Verus proofs trusted `Tables` to return for every argument (`TabT`).
- *Corrected:* `TabT` asks for a return only in range, and the cores are proven to call in range.
- *Assured now:* the Lean totality theorems assume only `HwT`, `TabT` and `IsBoundT`; the `Tab` library proves `TabT` of the generated tables.

**PF-6. `TabOk.vec_bind` was false of every generated configuration (2026-12-02).**
- *Found by:* trying to prove `TabOk` for one configuration.
- *What:* the clause was stated of every 8-bit identifier; `dispatch_vector` answers 0 outside the Tasks.
- *Corrected:* bounded to the Task count; then proven for each configuration (2026-12-03).
- *Assured now:* the per-configuration proofs are part of `lake build`; a table mutant recipe is registered.

**PF-7. `Taken` was false in the entry-instruction window (2026-11-29).**
- *Found by:* deriving `Taken` from the pending-bit machine (`NvicPending`) instead of assuming it.
- *What:* with an exception taken at a stub's entry instruction (the window of K-13), the state the entry finds does not satisfy `Taken`, and the run had no transition for the deferred dispatch. Property 18 did not cover that window.
- *Corrected:* the window is proven at run, Kernel-function and machine level, with the pending-bit invariant through it (`Sched/Late*.lean`, `Deferred.lean`, `NvicLate.lean`, 2026-11-30); the deferred vector is charged (`Defer*.lean`, 2026-12-03) and the Analyzer has the term (AN-2).
- *Assured now:* those theorems; `FollowsLate` and the hardware premises stay assumed and are listed in `docs/proofs_and_assumptions.md`.

**PF-8. The `Follows` hypotheses were unsatisfiable, so the machine-level Property 18 theorems were vacuous (2026-12-04).**
- *Found by:* looking for a witness, after the audit of 2026-12-03 asked for one for every hypothesis structure.
- *What:* the `lock` field cannot hold of any execution in which a Job enters a Critical_Section twice. This is proven as a theorem for all-sporadic configurations (`Sched/FollowsFinding.lean`), and since 2026-12-11 for configurations with Periodic_Tasks that have a further nominal instant when the lock is taken (`Sched/FollowsPeriodic.lean`; a Periodic_Task at its last nominal instant is not covered) and from one granted lock and unlock, the repeated round being derived from the extracted code (`Sched/LockRound.lean`). The lock count is not the only reason (2026-12-11): the fields are also asked of every time reading the Kernel accepts, which the run cannot follow: the Kernel makes a Release while the Task's Job is in progress, and under Property 18's hypotheses the run never has both. Proven the same day for Tasks the Analyzer reports schedulable (`Sched/FollowsTime.lean`: `follows_rest_time_unsat`, `follows_none_time_unsat`, `follows_hw_time_unsat`), with the Kernel's acceptance of the second Release as a hypothesis.
- *Corrected:* the hypotheses are restated per execution (`Along`, `property18_along` in `Sched/FollowsExec.lean`) and witnessed (`AlongWitness.lean`, `WitnessRelease.lean`). The run-level theorems over `KReach` were never affected. Since 2026-12-11 (evening) the structures themselves take the relation of the transitions asked of the run, the machine-level theorems have a form for one execution with a relation per step (`property18_exec_g`, `property18_pending_g`, `property18_window_g`, `property18_window_charged_g`), and all eight structures have a witness (`Sched/FollowsWitness.lean`). The witness's relation holds only the observations of the time base: the theorems as first stated (every transition in the relation) still have no instance, and no witness of that date covers an execution in which a Job is released, dispatched or locks. Since 2026-12-15 one does (`Tab/Qemu/WitnessJob.lean`), under a condition on the calls each entry made (`Sched/EntryCalls.lean`).
- *Assured now:* `docs/proof_witnesses.toml` and `cargo xtask witnesses`: a hypothesis structure must name a witness or be listed as open (PF-9).

**PF-9. Hypothesis structures with no witness (audit of 2026-12-03).**
- *Found by:* the audit, by reading.
- *What:* nothing showed that the assumptions of the machine-level theorems could hold together. PF-8 is the case where they could not.
- *Corrected:* the witnesses register and its check; an unused-arguments lint over the Lean sources.
- *Assured now:* `cargo xtask witnesses` in `cargo xtask check`. The structures without a witness are listed in the register as open: none of 70 since the evening of 2026-12-11, when the eight `Follows*` structures of PF-8 were restated with the relation of the transitions asked of the run and witnessed (8 of 70 earlier that day, after six more were witnessed: `Popped`, `FlowL`, `TablesSame`, `LayoutSame`, `STabT`, `TabT`; 14 since 2026-12-10, 35 before). A witness shows the hypotheses can hold together; what the `Follows*` witness covers is said under PF-8.

**PF-10. Smaller statements corrected.**
- Property 17 as worded was not monotone in the lower bound; refined (design and Lean).
- `irq_return_machine` lacked a premise (the main stack pointer at least 64 below the top of the address space); *found by* the proof, which did not go through without it (2026-12-06).
- The pacemaker's `url_floor` was said to follow from validation; it does not in Modes that do not track. The documents were corrected (audit, 2026-12-03).
- The statement written for the audit's finding 44 (an unconfirmed Chamber's pacing) was false as first written; proving it found two defects in the application (PM-10 and PM-11, B52 and B53).
- The charge of a Kernel entry to the interrupted Job was larger than the plan stated (contested finding F, 2026-11-13); the plan was corrected and the account is now explained and measured (one non-switching timer entry inside a Job, 2026-11-16).
- `L_kernel` was taken as the longest single entry, then as the span of chained entries (about 330 µs), and is the hold of one handler and its unwind (about 100 µs) since 2026-11-21. Lean's Property 18 never used it (`Sched/Hold.lean`).
- Wrong dates in 45 files (audit, 2026-12-03); the cause was writing dates without reading the clock.
- Finding 44 was reported open on 2026-12-06 from a stale note when it had been proven on 2026-12-04; the record was corrected in commit `22fa6801`.

**PF-11. Two statements that held of less than they said (2026-12-30).**
- *Found by:* reading, the audit of 2026-12-22 (M4, M7).
- *What:* (1) The clause of `apply_core` for R17.6 said that the stop writes are those of some number of Partitions for some marks; a body that stops nothing satisfied it, and nothing tied the marks to the Kernel's state. The code was right. (2) `mret_returns`, `mbody_within_frame` and `minside_chain` (`Tools/LinkCallRun.lean`) were about runs in which a callee ends at the even address after the `bl`; the semantics leaves LR odd and `bx` writes the PC as loaded, so no call that returns fitted, and three documents claimed that case.
- *Corrected:* (1) the clause names the Kernel's marks at the call, every Partition, and that no mark is left; the reads of the marks are stated on `take_stop_dma` and `take_reinit`. (2) A function has returned at the address its exit loaded with bit 0 clear (`Returned`); the documents say since when.
- *Assured now:* (1) mutants `apply-goes-through-no-partition`, `bound-take-stop-dma-answers-no-mark`. (2) `Tools/WitnessCall.lean`: the three theorems applied to a closed run of a caller's `bl`, the callee's `bx lr` and the return.

## 6. The verification job, the mutation tool, the rig and its tests

A defect here hides other defects: the check passes, or fails, for a reason that is not the code under test.

### 6.1 The verification job and the mutation tool

**VJ-1. A step that did not run was stored as a pass (audit of 2026-12-03, high; R50.3).**
- *Found by:* the audit, by reading; the first instance was seen on 2026-10-23 (CC-1).
- *What:* an Evidence_Item of a step that was skipped or had nothing to check read as passed, in 31 places.
- *Corrected:* `Report::not_run` and `step_verdict`; such an item is `inconclusive`.
- *Assured now:* test `r50_3_a_step_that_did_not_run_is_inconclusive`.

**VJ-2. The assumption gate covered constructs it had never seen (same audit, high; R50.2).**
- *What:* a register entry with an empty item name covered any construct of its kind in the file, and the gate did not know two kinds of trusted construct (`external_trait_specification`, Creusot's `trusted`). Tightened, it found 69 trusted constructs in no entry, all in `crates/rsk/src/lib.rs`.
- *Corrected:* the gate; the 69 were registered.
- *Assured now:* `cargo xtask check` fails on a trusted construct with no entry.

**VJ-3. `sorry` was counted by a spelling Lean no longer prints (2026-11-15).**
- *Found by:* the Property 18 work, noticing the count was 0 with a `sorry` in the tree.
- *What:* the job searched Lean's output for the word in straight quotes; the installed Lean prints backticks. `lake build` does not fail on `sorry`, so the count was the only gate, and it was always 0.
- *Corrected:* both forms are counted.
- *Assured now:* the job counts both spellings (`xtask/src/verify.rs`) and fails on a count above 0.

**VJ-4. The mutation runner copied 7.2 GB per mutant (2026-11-15).** The copy of the tree included `.lake`. *Corrected:* skipped. A matter of cost, listed because it made the Lean mutants impractical to run until fixed.

**VJ-5. The mutant judge counted a failure before any proof as a kill (audit of 2026-12-03; R52.2).**
- *What:* a mutant that did not compile, or whose run failed for another reason, counted as detected by the proof.
- *Corrected:* `classify` asks for the prover's refusal mark; a mutant the compiler is meant to refuse says so with `kill = "compile"`.
- *Assured now:* the judge's unit tests; every entry of `docs/proof_mutations.toml` names its kill kind.

**VJ-6. Smaller defects of the job.**
- The Target build compiled `vstd` with `std`, because it named `rsk-macros` as a root (2026-11-08); the roots are `verify::target_crates`.
- The headings read "27/26" to "31/26": the total was a literal (2026-11-30). It is `TOTAL_STEPS`, and a test counts the headings.
- The PAR-01 cross-check compared two totals that are not comparable and warned on every run (2026-11-30). It compares line by line (`proofs::line_count_cross_check`).
- The job's note for an R28.4 rejection named a cause that had never been checked (2026-11-16); reworded.
- A repeat of an App_Prover step after its time bound reported "No files to prove" (pacemaker B40); the job clears the session and target before the one retry.
- A missing stack-bounds file was passed over at both Config_Checker sites; it is a job error (2026-12-06).
- Two justification identifiers were used twice; now UJ-068 and UJ-069 (2026-12-05).

**VJ-7. Defects of proof harnesses and model tests.**
- A Loom driver held the model's lock across a Job's whole program, explored almost nothing, and let the `select` mutation through (2026-10-24). Drivers lock once per entry.
- The Kani harness `boot_info_reports_debugger_and_watchdog` kept an old mask after the lockup bit was added (campaign of 2026-12-04); it masks three bits.
- Under cvc5 and cvc4 alone two pacemaker members met the one-second limit; the lemmas were split (2026-12-04). On 2026-12-05 the QEMU member reached the job's 600 s bound; the bound is 1,500 s. This is an existing guard that was changed.
- Five `cycles` members did not build for the App_Prover: `rsk::spin_even` sat behind a feature their manifests did not name (2026-12-05).
- The tutorial's test did not bind its context `mut` after the `RoleSlot` change (API-4).
- Two link mutations of the conformance suite (`conf-PR-31-lk`, `conf-PR-35-lk`) alter `timer_core` by symbol and found none once the compiler had folded it into its caller; the function is `#[inline(never)]`.

**VJ-8. The Kernel size check counted comments as code (2026-12-10).**
- *Found by:* the register clears of K-34: 45 instruction lines took the count from 4,996 to 5,054, and 13 of the 58 were the comment lines beside them.
- *What:* the counter marked every line between the brackets of a macro invocation or of a `macro_rules!` body as executable, and every attribute and doc comment inside a bracketed group, against the first two rules in its own header. The "4 lines of headroom" under PAR-01 was an artefact of this.
- *Corrected:* a line counts only if a code token lies on it; attributes and doc comments inside a group do not count (on the user's decision; an existing check changed in the permissive direction). The Kernel counts 4,647 lines with the clears in.
- *Assured now:* test `comment_and_blank_lines_inside_a_macro_invocation_do_not_count`. The cross-check against Verus's own line counter runs in the verification job, which has not run since.

**VJ-9. Three Kani harnesses asserted what the simulator no longer returns, and the interleaving model ran each entry with its dispatch (2026-12-30).**
- *Found by:* reading and a reproduction on the host, the audit of 2026-12-22 (M1, M2).
- *What:* (1) Since 2026-12-22 the simulated interrupt controller reads back its enabled and pending state; `uj_001_mmio_addresses_valid`, `apply_every_action_is_total` and `timebase_rearm_cancels_the_compare_and_pends_a_due_instant` still expected the last word written, and were not run after that change. (2) Each step of `rsk-loom`'s model ran a Kernel entry and every dispatch after it, so no explored execution had an entry between a pended vector and its take or between a Job's call and its service: no stale vector and no Job ended inside an entry in 72,098 executions, and the order of K-40 was not among them.
- *Corrected:* (1) the three assert the state the writes leave. (2) The entry, a take of the NVIC and Thread mode's step are separate steps; a run on a configuration with a stopping Partition was added; every run asserts that the split orders occurred, and every entry's return is checked for the Budget event (R18.2).
- *Assured now:* (1) the three harnesses pass under Kani (run once, each alone). (2) The runs' count assertions; the Budget check fails when the model's lock is served without applying the selection (tried once by hand).

### 6.2 The rig and its judges

**RG-1. The probe was chosen by position (2026-11-01).** With three boards attached the wrong one was flashed. *Corrected:* the rig file names each board by its probe's serial number.

**RG-2. The board reset when the probe detached (2026-11-01).**
- *What:* the semihosting exit with no debugger is a HardFault, then lockup, then a watchdog reset; the next boot failed its check of the reset reason.
- *Corrected:* the safe state and the exit skip semihosting when no debugger is attached (`hw::debugger_attached`). This changed flight code.
- *Assured now:* boot-check suite; the hour-long runs end detached.

**RG-3. The stress judge said "never froze" from the last 512 events (2026-11-05).** A freeze earlier in the run was overwritten. *Corrected:* the build records `frozen_in_run`. Found together with K-12.

**RG-4. The `log` Task's injected overrun never fired (2026-11-05).** It was keyed on a count that did not advance. *Corrected* with K-12; the stress run is deterministic per binary.

**RG-5. Defects of the differential and boot-check builds (2026-11-02 to 04).**
- A probe made a supervisor call under PRIMASK, which escalates to HardFault; it holds with BASEPRI.
- The early phase overwrote its record on the reboot after detach.
- The first wrap probe read the cycle counter before it had wrapped.
- The flash loader occupies the start of RAM, so the mutation word was lost; it is at the top of RAM.
- probe-rs caught the reset the watchdog case needs; `--no-catch-reset`.

**RG-6. The hour-long timing step failed with nothing wrong (2026-11-21).** A late Job fell before the first counter wrap, where the judge could not place it. *Corrected:* the test configuration's `LATE_FROM`.

**RG-7. Stack painting assumed a halted core (2026-11-16).** The core runs between probe commands, so the paint was overwritten or painted a live stack. *Corrected:* paint and reset in one `download --reset`.

**RG-8. The uninstrumented build's trace step read stale entries (2026-11-16).** It judged 512 events left in RAM by the previous instrumented run; its verdict was vacuous. *Recorded* in the plan; the step is not a judgement for that build.

**RG-9. Three pacemaker rig scripts read state cells by names that no longer existed (campaign of 2026-12-05).**
- *Found by:* the campaign: eleven of twenty steps exited 1.
- *What:* the cells moved on 2026-12-03 (API-3). The scripts' lookups returned null and the counts they judged were absent.
- *Corrected:* the symbol names.
- *Assured now:* the scripts exit 1 on an absent count, which is how this was found; nothing ties their symbol names to the Generator's. (A second defect of these scripts, the capture's start, is PM-21.)

**RG-10. The cycle test's result depended on where the linker put a loop (campaign of 2026-12-04).**
- *What:* the spin cost 5.5 or 10.6 cycles an iteration by alignment; a Task's account moved from 77,984 to 44,066 with no code change.
- *Corrected:* `rsk::spin_even` (aligned). Under it a real excess over the 10 % limit showed (12 %). It was re-judged on 2026-12-05 by subtracting the cycles of non-switching Kernel entries (`stats_quiet`): 7.60 % against the unchanged 10 %.
- *Assured now:* the cycles steps of the job. The re-judgement changed how an existing test measures, not its limit.

**RG-11. Judges that accepted too much (audit of 2026-12-03).** The loop-iteration judge passed a symbolic bound with no justification and took the first of two loops under one key; the boot-check judge read a counter the report does not print as "the Task did not run". *Corrected:* each fails the case.

**RG-12. Rig-build instrumentation defects.**
- The trace's forbidden-Partition set was cleared by `events_reset` (2026-12-03).
- The UsageFault diagnostic read three frame words through an unchecked pointer (2026-12-05); it reads only when `fault_frame_readable`.
- Three words added to each Task's rig record exhausted the Kernel's stack room in the measure build: the Link_Checker refused it (4,704 of 4,616). The measure variant is built on the enlarged Target `nrf52840_coverage` (2026-12-05).
- Two hardware test assumptions were invalidated by the corrected safe state (K-21) and were restated (commit `c9e4ddea`; found by the verification job on the fix branch).

**RG-13. Measurements misread.**
- The measure configuration's utilization appeared to move from 96 % to 104 %; the earlier figure came from a rig step run before the verify job, analysed without the sibling records (traced 2026-12-06). No code change.
- 180 s runs under-sampled the stamp term; it is composed from the hold and the clear path (2026-12-06).
- A rig step run from a copy of the tree has no Build_Manifest and its last part is "not judged"; this is reported as such, not as a pass.

**RG-14. The release-timing record left out the first Release of every offset-0 Task (2026-12-30).**
- *Found by:* reading, the audit of 2026-12-22 (M6): one Release fewer than Jobs for each of five Tasks in the committed table.
- *What:* the HIL build recorded a Release when the Task's due instant moved; the first Release of a Task with offset 0 is due at 0, the value the due instant starts with. The measured J_rel therefore had no sample of the Release most exposed to the boot (K-41).
- *Corrected:* a Release is recorded when the due instant or the index of the Task's next Release moves.
- *Assured now:* nothing on the host; the rig has not run since, so the count has not been seen to agree.

## 7. The PACEMAKER application

Identifiers `A*` and `B*` are those of `docs/pacemaker/findings.md`, which has the full text of each.

### 7.1 Therapy logic and the hardware layer

**PM-1. The first arming scheme needed five corrections (B7; stage E1, 2026-11-22).**
- *Found by:* model tests of the hardware layer and runs on the board; none by review.
- *What:* a Pace is a timer compare armed ahead of time by a Job. The first design had no guard separate from the lead, did not keep the far side of the counter, reported a Pace before its pulse, cleared the sense flag after writing its compare, and allowed a guard shorter than a tick.
- *Corrected:* each of the five in `pm-hw`'s arming.
- *Assured now:* `pm-hw`'s model tests; the App_Prover member of `pm-hw` (the arming order as a witness type, loop variants); every judged Pace on the rig within 10 µs of its instant.

**PM-2. The atrial Pace after an accounted ventricular Pace was not armed (B20; stage E2).**
- *Found by:* a generated test that keeps a model of the compares beside the step's state.
- *What:* when a Pace fires and another event is handled before its report, the step brings the state up to date; one case (the atrial Pace after an accounted ventricular Pace) was armed by no later event.
- *Corrected:* the report of an accounted Pace arms what it left.
- *Assured now:* that generated test; later superseded by PM-9 and PM-10's proven invariant.

**PM-3. A restart of `therapy` just after a pulse paced again 21 ms later (B33; 2026-11-24).**
- *Found by:* the rig's injected deadline-miss run (task 17.1).
- *What:* a restart zeroes the Partition's state and leaves the timer as it was. A pulse that had ended but was not yet reported was reported to the new incarnation at instant 0; the step armed the next Pace in the past and the driver delivered it at once.
- *Corrected:* the driver's `configure` disarms both start compares, drives both pins low and clears the event flags at every start.
- *Assured now:* a model test of three restart points (armed, pulse high, pulse ended and unreported); the rig's restart runs (`e3_faults.py`, pauses against a bound).

**PM-4. Continuous edges on the atrial line were tracked at the URL in DDD and VDD (B42; 2026-11-25).**
- *Found by:* the rig's sense-storm run (`e4_runs.py storm`), first DDD run: the ventricle paced every 500 ms for 16 s.
- *What:* the noise flag was set for the atrium only in Modes timed from the atrium; in the ventricular-based cycle every edge after the PVARP was a Sense and was tracked.
- *Corrected:* in the ventricular-based cycle a ventricular event begins the atrium's cycle too.
- *Assured now:* host test `continuous_atrial_noise_is_not_tracked` (DDD, VDD, DDI); `ventricular_event`'s contract states the fix, with a mutant that removes it and is killed; the storm run on the rig.

**PM-5. In the cycle between Fallback's beginning and the Mode's change the atrium was paced into the tachycardia (B41; 2026-11-25).**
- *Found by:* the rig's ATR run: an atrial Pace at the instant an atrial beat arrived.
- *What:* ATR's phase changed at one ventricular event and the Mode one event later; for the cycle between, DDD ran with the Fallback interval. No requirement was broken, but it is not what ATR is for.
- *Corrected:* on the user's decision the Mode changes at the ventricular event at which Fallback begins and at the one at which it ends (`control`'s tick foresees both).
- *Assured now:* the rig's `atr` run; two host tests in `rate.rs` (changed to the new behaviour). The foresight is wrong if the tachycardia ends within 20 ms of the event; recorded.

**PM-6. A Pace the step had already accounted was recorded with an interval of zero (B45; 2026-11-25).**
- *Found by:* the rig judge's comparison of each record's interval with the capture (`e5_runs.py atr_markers`): one of 64 records.
- *What:* the record took the time since the Chamber's last event from the step's state, which for an accounted Pace is the Pace itself.
- *Corrected:* the interval comes from the records, and the modifiers of two cycles are kept.
- *Assured now:* the judge's check stays in the run.

**PM-7. At ERT and ERP the measured data and the Markers were still supplied (A9; 2026-11-25).**
- *Found by:* completing the traceability table (task 23.1); no test asked for a record at ERT. A hole in the first repair was found the same day when its contract was written.
- *What:* `diag` does not know the battery level, and `link`, which does, handed every request on (PM17.7). First repair: a record taken while the level was good was still told after the level fell.
- *Corrected:* `link` declines the reads and the Marker transmission at ERT and below; the check is where a record is told.
- *Assured now:* `answer`'s App_Prover contract with four mutants; a host test over the five levels; the rig run `e5_runs.py ert`.

**PM-8. A forced pulse that software ended was never reported, and its Chamber never armed again (B50; audit of 2026-12-03).**
- *Found by:* reading, in the audit. Never reached on the board.
- *What:* when all three arming rounds fail and the driver ends the pulse itself, no compare or flag stands for it; the step waited for a `Paced` event that could not come and gave the Chamber `Keep` for good.
- *Corrected:* the driver marks such a pulse as owed (`Hw::owed`) and `control` reports it at its next Job.
- *Assured now:* unit test `forced_tests.rs` (fails without the report); the App_Prover members of `pm-hw` and `therapy`. Not run on the rig.

**PM-9. A magnet applied during ATR Fallback paced at the Fallback interval (B51; audit of 2026-12-03).**
- *Found by:* reading, in the audit.
- *What:* `in_force` left the response on under the magnet, so the rate was Fallback's and not the magnet's (PM8.1, PM8.2).
- *Corrected:* in the Magnet State the response has no part in the set in force.
- *Assured now:* host test `the_magnet_during_fallback_paces_at_the_magnet_rate`; `pm-core`'s member proven again; since 2026-12-06 `validate` and the magnet path carry contracts (audit's first group).

**PM-10. A late ventricular report left the atrium unpaced for good (B52; 2026-12-04).**
- *Found by:* trying to prove the audit's statement "an unconfirmed Chamber has a Pace armed or forced"; then reproduced by a host run.
- *What:* a ventricular Pace accounted before its report makes the atrial Pace pending with no compare; if a later event came before the report, the step accounted the atrial Pace as delivered though none was.
- *Corrected:* `step` accounts only a Pace a compare can have delivered; later the same day the step is handed the driver's flags (`Hw::live`) instead of inferring it.
- *Assured now:* host tests `late_report.rs`; the invariant `reports_inv` proven by the App_Prover as kept by every Job of the Partition.

**PM-11. A change of State taking force at an accounted ventricular Pace left the atrium unpaced for good (B53; 2026-12-04).**
- *Found by:* the randomized search written for the audit's finding 44, at its first run with the State machine exercised.
- *What:* on the change-in-force path the pending atrial Pace was armed only if the change moved its instant; a change that kept the rates (DDD to DDI) armed nothing.
- *Corrected:* that path arms the atrial Pace as the ordinary path does.
- *Assured now:* host test `pacing_goes_on_when_a_change_takes_force_at_an_accounted_ventricular_pace`; the randomized search (`unconfirmed_invariant.rs`, nothing in 1,900 runs since); `reports_inv` (PM-10).

### 7.2 Declarations, builds and proofs of the application

**PM-12. `therapy`'s stack was declared too small, twice (B5; 2026-11-22 and 2026-11-24).**
- *Found by:* the Link_Checker (4,848 bytes against 4,096; later 9,632 against 8 KiB). Board runs made before the checks had passed on the smaller stack.
- *What:* four Tasks' frames can all be on the Partition's stack.
- *Corrected:* 8 KiB, then 12 KiB; after LK-4 (the decoder) 16 KiB on the board and 24 KiB on QEMU.
- *Assured now:* the Link_Checker and Config_Checker in `build_checks.py` and on every rig build.

**PM-13. The code region was outgrown three times (B23, B37, B54).**
- *Found by:* the coverage run printing nothing (B23); `build_checks.py` at the link (B37); the campaign of 2026-12-06 at the link (B54).
- *What:* instrumented or grown code no longer fitted 32 KiB, then 64 KiB. In B23 the run script hid the failure; in B37 and B54 the variant had not been built between the change and the next campaign.
- *Corrected:* 64 KiB, a coverage variant, then 96 KiB on the board variants; the run script shows a run's last lines whatever they are.
- *Assured now:* the linker refuses an overflow; `build_checks.py` builds every variant.

**PM-14. `pm-judge` was left not compiling (B39; 2026-11-25).**
- *Found by:* the rig chain, whose judged steps failed to build it.
- *What:* a table of the parameter set's names had 28 entries after the set got a 29th word; the host tests run after the change did not build that crate.
- *Corrected:* the table has 29 names.
- *Assured now:* its 15 tests; the campaign builds it.

**PM-15. The Therapy_Partition's crate was not linted, and a note claimed it was (B4; 2026-11-22).**
- *Found by:* task 8.4, when the crate was marked as Flight code.
- *What:* the Profile_Lint lints only crates marked for it; the static checks passed without looking at the crate.
- *Corrected:* marked; the note corrected.
- *Assured now:* `cargo xtask check` lints it.

**PM-16. The QEMU run's check expected a plain Sense where the code rightly recorded AT (B48; 2026-11-27).**
- *Found by:* the verification job of 2026-11-27, the first full job since the AT Marker.
- *What:* the check, not the application, was wrong in AAI; no cheap check ran it.
- *Corrected:* the check expects AT at 1.7 s in AAI and prints each kind under its own name.
- *Assured now:* the four Modes' QEMU runs in the verification job.

**PM-17. `on_control`'s proof was at the solvers' limit, twice (B40, B49; 2026-11-25 and 27).**
- *Found by:* the verification job's bound of 600 s.
- *What:* with one pair of solvers the member passed the bound or failed 3 of 354 goals once; proving with all four solvers together had hidden it. Nothing was refuted.
- *Corrected:* the function parted into `heard`, `taken`, `trip`, `status_of`, later `served`; no statement changed.
- *Assured now:* each member proven with each pair of solvers alone, as the job does.

**PM-18. A Budget of 350 µs restarted the therapy in DDD (B36; 2026-11-24).**
- *Found by:* three of three 300 s rig runs: a Job of `sense_v` reached its Budget.
- *What:* two Kernel timer entries inside a Job count against its Budget, and the Jobs had grown since the Budget was set.
- *Corrected:* the user's decisions: 450 µs, later 500 µs.
- *Assured now:* the Analyzer's R28.4 check of each record against the Budget; the measurement series; the hour-long runs.

### 7.3 The pacemaker's rig and measurement scripts

**PM-19. Measurements disturbed by the debug probe (B10, B14, B29, B31, B35).**
- *Found by:* rig runs: a false "armed and did not fire" (B10), every execution after 57 ms recorded as 0 cycles (B14), an event record that stopped at the first unexpected event (B29), a deadline miss 2 s before the end of a run (B35).
- *What:* a reset or detach through the probe halts the core, clears the trace enable, or restarts the board more than once. In B35 the measurement command's allowance did not cover the flashing.
- *Corrected:* runs start under an attached `probe-rs run`, begin after a warm-up, and refuse a record with Jobs of no execution time; the allowance is 25 s.
- *Assured now:* those refusals in the scripts and `cargo xtask pm-measure`.

**PM-20. The injected deadline miss depended on where the pulses fell (B38; 2026-11-25).**
- *Found by:* three rig runs on the stage E4 code that ended with no restart.
- *What:* a failure of the scenario, not of the response: at 71 ppm the pulse ends met the 1.5 ms of a hold that cause a miss only by chance.
- *Corrected:* the scenario paces at 73 ppm with a hold of 4 ms. What it judges did not change.
- *Assured now:* the three restart runs of `e3_faults.py`.

**PM-21. Two rig steps began their capture before the flashing ended (2026-12-06).**
- *Found by:* the campaign of 2026-12-06 evening: both pace lines "high for 87 to 131 ms from the capture's beginning" in `e3_faults` and `e5`.
- *What:* the capture began a fixed 14 s after launch; flashing the image takes 14.1 s (timed five times).
- *Corrected:* the wait is 16 s in `e3_faults.py` and `e5_runs.py`.
- *Assured now:* both steps pass whole. The wait is still a fixed time.

### 7.4 Found by the pacemaker in rsk

These are listed with rsk's own entries: the Config_Checker's Endpoint storage name (CC-3, B27), the Link_Checker's unread stack-pointer instructions (LK-4, B44 and B47), and `DmaBuf::reclaim` on an idle peripheral (API-2, B25).

## 8. Found and still open

Each of these was found and is not corrected, or is corrected only in part.

1. **One stimulus pulse of 203,333 went unanswered** in the first hour-long timing run (2026-11-01). Not reproduced in any run since; no cause known.
2. **The stale stub's run at the pending-bit machine: joined per execution, one entry kind uncharged, one count open** (2026-12-01, 2026-12-10). The two findings that blocked the lift: the Budget timer can be served ahead of an owed vector (admitted as an assumption: one Budget event per owed vector), and a stale entry can arrive with nothing owed. Since the night of 2026-12-10 the run follows every joint run of the machine (`Sched/NvicStaleRun.lean`, `jr_sim`): the controller's guards and the owed vectors are derived from the pending bits, the frame for which pending bits an entry sets is proven of every entry core (`Sched/NoPendLast.lean`), and the second entry of a dispatched Job's own vector is charged to the Job (`sec`). The stub entry over an owed unwind is charged since the same night on the user's decision (R29.3 and R29.4 amended: one Δ_dispatch with each Δ_hm; the Analyzer; `rdrop` in the run, `wcoreP` at the machine): once per Release of the waiting Task. Since 2026-12-11 the core of an owed stub that returns with its vector pending again is timed where the dropped Release's Budget-event allowance is unused and Δ_dispatch ≤ Δ_timer (`rept`, `wcoreQ`), and since 2026-12-12 also from a third allowance of the dropped Release, one dispatch held by its unused Endpoint allowance (`rept2`, `wcoreQ2`). **Open:** (a) (closed 2026-12-17 for the core that pends itself again) after both allowances of one dropped Release are spent such a core would take no time in the run: proven not to occur where at most one entry over an owed unwind falls on the Release, the assumption of (b), and Δ_dispatch ≤ Δ_timer (`Sched/OwedFree.lean`, `owed_never_free`, `no_free_entry`); the dispatch a Job with an owed vector may need is set aside from its own account (`sav`); (b) since 2026-12-15 the count of stub entries over an owed unwind is proven on the machine (`Sched/OwedRun.lean`: at most the entries inside a window whose response ended a Job, and at most the Jobs in progress while none is dispatched) and paid in the run up to the demand (`Sched/OwedPay.lean`); what is open is that the Analyzer's one Δ_hm per Job pays one per Release, and a second response in the next window of the same stub, which is not excluded, would owe a second (**accepted by the user, 2026-12-15**: one such entry per Release is an assumption of the analysis, and the Analyzer stays as it is); (c) (closed 2026-12-16) the one-Budget-event assumption was not derivable from the Budget slots (the compare is re-armed for a Job that runs on after its Overrun): the Kernel now holds the Budget event's compare back while a dispatch vector waits (`entry::hold_core`), and Property 18 is proven at the machine without the assumption (`Sched/BudgetHold.lean`); (d) the joint run is a premise per execution (the deferred vectors' charge is joined to it since 2026-12-11: `Sched/StaleDefer.lean`, `property18X_checked`, and the machine's step `wdefer`); (e) no stale supervisor-call entry has been measured.
3. (Closed 2026-12-15.) **The two suppositions of `call_svc`'s join to the layout** (HM-5), open since 2026-12-06: that the main stack's bytes in use lie inside the Kernel's RAM, and that a call from Thread mode on the process stack was issued while a Job executed. Both are invariants of the stubs' runs, proven in `Sched/WorldTop.lean` over a model that anchors the level records at the main stack's top. What they rest on is in the table of `docs/proofs_and_assumptions.md`.
4. (Closed; the line was stale, corrected 2026-12-11.) `message_premise` of the message copy proof is not assumed: since 2026-11-21 it is derived for every accepted operation from `storage_placed` (`lemma_placed_premise`; assumption A14), which the Config_Checker checks of each binary, and since 2026-12-02 the checker's statement is proven to give the Kernel's (`Sched/StorageJoin.lean`, `storage_placed_join`). What that join supposes is in the table of `docs/proofs_and_assumptions.md` (the Endpoint table and the layout the checker decoded hold the Kernel's values; the storage symbol's address).
5. **The run-to-run spread of J_rel and of the stamp term** is recorded, not explained (2026-12-06).
6. (Closed 2026-12-11.) The measure configuration's analysis FAIL (104 %) and the stress configurations' margin FAILs were corrected on the user's word: the measure configuration's margin is 15 % with four lower Budgets (PASS at 94 %), `sensor`'s Budget is 6.5 ms in the stress configurations (97 %; `log` not schedulable there, as designed).
7. **Released Resources are reported as a count**, accepted by the user.
8. **Pacemaker:** A5 and B43 were closed on 2026-12-15 by the user's decisions (a limit on the refractory period; a silent atrium ends Fallback; `docs/pacemaker/findings.md`), not yet run on the rig; for B25 rsk is unchanged and the application works around it (API-2); "pacing goes on" in the stronger form of finding 44 is proven since 2026-12-11 (`paces_inv`, part of the declared invariant of `timing`; the Verification_Plan's passage of that date).
9. **The UPPAAL corpus** was left out of the last two rounds on the user's word; mutant m49 is open (AN-4).
10. **Rig and proof runs not repeated after later changes** are named in each entry's *Assured now*. A full verify, Kani and the hour-long campaigns were last run on the dates the plan records, not after every correction listed here.
11. **R16.11 on the board** (K-34): the clears are proven of the model and the machine code and seen on QEMU; no rig step measures them.
12. (Closed 2026-12-15.) **The main stack's bound had no term for the reset handler while exceptions nest**: LK-7.
13. (Closed 2026-12-17.) **`RustHalf` could not hold for the time base's service** (Lean, `Sched/SvcCall.lean`; found 2026-12-15). It said the Rust half changes the first word of the caller's frame alone; `svc_core` writes the second as well for `SVC_NOW`, so `svc_call_machine` said nothing of that one service. On the user's word it now allows the first two words, `svc_call_machine` gives R1 as the second word of the reply (the Job's own where that word was left), and `rust_half_of_computes` derives `RustHalf` for every service.
14. (Closed 2026-12-16.) **A Budget event armed late after a withdrawn dispatch**: K-35.
