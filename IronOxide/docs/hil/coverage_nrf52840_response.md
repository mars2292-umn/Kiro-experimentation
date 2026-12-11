# HIL coverage run (R34.4, R53.3) over the response suite: fault injection for every response of R14.5 (task 7.5, R14.11)

Verdict: **pass**

Target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz.

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| target run | pass | the report ran after 24.6 s (the safe state of 1.9 s, by design) |
| responses (R14.5, R14.11) | pass | 45 events; overrun at 201 ms: control's Budget overrun, RECORD_AND_CONTINUE \| memmanage at 250 ms: filter's fault \| end_job at 250 ms: END_JOB as part2's fault response \| overrun at 412 ms: log's Budget overrun \| end_job at 412 ms: END_JOB as part1's Overrun_Response \| overrun at 501 ms: filter's Budget overrun inside its Critical_Section \| partition_restart at 501 ms: END_JOB escalated to RESTART_PARTITION (R18.4) \| resource_released at 501 ms: the Resource released by force (R8.9) \| message_rejected at 610 ms: log's invalid reply rejected by control's validation function (R42.4) \| partition_restart at 610 ms: RESTART_PARTITION as part1's fault response to the rejected message \| memmanage at 801 ms: log's fault \| partition_restart at 801 ms: RESTART_PARTITION as part1's fault response \| deadline_miss at 1325 ms: sensor's own deadline miss (R9.6; KD-R9.6 fixed), RECORD_ONLY \| deadline_miss at 1345 ms: the deadline miss of sensor's held Release (R9.7), RECORD_ONLY \| deadline_miss at 1350 ms: filter's deadline missed while pending (its Release of 1,325 ms) \| partition_stop at 1350 ms: STOP_PARTITION as part2's deadline-miss response \| protocol_violation at 1870 ms: control's dropped role state reported as a Protocol violation (R41.2), no response \| memmanage at 1900 ms: control's fault \| safe_state at 1900 ms: SAFE_STATE as part0's fault response \| overrun at 1313 ms: sensor's Budget overrun, RECORD_AND_CONTINUE |
| part0 unchanged by the other Partitions' responses (R14.9) | pass | control 190 (189 or 190 expected), echo 63 (about 63), sensor 90 (90: 95 Releases less the five its 120 ms Job held and discarded) at the safe state of 1.9 s |
| part1 restarted at 800 ms: state re-initialized, Releases resumed (R14.5) | pass | log 25 (about 25 since the restart; 47 had it kept its state), pulse 55 (about 56 since the restart) |
| peer-state errors after part1's restart (R42.3, task 21.4) | pass | telemetry_peer 2 (2 expected: the restarts of 600 and 800 ms), pingpong_peer 2 (2 expected), pingpong_rejected 1 (1 expected: the invalid reply of 600 ms), pingpong_reps 41 (about 43: one round per log Job but the restarts') |
| part2 restarted at 500 ms and stopped at 1,325 ms (R14.5) | pass | filter 32 (about 32 between the restart and the stop; 76 had it run to the end), sampler 8 (about 8) |
| pulse answered throughout (the source restarted with its Partition; R14.9 after part2's stop) | pass | 39 answered pulses before part1's restart of 800 ms, outside the 100 ms around its restart for the rejected reply (at least 32 required), 24 between the restart and sensor's 120 ms Job (of 23), 24 after part2's stop (of 23); 101 matched in all, latency 110 to 14620 µs |

## The Kernel's events

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 0 | 0.000 | debugger | - | - | 0x1 |
| 1 | 201.108 | overrun | 0 | 0 | 0xfb99 |
| 2 | 250.955 | memmanage | 5 | 2 | 0x0 |
| 3 | 250.955 | end_job | 5 | 2 | 0x2 |
| 4 | 412.888 | overrun | 3 | 1 | 0x5e5eb |
| 5 | 412.888 | end_job | 3 | 1 | 0x6 |
| 6 | 501.525 | overrun | 5 | 2 | 0xcc35 |
| 7 | 501.525 | partition_restart | - | 2 | 0x6 |
| 8 | 501.525 | resource_released | 5 | 2 | 0x1 |
| 9 | 610.462 | message_rejected | 3 | 1 | 0x0 |
| 10 | 610.462 | partition_restart | - | 1 | 0x1a |
| 11 | 801.178 | memmanage | 3 | 1 | 0x0 |
| 12 | 801.178 | partition_restart | - | 1 | 0x2 |
| 13 | 1313.408 | overrun | 2 | 0 | 0x7a7ac |
| 14 | 1325.016 | deadline_miss | 2 | 0 | 0x0 |
| 15 | 1325.016 | release_overlap | 2 | 0 | 0x0 |
| 16 | 1330.188 | endpoint_full | 0 | 0 | 0x0 |
| 17 | 1333.773 | deadline_miss | 4 | 1 | 0x0 |
| 18 | 1340.191 | endpoint_full | 0 | 0 | 0x0 |
| 19 | 1345.012 | deadline_miss | 2 | 0 | 0x0 |
| 20 | 1345.012 | mit_violation | 2 | 0 | 0x0 |
| 21 | 1350.019 | deadline_miss | 5 | 2 | 0x0 |
| 22 | 1350.019 | partition_stop | - | 2 | 0x7 |
| 23 | 1350.211 | endpoint_full | 0 | 0 | 0x0 |
| 24 | 1360.022 | deadline_miss | 3 | 1 | 0x0 |
| 25 | 1360.022 | mit_violation | 3 | 1 | 0x0 |
| 26 | 1360.202 | endpoint_full | 0 | 0 | 0x0 |
| 27 | 1365.011 | mit_violation | 2 | 0 | 0x0 |
| 28 | 1370.175 | endpoint_full | 0 | 0 | 0x0 |
| 29 | 1380.184 | endpoint_full | 0 | 0 | 0x0 |
| 30 | 1385.023 | mit_violation | 2 | 0 | 0x0 |
| 31 | 1390.187 | endpoint_full | 0 | 0 | 0x0 |
| 32 | 1400.018 | mit_violation | 3 | 1 | 0x0 |
| 33 | 1400.197 | endpoint_full | 0 | 0 | 0x0 |
| 34 | 1405.026 | mit_violation | 2 | 0 | 0x0 |
| 35 | 1410.190 | endpoint_full | 0 | 0 | 0x0 |
| 36 | 1420.180 | endpoint_full | 0 | 0 | 0x0 |
| 37 | 1425.021 | mit_violation | 2 | 0 | 0x0 |
| 38 | 1430.187 | endpoint_full | 0 | 0 | 0x0 |
| 39 | 1870.479 | protocol_violation | 0 | 0 | 0x0 |
| 40 | 1870.698 | protocol_violation | 0 | 0 | 0x0 |
| 41 | 1880.403 | protocol_violation | 0 | 0 | 0x0 |
| 42 | 1890.572 | protocol_violation | 0 | 0 | 0x0 |
| 43 | 1900.178 | memmanage | 0 | 0 | 0x0 |
| 44 | 1900.178 | safe_state | - | - | 0x0 |

## The Kernel's record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 190 | 5428 / 84.8 | 3839 | 2^12:118 2^13:72 |
| 2 | 90 | 5108 / 79.8 | 3375 | 2^12:87 2^13:3 |
| 3 | 45 | 4285 / 67.0 | 3684 | 2^12:38 2^13:7 |
| 5 | 53 | 4717 / 73.7 | 3813 | 2^12:35 2^13:18 |
| 6 | 13 | 4200 / 65.6 | 3986 | 2^12:7 2^13:6 |

Releases recorded: 391; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 190 | 2.509 | 0 | 0 | 0 |
| 1 | 63 | 0.235 | 0 | 0 | 0 |
| 2 | 90 | 125.982 | 0 | 0 | 0 |
| 3 | 44 | 119.840 | 0 | 0 | 0 |
| 4 | 100 | 117.698 | 100 | 2333 | 2081 |
| 5 | 51 | 6.333 | 0 | 0 | 0 |
| 6 | 13 | 13.132 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 190 | 152145 / 2.377 (min 19361, mean 22338) | 1 above the Budget; 2^15:190 |
| Task 1 entry | 63 | 4088 / 0.064 (min 3819, mean 3946) | 0 above the Budget; 2^12:63 |
| Task 2 entry | 90 | 7706412 / 120.413 (min 337724, mean 424395) | 1 above the Budget; 2^15:90 |
| Task 3 entry | 44 | 218725 / 3.418 (min 130627, mean 210840) | 0 above the Budget; 2^15:44 |
| Task 4 entry | 100 | 4269 / 0.067 (min 3975, mean 4035) | 0 above the Budget; 2^12:85 2^13:15 |
| Task 5 entry | 51 | 15911 / 0.249 (min 9961, mean 10331) | 0 above the Budget; 2^14:51 |
| Task 6 entry | 13 | 15368 / 0.240 (min 7910, mean 8662) | 0 above the Budget; 2^13:11 2^14:2 |
| Task 0 on Resource 0 | 190 | 4530 / 0.071 | |
| Task 0 on Resource 1 | 190 | 4463 / 0.070 | |
| Task 2 on Resource 0 | 90 | 322934 / 5.046 | |
| Task 2 on Resource 1 | 180 | 3840 / 0.060 | |
| Task 5 on Resource 2 | 51 | 4508 / 0.070 | |
| Task 6 on Resource 2 | 13 | 6514 / 0.102 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 556 | 3345 / 52.27 | 3092 |
| timer | 496 | 4655 / 72.73 | 3076 |
| intake | 100 | 2496 / 39.00 | 2258 |
| lock | 715 | 512 / 8.00 | 509 |
| unlock | 714 | 1865 / 29.14 | 1605 |
| job_end | 551 | 2131 / 33.30 | 1792 |
| now | 39749 | 295 / 4.61 | 293 |
| raise | 68 | 2627 / 41.05 | 1939 |
| dma | 2 | 895 / 13.98 | 895 |
| fault | 3 | 2682 / 41.91 | 2127 |
| epilogue | 555 | 1341 / 20.95 | 707 |
| restart | 3 | 4655 / 72.73 | 3321 |
| stop | 1 | 4454 / 69.59 | 4454 |
| enforce | 4 | 4655 / 72.73 | 3652 |
| view | 703 | 323 / 5.05 | 287 |
| send | 277 | 2252 / 35.19 | 2110 |
| recv | 369 | 969 / 15.14 | 908 |

Entries that interrupted an executing Job: Task 0: 32, Task 2: 339, Task 3: 34, Task 5: 4, Task 6: 2

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 3279 cycles; Task 1: none; Task 2: 57 (dispatch, timer, intake), 179308 cycles; Task 3: 2 (dispatch, intake), 5600 cycles; Task 4: none; Task 5: 2 (dispatch, intake), 5788 cycles; Task 6: 2 (dispatch, intake), 5603 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 1840.000 ms, 3636 cycles
- Task 3 at 1840.000 ms, 3636 cycles
- Task 2 at 1845.000 ms, 3248 cycles
- Task 0 at 1850.000 ms, 4285 cycles
- Task 0 at 1860.000 ms, 3272 cycles
- Task 2 at 1865.000 ms, 3276 cycles
- Task 0 at 1870.000 ms, 4185 cycles
- Task 0 at 1880.000 ms, 3540 cycles
- Task 3 at 1880.000 ms, 3540 cycles
- Task 2 at 1885.000 ms, 3276 cycles
- Task 0 at 1890.000 ms, 4189 cycles
- Task 0 at 1900.000 ms, 3652 cycles

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 92000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_response/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_response/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=190
sensor=90
log=25
pulse=55
echo=63
blocked_releases=89
filter=32
filter_state_bits=1120220744
sampler=8
dma_ok=8
telemetry_rx=96
telemetry_last=188
telemetry_full=11
pingpong_reps=41
pingpong_last=182
pingpong_reqs=23
pingpong_rejected=1
pingpong_peer=2
telemetry_peer=2
protocol_violations=4
first_memmanage_cfsr=2147483778
first_memmanage_mmfar=536870912
events=32
event=6
  task=2
  at_ms=1313
  detail=501676
  prs_lo=134217728
  prs_hi=0
event=7
  task=2
  at_ms=1325
  detail=0
  prs_lo=134217728
  prs_hi=0
event=8
  task=2
  at_ms=1325
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1330
  detail=0
  prs_lo=16384
  prs_hi=0
event=7
  task=4
  at_ms=1333
  detail=0
  prs_lo=134217728
  prs_hi=0
event=25
  task=0
  at_ms=1340
  detail=0
  prs_lo=16384
  prs_hi=0
event=7
  task=2
  at_ms=1345
  detail=0
  prs_lo=134217728
  prs_hi=0
event=9
  task=2
  at_ms=1345
  detail=0
  prs_lo=4096
  prs_hi=0
event=7
  task=5
  at_ms=1350
  detail=0
  prs_lo=134217728
  prs_hi=0
event=17
  task=255
  at_ms=1350
  detail=7
  prs_lo=0
  prs_hi=0
event=25
  task=0
  at_ms=1350
  detail=0
  prs_lo=16384
  prs_hi=0
event=7
  task=3
  at_ms=1360
  detail=0
  prs_lo=134217728
  prs_hi=0
event=9
  task=3
  at_ms=1360
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1360
  detail=0
  prs_lo=16384
  prs_hi=0
event=9
  task=2
  at_ms=1365
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1370
  detail=0
  prs_lo=16384
  prs_hi=0
event=25
  task=0
  at_ms=1380
  detail=0
  prs_lo=16384
  prs_hi=0
event=9
  task=2
  at_ms=1385
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1390
  detail=0
  prs_lo=16384
  prs_hi=0
event=9
  task=3
  at_ms=1400
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1400
  detail=0
  prs_lo=16384
  prs_hi=0
event=9
  task=2
  at_ms=1405
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1410
  detail=0
  prs_lo=16384
  prs_hi=0
event=25
  task=0
  at_ms=1420
  detail=0
  prs_lo=16384
  prs_hi=0
event=9
  task=2
  at_ms=1425
  detail=0
  prs_lo=4096
  prs_hi=0
event=25
  task=0
  at_ms=1430
  detail=0
  prs_lo=16384
  prs_hi=0
event=12
  task=0
  at_ms=1870
  detail=0
  prs_lo=16384
  prs_hi=0
event=12
  task=0
  at_ms=1870
  detail=0
  prs_lo=16384
  prs_hi=0
event=12
  task=0
  at_ms=1880
  detail=0
  prs_lo=16384
  prs_hi=0
event=12
  task=0
  at_ms=1890
  detail=0
  prs_lo=16384
  prs_hi=0
event=2
  task=0
  at_ms=1900
  detail=0
  prs_lo=541065216
  prs_hi=0
event=18
  task=255
  at_ms=1900
  detail=0
  prs_lo=0
  prs_hi=0
RSK-OK
Firmware exited successfully
     Finished in 8.94s
```

## Branch coverage of the Task entries under the suite (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 94 % (17 of 18 branch outcomes), part0.echo 83 % (5 of 6 branch outcomes), part0.sensor 83 % (10 of 12 branch outcomes), part1.log 96 % (25 of 26 branch outcomes), part1.pulse 91 % (11 of 12 branch outcomes), part2.filter 81 % (13 of 16 branch outcomes), part2.sampler 71 % (10 of 14 branch outcomes); 0 below

| Item | Functions | Branch outcomes | Covered | Percent | Verdict |
|---|---|---|---|---|---|
| `part0.control` | 29 | 18 | 17 | 94 % | pass |
| `part0.control#cs:state` | 29 | 18 | 17 | 94 % | pass |
| `part0.control#cs:in_cs` | 29 | 18 | 17 | 94 % | pass |
| `part0.echo` | 21 | 6 | 5 | 83 % | pass |
| `part0.sensor` | 24 | 12 | 10 | 83 % | pass |
| `part0.sensor#cs:state` | 24 | 12 | 10 | 83 % | pass |
| `part0.sensor#cs:in_cs` | 24 | 12 | 10 | 83 % | pass |
| `part1.log` | 24 | 26 | 25 | 96 % | pass |
| `part1.pulse` | 22 | 12 | 11 | 91 % | pass |
| `part2.filter` | 17 | 16 | 13 | 81 % | pass |
| `part2.filter#cs:stats` | 17 | 16 | 13 | 81 % | pass |
| `part2.sampler` | 16 | 14 | 10 | 71 % | pass |
| `part2.sampler#cs:stats` | 16 | 14 | 10 | 71 % | pass |

| Function | Branch outcomes | Covered | Uncovered (line:col outcome) |
|---|---|---|---|
| `p1_demo_part2::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part2::plain_request` | 2 | 2 |  |
| `p1_demo_part2::plain_request::{closure}` | 2 | 1 | 74:16 false |
| `p1_demo_part2::plain_request::{closure}` | 0 | 0 |  |
| `p1_demo_part2::plain_request::{closure}` | 0 | 0 |  |
| `p1_demo_part2::Stats::record` | 2 | 1 | 423:12 false |
| `p1_demo_part2::filter` | 4 | 4 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::inject::fault` | 0 | 0 |  |
| `p1_demo_part2::inject::window` | 2 | 2 |  |
| `p1_demo_part2::inject::spin_ms` | 4 | 3 | 38:84 false |
| `p1_demo_part2::lowpass` | 0 | 0 |  |
| `p1_demo_part2::sampler` | 2 | 1 | 728:8 false |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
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
| `p1_demo_part1::log` | 14 | 14 |  |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::pulse` | 0 | 0 |  |
| `p1_demo_part1::pulse::{closure}` | 0 | 0 |  |
| `p1_demo_part1::inject::fault` | 0 | 0 |  |
| `p1_demo_part1::inject::window` | 2 | 2 |  |
| `p1_demo_part1::inject::spin_ms` | 4 | 3 | 33:84 false |
| `p1_demo_part1::rsk_jobs::log` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::pulse` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::fresh` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::fresh` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::fresh` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::advance` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::advance` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::advance` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>::advance` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::raw` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S0>::try_recv` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S1>::send_rep` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S2>::finish` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::State::is_empty` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::Sink<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `p1_demo_part1::rsk_roles::pingpong_sink::State::initial` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::State$u20$as$u20$core::convert::From<p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S0>>>::from` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::State$u20$as$u20$core::convert::From<p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S1>>>::from` | 0 | 0 |  |
| `_<p1_demo_part1::rsk_roles::pingpong_sink::State$u20$as$u20$core::convert::From<p1_demo_part1::rsk_roles::pingpong_sink::Sink<p1_demo_part1::rsk_roles::pingpong_sink::S2>>>::from` | 0 | 0 |  |
| `p1_demo_part0::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part0::validate_rep` | 0 | 0 |  |
| `p1_demo_part0::echo` | 0 | 0 |  |
| `p1_demo_part0::echo::{closure}` | 0 | 0 |  |
| `p1_demo_part0::inject::fault` | 0 | 0 |  |
| `p1_demo_part0::inject::window` | 2 | 2 |  |
| `p1_demo_part0::inject::spin_ms` | 4 | 3 | 38:84 false |
| `p1_demo_part0::sensor` | 2 | 2 |  |
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 409:80 false |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control` | 12 | 12 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::echo` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::sensor` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::fresh` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::fresh` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::fresh` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::advance` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::advance` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::advance` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>::advance` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::raw` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S0>::send_req` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S0>::send_stop` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S1>::try_recv` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::State::is_empty` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<S>$u20$as$u20$core::ops::drop::Drop>::drop` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S2>::finish` | 0 | 0 |  |
| `p1_demo_part0::rsk_roles::pingpong_ctl::State::initial` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::State$u20$as$u20$core::convert::From<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S0>>>::from` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::State$u20$as$u20$core::convert::From<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S1>>>::from` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_roles::pingpong_ctl::State$u20$as$u20$core::convert::From<p1_demo_part0::rsk_roles::pingpong_ctl::Ctl<p1_demo_part0::rsk_roles::pingpong_ctl::S2>>>::from` | 0 | 0 |  |
| `_<p1_demo_part0::rsk_validate::telemetry_ctl$u20$as$u20$rsk::Validate<u32>>::accept` | 0 | 0 |  |
