# HIL coverage run (task 19.2, R34.4) over the stress run: Overrun and interrupt-storm fault injection (task 7.5, R18.8, R19.3)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:70c0608d627d31415b29b3e1333a8dfde3ee7a5e4fe5194827dc8a59884eba54

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.8 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 0 of 0 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x0, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 1 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 2 below the bound with the justification recorded, 0 below without one, 5 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 206 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 254398 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (92 below 4 ticks, 128 below 8, 145 below 16); 5395 pended by software, the instant reached |
| release timing (R9.10) | pass | 40495 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 11304 cycles (176.6 µs) against J_rel 12500 cycles |
| WCRT of the protected Partition (R18.8) | pass | part0.control: 18000 Jobs, response at most 0.868 ms (55544 cycles) against WCRT 8.717 ms (557900 cycles); part0.echo: 5999 Jobs, response at most 0.326 ms (20888 cycles) against WCRT 9.128 ms (584200 cycles); part0.sensor: 8999 Jobs, response at most 5.985 ms (383024 cycles) against WCRT 9.281 ms (594000 cycles) |
| interrupt storm (R19.3) | pass | Task 4's source stormed for 180 s: 11943 intakes against at most 12001 MIT windows of 15 ms (99.5 % of the windows); intake handler at most 2327 cycles (36.4 µs), mean 2080 cycles: the measured Δ_irq (bound 2600 cycles, R13.4); processor time 0.2156 % of the run |
| Kernel events | pass | 6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 2700 actions recorded (32 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 25233 cycles (394.3 µs) over 3749074 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 7533 cycles (117.7 µs) over 3839042 holds, closed by a epilogue entry; against the record's L_kernel 11000 cycles |
| responses under the storm | pass | 11942 response edges inside the run (target counted 11942) against 12001 MIT windows; 0 stimulus rises on the mirror |
| dispatch timeline | pass | Tasks executing 35.6 % of the run, the Kernel 41.9 % over 1841568 entries; runs per Task [18038, 6002, 20997, 6023, 12019, 7424, 1883] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22756 cycles (0.356 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21760 cycles (0.340 ms at 100000 samples/s; 18038 runs for 18000 Jobs) |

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
| 0 | 17999 | 9630 / 150.5 | 3862 | 2^12:11278 2^13:6684 2^14:37 |
| 2 | 8999 | 11304 / 176.6 | 3582 | 2^12:8308 2^13:500 2^14:191 |
| 3 | 4499 | 9364 / 146.3 | 3745 | 2^12:3553 2^13:941 2^14:5 |
| 5 | 7199 | 9078 / 141.8 | 3910 | 2^12:4403 2^13:2741 2^14:55 |
| 6 | 1799 | 8312 / 129.9 | 4061 | 2^12:889 2^13:908 2^14:2 |

Releases recorded: 40495; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 0.868 | 0 | 0 | 0 |
| 1 | 5999 | 0.326 | 0 | 0 | 0 |
| 2 | 8999 | 5.985 | 0 | 0 | 0 |
| 3 | 3375 | 4.571 | 0 | 0 | 0 |
| 4 | 11942 | 6.007 | 11943 | 2327 | 2080 |
| 5 | 6300 | 6.625 | 0 | 0 | 0 |
| 6 | 900 | 12.061 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 22756 / 0.356 (min 11170, mean 12826) | 0 above the Budget; 2^14:17769 2^15:231 |
| Task 1 entry | 5999 | 11092 / 0.173 (min 3762, mean 3912) | 0 above the Budget; 2^12:5970 2^13:4 2^14:25 |
| Task 2 entry | 8999 | 352585 / 5.509 (min 338683, mean 341270) | 0 above the Budget; 2^15:8999 |
| Task 3 entry | 3375 | 211639 / 3.307 (min 191551, mean 197130) | 0 above the Budget; 2^15:3375 |
| Task 4 entry | 11942 | 15157 / 0.237 (min 3902, mean 4002) | 0 above the Budget; 2^12:11145 2^13:727 2^14:70 |
| Task 5 entry | 6300 | 39211 / 0.613 (min 22947, mean 29342) | 0 above the Budget; 2^15:6300 |
| Task 6 entry | 900 | 39677 / 0.620 (min 20818, mean 30480) | 0 above the Budget; 2^15:900 |
| Task 0 on Resource 0 | 18000 | 11798 / 0.184 | |
| Task 0 on Resource 1 | 18000 | 11752 / 0.184 | |
| Task 2 on Resource 0 | 8999 | 332792 / 5.200 | |
| Task 2 on Resource 1 | 17998 | 7805 / 0.122 | |
| Task 5 on Resource 2 | 12600 | 28073 / 0.439 | |
| Task 6 on Resource 2 | 900 | 10249 / 0.160 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 58440 | 3272 / 51.12 | 3037 |
| timer | 51397 | 5362 / 83.78 | 3144 |
| intake | 11943 | 2460 / 38.44 | 2197 |
| lock | 77397 | 508 / 7.94 | 506 |
| unlock | 76497 | 1831 / 28.61 | 1593 |
| job_end | 55515 | 2102 / 32.84 | 1793 |
| now | 3492855 | 295 / 4.61 | 294 |
| raise | 6000 | 1973 / 30.83 | 1910 |
| dma | 8999 | 905 / 14.14 | 641 |
| epilogue | 58440 | 1315 / 20.55 | 678 |
| restart | 900 | 5362 / 83.78 | 5188 |
| enforce | 2925 | 5362 / 83.78 | 3982 |
| view | 72342 | 312 / 4.88 | 280 |

Entries that interrupted an executing Job: Task 0: 2472, Task 1: 54, Task 2: 30187, Task 3: 5628, Task 4: 157, Task 5: 1638, Task 6: 1194

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8380 cycles; Task 1: 2 (timer, intake), 5318 cycles; Task 2: 6 (dispatch, timer, intake), 17297 cycles; Task 3: 4 (dispatch, timer, intake), 11622 cycles; Task 4: 3 (dispatch, timer), 9637 cycles; Task 5: 3 (dispatch, timer, intake), 8779 cycles; Task 6: 3 (dispatch, timer, intake), 8523 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179930.000 ms, 3814 cycles
- Task 0 at 179940.000 ms, 3320 cycles
- Task 2 at 179945.000 ms, 3320 cycles
- Task 0 at 179950.000 ms, 4394 cycles
- Task 5 at 179950.000 ms, 4394 cycles
- Task 0 at 179960.000 ms, 3580 cycles
- Task 3 at 179960.000 ms, 3580 cycles
- Task 2 at 179965.000 ms, 8192 cycles
- Task 0 at 179970.000 ms, 4390 cycles
- Task 5 at 179975.000 ms, 3316 cycles
- Task 0 at 179980.000 ms, 3316 cycles
- Task 0 at 179990.000 ms, 3236 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 3749074 of them, the longest 25233 cycles (394.3 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 3564224 |
| 1024 to 2047 (16.0 to 32.0 µs) | 67493 |
| 2048 to 4095 (32.0 to 64.0 µs) | 33024 |
| 4096 to 8191 (64.0 to 128.0 µs) | 62911 |
| 8192 to 16383 (128.0 to 256.0 µs) | 21220 |
| 16384 to 32767 (256.0 to 512.0 µs) | 202 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 58223 | 25233 / 394.3 |
| timer | 19222 | 20465 / 319.8 |
| job_end | 3638810 | 5599 / 87.5 |
| epilogue | 32819 | 15801 / 246.9 |

The longest one's 8 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | now, exception 24 pending | 0 | 616 | 616 / 9.6 | 0 / 0.0 |
| 2 | timer, exception 24 pending | 874 | 4393 | 3519 / 55.0 | 258 / 4.0 |
| 3 | timer, enforced an Overrun, an unwind follows, exception 56 pending | 4689 | 9270 | 4581 / 71.6 | 296 / 4.6 |
| 4 | epilogue, exception 56 pending | 9500 | 10277 | 777 / 12.1 | 230 / 3.6 |
| 5 | dispatch, started a Job, exception 24 pending | 10557 | 14042 | 3485 / 54.5 | 280 / 4.4 |
| 6 | timer, exception 22 pending | 14321 | 17881 | 3560 / 55.6 | 279 / 4.4 |
| 7 | intake, exception 40 pending | 18177 | 21181 | 3004 / 46.9 | 296 / 4.6 |
| 8 | dispatch, started a Job | 21477 | 25233 | 3756 / 58.7 | 296 / 4.6 |

Rust halves 23298 cycles (364.0 µs), between them 1935 cycles (30.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 3839042 of them, the longest 7533 cycles (117.7 µs), closed by a epilogue entry:

The longest had 2 entries: it began with: timer, restarted a Partition, enforced an Overrun, an unwind follows, exception 22 pending; it ended with: epilogue, exception 22 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3851 / 60.2 |
| timer | 6000 / 93.8 |
| job_end | 2326 / 36.3 |
| epilogue | 7533 / 117.7 |

## The Kernel's events

6753 events mirrored (512 held, 0 of them the post-detach reboot's): overrun of Task 3: 85, overrun of Task 5: 68, overrun of Task 6: 68, operating_end of Task none: 1, resource_released of Task 5: 68, partition_restart of Task none: 68, safe_state of Task none: 1, end_job of Task 3: 85, end_job of Task 6: 68; the trace never froze during the run

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 334902 | 18038 | 0.340 |
| 1 | 28014 | 6002 | 0.160 |
| 2 | 4854018 | 20997 | 5.370 |
| 3 | 1553207 | 6023 | 4.650 |
| 4 | 56501 | 12019 | 0.170 |
| 5 | 366224 | 7424 | 1.020 |
| 6 | 125315 | 1883 | 1.020 |
| none | 13249883 | 44539 | 16419.110 |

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
  detail=58724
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
  at_ms=179325
  detail=289893
  prs_lo=134217728
  prs_hi=0
event=19
  task=3
  at_ms=179325
  detail=6
  prs_lo=0
  prs_hi=0
event=6
  task=5
  at_ms=179375
  detail=58574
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
  detail=288927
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
  detail=58716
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
  detail=58574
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
  detail=289905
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
  detail=59547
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
  detail=58566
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
  detail=290721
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
  detail=58724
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
  detail=288927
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
  detail=58574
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
     Finished in 9.11s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 83 % (5 of 6 branch outcomes), part1.log 90 % (20 of 22 branch outcomes), part1.pulse 100 % (10 of 10 branch outcomes), part2.filter 69 % (18 of 26 branch outcomes), part2.sampler 58 % (14 of 24 branch outcomes); 0 below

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
| `p1_demo_part2::filter::{closure}` | 6 | 6 |  |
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
