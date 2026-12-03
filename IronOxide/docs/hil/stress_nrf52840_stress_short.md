# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:dceaa88cb569c2ea4c8ae3e77e66e1048a832c85271ca63cfd61c23df73f0ce2

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.2 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 258102 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (11 below 4 ticks, 19 below 8, 27 below 16); 7263 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9501 cycles (148.5 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.874 ms (55928 cycles) against WCRT 8.713 ms (557600 cycles); part0.echo: 5999 Jobs, response at most 0.310 ms (19832 cycles) against WCRT 9.119 ms (583600 cycles); part0.sensor: 8999 Jobs, response at most 5.934 ms (379780 cycles) against WCRT 9.267 ms (593100 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11946 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2244 cycles (35.1 µs), mean 2016 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2091 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 21101 cycles (329.7 µs) over 4541270 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7096 cycles (110.9 µs) over 4629239 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11945 response edges inside the run (target counted 11945) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.6 % of the run, the Kernel 43.2 % over 1423939 entries; runs per Task [18044, 6001, 20998, 5982, 12041, 7454, 1884] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21517 cycles (0.336 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18044 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 339 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 206 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 9249 / 144.5 | 3491 | 2^12:17657 2^13:330 2^14:12 |
| 2 | 8999 | 9501 / 148.5 | 3339 | 2^12:8542 2^13:453 2^14:4 |
| 3 | 4499 | 8581 / 134.1 | 3544 | 2^12:4430 2^13:67 2^14:2 |
| 5 | 7199 | 9249 / 144.5 | 3554 | 2^12:7035 2^13:156 2^14:8 |
| 6 | 1799 | 8733 / 136.5 | 3829 | 2^12:1783 2^13:13 2^14:3 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.874 | 0 | 0 | 0 |
| 1 | 5999 | 0.310 | 0 | 0 | 0 |
| 2 | 8999 | 5.934 | 0 | 0 | 0 |
| 3 | 3375 | 4.734 | 0 | 0 | 0 |
| 4 | 11945 | 5.971 | 11946 | 2244 | 2016 |
| 5 | 6300 | 6.572 | 0 | 0 | 0 |
| 6 | 900 | 11.985 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21517 / 0.336 (min 10617, mean 12244) | 0 above the Budget; 2^14:17731 2^15:269 |
| Task 1 entry | 5999 | 10607 / 0.166 (min 3555, mean 3697) | 0 above the Budget; 2^12:5971 2^13:3 2^14:25 |
| Task 2 entry | 8999 | 348645 / 5.448 (min 337549, mean 339591) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 207782 / 3.247 (min 191430, mean 197437) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11945 | 13817 / 0.216 (min 3635, mean 4043) | 0 above the Budget; 2^12:10819 2^13:1048 2^14:78 |
| Task 5 entry | 6300 | 39376 / 0.615 (min 21872, mean 29180) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 41696 / 0.651 (min 29085, mean 32212) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11100 / 0.173 | |
| Task 0 on Resource 1 | 18000 | 11061 / 0.173 | |
| Task 2 on Resource 0 | 8999 | 329059 / 5.142 | |
| Task 2 on Resource 1 | 17998 | 7454 / 0.116 | |
| Task 5 on Resource 2 | 12600 | 27462 / 0.429 | |
| Task 6 on Resource 2 | 900 | 9547 / 0.149 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58443 | 3142 / 49.09 | 2920 |
| timer | 56960 | 5029 / 78.58 | 2939 |
| intake | 11946 | 2364 / 36.94 | 2138 |
| lock | 77397 | 469 / 7.33 | 467 |
| unlock | 76497 | 1734 / 27.09 | 1531 |
| job_end | 55518 | 1995 / 31.17 | 1712 |
| now | 4277480 | 230 / 3.59 | 227 |
| raise | 6000 | 1916 / 29.94 | 1853 |
| dma | 8999 | 726 / 11.34 | 551 |
| epilogue | 58443 | 1273 / 19.89 | 626 |
| restart | 900 | 5029 / 78.58 | 4939 |
| enforce | 2925 | 5029 / 78.58 | 3711 |
| view | 72354 | 327 / 5.11 | 292 |

Entries that interrupted an executing Job: Task 0: 2852, Task 1: 53, Task 2: 29756, Task 3: 6403, Task 4: 1228, Task 5: 3720, Task 6: 2736

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 7927 cycles; Task 1: 2 (timer, intake), 5109 cycles; Task 2: 5 (dispatch, timer, intake), 14062 cycles; Task 3: 3 (dispatch, timer, intake), 8326 cycles; Task 4: 3 (dispatch, timer), 8933 cycles; Task 5: 4 (dispatch, timer, intake), 10932 cycles; Task 6: 4 (dispatch, timer, intake), 10932 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3345 cycles
- Task 0 at 179940.000 ms, 3125 cycles
- Task 2 at 179945.000 ms, 3125 cycles
- Task 0 at 179950.000 ms, 3617 cycles
- Task 5 at 179950.000 ms, 3617 cycles
- Task 0 at 179960.000 ms, 3377 cycles
- Task 3 at 179960.000 ms, 3377 cycles
- Task 2 at 179965.000 ms, 6429 cycles
- Task 0 at 179970.000 ms, 3789 cycles
- Task 5 at 179975.000 ms, 3125 cycles
- Task 0 at 179980.000 ms, 3117 cycles
- Task 0 at 179990.000 ms, 3041 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4541270 of them, the longest 21101 cycles (329.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 4355390 |
| 1024 to 2047 (16.0 to 32.0 µs) | 65182 |
| 2048 to 4095 (32.0 to 64.0 µs) | 42452 |
| 4096 to 8191 (64.0 to 128.0 µs) | 62307 |
| 8192 to 16383 (128.0 to 256.0 µs) | 15808 |
| 16384 to 32767 (256.0 to 512.0 µs) | 131 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56490 | 21101 / 329.7 |
| timer | 25020 | 16828 / 262.9 |
| job_end | 4426720 | 5627 / 87.9 |
| epilogue | 33040 | 14972 / 233.9 |

The longest one's 7 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 41 pending | 0 | 2352 | 2352 / 36.8 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2541 | 3232 | 691 / 10.8 | 189 / 3.0 |
| 3 | timer, exception 41 pending | 3514 | 6747 | 3233 / 50.5 | 282 / 4.4 |
| 4 | dispatch, started a Job, exception 24 pending | 7033 | 10383 | 3350 / 52.3 | 286 / 4.5 |
| 5 | timer, exception 22 pending | 10659 | 14026 | 3367 / 52.6 | 276 / 4.3 |
| 6 | intake, exception 40 pending | 14319 | 17207 | 2888 / 45.1 | 293 / 4.6 |
| 7 | dispatch, started a Job | 17500 | 21101 | 3601 / 56.3 | 293 / 4.6 |

Rust halves 19482 cycles (304.4 µs), between them 1619 cycles (25.3 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4629239 of them, the longest 7096 cycles (110.9 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows; it ended with: epilogue.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3699 / 57.8 |
| timer | 5724 / 89.4 |
| job_end | 2274 / 35.5 |
| epilogue | 7096 / 110.9 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 318263 | 18044 | 0.330 |
| 1 | 25938 | 6001 | 0.160 |
| 2 | 4828836 | 20998 | 5.310 |
| 3 | 1553351 | 5982 | 4.570 |
| 4 | 57216 | 12041 | 0.160 |
| 5 | 363927 | 7454 | 0.970 |
| 6 | 127220 | 1884 | 0.990 |
| none | 13142785 | 44533 | 16246.080 |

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
loop:part0:sensor:hold=339
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=206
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
  detail=58310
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
  detail=289260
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
  detail=58382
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
  detail=289304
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
  detail=59094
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
  detail=58382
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
  detail=288803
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
  detail=58266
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
  detail=58358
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
  detail=289513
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
  detail=58310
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
  detail=289304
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
  detail=58382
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
     Finished in 8.00s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress-short)` (sha256:dceaa88cb569c2ea4c8ae3e77e66e1048a832c85271ca63cfd61c23df73f0ce2) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:5879d040865e60a049c2eb5caf52dedb0dd24c598f3149372417000d242f8c54 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 587 cycles (measured, rsk-hil release-timing record, 77397 runs, max 469 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2200 cycles (measured, rsk-hil release-timing record, 317 runs, max 1760 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 3928 cycles (measured, rsk-hil release-timing record, 58443 runs, max 3142 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4085 cycles (measured, rsk-hil release-timing record, 55518 runs, max 3268 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6287 cycles (measured, rsk-hil release-timing record, 56960 runs, max 5029 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2805 cycles (measured, rsk-hil release-timing record, 11946 runs, max 2244 +25%, scenarios: nrf52840_stress_short (180 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8870 cycles (measured, rsk-hil release-timing record, 4629239 runs, max 7096 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the longest hold of the run: the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler from its Rust half's beginning to its end with the unwind it runs before it returns (7096 cycles over 2 entries, closed by a epilogue entry; the longest single Rust half 5029; the longest run of entries back to back, each taken at an exception return and charged by the Analyzer as its own event's interference, 21101 cycles) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 63 cycles (measured, rsk-hil release-timing record, 136 runs, max 50 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (100 cycles: filter's excess over control per entry, 2215, less Δ_entry of the plain cycle configuration, 2187, is 28, below the method's resolution of 100 cycles, which is recorded instead; the FPU Task's 49 Jobs, 136 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6287 cycles (measured, rsk-hil release-timing record, 56960 runs, max 5029 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6287 cycles (measured, rsk-hil release-timing record, 2925 runs, max 5029 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 11877 cycles (measured, rsk-hil release-timing record, 40495 runs, max 9501 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 292 cycles (measured, rsk-hil release-timing record, 39662 runs, max 233 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 930 cycles (measured, rsk-hil release-timing record, 1 runs, max 744 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 409 cycles (measured, rsk-hil release-timing record, 730 runs, max 327 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6287 cycles (measured, rsk-hil release-timing record, 900 runs, max 5029 +25%, scenarios: nrf52840_stress_short (180 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 2734 cycles (measured, rsk-hil release-timing record, 157 runs, max 2187 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 157 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 98 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.563 | 10.000 | 0.874 | 18000 | within |
| `part0.echo` | A | 11.872 | 20.000 | 0.310 | 5999 | within |
| `part0.sensor` | A | 13.949 | 20.000 | 5.934 | 8999 | within |
| `part1.log` | C | 41.189 | 40.000 | 4.734 | 3375 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 14.962 | 15.000 | 5.971 | 11945 | within |
| `part2.filter` | B | 18.170 | 25.000 | 6.572 | 6300 | within |
| `part2.sampler` | B | 101.077 | 100.000 | 11.985 | 900 | not schedulable: no WCRT to hold |

Verdict: **pass**
