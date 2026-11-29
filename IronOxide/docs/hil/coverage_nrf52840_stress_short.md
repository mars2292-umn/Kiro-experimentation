# HIL coverage run (task 19.2, R34.4) over the stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:87d19026f1c84aacb25b214199500fccf18534e11c8a6cd1ed67ef077964149f

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 8 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 1 not observed |
| target run | pass | RSK-OK after 208 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 259816 compares left to the hardware, the closest 2 ticks ahead of the counter captured after the write (3 below 4 ticks, 17 below 8, 38 below 16); 6575 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9327 cycles (145.7 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.857 ms (54840 cycles) against WCRT 8.934 ms (571800 cycles); part0.echo: 5999 Jobs, response at most 0.313 ms (20032 cycles) against WCRT 9.341 ms (597800 cycles); part0.sensor: 8999 Jobs, response at most 5.910 ms (378272 cycles) against WCRT 9.489 ms (607300 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11945 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2236 cycles (34.9 µs), mean 1996 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2070 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 21810 cycles (340.8 µs) over 4156665 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7350 cycles (114.8 µs) over 4250242 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11944 response edges inside the run (target counted 11944) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.0 % of the run, the Kernel 42.1 % over 1867148 entries; runs per Task [18056, 6001, 20999, 6010, 12026, 7417, 1900] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21962 cycles (0.343 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18056 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:405 | 10_000_000 | 308 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:443 | 50_000_000 | 0 | not run |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:216 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:424 | 10_000_000 | 188 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 9183 / 143.5 | 3742 | 2^12:15606 2^13:2377 2^14:16 |
| 2 | 8999 | 9327 / 145.7 | 3509 | 2^12:8418 2^13:567 2^14:14 |
| 3 | 4499 | 9163 / 143.2 | 3708 | 2^12:3561 2^13:932 2^14:6 |
| 5 | 7199 | 9183 / 143.5 | 3820 | 2^12:4983 2^13:2205 2^14:11 |
| 6 | 1799 | 9183 / 143.5 | 4026 | 2^12:883 2^13:911 2^14:5 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.857 | 0 | 0 | 0 |
| 1 | 5999 | 0.313 | 0 | 0 | 0 |
| 2 | 8999 | 5.910 | 0 | 0 | 0 |
| 3 | 3375 | 4.716 | 0 | 0 | 0 |
| 4 | 11944 | 6.026 | 11945 | 2236 | 1996 |
| 5 | 6300 | 6.574 | 0 | 0 | 0 |
| 6 | 900 | 11.962 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21962 / 0.343 (min 10621, mean 12256) | 0 above the Budget; 2^14:17763 2^15:237 |
| Task 1 entry | 5999 | 10706 / 0.167 (min 3629, mean 3757) | 0 above the Budget; 2^12:5978 2^13:4 2^14:17 |
| Task 2 entry | 8999 | 348555 / 5.446 (min 337675, mean 339853) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 207622 / 3.244 (min 191074, mean 197293) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11944 | 14801 / 0.231 (min 3765, mean 4201) | 0 above the Budget; 2^12:10811 2^13:1059 2^14:74 |
| Task 5 entry | 6300 | 41562 / 0.649 (min 21814, mean 29608) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 41484 / 0.648 (min 28617, mean 31682) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11236 / 0.176 | |
| Task 0 on Resource 1 | 18000 | 11382 / 0.178 | |
| Task 2 on Resource 0 | 8999 | 329264 / 5.145 | |
| Task 2 on Resource 1 | 17998 | 7557 / 0.118 | |
| Task 5 on Resource 2 | 12600 | 27525 / 0.430 | |
| Task 6 on Resource 2 | 900 | 9701 / 0.152 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58442 | 3106 / 48.53 | 2892 |
| timer | 57989 | 5264 / 82.25 | 3081 |
| intake | 11945 | 2353 / 36.77 | 2112 |
| lock | 77397 | 464 / 7.25 | 462 |
| unlock | 76497 | 1748 / 27.31 | 1513 |
| job_end | 55517 | 2011 / 31.42 | 1684 |
| now | 3897457 | 228 / 3.56 | 225 |
| raise | 6000 | 1895 / 29.61 | 1833 |
| dma | 8999 | 846 / 13.22 | 578 |
| epilogue | 58442 | 1263 / 19.73 | 625 |
| restart | 900 | 5264 / 82.25 | 5053 |
| enforce | 2925 | 5264 / 82.25 | 3855 |
| view | 72342 | 311 / 4.86 | 280 |

Entries that interrupted an executing Job: Task 0: 2705, Task 1: 38, Task 2: 29954, Task 3: 6483, Task 4: 1226, Task 5: 4575, Task 6: 2780

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8312 cycles; Task 1: 2 (timer, intake), 5182 cycles; Task 2: 5 (dispatch, timer, intake), 13879 cycles; Task 3: 3 (dispatch, timer, intake), 8411 cycles; Task 4: 3 (dispatch, timer), 9473 cycles; Task 5: 4 (dispatch, timer, intake), 11121 cycles; Task 6: 4 (dispatch, timer, intake), 11165 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3727 cycles
- Task 0 at 179940.000 ms, 3279 cycles
- Task 2 at 179945.000 ms, 3287 cycles
- Task 0 at 179950.000 ms, 4007 cycles
- Task 5 at 179950.000 ms, 4007 cycles
- Task 0 at 179960.000 ms, 3551 cycles
- Task 3 at 179960.000 ms, 3551 cycles
- Task 2 at 179965.000 ms, 4047 cycles
- Task 0 at 179970.000 ms, 4123 cycles
- Task 5 at 179975.000 ms, 3295 cycles
- Task 0 at 179980.000 ms, 3279 cycles
- Task 0 at 179990.000 ms, 3235 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 4156665 of them, the longest 21810 cycles (340.8 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3967495 |
| 1024 to 2047 (16.0 to 32.0 µs) | 68239 |
| 2048 to 4095 (32.0 to 64.0 µs) | 42717 |
| 4096 to 8191 (64.0 to 128.0 µs) | 62266 |
| 8192 to 16383 (128.0 to 256.0 µs) | 15819 |
| 16384 to 32767 (256.0 to 512.0 µs) | 129 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56549 | 21810 / 340.8 |
| timer | 25371 | 20066 / 313.5 |
| job_end | 4041721 | 5669 / 88.6 |
| epilogue | 33024 | 13257 / 207.1 |

The longest one's 7 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 525 | 525 / 8.2 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 778 | 4268 | 3490 / 54.5 | 253 / 4.0 |
| 3 | timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 24 pending | 4563 | 10798 | 6235 / 97.4 | 295 / 4.6 |
| 4 | epilogue, exception 24 pending | 11025 | 11717 | 692 / 10.8 | 227 / 3.5 |
| 5 | timer, exception 22 pending | 11997 | 15284 | 3287 / 51.4 | 280 / 4.4 |
| 6 | intake, exception 40 pending | 15573 | 18147 | 2574 / 40.2 | 289 / 4.5 |
| 7 | dispatch, started a Job | 18436 | 21810 | 3374 / 52.7 | 289 / 4.5 |

Rust halves 20177 cycles (315.3 µs), between them 1633 cycles (25.5 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 4250242 of them, the longest 7350 cycles (114.8 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3680 / 57.5 |
| timer | 5914 / 92.4 |
| job_end | 2258 / 35.3 |
| epilogue | 7350 / 114.8 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 318122 | 18056 | 0.330 |
| 1 | 26340 | 6001 | 0.160 |
| 2 | 4832274 | 20999 | 5.320 |
| 3 | 1552869 | 6010 | 4.650 |
| 4 | 59868 | 12026 | 0.160 |
| 5 | 359321 | 7417 | 0.870 |
| 6 | 127298 | 1900 | 1.000 |
| none | 13505988 | 44543 | 18443.720 |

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
pulse=11944
echo=5999
blocked_releases=8999
filter=0
filter_state_bits=0
sampler=0
dma_ok=0
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=308
loop:part0:sensor:late=0
loop:part1:spin_ms:spin=0
loop:part1:log:busy=188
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
  detail=58989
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
  detail=289191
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
  detail=52323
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
  detail=289235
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
  detail=58877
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
  detail=52323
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
  detail=288710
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
  detail=59001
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
  detail=52295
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
  detail=288686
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
  detail=58981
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
  detail=291502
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
  detail=52470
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
     Finished in 9.21s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 83 % (5 of 6 branch outcomes), part1.log 90 % (20 of 22 branch outcomes), part1.pulse 100 % (10 of 10 branch outcomes), part2.filter 65 % (17 of 26 branch outcomes), part2.sampler 58 % (14 of 24 branch outcomes); 0 below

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
| `part2.filter` | 19 | 26 | 17 | 65 % | pass |
| `part2.filter#cs:stats` | 19 | 26 | 17 | 65 % | pass |
| `part2.sampler` | 18 | 24 | 14 | 58 % | pass |
| `part2.sampler#cs:stats` | 18 | 24 | 14 | 58 % | pass |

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
| `p1_demo_part2::inject::spin_ms` | 4 | 3 | 38:84 false |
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
| `p1_demo_part1::log::{closure}` | 2 | 0 | 415:38 true, 415:38 false |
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
