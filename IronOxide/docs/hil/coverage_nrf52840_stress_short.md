# HIL coverage run (task 19.2, R34.4) over the stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:afffa2b221fb6d0a49988229e67a6fb5441be0de46b7b64f748fcd2de6baa705

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.6 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 204 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 254466 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (5 below 4 ticks, 16 below 8, 48 below 16); 5135 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 9843 cycles (153.8 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.870 ms (55700 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 5999 Jobs, response at most 0.326 ms (20856 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 8999 Jobs, response at most 5.994 ms (383640 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11943 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2289 cycles (35.8 µs), mean 2058 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2134 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 20969 cycles (327.6 µs) over 3748705 spans, closed by a timer entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7190 cycles (112.3 µs) over 3838430 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11942 response edges inside the run (target counted 11942) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.9 % of the run, the Kernel 41.5 % over 1835841 entries; runs per Task [18027, 6000, 20998, 6020, 12036, 7435, 1892] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 26567 cycles (0.415 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 25600 cycles (0.400 ms at 100000 samples/s; 18027 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 275 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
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
| 0 | 17999 | 9843 / 153.8 | 3976 | 2^12:9989 2^13:7975 2^14:35 |
| 2 | 8999 | 9071 / 141.7 | 3541 | 2^12:8374 2^13:613 2^14:12 |
| 3 | 4499 | 9843 / 153.8 | 3816 | 2^12:3539 2^13:949 2^14:11 |
| 5 | 7199 | 9843 / 153.8 | 3971 | 2^12:4433 2^13:2741 2^14:25 |
| 6 | 1799 | 9843 / 153.8 | 4127 | 2^12:886 2^13:904 2^14:9 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.870 | 0 | 0 | 0 |
| 1 | 5999 | 0.326 | 0 | 0 | 0 |
| 2 | 8999 | 5.994 | 0 | 0 | 0 |
| 3 | 3375 | 4.753 | 0 | 0 | 0 |
| 4 | 11942 | 5.998 | 11943 | 2289 | 2058 |
| 5 | 6300 | 6.636 | 0 | 0 | 0 |
| 6 | 900 | 12.077 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 26567 / 0.415 (min 11243, mean 12969) | 0 above the Budget; 2^14:17730 2^15:270 |
| Task 1 entry | 5999 | 11275 / 0.176 (min 3799, mean 3961) | 0 above the Budget; 2^12:5964 2^13:3 2^14:32 |
| Task 2 entry | 8999 | 352470 / 5.507 (min 338705, mean 341240) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 208101 / 3.252 (min 191301, mean 197165) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11942 | 14637 / 0.229 (min 3943, mean 4060) | 0 above the Budget; 2^12:10312 2^13:1539 2^14:91 |
| Task 5 entry | 6300 | 41477 / 0.648 (min 23137, mean 29422) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 39837 / 0.622 (min 27684, mean 30691) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11944 / 0.187 | |
| Task 0 on Resource 1 | 18000 | 11726 / 0.183 | |
| Task 2 on Resource 0 | 8999 | 330019 / 5.157 | |
| Task 2 on Resource 1 | 17998 | 7943 / 0.124 | |
| Task 5 on Resource 2 | 12600 | 28071 / 0.439 | |
| Task 6 on Resource 2 | 900 | 10305 / 0.161 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58440 | 3307 / 51.67 | 3063 |
| timer | 51205 | 5030 / 78.59 | 3195 |
| intake | 11943 | 2429 / 37.95 | 2182 |
| lock | 77397 | 510 / 7.97 | 507 |
| unlock | 76497 | 1801 / 28.14 | 1590 |
| job_end | 55515 | 2096 / 32.75 | 1786 |
| now | 3492435 | 286 / 4.47 | 286 |
| raise | 6000 | 1967 / 30.73 | 1906 |
| dma | 8999 | 905 / 14.14 | 638 |
| epilogue | 58440 | 1327 / 20.73 | 683 |
| restart | 900 | 5030 / 78.59 | 5015 |
| enforce | 2925 | 5030 / 78.59 | 4000 |
| view | 72376 | 309 / 4.83 | 277 |

Entries that interrupted an executing Job: Task 0: 2755, Task 1: 67, Task 2: 29906, Task 3: 5614, Task 4: 191, Task 5: 1664, Task 6: 1226

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 4 (timer, intake), 11178 cycles; Task 1: 2 (timer, intake), 5436 cycles; Task 2: 6 (dispatch, timer, intake), 18108 cycles; Task 3: 4 (dispatch, timer, intake), 11490 cycles; Task 4: 3 (dispatch, timer), 9321 cycles; Task 5: 4 (dispatch, timer, intake), 11486 cycles; Task 6: 3 (dispatch, timer, intake), 8579 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3882 cycles
- Task 0 at 179940.000 ms, 3371 cycles
- Task 2 at 179945.000 ms, 3383 cycles
- Task 0 at 179950.000 ms, 4762 cycles
- Task 5 at 179950.000 ms, 4762 cycles
- Task 0 at 179960.000 ms, 3643 cycles
- Task 3 at 179960.000 ms, 3643 cycles
- Task 2 at 179965.000 ms, 3710 cycles
- Task 0 at 179970.000 ms, 3898 cycles
- Task 5 at 179975.000 ms, 3387 cycles
- Task 0 at 179980.000 ms, 3371 cycles
- Task 0 at 179990.000 ms, 3315 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3748705 of them, the longest 20969 cycles (327.6 µs), closed by a timer entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3563692 |
| 1024 to 2047 (16.0 to 32.0 µs) | 65520 |
| 2048 to 4095 (32.0 to 64.0 µs) | 34234 |
| 4096 to 8191 (64.0 to 128.0 µs) | 64604 |
| 8192 to 16383 (128.0 to 256.0 µs) | 20418 |
| 16384 to 32767 (256.0 to 512.0 µs) | 237 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58173 | 20628 / 322.3 |
| timer | 19266 | 20969 / 327.6 |
| job_end | 3638216 | 2363 / 36.9 |
| epilogue | 33050 | 13929 / 217.6 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | unlock, exception 36 pending | 0 | 2220 | 2220 / 34.7 | 0 / 0.0 |
| 2 | dispatch, started a Job, exception 24 pending | 2478 | 6176 | 3698 / 57.8 | 258 / 4.0 |
| 3 | timer, exception 22 pending | 6455 | 10118 | 3663 / 57.2 | 279 / 4.4 |
| 4 | intake, exception 24 pending | 10414 | 13172 | 2758 / 43.1 | 296 / 4.6 |
| 5 | timer, exception 24 pending | 13468 | 17050 | 3582 / 56.0 | 296 / 4.6 |
| 6 | timer | 17346 | 20969 | 3623 / 56.6 | 296 / 4.6 |

Rust halves 19544 cycles (305.4 µs), between them 1425 cycles (22.3 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3838430 of them, the longest 7190 cycles (112.3 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows; it ended with: epilogue.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3902 / 61.0 |
| timer | 6044 / 94.4 |
| job_end | 2363 / 36.9 |
| epilogue | 7190 / 112.3 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 337624 | 18027 | 0.400 |
| 1 | 28090 | 6000 | 0.170 |
| 2 | 4853520 | 20998 | 5.380 |
| 3 | 1553568 | 6020 | 4.620 |
| 4 | 56831 | 12036 | 0.170 |
| 5 | 366383 | 7435 | 1.020 |
| 6 | 125661 | 1892 | 0.970 |
| none | 13072307 | 44505 | 15002.550 |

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
loop:part0:sensor:hold=275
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
  detail=58748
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
  detail=288933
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
  detail=58600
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
  detail=288949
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
  detail=58732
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
  detail=58600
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
  detail=288949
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
  detail=58748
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
  detail=58584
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
  detail=290635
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
  detail=59698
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
  detail=289491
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
  detail=58608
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
     Finished in 8.79s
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
