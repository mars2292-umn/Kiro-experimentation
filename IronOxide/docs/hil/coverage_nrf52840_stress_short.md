# HIL coverage run (task 19.2, R34.4) over the stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:bb6ded1d28808d73d20905f2b9cb2eb0a41135abc005482c690e7ef17db25370

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.7 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 254514 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (5 below 4 ticks, 17 below 8, 33 below 16); 5084 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9895 cycles (154.6 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.873 ms (55848 cycles) against WCRT 7.422 ms (475000 cycles); part0.echo: 5999 Jobs, response at most 0.329 ms (21036 cycles) against WCRT 7.838 ms (501600 cycles); part0.sensor: 8999 Jobs, response at most 5.969 ms (382036 cycles) against WCRT 7.995 ms (511700 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11943 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2325 cycles (36.3 µs), mean 2087 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2163 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2701 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 22582 cycles (352.8 µs) over 3739831 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7588 cycles (118.6 µs) over 3828423 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11942 response edges inside the run (target counted 11942) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 36.0 % of the run, the Kernel 41.4 % over 1836594 entries; runs per Task [18048, 6001, 20998, 6024, 12024, 7406, 1880] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 23044 cycles (0.360 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 22400 cycles (0.350 ms at 100000 samples/s; 18048 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 274 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 167 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 9895 / 154.6 | 3909 | 2^12:10323 2^13:7645 2^14:31 |
| 2 | 8999 | 9833 / 153.6 | 3506 | 2^12:8375 2^13:617 2^14:7 |
| 3 | 4499 | 9895 / 154.6 | 3758 | 2^12:3544 2^13:950 2^14:5 |
| 5 | 7199 | 9895 / 154.6 | 3908 | 2^12:4449 2^13:2746 2^14:4 |
| 6 | 1799 | 9895 / 154.6 | 4073 | 2^12:889 2^13:908 2^14:2 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.873 | 0 | 0 | 0 |
| 1 | 5999 | 0.329 | 0 | 0 | 0 |
| 2 | 8999 | 5.969 | 0 | 0 | 0 |
| 3 | 3375 | 4.774 | 0 | 0 | 0 |
| 4 | 11942 | 6.023 | 11943 | 2325 | 2087 |
| 5 | 6300 | 6.635 | 0 | 0 | 0 |
| 6 | 900 | 12.102 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 23044 / 0.360 (min 11277, mean 12942) | 0 above the Budget; 2^14:17756 2^15:244 |
| Task 1 entry | 5999 | 11258 / 0.176 (min 3846, mean 4000) | 0 above the Budget; 2^12:5950 2^13:19 2^14:30 |
| Task 2 entry | 8999 | 350692 / 5.480 (min 338872, mean 341566) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 208722 / 3.261 (min 191254, mean 197812) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11942 | 14965 / 0.234 (min 3988, mean 4093) | 0 above the Budget; 2^12:9913 2^13:1950 2^14:79 |
| Task 5 entry | 6300 | 39370 / 0.615 (min 23262, mean 29497) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 39975 / 0.625 (min 27818, mean 30628) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11608 / 0.181 | |
| Task 0 on Resource 1 | 18000 | 11834 / 0.185 | |
| Task 2 on Resource 0 | 8999 | 330081 / 5.158 | |
| Task 2 on Resource 1 | 17998 | 7816 / 0.122 | |
| Task 5 on Resource 2 | 12600 | 28247 / 0.441 | |
| Task 6 on Resource 2 | 900 | 10347 / 0.162 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58441 | 3455 / 53.98 | 3095 |
| timer | 51202 | 5425 / 84.77 | 3172 |
| intake | 11943 | 2488 / 38.88 | 2211 |
| lock | 77397 | 507 / 7.92 | 504 |
| unlock | 76497 | 1819 / 28.42 | 1597 |
| job_end | 55515 | 2099 / 32.80 | 1793 |
| now | 3482430 | 295 / 4.61 | 295 |
| raise | 6000 | 1978 / 30.91 | 1917 |
| dma | 8999 | 896 / 14.00 | 643 |
| epilogue | 58440 | 1347 / 21.05 | 693 |
| restart | 900 | 5425 / 84.77 | 5236 |
| enforce | 2925 | 5425 / 84.77 | 4051 |
| view | 72330 | 323 / 5.05 | 289 |

Entries that interrupted an executing Job: Task 0: 2492, Task 1: 64, Task 2: 30123, Task 3: 5662, Task 4: 163, Task 5: 1587, Task 6: 1193

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8559 cycles; Task 1: 2 (timer, intake), 5456 cycles; Task 2: 5 (dispatch, timer, intake), 14411 cycles; Task 3: 3 (dispatch, timer, intake), 8801 cycles; Task 4: 3 (dispatch, timer), 10605 cycles; Task 5: 3 (dispatch, timer, intake), 8910 cycles; Task 6: 3 (dispatch, timer, intake), 8637 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3773 cycles
- Task 0 at 179940.000 ms, 3331 cycles
- Task 2 at 179945.000 ms, 3343 cycles
- Task 0 at 179950.000 ms, 4665 cycles
- Task 5 at 179950.000 ms, 4665 cycles
- Task 0 at 179960.000 ms, 3595 cycles
- Task 3 at 179960.000 ms, 3595 cycles
- Task 2 at 179965.000 ms, 3689 cycles
- Task 0 at 179970.000 ms, 3777 cycles
- Task 5 at 179975.000 ms, 3339 cycles
- Task 0 at 179980.000 ms, 3331 cycles
- Task 0 at 179990.000 ms, 3283 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3739831 of them, the longest 22582 cycles (352.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3554953 |
| 1024 to 2047 (16.0 to 32.0 µs) | 67436 |
| 2048 to 4095 (32.0 to 64.0 µs) | 33363 |
| 4096 to 8191 (64.0 to 128.0 µs) | 62077 |
| 8192 to 16383 (128.0 to 256.0 µs) | 21778 |
| 16384 to 32767 (256.0 to 512.0 µs) | 224 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58148 | 22582 / 352.8 |
| timer | 19282 | 20845 / 325.7 |
| job_end | 3629591 | 5129 / 80.1 |
| epilogue | 32810 | 15896 / 248.4 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | timer, exception 22 pending | 0 | 3338 | 3338 / 52.2 | 0 / 0.0 |
| 2 | intake, exception 40 pending | 3632 | 6341 | 2709 / 42.3 | 294 / 4.6 |
| 3 | dispatch, started a Job, exception 24 pending | 6635 | 10216 | 3581 / 56.0 | 294 / 4.6 |
| 4 | timer, exception 24 pending | 10544 | 13994 | 3450 / 53.9 | 328 / 5.1 |
| 5 | timer, exception 36 pending | 14294 | 18541 | 4247 / 66.4 | 300 / 4.7 |
| 6 | dispatch, started a Job | 18841 | 22582 | 3741 / 58.5 | 300 / 4.7 |

Rust halves 21066 cycles (329.2 µs), between them 1516 cycles (23.7 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3828423 of them, the longest 7588 cycles (118.6 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 4082 / 63.8 |
| timer | 6008 / 93.9 |
| job_end | 2367 / 37.0 |
| epilogue | 7588 / 118.6 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 337255 | 18048 | 0.350 |
| 1 | 28463 | 6001 | 0.170 |
| 2 | 4858434 | 20998 | 5.340 |
| 3 | 1556855 | 6024 | 4.660 |
| 4 | 57610 | 12024 | 0.200 |
| 5 | 367628 | 7406 | 0.980 |
| 6 | 124537 | 1880 | 0.990 |
| none | 13015074 | 44551 | 14278.490 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_stress_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_stress_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8999
log=3375
pulse=11942
echo=5999
blocked_releases=8999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=274
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=167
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
  detail=58004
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
  detail=288865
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
  detail=58863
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
  at_ms=179485
  detail=288873
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179485
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=6
  at_ms=179501
  detail=58004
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
  detail=58863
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
  detail=288873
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
  detail=58004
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
  detail=58851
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
  detail=290202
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
  detail=59926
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
  detail=289394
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
  detail=58867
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
     Finished in 9.24s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 83 % (5 of 6 branch outcomes), part1.log 90 % (20 of 22 branch outcomes), part1.pulse 100 % (10 of 10 branch outcomes), part2.filter 69 % (18 of 26 branch outcomes), part2.sampler 62 % (15 of 24 branch outcomes); 0 below

| Item | Functions | Branch outcomes | Covered | Percent | Verdict |
|---|---|---|---|---|---|
| `part0.control` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:state` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:in_cs` | 6 | 4 | 4 | 100 % | pass |
| `part0.echo` | 4 | 0 | 0 | 100 % | pass |
| `part0.sensor` | 8 | 6 | 5 | 83 % | pass |
| `part0.sensor#cs:state` | 8 | 6 | 5 | 83 % | pass |
| `part0.sensor#cs:in_cs` | 8 | 6 | 5 | 83 % | pass |
| `part1.log` | 9 | 22 | 20 | 90 % | pass |
| `part1.pulse` | 7 | 10 | 10 | 100 % | pass |
| `part2.filter` | 19 | 26 | 18 | 69 % | pass |
| `part2.filter#cs:stats` | 19 | 26 | 18 | 69 % | pass |
| `part2.sampler` | 18 | 24 | 15 | 62 % | pass |
| `part2.sampler#cs:stats` | 18 | 24 | 15 | 62 % | pass |

| Function | Branch outcomes | Covered | Uncovered (line:col outcome) |
|---|---|---|---|
| `p1_demo_part2::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part2::traffic_step` | 10 | 5 | 184:8 true, 186:12 true, 186:12 false, 196:12 true, 219:20 false |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 2 | 1 | 210:16 false |
| `p1_demo_part2::Stats::record` | 2 | 1 | 423:12 false |
| `p1_demo_part2::filter` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 6 | 5 | 534:67 false |
| `p1_demo_part2::filter::{closure}::{closure}` | 2 | 2 |  |
| `p1_demo_part2::inject::spin_ms` | 4 | 4 |  |
| `p1_demo_part2::lowpass` | 0 | 0 |  |
| `p1_demo_part2::sampler` | 4 | 4 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 2 | 0 | 699:34 true, 699:34 false |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::filter` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::sampler` | 0 | 0 |  |
| `p1_demo_part2::validate_req` | 0 | 0 |  |
| `p1_demo_part2::Stats::new` | 0 | 0 |  |
| `p1_demo_part1::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::acknowledge` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::start` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::respond` | 6 | 6 |  |
| `p1_demo_part1::log` | 8 | 8 |  |
| `p1_demo_part1::log::{closure}` | 2 | 2 |  |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::log::{closure}` | 2 | 0 | 435:38 true, 435:38 false |
| `p1_demo_part1::pulse` | 0 | 0 |  |
| `p1_demo_part1::pulse::{closure}` | 0 | 0 |  |
| `p1_demo_part1::inject::spin_ms` | 4 | 4 |  |
| `p1_demo_part1::rsk_jobs::log` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::pulse` | 0 | 0 |  |
| `p1_demo_part0::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part0::echo` | 0 | 0 |  |
| `p1_demo_part0::echo::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 409:80 false |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}::{closure}` | 2 | 2 |  |
| `p1_demo_part0::control` | 4 | 4 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::echo` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::sensor` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control` | 0 | 0 |  |
| `p1_demo_part0::validate_rep` | 0 | 0 |  |
