# HIL release-timing run (task 7.3, R9.10)

Verdict: **pass**

Operating duration 180 s on the target 1366:1060:001050217737 with the stimulus board 1366:1061:001050279833; analyzer fx2lafw at 100000 Hz; J_rel bound 12500 cycles.

Target binary: sha256:3411aecd9a263a0286ff1c01356d0f1ccfe3aada277339dd7885f2213b060a46

## Steps

| Step | Result | Detail |
|---|---|---|
| stimulus running | pass | flashed in 5.4 s and reset |
| EasyDMA traffic (R17.4) | pass | SPIM0 of part2 chaining 64-byte transfers on both channels at 8 Mbps: a transfer ended before 1799 of 1800 sampler Jobs; transfers still running after the Kernel's stop at a restart: 0; ENABLE 7, SHORTS 0x20000, RXD.MAXCNT 64, TXD.MAXCNT 64, END 1, STOPPED 0 at the end |
| loop iterations (R34.9, R35.4) | pass | 9 Application loops in the export, 7 observed: 0 reached the bound, 0 exceeded, 3 below the bound with the justification recorded, 0 below without one, 4 never completed in this configuration, 2 not observed |
| target run | pass | RSK-OK after 192 s (operating duration 180 s) |
| compare arms (HW-12, ASM-19) | pass | 237670 compares left to the hardware, the closest 1 ticks ahead of the counter captured after the write (2 below 4 ticks, 9 below 8, 13 below 16); 2338 pended by software, the instant reached |
| release timing (R9.10) | pass | 40487 periodic Releases recorded over 5 Tasks; every nominal instant O + k*T: yes; lag max 7251 cycles (113.3 µs) against J_rel 12500 cycles |
| Kernel events | pass | 42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.015 ms); the deliberate overload case: 1 deadline miss(es) of Task 0 (control) after the injected late Job of Task 2 (sensor), whose 12 ms Critical_Section then blocks control for nearly its 10 ms deadline; the trace and the mirror stop at the first, so the events after it are not judged by this step |
| counter wraps | pass | the 32-bit time base wraps every 268 s: 0 wraps in the run; the trace's last tick carries high word 0 (instants ordered across the wrap, R9.5) |
| Kernel trace | pass | 512 entries; no interrupt re-entered without a dispatch; the ring is frozen at event 41 and holds the entries leading to it |
| dispatch deferrals (5.8a) | pass | 0 entry-window occurrence(s) handled (a dispatch vector deferred, or an unwind owed to the stub, 0x1xxxx); 0 actions recorded (0 held, 0 of them deferrals) |
| masked span (entries back to back) | pass | the longest run of Kernel entries with no return to a Job between them: 19085 cycles (298.2 µs) over 7546284 spans, closed by a dispatch entry (not L_kernel since 2026-11-21: each entry is taken at an exception return) |
| hold (L_kernel) | pass | the longest stretch in which a pending Kernel-level interrupt could not be taken, one handler and its unwind: 6861 cycles (107.2 µs) over 7625176 holds, closed by a timer entry; against the record's L_kernel 11000 cycles |
| loopback over the run | pass | 9999 stimulus pulses answered (target counted 9999; 10646 rises and 10000 response edges in the capture); latency 100 to 12470 µs, median 2470 µs, 0 later than 15 ms; Δ_stamp observed 4824 cycles (75.4 µs) against the exported bound 8000 cycles; 0 unanswered inside the run |
| dispatch timeline | pass | Tasks executing 72.9 % of the run, the Kernel 61.3 % over 2483298 entries; runs per Task [18150, 6000, 32003, 5466, 9999, 7265, 1827] |
| agent against the trace (task 19.1) | pass | Task 0: the Budget accounting's largest Job execution 19222 cycles (0.300 ms, cycle-counter read cost 1 cycles) against the trace pin's longest run 18560 cycles (0.290 ms at 100000 samples/s; 18150 runs for 18000 Jobs) |

## Loop iterations (R34.9, R35.4)

| Loop | File:line | Bound | Observed | Verdict |
|---|---|---|---|---|
| `loop:part0:spin_ms:spin` | apps/p1-demo/part0/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part0:sensor:hold` | apps/p1-demo/part0/src/lib.rs:409 | 10_000_000 | 726 | unreachable: the Critical_Section's 6 or 12 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part0:sensor:late` | apps/p1-demo/part0/src/lib.rs:447 | 50_000_000 | 1965 | unreachable: the injected late Job's 38 ms by the time base; the 50,000,000-iteration guard is the PR-16 backstop |
| `loop:part1:spin_ms:spin` | apps/p1-demo/part1/src/lib.rs:33 | 100_000_000 | 0 | not run |
| `loop:part1:log:-` | apps/p1-demo/part1/src/lib.rs:205 | 4_000_000 | - | not observed |
| `loop:part1:log:drain` | apps/p1-demo/part1/src/lib.rs:236 | 4 | - | not observed |
| `loop:part1:log:busy` | apps/p1-demo/part1/src/lib.rs:444 | 10_000_000 | 182 | unreachable: 3 ms by the time base; the 10,000,000-iteration guard is the PR-16 backstop |
| `loop:part2:spin_ms:spin` | apps/p1-demo/part2/src/lib.rs:38 | 100_000_000 | 0 | not run |
| `loop:part2:filter:hold` | apps/p1-demo/part2/src/lib.rs:534 | 10_000_000 | 0 | not run |

## The Kernel's release-timing record

| Task | Releases | Lag max (cycles / µs) | Lag mean (cycles) | Histogram (log2 buckets, first non-empty..last) |
|---|---|---|---|---|
| 0 | 17999 | 7251 / 113.3 | 3903 | 2^12:12868 2^13:5131 |
| 2 | 8991 | 7251 / 113.3 | 3795 | 2^12:7538 2^13:1453 |
| 3 | 4499 | 7251 / 113.3 | 3937 | 2^12:3557 2^13:942 |
| 5 | 7199 | 7218 / 112.8 | 3962 | 2^12:4365 2^13:2834 |
| 6 | 1799 | 6834 / 106.8 | 4252 | 2^12:424 2^13:1375 |

Releases recorded: 40487; nominal instants not `O + k*T`: 0.

| Task | Jobs completed | Response max (ms) | Intake runs | Intake max (cycles) | Intake mean (cycles) |
|---|---|---|---|---|---|
| 0 | 18000 | 10.259 | 0 | 0 | 0 |
| 1 | 5999 | 0.572 | 0 | 0 | 0 |
| 2 | 8992 | 54.598 | 0 | 0 | 0 |
| 3 | 4500 | 7.141 | 0 | 0 | 0 |
| 4 | 9999 | 12.467 | 10000 | 2257 | 2062 |
| 5 | 7200 | 11.532 | 0 | 0 | 0 |
| 6 | 1800 | 57.303 | 0 | 0 | 0 |

Execution from the Budget accounting (task 19.1; cycle-counter read cost 1 cycles, R34.3):

| Item | Runs | Execution max (cycles / ms) | Completions above the Budget; histogram (log2 buckets) |
|---|---|---|---|
| Task 0 entry | 18000 | 19222 / 0.300 (min 10932, mean 12394) | 0 above the Budget; 2^14:17985 2^15:15 |
| Task 1 entry | 5999 | 7783 / 0.122 (min 3677, mean 3801) | 0 above the Budget; 2^12:5995 2^13:4 |
| Task 2 entry | 8992 | 2942214 / 45.972 (min 786060, mean 792583) | 8 above the Budget; 2^15:8992 |
| Task 3 entry | 4500 | 203912 / 3.186 (min 187223, mean 195983) | 0 above the Budget; 2^15:4500 |
| Task 4 entry | 9999 | 12603 / 0.197 (min 3714, mean 3900) | 0 above the Budget; 2^12:9980 2^13:18 2^14:1 |
| Task 5 entry | 7200 | 13378 / 0.209 (min 7362, mean 7639) | 0 above the Budget; 2^13:7128 2^14:72 |
| Task 6 entry | 1800 | 21517 / 0.336 (min 8702, mean 8925) | 0 above the Budget; 2^14:1798 2^15:2 |
| Task 0 on Resource 0 | 18000 | 4638 / 0.072 | |
| Task 0 on Resource 1 | 18000 | 4591 / 0.072 | |
| Task 2 on Resource 0 | 8992 | 775055 / 12.110 | |
| Task 2 on Resource 1 | 17984 | 4640 / 0.072 | |
| Task 5 on Resource 2 | 7200 | 6418 / 0.100 | |
| Task 6 on Resource 2 | 1800 | 6303 / 0.098 | |

Kernel entries by kind (task 19.3, Table 13-1; the Rust half's cycles, the stub's outside are the interrupted Job's):

| Entry | Runs | Max (cycles / µs) | Mean (cycles) |
|---|---|---|---|
| dispatch | 56490 | 3270 / 51.09 | 3075 |
| timer | 39051 | 4637 / 72.45 | 3112 |
| intake | 10000 | 2433 / 38.02 | 2231 |
| lock | 71976 | 505 / 7.89 | 494 |
| unlock | 71976 | 1835 / 28.67 | 1565 |
| job_end | 56490 | 2125 / 33.20 | 1801 |
| now | 7311386 | 298 / 4.66 | 296 |
| raise | 6000 | 2013 / 31.45 | 1893 |
| dma | 1808 | 792 / 12.38 | 577 |
| epilogue | 56490 | 1349 / 21.08 | 836 |
| enforce | 8 | 3141 / 49.08 | 3048 |
| view | 80561 | 335 / 5.23 | 298 |

Entries that interrupted an executing Job: Task 0: 1439, Task 1: 4, Task 2: 49689, Task 3: 2615, Task 4: 19, Task 5: 137, Task 6: 54

Entries that interrupted each Task's longest Job (their Rust halves' cycles are in that Job's execution, charged in full when the entry switched nothing): Task 0: 2 (timer), 6074 cycles; Task 1: 1 (timer), 3003 cycles; Task 2: 29 (dispatch, timer, intake), 89178 cycles; Task 3: 2 (timer), 5818 cycles; Task 4: 2 (dispatch, timer), 7291 cycles; Task 5: 2 (dispatch, intake), 5610 cycles; Task 6: 4 (dispatch, timer), 13299 cycles

The last recorded Releases (Task, nominal instant, lag):

- Task 0 at 179940.000 ms, 3474 cycles
- Task 2 at 179940.000 ms, 3474 cycles
- Task 0 at 179950.000 ms, 4130 cycles
- Task 5 at 179950.000 ms, 4130 cycles
- Task 0 at 179960.000 ms, 3742 cycles
- Task 2 at 179960.000 ms, 3742 cycles
- Task 3 at 179960.000 ms, 3742 cycles
- Task 0 at 179970.000 ms, 4326 cycles
- Task 5 at 179975.000 ms, 4114 cycles
- Task 0 at 179980.000 ms, 3482 cycles
- Task 2 at 179980.000 ms, 3482 cycles
- Task 0 at 179990.000 ms, 3822 cycles

## The Kernel's masked spans (11.13)

Every run of Kernel entries with no return to a Job between them (a pending Kernel-level interrupt is taken at each entry's return), 7546284 of them, the longest 19085 cycles (298.2 µs), closed by a dispatch entry:

| Span (cycles) | Spans |
|---|---|
| 512 to 1023 (8.0 to 16.0 µs) | 7366076 |
| 1024 to 2047 (16.0 to 32.0 µs) | 58188 |
| 2048 to 4095 (32.0 to 64.0 µs) | 41442 |
| 4096 to 8191 (64.0 to 128.0 µs) | 58205 |
| 8192 to 16383 (128.0 to 256.0 µs) | 22372 |
| 16384 to 32767 (256.0 to 512.0 µs) | 1 |

| Closing entry | Spans | Longest (cycles / µs) |
|---|---|---|
| dispatch | 56187 | 19085 / 298.2 |
| timer | 33003 | 12772 / 199.6 |
| job_end | 7434656 | 5540 / 86.6 |
| epilogue | 22438 | 4335 / 67.7 |

The longest one's 5 entries, in order (cycles from its start; the gap is the time since the entry before ended: stubs, unwinding, exception entry):

| # | Entry | Begins | Ends | Rust half (cycles / µs) | Gap before (cycles / µs) |
|---|---|---|---|---|---|
| 1 | job_end, an unwind follows, exception 40 pending | 0 | 2693 | 2693 / 42.1 | 0 / 0.0 |
| 2 | epilogue, exception 40 pending | 2898 | 4514 | 1616 / 25.2 | 205 / 3.2 |
| 3 | dispatch, started a Job, exception 24 pending | 4847 | 8624 | 3777 / 59.0 | 333 / 5.2 |
| 4 | timer, exception 36 pending | 8951 | 15009 | 6058 / 94.7 | 327 / 5.1 |
| 5 | dispatch, started a Job | 15308 | 19085 | 3777 / 59.0 | 299 / 4.7 |

Rust halves 17921 cycles (280.0 µs), between them 1164 cycles (18.2 µs).

## The Kernel's holds (L_kernel)

Every stretch in which a pending Kernel-level interrupt could not be taken (one handler from its Rust half's beginning to its end, with the unwind it runs before it returns), 7625176 of them, the longest 6861 cycles (107.2 µs), closed by a timer entry:

The longest was one entry: timer, exception 36 pending.

| Closing entry | Longest (cycles / µs) |
|---|---|
| dispatch | 3893 / 60.8 |
| timer | 6861 / 107.2 |
| job_end | 2342 / 36.6 |
| epilogue | 4615 / 72.1 |

## The Kernel's events

42 events mirrored (42 held, 0 of them the post-detach reboot's): overrun of Task 2: 6, deadline_miss of Task 0: 1, deadline_miss of Task 2: 14, release_overlap of Task 2: 14, mit_violation of Task 2: 6, debugger of Task none: 1; the trace froze at event 41 (deadline_miss of Task 0 at 123040.015 ms)

| Seq | Instant (ms) | Kind | Task | Partition | Detail |
|---|---|---|---|---|---|
| 41 | 123040.015 | deadline_miss | 0 | 0 | 0x0 |

## Dispatch timeline (trace pins)

| Task | Executing (samples) | Runs | Longest run (ms) |
|---|---|---|---|
| 0 | 324312 | 18150 | 0.290 |
| 1 | 27852 | 6000 | 0.110 |
| 2 | 11250836 | 32003 | 12.280 |
| 3 | 1376230 | 5466 | 3.180 |
| 4 | 45689 | 9999 | 0.170 |
| 5 | 74492 | 7265 | 0.180 |
| 6 | 22176 | 1827 | 0.300 |
| none | 4875059 | 32413 | 7.170 |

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
loop:part0:sensor:late=1965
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
overload_miss_at_ms=123040
overload_held_release_at_ms=123040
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
     Finished in 8.26s
```

## Observed response times against the measured WCRTs (task 19.4, R18.7, R29.5)

The Analyzer on this run's records (docs/hil/kernel_timing_nrf52840_timing_short.json, with docs/hil/kernel_timing_nrf52840_cycles.json, docs/hil/kernel_timing_nrf52840_cycles_fpu.json): exit 1. 

Not judged, as the configuration intends: [R28.4] the WCET of Task `part0.sensor` (3681923 cycles) exceeds its Budget (832000 cycles) (the injected overruns of the release-timing configuration, Verification_Plan 11.6; the schedulability claim is the plain and stress configurations' of 11.14).
