# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:693f724b8036c9f3ec6195735035b6d40608db46e042fba6c74e740a623ca49d

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.1 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 206 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 258780 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (11 below 4 ticks, 36 below 8, 65 below 16); 6669 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9169 cycles (143.3 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.759 ms (48584 cycles) against WCRT 8.934 ms (571800 cycles); part0.echo: 5999 Jobs, response at most 0.313 ms (20036 cycles) against WCRT 9.341 ms (597800 cycles); part0.sensor: 8999 Jobs, response at most 5.906 ms (378008 cycles) against WCRT 9.489 ms (607300 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11947 intakes against at most 12001 MIT windows of 15 ms (99.6 % of the windows); intake handler at most 2231 cycles (34.9 µs), mean 1999 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2073 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 23800 cycles (371.9 µs) over 4462200 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7202 cycles (112.5 µs) over 4555643 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11946 response edges inside the run (target counted 11946) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.2 % of the run, the Kernel 43.8 % over 1429267 entries; runs per Task [18032, 6000, 20997, 6028, 12008, 7420, 1877] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21544 cycles (0.337 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18032 runs for 18000 Jobs) |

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
| 0 | 17999 | 9169 / 143.3 | 3595 | 2^12:17507 2^13:478 2^14:14 |
| 2 | 8999 | 8761 / 136.9 | 3329 | 2^12:8524 2^13:464 2^14:11 |
| 3 | 4499 | 8965 / 140.1 | 3542 | 2^12:4446 2^13:47 2^14:6 |
| 5 | 7199 | 9169 / 143.3 | 3650 | 2^12:6752 2^13:437 2^14:10 |
| 6 | 1799 | 9169 / 143.3 | 3848 | 2^12:1776 2^13:20 2^14:3 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.759 | 0 | 0 | 0 |
| 1 | 5999 | 0.313 | 0 | 0 | 0 |
| 2 | 8999 | 5.906 | 0 | 0 | 0 |
| 3 | 3375 | 4.601 | 0 | 0 | 0 |
| 4 | 11946 | 5.960 | 11947 | 2231 | 1999 |
| 5 | 6300 | 6.610 | 0 | 0 | 0 |
| 6 | 900 | 11.972 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21544 / 0.337 (min 10624, mean 12203) | 0 above the Budget; 2^14:17779 2^15:221 |
| Task 1 entry | 5999 | 10489 / 0.164 (min 3544, mean 3675) | 0 above the Budget; 2^12:5976 2^13:2 2^14:21 |
| Task 2 entry | 8999 | 348427 / 5.444 (min 337655, mean 339999) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 207182 / 3.237 (min 189226, mean 197133) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11946 | 14217 / 0.222 (min 3620, mean 4022) | 0 above the Budget; 2^12:10820 2^13:1066 2^14:60 |
| Task 5 entry | 6300 | 40350 / 0.630 (min 21610, mean 28574) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 45272 / 0.707 (min 22860, mean 32230) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 10968 / 0.171 | |
| Task 0 on Resource 1 | 18000 | 11109 / 0.174 | |
| Task 2 on Resource 0 | 8999 | 329328 / 5.146 | |
| Task 2 on Resource 1 | 17998 | 7422 / 0.116 | |
| Task 5 on Resource 2 | 12600 | 30158 / 0.471 | |
| Task 6 on Resource 2 | 900 | 9495 / 0.148 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58444 | 3108 / 48.56 | 2900 |
| timer | 57041 | 5152 / 80.50 | 2934 |
| intake | 11947 | 2361 / 36.89 | 2112 |
| lock | 77397 | 460 / 7.19 | 458 |
| unlock | 76497 | 1714 / 26.78 | 1513 |
| job_end | 55519 | 1990 / 31.09 | 1696 |
| now | 4203800 | 229 / 3.58 | 227 |
| raise | 6000 | 1911 / 29.86 | 1851 |
| dma | 8999 | 728 / 11.38 | 555 |
| epilogue | 58444 | 1269 / 19.83 | 624 |
| restart | 900 | 5152 / 80.50 | 4945 |
| enforce | 2925 | 5152 / 80.50 | 3719 |
| view | 72322 | 327 / 5.11 | 292 |

Entries that interrupted an executing Job: Task 0: 2639, Task 1: 44, Task 2: 29973, Task 3: 6530, Task 4: 1201, Task 5: 3635, Task 6: 2725

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 7986 cycles; Task 1: 2 (timer, intake), 5069 cycles; Task 2: 5 (dispatch, timer, intake), 13458 cycles; Task 3: 3 (dispatch, timer, intake), 8268 cycles; Task 4: 3 (dispatch, timer), 9185 cycles; Task 5: 4 (dispatch, timer, intake), 10781 cycles; Task 6: 5 (dispatch, timer, intake), 13470 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3529 cycles
- Task 0 at 179940.000 ms, 3117 cycles
- Task 2 at 179945.000 ms, 3121 cycles
- Task 0 at 179950.000 ms, 4141 cycles
- Task 5 at 179950.000 ms, 4141 cycles
- Task 0 at 179960.000 ms, 3385 cycles
- Task 3 at 179960.000 ms, 3385 cycles
- Task 2 at 179965.000 ms, 3537 cycles
- Task 0 at 179970.000 ms, 3549 cycles
- Task 5 at 179975.000 ms, 3125 cycles
- Task 0 at 179980.000 ms, 3117 cycles
- Task 0 at 179990.000 ms, 3073 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4462200 of them, the longest 23800 cycles (371.9 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 4274007 |
| 1024 to 2047 (16.0 to 32.0 µs) | 67703 |
| 2048 to 4095 (32.0 to 64.0 µs) | 39470 |
| 4096 to 8191 (64.0 to 128.0 µs) | 65657 |
| 8192 to 16383 (128.0 to 256.0 µs) | 15233 |
| 16384 to 32767 (256.0 to 512.0 µs) | 130 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56536 | 23800 / 371.9 |
| timer | 25002 | 15507 / 242.3 |
| job_end | 4347712 | 5488 / 85.8 |
| epilogue | 32950 | 14973 / 234.0 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 537 | 537 / 8.4 | 0 / 0.0 |
| 2 | timer, enforced an Overrun, an unwind follows, exception 24 pending | 796 | 4889 | 4093 / 64.0 | 259 / 4.0 |
| 3 | epilogue, exception 24 pending | 5116 | 5808 | 692 / 10.8 | 227 / 3.5 |
| 4 | timer, exception 22 pending | 6093 | 9243 | 3150 / 49.2 | 285 / 4.5 |
| 5 | intake, exception 40 pending | 9532 | 12132 | 2600 / 40.6 | 289 / 4.5 |
| 6 | dispatch, started a Job, exception 24 pending | 12421 | 15763 | 3342 / 52.2 | 289 / 4.5 |
| 7 | timer, exception 38 pending | 16041 | 19992 | 3951 / 61.7 | 278 / 4.3 |
| 8 | dispatch, started a Job | 20287 | 23800 | 3513 / 54.9 | 295 / 4.6 |

Rust halves 21878 cycles (341.8 µs), between them 1922 cycles (30.0 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4555643 of them, the longest 7202 cycles (112.5 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3659 / 57.2 |
| timer | 5730 / 89.5 |
| job_end | 2280 / 35.6 |
| epilogue | 7202 / 112.5 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 317201 | 18032 | 0.330 |
| 1 | 25742 | 6000 | 0.150 |
| 2 | 4834469 | 20997 | 5.320 |
| 3 | 1552047 | 6028 | 4.590 |
| 4 | 56689 | 12008 | 0.160 |
| 5 | 357806 | 7420 | 0.960 |
| 6 | 127804 | 1877 | 0.930 |
| none | 13372082 | 44567 | 18338.260 |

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
pulse=11946
echo=5999
blocked_releases=8999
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
  at_ms=179302
  detail=59033
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=179302
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=179324
  detail=289335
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
  at_ms=179376
  detail=58583
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=179376
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=179376
  detail=1
  prs_lo=128
  prs_hi=0
event=6
  task=3
  at_ms=179490
  detail=291416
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
  detail=59001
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
  detail=58267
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
  detail=289043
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
  detail=59093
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
  detail=59067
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
  detail=289144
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
  detail=59049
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
  at_ms=179970
  detail=291376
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
  detail=58283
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
     Finished in 7.96s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` (sha256:693f724b8036c9f3ec6195735035b6d40608db46e042fba6c74e740a623ca49d) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 575 cycles (measured, rsk-hil release-timing record, 77397 runs, max 460 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2200 cycles (measured, rsk-hil release-timing record, 317 runs, max 1760 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3885 cycles (measured, rsk-hil release-timing record, 58444 runs, max 3108 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4074 cycles (measured, rsk-hil release-timing record, 55519 runs, max 3259 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6440 cycles (measured, rsk-hil release-timing record, 57041 runs, max 5152 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2789 cycles (measured, rsk-hil release-timing record, 11947 runs, max 2231 +25%, scenarios: nrf52840_stress_short (180 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 9003 cycles (measured, rsk-hil release-timing record, 4555643 runs, max 7202 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7202 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5152; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 23800 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6440 cycles (measured, rsk-hil release-timing record, 57041 runs, max 5152 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6440 cycles (measured, rsk-hil release-timing record, 2925 runs, max 5152 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 11462 cycles (measured, rsk-hil release-timing record, 40495 runs, max 9169 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 292 cycles (measured, rsk-hil release-timing record, 39662 runs, max 233 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 930 cycles (measured, rsk-hil release-timing record, 1 runs, max 744 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 730 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6440 cycles (measured, rsk-hil release-timing record, 900 runs, max 5152 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2734 cycles (measured, rsk-hil release-timing record, 157 runs, max 2187 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 157 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 99 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.578 | 10.000 | 0.759 | 18000 | within |
| `part0.echo` | A | 12.090 | 20.000 | 0.313 | 5999 | within |
| `part0.sensor` | A | 14.170 | 20.000 | 5.906 | 8999 | within |
| `part1.log` | C | 41.610 | 40.000 | 4.601 | 3375 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 15.092 | 15.000 | 5.960 | 11946 | not schedulable: no WCRT to hold |
| `part2.filter` | B | 18.266 | 25.000 | 6.610 | 6300 | within |
| `part2.sampler` | B | 102.129 | 100.000 | 11.972 | 900 | not schedulable: no WCRT to hold |

Verdict: **pass**
