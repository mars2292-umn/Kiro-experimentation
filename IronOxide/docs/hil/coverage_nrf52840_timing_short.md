# HIL coverage run (task 19.2, R34.4) over the release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:c7cbcd2057daa3204c5985432ee775595967f4551c4501111e7bb38c27bef0f1

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 238262 compares left to the hardware, the closest 4 ticks ahead of the counter captured after the write (0 below 4 ticks, 2 below 8, 4 below 16); 1785 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8000 cycles (125.0 µs) against J_rel 12500 cycles |
| Kernel events | pass | 14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.022 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 13 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18287 cycles (285.7 µs) over 6939099 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6761 cycles (105.6 µs) over 7014476 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10657 rises and 10000 response edges in the capture); latency 110 to 12650 µs, median 2350 µs, 0 later than 15 ms; Δ_stamp observed 4968 cycles (77.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 73.0 % of the run, the Kernel 56.7 % over 3327386 entries; runs per Task [18159, 6001, 32011, 5460, 9999, 7254, 1806] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 20688 cycles (0.323 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 20480 cycles (0.320 ms at 100000 samples/s; 18159 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 665 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1790 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 166 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 8000 / 125.0 | 3716 | 2^12:15518 2^13:2481 |
| 2 | 8991 | 8000 / 125.0 | 3662 | 2^12:8075 2^13:916 |
| 3 | 4499 | 8000 / 125.0 | 3805 | 2^12:3588 2^13:911 |
| 5 | 7199 | 5672 / 88.6 | 3765 | 2^12:5578 2^13:1621 |
| 6 | 1799 | 5672 / 88.6 | 4112 | 2^12:896 2^13:903 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.193 | 0 | 0 | 0 |
| 1 | 5999 | 0.572 | 0 | 0 | 0 |
| 2 | 8992 | 54.738 | 0 | 0 | 0 |
| 3 | 4500 | 7.157 | 0 | 0 | 0 |
| 4 | 9999 | 12.660 | 10000 | 2297 | 2073 |
| 5 | 7200 | 11.591 | 0 | 0 | 0 |
| 6 | 1800 | 57.230 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 20688 / 0.323 (min 11181, mean 12676) | 0 above the Budget; 2^14:17648 2^15:352 |
| Task 1 entry | 5999 | 7863 / 0.123 (min 3799, mean 3911) | 0 above the Budget; 2^12:5995 2^13:4 |
| Task 2 entry | 8992 | 2942673 / 45.979 (min 786566, mean 792742) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 206543 / 3.227 (min 179949, mean 196132) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 7896 / 0.123 (min 3905, mean 4096) | 0 above the Budget; 2^12:3473 2^13:6526 |
| Task 5 entry | 7200 | 13600 / 0.212 (min 7597, mean 7836) | 0 above the Budget; 2^13:7139 2^14:61 |
| Task 6 entry | 1800 | 26441 / 0.413 (min 9134, mean 9234) | 0 above the Budget; 2^14:1796 2^15:4 |
| Task 0 on Resource 0 | 18000 | 8274 / 0.129 | |
| Task 0 on Resource 1 | 18000 | 4561 / 0.071 | |
| Task 2 on Resource 0 | 8992 | 774661 / 12.104 | |
| Task 2 on Resource 1 | 17984 | 4497 / 0.070 | |
| Task 5 on Resource 2 | 7200 | 6513 / 0.102 | |
| Task 6 on Resource 2 | 1800 | 8020 / 0.125 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56490 | 3295 / 51.48 | 3064 |
| timer | 39090 | 4516 / 70.56 | 3007 |
| intake | 10000 | 2473 / 38.64 | 2244 |
| lock | 71976 | 512 / 8.00 | 490 |
| unlock | 71976 | 1834 / 28.66 | 1577 |
| job_end | 56490 | 2184 / 34.12 | 1822 |
| now | 6700647 | 297 / 4.64 | 294 |
| raise | 6000 | 2047 / 31.98 | 1911 |
| dma | 1808 | 905 / 14.14 | 558 |
| epilogue | 56490 | 1338 / 20.91 | 816 |
| enforce | 8 | 3004 / 46.94 | 2946 |
| view | 80533 | 323 / 5.05 | 286 |

Entries that interrupted an executing Job: Task 0: 1861, Task 1: 4, Task 2: 49683, Task 3: 2643, Task 4: 5, Task 5: 115, Task 6: 12

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 1 (timer), 4181 cycles; Task 1: 1 (timer), 2961 cycles; Task 2: 32 (dispatch, timer, intake), 96909 cycles; Task 3: 3 (dispatch, timer, intake), 8261 cycles; Task 4: 1 (timer), 2793 cycles; Task 5: 2 (dispatch, intake), 5661 cycles; Task 6: 2 (dispatch, intake), 5509 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3386 cycles
- Task 2 at 179940.000 ms, 3386 cycles
- Task 0 at 179950.000 ms, 3868 cycles
- Task 5 at 179950.000 ms, 3868 cycles
- Task 0 at 179960.000 ms, 3714 cycles
- Task 2 at 179960.000 ms, 3714 cycles
- Task 3 at 179960.000 ms, 3714 cycles
- Task 0 at 179970.000 ms, 3744 cycles
- Task 5 at 179975.000 ms, 3580 cycles
- Task 0 at 179980.000 ms, 3462 cycles
- Task 2 at 179980.000 ms, 3462 cycles
- Task 0 at 179990.000 ms, 3468 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 6939099 of them, the longest 18287 cycles (285.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 6758210 |
| 1024 to 2047 (16.0 to 32.0 µs) | 58728 |
| 2048 to 4095 (32.0 to 64.0 µs) | 45149 |
| 4096 to 8191 (64.0 to 128.0 µs) | 55603 |
| 8192 to 16383 (128.0 to 256.0 µs) | 21375 |
| 16384 to 32767 (256.0 to 512.0 µs) | 34 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56179 | 18287 / 285.7 |
| timer | 33817 | 13202 / 206.3 |
| job_end | 6826651 | 4473 / 69.9 |
| epilogue | 22452 | 4339 / 67.8 |

The longest one's 6 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 24 pending | 0 | 2428 | 2428 / 37.9 | 0 / 0.0 |
| 2 | epilogue, exception 24 pending | 2627 | 3356 | 729 / 11.4 | 199 / 3.1 |
| 3 | timer, exception 39 pending | 3683 | 7048 | 3365 / 52.6 | 327 / 5.1 |
| 4 | dispatch, started a Job, exception 22 pending | 7341 | 10882 | 3541 / 55.3 | 293 / 4.6 |
| 5 | intake, exception 40 pending | 11211 | 14244 | 3033 / 47.4 | 329 / 5.1 |
| 6 | dispatch, started a Job | 14545 | 18287 | 3742 / 58.5 | 301 / 4.7 |

Rust halves 16838 cycles (263.1 µs), between them 1449 cycles (22.6 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7014476 of them, the longest 6761 cycles (105.6 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3875 / 60.5 |
| timer | 6761 / 105.6 |
| job_end | 2377 / 37.1 |
| epilogue | 4653 / 72.7 |

## The Kernel's events

14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.022 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 13 | 41040.022 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 332360 | 18159 | 0.320 |
| 1 | 29021 | 6001 | 0.110 |
| 2 | 11252797 | 32011 | 12.320 |
| 3 | 1377327 | 5460 | 3.160 |
| 4 | 48797 | 9999 | 0.110 |
| 5 | 76681 | 7254 | 0.190 |
| 6 | 22959 | 1806 | 0.340 |
| none | 4856350 | 32443 | 7.150 |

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
pulse=9999
echo=5999
blocked_releases=8995
filter=7200
filter_state_bits=1120403452
sampler=1800
dma_ok=1800
loop:part0:spin_ms:spin=0
loop:part0:sensor:hold=665
loop:part0:sensor:late=1790
loop:part1:spin_ms:spin=0
loop:part1:log:busy=166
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
late_events_seen=30
overload_misses=0
RSK-OK
Firmware exited successfully
     Finished in 8.61s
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
