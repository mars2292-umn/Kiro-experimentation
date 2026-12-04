# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:67987336721109a3eb6db4786d11281efc3d18d3c7389893500c38e40a2b7d46

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3684 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5177636 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (281 below 4 ticks, 489 below 8, 1037 below 16); 105357 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 10708 cycles (167.3 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.767 ms (49108 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 121999 Jobs, response at most 0.375 ms (24012 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 182999 Jobs, response at most 5.970 ms (382076 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242850 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2296 cycles (35.9 µs), mean 2054 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2129 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 5 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54905 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 24995 cycles (390.5 µs) over 83981631 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7450 cycles (116.4 µs) over 85792301 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242849 response edges inside the run (target counted 242849) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.2 % of the run, the Kernel 36.4 % over 27867865 entries; runs per Task [366918, 122027, 427017, 122509, 243937, 151177, 38306] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 25735 cycles (0.402 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24320 cycles (0.380 ms at 100000 samples/s; 366918 runs for 366000 Jobs): the agent exceeds the trace beyond quantization, within a tenth |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 306 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 186 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9752 / 152.4 | 3702 | 2^12:319286 2^13:46130 2^14:583 |
| 2 | 182999 | 10708 / 167.3 | 3522 | 2^12:170990 2^13:11817 2^14:192 |
| 3 | 91499 | 9476 / 148.1 | 3706 | 2^12:72308 2^13:19030 2^14:161 |
| 5 | 146399 | 9620 / 150.3 | 3785 | 2^12:108765 2^13:37372 2^14:262 |
| 6 | 36599 | 9532 / 148.9 | 4012 | 2^12:18108 2^13:18358 2^14:133 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.767 | 0 | 0 | 0 |
| 1 | 121999 | 0.375 | 0 | 0 | 0 |
| 2 | 182999 | 5.970 | 0 | 0 | 0 |
| 3 | 68625 | 4.641 | 0 | 0 | 0 |
| 4 | 242849 | 6.034 | 242850 | 2296 | 2054 |
| 5 | 128100 | 6.612 | 0 | 0 | 0 |
| 6 | 18300 | 12.078 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 25735 / 0.402 (min 10967, mean 12648) | 0 above the Budget; 2^14:361245 2^15:4755 |
| Task 1 entry | 121999 | 14672 / 0.229 (min 3659, mean 3799) | 0 above the Budget; 2^12:121532 2^13:50 2^14:417 |
| Task 2 entry | 182999 | 351412 / 5.491 (min 338179, mean 340455) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 208501 / 3.258 (min 187753, mean 197795) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242849 | 15395 / 0.241 (min 3737, mean 3812) | 0 above the Budget; 2^12:241560 2^13:326 2^14:963 |
| Task 5 entry | 128100 | 42549 / 0.665 (min 22389, mean 28955) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 43269 / 0.676 (min 19961, mean 30608) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11588 / 0.181 | |
| Task 0 on Resource 1 | 366000 | 11521 / 0.180 | |
| Task 2 on Resource 0 | 182999 | 332446 / 5.194 | |
| Task 2 on Resource 1 | 365998 | 7742 / 0.121 | |
| Task 5 on Resource 2 | 256200 | 29469 / 0.460 | |
| Task 6 on Resource 2 | 18300 | 13580 / 0.212 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188354 | 3204 / 50.06 | 2972 |
| timer | 1045426 | 5312 / 83.00 | 3111 |
| intake | 242850 | 2429 / 37.95 | 2173 |
| lock | 1573797 | 513 / 8.02 | 511 |
| unlock | 1555497 | 1798 / 28.09 | 1570 |
| job_end | 1128872 | 2077 / 32.45 | 1749 |
| now | 78752507 | 296 / 4.62 | 294 |
| raise | 122000 | 1953 / 30.52 | 1891 |
| dma | 182999 | 788 / 12.31 | 615 |
| epilogue | 1188347 | 1339 / 20.92 | 690 |
| restart | 18300 | 5312 / 83.00 | 5105 |
| enforce | 59475 | 5312 / 83.00 | 3897 |
| view | 1470831 | 329 / 5.14 | 295 |

Entries that interrupted an executing Job: Task 0: 58484, Task 1: 885, Task 2: 605584, Task 3: 114450, Task 4: 2425, Task 5: 33787, Task 6: 24455

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 11089 cycles; Task 1: 3 (timer, intake), 8247 cycles; Task 2: 6 (dispatch, timer, intake), 17491 cycles; Task 3: 3 (dispatch, timer, intake), 8612 cycles; Task 4: 3 (dispatch, timer), 9699 cycles; Task 5: 4 (dispatch, timer, intake), 11762 cycles; Task 6: 4 (dispatch, timer, intake), 11238 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 4408 cycles
- Task 0 at 3659940.000 ms, 3292 cycles
- Task 2 at 3659945.000 ms, 3288 cycles
- Task 0 at 3659950.000 ms, 4180 cycles
- Task 5 at 3659950.000 ms, 4180 cycles
- Task 0 at 3659960.000 ms, 3540 cycles
- Task 3 at 3659960.000 ms, 3540 cycles
- Task 2 at 3659965.000 ms, 7588 cycles
- Task 0 at 3659970.000 ms, 4068 cycles
- Task 5 at 3659975.000 ms, 3292 cycles
- Task 0 at 3659980.000 ms, 3284 cycles
- Task 0 at 3659990.000 ms, 3208 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 83981631 of them, the longest 24995 cycles (390.5 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 80238416 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1366754 |
| 2048 to 4095 (32.0 to 64.0 µs) | 669427 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1297131 |
| 8192 to 16383 (128.0 to 256.0 µs) | 405988 |
| 16384 to 32767 (256.0 to 512.0 µs) | 3915 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1183867 | 24995 / 390.5 |
| timer | 393102 | 22393 / 349.9 |
| job_end | 81728997 | 5792 / 90.5 |
| epilogue | 675665 | 15510 / 242.3 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 613 | 613 / 9.6 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 874 | 4468 | 3594 / 56.2 | 261 / 4.1 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4766 | 9250 | 4484 / 70.1 | 298 / 4.7 |
| 4 | epilogue, exception 56 pending | 9481 | 10255 | 774 / 12.1 | 231 / 3.6 |
| 5 | dispatch, started a Job, exception 24 pending | 10530 | 13992 | 3462 / 54.1 | 275 / 4.3 |
| 6 | timer, exception 22 pending | 14273 | 17804 | 3531 / 55.2 | 281 / 4.4 |
| 7 | intake, exception 40 pending | 18102 | 21042 | 2940 / 45.9 | 298 / 4.7 |
| 8 | dispatch, started a Job | 21340 | 24995 | 3655 / 57.1 | 298 / 4.7 |

Rust halves 23053 cycles (360.2 µs), between them 1942 cycles (30.3 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 85792301 of them, the longest 7450 cycles (116.4 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3782 / 59.1 |
| timer | 6323 / 98.8 |
| job_end | 2325 / 36.3 |
| epilogue | 7450 / 116.4 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6660948 | 366918 | 0.380 |
| 1 | 531570 | 122027 | 0.210 |
| 2 | 98450617 | 427017 | 5.380 |
| 3 | 31645950 | 122509 | 4.650 |
| 4 | 1038573 | 243937 | 0.210 |
| 5 | 7358726 | 151177 | 1.000 |
| 6 | 2546909 | 38306 | 1.020 |
| none | 220160947 | 905864 | 14751.090 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 3752000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=366000
sensor=182999
log=68625
pulse=242849
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=306
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=186
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=0
dma_after_stop=0
spim0_enable=7
spim0_shorts=0
spim0_rxd_maxcnt=64
spim0_txd_maxcnt=64
spim0_events_end=1
spim0_events_stopped=1
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=32
event=6
  task=6
  at_ms=3659301
  detail=58762
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659301
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=3659324
  detail=289079
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659324
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659375
  detail=59018
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659375
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659375
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=3659484
  detail=289095
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659484
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=3659501
  detail=58746
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659501
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659575
  detail=59018
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659575
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659575
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=3659644
  detail=289834
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659644
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=3659701
  detail=58766
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659701
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659775
  detail=59006
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659775
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659775
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=3659811
  detail=290709
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659811
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=3659901
  detail=58762
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659901
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=3659964
  detail=289095
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659964
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659975
  detail=59018
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659975
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659975
  detail=1
  prs_lo=128
  prs_hi=0
event=10
  task=255
  at_ms=3660000
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=3660000
  detail=0
  prs_lo=0
  prs_hi=0
expected_control=366000
expected_sensor=183000
part0_events=0
RSK-OK
Firmware exited successfully
     Finished in 9.08s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:67987336721109a3eb6db4786d11281efc3d18d3c7389893500c38e40a2b7d46) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:67987336721109a3eb6db4786d11281efc3d18d3c7389893500c38e40a2b7d46 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 590 cycles (measured, rsk-hil release-timing record, 3147594 runs, max 513 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2068 cycles (measured, rsk-hil release-timing record, 3110994 runs, max 1798 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3685 cycles (measured, rsk-hil release-timing record, 2376710 runs, max 3204 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 3929 cycles (measured, rsk-hil release-timing record, 2257744 runs, max 3416 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6109 cycles (measured, rsk-hil release-timing record, 2090913 runs, max 5312 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2641 cycles (measured, rsk-hil release-timing record, 485700 runs, max 2296 +15%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8568 cycles (measured, rsk-hil release-timing record, 171584852 runs, max 7450 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7450 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5312; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 24995 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6109 cycles (measured, rsk-hil release-timing record, 2090913 runs, max 5312 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6109 cycles (measured, rsk-hil release-timing record, 118950 runs, max 5312 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12370 cycles (measured, rsk-hil release-timing record, 1646990 runs, max 10756 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 341 cycles (measured, rsk-hil release-timing record, 157505201 runs, max 296 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 907 cycles (measured, rsk-hil release-timing record, 365998 runs, max 788 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 379 cycles (measured, rsk-hil release-timing record, 2941616 runs, max 329 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6109 cycles (measured, rsk-hil release-timing record, 36600 runs, max 5312 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 98 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.080 | 10.000 | 0.767 | 366000 | within |
| `part0.echo` | A | 9.926 | 20.000 | 0.375 | 121999 | within |
| `part0.sensor` | A | 13.922 | 20.000 | 5.970 | 182999 | within |
| `part1.log` | C | 41.166 | 40.000 | 4.641 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 14.947 | 15.000 | 6.034 | 242849 | within |
| `part2.filter` | B | 18.215 | 25.000 | 6.612 | 128100 | within |
| `part2.sampler` | B | 101.039 | 100.000 | 12.078 | 18300 | not schedulable: no WCRT to hold |

Verdict: **pass**
