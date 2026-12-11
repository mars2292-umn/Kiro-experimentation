# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:600677f96637874b6055a56d14056f97d12b160a5bc78d5550597812cd98be69

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3683 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5178217 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (225 below 4 ticks, 868 below 8, 1874 below 16); 104518 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 11294 cycles (176.5 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.770 ms (49300 cycles) against WCRT 8.722 ms (558200 cycles); part0.echo: 121999 Jobs, response at most 0.372 ms (23792 cycles) against WCRT 9.137 ms (584800 cycles); part0.sensor: 182999 Jobs, response at most 5.984 ms (382996 cycles) against WCRT 9.295 ms (594900 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242850 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2269 cycles (35.5 µs), mean 2038 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2113 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54901 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25280 cycles (395.0 µs) over 84282833 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7469 cycles (116.7 µs) over 86101159 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242849 response edges inside the run (target counted 242849) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.3 % of the run, the Kernel 36.6 % over 27434636 entries; runs per Task [366770, 122040, 427012, 122326, 244467, 151028, 38324] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 25554 cycles (0.399 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24960 cycles (0.390 ms at 100000 samples/s; 366770 runs for 366000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 307 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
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
| 0 | 365999 | 9758 / 152.5 | 3663 | 2^12:337871 2^13:27571 2^14:557 |
| 2 | 182999 | 11294 / 176.5 | 3471 | 2^12:169801 2^13:12764 2^14:434 |
| 3 | 91499 | 9758 / 152.5 | 3663 | 2^12:88139 2^13:3227 2^14:133 |
| 5 | 146399 | 11294 / 176.5 | 3739 | 2^12:136463 2^13:9478 2^14:458 |
| 6 | 36599 | 9758 / 152.5 | 3974 | 2^12:33994 2^13:2550 2^14:55 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.770 | 0 | 0 | 0 |
| 1 | 121999 | 0.372 | 0 | 0 | 0 |
| 2 | 182999 | 5.984 | 0 | 0 | 0 |
| 3 | 68625 | 4.639 | 0 | 0 | 0 |
| 4 | 242849 | 6.061 | 242850 | 2269 | 2038 |
| 5 | 128100 | 6.631 | 0 | 0 | 0 |
| 6 | 18300 | 12.061 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 25554 / 0.399 (min 10966, mean 12580) | 0 above the Budget; 2^14:360989 2^15:5011 |
| Task 1 entry | 121999 | 14422 / 0.225 (min 3678, mean 3812) | 0 above the Budget; 2^12:121656 2^13:69 2^14:274 |
| Task 2 entry | 182999 | 352551 / 5.509 (min 338314, mean 340988) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 209423 / 3.272 (min 188123, mean 197312) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242849 | 16570 / 0.259 (min 3754, mean 3843) | 0 above the Budget; 2^12:241169 2^13:300 2^14:1379 2^15:1 |
| Task 5 entry | 128100 | 42398 / 0.662 (min 22574, mean 28901) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 43306 / 0.677 (min 19966, mean 30634) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11569 / 0.181 | |
| Task 0 on Resource 1 | 366000 | 11558 / 0.181 | |
| Task 2 on Resource 0 | 182999 | 330402 / 5.163 | |
| Task 2 on Resource 1 | 365998 | 11184 / 0.175 | |
| Task 5 on Resource 2 | 256200 | 31594 / 0.494 | |
| Task 6 on Resource 2 | 18300 | 10141 / 0.158 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188350 | 3282 / 51.28 | 3057 |
| timer | 1045168 | 5317 / 83.08 | 3063 |
| intake | 242850 | 2434 / 38.03 | 2163 |
| lock | 1573797 | 513 / 8.02 | 512 |
| unlock | 1555497 | 1777 / 27.77 | 1559 |
| job_end | 1128872 | 2044 / 31.94 | 1734 |
| now | 79061627 | 294 / 4.59 | 293 |
| raise | 122000 | 1938 / 30.28 | 1871 |
| dma | 182999 | 788 / 12.31 | 619 |
| epilogue | 1188347 | 1352 / 21.12 | 694 |
| restart | 18300 | 5317 / 83.08 | 5089 |
| enforce | 59475 | 5317 / 83.08 | 3888 |
| view | 1471046 | 335 / 5.23 | 301 |

Entries that interrupted an executing Job: Task 0: 53742, Task 1: 618, Task 2: 610970, Task 3: 114048, Task 4: 3366, Task 5: 33401, Task 6: 24540

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 10795 cycles; Task 1: 3 (timer, intake), 7941 cycles; Task 2: 6 (dispatch, timer, intake), 17475 cycles; Task 3: 4 (dispatch, timer, intake), 11292 cycles; Task 4: 4 (dispatch, timer), 12096 cycles; Task 5: 4 (dispatch, timer, intake), 11633 cycles; Task 6: 4 (dispatch, timer, intake), 11185 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 3601 cycles
- Task 0 at 3659940.000 ms, 3222 cycles
- Task 2 at 3659945.000 ms, 3230 cycles
- Task 0 at 3659950.000 ms, 4437 cycles
- Task 5 at 3659950.000 ms, 4437 cycles
- Task 0 at 3659960.000 ms, 3498 cycles
- Task 3 at 3659960.000 ms, 3498 cycles
- Task 2 at 3659965.000 ms, 4237 cycles
- Task 0 at 3659970.000 ms, 4105 cycles
- Task 5 at 3659975.000 ms, 3234 cycles
- Task 0 at 3659980.000 ms, 3222 cycles
- Task 0 at 3659990.000 ms, 3178 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 84282833 of them, the longest 25280 cycles (395.0 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 80541063 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1372281 |
| 2048 to 4095 (32.0 to 64.0 µs) | 666549 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1286913 |
| 8192 to 16383 (128.0 to 256.0 µs) | 411145 |
| 16384 to 32767 (256.0 to 512.0 µs) | 4882 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1182988 | 25280 / 395.0 |
| timer | 393071 | 24045 / 375.7 |
| job_end | 82036558 | 5685 / 88.8 |
| epilogue | 670216 | 15597 / 243.7 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 618 | 618 / 9.7 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 877 | 4467 | 3590 / 56.1 | 259 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4766 | 9235 | 4469 / 69.8 | 299 / 4.7 |
| 4 | epilogue, exception 56 pending | 9469 | 10252 | 783 / 12.2 | 234 / 3.7 |
| 5 | dispatch, started a Job, exception 24 pending | 10576 | 14129 | 3553 / 55.5 | 324 / 5.1 |
| 6 | timer, exception 22 pending | 14456 | 17971 | 3515 / 54.9 | 327 / 5.1 |
| 7 | intake, exception 40 pending | 18270 | 21219 | 2949 / 46.1 | 299 / 4.7 |
| 8 | dispatch, started a Job | 21518 | 25280 | 3762 / 58.8 | 299 / 4.7 |

Rust halves 23239 cycles (363.1 µs), between them 2041 cycles (31.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 86101159 of them, the longest 7469 cycles (116.7 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3865 / 60.4 |
| timer | 6350 / 99.2 |
| job_end | 2318 / 36.2 |
| epilogue | 7469 / 116.7 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6638452 | 366770 | 0.390 |
| 1 | 540300 | 122040 | 0.210 |
| 2 | 98605962 | 427012 | 5.330 |
| 3 | 31590575 | 122326 | 4.670 |
| 4 | 1067453 | 244467 | 0.170 |
| 5 | 7348892 | 151028 | 1.000 |
| 6 | 2544602 | 38324 | 1.020 |
| none | 219881876 | 905649 | 14255.800 |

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
pulse=242849
echo=121999
blocked_releases=182999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=307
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
  detail=58572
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
  detail=288620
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
  detail=57812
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
  detail=290878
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
  detail=58556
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
  detail=58840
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
  detail=289044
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
  detail=58572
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
  detail=58824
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
  detail=290597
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
  detail=58576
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
  detail=290878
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
  detail=58844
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
     Finished in 8.35s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json, with docs/hil/kernel_timing_nrf52840_response.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:600677f96637874b6055a56d14056f97d12b160a5bc78d5550597812cd98be69) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:6dfbad09b31e89c49e0855c2c8c68b7de09811fbcea86b93ae8bce1316cf5705 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,response)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 653 cycles (measured, rsk-hil release-timing record, 715 runs, max 522 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2298 cycles (measured, rsk-hil release-timing record, 714 runs, max 1838 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4052 cycles (measured, rsk-hil release-timing record, 556 runs, max 3241 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4274 cycles (measured, rsk-hil release-timing record, 551 runs, max 3419 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6115 cycles (measured, rsk-hil release-timing record, 1045168 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2610 cycles (measured, rsk-hil release-timing record, 242850 runs, max 2269 +15%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8590 cycles (measured, rsk-hil release-timing record, 86101159 runs, max 7469 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7469 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5317; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 25280 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6115 cycles (measured, rsk-hil release-timing record, 1045168 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6115 cycles (measured, rsk-hil release-timing record, 59475 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_hm: 3204 cycles (measured, rsk-hil release-timing record, 3 runs, max 2563 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one fault entry applying the Partition's fault response (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12989 cycles (measured, rsk-hil release-timing record, 823495 runs, max 11294 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 365 cycles (measured, rsk-hil release-timing record, 44742 runs, max 292 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 984 cycles (measured, rsk-hil release-timing record, 2 runs, max 787 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 412 cycles (measured, rsk-hil release-timing record, 717 runs, max 329 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6115 cycles (measured, rsk-hil release-timing record, 18300 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stop: 5563 cycles (measured, rsk-hil release-timing record, 1 runs, max 4450 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2820 cycles (measured, rsk-hil release-timing record, 277 runs, max 2256 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1228 cycles (measured, rsk-hil release-timing record, 369 runs, max 982 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 103 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 0.000 | 10.000 | 0.770 | 366000 | NOT SCHEDULABLE (highest level) |
| `part0.echo` | A | 0.000 | 20.000 | 0.372 | 121999 | NOT SCHEDULABLE (highest level) |
| `part0.sensor` | A | 0.000 | 20.000 | 5.984 | 182999 | NOT SCHEDULABLE (highest level) |
| `part1.log` | C | 0.000 | 40.000 | 4.639 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 0.000 | 15.000 | 6.061 | 242849 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 0.000 | 25.000 | 6.631 | 128100 | not schedulable: no WCRT to hold |
| `part2.sampler` | B | 0.000 | 100.000 | 12.061 | 18300 | not schedulable: no WCRT to hold |

Verdict: **FAIL**
