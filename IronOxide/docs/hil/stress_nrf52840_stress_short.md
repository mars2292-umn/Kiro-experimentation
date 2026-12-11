# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:c46f037d6850a66b0fbdb536a21611ffa7d24d416e3f631147b7a053154dd44e

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 203 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 255002 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (4 below 4 ticks, 87 below 8, 165 below 16); 4801 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9377 cycles (146.5 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.770 ms (49300 cycles) against WCRT 8.722 ms (558200 cycles); part0.echo: 5999 Jobs, response at most 0.320 ms (20508 cycles) against WCRT 9.137 ms (584800 cycles); part0.sensor: 8999 Jobs, response at most 5.934 ms (379768 cycles) against WCRT 9.295 ms (594900 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11944 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2269 cycles (35.5 µs), mean 2038 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2113 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25268 cycles (394.8 µs) over 4146438 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7469 cycles (116.7 µs) over 4234720 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11943 response edges inside the run (target counted 11943) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.9 % of the run, the Kernel 43.5 % over 1348805 entries; runs per Task [18043, 6002, 20999, 6014, 12024, 7419, 1882] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22278 cycles (0.348 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21760 cycles (0.340 ms at 100000 samples/s; 18043 runs for 18000 Jobs) |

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
| 0 | 17999 | 9377 / 146.5 | 3682 | 2^12:15707 2^13:2266 2^14:26 |
| 2 | 8999 | 8950 / 139.8 | 3462 | 2^12:8508 2^13:483 2^14:8 |
| 3 | 4499 | 8514 / 133.0 | 3655 | 2^12:4344 2^13:151 2^14:4 |
| 5 | 7199 | 8950 / 139.8 | 3743 | 2^12:6604 2^13:588 2^14:7 |
| 6 | 1799 | 8213 / 128.3 | 3966 | 2^12:1673 2^13:125 2^14:1 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.770 | 0 | 0 | 0 |
| 1 | 5999 | 0.320 | 0 | 0 | 0 |
| 2 | 8999 | 5.934 | 0 | 0 | 0 |
| 3 | 3375 | 4.640 | 0 | 0 | 0 |
| 4 | 11943 | 5.991 | 11944 | 2269 | 2038 |
| 5 | 6300 | 6.569 | 0 | 0 | 0 |
| 6 | 900 | 12.014 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 22278 / 0.348 (min 10966, mean 12632) | 0 above the Budget; 2^14:17770 2^15:230 |
| Task 1 entry | 5999 | 10890 / 0.170 (min 3678, mean 3829) | 0 above the Budget; 2^12:5966 2^13:5 2^14:28 |
| Task 2 entry | 8999 | 349826 / 5.466 (min 338378, mean 340831) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 207767 / 3.246 (min 191675, mean 197241) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11943 | 14586 / 0.228 (min 3754, mean 3839) | 0 above the Budget; 2^12:11867 2^13:9 2^14:67 |
| Task 5 entry | 6300 | 42398 / 0.662 (min 22574, mean 28913) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 39750 / 0.621 (min 19966, mean 30595) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11569 / 0.181 | |
| Task 0 on Resource 1 | 18000 | 11486 / 0.179 | |
| Task 2 on Resource 0 | 8999 | 329646 / 5.151 | |
| Task 2 on Resource 1 | 17998 | 7711 / 0.120 | |
| Task 5 on Resource 2 | 12600 | 27590 / 0.431 | |
| Task 6 on Resource 2 | 900 | 10089 / 0.158 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58441 | 3282 / 51.28 | 3057 |
| timer | 51404 | 5317 / 83.08 | 3063 |
| intake | 11944 | 2434 / 38.03 | 2163 |
| lock | 77397 | 513 / 8.02 | 512 |
| unlock | 76497 | 1771 / 27.67 | 1559 |
| job_end | 55516 | 2029 / 31.70 | 1734 |
| now | 3888523 | 294 / 4.59 | 293 |
| raise | 6000 | 1938 / 30.28 | 1871 |
| dma | 8999 | 788 / 12.31 | 619 |
| epilogue | 58441 | 1352 / 21.12 | 693 |
| restart | 900 | 5317 / 83.08 | 5087 |
| enforce | 2925 | 5317 / 83.08 | 3889 |
| view | 72328 | 335 / 5.23 | 301 |

Entries that interrupted an executing Job: Task 0: 2878, Task 1: 61, Task 2: 29767, Task 3: 5613, Task 4: 156, Task 5: 1619, Task 6: 1195

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8169 cycles; Task 1: 2 (timer, intake), 5211 cycles; Task 2: 5 (dispatch, timer, intake), 14107 cycles; Task 3: 3 (dispatch, timer, intake), 8555 cycles; Task 4: 3 (dispatch, timer), 10410 cycles; Task 5: 4 (dispatch, timer, intake), 11633 cycles; Task 6: 3 (dispatch, timer, intake), 8395 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 4385 cycles
- Task 0 at 179940.000 ms, 3222 cycles
- Task 2 at 179945.000 ms, 3230 cycles
- Task 0 at 179950.000 ms, 3785 cycles
- Task 5 at 179950.000 ms, 3785 cycles
- Task 0 at 179960.000 ms, 3498 cycles
- Task 3 at 179960.000 ms, 3498 cycles
- Task 2 at 179965.000 ms, 3965 cycles
- Task 0 at 179970.000 ms, 3737 cycles
- Task 5 at 179975.000 ms, 3234 cycles
- Task 0 at 179980.000 ms, 3222 cycles
- Task 0 at 179990.000 ms, 3178 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4146438 of them, the longest 25268 cycles (394.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3961553 |
| 1024 to 2047 (16.0 to 32.0 µs) | 68096 |
| 2048 to 4095 (32.0 to 64.0 µs) | 33844 |
| 4096 to 8191 (64.0 to 128.0 µs) | 64099 |
| 8192 to 16383 (128.0 to 256.0 µs) | 18640 |
| 16384 to 32767 (256.0 to 512.0 µs) | 206 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58204 | 25268 / 394.8 |
| timer | 19272 | 21625 / 337.9 |
| job_end | 4035696 | 2318 / 36.2 |
| epilogue | 33266 | 15597 / 243.7 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 618 | 618 / 9.7 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 877 | 4467 | 3590 / 56.1 | 259 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4766 | 9235 | 4469 / 69.8 | 299 / 4.7 |
| 4 | epilogue, exception 56 pending | 9469 | 10252 | 783 / 12.2 | 234 / 3.7 |
| 5 | dispatch, started a Job, exception 24 pending | 10576 | 14117 | 3541 / 55.3 | 324 / 5.1 |
| 6 | timer, exception 22 pending | 14444 | 17959 | 3515 / 54.9 | 327 / 5.1 |
| 7 | intake, exception 40 pending | 18258 | 21207 | 2949 / 46.1 | 299 / 4.7 |
| 8 | dispatch, started a Job | 21506 | 25268 | 3762 / 58.8 | 299 / 4.7 |

Rust halves 23227 cycles (362.9 µs), between them 2041 cycles (31.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4234720 of them, the longest 7469 cycles (116.7 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3851 / 60.2 |
| timer | 5887 / 92.0 |
| job_end | 2318 / 36.2 |
| epilogue | 7469 / 116.7 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 327947 | 18043 | 0.340 |
| 1 | 26736 | 6002 | 0.160 |
| 2 | 4846779 | 20999 | 5.380 |
| 3 | 1553289 | 6014 | 4.610 |
| 4 | 52438 | 12024 | 0.170 |
| 5 | 361478 | 7419 | 1.000 |
| 6 | 125050 | 1882 | 0.980 |
| none | 13051115 | 44555 | 14994.540 |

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
  at_ms=179301
  detail=58572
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
  detail=288932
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
  detail=58840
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
  detail=288948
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
  detail=58556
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
  detail=58840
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
  detail=289877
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
  detail=58576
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
  detail=58824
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
  detail=290758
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
  at_ms=179902
  detail=58572
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179902
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=179970
  detail=290686
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179970
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179975
  detail=58844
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
     Finished in 8.32s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress_short.json, with docs/hil/kernel_timing_nrf52840_response.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` (sha256:c46f037d6850a66b0fbdb536a21611ffa7d24d416e3f631147b7a053154dd44e) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:6dfbad09b31e89c49e0855c2c8c68b7de09811fbcea86b93ae8bce1316cf5705 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,response)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 653 cycles (measured, rsk-hil release-timing record, 715 runs, max 522 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2298 cycles (measured, rsk-hil release-timing record, 714 runs, max 1838 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4052 cycles (measured, rsk-hil release-timing record, 556 runs, max 3241 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4274 cycles (measured, rsk-hil release-timing record, 551 runs, max 3419 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6115 cycles (measured, rsk-hil release-timing record, 51404 runs, max 5317 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2610 cycles (measured, rsk-hil release-timing record, 11944 runs, max 2269 +15%, scenarios: nrf52840_stress_short (180 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8590 cycles (measured, rsk-hil release-timing record, 4234720 runs, max 7469 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7469 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5317; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 25268 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6115 cycles (measured, rsk-hil release-timing record, 51404 runs, max 5317 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6115 cycles (measured, rsk-hil release-timing record, 2925 runs, max 5317 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_hm: 3204 cycles (measured, rsk-hil release-timing record, 3 runs, max 2563 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one fault entry applying the Partition's fault response (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 10784 cycles (measured, rsk-hil release-timing record, 40495 runs, max 9377 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 365 cycles (measured, rsk-hil release-timing record, 44742 runs, max 292 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 984 cycles (measured, rsk-hil release-timing record, 2 runs, max 787 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 412 cycles (measured, rsk-hil release-timing record, 717 runs, max 329 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6115 cycles (measured, rsk-hil release-timing record, 900 runs, max 5317 +15%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_stop: 5563 cycles (measured, rsk-hil release-timing record, 1 runs, max 4450 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: an entry that stopped a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_send: 2820 cycles (measured, rsk-hil release-timing record, 277 runs, max 2256 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint send SVC: the checks, the slot, the word copy into the channel, and the arrival release when declared (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_recv: 1228 cycles (measured, rsk-hil release-timing record, 369 runs, max 982 +25%, scenarios: nrf52840_response (2 s): one injected fault per response of R14.5, conditions: one Endpoint receive SVC: the checks, the oldest slot, and the word copy into the Partition (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 102 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 0.000 | 10.000 | 0.770 | 18000 | NOT SCHEDULABLE (highest level) |
| `part0.echo` | A | 0.000 | 20.000 | 0.320 | 5999 | NOT SCHEDULABLE (highest level) |
| `part0.sensor` | A | 0.000 | 20.000 | 5.934 | 8999 | NOT SCHEDULABLE (highest level) |
| `part1.log` | C | 0.000 | 40.000 | 4.640 | 3375 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 0.000 | 15.000 | 5.991 | 11943 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 0.000 | 25.000 | 6.569 | 6300 | not schedulable: no WCRT to hold |
| `part2.sampler` | B | 0.000 | 100.000 | 12.014 | 900 | not schedulable: no WCRT to hold |

Verdict: **FAIL**
