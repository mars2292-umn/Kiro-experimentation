# HIL coverage run (task 19.2, R34.4) over the stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:c94825eb3af0f138e7f514a9674fd771ed7ec5b599d620fbfa501bdac77f128f

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 206 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 254275 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (17 below 4 ticks, 27 below 8, 45 below 16); 5501 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9841 cycles (153.8 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.866 ms (55444 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 5999 Jobs, response at most 0.322 ms (20588 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 8999 Jobs, response at most 5.984 ms (382960 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11943 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2288 cycles (35.8 µs), mean 2064 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2140 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 21722 cycles (339.4 µs) over 3760347 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7460 cycles (116.6 µs) over 3850975 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11942 response edges inside the run (target counted 11942) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.5 % of the run, the Kernel 41.9 % over 1836570 entries; runs per Task [18045, 6001, 20998, 6033, 12074, 7426, 1873] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22674 cycles (0.354 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21760 cycles (0.340 ms at 100000 samples/s; 18045 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 276 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 168 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 9841 / 153.8 | 3942 | 2^12:10087 2^13:7879 2^14:33 |
| 2 | 8999 | 8932 / 139.6 | 3622 | 2^12:8329 2^13:595 2^14:75 |
| 3 | 4499 | 9841 / 153.8 | 3847 | 2^12:3490 2^13:994 2^14:15 |
| 5 | 7199 | 9841 / 153.8 | 3976 | 2^12:4405 2^13:2733 2^14:61 |
| 6 | 1799 | 9841 / 153.8 | 4125 | 2^12:899 2^13:894 2^14:6 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.866 | 0 | 0 | 0 |
| 1 | 5999 | 0.322 | 0 | 0 | 0 |
| 2 | 8999 | 5.984 | 0 | 0 | 0 |
| 3 | 3375 | 4.746 | 0 | 0 | 0 |
| 4 | 11942 | 5.998 | 11943 | 2288 | 2064 |
| 5 | 6300 | 6.634 | 0 | 0 | 0 |
| 6 | 900 | 12.062 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 22674 / 0.354 (min 11200, mean 12859) | 0 above the Budget; 2^14:17707 2^15:293 |
| Task 1 entry | 5999 | 11134 / 0.174 (min 3784, mean 3926) | 0 above the Budget; 2^12:5974 2^13:4 2^14:21 |
| Task 2 entry | 8999 | 350189 / 5.472 (min 338569, mean 340965) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 208415 / 3.256 (min 191307, mean 197755) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11942 | 14560 / 0.228 (min 3932, mean 4060) | 0 above the Budget; 2^12:10469 2^13:1364 2^14:109 |
| Task 5 entry | 6300 | 39042 / 0.610 (min 22866, mean 29318) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 43335 / 0.677 (min 27476, mean 30582) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11667 / 0.182 | |
| Task 0 on Resource 1 | 18000 | 7786 / 0.122 | |
| Task 2 on Resource 0 | 8999 | 329943 / 5.155 | |
| Task 2 on Resource 1 | 17998 | 11401 / 0.178 | |
| Task 5 on Resource 2 | 12600 | 28240 / 0.441 | |
| Task 6 on Resource 2 | 900 | 10056 / 0.157 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58440 | 3213 / 50.20 | 2985 |
| timer | 51380 | 5300 / 82.81 | 3202 |
| intake | 11943 | 2422 / 37.84 | 2180 |
| lock | 77397 | 517 / 8.08 | 515 |
| unlock | 76497 | 1799 / 28.11 | 1595 |
| job_end | 55515 | 2076 / 32.44 | 1781 |
| now | 3504805 | 292 / 4.56 | 290 |
| raise | 6000 | 1972 / 30.81 | 1912 |
| dma | 8999 | 912 / 14.25 | 643 |
| epilogue | 58440 | 1327 / 20.73 | 682 |
| restart | 900 | 5300 / 82.81 | 5211 |
| enforce | 2925 | 5300 / 82.81 | 3998 |
| view | 72400 | 309 / 4.83 | 277 |

Entries that interrupted an executing Job: Task 0: 2526, Task 1: 46, Task 2: 30131, Task 3: 5715, Task 4: 245, Task 5: 1645, Task 6: 1163

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8424 cycles; Task 1: 2 (timer, intake), 5377 cycles; Task 2: 5 (dispatch, timer, intake), 14954 cycles; Task 3: 4 (dispatch, timer, intake), 11495 cycles; Task 4: 3 (dispatch, timer), 10361 cycles; Task 5: 4 (dispatch, timer, intake), 11555 cycles; Task 6: 4 (dispatch, timer, intake), 11363 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3804 cycles
- Task 0 at 179940.000 ms, 3373 cycles
- Task 2 at 179945.000 ms, 3377 cycles
- Task 0 at 179950.000 ms, 4508 cycles
- Task 5 at 179950.000 ms, 4508 cycles
- Task 0 at 179960.000 ms, 3633 cycles
- Task 3 at 179960.000 ms, 3633 cycles
- Task 2 at 179965.000 ms, 8193 cycles
- Task 0 at 179970.000 ms, 3548 cycles
- Task 5 at 179975.000 ms, 3377 cycles
- Task 0 at 179980.000 ms, 3373 cycles
- Task 0 at 179990.000 ms, 3317 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3760347 of them, the longest 21722 cycles (339.4 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3575589 |
| 1024 to 2047 (16.0 to 32.0 µs) | 66810 |
| 2048 to 4095 (32.0 to 64.0 µs) | 32985 |
| 4096 to 8191 (64.0 to 128.0 µs) | 63599 |
| 8192 to 16383 (128.0 to 256.0 µs) | 21095 |
| 16384 to 32767 (256.0 to 512.0 µs) | 269 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58136 | 21722 / 339.4 |
| timer | 19291 | 21057 / 329.0 |
| job_end | 3650082 | 5123 / 80.0 |
| epilogue | 32838 | 13763 / 215.0 |

The longest one's 7 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 618 | 618 / 9.7 | 0 / 0.0 |
| 2 | timer, enforced an Overrun, an unwind follows, exception 24 pending | 876 | 5236 | 4360 / 68.1 | 258 / 4.0 |
| 3 | epilogue, exception 24 pending | 5461 | 6217 | 756 / 11.8 | 225 / 3.5 |
| 4 | timer, exception 38 pending | 6497 | 11047 | 4550 / 71.1 | 280 / 4.4 |
| 5 | timer, exception 22 pending | 11334 | 14960 | 3626 / 56.7 | 287 / 4.5 |
| 6 | intake, exception 38 pending | 15247 | 17948 | 2701 / 42.2 | 287 / 4.5 |
| 7 | dispatch, started a Job | 18235 | 21722 | 3487 / 54.5 | 287 / 4.5 |

Rust halves 20098 cycles (314.0 µs), between them 1624 cycles (25.4 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3850975 of them, the longest 7460 cycles (116.6 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows; it ended with: epilogue.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3786 / 59.2 |
| timer | 6011 / 93.9 |
| job_end | 2363 / 36.9 |
| epilogue | 7460 / 116.6 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 333955 | 18045 | 0.340 |
| 1 | 27522 | 6001 | 0.160 |
| 2 | 4848965 | 20998 | 5.330 |
| 3 | 1556218 | 6033 | 4.680 |
| 4 | 56473 | 12074 | 0.170 |
| 5 | 364935 | 7426 | 1.000 |
| 6 | 125086 | 1873 | 0.990 |
| none | 13270270 | 44481 | 16556.410 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/stimulus-storm/thumbv7em-none-eabihf/release/hil-stimulus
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
loop:part0:sensor:hold=276
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=168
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
  detail=58581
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
  detail=289087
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
  detail=58424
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
  at_ms=179490
  detail=290430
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
  detail=58561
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
  detail=58416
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
  detail=289103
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
  detail=58577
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
  detail=58400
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
  detail=290752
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
  detail=58577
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
  detail=289103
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
  detail=58416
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
     Finished in 9.13s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 83 % (5 of 6 branch outcomes), part1.log 90 % (20 of 22 branch outcomes), part1.pulse 100 % (10 of 10 branch outcomes), part2.filter 73 % (19 of 26 branch outcomes), part2.sampler 62 % (15 of 24 branch outcomes); 0 below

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
| `part2.filter` | 19 | 26 | 19 | 73 % | pass |
| `part2.filter#cs:stats` | 19 | 26 | 19 | 73 % | pass |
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
| `p1_demo_part2::filter::{closure}` | 6 | 6 |  |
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
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 405:80 false |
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
