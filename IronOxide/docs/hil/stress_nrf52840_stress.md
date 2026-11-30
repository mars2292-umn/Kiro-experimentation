# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:8a1c0ced37f1d58167b9de644e07253ad9d900a762aa9a3d9ea51125fbfd79ac

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 3687 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5261839 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (418 below 4 ticks, 632 below 8, 1556 below 16); 135146 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 10085 cycles (157.6 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.759 ms (48584 cycles) against WCRT 8.934 ms (571800 cycles); part0.echo: 121999 Jobs, response at most 0.313 ms (20056 cycles) against WCRT 9.341 ms (597800 cycles); part0.sensor: 182999 Jobs, response at most 5.947 ms (380624 cycles) against WCRT 9.489 ms (607300 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242912 intakes against at most 244001 MIT windows of 15 ms (99.6 % of the windows); intake handler at most 2231 cycles (34.9 µs), mean 2000 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2074 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54900 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 24706 cycles (386.0 µs) over 90714338 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7202 cycles (112.5 µs) over 92639160 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242911 response edges inside the run (target counted 242911) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.1 % of the run, the Kernel 36.0 % over 29075142 entries; runs per Task [366776, 122039, 427011, 122370, 244274, 151096, 38360] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 24576 cycles (0.384 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 23680 cycles (0.370 ms at 100000 samples/s; 366776 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 333 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 202 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 9509 / 148.6 | 3640 | 2^12:339111 2^13:26638 2^14:250 |
| 2 | 182999 | 10085 / 157.6 | 3336 | 2^12:173710 2^13:9001 2^14:288 |
| 3 | 91499 | 9509 / 148.6 | 3540 | 2^12:90368 2^13:1078 2^14:53 |
| 5 | 146399 | 10085 / 157.6 | 3668 | 2^12:120683 2^13:25576 2^14:140 |
| 6 | 36599 | 9509 / 148.6 | 3845 | 2^12:36112 2^13:461 2^14:26 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.759 | 0 | 0 | 0 |
| 1 | 121999 | 0.313 | 0 | 0 | 0 |
| 2 | 182999 | 5.947 | 0 | 0 | 0 |
| 3 | 68625 | 4.601 | 0 | 0 | 0 |
| 4 | 242911 | 6.017 | 242912 | 2231 | 2000 |
| 5 | 128100 | 6.614 | 0 | 0 | 0 |
| 6 | 18300 | 11.945 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 24576 / 0.384 (min 10624, mean 12200) | 0 above the Budget; 2^14:361426 2^15:4574 |
| Task 1 entry | 121999 | 10537 / 0.165 (min 3544, mean 3681) | 0 above the Budget; 2^12:121416 2^13:63 2^14:520 |
| Task 2 entry | 182999 | 353067 / 5.517 (min 337591, mean 340057) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 210710 / 3.292 (min 188138, mean 197192) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242911 | 14445 / 0.226 (min 3620, mean 4022) | 0 above the Budget; 2^12:219951 2^13:21800 2^14:1160 |
| Task 5 entry | 128100 | 41150 / 0.643 (min 21550, mean 28592) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 45360 / 0.709 (min 22860, mean 32258) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11108 / 0.174 | |
| Task 0 on Resource 1 | 366000 | 11109 / 0.174 | |
| Task 2 on Resource 0 | 182999 | 329328 / 5.146 | |
| Task 2 on Resource 1 | 365998 | 11022 / 0.172 | |
| Task 5 on Resource 2 | 256200 | 30386 / 0.475 | |
| Task 6 on Resource 2 | 18300 | 9527 / 0.149 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188409 | 3108 / 48.56 | 2900 |
| timer | 1159232 | 5152 / 80.50 | 2934 |
| intake | 242912 | 2361 / 36.89 | 2113 |
| lock | 1573797 | 460 / 7.19 | 458 |
| unlock | 1555497 | 1716 / 26.81 | 1513 |
| job_end | 1128934 | 1990 / 31.09 | 1696 |
| now | 85485381 | 229 / 3.58 | 227 |
| raise | 122000 | 1913 / 29.89 | 1851 |
| dma | 182999 | 728 / 11.38 | 555 |
| epilogue | 1188409 | 1269 / 19.83 | 624 |
| restart | 18300 | 5152 / 80.50 | 4944 |
| enforce | 59475 | 5152 / 80.50 | 3718 |
| view | 1471006 | 327 / 5.11 | 292 |

Entries that interrupted an executing Job: Task 0: 53635, Task 1: 1103, Task 2: 608958, Task 3: 132142, Task 4: 24451, Task 5: 74477, Task 6: 55827

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 10439 cycles; Task 1: 2 (timer, intake), 5129 cycles; Task 2: 6 (dispatch, timer, intake), 16995 cycles; Task 3: 4 (dispatch, timer, intake), 10765 cycles; Task 4: 3 (dispatch, timer), 9185 cycles; Task 5: 4 (dispatch, timer, intake), 11309 cycles; Task 6: 5 (dispatch, timer, intake), 13558 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 3733 cycles
- Task 0 at 3659940.000 ms, 3117 cycles
- Task 2 at 3659945.000 ms, 3113 cycles
- Task 0 at 3659950.000 ms, 4153 cycles
- Task 5 at 3659950.000 ms, 4153 cycles
- Task 0 at 3659960.000 ms, 3381 cycles
- Task 3 at 3659960.000 ms, 3381 cycles
- Task 2 at 3659965.000 ms, 6713 cycles
- Task 0 at 3659970.000 ms, 3749 cycles
- Task 5 at 3659975.000 ms, 3121 cycles
- Task 0 at 3659980.000 ms, 3117 cycles
- Task 0 at 3659990.000 ms, 3073 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 90714338 of them, the longest 24706 cycles (386.0 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 86899852 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1360952 |
| 2048 to 4095 (32.0 to 64.0 µs) | 779411 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1365423 |
| 8192 to 16383 (128.0 to 256.0 µs) | 305971 |
| 16384 to 32767 (256.0 to 512.0 µs) | 2729 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1149224 | 24119 / 376.9 |
| timer | 512119 | 24706 / 386.0 |
| job_end | 88382821 | 5633 / 88.0 |
| epilogue | 670174 | 14970 / 233.9 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 56 pending | 0 | 2350 | 2350 / 36.7 | 0 / 0.0 |
| 2 | epilogue, exception 56 pending | 2540 | 3259 | 719 / 11.2 | 190 / 3.0 |
| 3 | dispatch, started a Job, exception 24 pending | 3544 | 6904 | 3360 / 52.5 | 285 / 4.5 |
| 4 | timer, exception 24 pending | 7182 | 10525 | 3343 / 52.2 | 278 / 4.3 |
| 5 | timer, exception 22 pending | 10820 | 14177 | 3357 / 52.5 | 295 / 4.6 |
| 6 | intake, exception 40 pending | 14472 | 17336 | 2864 / 44.8 | 295 / 4.6 |
| 7 | dispatch, started a Job, exception 24 pending | 17631 | 21177 | 3546 / 55.4 | 295 / 4.6 |
| 8 | timer | 21455 | 24706 | 3251 / 50.8 | 278 / 4.3 |

Rust halves 22790 cycles (356.1 µs), between them 1916 cycles (29.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 92639160 of them, the longest 7202 cycles (112.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3668 / 57.3 |
| timer | 6116 / 95.6 |
| job_end | 2280 / 35.6 |
| epilogue | 7202 / 112.5 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6447266 | 366776 | 0.370 |
| 1 | 524326 | 122039 | 0.160 |
| 2 | 98330068 | 427011 | 5.430 |
| 3 | 31566636 | 122370 | 4.670 |
| 4 | 1153367 | 244274 | 0.160 |
| 5 | 7279967 | 151096 | 0.970 |
| 6 | 2600316 | 38360 | 1.000 |
| none | 220754438 | 905813 | 17892.850 |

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
pulse=242911
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=333
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=202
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
  detail=59049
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
  detail=289367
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
  detail=58283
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
  detail=289459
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
  detail=59061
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
  at_ms=3659576
  detail=58523
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659576
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659576
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=3659644
  detail=289459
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
  detail=59033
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
  detail=59127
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
  detail=288908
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
  detail=59033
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
  detail=289459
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
  detail=58267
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
     Finished in 8.59s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:8a1c0ced37f1d58167b9de644e07253ad9d900a762aa9a3d9ea51125fbfd79ac) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 575 cycles (measured, rsk-hil release-timing record, 1573797 runs, max 460 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2200 cycles (measured, rsk-hil release-timing record, 317 runs, max 1760 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3885 cycles (measured, rsk-hil release-timing record, 1188409 runs, max 3108 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4074 cycles (measured, rsk-hil release-timing record, 1128934 runs, max 3259 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6440 cycles (measured, rsk-hil release-timing record, 1159232 runs, max 5152 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2789 cycles (measured, rsk-hil release-timing record, 242912 runs, max 2231 +25%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 9003 cycles (measured, rsk-hil release-timing record, 92639160 runs, max 7202 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7202 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5152; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 24706 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6440 cycles (measured, rsk-hil release-timing record, 1159232 runs, max 5152 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6440 cycles (measured, rsk-hil release-timing record, 59475 runs, max 5152 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12607 cycles (measured, rsk-hil release-timing record, 823495 runs, max 10085 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 292 cycles (measured, rsk-hil release-timing record, 39662 runs, max 233 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 930 cycles (measured, rsk-hil release-timing record, 1 runs, max 744 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 730 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6440 cycles (measured, rsk-hil release-timing record, 18300 runs, max 5152 +25%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2734 cycles (measured, rsk-hil release-timing record, 157 runs, max 2187 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 157 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 99 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.596 | 10.000 | 0.759 | 366000 | within |
| `part0.echo` | A | 12.108 | 20.000 | 0.313 | 121999 | within |
| `part0.sensor` | A | 14.188 | 20.000 | 5.947 | 182999 | within |
| `part1.log` | C | 41.637 | 40.000 | 4.601 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 15.110 | 15.000 | 6.017 | 242911 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 18.285 | 25.000 | 6.614 | 128100 | within |
| `part2.sampler` | B | 102.165 | 100.000 | 11.945 | 18300 | not schedulable: no WCRT to hold |

Verdict: **pass**
