# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:3411aecd9a263a0286ff1c01356d0f1ccfe3aada277339dd7885f2213b060a46

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.5 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 237784 compares left to the hardware, the closest 2 ticks ahead of the counter captured after the write (2 below 4 ticks, 5 below 8, 12 below 16); 2224 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 8358 cycles (130.6 µs) against J_rel 12500 cycles |
| Kernel events | pass | 14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.012 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 13 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 1 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 1 actions recorded (1 held, 1 of them deferrals: vectors 0x28) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 18671 cycles (291.7 µs) over 7549946 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6755 cycles (105.5 µs) over 7628956 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10550 rises and 10000 response edges in the capture); latency 100 to 12310 µs, median 2460 µs, 0 later than 15 ms; Δ_stamp observed 6564 cycles (102.6 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.3 % over 2483871 entries; runs per Task [18128, 6001, 31754, 5007, 10128, 7276, 1822] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 22150 cycles (0.346 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 21120 cycles (0.330 ms at 100000 samples/s; 18128 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 726 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1967 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 182 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 8358 / 130.6 | 3893 | 2^12:13402 2^13:4596 2^14:1 |
| 2 | 8991 | 8358 / 130.6 | 3815 | 2^12:7590 2^13:1400 2^14:1 |
| 3 | 4499 | 8358 / 130.6 | 3958 | 2^12:3486 2^13:1012 2^14:1 |
| 5 | 7199 | 8358 / 130.6 | 3970 | 2^12:4537 2^13:2661 2^14:1 |
| 6 | 1799 | 8358 / 130.6 | 4272 | 2^12:606 2^13:1192 2^14:1 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.140 | 0 | 0 | 0 |
| 1 | 5999 | 0.567 | 0 | 0 | 0 |
| 2 | 8992 | 54.637 | 0 | 0 | 0 |
| 3 | 4500 | 7.042 | 0 | 0 | 0 |
| 4 | 9999 | 12.340 | 10000 | 2261 | 2043 |
| 5 | 7200 | 11.554 | 0 | 0 | 0 |
| 6 | 1800 | 57.042 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 22150 / 0.346 (min 10966, mean 12505) | 0 above the Budget; 2^14:17532 2^15:468 |
| Task 1 entry | 5999 | 7707 / 0.120 (min 3677, mean 3779) | 0 above the Budget; 2^12:5996 2^13:3 |
| Task 2 entry | 8992 | 2945538 / 46.024 (min 786160, mean 792295) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 201252 / 3.145 (min 180616, mean 196494) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 15406 / 0.241 (min 3702, mean 4025) | 0 above the Budget; 2^12:9709 2^13:160 2^14:130 |
| Task 5 entry | 7200 | 13227 / 0.207 (min 7362, mean 7615) | 0 above the Budget; 2^13:7083 2^14:117 |
| Task 6 entry | 1800 | 21233 / 0.332 (min 8694, mean 8909) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 7842 / 0.123 | |
| Task 0 on Resource 1 | 18000 | 4368 / 0.068 | |
| Task 2 on Resource 0 | 8992 | 774532 / 12.102 | |
| Task 2 on Resource 1 | 17984 | 4595 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 6350 / 0.099 | |
| Task 6 on Resource 2 | 1800 | 6275 / 0.098 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56491 | 3254 / 50.84 | 3051 |
| timer | 39051 | 4565 / 71.33 | 3093 |
| intake | 10000 | 2437 / 38.08 | 2212 |
| lock | 71976 | 505 / 7.89 | 483 |
| unlock | 71976 | 1843 / 28.80 | 1550 |
| job_end | 56490 | 2126 / 33.22 | 1787 |
| now | 7315165 | 298 / 4.66 | 296 |
| raise | 6000 | 2013 / 31.45 | 1882 |
| dma | 1808 | 792 / 12.38 | 565 |
| epilogue | 56490 | 1349 / 21.08 | 817 |
| enforce | 8 | 3201 / 50.02 | 3047 |
| view | 79990 | 335 / 5.23 | 298 |

Entries that interrupted an executing Job: Task 0: 2388, Task 1: 3, Task 2: 49182, Task 3: 2116, Task 4: 436, Task 5: 194, Task 6: 73

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 3 (timer, intake), 8175 cycles; Task 1: 1 (timer), 2947 cycles; Task 2: 30 (dispatch, timer, intake), 90774 cycles; Task 3: 1 (timer), 2943 cycles; Task 4: 3 (dispatch, timer), 9701 cycles; Task 5: 2 (dispatch, intake), 5438 cycles; Task 6: 4 (dispatch, timer), 13112 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3482 cycles
- Task 2 at 179940.000 ms, 3482 cycles
- Task 0 at 179950.000 ms, 3710 cycles
- Task 5 at 179950.000 ms, 3710 cycles
- Task 0 at 179960.000 ms, 3742 cycles
- Task 2 at 179960.000 ms, 3742 cycles
- Task 3 at 179960.000 ms, 3742 cycles
- Task 0 at 179970.000 ms, 4202 cycles
- Task 5 at 179975.000 ms, 4054 cycles
- Task 0 at 179980.000 ms, 3482 cycles
- Task 2 at 179980.000 ms, 3482 cycles
- Task 0 at 179990.000 ms, 3538 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 7549946 of them, the longest 18671 cycles (291.7 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 7370336 |
| 1024 to 2047 (16.0 to 32.0 µs) | 60178 |
| 2048 to 4095 (32.0 to 64.0 µs) | 40463 |
| 4096 to 8191 (64.0 to 128.0 µs) | 57732 |
| 8192 to 16383 (128.0 to 256.0 µs) | 21212 |
| 16384 to 32767 (256.0 to 512.0 µs) | 25 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56016 | 18671 / 291.7 |
| timer | 33810 | 14434 / 225.5 |
| job_end | 7438459 | 5552 / 86.8 |
| epilogue | 21661 | 4335 / 67.7 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 40 pending | 0 | 2616 | 2616 / 40.9 | 0 / 0.0 |
| 2 | epilogue, exception 40 pending | 2821 | 4412 | 1591 / 24.9 | 205 / 3.2 |
| 3 | dispatch, started a Job, exception 24 pending | 4745 | 8506 | 3761 / 58.8 | 333 / 5.2 |
| 4 | timer, exception 36 pending | 8833 | 14645 | 5812 / 90.8 | 327 / 5.1 |
| 5 | dispatch, started a Job | 14944 | 18671 | 3727 / 58.2 | 299 / 4.7 |

Rust halves 17507 cycles (273.5 µs), between them 1164 cycles (18.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7628956 of them, the longest 6755 cycles (105.5 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3826 / 59.8 |
| timer | 6755 / 105.5 |
| job_end | 2342 / 36.6 |
| epilogue | 4614 / 72.1 |

## The Kernel's events

14 events mirrored (14 held, 0 of them the post-detach reboot's): overrun of Task 2: 2, deadline_miss of Task 0: 1, deadline_miss of Task 2: 4, release_overlap of Task 2: 4, mit_violation of Task 2: 2, debugger of Task none: 1; the trace froze at event 13 (deadline_miss of Task 0 at 41040.012 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 13 | 41040.012 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 327480 | 18128 | 0.330 |
| 1 | 27747 | 6001 | 0.110 |
| 2 | 11245294 | 31754 | 12.280 |
| 3 | 1377275 | 5007 | 3.130 |
| 4 | 48569 | 10128 | 0.170 |
| 5 | 74383 | 7276 | 0.180 |
| 6 | 22104 | 1822 | 0.290 |
| none | 4874235 | 32984 | 7.180 |

## Commands

    probe-rs download --chip nRF52840_xxAA --probe 1366:1061:001050279833 --disable-progressbars /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/no-jump-tables/thumbv7em-none-eabihf/release/hil-stimulus
    probe-rs reset --chip nRF52840_xxAA --probe 1366:1061:001050279833
    sigrok-cli -d fx2lafw -c samplerate=100000 --time 272000 -O binary -o /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/run/capture.bin
    probe-rs run --chip nRF52840_xxAA --probe 1366:1060:001050217737 --disable-progressbars --catch-hardfault /Users/mars2292/repos/Kiro-experimentation/IronOxide/target/xtask-hil/release-timing/nrf52840_timing_short/thumbv7em-none-eabihf/release/p1-demo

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
loop:part0:sensor:hold=726
loop:part0:sensor:late=1967
loop:part1:spin_ms:spin=0
loop:part1:log:busy=182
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
     Finished in 8.42s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json, with docs/hil/kernel_timing_nrf52840_response.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3681923 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
