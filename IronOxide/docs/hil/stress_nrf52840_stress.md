# HIL stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 3660 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:2a60532f0ebd37e57441d02e3ba891e3bc0ebddc29848d2d49f6ab99fa0d257a

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 3683 s (operating duration 3660 s) |
| compare arms (HW-12, ASM-19) | pass | 5178330 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (231 below 4 ticks, 867 below 8, 1923 below 16); 104445 pended by software, the instant reached |
| release timing (R9.10) | pass | 823495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 11294 cycles (176.5 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 366000 Jobs, response at most 0.772 ms (49408 cycles) against WCRT 7.422 ms (475000 cycles); part0.echo: 121999 Jobs, response at most 0.378 ms (24180 cycles) against WCRT 7.838 ms (501600 cycles); part0.sensor: 182999 Jobs, response at most 5.998 ms (383904 cycles) against WCRT 7.995 ms (511700 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 3660 s: 242850 intakes against at most 244001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2269 cycles (35.5 µs), mean 2038 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2113 % of the run |
| Kernel events | pass | 137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 13 wraps in the run; the trace's last tick carries high word 13 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 54901 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25284 cycles (395.1 µs) over 84282199 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7469 cycles (116.7 µs) over 86100773 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 242849 response edges inside the run (target counted 242849) against 244001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 40.3 % of the run, the Kernel 36.6 % over 27435723 entries; runs per Task [366844, 122049, 427014, 122393, 244466, 150989, 38304] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 25634 cycles (0.401 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 24960 cycles (0.390 ms at 100000 samples/s; 366844 runs for 366000 Jobs) |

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
| 0 | 365999 | 9769 / 152.6 | 3662 | 2^12:337882 2^13:27559 2^14:558 |
| 2 | 182999 | 11294 / 176.5 | 3471 | 2^12:169848 2^13:12709 2^14:442 |
| 3 | 91499 | 9758 / 152.5 | 3663 | 2^12:88107 2^13:3259 2^14:133 |
| 5 | 146399 | 11294 / 176.5 | 3739 | 2^12:136438 2^13:9501 2^14:460 |
| 6 | 36599 | 9758 / 152.5 | 3975 | 2^12:33964 2^13:2582 2^14:53 |

Releases recorded: 823495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 366000 | 0.772 | 0 | 0 | 0 |
| 1 | 121999 | 0.378 | 0 | 0 | 0 |
| 2 | 182999 | 5.998 | 0 | 0 | 0 |
| 3 | 68625 | 4.641 | 0 | 0 | 0 |
| 4 | 242849 | 6.061 | 242850 | 2269 | 2038 |
| 5 | 128100 | 6.631 | 0 | 0 | 0 |
| 6 | 18300 | 12.064 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 366000 | 25634 / 0.401 (min 10966, mean 12581) | 0 above the Budget; 2^14:360967 2^15:5033 |
| Task 1 entry | 121999 | 10942 / 0.171 (min 3678, mean 3811) | 0 above the Budget; 2^12:121669 2^13:64 2^14:266 |
| Task 2 entry | 182999 | 352936 / 5.515 (min 338278, mean 340986) | 0 above the Budget; 2^15:182999 |
| Task 3 entry | 68625 | 211403 / 3.303 (min 188103, mean 197312) | 0 above the Budget; 2^15:68625 |
| Task 4 entry | 242849 | 18190 / 0.284 (min 3754, mean 3843) | 0 above the Budget; 2^12:241182 2^13:299 2^14:1366 2^15:2 |
| Task 5 entry | 128100 | 42398 / 0.662 (min 22574, mean 28898) | 0 above the Budget; 2^15:128100 |
| Task 6 entry | 18300 | 43542 / 0.680 (min 19966, mean 30626) | 0 above the Budget; 2^15:18300 |
| Task 0 on Resource 0 | 366000 | 11613 / 0.181 | |
| Task 0 on Resource 1 | 366000 | 11522 / 0.180 | |
| Task 2 on Resource 0 | 182999 | 333053 / 5.204 | |
| Task 2 on Resource 1 | 365998 | 7712 / 0.120 | |
| Task 5 on Resource 2 | 256200 | 30358 / 0.474 | |
| Task 6 on Resource 2 | 18300 | 10093 / 0.158 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 1188350 | 3282 / 51.28 | 3057 |
| timer | 1045208 | 5317 / 83.08 | 3063 |
| intake | 242850 | 2434 / 38.03 | 2163 |
| lock | 1573797 | 513 / 8.02 | 512 |
| unlock | 1555497 | 1777 / 27.77 | 1559 |
| job_end | 1128872 | 2044 / 31.94 | 1734 |
| now | 79061201 | 294 / 4.59 | 293 |
| raise | 122000 | 1938 / 30.28 | 1871 |
| dma | 182999 | 788 / 12.31 | 619 |
| epilogue | 1188347 | 1352 / 21.12 | 694 |
| restart | 18300 | 5317 / 83.08 | 5089 |
| enforce | 59475 | 5317 / 83.08 | 3888 |
| view | 1471043 | 335 / 5.23 | 301 |

Entries that interrupted an executing Job: Task 0: 53865, Task 1: 596, Task 2: 610917, Task 3: 114312, Task 4: 3342, Task 5: 33259, Task 6: 24437

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 10827 cycles; Task 1: 2 (timer, intake), 5275 cycles; Task 2: 6 (dispatch, timer, intake), 17775 cycles; Task 3: 4 (dispatch, timer, intake), 11245 cycles; Task 4: 4 (dispatch, timer), 13052 cycles; Task 5: 4 (dispatch, timer, intake), 11633 cycles; Task 6: 4 (dispatch, timer, intake), 11289 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 3659930.000 ms, 3609 cycles
- Task 0 at 3659940.000 ms, 3222 cycles
- Task 2 at 3659945.000 ms, 3230 cycles
- Task 0 at 3659950.000 ms, 3829 cycles
- Task 5 at 3659950.000 ms, 3829 cycles
- Task 0 at 3659960.000 ms, 3498 cycles
- Task 3 at 3659960.000 ms, 3498 cycles
- Task 2 at 3659965.000 ms, 4237 cycles
- Task 0 at 3659970.000 ms, 4105 cycles
- Task 5 at 3659975.000 ms, 3234 cycles
- Task 0 at 3659980.000 ms, 3222 cycles
- Task 0 at 3659990.000 ms, 3178 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 84282199 of them, the longest 25284 cycles (395.1 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 80540440 |
| 1024 to 2047 (16.0 to 32.0 µs) | 1372337 |
| 2048 to 4095 (32.0 to 64.0 µs) | 666253 |
| 4096 to 8191 (64.0 to 128.0 µs) | 1287137 |
| 8192 to 16383 (128.0 to 256.0 µs) | 411220 |
| 16384 to 32767 (256.0 to 512.0 µs) | 4812 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 1183040 | 25284 / 395.1 |
| timer | 393224 | 21741 / 339.7 |
| job_end | 82035930 | 5751 / 89.9 |
| epilogue | 670005 | 15597 / 243.7 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 618 | 618 / 9.7 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 877 | 4467 | 3590 / 56.1 | 259 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4766 | 9235 | 4469 / 69.8 | 299 / 4.7 |
| 4 | epilogue, exception 56 pending | 9469 | 10252 | 783 / 12.2 | 234 / 3.7 |
| 5 | dispatch, started a Job, exception 24 pending | 10576 | 14085 | 3509 / 54.8 | 324 / 5.1 |
| 6 | timer, exception 22 pending | 14412 | 17927 | 3515 / 54.9 | 327 / 5.1 |
| 7 | intake, exception 40 pending | 18226 | 21222 | 2996 / 46.8 | 299 / 4.7 |
| 8 | dispatch, started a Job | 21521 | 25284 | 3763 / 58.8 | 299 / 4.7 |

Rust halves 23243 cycles (363.2 µs), between them 2041 cycles (31.9 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 86100773 of them, the longest 7469 cycles (116.7 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3865 / 60.4 |
| timer | 6349 / 99.2 |
| job_end | 2318 / 36.2 |
| epilogue | 7469 / 116.7 |

## The Kernel's events

137253 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 6639096 | 366844 | 0.390 |
| 1 | 540128 | 122049 | 0.160 |
| 2 | 98605785 | 427014 | 5.390 |
| 3 | 31590803 | 122393 | 4.660 |
| 4 | 1067676 | 244466 | 0.220 |
| 5 | 7348083 | 150989 | 1.000 |
| 6 | 2544163 | 38304 | 1.020 |
| none | 219904906 | 905652 | 14188.150 |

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
  detail=289028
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
  detail=58840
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
  detail=289044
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
  detail=289929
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
  detail=58576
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
  detail=58828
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
  detail=289930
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
  at_ms=3659902
  detail=58572
  prs_lo=134217728
  prs_hi=0
event=19
  task=6
  at_ms=3659902
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=3
  at_ms=3659970
  detail=290846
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
  at_ms=3659976
  detail=59688
  prs_lo=134217728
  prs_hi=0
event=16
  task=255
  at_ms=3659976
  detail=6
  prs_lo=0
  prs_hi=0
event=11
  task=5
  at_ms=3659976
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
     Finished in 8.28s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_stress.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. Statement: MEASURED Kernel_Timing_Parameters (task 19.3; measurement-based with a margin, not a guaranteed bound, R34.6): measured WCET_Records of the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,stress)` (sha256:2a60532f0ebd37e57441d02e3ba891e3bc0ebddc29848d2d49f6ab99fa0d257a) of the Build_Manifest, not the analysed Flight_Build; the Kernel_Timing_Parameters' binary sha256:e43bb2f9f2032be3c0c689f1b47deff65abf529b0869bb9056300f11b69fcc25 is the HIL build `p1-demo (nrf52840, nrf52840,debug-port,quiet,trace-ram,trace-pins,cycles-fpu)` of the Build_Manifest, not the analysed Flight_Build; delta_lock_in: 640 cycles (measured, rsk-hil release-timing record, 634 runs, max 512 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one lock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_lock_out: 2303 cycles (measured, rsk-hil release-timing record, 634 runs, max 1842 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one unlock SVC (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dispatch: 4028 cycles (measured, rsk-hil release-timing record, 898 runs, max 3222 +25%, scenarios: nrf52840_cycles (2 s), conditions: one dispatch entry: the Job selected, its view loaded, its frame built (the Rust half; the stub's cycles are Δ_entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_complete: 4285 cycles (measured, rsk-hil release-timing record, 898 runs, max 3428 +25%, scenarios: nrf52840_cycles (2 s), conditions: the Job-end SVC plus the unwind's epilogue (the Rust halves), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_timer: 6115 cycles (measured, rsk-hil release-timing record, 2090398 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one time-base entry: every due timed event served (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_irq: 2610 cycles (measured, rsk-hil release-timing record, 485700 runs, max 2269 +15%, scenarios: nrf52840_stress (3660 s), interrupt storm/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: one run of the intake handler for Task 4's source under the interrupt storm (R19.3), the Kernel's own record/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); l_kernel: 8818 cycles (measured, rsk-hil release-timing record, 79912 runs, max 7054 +25%, scenarios: nrf52840_cycles (2 s), conditions: the longest Kernel entry of the run (every entry masks preemption, DD-01): the largest Rust half of any kind plus the stub's measured 3316 cycles outside the charge points (Δ_entry) (task 19.3, 11.13; a static cycle bound needs a timing model the loop-bound report of PR-16 does not give)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_save: 149 cycles (measured, rsk-hil release-timing record, 198 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's stacking at an exception entry with the context active: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_fp_restore: 149 cycles (measured, rsk-hil release-timing record, 198 runs, max 119 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the extended frame's unstacking at the return: half of the floating-point context stacking per interrupting entry (238 cycles: filter's excess over control per entry, 3554, less Δ_entry of the plain cycle configuration, 3316, is 238; the FPU Task's 49 Jobs, 100 interrupting entries; task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_detect: 6115 cycles (measured, rsk-hil release-timing record, 2090398 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the time-base entry that serves a Budget or deadline event (the Rust half of a timer entry), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_enforce: 6115 cycles (measured, rsk-hil release-timing record, 118950 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that recorded an Overrun and applied the Overrun_Response (the Rust half, whole), and the stale supervisor call of the Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); j_rel: 12989 cycles (measured, rsk-hil release-timing record, 1646990 runs, max 11294 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: the lag from a periodic nominal instant to the Release becoming effective, the Kernel's own record (R9.10)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_svc: 363 cycles (measured, rsk-hil release-timing record, 73624 runs, max 290 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: the now SVC, the service with the least work (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_dma_write: 977 cycles (measured, rsk-hil release-timing record, 2 runs, max 781 +25%, scenarios: nrf52840_cycles (2 s), conditions: one EasyDMA request SVC, validation and the register writes (the Rust half), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_view: 419 cycles (measured, rsk-hil release-timing record, 1132 runs, max 335 +25%, scenarios: nrf52840_cycles_fpu (2 s), conditions: one MPU view load inside a dispatch (its own cycles; inside Δ_dispatch, exported for review, R13.6), the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_restart: 6115 cycles (measured, rsk-hil release-timing record, 36600 runs, max 5317 +15%, scenarios: nrf52840_stress (3660 s)/worst-case concurrent EasyDMA traffic (R17.4): SPIM0, the Application's only EasyDMA-capable peripheral (part2), chaining 64-byte transfers on both channels at 8 Mbps for the whole run through the END_START shortcut (0 transfer-ended observations, 0 still running after a stop)/floating-point context preservation (R34.5): triggered by every Job of `filter` (an FPU Task, its context saved and restored around every preemption) and not triggered by the other Tasks' Jobs/preemption at the maximum rate the Task_Model permits (R34.5): every periodic Task released at its period and offset, every sporadic Task at its MIT, the stormed source at the stimulus board's highest rate, conditions: an entry that restarted a Partition (the Rust half, whole), and the stale supervisor call of a Job it ended, the Kernel's entry record (task 19.3)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included); delta_entry: 4163 cycles (measured, rsk-hil release-timing record, 236 runs, max 3330 +25%, scenarios: nrf52840_cycles (2 s), conditions: the cycles a Kernel entry charges the Job it interrupts outside the charge points: log's excess over control (49 Jobs) spread over the 118 entries that interrupted log's Jobs (the cycle test, R18.1)/HIL build (trace-ram, trace-pins): the instrumentation's cost is included).

Result **FAIL** (utilization 97 %). | Task | Level | WCRT (ms) | Deadline (ms) | Observed max (ms) | Jobs | Verdict |
|---|---|---|---|---|---|---|
| `part0.control` | A | 9.171 | 10.000 | 0.772 | 366000 | within |
| `part0.echo` | A | 11.779 | 20.000 | 0.378 | 121999 | within |
| `part0.sensor` | A | 13.145 | 20.000 | 5.998 | 182999 | within |
| `part1.log` | C | 40.541 | 40.000 | 4.641 | 68625 | not schedulable: no WCRT to hold |
| `part1.pulse` | C | 14.299 | 15.000 | 6.061 | 242849 | within |
| `part2.filter` | B | 17.772 | 25.000 | 6.631 | 128100 | within |
| `part2.sampler` | B | 99.667 | 100.000 | 12.064 | 18300 | within |

Verdict: **pass**
