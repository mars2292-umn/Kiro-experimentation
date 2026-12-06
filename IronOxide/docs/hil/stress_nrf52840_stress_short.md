# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:6d285d0bf190ebd5217c213dd8893a278179200c4302fe5f84b2ceb11c33c4ed

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 254555 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (46 below 4 ticks, 52 below 8, 73 below 16); 5251 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9476 cycles (148.1 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.767 ms (49088 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 5999 Jobs, response at most 0.321 ms (20560 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 8999 Jobs, response at most 5.953 ms (380980 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11944 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2292 cycles (35.8 µs), mean 2056 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2132 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 24044 cycles (375.7 µs) over 4172883 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7267 cycles (113.5 µs) over 4261723 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11943 response edges inside the run (target counted 11943) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.8 % of the run, the Kernel 43.5 % over 1345417 entries; runs per Task [18050, 6001, 20997, 6008, 12027, 7427, 1888] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22318 cycles (0.349 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21760 cycles (0.340 ms at 100000 samples/s; 18050 runs for 18000 Jobs) |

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
| 0 | 17999 | 9476 / 148.1 | 3825 | 2^12:11539 2^13:6432 2^14:28 |
| 2 | 8999 | 9010 / 140.8 | 3544 | 2^12:8373 2^13:618 2^14:8 |
| 3 | 4499 | 9118 / 142.5 | 3734 | 2^12:3559 2^13:934 2^14:6 |
| 5 | 7199 | 9476 / 148.1 | 3851 | 2^12:5068 2^13:2122 2^14:9 |
| 6 | 1799 | 9118 / 142.5 | 4048 | 2^12:888 2^13:909 2^14:2 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.767 | 0 | 0 | 0 |
| 1 | 5999 | 0.321 | 0 | 0 | 0 |
| 2 | 8999 | 5.953 | 0 | 0 | 0 |
| 3 | 3375 | 4.640 | 0 | 0 | 0 |
| 4 | 11943 | 5.988 | 11944 | 2292 | 2056 |
| 5 | 6300 | 6.558 | 0 | 0 | 0 |
| 6 | 900 | 12.027 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 22318 / 0.349 (min 10909, mean 12551) | 0 above the Budget; 2^14:17747 2^15:253 |
| Task 1 entry | 5999 | 10989 / 0.172 (min 3672, mean 3796) | 0 above the Budget; 2^12:5981 2^13:5 2^14:13 |
| Task 2 entry | 8999 | 349808 / 5.466 (min 338232, mean 340539) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 208281 / 3.254 (min 187761, mean 197557) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11943 | 14524 / 0.227 (min 3741, mean 3833) | 0 above the Budget; 2^12:11853 2^13:16 2^14:74 |
| Task 5 entry | 6300 | 38598 / 0.603 (min 22610, mean 28716) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 39738 / 0.621 (min 19909, mean 30571) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11521 / 0.180 | |
| Task 0 on Resource 1 | 18000 | 11578 / 0.181 | |
| Task 2 on Resource 0 | 8999 | 329549 / 5.149 | |
| Task 2 on Resource 1 | 17998 | 7718 / 0.121 | |
| Task 5 on Resource 2 | 12600 | 28102 / 0.439 | |
| Task 6 on Resource 2 | 900 | 10079 / 0.157 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58441 | 3294 / 51.47 | 3065 |
| timer | 51407 | 5113 / 79.89 | 3113 |
| intake | 11944 | 2428 / 37.94 | 2177 |
| lock | 77397 | 516 / 8.06 | 514 |
| unlock | 76497 | 1771 / 27.67 | 1553 |
| job_end | 55516 | 2053 / 32.08 | 1738 |
| now | 3915523 | 290 / 4.53 | 287 |
| raise | 6000 | 1933 / 30.20 | 1878 |
| dma | 8999 | 796 / 12.44 | 616 |
| epilogue | 58441 | 1340 / 20.94 | 693 |
| restart | 900 | 5113 / 79.89 | 4913 |
| enforce | 2925 | 5113 / 79.89 | 3878 |
| view | 72342 | 329 / 5.14 | 295 |

Entries that interrupted an executing Job: Task 0: 2743, Task 1: 31, Task 2: 29914, Task 3: 5588, Task 4: 175, Task 5: 1635, Task 6: 1223

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8245 cycles; Task 1: 2 (timer, intake), 5338 cycles; Task 2: 6 (dispatch, timer, intake), 17532 cycles; Task 3: 3 (dispatch, timer, intake), 8607 cycles; Task 4: 3 (dispatch, timer), 10469 cycles; Task 5: 4 (dispatch, timer, intake), 11326 cycles; Task 6: 3 (dispatch, timer, intake), 8503 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4112 cycles
- Task 0 at 179940.000 ms, 3306 cycles
- Task 2 at 179945.000 ms, 3298 cycles
- Task 0 at 179950.000 ms, 3756 cycles
- Task 5 at 179950.000 ms, 3756 cycles
- Task 0 at 179960.000 ms, 3566 cycles
- Task 3 at 179960.000 ms, 3566 cycles
- Task 2 at 179965.000 ms, 7438 cycles
- Task 0 at 179970.000 ms, 4308 cycles
- Task 5 at 179975.000 ms, 3306 cycles
- Task 0 at 179980.000 ms, 3306 cycles
- Task 0 at 179990.000 ms, 3262 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4172883 of them, the longest 24044 cycles (375.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3988225 |
| 1024 to 2047 (16.0 to 32.0 µs) | 68054 |
| 2048 to 4095 (32.0 to 64.0 µs) | 32750 |
| 4096 to 8191 (64.0 to 128.0 µs) | 63256 |
| 8192 to 16383 (128.0 to 256.0 µs) | 20368 |
| 16384 to 32767 (256.0 to 512.0 µs) | 230 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58207 | 24044 / 375.7 |
| timer | 19281 | 20990 / 328.0 |
| job_end | 4062290 | 2318 / 36.2 |
| epilogue | 33105 | 13694 / 214.0 |

The longest one's 7 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 616 | 616 / 9.6 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 871 | 4303 | 3432 / 53.6 | 255 / 4.0 |
| 3 | timer, exception 22 pending | 4603 | 8183 | 3580 / 55.9 | 300 / 4.7 |
| 4 | intake, exception 40 pending | 8483 | 11476 | 2993 / 46.8 | 300 / 4.7 |
| 5 | dispatch, started a Job, exception 24 pending | 11776 | 15497 | 3721 / 58.1 | 300 / 4.7 |
| 6 | timer, exception 38 pending | 15780 | 20015 | 4235 / 66.2 | 283 / 4.4 |
| 7 | dispatch, started a Job | 20315 | 24044 | 3729 / 58.3 | 300 / 4.7 |

Rust halves 22306 cycles (348.5 µs), between them 1738 cycles (27.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4261723 of them, the longest 7267 cycles (113.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3860 / 60.3 |
| timer | 5954 / 93.0 |
| job_end | 2318 / 36.2 |
| epilogue | 7267 / 113.5 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 325137 | 18050 | 0.340 |
| 1 | 26200 | 6001 | 0.160 |
| 2 | 4842594 | 20997 | 5.320 |
| 3 | 1554925 | 6008 | 4.630 |
| 4 | 51936 | 12027 | 0.160 |
| 5 | 358448 | 7427 | 1.020 |
| 6 | 124885 | 1888 | 0.990 |
| none | 13067875 | 44541 | 15048.720 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8999
log=3375
pulse=11943
echo=5999
blocked_releases=8999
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
  at_ms=179301
  detail=58342
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179301
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=179324
  detail=288738
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179324
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179375
  detail=58386
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179375
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179375
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=179490
  detail=290740
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179490
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=179501
  detail=58322
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179501
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179576
  detail=59519
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179576
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179576
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=179644
  detail=288750
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179644
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=179701
  detail=58334
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179701
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179775
  detail=58366
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179775
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179775
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=179811
  detail=290716
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179811
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=179901
  detail=58334
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179901
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=179964
  detail=288750
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179964
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179975
  detail=58378
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179975
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179975
  detail=1
  prs_lo=128
  prs_hi=0
event=10
  task=255
  at_ms=180000
  detail=0
  prs_lo=0
  prs_hi=0
event=18
  task=255
  at_ms=180000
  detail=0
  prs_lo=0
  prs_hi=0
expected_control=18000
expected_sensor=9000
part0_events=0
RSK-OK
Firmware exited successfully
     Finished in 8.33s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress_short.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` (sha256:6d285d0bf190ebd5217c213dd8893a278179200c4302fe5f84b2ceb11c33c4ed) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:6d285d0bf190ebd5217c213dd8893a278179200c4302fe5f84b2ceb11c33c4ed is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 594 cycles (measured, rsk-hil release-timing record, 77397 runs, max 516 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2037 cycles (measured, rsk-hil release-timing record, 76497 runs, max 1771 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3789 cycles (measured, rsk-hil release-timing record, 58441 runs, max 3294 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 3902 cycles (measured, rsk-hil release-timing record, 55516 runs, max 3393 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 5880 cycles (measured, rsk-hil release-timing record, 51407 runs, max 5113 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2636 cycles (measured, rsk-hil release-timing record, 11944 runs, max 2292 +15%, scenarios: nrf52840_stress_short (180 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8358 cycles (measured, rsk-hil release-timing record, 4261723 runs, max 7267 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7267 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5113; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 24044 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 5880 cycles (measured, rsk-hil release-timing record, 51407 runs, max 5113 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 5880 cycles (measured, rsk-hil release-timing record, 2925 runs, max 5113 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 10898 cycles (measured, rsk-hil release-timing record, 40495 runs, max 9476 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 334 cycles (measured, rsk-hil release-timing record, 3915523 runs, max 290 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 916 cycles (measured, rsk-hil release-timing record, 8999 runs, max 796 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 379 cycles (measured, rsk-hil release-timing record, 72342 runs, max 329 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 5880 cycles (measured, rsk-hil release-timing record, 900 runs, max 5113 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 98 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 8.947 | 10.000 | 0.767 | 18000 | within |
| `part0.echo` | A | 9.785 | 20.000 | 0.321 | 5999 | within |
| `part0.sensor` | A | 13.826 | 20.000 | 5.953 | 8999 | within |
| `part1.log` | C | 40.859 | 40.000 | 4.640 | 3375 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 14.840 | 15.000 | 5.988 | 11943 | within |
| `part2.filter` | B | 18.007 | 25.000 | 6.558 | 6300 | within |
| `part2.sampler` | B | 100.358 | 100.000 | 12.027 | 900 | not schedulable: no WCRT to hold |

Verdict: **pass**
