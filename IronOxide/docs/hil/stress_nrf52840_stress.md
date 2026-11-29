# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:dfebaadab1cb7294a5955ede8e7eff7af9c919ddfdd158e8f9f562960b5931ec

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.2 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 3682 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5278241 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (325 below 4 ticks, 1170 below 8, 4507 below 16); 136347 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9141 cycles (142.8 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.758 ms (48508 cycles) against WCRT 8.934 ms (571800 cycles); part0.echo: 121999 Jobs, response at most 0.365 ms (23352 cycles) against WCRT 9.341 ms (597800 cycles); part0.sensor: 182999 Jobs, response at most 5.998 ms (383848 cycles) against WCRT 9.489 ms (607300 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242892 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2231 cycles (34.9 µs), mean 1997 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2071 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54901 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 23868 cycles (372.9 µs) over 91764930 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7202 cycles (112.5 µs) over 93689377 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242891 response edges inside the run (target counted 242891) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.1 % of the run, the Kernel 36.5 % over 26838474 entries; runs per Task [366824, 122048, 427018, 120642, 245890, 151180, 37430] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21400 cycles (0.334 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 20480 cycles (0.320 ms at 100000 samples/s; 366824 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 337 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 205 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9141 / 142.8 | 3561 | 2^12:360257 2^13:5333 2^14:409 |
| 2 | 182999 | 8845 / 138.2 | 3314 | 2^12:173540 2^13:9440 2^14:19 |
| 3 | 91499 | 8989 / 140.5 | 3565 | 2^12:89873 2^13:1290 2^14:336 |
| 5 | 146399 | 9141 / 142.8 | 3598 | 2^12:142524 2^13:3859 2^14:16 |
| 6 | 36599 | 9141 / 142.8 | 3820 | 2^12:36566 2^13:30 2^14:3 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.758 | 0 | 0 | 0 |
| 1 | 121999 | 0.365 | 0 | 0 | 0 |
| 2 | 182999 | 5.998 | 0 | 0 | 0 |
| 3 | 68625 | 4.615 | 0 | 0 | 0 |
| 4 | 242891 | 6.040 | 242892 | 2231 | 1997 |
| 5 | 128100 | 6.617 | 0 | 0 | 0 |
| 6 | 18300 | 11.980 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 21400 / 0.334 (min 10556, mean 12154) | 0 above the Budget; 2^14:359830 2^15:6170 |
| Task 1 entry | 121999 | 14177 / 0.222 (min 3532, mean 3655) | 0 above the Budget; 2^12:121679 2^13:58 2^14:262 |
| Task 2 entry | 182999 | 350896 / 5.483 (min 337507, mean 339691) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 207678 / 3.245 (min 187978, mean 197331) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242891 | 17185 / 0.269 (min 3608, mean 4047) | 0 above the Budget; 2^12:218899 2^13:21448 2^14:2541 2^15:3 |
| Task 5 entry | 128100 | 41422 / 0.647 (min 21458, mean 29073) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 45232 / 0.707 (min 22672, mean 32166) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11051 / 0.173 | |
| Task 0 on Resource 1 | 366000 | 10948 / 0.171 | |
| Task 2 on Resource 0 | 182999 | 328939 / 5.140 | |
| Task 2 on Resource 1 | 365998 | 7425 / 0.116 | |
| Task 5 on Resource 2 | 256200 | 27550 / 0.430 | |
| Task 6 on Resource 2 | 18300 | 9566 / 0.149 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188390 | 3108 / 48.56 | 2900 |
| timer | 1176895 | 5152 / 80.50 | 2928 |
| intake | 242892 | 2361 / 36.89 | 2111 |
| lock | 1573797 | 462 / 7.22 | 460 |
| unlock | 1555497 | 1718 / 26.84 | 1515 |
| job_end | 1128914 | 1976 / 30.88 | 1690 |
| now | 86517994 | 233 / 3.64 | 231 |
| raise | 122000 | 1916 / 29.94 | 1855 |
| dma | 182999 | 729 / 11.39 | 555 |
| epilogue | 1188389 | 1269 / 19.83 | 624 |
| restart | 18300 | 5152 / 80.50 | 4947 |
| enforce | 59475 | 5152 / 80.50 | 3719 |
| view | 1470039 | 327 / 5.11 | 292 |

Entries that interrupted an executing Job: Task 0: 56780, Task 1: 584, Task 2: 606512, Task 3: 126527, Task 4: 27649, Task 5: 76163, Task 6: 52869

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8026 cycles; Task 1: 3 (timer, intake), 7874 cycles; Task 2: 6 (dispatch, timer, intake), 16921 cycles; Task 3: 3 (dispatch, timer, intake), 8268 cycles; Task 4: 4 (dispatch, timer), 11494 cycles; Task 5: 4 (dispatch, timer, intake), 11009 cycles; Task 6: 5 (dispatch, timer, intake), 13558 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 3549 cycles
- Task 0 at 3659940.000 ms, 3117 cycles
- Task 2 at 3659945.000 ms, 3121 cycles
- Task 0 at 3659950.000 ms, 4105 cycles
- Task 5 at 3659950.000 ms, 4105 cycles
- Task 0 at 3659960.000 ms, 3385 cycles
- Task 3 at 3659960.000 ms, 3385 cycles
- Task 2 at 3659965.000 ms, 3885 cycles
- Task 0 at 3659970.000 ms, 3797 cycles
- Task 5 at 3659975.000 ms, 3125 cycles
- Task 0 at 3659980.000 ms, 3117 cycles
- Task 0 at 3659990.000 ms, 3073 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 91764930 of them, the longest 23868 cycles (372.9 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 87944458 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1366414 |
| 2048 to 4095 (32.0 to 64.0 µs) | 771289 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1374787 |
| 8192 to 16383 (128.0 to 256.0 µs) | 302202 |
| 16384 to 32767 (256.0 to 512.0 µs) | 5780 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1148534 | 23868 / 372.9 |
| timer | 529572 | 21293 / 332.7 |
| job_end | 89432762 | 5677 / 88.7 |
| epilogue | 654062 | 14970 / 233.9 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 547 | 547 / 8.5 | 0 / 0.0 |
| 2 | timer, enforced an Overrun, an unwind follows, exception 24 pending | 805 | 4901 | 4096 / 64.0 | 258 / 4.0 |
| 3 | epilogue, exception 24 pending | 5128 | 5820 | 692 / 10.8 | 227 / 3.5 |
| 4 | timer, exception 22 pending | 6105 | 9255 | 3150 / 49.2 | 285 / 4.5 |
| 5 | intake, exception 40 pending | 9544 | 12107 | 2563 / 40.0 | 289 / 4.5 |
| 6 | dispatch, started a Job, exception 24 pending | 12396 | 15735 | 3339 / 52.2 | 289 / 4.5 |
| 7 | timer, exception 38 pending | 16013 | 20059 | 4046 / 63.2 | 278 / 4.3 |
| 8 | dispatch, started a Job | 20354 | 23868 | 3514 / 54.9 | 295 / 4.6 |

Rust halves 21947 cycles (342.9 µs), between them 1921 cycles (30.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 93689377 of them, the longest 7202 cycles (112.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3659 / 57.2 |
| timer | 6006 / 93.8 |
| job_end | 2288 / 35.8 |
| epilogue | 7202 / 112.5 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6417699 | 366824 | 0.320 |
| 1 | 518471 | 122048 | 0.210 |
| 2 | 98220561 | 427018 | 5.360 |
| 3 | 31561344 | 120642 | 4.600 |
| 4 | 1168805 | 245890 | 0.190 |
| 5 | 7190152 | 151180 | 0.890 |
| 6 | 2576200 | 37430 | 1.010 |
| none | 220551568 | 906740 | 14176.660 |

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
pulse=242891
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=337
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=205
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
  detail=58505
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
  detail=289547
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
  detail=52003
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
  detail=288500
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
  detail=58417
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
  detail=52003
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
  detail=288699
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
  detail=58509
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
  detail=51971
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
  detail=288760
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
  detail=58465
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
  detail=291772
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
  detail=52019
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
     Finished in 7.97s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 2. 

Not judged: the Analyzer rejected the inputs: [R28.4] the WCET of Task `part2.filter` (51778 cycles) exceeds its Budget (51200 cycles)
