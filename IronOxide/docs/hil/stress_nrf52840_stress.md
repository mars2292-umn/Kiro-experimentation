# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:80e25b0304cc610860bebeea5e0caf3816de3a4139580857fece6a34d77691a2

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3684 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5179184 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (1349 below 4 ticks, 1979 below 8, 2619 below 16); 103624 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 10858 cycles (169.7 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.769 ms (49204 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 121999 Jobs, response at most 0.379 ms (24248 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 182999 Jobs, response at most 5.978 ms (382576 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242847 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2292 cycles (35.8 µs), mean 2057 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2132 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54900 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25432 cycles (397.4 µs) over 84868135 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7267 cycles (113.5 µs) over 86650190 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242846 response edges inside the run (target counted 242846) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.2 % of the run, the Kernel 36.6 % over 27355502 entries; runs per Task [366770, 122042, 427011, 122421, 244439, 151054, 38349] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 24533 cycles (0.383 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 23680 cycles (0.370 ms at 100000 samples/s; 366770 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 309 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 188 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9848 / 153.9 | 3789 | 2^12:258806 2^13:106564 2^14:629 |
| 2 | 182999 | 10858 / 169.7 | 3543 | 2^12:169518 2^13:13357 2^14:124 |
| 3 | 91499 | 9810 / 153.3 | 3731 | 2^12:72253 2^13:19133 2^14:113 |
| 5 | 146399 | 9848 / 153.9 | 3822 | 2^12:110302 2^13:35863 2^14:234 |
| 6 | 36599 | 9810 / 153.3 | 4046 | 2^12:17995 2^13:18542 2^14:62 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.769 | 0 | 0 | 0 |
| 1 | 121999 | 0.379 | 0 | 0 | 0 |
| 2 | 182999 | 5.978 | 0 | 0 | 0 |
| 3 | 68625 | 4.450 | 0 | 0 | 0 |
| 4 | 242846 | 6.063 | 242847 | 2292 | 2057 |
| 5 | 128100 | 6.604 | 0 | 0 | 0 |
| 6 | 18300 | 12.094 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 24533 / 0.383 (min 10909, mean 12546) | 0 above the Budget; 2^14:361107 2^15:4893 |
| Task 1 entry | 121999 | 11009 / 0.172 (min 3672, mean 3799) | 0 above the Budget; 2^12:121605 2^13:44 2^14:350 |
| Task 2 entry | 182999 | 352093 / 5.501 (min 338232, mean 340592) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 208493 / 3.258 (min 187761, mean 197648) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242846 | 14984 / 0.234 (min 3741, mean 3831) | 0 above the Budget; 2^12:241142 2^13:241 2^14:1463 |
| Task 5 entry | 128100 | 42262 / 0.660 (min 22546, mean 28721) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 43514 / 0.680 (min 19909, mean 30587) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11685 / 0.183 | |
| Task 0 on Resource 1 | 366000 | 11614 / 0.181 | |
| Task 2 on Resource 0 | 182999 | 330873 / 5.170 | |
| Task 2 on Resource 1 | 365998 | 7792 / 0.122 | |
| Task 5 on Resource 2 | 256200 | 31070 / 0.485 | |
| Task 6 on Resource 2 | 18300 | 10119 / 0.158 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188344 | 3294 / 51.47 | 3065 |
| timer | 1045250 | 5113 / 79.89 | 3113 |
| intake | 242847 | 2428 / 37.94 | 2177 |
| lock | 1573797 | 516 / 8.06 | 514 |
| unlock | 1555497 | 1773 / 27.70 | 1553 |
| job_end | 1128869 | 2054 / 32.09 | 1739 |
| now | 79610588 | 290 / 4.53 | 287 |
| raise | 122000 | 1933 / 30.20 | 1879 |
| dma | 182999 | 796 / 12.44 | 616 |
| epilogue | 1188344 | 1340 / 20.94 | 693 |
| restart | 18300 | 5113 / 79.89 | 4912 |
| enforce | 59475 | 5113 / 79.89 | 3877 |
| view | 1471161 | 329 / 5.14 | 295 |

Entries that interrupted an executing Job: Task 0: 55309, Task 1: 744, Task 2: 608446, Task 3: 114130, Task 4: 3348, Task 5: 33441, Task 6: 24559

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8193 cycles; Task 1: 2 (timer, intake), 5358 cycles; Task 2: 6 (dispatch, timer, intake), 17666 cycles; Task 3: 3 (dispatch, timer, intake), 8671 cycles; Task 4: 3 (dispatch, timer), 10469 cycles; Task 5: 4 (dispatch, timer, intake), 11798 cycles; Task 6: 4 (dispatch, timer, intake), 11330 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 4316 cycles
- Task 0 at 3659940.000 ms, 3306 cycles
- Task 2 at 3659945.000 ms, 3306 cycles
- Task 0 at 3659950.000 ms, 4712 cycles
- Task 5 at 3659950.000 ms, 4712 cycles
- Task 0 at 3659960.000 ms, 3574 cycles
- Task 3 at 3659960.000 ms, 3574 cycles
- Task 2 at 3659965.000 ms, 7580 cycles
- Task 0 at 3659970.000 ms, 4056 cycles
- Task 5 at 3659975.000 ms, 3314 cycles
- Task 0 at 3659980.000 ms, 7050 cycles
- Task 0 at 3659990.000 ms, 3262 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 84868135 of them, the longest 25432 cycles (397.4 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 81116826 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1380133 |
| 2048 to 4095 (32.0 to 64.0 µs) | 681004 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1272078 |
| 8192 to 16383 (128.0 to 256.0 µs) | 413382 |
| 16384 to 32767 (256.0 to 512.0 µs) | 4712 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1183485 | 25432 / 397.4 |
| timer | 392165 | 21970 / 343.3 |
| job_end | 82619461 | 5885 / 92.0 |
| epilogue | 673024 | 15442 / 241.3 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 616 | 616 / 9.6 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 871 | 4535 | 3664 / 57.2 | 255 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4835 | 9381 | 4546 / 71.0 | 300 / 4.7 |
| 4 | epilogue, exception 56 pending | 9613 | 10393 | 780 / 12.2 | 232 / 3.6 |
| 5 | dispatch, started a Job, exception 24 pending | 10674 | 14198 | 3524 / 55.1 | 281 / 4.4 |
| 6 | timer, exception 22 pending | 14481 | 18055 | 3574 / 55.8 | 283 / 4.4 |
| 7 | intake, exception 40 pending | 18355 | 21360 | 3005 / 47.0 | 300 / 4.7 |
| 8 | dispatch, started a Job | 21660 | 25432 | 3772 / 58.9 | 300 / 4.7 |

Rust halves 23481 cycles (366.9 µs), between them 1951 cycles (30.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 86650190 of them, the longest 7267 cycles (113.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3861 / 60.3 |
| timer | 6416 / 100.2 |
| job_end | 2318 / 36.2 |
| epilogue | 7267 / 113.5 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6608538 | 366770 | 0.370 |
| 1 | 533562 | 122042 | 0.160 |
| 2 | 98492330 | 427011 | 5.380 |
| 3 | 31625860 | 122421 | 4.670 |
| 4 | 1054397 | 244439 | 0.170 |
| 5 | 7290724 | 151054 | 1.020 |
| 6 | 2538805 | 38349 | 1.020 |
| none | 220219304 | 905528 | 15121.260 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 3752000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=366000
sensor=182999
log=68625
pulse=242846
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=309
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=188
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
  at_ms=3659302
  detail=63679
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659302
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=3659324
  detail=288830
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
  detail=58386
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
  at_ms=3659490
  detail=290872
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659490
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=3659501
  detail=58322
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
  detail=58378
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
  detail=288842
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
  detail=58334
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
  detail=58366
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
  detail=290640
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
  detail=58342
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
  at_ms=3659970
  detail=292150
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659970
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659975
  detail=58386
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
     Finished in 8.46s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:80e25b0304cc610860bebeea5e0caf3816de3a4139580857fece6a34d77691a2) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:80e25b0304cc610860bebeea5e0caf3816de3a4139580857fece6a34d77691a2 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 594 cycles (measured, rsk-hil release-timing record, 1573797 runs, max 516 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2039 cycles (measured, rsk-hil release-timing record, 1555497 runs, max 1773 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3789 cycles (measured, rsk-hil release-timing record, 1188344 runs, max 3294 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 3904 cycles (measured, rsk-hil release-timing record, 1128869 runs, max 3394 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5880 cycles (measured, rsk-hil release-timing record, 1045250 runs, max 5113 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2636 cycles (measured, rsk-hil release-timing record, 242847 runs, max 2292 +15%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8358 cycles (measured, rsk-hil release-timing record, 86650190 runs, max 7267 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7267 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5113; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 25432 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5880 cycles (measured, rsk-hil release-timing record, 1045250 runs, max 5113 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 5880 cycles (measured, rsk-hil release-timing record, 59475 runs, max 5113 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12487 cycles (measured, rsk-hil release-timing record, 823495 runs, max 10858 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 334 cycles (measured, rsk-hil release-timing record, 79610588 runs, max 290 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 916 cycles (measured, rsk-hil release-timing record, 182999 runs, max 796 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 379 cycles (measured, rsk-hil release-timing record, 1471161 runs, max 329 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 5880 cycles (measured, rsk-hil release-timing record, 18300 runs, max 5113 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 98 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 8.996 | 10.000 | 0.769 | 366000 | within |
| `part0.echo` | A | 9.834 | 20.000 | 0.379 | 121999 | within |
| `part0.sensor` | A | 13.851 | 20.000 | 5.978 | 182999 | within |
| `part1.log` | C | 40.991 | 40.000 | 4.450 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 14.865 | 15.000 | 6.063 | 242846 | within |
| `part2.filter` | B | 18.032 | 25.000 | 6.604 | 128100 | within |
| `part2.sampler` | B | 100.598 | 100.000 | 12.094 | 18300 | not schedulable: no WCRT to hold |

Verdict: **pass**
