# HIL coverage run (task 19.2, R34.4) over the release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:570227201212157b5ef843d45f6aeda55e4e347548430fccdd5931882bba52df

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 193 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 238142 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (4 below 4 ticks, 8 below 8, 13 below 16); 1907 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7797 cycles (121.8 µs) against J_rel 12500 cycles |
| Kernel events | pass | 14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.035 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 13 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18424 cycles (287.9 µs) over 6988854 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6818 cycles (106.5 µs) over 7066104 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 10000 stimulus pulses answered (target counted 10000; 10687 rises and 10001 response edges in the capture); latency 100 to 12650 µs, median 2340 µs, 0 later than 15 ms; Δ_stamp observed 4032 cycles (63.0 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 73.0 % of the run, the Kernel 56.4 % over 3378662 entries; runs per Task [18157, 6001, 31920, 5081, 10031, 7201, 1804] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 21616 cycles (0.338 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18157 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 670 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1792 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 168 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 7797 / 121.8 | 3894 | 2^12:13398 2^13:4601 |
| 2 | 8991 | 7797 / 121.8 | 3817 | 2^12:7697 2^13:1294 |
| 3 | 4499 | 7797 / 121.8 | 3958 | 2^12:3534 2^13:965 |
| 5 | 7199 | 7797 / 121.8 | 3977 | 2^12:4211 2^13:2988 |
| 6 | 1799 | 7797 / 121.8 | 4268 | 2^12:615 2^13:1184 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.211 | 0 | 0 | 0 |
| 1 | 5999 | 0.573 | 0 | 0 | 0 |
| 2 | 8992 | 54.668 | 0 | 0 | 0 |
| 3 | 4500 | 7.009 | 0 | 0 | 0 |
| 4 | 10000 | 12.659 | 10000 | 2288 | 2057 |
| 5 | 7200 | 11.576 | 0 | 0 | 0 |
| 6 | 1800 | 57.153 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 21616 / 0.338 (min 11164, mean 12644) | 0 above the Budget; 2^14:17612 2^15:388 |
| Task 1 entry | 5999 | 8134 / 0.127 (min 3766, mean 3883) | 0 above the Budget; 2^12:5970 2^13:29 |
| Task 2 entry | 8992 | 2934940 / 45.858 (min 786353, mean 792598) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 203543 / 3.180 (min 180497, mean 196857) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 10000 | 15410 / 0.241 (min 3872, mean 4055) | 0 above the Budget; 2^12:6862 2^13:3122 2^14:16 |
| Task 5 entry | 7200 | 11912 / 0.186 (min 7568, mean 7772) | 0 above the Budget; 2^13:7168 2^14:32 |
| Task 6 entry | 1800 | 21583 / 0.337 (min 9102, mean 9193) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 8305 / 0.130 | |
| Task 0 on Resource 1 | 18000 | 4645 / 0.073 | |
| Task 2 on Resource 0 | 8992 | 774901 / 12.108 | |
| Task 2 on Resource 1 | 17984 | 4636 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 4810 / 0.075 | |
| Task 6 on Resource 2 | 1800 | 4603 / 0.072 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56491 | 3288 / 51.38 | 3062 |
| timer | 39090 | 4561 / 71.27 | 3136 |
| intake | 10000 | 2415 / 37.73 | 2190 |
| lock | 71976 | 512 / 8.00 | 489 |
| unlock | 71976 | 1847 / 28.86 | 1585 |
| job_end | 56491 | 2162 / 33.78 | 1831 |
| now | 6752273 | 290 / 4.53 | 290 |
| raise | 6000 | 2012 / 31.44 | 1911 |
| dma | 1808 | 893 / 13.95 | 560 |
| epilogue | 56491 | 1330 / 20.78 | 805 |
| enforce | 8 | 3129 / 48.89 | 3088 |
| view | 80030 | 309 / 4.83 | 274 |

Entries that interrupted an executing Job: Task 0: 1839, Task 1: 29, Task 2: 49585, Task 3: 2236, Task 4: 56, Task 5: 32, Task 6: 6

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 5764 cycles; Task 1: 1 (timer), 3074 cycles; Task 2: 32 (dispatch, timer, intake), 97628 cycles; Task 3: 3 (dispatch, timer, intake), 8448 cycles; Task 4: 3 (dispatch, timer), 10744 cycles; Task 5: 1 (timer), 3082 cycles; Task 6: 4 (dispatch, timer), 13232 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3525 cycles
- Task 2 at 179940.000 ms, 3525 cycles
- Task 0 at 179950.000 ms, 4391 cycles
- Task 5 at 179950.000 ms, 4391 cycles
- Task 0 at 179960.000 ms, 3781 cycles
- Task 2 at 179960.000 ms, 3781 cycles
- Task 3 at 179960.000 ms, 3781 cycles
- Task 0 at 179970.000 ms, 3731 cycles
- Task 5 at 179975.000 ms, 3811 cycles
- Task 0 at 179980.000 ms, 3525 cycles
- Task 2 at 179980.000 ms, 3525 cycles
- Task 0 at 179990.000 ms, 4087 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 6988854 of them, the longest 18424 cycles (287.9 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 6808098 |
| 1024 to 2047 (16.0 to 32.0 µs) | 57593 |
| 2048 to 4095 (32.0 to 64.0 µs) | 42717 |
| 4096 to 8191 (64.0 to 128.0 µs) | 58130 |
| 8192 to 16383 (128.0 to 256.0 µs) | 22315 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56219 | 18424 / 287.9 |
| timer | 33529 | 13282 / 207.5 |
| job_end | 6876668 | 5590 / 87.3 |
| epilogue | 22438 | 4366 / 68.2 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 24 pending | 0 | 2462 | 2462 / 38.5 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2652 | 3409 | 757 / 11.8 | 190 / 3.0 |
| 3 | timer, exception 38 pending | 3689 | 7182 | 3493 / 54.6 | 280 / 4.4 |
| 4 | dispatch, started a Job, exception 22 pending | 7471 | 11013 | 3542 / 55.3 | 289 / 4.5 |
| 5 | intake, exception 40 pending | 11291 | 14307 | 3016 / 47.1 | 278 / 4.3 |
| 6 | dispatch, started a Job | 14602 | 18424 | 3822 / 59.7 | 295 / 4.6 |

Rust halves 17092 cycles (267.1 µs), between them 1332 cycles (20.8 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7066104 of them, the longest 6818 cycles (106.5 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3869 / 60.5 |
| timer | 6818 / 106.5 |
| job_end | 2343 / 36.6 |
| epilogue | 4622 / 72.2 |

## The Kernel's events

14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.035 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 13 | 41040.035 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 332021 | 18157 | 0.330 |
| 1 | 28805 | 6001 | 0.120 |
| 2 | 11252390 | 31920 | 12.310 |
| 3 | 1380690 | 5081 | 3.150 |
| 4 | 48699 | 10031 | 0.170 |
| 5 | 75990 | 7201 | 0.180 |
| 6 | 22899 | 1804 | 0.310 |
| none | 4857556 | 32949 | 7.160 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_timing_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/coverage/nrf52840_timing_short/thumbv7em-none-eabihf/release/p1-demo

## Target console

```

RSK-SAFE-STATE
control=18000
sensor=8992
log=4500
pulse=10000
echo=5999
blocked_releases=8995
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=670
loop:part0:sensor:late=1792
loop:part1:spin_ms:spin=0
loop:part1:log:busy=168
loop:part2:filter:hold=0
loop:part2:spin_ms:spin=0
dma_end=1799
dma_after_stop=0
spim0_enable=7
spim0_shorts=131072
spim0_rxd_maxcnt=64
spim0_txd_maxcnt=64
spim0_events_end=1
spim0_events_stopped=0
first_memmanage_cfsr=0
first_memmanage_mmfar=0
events=32
overload_miss_at_ms=164040
overload_held_release_at_ms=164040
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
expected_sensor=8992
expected_late_jobs=8
late_events_seen=28
overload_misses=1
RSK-OK
Firmware exited successfully
     Finished in 8.80s
```

## Branch coverage of the measurement inputs (R34.4)

branch coverage of the measurement inputs against the 50 % threshold (R34.4): part0.control 100 % (4 of 4 branch outcomes), part0.echo 100 % (0 of 0 branch outcomes), part0.sensor 81 % (13 of 16 branch outcomes), part1.log 92 % (13 of 14 branch outcomes), part1.pulse 100 % (6 of 6 branch outcomes), part2.filter 50 % (7 of 14 branch outcomes), part2.sampler 50 % (8 of 16 branch outcomes); 0 below

| Item | Functions | Branch outcomes | Covered | Percent | Verdict |
|---|---|---|---|---|---|
| `part0.control` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:state` | 6 | 4 | 4 | 100 % | pass |
| `part0.control#cs:in_cs` | 6 | 4 | 4 | 100 % | pass |
| `part0.echo` | 4 | 0 | 0 | 100 % | pass |
| `part0.sensor` | 9 | 16 | 13 | 81 % | pass |
| `part0.sensor#cs:state` | 9 | 16 | 13 | 81 % | pass |
| `part0.sensor#cs:in_cs` | 9 | 16 | 13 | 81 % | pass |
| `part1.log` | 7 | 14 | 13 | 92 % | pass |
| `part1.pulse` | 6 | 6 | 6 | 100 % | pass |
| `part2.filter` | 16 | 14 | 7 | 50 % | pass |
| `part2.filter#cs:stats` | 16 | 14 | 7 | 50 % | pass |
| `part2.sampler` | 16 | 16 | 8 | 50 % | pass |
| `part2.sampler#cs:stats` | 16 | 16 | 8 | 50 % | pass |

| Function | Branch outcomes | Covered | Uncovered (line:col outcome) |
|---|---|---|---|
| `p1_demo_part2::traffic_step` | 10 | 5 | 186:12 false, 192:8 true, 196:12 true, 196:12 false, 219:20 false |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 2 | 1 | 210:16 false |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::traffic_step::{closure}` | 0 | 0 |  |
| `p1_demo_part2::Stats::record` | 2 | 1 | 423:12 false |
| `p1_demo_part2::filter` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::filter::{closure}` | 0 | 0 |  |
| `p1_demo_part2::lowpass` | 0 | 0 |  |
| `p1_demo_part2::sampler` | 2 | 1 | 728:8 false |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::sampler::{closure}` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::filter` | 0 | 0 |  |
| `p1_demo_part2::rsk_jobs::sampler` | 0 | 0 |  |
| `p1_demo_part2::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part2::validate_req` | 0 | 0 |  |
| `p1_demo_part2::Stats::new` | 0 | 0 |  |
| `p1_demo_part1::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::acknowledge` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::start` | 0 | 0 |  |
| `p1_demo_part1::pulse_source::respond` | 6 | 6 |  |
| `p1_demo_part1::log` | 6 | 5 | 444:72 false |
| `p1_demo_part1::log::{closure}` | 2 | 2 |  |
| `p1_demo_part1::log::{closure}` | 0 | 0 |  |
| `p1_demo_part1::pulse` | 0 | 0 |  |
| `p1_demo_part1::pulse::{closure}` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::log` | 0 | 0 |  |
| `p1_demo_part1::rsk_jobs::pulse` | 0 | 0 |  |
| `p1_demo_part0::rsk_target::ms` | 0 | 0 |  |
| `p1_demo_part0::echo` | 0 | 0 |  |
| `p1_demo_part0::echo::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor` | 8 | 6 | 442:38 false, 447:77 false |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 0 | 0 |  |
| `p1_demo_part0::sensor::{closure}` | 2 | 2 |  |
| `p1_demo_part0::sensor::{closure}` | 4 | 3 | 409:80 false |
| `p1_demo_part0::sensor::{closure}::{closure}` | 2 | 2 |  |
| `p1_demo_part0::control` | 4 | 4 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::control::{closure}` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::echo` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::sensor` | 0 | 0 |  |
| `p1_demo_part0::rsk_jobs::control` | 0 | 0 |  |
| `p1_demo_part0::validate_rep` | 0 | 0 |  |
