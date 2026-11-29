# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:52283310731c891448c8c7991d9bb4338c8caaf34a9f156b7dc57265ce6d0fab

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 207 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 259857 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (15 below 4 ticks, 86 below 8, 120 below 16); 6468 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9141 cycles (142.8 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.758 ms (48508 cycles) against WCRT 8.934 ms (571800 cycles); part0.echo: 5999 Jobs, response at most 0.310 ms (19836 cycles) against WCRT 9.341 ms (597800 cycles); part0.sensor: 8999 Jobs, response at most 5.956 ms (381184 cycles) against WCRT 9.489 ms (607300 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11946 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2231 cycles (34.9 µs), mean 1998 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2072 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 22966 cycles (358.8 µs) over 4514399 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7198 cycles (112.5 µs) over 4606963 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11945 response edges inside the run (target counted 11945) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.0 % of the run, the Kernel 44.5 % over 1319275 entries; runs per Task [18041, 6000, 20997, 5967, 12065, 7438, 1858] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21397 cycles (0.334 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 20480 cycles (0.320 ms at 100000 samples/s; 18041 runs for 18000 Jobs) |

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
| 0 | 17999 | 9141 / 142.8 | 3521 | 2^12:17793 2^13:191 2^14:15 |
| 2 | 8999 | 8513 / 133.0 | 3309 | 2^12:8555 2^13:436 2^14:8 |
| 3 | 4499 | 8837 / 138.1 | 3554 | 2^12:4430 2^13:59 2^14:10 |
| 5 | 7199 | 8577 / 134.0 | 3592 | 2^12:7068 2^13:126 2^14:5 |
| 6 | 1799 | 7653 / 119.6 | 3828 | 2^12:1791 2^13:8 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.758 | 0 | 0 | 0 |
| 1 | 5999 | 0.310 | 0 | 0 | 0 |
| 2 | 8999 | 5.956 | 0 | 0 | 0 |
| 3 | 3375 | 4.614 | 0 | 0 | 0 |
| 4 | 11945 | 5.975 | 11946 | 2231 | 1998 |
| 5 | 6300 | 6.557 | 0 | 0 | 0 |
| 6 | 900 | 11.950 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21397 / 0.334 (min 10556, mean 12172) | 0 above the Budget; 2^14:17729 2^15:271 |
| Task 1 entry | 5999 | 10697 / 0.167 (min 3532, mean 3663) | 0 above the Budget; 2^12:5975 2^13:3 2^14:21 |
| Task 2 entry | 8999 | 350896 / 5.483 (min 337559, mean 339563) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 207518 / 3.242 (min 191310, mean 197247) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11945 | 15412 / 0.241 (min 3608, mean 4036) | 0 above the Budget; 2^12:10778 2^13:1068 2^14:99 |
| Task 5 entry | 6300 | 38014 / 0.594 (min 21458, mean 29104) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 41652 / 0.651 (min 22672, mean 32060) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11051 / 0.173 | |
| Task 0 on Resource 1 | 18000 | 10916 / 0.171 | |
| Task 2 on Resource 0 | 8999 | 328898 / 5.139 | |
| Task 2 on Resource 1 | 17998 | 7399 / 0.116 | |
| Task 5 on Resource 2 | 12600 | 27550 / 0.430 | |
| Task 6 on Resource 2 | 900 | 656 / 0.010 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58443 | 3108 / 48.56 | 2900 |
| timer | 57920 | 5148 / 80.44 | 2927 |
| intake | 11946 | 2349 / 36.70 | 2111 |
| lock | 77397 | 462 / 7.22 | 460 |
| unlock | 76497 | 1718 / 26.84 | 1515 |
| job_end | 55518 | 1967 / 30.73 | 1690 |
| now | 4254244 | 233 / 3.64 | 231 |
| raise | 6000 | 1916 / 29.94 | 1855 |
| dma | 8999 | 728 / 11.38 | 555 |
| epilogue | 58443 | 1269 / 19.83 | 624 |
| restart | 900 | 5148 / 80.44 | 4941 |
| enforce | 2925 | 5148 / 80.44 | 3717 |
| view | 72318 | 327 / 5.11 | 292 |

Entries that interrupted an executing Job: Task 0: 2860, Task 1: 45, Task 2: 29713, Task 3: 6327, Task 4: 1311, Task 5: 3758, Task 6: 2654

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 7890 cycles; Task 1: 2 (timer, intake), 5069 cycles; Task 2: 6 (dispatch, timer, intake), 16921 cycles; Task 3: 3 (dispatch, timer, intake), 8268 cycles; Task 4: 4 (dispatch, timer), 11448 cycles; Task 5: 3 (dispatch, timer, intake), 8356 cycles; Task 6: 4 (dispatch, timer, intake), 10877 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3561 cycles
- Task 0 at 179940.000 ms, 3125 cycles
- Task 2 at 179945.000 ms, 3113 cycles
- Task 0 at 179950.000 ms, 3853 cycles
- Task 5 at 179950.000 ms, 3853 cycles
- Task 0 at 179960.000 ms, 3381 cycles
- Task 3 at 179960.000 ms, 3381 cycles
- Task 2 at 179965.000 ms, 5601 cycles
- Task 0 at 179970.000 ms, 3301 cycles
- Task 5 at 179975.000 ms, 3121 cycles
- Task 0 at 179980.000 ms, 3117 cycles
- Task 0 at 179990.000 ms, 3045 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4514399 of them, the longest 22966 cycles (358.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 4325474 |
| 1024 to 2047 (16.0 to 32.0 µs) | 68076 |
| 2048 to 4095 (32.0 to 64.0 µs) | 40160 |
| 4096 to 8191 (64.0 to 128.0 µs) | 65464 |
| 8192 to 16383 (128.0 to 256.0 µs) | 15018 |
| 16384 to 32767 (256.0 to 512.0 µs) | 207 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56482 | 22966 / 358.8 |
| timer | 26075 | 14936 / 233.4 |
| job_end | 4399554 | 4116 / 64.3 |
| epilogue | 32288 | 14966 / 233.8 |

The longest one's 7 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | timer, enforced an Overrun, an unwind follows, exception 24 pending | 0 | 4055 | 4055 / 63.4 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 4282 | 4974 | 692 / 10.8 | 227 / 3.5 |
| 3 | timer, exception 22 pending | 5259 | 8409 | 3150 / 49.2 | 285 / 4.5 |
| 4 | intake, exception 40 pending | 8698 | 11298 | 2600 / 40.6 | 289 / 4.5 |
| 5 | dispatch, started a Job, exception 24 pending | 11587 | 14929 | 3342 / 52.2 | 289 / 4.5 |
| 6 | timer, exception 38 pending | 15207 | 19158 | 3951 / 61.7 | 278 / 4.3 |
| 7 | dispatch, started a Job | 19453 | 22966 | 3513 / 54.9 | 295 / 4.6 |

Rust halves 21303 cycles (332.9 µs), between them 1663 cycles (26.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4606963 of them, the longest 7198 cycles (112.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3659 / 57.2 |
| timer | 5730 / 89.5 |
| job_end | 2253 / 35.2 |
| epilogue | 7198 / 112.5 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 316156 | 18041 | 0.320 |
| 1 | 25550 | 6000 | 0.150 |
| 2 | 4828204 | 20997 | 5.370 |
| 3 | 1551981 | 5967 | 4.560 |
| 4 | 57129 | 12065 | 0.180 |
| 5 | 353931 | 7438 | 0.870 |
| 6 | 126692 | 1858 | 0.990 |
| none | 13466117 | 44569 | 18319.760 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stress/nrf52840_stress_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8999
log=3375
pulse=11945
echo=5999
blocked_releases=8999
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
  at_ms=179301
  detail=58505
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
  detail=289455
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
  detail=52003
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
  at_ms=179484
  detail=288663
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179484
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=179501
  detail=58417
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
  at_ms=179575
  detail=52003
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179575
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179575
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=179644
  detail=288875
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
  detail=58465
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
  detail=51987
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
  detail=288772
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
  detail=58505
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
  detail=288663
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
  detail=52003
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
     Finished in 8.78s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` (sha256:52283310731c891448c8c7991d9bb4338c8caaf34a9f156b7dc57265ce6d0fab) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:fd1851e3ba6b9775e0a3cc2cc61cf33fd223479bcfdd9e1e7adb40a4055b2639 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 578 cycles (measured, rsk-hil release-timing record, 317 runs, max 462 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2209 cycles (measured, rsk-hil release-timing record, 317 runs, max 1767 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3885 cycles (measured, rsk-hil release-timing record, 58443 runs, max 3108 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4045 cycles (measured, rsk-hil release-timing record, 55518 runs, max 3236 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6435 cycles (measured, rsk-hil release-timing record, 57920 runs, max 5148 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2789 cycles (measured, rsk-hil release-timing record, 11946 runs, max 2231 +25%, scenarios: nrf52840_stress_short (180 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8998 cycles (measured, rsk-hil release-timing record, 4606963 runs, max 7198 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7198 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5148; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 22966 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 135 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2214, less Δ_entry of the plain cycle configuration, 2180, is 34, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 135 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 135 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2214, less Δ_entry of the plain cycle configuration, 2180, is 34, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 135 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6435 cycles (measured, rsk-hil release-timing record, 57920 runs, max 5148 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6435 cycles (measured, rsk-hil release-timing record, 2925 runs, max 5148 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 11427 cycles (measured, rsk-hil release-timing record, 40495 runs, max 9141 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 292 cycles (measured, rsk-hil release-timing record, 39997 runs, max 233 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 914 cycles (measured, rsk-hil release-timing record, 1 runs, max 731 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 729 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6435 cycles (measured, rsk-hil release-timing record, 900 runs, max 5148 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2725 cycles (measured, rsk-hil release-timing record, 156 runs, max 2180 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 156 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 99 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.568 | 10.000 | 0.758 | 18000 | within |
| `part0.echo` | A | 12.079 | 20.000 | 0.310 | 5999 | within |
| `part0.sensor` | A | 14.167 | 20.000 | 5.956 | 8999 | within |
| `part1.log` | C | 41.298 | 40.000 | 4.614 | 3375 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 15.088 | 15.000 | 5.975 | 11945 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 18.116 | 25.000 | 6.557 | 6300 | within |
| `part2.sampler` | B | 101.502 | 100.000 | 11.950 | 900 | not schedulable: no WCRT to hold |

Verdict: **pass**
