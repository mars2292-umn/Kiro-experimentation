# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:fff1245a849425332c63d201acb315b953386bbd3209c2e979c5ee51ca6d098b

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.4 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3684 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5180622 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (155 below 4 ticks, 314 below 8, 739 below 16); 98465 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 10435 cycles (163.0 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.771 ms (49332 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 121999 Jobs, response at most 0.323 ms (20668 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 182999 Jobs, response at most 5.988 ms (383208 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242830 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2265 cycles (35.4 µs), mean 2039 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2114 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54900 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25651 cycles (400.8 µs) over 83081560 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7538 cycles (117.8 µs) over 84872754 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242829 response edges inside the run (target counted 242829) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.3 % of the run, the Kernel 36.5 % over 27830384 entries; runs per Task [366947, 122051, 427022, 122496, 245215, 151184, 38296] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 25948 cycles (0.405 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24960 cycles (0.390 ms at 100000 samples/s; 366947 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 302 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 183 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 365999 | 10435 / 163.0 | 3844 | 2^12:256137 2^13:109105 2^14:757 |
| 2 | 182999 | 10262 / 160.3 | 3533 | 2^12:167732 2^13:14869 2^14:398 |
| 3 | 91499 | 9674 / 151.2 | 3793 | 2^12:71939 2^13:19472 2^14:88 |
| 5 | 146399 | 9843 / 153.8 | 3860 | 2^12:108898 2^13:37053 2^14:448 |
| 6 | 36599 | 9674 / 151.2 | 4105 | 2^12:17994 2^13:18555 2^14:50 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.771 | 0 | 0 | 0 |
| 1 | 121999 | 0.323 | 0 | 0 | 0 |
| 2 | 182999 | 5.988 | 0 | 0 | 0 |
| 3 | 68625 | 4.639 | 0 | 0 | 0 |
| 4 | 242829 | 6.038 | 242830 | 2265 | 2039 |
| 5 | 128100 | 6.634 | 0 | 0 | 0 |
| 6 | 18300 | 12.117 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 25948 / 0.405 (min 10982, mean 12680) | 0 above the Budget; 2^14:360188 2^15:5812 |
| Task 1 entry | 121999 | 11080 / 0.173 (min 3670, mean 3808) | 0 above the Budget; 2^12:121510 2^13:65 2^14:424 |
| Task 2 entry | 182999 | 352529 / 5.508 (min 338325, mean 340767) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 211476 / 3.304 (min 187840, mean 197200) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242829 | 15272 / 0.239 (min 3746, mean 3856) | 0 above the Budget; 2^12:240523 2^13:253 2^14:2053 |
| Task 5 entry | 128100 | 42864 / 0.670 (min 22672, mean 29190) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 43868 / 0.685 (min 20130, mean 30825) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11859 / 0.185 | |
| Task 0 on Resource 1 | 366000 | 11788 / 0.184 | |
| Task 2 on Resource 0 | 182999 | 330071 / 5.157 | |
| Task 2 on Resource 1 | 365998 | 7907 / 0.124 | |
| Task 5 on Resource 2 | 256200 | 28178 / 0.440 | |
| Task 6 on Resource 2 | 18300 | 10188 / 0.159 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188327 | 3297 / 51.52 | 3060 |
| timer | 1041580 | 5400 / 84.38 | 3178 |
| intake | 242830 | 2404 / 37.56 | 2165 |
| lock | 1573797 | 506 / 7.91 | 504 |
| unlock | 1555497 | 1762 / 27.53 | 1557 |
| job_end | 1128852 | 2034 / 31.78 | 1733 |
| now | 77836873 | 294 / 4.59 | 291 |
| raise | 122000 | 1940 / 30.31 | 1875 |
| dma | 182999 | 790 / 12.34 | 619 |
| epilogue | 1188327 | 1341 / 20.95 | 686 |
| restart | 18300 | 5400 / 84.38 | 5181 |
| enforce | 59475 | 5400 / 84.38 | 4032 |
| view | 1472077 | 333 / 5.20 | 298 |

Entries that interrupted an executing Job: Task 0: 59755, Task 1: 913, Task 2: 604299, Task 3: 114469, Task 4: 4722, Task 5: 33786, Task 6: 24392

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 11154 cycles; Task 1: 2 (timer, intake), 5412 cycles; Task 2: 6 (dispatch, timer, intake), 17788 cycles; Task 3: 4 (dispatch, timer, intake), 11426 cycles; Task 4: 3 (dispatch, timer), 9725 cycles; Task 5: 4 (dispatch, timer, intake), 11926 cycles; Task 6: 4 (dispatch, timer, intake), 11478 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 3947 cycles
- Task 0 at 3659940.000 ms, 3358 cycles
- Task 2 at 3659945.000 ms, 3350 cycles
- Task 0 at 3659950.000 ms, 3939 cycles
- Task 5 at 3659950.000 ms, 3939 cycles
- Task 0 at 3659960.000 ms, 3614 cycles
- Task 3 at 3659960.000 ms, 3614 cycles
- Task 2 at 3659965.000 ms, 4129 cycles
- Task 0 at 3659970.000 ms, 4175 cycles
- Task 5 at 3659975.000 ms, 3354 cycles
- Task 0 at 3659980.000 ms, 3350 cycles
- Task 0 at 3659990.000 ms, 3266 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 83081560 of them, the longest 25651 cycles (400.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 79339356 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1369269 |
| 2048 to 4095 (32.0 to 64.0 µs) | 625927 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1315877 |
| 8192 to 16383 (128.0 to 256.0 µs) | 425765 |
| 16384 to 32767 (256.0 to 512.0 µs) | 5366 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1181998 | 25651 / 400.8 |
| timer | 391851 | 23244 / 363.2 |
| job_end | 80832243 | 6040 / 94.4 |
| epilogue | 675468 | 15666 / 244.8 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 625 | 625 / 9.8 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 882 | 4609 | 3727 / 58.2 | 257 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4906 | 9512 | 4606 / 72.0 | 297 / 4.6 |
| 4 | epilogue, exception 56 pending | 9744 | 10517 | 773 / 12.1 | 232 / 3.6 |
| 5 | dispatch, started a Job, exception 24 pending | 10793 | 14316 | 3523 / 55.0 | 276 / 4.3 |
| 6 | timer, exception 22 pending | 14596 | 18313 | 3717 / 58.1 | 280 / 4.4 |
| 7 | intake, exception 40 pending | 18610 | 21571 | 2961 / 46.3 | 297 / 4.6 |
| 8 | dispatch, started a Job | 21868 | 25651 | 3783 / 59.1 | 297 / 4.6 |

Rust halves 23715 cycles (370.5 µs), between them 1936 cycles (30.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 84872754 of them, the longest 7538 cycles (117.8 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3889 / 60.8 |
| timer | 6471 / 101.1 |
| job_end | 2333 / 36.5 |
| epilogue | 7538 / 117.8 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6679067 | 366947 | 0.390 |
| 1 | 534562 | 122051 | 0.160 |
| 2 | 98542677 | 427022 | 5.380 |
| 3 | 31594777 | 122496 | 4.680 |
| 4 | 1065934 | 245215 | 0.200 |
| 5 | 7399814 | 151184 | 1.020 |
| 6 | 2552821 | 38296 | 1.050 |
| none | 220023564 | 904578 | 15568.230 |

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
pulse=242829
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=302
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=183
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
  detail=58551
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
  detail=289265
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
  detail=58595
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
  at_ms=3659485
  detail=289281
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659485
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=3659501
  detail=58535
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
  detail=58595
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
  detail=290189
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
  detail=58559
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
  detail=58587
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
  detail=290824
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
  detail=58551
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
  at_ms=3659965
  detail=289281
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=3659965
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=3659975
  detail=58595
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
     Finished in 8.27s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:fff1245a849425332c63d201acb315b953386bbd3209c2e979c5ee51ca6d098b) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:fff1245a849425332c63d201acb315b953386bbd3209c2e979c5ee51ca6d098b is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 582 cycles (measured, rsk-hil release-timing record, 1573797 runs, max 506 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2027 cycles (measured, rsk-hil release-timing record, 1555497 runs, max 1762 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3792 cycles (measured, rsk-hil release-timing record, 1188327 runs, max 3297 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 3882 cycles (measured, rsk-hil release-timing record, 1128852 runs, max 3375 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6210 cycles (measured, rsk-hil release-timing record, 1041580 runs, max 5400 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2605 cycles (measured, rsk-hil release-timing record, 242830 runs, max 2265 +15%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8669 cycles (measured, rsk-hil release-timing record, 84872754 runs, max 7538 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7538 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5400; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 25651 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6210 cycles (measured, rsk-hil release-timing record, 1041580 runs, max 5400 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6210 cycles (measured, rsk-hil release-timing record, 59475 runs, max 5400 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12001 cycles (measured, rsk-hil release-timing record, 823495 runs, max 10435 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 339 cycles (measured, rsk-hil release-timing record, 77836873 runs, max 294 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 909 cycles (measured, rsk-hil release-timing record, 182999 runs, max 790 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 383 cycles (measured, rsk-hil release-timing record, 1472077 runs, max 333 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6210 cycles (measured, rsk-hil release-timing record, 18300 runs, max 5400 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 99 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.147 | 10.000 | 0.771 | 366000 | within |
| `part0.echo` | A | 10.000 | 20.000 | 0.323 | 121999 | within |
| `part0.sensor` | A | 14.070 | 20.000 | 5.988 | 182999 | within |
| `part1.log` | C | 41.294 | 40.000 | 4.639 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 15.008 | 15.000 | 6.038 | 242829 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 18.243 | 25.000 | 6.634 | 128100 | within |
| `part2.sampler` | B | 101.377 | 100.000 | 12.117 | 18300 | not schedulable: no WCRT to hold |

Verdict: **pass**
